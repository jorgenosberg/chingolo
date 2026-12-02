//! Saved items: replies, selections and reader passages kept with notes. Each item copies its
//! text and the sources it cites, so it outlives the conversation and the document.

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::domain::library::plain_math_char;
use crate::domain::{
    Id, SavedFilter, SavedItem, SavedKind, SavedNote, SavedSource, SavedTag, SavedTagInfo, new_id,
    now_ms,
};
use crate::error::{AppError, Result};
use crate::persistence::{chat, library, sources};

/// A selection longer than this is not a quote worth keeping.
const MAX_TEXT_CHARS: usize = 20_000;
const MAX_NOTE_CHARS: usize = 10_000;

fn kind_str(k: SavedKind) -> &'static str {
    match k {
        SavedKind::Reply => "reply",
        SavedKind::Selection => "selection",
        SavedKind::Passage => "passage",
    }
}

fn kind_from(s: &str) -> SavedKind {
    match s {
        "selection" => SavedKind::Selection,
        "passage" => SavedKind::Passage,
        _ => SavedKind::Reply,
    }
}

const COLS: &str = "id, kind, project_id, conversation_id, message_id, conversation_title, body, \
                    created_at, updated_at, chapter_id, used_at";

fn from_row(r: &Row) -> rusqlite::Result<SavedItem> {
    Ok(SavedItem {
        id: r.get(0)?,
        kind: kind_from(&r.get::<_, String>(1)?),
        project_id: r.get(2)?,
        conversation_id: r.get(3)?,
        message_id: r.get(4)?,
        conversation_title: r.get(5)?,
        body: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        chapter_id: r.get(9)?,
        used_at: r.get(10)?,
        notes: Vec::new(),
        sources: Vec::new(),
        tags: Vec::new(),
    })
}

fn source_from_row(r: &Row) -> rusqlite::Result<SavedSource> {
    Ok(SavedSource {
        handle: r.get(0)?,
        passage_id: r.get(1)?,
        document_id: r.get(2)?,
        title: r.get(3)?,
        label: r.get(4)?,
        page: r.get(5)?,
        text: r.get(6)?,
        doi: r.get(7)?,
    })
}

const SOURCE_COLS: &str = "handle, passage_id, document_id, title, label, page, text, doi";

fn load_sources(conn: &Connection, item_id: &str) -> Result<Vec<SavedSource>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SOURCE_COLS} FROM saved_item_sources WHERE saved_item_id = ?1 ORDER BY handle"
    ))?;
    let rows = stmt.query_map([item_id], source_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn note_from_row(r: &Row) -> rusqlite::Result<SavedNote> {
    Ok(SavedNote {
        id: r.get(0)?,
        body: r.get(1)?,
        created_at: r.get(2)?,
        updated_at: r.get(3)?,
    })
}

fn load_notes(conn: &Connection, item_id: &str) -> Result<Vec<SavedNote>> {
    let mut stmt = conn.prepare(
        "SELECT id, body, created_at, updated_at FROM saved_notes
          WHERE saved_item_id = ?1 ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([item_id], note_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn load_tags(conn: &Connection, item_id: &str) -> Result<Vec<SavedTag>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.color FROM saved_item_tags it
           JOIN saved_tags t ON t.id = it.tag_id
          WHERE it.saved_item_id = ?1 ORDER BY t.key",
    )?;
    let rows = stmt.query_map([item_id], |r| {
        Ok(SavedTag {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: &str) -> Result<SavedItem> {
    let mut item = conn
        .query_row(
            &format!("SELECT {COLS} FROM saved_items WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    item.sources = load_sources(conn, id)?;
    item.notes = load_notes(conn, id)?;
    item.tags = load_tags(conn, id)?;
    Ok(item)
}

/// Newest first.
pub fn list(conn: &Connection, filter: &SavedFilter) -> Result<Vec<SavedItem>> {
    let (clause, arg): (&str, Option<&str>) = match filter {
        SavedFilter::All => ("1 = 1", None),
        SavedFilter::Project { id } => ("project_id = ?1", Some(id.as_str())),
        SavedFilter::Unassigned => ("project_id IS NULL", None),
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM saved_items WHERE {clause} ORDER BY created_at DESC, id DESC"
    ))?;
    let mut items: Vec<SavedItem> = match arg {
        Some(a) => stmt.query_map([a], from_row)?,
        None => stmt.query_map([], from_row)?,
    }
    .collect::<rusqlite::Result<_>>()?;

    // One query for every item's sources, then hand them out.
    let mut src_stmt = conn.prepare(&format!(
        "SELECT saved_item_id, {SOURCE_COLS} FROM saved_item_sources ORDER BY saved_item_id, handle"
    ))?;
    let mut by_item: std::collections::HashMap<String, Vec<SavedSource>> = Default::default();
    let rows = src_stmt.query_map([], |r| {
        let id: String = r.get(0)?;
        Ok((
            id,
            SavedSource {
                handle: r.get(1)?,
                passage_id: r.get(2)?,
                document_id: r.get(3)?,
                title: r.get(4)?,
                label: r.get(5)?,
                page: r.get(6)?,
                text: r.get(7)?,
                doi: r.get(8)?,
            },
        ))
    })?;
    for row in rows {
        let (id, s) = row?;
        by_item.entry(id).or_default().push(s);
    }
    let mut notes_by_item: std::collections::HashMap<String, Vec<SavedNote>> = Default::default();
    let mut note_stmt = conn.prepare(
        "SELECT saved_item_id, id, body, created_at, updated_at FROM saved_notes
          ORDER BY created_at, id",
    )?;
    let note_rows = note_stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            SavedNote {
                id: r.get(1)?,
                body: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
            },
        ))
    })?;
    for row in note_rows {
        let (id, n) = row?;
        notes_by_item.entry(id).or_default().push(n);
    }
    let mut tags_by_item: std::collections::HashMap<String, Vec<SavedTag>> = Default::default();
    let mut tag_stmt = conn.prepare(
        "SELECT it.saved_item_id, t.id, t.name, t.color FROM saved_item_tags it
           JOIN saved_tags t ON t.id = it.tag_id ORDER BY t.key",
    )?;
    let tag_rows = tag_stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            SavedTag {
                id: r.get(1)?,
                name: r.get(2)?,
                color: r.get(3)?,
            },
        ))
    })?;
    for row in tag_rows {
        let (id, t) = row?;
        tags_by_item.entry(id).or_default().push(t);
    }
    for item in &mut items {
        item.sources = by_item.remove(&item.id).unwrap_or_default();
        item.notes = notes_by_item.remove(&item.id).unwrap_or_default();
        item.tags = tags_by_item.remove(&item.id).unwrap_or_default();
    }
    Ok(items)
}

fn doi_of(conn: &Connection, document_id: &str) -> Option<String> {
    library::get_document(conn, document_id)
        .ok()
        .and_then(|d| d.doi)
        .filter(|d| !d.trim().is_empty())
}

/// What a new saved item holds besides its sources.
struct NewItem<'a> {
    kind: SavedKind,
    project_id: Option<&'a str>,
    chapter_id: Option<&'a str>,
    conversation_id: Option<&'a str>,
    message_id: Option<&'a str>,
    conversation_title: &'a str,
    body: &'a str,
}

fn insert_item(conn: &mut Connection, new: &NewItem, srcs: &[SavedSource]) -> Result<SavedItem> {
    let NewItem {
        kind,
        project_id,
        chapter_id,
        conversation_id,
        message_id,
        conversation_title,
        body,
    } = *new;
    let id: Id = new_id();
    let now = now_ms();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO saved_items
           (id, kind, project_id, conversation_id, message_id, conversation_title, body,
            created_at, updated_at, chapter_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9)",
        params![
            id,
            kind_str(kind),
            project_id,
            conversation_id,
            message_id,
            conversation_title,
            body,
            now,
            chapter_id
        ],
    )?;
    for s in srcs {
        tx.execute(
            "INSERT INTO saved_item_sources
               (saved_item_id, handle, passage_id, document_id, title, label, page, text, doi)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                s.handle,
                s.passage_id,
                s.document_id,
                s.title,
                s.label,
                s.page,
                s.text,
                s.doi
            ],
        )?;
    }
    tx.commit()?;
    get(conn, &id)
}

/// The sources of a conversation for the given handles. A handle the conversation never gave out
/// is dropped, as it is for citations.
fn conversation_sources(
    conn: &Connection,
    conversation_id: &str,
    handles: &[u32],
) -> Result<Vec<SavedSource>> {
    let mut out: Vec<SavedSource> = Vec::new();
    for &h in handles {
        if out.iter().any(|s| s.handle == h) {
            continue;
        }
        if let Some(s) = sources::get(conn, conversation_id, h)? {
            out.push(SavedSource {
                doi: doi_of(conn, &s.document_id),
                handle: s.handle,
                passage_id: s.passage_id,
                document_id: s.document_id,
                title: s.title,
                label: s.label,
                page: s.page,
                text: s.text,
            });
        }
    }
    out.sort_by_key(|s| s.handle);
    Ok(out)
}

/// Saves a reply. Saving the same reply again returns the item that is already there.
pub fn save_reply(conn: &mut Connection, message_id: &str) -> Result<SavedItem> {
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM saved_items WHERE message_id = ?1 AND kind = 'reply'",
            [message_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return get(conn, &id);
    }
    let msg = chat::get_message(conn, message_id)?;
    if msg.role != crate::domain::Role::Assistant || msg.content.trim().is_empty() {
        return Err(AppError::Invalid(
            "Only a reply with text can be saved.".into(),
        ));
    }
    let conv = chat::get_conversation(conn, &msg.conversation_id)?;
    let handles: Vec<u32> = msg.citations.iter().map(|c| c.handle).collect();
    let srcs = conversation_sources(conn, &conv.id, &handles)?;
    insert_item(
        conn,
        &NewItem {
            kind: SavedKind::Reply,
            project_id: conv.project_id.as_deref(),
            chapter_id: conv.chapter_id.as_deref(),
            conversation_id: Some(&conv.id),
            message_id: Some(&msg.id),
            conversation_title: &conv.title,
            body: &msg.content,
        },
        &srcs,
    )
}

pub fn save_selection(
    conn: &mut Connection,
    message_id: &str,
    text: &str,
    handles: &[u32],
) -> Result<SavedItem> {
    let text = clean_text(text)?;
    let msg = chat::get_message(conn, message_id)?;
    let conv = chat::get_conversation(conn, &msg.conversation_id)?;
    let srcs = conversation_sources(conn, &conv.id, handles)?;
    insert_item(
        conn,
        &NewItem {
            kind: SavedKind::Selection,
            project_id: conv.project_id.as_deref(),
            chapter_id: conv.chapter_id.as_deref(),
            conversation_id: Some(&conv.id),
            message_id: Some(&msg.id),
            conversation_title: &conv.title,
            body: &text,
        },
        &srcs,
    )
}

/// Saves text selected in the reader. The passage it came from is found by text, so a selection
/// that crosses a passage boundary or differs in hyphenation is kept without one and opens at
/// the page.
pub fn save_passage(
    conn: &mut Connection,
    document_id: &str,
    page: u32,
    text: &str,
    project_id: Option<&str>,
    chapter_id: Option<&str>,
) -> Result<SavedItem> {
    let text = clean_text(text)?;
    check_folder(conn, project_id, chapter_id)?;
    let doc = library::get_document(conn, document_id)?;
    let passage_id = match_passage(conn, document_id, page, &text)?.unwrap_or_default();
    let src = SavedSource {
        handle: 1,
        passage_id,
        document_id: doc.id.clone(),
        title: doc
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| doc.original_name.clone()),
        label: doc.label(),
        page,
        text: text.clone(),
        doi: doc.doi.clone().filter(|d| !d.trim().is_empty()),
    };
    insert_item(
        conn,
        &NewItem {
            kind: SavedKind::Passage,
            project_id,
            chapter_id,
            conversation_id: None,
            message_id: None,
            conversation_title: "",
            body: &text,
        },
        &[src],
    )
}

fn clean_text(raw: &str) -> Result<String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(AppError::Invalid("Nothing is selected.".into()));
    }
    if t.chars().count() > MAX_TEXT_CHARS {
        return Err(AppError::Invalid(
            "The selection is too long to save.".into(),
        ));
    }
    Ok(t.to_string())
}

/// Both sides of the comparison go through this. The reader's text layer keeps line-end hyphens
/// ("physi-\nology") where stored passages are already joined ("physiology"), so hyphens and the
/// space after them are dropped, as are soft hyphens.
fn squash(s: &str) -> String {
    let mut plain = String::with_capacity(s.len());
    let mut after_hyphen = false;
    for c in s.chars() {
        match c {
            '\u{ad}' => {}
            '-' | '\u{2010}'..='\u{2013}' | '\u{2212}' | '\u{207b}' | '\u{208b}' => {
                after_hyphen = true
            }
            c if c.is_whitespace() && after_hyphen => {}
            c => {
                after_hyphen = false;
                // The reader's text layer has "10 7" digits where the passage has "10⁷".
                plain.push(plain_math_char(c));
            }
        }
    }
    plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The passage on this page that contains the selected text, if exactly one does.
pub fn match_passage(
    conn: &Connection,
    document_id: &str,
    page: u32,
    text: &str,
) -> Result<Option<String>> {
    let needle = squash(text);
    if needle.is_empty() {
        return Ok(None);
    }
    let mut hits = library::passages_on_page(conn, document_id, page, 200)?
        .into_iter()
        .filter(|h| squash(&h.text).contains(&needle));
    let first = hits.next();
    Ok(match (first, hits.next()) {
        (Some(h), None) => Some(h.passage_id),
        _ => None,
    })
}

fn clean_note(raw: &str) -> Result<String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(AppError::Invalid("A note can't be empty.".into()));
    }
    if t.chars().count() > MAX_NOTE_CHARS {
        return Err(AppError::Invalid("The note is too long.".into()));
    }
    Ok(t.to_string())
}

/// The item a note belongs to.
fn item_of_note(conn: &Connection, note_id: &str) -> Result<String> {
    conn.query_row(
        "SELECT saved_item_id FROM saved_notes WHERE id = ?1",
        [note_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

/// Adds a note after the existing ones. Returns the updated item.
pub fn add_note(conn: &Connection, item_id: &str, body: &str) -> Result<SavedItem> {
    let body = clean_note(body)?;
    let now = now_ms();
    // The foreign key rejects an item that does not exist.
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM saved_items WHERE id = ?1)",
        [item_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(AppError::NotFound);
    }
    conn.execute(
        "INSERT INTO saved_notes (id, saved_item_id, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        params![new_id(), item_id, body, now],
    )?;
    get(conn, item_id)
}

pub fn update_note(conn: &Connection, note_id: &str, body: &str) -> Result<SavedItem> {
    let body = clean_note(body)?;
    let item = item_of_note(conn, note_id)?;
    conn.execute(
        "UPDATE saved_notes SET body = ?2, updated_at = ?3 WHERE id = ?1",
        params![note_id, body, now_ms()],
    )?;
    get(conn, &item)
}

pub fn delete_note(conn: &Connection, note_id: &str) -> Result<SavedItem> {
    let item = item_of_note(conn, note_id)?;
    conn.execute("DELETE FROM saved_notes WHERE id = ?1", [note_id])?;
    get(conn, &item)
}

/// Most items one batch may touch. The page never selects more than it has loaded.
const MAX_BATCH: usize = 1000;

fn unique_ids(ids: &[Id]) -> Result<Vec<&str>> {
    let mut seen = std::collections::HashSet::new();
    let out: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|i| seen.insert(*i))
        .collect();
    if out.len() > MAX_BATCH {
        return Err(AppError::Invalid("Too many items at once.".into()));
    }
    Ok(out)
}

/// A folder must belong to the project the item is in, so there can be no folder without one.
fn check_folder(
    conn: &Connection,
    project_id: Option<&str>,
    chapter_id: Option<&str>,
) -> Result<()> {
    let Some(chapter) = chapter_id else {
        return Ok(());
    };
    let owner: Option<String> = conn
        .query_row(
            "SELECT project_id FROM chapters WHERE id = ?1",
            [chapter],
            |r| r.get(0),
        )
        .optional()?;
    match owner {
        None => Err(AppError::NotFound),
        Some(o) if Some(o.as_str()) == project_id => Ok(()),
        Some(_) => Err(AppError::Invalid(
            "That folder belongs to another project.".into(),
        )),
    }
}

/// Sets the project and folder of every item. `None` for the project takes them out of their
/// project, `None` for the folder out of their folder. All or none: an item, project or folder
/// that doesn't exist fails the whole move.
pub fn move_items(
    conn: &mut Connection,
    ids: &[Id],
    project_id: Option<&str>,
    chapter_id: Option<&str>,
) -> Result<()> {
    let ids = unique_ids(ids)?;
    let tx = conn.transaction()?;
    check_folder(&tx, project_id, chapter_id)?;
    if let Some(p) = project_id {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
            [p],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(AppError::NotFound);
        }
    }
    let now = now_ms();
    for id in ids {
        let n = tx.execute(
            "UPDATE saved_items SET project_id = ?2, chapter_id = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, project_id, chapter_id, now],
        )?;
        if n == 0 {
            return Err(AppError::NotFound);
        }
    }
    tx.commit()?;
    Ok(())
}

/// Deletes the items (their notes and sources go with them) and returns how many existed.
pub fn delete_items(conn: &mut Connection, ids: &[Id]) -> Result<u32> {
    let ids = unique_ids(ids)?;
    let tx = conn.transaction()?;
    let mut deleted = 0;
    for id in ids {
        deleted += tx.execute("DELETE FROM saved_items WHERE id = ?1", [id])? as u32;
    }
    tx.commit()?;
    Ok(deleted)
}

/// The colours a tag can have. The frontend maps each name to a palette token.
const TAG_COLORS: [&str; 8] = [
    "gray", "green", "blue", "purple", "pink", "red", "orange", "yellow",
];
const MAX_TAG_CHARS: usize = 40;
const MAX_TAGS_PER_CALL: usize = 20;

/// The name with its words single-spaced, and the key two names are the same tag by. `to_lowercase`
/// handles Æ, Ø and Å, which SQLite's NOCASE does not.
fn clean_tag(raw: &str) -> Result<(String, String)> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(AppError::Invalid("A tag can't be empty.".into()));
    }
    if name.chars().count() > MAX_TAG_CHARS {
        return Err(AppError::Invalid("The tag name is too long.".into()));
    }
    let key = name.to_lowercase();
    Ok((name, key))
}

fn check_color(color: &str) -> Result<()> {
    if TAG_COLORS.contains(&color) {
        Ok(())
    } else {
        Err(AppError::Invalid("Unknown tag colour.".into()))
    }
}

/// The tag with this name, made if it isn't there yet. A new tag gets `color`, or the next colour
/// in turn.
fn tag_for(conn: &Connection, raw: &str, color: Option<&str>) -> Result<Id> {
    let (name, key) = clean_tag(raw)?;
    if let Some(id) = conn
        .query_row("SELECT id FROM saved_tags WHERE key = ?1", [&key], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM saved_tags", [], |r| r.get(0))?;
    let color = color.unwrap_or(TAG_COLORS[count as usize % TAG_COLORS.len()]);
    let id = new_id();
    conn.execute(
        "INSERT INTO saved_tags (id, name, key, color, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, name, key, color, now_ms()],
    )?;
    Ok(id)
}

fn item_exists(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM saved_items WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?)
}

/// Every tag, with how many items have it.
pub fn list_tags(conn: &Connection) -> Result<Vec<SavedTagInfo>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.color, COUNT(it.saved_item_id) FROM saved_tags t
           LEFT JOIN saved_item_tags it ON it.tag_id = t.id
          GROUP BY t.id ORDER BY t.key",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SavedTagInfo {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
            item_count: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Adds the named tags (made if new, in `new_color` if given) to every item and takes the
/// `remove` tags off them. A tag that already exists keeps its colour. All or none.
pub fn tag_items(
    conn: &mut Connection,
    ids: &[Id],
    add: &[String],
    remove: &[Id],
    new_color: Option<&str>,
) -> Result<()> {
    if let Some(c) = new_color {
        check_color(c)?;
    }
    let ids = unique_ids(ids)?;
    if add.len() > MAX_TAGS_PER_CALL || remove.len() > MAX_TAGS_PER_CALL {
        return Err(AppError::Invalid("Too many tags at once.".into()));
    }
    let tx = conn.transaction()?;
    for id in &ids {
        if !item_exists(&tx, id)? {
            return Err(AppError::NotFound);
        }
    }
    let added: Vec<Id> = add
        .iter()
        .map(|n| tag_for(&tx, n, new_color))
        .collect::<Result<_>>()?;
    for item in &ids {
        for tag in &added {
            tx.execute(
                "INSERT OR IGNORE INTO saved_item_tags (saved_item_id, tag_id) VALUES (?1, ?2)",
                params![item, tag],
            )?;
        }
        for tag in remove {
            tx.execute(
                "DELETE FROM saved_item_tags WHERE saved_item_id = ?1 AND tag_id = ?2",
                params![item, tag],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Renames a tag. A name that another tag already has merges this tag into that one: its items
/// move over (each keeps one link) and this tag is deleted.
pub fn rename_tag(conn: &mut Connection, id: &str, raw: &str) -> Result<()> {
    let (name, key) = clean_tag(raw)?;
    let tx = conn.transaction()?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM saved_tags WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(AppError::NotFound);
    }
    let other: Option<String> = tx
        .query_row(
            "SELECT id FROM saved_tags WHERE key = ?1 AND id <> ?2",
            params![key, id],
            |r| r.get(0),
        )
        .optional()?;
    match other {
        Some(other) => {
            tx.execute(
                "INSERT OR IGNORE INTO saved_item_tags (saved_item_id, tag_id)
                 SELECT saved_item_id, ?1 FROM saved_item_tags WHERE tag_id = ?2",
                params![other, id],
            )?;
            tx.execute("DELETE FROM saved_tags WHERE id = ?1", [id])?;
        }
        None => {
            tx.execute(
                "UPDATE saved_tags SET name = ?2, key = ?3 WHERE id = ?1",
                params![id, name, key],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn set_tag_color(conn: &Connection, id: &str, color: &str) -> Result<()> {
    check_color(color)?;
    let n = conn.execute(
        "UPDATE saved_tags SET color = ?2 WHERE id = ?1",
        params![id, color],
    )?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Deletes the tag from every item. The items stay.
pub fn delete_tag(conn: &Connection, id: &str) -> Result<()> {
    let n = conn.execute("DELETE FROM saved_tags WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Marks items as used in the user's own text, or clears the mark. An item that is already used
/// keeps its first date.
pub fn set_used(conn: &mut Connection, ids: &[Id], used: bool) -> Result<()> {
    let ids = unique_ids(ids)?;
    let tx = conn.transaction()?;
    let now = now_ms();
    for id in ids {
        let n = tx.execute(
            "UPDATE saved_items SET used_at = CASE WHEN ?2 THEN COALESCE(used_at, ?3) END WHERE id = ?1",
            params![id, used, now],
        )?;
        if n == 0 {
            return Err(AppError::NotFound);
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_source(conn: &Connection, item_id: &str, handle: u32) -> Result<Option<SavedSource>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {SOURCE_COLS} FROM saved_item_sources WHERE saved_item_id = ?1 AND handle = ?2"
            ),
            params![item_id, handle],
            source_from_row,
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Citation, CitationStatus, MessageStatus, Role};
    use crate::persistence::{projects, test_conn};

    fn cite(handle: u32) -> Citation {
        Citation {
            handle,
            status: CitationStatus::Ok,
            quote_verified: None,
            passage_id: format!("p{handle}"),
            document_id: "d1".into(),
            title: "A paper".into(),
            label: "Boyd 2004".into(),
            page: 3,
            snippet: String::new(),
        }
    }

    /// A project, a conversation in it, and one reply citing handles 1 and 2.
    fn setup(conn: &Connection) -> (Id, Id, Id) {
        let p = projects::create_project(conn, "Thesis").unwrap();
        let c = chat::create_conversation(conn, Some(&p.id), None, "gemini", Some("m")).unwrap();
        for (i, text) in ["first source", "second source"].iter().enumerate() {
            sources::handle_for(
                conn,
                &c.id,
                &sources::NewSource {
                    passage_id: &format!("p{}", i + 1),
                    document_id: "d1",
                    title: "A paper",
                    label: "Boyd 2004",
                    page: 3,
                    text,
                },
            )
            .unwrap();
        }
        let m = chat::insert_message(
            conn,
            &c.id,
            Role::Assistant,
            "Growth rose [S1]. It fell later [S2].",
            MessageStatus::Complete,
            None,
            None,
        )
        .unwrap();
        chat::set_citations(
            conn,
            &m.id,
            &serde_json::to_string(&[cite(1), cite(2)]).unwrap(),
        )
        .unwrap();
        (p.id, c.id, m.id)
    }

    #[test]
    fn a_reply_is_saved_once_with_its_sources_and_project() {
        let mut conn = test_conn();
        let (project, conv, msg) = setup(&conn);
        let a = save_reply(&mut conn, &msg).unwrap();
        let b = save_reply(&mut conn, &msg).unwrap();
        assert_eq!(a.id, b.id, "saving twice keeps one item");
        assert_eq!(a.kind, SavedKind::Reply);
        assert_eq!(a.project_id.as_deref(), Some(project.as_str()));
        assert_eq!(a.conversation_id.as_deref(), Some(conv.as_str()));
        assert_eq!(a.body, "Growth rose [S1]. It fell later [S2].");
        assert_eq!(a.sources.len(), 2);
        assert_eq!(list(&conn, &SavedFilter::All).unwrap().len(), 1);
        assert_eq!(
            list(&conn, &SavedFilter::Project { id: project }).unwrap()[0]
                .sources
                .len(),
            2
        );
    }

    #[test]
    fn a_selection_keeps_only_its_own_handles() {
        let mut conn = test_conn();
        let (_, _, msg) = setup(&conn);
        // 9 was never given out and 2 is listed twice.
        let item = save_selection(&mut conn, &msg, "  It fell later.  ", &[2, 9, 2]).unwrap();
        assert_eq!(item.kind, SavedKind::Selection);
        assert_eq!(item.body, "It fell later.");
        assert_eq!(item.sources.len(), 1);
        assert_eq!(item.sources[0].handle, 2);
        assert!(save_selection(&mut conn, &msg, "   ", &[1]).is_err());
    }

    #[test]
    fn an_item_survives_deleting_its_conversation_and_project() {
        let mut conn = test_conn();
        let (project, conv, msg) = setup(&conn);
        let item = save_reply(&mut conn, &msg).unwrap();

        chat::delete_conversation(&conn, &conv).unwrap();
        let after = get(&conn, &item.id).unwrap();
        assert_eq!(after.conversation_id, None);
        assert_eq!(after.message_id, None);
        assert_eq!(after.conversation_title, "New conversation");
        assert_eq!(after.sources.len(), 2, "sources are the item's own copy");
        assert_eq!(
            get_source(&conn, &item.id, 1).unwrap().unwrap().text,
            "first source"
        );

        projects::delete_project(&conn, &project).unwrap();
        let after = get(&conn, &item.id).unwrap();
        assert_eq!(after.project_id, None);
        assert_eq!(list(&conn, &SavedFilter::Unassigned).unwrap().len(), 1);
    }

    #[test]
    fn project_and_delete() {
        let mut conn = test_conn();
        let (project, _, msg) = setup(&conn);
        let item = save_reply(&mut conn, &msg).unwrap();
        add_note(&conn, &item.id, "a note").unwrap();
        let ids = [item.id.clone()];
        move_items(&mut conn, &ids, None, None).unwrap();
        assert_eq!(get(&conn, &item.id).unwrap().project_id, None);
        move_items(&mut conn, &ids, Some(&project), None).unwrap();
        assert_eq!(
            get(&conn, &item.id).unwrap().project_id.as_deref(),
            Some(project.as_str())
        );
        assert_eq!(delete_items(&mut conn, &ids).unwrap(), 1);
        assert!(matches!(get(&conn, &item.id), Err(AppError::NotFound)));
        assert_eq!(delete_items(&mut conn, &ids).unwrap(), 0);
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM saved_item_sources", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0,
            "sources go with the item"
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM saved_notes", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0,
            "notes go with the item"
        );
    }

    #[test]
    fn an_item_keeps_a_thread_of_notes_in_the_order_they_were_written() {
        let mut conn = test_conn();
        let (_, _, msg) = setup(&conn);
        let item = save_reply(&mut conn, &msg).unwrap();
        assert!(item.notes.is_empty());

        add_note(&conn, &item.id, "  first thought ").unwrap();
        let two = add_note(&conn, &item.id, "later: use in chapter 2").unwrap();
        let bodies: Vec<_> = two.notes.iter().map(|n| n.body.as_str()).collect();
        assert_eq!(bodies, ["first thought", "later: use in chapter 2"]);
        assert_eq!(list(&conn, &SavedFilter::All).unwrap()[0].notes.len(), 2);

        let first = two.notes[0].id.clone();
        let edited = update_note(&conn, &first, "first thought, revised").unwrap();
        assert_eq!(edited.notes[0].body, "first thought, revised");
        assert_eq!(edited.notes.len(), 2, "editing does not add");

        let after = delete_note(&conn, &first).unwrap();
        assert_eq!(after.notes.len(), 1);
        assert_eq!(after.notes[0].body, "later: use in chapter 2");

        assert!(add_note(&conn, &item.id, "   ").is_err());
        assert!(update_note(&conn, &first, "gone").is_err());
        assert!(matches!(
            add_note(&conn, "missing", "x"),
            Err(AppError::NotFound)
        ));
        assert!(matches!(
            delete_note(&conn, &first),
            Err(AppError::NotFound)
        ));
    }

    #[test]
    fn a_reader_selection_finds_its_passage_or_falls_back_to_the_page() {
        let mut conn = test_conn();
        let doc = library::insert_document(
            &conn,
            "h1",
            "paper.pdf",
            crate::domain::library::DocKind::Pdf,
        )
        .unwrap();
        for (i, text) in [
            "Iron limits\nplankton growth.",
            "Iron limits plankton growth.",
        ]
        .iter()
        .enumerate()
        {
            // Two passages on page 2 with the same words, one on page 1.
            conn.execute(
                "INSERT INTO passages (id, document_id, ordinal, page_start, page_end, text, text_folded)
                 VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5)",
                params![format!("p{i}"), doc.id, i as i64, if i == 0 { 1 } else { 2 }, text],
            )
            .unwrap();
        }
        assert_eq!(
            match_passage(&conn, &doc.id, 1, "iron limits plankton")
                .unwrap()
                .as_deref(),
            Some("p0"),
            "case and line breaks do not matter"
        );
        assert_eq!(
            match_passage(&conn, &doc.id, 1, "iron lim-\nits plank\u{ad}ton")
                .unwrap()
                .as_deref(),
            Some("p0"),
            "line-end hyphens in the selection do not matter"
        );
        assert_eq!(
            match_passage(&conn, &doc.id, 2, "not in the paper").unwrap(),
            None
        );

        let hit = save_passage(
            &mut conn,
            &doc.id,
            2,
            "Iron limits plankton growth.",
            None,
            None,
        )
        .unwrap();
        assert_eq!(hit.kind, SavedKind::Passage);
        assert_eq!(
            (hit.sources.len(), hit.sources[0].passage_id.as_str()),
            (1, "p1")
        );
        let miss =
            save_passage(&mut conn, &doc.id, 2, "words from two passages", None, None).unwrap();
        assert_eq!(
            miss.sources[0].passage_id, "",
            "no match, the page is the fallback"
        );
        assert_eq!(miss.sources[0].page, 2);
        assert!(save_passage(&mut conn, "missing", 1, "x", None, None).is_err());
    }

    #[test]
    fn a_batch_move_is_all_or_nothing_and_a_batch_delete_skips_missing_items() {
        let mut conn = test_conn();
        let (project, _, msg) = setup(&conn);
        let a = save_reply(&mut conn, &msg).unwrap();
        let b = save_selection(&mut conn, &msg, "It fell later.", &[2]).unwrap();
        let other = projects::create_project(&conn, "Other").unwrap();

        // A duplicate id is harmless.
        move_items(
            &mut conn,
            &[a.id.clone(), b.id.clone(), a.id.clone()],
            Some(&other.id),
            None,
        )
        .unwrap();
        assert_eq!(
            list(
                &conn,
                &SavedFilter::Project {
                    id: other.id.clone()
                }
            )
            .unwrap()
            .len(),
            2
        );

        // One missing id leaves the others where they were.
        let err = move_items(
            &mut conn,
            &[a.id.clone(), "missing".into()],
            Some(&project),
            None,
        );
        assert!(matches!(err, Err(AppError::NotFound)));
        assert_eq!(
            get(&conn, &a.id).unwrap().project_id.as_deref(),
            Some(other.id.as_str())
        );
        // So does a missing project.
        let err = move_items(&mut conn, &[a.id.clone()], Some("missing"), None);
        assert!(matches!(err, Err(AppError::NotFound)));
        assert_eq!(
            get(&conn, &a.id).unwrap().project_id.as_deref(),
            Some(other.id.as_str())
        );

        let too_many: Vec<Id> = (0..=MAX_BATCH).map(|i| format!("id{i}")).collect();
        assert!(matches!(
            move_items(&mut conn, &too_many, None, None),
            Err(AppError::Invalid(_))
        ));

        let deleted = delete_items(&mut conn, &[a.id, "missing".into(), b.id]).unwrap();
        assert_eq!(deleted, 2);
        assert!(list(&conn, &SavedFilter::All).unwrap().is_empty());
    }

    #[test]
    fn an_item_takes_its_chats_folder_and_a_folder_must_belong_to_its_project() {
        let mut conn = test_conn();
        let p = projects::create_project(&conn, "Thesis").unwrap();
        let other = projects::create_project(&conn, "Other").unwrap();
        let ch = projects::create_chapter(&conn, &p.id, "Methods").unwrap();
        let foreign = projects::create_chapter(&conn, &other.id, "Intro").unwrap();
        let c = chat::create_conversation(&conn, Some(&p.id), Some(&ch.id), "gemini", Some("m"))
            .unwrap();
        let m = chat::insert_message(
            &conn,
            &c.id,
            Role::Assistant,
            "A reply.",
            MessageStatus::Complete,
            None,
            None,
        )
        .unwrap();
        let item = save_reply(&mut conn, &m.id).unwrap();
        assert_eq!(item.chapter_id.as_deref(), Some(ch.id.as_str()));
        let ids = [item.id.clone()];

        let refused = |r: Result<()>| matches!(r, Err(AppError::Invalid(_)));
        assert!(refused(move_items(
            &mut conn,
            &ids,
            Some(&p.id),
            Some(&foreign.id)
        )));
        assert!(refused(move_items(&mut conn, &ids, None, Some(&ch.id))));
        assert!(matches!(
            move_items(&mut conn, &ids, Some(&p.id), Some("missing")),
            Err(AppError::NotFound)
        ));
        assert_eq!(
            get(&conn, &item.id).unwrap().chapter_id.as_deref(),
            Some(ch.id.as_str()),
            "a refused move changes nothing"
        );
        // A reader save takes the same check.
        assert!(save_passage(&mut conn, "missing", 1, "x", Some(&other.id), Some(&ch.id)).is_err());
        assert!(matches!(
            save_passage(&mut conn, "missing", 1, "x", None, Some(&ch.id)),
            Err(AppError::Invalid(_))
        ));

        // Another project without a folder clears it, with a folder of that project sets it.
        move_items(&mut conn, &ids, Some(&other.id), None).unwrap();
        assert_eq!(get(&conn, &item.id).unwrap().chapter_id, None);
        move_items(&mut conn, &ids, Some(&other.id), Some(&foreign.id)).unwrap();
        assert_eq!(
            get(&conn, &item.id).unwrap().chapter_id.as_deref(),
            Some(foreign.id.as_str())
        );

        projects::delete_chapter(&conn, &foreign.id).unwrap();
        let after = get(&conn, &item.id).unwrap();
        assert_eq!(after.chapter_id, None);
        assert_eq!(after.project_id.as_deref(), Some(other.id.as_str()));
        projects::delete_project(&conn, &other.id).unwrap();
        assert_eq!(get(&conn, &item.id).unwrap().project_id, None);
    }

    #[test]
    fn tags_are_shared_normalized_and_merge_on_rename() {
        let mut conn = test_conn();
        let (_, _, msg) = setup(&conn);
        let a = save_reply(&mut conn, &msg).unwrap();
        let b = save_selection(&mut conn, &msg, "It fell later.", &[2]).unwrap();
        let both = [a.id.clone(), b.id.clone()];

        tag_items(
            &mut conn,
            &both,
            &["Ørret".into(), "  methods ".into()],
            &[],
            None,
        )
        .unwrap();
        // Another spelling of the same tag is the same tag.
        tag_items(
            &mut conn,
            &[a.id.clone()],
            &["ørret".into(), "ØRRET".into()],
            &[],
            None,
        )
        .unwrap();
        let tags = list_tags(&conn).unwrap();
        assert_eq!(tags.len(), 2);
        let trout = tags.iter().find(|t| t.name == "Ørret").unwrap().clone();
        assert_eq!(trout.item_count, 2);
        assert_ne!(tags[0].color, tags[1].color);
        assert!(
            list(&conn, &SavedFilter::All)
                .unwrap()
                .iter()
                .all(|i| i.tags.len() == 2)
        );

        tag_items(&mut conn, &[b.id.clone()], &[], &[trout.id.clone()], None).unwrap();
        assert_eq!(get(&conn, &b.id).unwrap().tags.len(), 1);

        assert!(tag_items(&mut conn, &both, &["   ".into()], &[], None).is_err());
        assert!(tag_items(&mut conn, &both, &["x".repeat(41)], &[], None).is_err());
        assert!(matches!(
            tag_items(&mut conn, &["missing".into()], &["new".into()], &[], None),
            Err(AppError::NotFound)
        ));
        assert_eq!(
            list_tags(&conn).unwrap().len(),
            2,
            "a failed call makes no tag"
        );

        // Renaming "methods" to a name that exists merges it into Ørret. a keeps one link.
        let methods = tags.iter().find(|t| t.name == "methods").unwrap();
        rename_tag(&mut conn, &methods.id, "ørret").unwrap();
        let tags = list_tags(&conn).unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!((tags[0].name.as_str(), tags[0].item_count), ("Ørret", 2));
        assert_eq!(get(&conn, &a.id).unwrap().tags.len(), 1);
        assert_eq!(get(&conn, &b.id).unwrap().tags.len(), 1);

        rename_tag(&mut conn, &tags[0].id, "Trout").unwrap();
        set_tag_color(&conn, &tags[0].id, "blue").unwrap();
        let tag = &list_tags(&conn).unwrap()[0];
        assert_eq!((tag.name.as_str(), tag.color.as_str()), ("Trout", "blue"));
        assert!(set_tag_color(&conn, &tag.id, "teal").is_err());

        delete_tag(&conn, &tag.id).unwrap();
        assert!(get(&conn, &a.id).unwrap().tags.is_empty());
        assert!(matches!(
            delete_tag(&conn, &tag.id),
            Err(AppError::NotFound)
        ));
    }

    #[test]
    fn a_chosen_colour_is_for_new_tags_only() {
        let mut conn = test_conn();
        let (_, _, msg) = setup(&conn);
        let item = save_reply(&mut conn, &msg).unwrap();
        let ids = [item.id.clone()];
        let color_of = |conn: &Connection, name: &str| {
            list_tags(conn)
                .unwrap()
                .into_iter()
                .find(|t| t.name == name)
                .unwrap()
                .color
        };

        tag_items(&mut conn, &ids, &["Plankton".into()], &[], Some("pink")).unwrap();
        assert_eq!(color_of(&conn, "Plankton"), "pink");
        // The tag exists now, so asking for another colour leaves it as it is.
        tag_items(&mut conn, &ids, &["plankton".into()], &[], Some("blue")).unwrap();
        assert_eq!(color_of(&conn, "Plankton"), "pink");
        // An unknown colour is refused and nothing is made.
        assert!(tag_items(&mut conn, &ids, &["Algae".into()], &[], Some("teal")).is_err());
        assert_eq!(list_tags(&conn).unwrap().len(), 1);
    }

    #[test]
    fn used_is_marked_and_cleared_and_keeps_the_first_date() {
        let mut conn = test_conn();
        let (_, _, msg) = setup(&conn);
        let item = save_reply(&mut conn, &msg).unwrap();
        assert_eq!(item.used_at, None);
        let ids = [item.id.clone()];
        set_used(&mut conn, &ids, true).unwrap();
        let first = get(&conn, &item.id).unwrap().used_at;
        assert!(first.is_some());
        set_used(&mut conn, &ids, true).unwrap();
        assert_eq!(get(&conn, &item.id).unwrap().used_at, first);
        set_used(&mut conn, &ids, false).unwrap();
        assert_eq!(get(&conn, &item.id).unwrap().used_at, None);
        assert!(matches!(
            set_used(&mut conn, &["missing".into()], true),
            Err(AppError::NotFound)
        ));
    }

    #[test]
    fn squash_ignores_case_and_line_breaks() {
        assert_eq!(squash("Growth\n  rose  Fast"), "growth rose fast");
    }

    #[test]
    fn squash_reads_scripts_as_the_reader_text_layer_does() {
        assert_eq!(squash("1.1 × 10⁷ gC km⁻²"), squash("1.1 × 107 gC km−2"));
        assert_eq!(squash("NO₃⁻ and Ca²⁺"), squash("NO3− and Ca2+"));
    }
}
