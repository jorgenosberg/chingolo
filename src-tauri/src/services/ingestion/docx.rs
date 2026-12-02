//! DOCX text: paragraphs from word/document.xml, title and author from docProps/core.xml.
//! DOCX has no pages, so passages are located by their order only.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use super::Extraction;
use super::meta;
use super::script::{Script, looks_like_r, symbol_font_code, to_script};
use super::segment::{Block, Join};
use crate::error::{AppError, Result};
use crate::persistence::library::Extracted;

/// A real document.xml is a few MB. Anything near this is a zip bomb or garbage.
const MAX_XML_BYTES: u64 = 200 * 1024 * 1024;

fn read_entry(zip: &mut ZipArchive<File>, name: &str) -> Result<Option<String>> {
    let Ok(entry) = zip.by_name(name) else {
        return Ok(None);
    };
    let mut s = String::new();
    entry
        .take(MAX_XML_BYTES + 1)
        .read_to_string(&mut s)
        .map_err(|_| AppError::Invalid("This Word file is damaged.".into()))?;
    if s.len() as u64 > MAX_XML_BYTES {
        return Err(AppError::Invalid(
            "This Word file is too large to read.".into(),
        ));
    }
    Ok(Some(s))
}

fn bad_xml<E>(_: E) -> AppError {
    AppError::Invalid("This Word file is damaged.".into())
}

/// Appends the text of an entity reference such as `&amp;` or `&#233;`.
fn push_ref(out: &mut String, r: &quick_xml::events::BytesRef) {
    match r.as_ref() {
        "amp" => out.push('&'),
        "lt" => out.push('<'),
        "gt" => out.push('>'),
        "quot" => out.push('"'),
        "apos" => out.push('\''),
        _ => {
            if let Ok(Some(c)) = r.resolve_char_ref() {
                out.push(c);
            }
        }
    }
}

struct Paragraph {
    text: String,
    is_title: bool,
    /// Program code: a code paragraph style, or text set in a monospace font.
    code: bool,
}

/// One element of an equation (Office Math), enough to read it back as text.
#[derive(Default)]
struct MathNode {
    name: String,
    text: String,
    attrs: Vec<(String, String)>,
    kids: Vec<MathNode>,
}

fn attrs_of(e: &quick_xml::events::BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| {
            (
                a.key.local_name().as_ref().to_string(),
                a.value.as_ref().to_string(),
            )
        })
        .collect()
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Reads an equation element up to its end tag.
fn read_math(reader: &mut Reader<&[u8]>, root: &str) -> Result<MathNode> {
    let mut stack = vec![MathNode {
        name: root.into(),
        ..Default::default()
    }];
    loop {
        match reader.read_event().map_err(bad_xml)? {
            Event::Start(e) => stack.push(MathNode {
                name: e.name().as_ref().to_string(),
                attrs: attrs_of(&e),
                ..Default::default()
            }),
            Event::Empty(e) => {
                let node = MathNode {
                    name: e.name().as_ref().to_string(),
                    attrs: attrs_of(&e),
                    ..Default::default()
                };
                if let Some(top) = stack.last_mut() {
                    top.kids.push(node);
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if let Some(top) = stack.last_mut() {
                    push_ref(&mut top.text, &r);
                }
            }
            Event::End(_) => {
                let done = stack.pop().ok_or_else(|| bad_xml(()))?;
                match stack.last_mut() {
                    Some(parent) => parent.kids.push(done),
                    None => return Ok(done),
                }
            }
            Event::Eof => return Err(bad_xml(())),
            _ => {}
        }
    }
}

fn part(n: &MathNode, name: &str) -> String {
    n.kids
        .iter()
        .find(|k| k.name == name)
        .map(math_text_of_kids)
        .unwrap_or_default()
}

fn math_text_of_kids(n: &MathNode) -> String {
    n.kids.iter().map(math_text).collect()
}

/// Puts `arg` after `base` as a super or subscript: Unicode when every character has a form,
/// else `^x`, `_x` or `^(x y)`.
fn with_script(base: String, arg: String, script: Script) -> String {
    if arg.is_empty() {
        return base;
    }
    if let Some(m) = to_script(&arg, script) {
        return base + &m;
    }
    let mark = if script == Script::Super { '^' } else { '_' };
    if arg.chars().all(char::is_alphanumeric) {
        format!("{base}{mark}{arg}")
    } else {
        format!("{base}{mark}({arg})")
    }
}

fn wrap(s: String) -> String {
    if s.chars().all(|c| c.is_alphanumeric() || c == '.') {
        s
    } else {
        format!("({s})")
    }
}

/// An equation as plain text: fractions as a/b, roots as √, sums with limits, scripts as
/// Unicode. Enough for search and for a reader to follow, not a typeset copy.
fn math_text(n: &MathNode) -> String {
    match n.name.as_str() {
        "m:t" => n.text.clone(),
        "m:sSup" => with_script(part(n, "m:e"), part(n, "m:sup"), Script::Super),
        "m:sSub" => with_script(part(n, "m:e"), part(n, "m:sub"), Script::Sub),
        "m:sSubSup" => with_script(
            with_script(part(n, "m:e"), part(n, "m:sub"), Script::Sub),
            part(n, "m:sup"),
            Script::Super,
        ),
        "m:f" => format!("{}/{}", wrap(part(n, "m:num")), wrap(part(n, "m:den"))),
        "m:rad" => {
            let deg = part(n, "m:deg");
            let root = if deg.is_empty() {
                "√".to_string()
            } else {
                with_script(String::new(), deg, Script::Super) + "√"
            };
            format!("{root}{}", wrap(part(n, "m:e")))
        }
        "m:nary" => {
            let chr = n
                .kids
                .iter()
                .find(|k| k.name == "m:naryPr")
                .and_then(|pr| pr.kids.iter().find(|k| k.name == "m:chr"))
                .and_then(|c| attr(&c.attrs, "val"))
                .unwrap_or("∫")
                .to_string();
            let head = with_script(
                with_script(chr, part(n, "m:sub"), Script::Sub),
                part(n, "m:sup"),
                Script::Super,
            );
            format!("{head} {}", part(n, "m:e"))
        }
        "m:d" => {
            let chr = |name: &str, default: &str| {
                n.kids
                    .iter()
                    .find(|k| k.name == "m:dPr")
                    .and_then(|pr| pr.kids.iter().find(|k| k.name == name))
                    .and_then(|c| attr(&c.attrs, "val"))
                    .unwrap_or(default)
                    .to_string()
            };
            let parts: Vec<String> = n
                .kids
                .iter()
                .filter(|k| k.name == "m:e")
                .map(math_text_of_kids)
                .collect();
            format!(
                "{}{}{}",
                chr("m:begChr", "("),
                parts.join(&chr("m:sepChr", "|")),
                chr("m:endChr", ")")
            )
        }
        "m:func" => format!("{} {}", part(n, "m:fName"), part(n, "m:e")),
        "m:limLow" => with_script(part(n, "m:e"), part(n, "m:lim"), Script::Sub),
        "m:limUpp" => with_script(part(n, "m:e"), part(n, "m:lim"), Script::Super),
        name if name.ends_with("Pr") => String::new(),
        _ => math_text_of_kids(n),
    }
}

/// Paragraph being read.
#[derive(Default)]
struct Par {
    text: String,
    is_title: bool,
    code_style: bool,
    /// Characters in the paragraph, and how many are in a monospace font.
    chars: usize,
    mono: usize,
}

/// Run being read.
#[derive(Default)]
struct Run {
    text: String,
    script: Option<Script>,
    mono: bool,
}

impl Par {
    fn end_run(&mut self, run: Run) {
        let text = match run.script {
            Some(s) => to_script(&run.text, s)
                .unwrap_or_else(|| with_script(String::new(), run.text.clone(), s)),
            None => run.text,
        };
        let n = text.chars().count();
        self.chars += n;
        if run.mono {
            self.mono += n;
        }
        self.text.push_str(&text);
    }

    fn finish(self) -> Option<Paragraph> {
        let code = self.code_style || (self.chars >= 3 && self.mono * 5 >= self.chars * 4);
        let text = if code {
            self.text.replace('\t', "    ").trim_end().to_string()
        } else {
            self.text.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        (!text.trim().is_empty()).then_some(Paragraph {
            text,
            is_title: self.is_title,
            code,
        })
    }
}

const MONO_FONTS: [&str; 7] = [
    "courier",
    "consolas",
    "menlo",
    "monaco",
    "mono",
    "lucida console",
    "inconsolata",
];

/// Paragraph and run properties, which Word writes as empty or open elements alike.
fn properties(name: &str, attrs: &[(String, String)], par: &mut Par, run: &mut Run) {
    let val = attr(attrs, "val").unwrap_or("").to_ascii_lowercase();
    match name {
        "w:pStyle" => {
            par.is_title |= val == "title";
            par.code_style |= ["code", "source", "verbatim", "listing", "preformatted"]
                .iter()
                .any(|m| val.contains(m));
        }
        "w:vertAlign" => {
            run.script = match val.as_str() {
                "superscript" => Some(Script::Super),
                "subscript" => Some(Script::Sub),
                _ => None,
            };
        }
        "w:rFonts" => {
            let font = ["ascii", "hAnsi", "cs"]
                .iter()
                .find_map(|k| attr(attrs, k))
                .unwrap_or("")
                .to_ascii_lowercase();
            run.mono |= MONO_FONTS.iter().any(|m| font.contains(m));
        }
        _ => {}
    }
}

fn paragraphs(xml: &str) -> Result<Vec<Paragraph>> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let (mut par, mut run, mut in_t) = (Par::default(), Run::default(), false);
    loop {
        match reader.read_event().map_err(bad_xml)? {
            Event::Start(e) => match e.name().as_ref() {
                "w:t" => in_t = true,
                "w:r" => run = Run::default(),
                "w:p" => par = Par::default(),
                "m:oMath" => {
                    let math = read_math(&mut reader, "m:oMath")?;
                    par.text.push_str(&math_text(&math));
                }
                name => properties(name, &attrs_of(&e), &mut par, &mut run),
            },
            Event::Empty(e) => match e.name().as_ref() {
                "w:tab" => run.text.push('\t'),
                "w:br" | "w:cr" => run.text.push('\n'),
                "w:sym" => {
                    let a = attrs_of(&e);
                    let code = attr(&a, "char").and_then(|c| u32::from_str_radix(c, 16).ok());
                    if let Some(c) = code.and_then(|c| symbol_font_code(attr(&a, "font")?, c)) {
                        run.text.push(c);
                    }
                }
                name => properties(name, &attrs_of(&e), &mut par, &mut run),
            },
            Event::Text(t) if in_t => run.text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_t => push_ref(&mut run.text, &r),
            Event::End(e) => match e.name().as_ref() {
                "w:t" => in_t = false,
                "w:r" => par.end_run(std::mem::take(&mut run)),
                "w:p" => {
                    out.extend(std::mem::take(&mut par).finish());
                    run = Run::default();
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// Text of the first element with this local name (core.xml has one of each).
fn first_element_text(xml: &str, name: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    let (mut inside, mut out) = (false, String::new());
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) if e.local_name().as_ref() == name => inside = true,
            Event::Text(t) if inside => out.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if inside => push_ref(&mut out, &r),
            Event::End(e) if inside && e.local_name().as_ref() == name => break,
            Event::Eof => break,
            _ => {}
        }
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// Paragraphs as blocks. Code paragraphs in a row become one fenced block.
fn blocks_of(paras: &[Paragraph]) -> Vec<Block> {
    let block = |text: String| Block {
        page: 0,
        text,
        rect: None,
        font_size: 0.0,
        join: Join::Newline,
    };
    let mut out = Vec::with_capacity(paras.len());
    let mut i = 0;
    while i < paras.len() {
        if !paras[i].code {
            out.push(block(paras[i].text.clone()));
            i += 1;
            continue;
        }
        let end = i + paras[i..].iter().take_while(|p| p.code).count();
        let run = &paras[i..end];
        let lang = if looks_like_r(run.iter().map(|p| p.text.as_str())) {
            "r"
        } else {
            ""
        };
        for (n, p) in run.iter().enumerate() {
            let mut text = p.text.clone();
            if n == 0 {
                text = format!("```{lang}\n{text}");
            }
            if n + 1 == run.len() {
                text.push_str("\n```");
            }
            out.push(block(text));
        }
        i = end;
    }
    out
}

pub fn extract(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Extraction> {
    let file =
        File::open(path).map_err(|e| AppError::Invalid(format!("Couldn't open this file: {e}")))?;
    let mut zip = ZipArchive::new(file)
        .map_err(|_| AppError::Invalid("This file couldn't be read as a Word document.".into()))?;
    let body = read_entry(&mut zip, "word/document.xml")?.ok_or_else(|| {
        AppError::Invalid("This file couldn't be read as a Word document.".into())
    })?;
    if cancelled() {
        return Err(AppError::Cancelled);
    }
    let paras = paragraphs(&body)?;
    let core = read_entry(&mut zip, "docProps/core.xml")?.unwrap_or_default();

    let title = first_element_text(&core, "title")
        .and_then(|t| meta::clean_title(&t))
        .or_else(|| {
            paras
                .iter()
                .find(|p| p.is_title)
                .and_then(|p| meta::clean_title(&p.text))
        });
    let authors = first_element_text(&core, "creator")
        .map(|a| meta::split_authors(&a))
        .unwrap_or_default();
    let head: String = paras
        .iter()
        .take(30)
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let blocks = blocks_of(&paras);
    Ok(Extraction {
        pages: vec![],
        blocks,
        meta: Extracted {
            title,
            authors,
            doi: meta::find_doi(
                &head,
                &path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            ..Default::default()
        },
        unreadable_pages: 0,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn make_docx(dir: &Path, document: &str, core: Option<&str>) -> std::path::PathBuf {
        let path = dir.join("t.docx");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(document.as_bytes()).unwrap();
        if let Some(core) = core {
            zip.start_file("docProps/core.xml", opts).unwrap();
            zip.write_all(core.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

    #[test]
    fn reads_paragraphs_entities_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let doc = format!(
            r#"<w:document {W}><w:body>
              <w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Algae and Ærø</w:t></w:r></w:p>
              <w:p><w:r><w:t xml:space="preserve">Fish &amp; </w:t></w:r><w:r><w:t>chips</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>&#233;t&#xE9;</w:t></w:r></w:p>
              <w:p></w:p>
              <w:p><w:r><w:t>See doi:10.1016/j.hal.2022.102310.</w:t></w:r></w:p>
            </w:body></w:document>"#
        );
        let core = r#"<cp:coreProperties xmlns:cp="x" xmlns:dc="y"><dc:title>Microsoft Word - draft.doc</dc:title><dc:creator>A. Author; B. Other</dc:creator></cp:coreProperties>"#;
        let path = make_docx(dir.path(), &doc, Some(core));
        let out = extract(&path, &|| false).unwrap();
        let texts: Vec<_> = out.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Algae and Ærø",
                "Fish & chips été",
                "See doi:10.1016/j.hal.2022.102310."
            ]
        );
        assert!(out.pages.is_empty() && out.blocks.iter().all(|b| b.page == 0 && b.rect.is_none()));
        // the property title is a leftover file name, so the Title-styled paragraph wins
        assert_eq!(out.meta.title.as_deref(), Some("Algae and Ærø"));
        assert_eq!(out.meta.authors, ["A. Author", "B. Other"]);
        assert_eq!(out.meta.doi.as_deref(), Some("10.1016/j.hal.2022.102310"));
    }

    #[test]
    fn scripts_symbols_and_equations_are_kept_as_unicode_text() {
        let dir = tempfile::tempdir().unwrap();
        let sup = |t: &str| {
            format!(r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>{t}</w:t></w:r>"#)
        };
        let doc = format!(
            r#"<w:document {W} xmlns:m="m"><w:body>
              <w:p><w:r><w:t>Density 1.1 × 10</w:t></w:r>{} <w:r><w:t xml:space="preserve"> cells L</w:t></w:r>{}</w:p>
              <w:p><w:r><w:t>Key size d</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="subscript"/></w:rPr><w:t>model</w:t></w:r><w:r><w:t xml:space="preserve"> and </w:t></w:r><w:r><w:sym w:font="Symbol" w:char="F061"/></w:r></w:p>
              <w:p><m:oMath><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup><m:r><m:t>+</m:t></m:r><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b+c</m:t></m:r></m:den></m:f></m:oMath></w:p>
              <w:p><m:oMathPara><m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>x</m:t></m:r></m:e></m:nary></m:oMath></m:oMathPara></w:p>
            </w:body></w:document>"#,
            sup("6"),
            sup("−1"),
        );
        let path = make_docx(dir.path(), &doc, None);
        let out = extract(&path, &|| false).unwrap();
        let texts: Vec<_> = out.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Density 1.1 × 10⁶ cells L⁻¹",
                "Key size d_model and α",
                "x²+a/(b+c)",
                "∑ᵢ₌₁ⁿ x"
            ]
        );
    }

    #[test]
    fn code_paragraphs_are_fenced_and_keep_their_indent() {
        let dir = tempfile::tempdir().unwrap();
        let code = |t: &str| {
            format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Code"/></w:pPr><w:r><w:t xml:space="preserve">{t}</w:t></w:r></w:p>"#
            )
        };
        let mono = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Courier New"/></w:rPr><w:t>print(x)</w:t></w:r></w:p>"#;
        let doc = format!(
            r#"<w:document {W}><w:body>
              <w:p><w:r><w:t>Fit it like this:</w:t></w:r></w:p>
              {}{}{}
              <w:p><w:r><w:t>Then check it.</w:t></w:r></w:p>
              {mono}
            </w:body></w:document>"#,
            code("fit &lt;- function(x) {"),
            code("    lm(y ~ x)"),
            code("}"),
        );
        let path = make_docx(dir.path(), &doc, None);
        let out = extract(&path, &|| false).unwrap();
        let texts: Vec<_> = out.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Fit it like this:",
                "```r\nfit <- function(x) {",
                "    lm(y ~ x)",
                "}\n```",
                "Then check it.",
                "```\nprint(x)\n```"
            ]
        );
    }

    #[test]
    fn empty_document_has_no_blocks_and_junk_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = make_docx(
            dir.path(),
            &format!(r#"<w:document {W}><w:body/></w:document>"#),
            None,
        );
        assert!(extract(&path, &|| false).unwrap().blocks.is_empty());

        let junk = dir.path().join("junk.docx");
        std::fs::write(&junk, b"not a zip").unwrap();
        assert!(
            extract(&junk, &|| false)
                .unwrap_err()
                .to_string()
                .contains("Word document")
        );

        let no_body = dir.path().join("nobody.docx");
        let mut zip = zip::ZipWriter::new(File::create(&no_body).unwrap());
        zip.start_file("other.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        assert!(extract(&no_body, &|| false).is_err());
        assert!(matches!(extract(&path, &|| true), Err(AppError::Cancelled)));
    }
}
