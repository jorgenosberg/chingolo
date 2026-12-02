use tauri::State;
use tauri::ipc::Channel;

use crate::commands::settings::pick_provider;
use crate::domain::library::Scope;
use crate::domain::{Conversation, ConversationFilter, Message, MessageHit};
use crate::error::{AppError, CmdResult};
use crate::persistence::chat as repo;
use crate::persistence::settings;
use crate::services::chat::{self, ChatEvent, SendResult};
use crate::services::usage_counts::{self, Event};
use crate::state::AppState;

/// Opens a page from web search in the default browser. Only plain http(s) links, since the
/// text comes from a provider's search results and the webview must not navigate to it itself.
#[tauri::command]
#[specta::specta]
pub fn open_web_link(url: String) -> CmdResult<()> {
    let ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    if !ok {
        return Err(AppError::Invalid("That isn't a link the app can open.".into()).into());
    }
    std::process::Command::new("open")
        .arg(&url)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Couldn't open the link: {e}")))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn list_conversations(
    state: State<'_, AppState>,
    filter: ConversationFilter,
) -> CmdResult<Vec<Conversation>> {
    Ok(state
        .db
        .call(move |c| repo::list_conversations(c, &filter))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn search_messages(
    state: State<'_, AppState>,
    query: String,
) -> CmdResult<Vec<MessageHit>> {
    Ok(state
        .db
        .call(move |c| repo::search_messages(c, &query, 3, 40))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_conversation(
    state: State<'_, AppState>,
    project_id: Option<String>,
    chapter_id: Option<String>,
) -> CmdResult<Conversation> {
    let provider = pick_provider(&state).await?;
    Ok(state
        .db
        .call(move |c| {
            let model = settings::get(c, "default_model")?;
            repo::create_conversation(
                c,
                project_id.as_deref(),
                chapter_id.as_deref(),
                &provider,
                model.as_deref(),
            )
        })
        .await?)
}

/// Keeps the unsent text of a conversation, so it comes back after a restart.
#[tauri::command]
#[specta::specta]
pub async fn set_conversation_draft(
    state: State<'_, AppState>,
    id: String,
    text: String,
) -> CmdResult<()> {
    Ok(state
        .db
        .call(move |c| repo::set_draft(c, &id, &text))
        .await?)
}

/// Removes a conversation the user left without writing anything. Returns whether it was removed.
#[tauri::command]
#[specta::specta]
pub async fn discard_empty_conversation(state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    Ok(state
        .db
        .call(move |c| repo::delete_if_empty(c, &id))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn rename_conversation(
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> CmdResult<Conversation> {
    Ok(state
        .db
        .call(move |c| repo::rename_conversation(c, &id, &title))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn archive_conversation(
    state: State<'_, AppState>,
    id: String,
    archived: bool,
) -> CmdResult<Conversation> {
    Ok(state
        .db
        .call(move |c| repo::set_archived(c, &id, archived))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_conversation_model(
    state: State<'_, AppState>,
    id: String,
    provider: String,
    model_id: String,
) -> CmdResult<Conversation> {
    state.providers.get(&provider)?;
    Ok(state
        .db
        .call(move |c| repo::set_model(c, &id, &provider, &model_id))
        .await?)
}

/// Chooses what a conversation may read. `None` goes back to the default.
#[tauri::command]
#[specta::specta]
pub async fn set_conversation_scope(
    state: State<'_, AppState>,
    id: String,
    scope: Option<Scope>,
) -> CmdResult<Conversation> {
    let bucket = match &scope {
        None => "default",
        Some(Scope::Project) => "project",
        Some(Scope::Library) => "library",
        Some(Scope::Documents { .. }) => "documents",
        Some(Scope::General { web: false }) => "general",
        Some(Scope::General { web: true }) => "general_web",
    };
    Ok(state
        .db
        .call(move |c| {
            let conv = repo::change_scope(c, &id, scope)?;
            usage_counts::count_conn(c, Event::ScopeChosen, "", "", bucket);
            Ok(conv)
        })
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_conversation(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    Ok(state
        .db
        .call(move |c| repo::delete_conversation(c, &id))
        .await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_messages(
    state: State<'_, AppState>,
    conversation_id: String,
) -> CmdResult<Vec<Message>> {
    Ok(state
        .db
        .call(move |c| repo::list_messages(c, &conversation_id))
        .await?)
}

/// Saves the user's message, then streams the reply over `on_event`.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
    on_event: Channel<ChatEvent>,
) -> CmdResult<SendResult> {
    Ok(chat::send(&state, conversation_id, content, on_event).await?)
}

#[tauri::command]
#[specta::specta]
pub fn cancel_generation(state: State<'_, AppState>, message_id: String) -> bool {
    state.generations.cancel(&message_id)
}

/// Copies a conversation (up to `from_message_id`, or all of it) into a new one.
#[tauri::command]
#[specta::specta]
pub async fn fork_conversation(
    state: State<'_, AppState>,
    id: String,
    from_message_id: Option<String>,
) -> CmdResult<Conversation> {
    Ok(state
        .db
        .call(move |c| {
            let bucket = warned_bucket(c, &id);
            let conv = repo::fork_conversation(c, &id, from_message_id.as_deref())?;
            usage_counts::count_conn(c, Event::ForkUsed, "", "", bucket);
            Ok(conv)
        })
        .await?)
}

/// Returns a handoff note written by the conversation's model. Nothing is saved.
#[tauri::command]
#[specta::specta]
pub async fn summarize_for_handoff(state: State<'_, AppState>, id: String) -> CmdResult<String> {
    let counted = id.clone();
    let note = chat::handoff_summary(&state, id).await?;
    let _ = state
        .db
        .call(move |c| {
            let bucket = warned_bucket(c, &counted);
            usage_counts::count_conn(c, Event::HandoffUsed, "", "", bucket);
            Ok(())
        })
        .await;
    Ok(note)
}

/// Whether a context warning had shown in the conversation, for the fork and hand off counts.
fn warned_bucket(c: &rusqlite::Connection, conversation_id: &str) -> &'static str {
    if usage_counts::was_warned(c, conversation_id) {
        "after_warning"
    } else {
        "no_warning"
    }
}
