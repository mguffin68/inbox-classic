//! Message > Advanced > Inspect Message: a message's parts as the Message Inspector shows them. The tree comes from the
//! copy in the store (pe-mime's outline, with where each part lies in it, attached messages opened too), numbered as
//! IMAP numbers parts (RFC 3501 6.4.5); the server's own BODYSTRUCTURE, fetched when the window opens, is shown as
//! the server sent it (Wire) and compared with the copy. Everything here comes from mail: every string is made safe
//! to show ([`crate::view::shown_text`]), nothing is rendered, the apps only lay it out.

use std::collections::HashMap;
use std::fmt::Write as _;

use pe_i18n::{Text, tr, tr_args};
use pe_imap::{BodyStructure, Token};
use pe_mime::outline::{self, Part};

/// The most of a part's content the inspector shows (Raw or Decoded)
pub const MAX_CONTENT: usize = 1024 * 1024;
/// The most bytes of a binary part shown as hex
const MAX_HEX: usize = 64 * 1024;
/// How deep attached messages are opened
const MAX_MESSAGES: usize = 8;
/// The longest line mail may have (RFC 5322 2.1.1), without its line break
const MAX_LINE: usize = 998;
/// How much of a value a row shows
const MAX_VALUE: usize = 200;

/// What a part is, for its colour and icon
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Multipart,
    Message,
    Text,
    Image,
    Audio,
    Video,
    Application,
    Other,
}

impl PartKind {
    fn of(content_type: &str) -> Self {
        match content_type.split('/').next().unwrap_or_default() {
            "multipart" => PartKind::Multipart,
            "message" => PartKind::Message,
            "text" => PartKind::Text,
            "image" => PartKind::Image,
            "audio" => PartKind::Audio,
            "video" => PartKind::Video,
            "application" => PartKind::Application,
            _ => PartKind::Other,
        }
    }
}

/// How bad a problem is
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Level {
    #[default]
    None,
    /// Worth knowing, not wrong
    Note,
    /// Against the standards, or a client may read it differently
    Warning,
}

/// One part, a row of the outline
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InspectPart {
    /// Its IMAP part number, "1.2"; empty for a message whose body is a multipart (the whole one, or an attached
    /// one's), which has none of its own
    pub section: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// `type/subtype`, lower case
    pub content_type: String,
    pub kind: Option<PartKind>,
    /// Content-Transfer-Encoding, lower case, `7bit` when it says none
    pub encoding: String,
    /// The bytes of its body in this copy
    pub size: u64,
    /// Its parameters, disposition, file name and Content-ID in a line: `charset utf-8, attachment "a.pdf"`
    pub details: String,
    /// The worst of its problems
    pub level: Level,
    /// Its lines in the source (counted from 0): where its headers start, where its body starts, where it ends (the
    /// line after its last)
    pub header_line: usize,
    pub body_line: usize,
    pub end_line: usize,
    /// The FETCH names of its body and of its headers: `BODY[1.2]` and `BODY[1.2.MIME]`, `BODY[TEXT]` and
    /// `BODY[HEADER]` for a message
    pub fetch_body: String,
    pub fetch_headers: String,
    /// What a screen reader says: "1.2, image/png, base64, 12 KB, 1 problem"
    pub spoken: String,
    /// Where it is in the source: its headers, its body, its end (bytes)
    start: usize,
    body: usize,
    end: usize,
    /// A message: the whole one or an attached one, whose headers are a message's
    message: bool,
    params: Vec<(String, String)>,
    disposition: String,
    /// Its Content-ID, without the angle brackets
    content_id: Option<String>,
    /// An attached message's subject and sender, for its details
    summary: Option<String>,
}

/// One problem of a part
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub part: usize,
    pub level: Level,
    pub text: String,
}

/// How a piece of a line looks
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStyle {
    Plain,
    /// Brackets and spaces
    Punctuation,
    String,
    Number,
    Nil,
    /// The name of a BODYSTRUCTURE field, not part of what the server sent (Wire's hints)
    Hint,
    /// A header field's name
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: RunStyle,
}

/// A line of Wire or Headers
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// The part it belongs to
    pub part: Option<usize>,
    /// What the gutter shows: the part number where a part starts (Wire), the line number in the source (Headers)
    pub label: String,
    pub runs: Vec<Run>,
}

impl Line {
    fn push(&mut self, text: impl Into<String>, style: RunStyle) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.style == style => last.text.push_str(&text),
            _ => self.runs.push(Run { text, style }),
        }
    }

    /// The line's text, its hints with it or without
    pub fn text(&self, hints: bool) -> String {
        self.runs
            .iter()
            .filter(|r| hints || r.style != RunStyle::Hint)
            .map(|r| r.text.as_str())
            .collect()
    }
}

/// The server's BODYSTRUCTURE of a message, as far as it is fetched
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Wire {
    /// Not asked for yet
    #[default]
    None,
    Fetching,
    /// The tokens of its list
    Fetched(Vec<Token>),
    /// Why it could not be fetched
    Failed(String),
}

/// What the Message Inspector shows of a message
#[derive(Debug, Clone, Default)]
pub struct Inspection {
    /// Its window's title
    pub title: String,
    pub parts: Vec<InspectPart>,
    pub problems: Vec<Problem>,
    /// The source as View Source shows it (line breaks `\r\n`, made safe, cut short past 4 MB)
    pub source_text: String,
    /// The server's BODYSTRUCTURE, its lines (empty until it is fetched)
    pub wire: Vec<Line>,
    /// The server's BODYSTRUCTURE in one line, as Copy BODYSTRUCTURE copies it
    pub wire_text: Option<String>,
    /// Where the fetch of the server's BODYSTRUCTURE is: "Fetching the server's BODYSTRUCTURE…" or why it failed;
    /// empty once it is here
    pub wire_state: String,
    /// The UID FETCH of the message, for its parts' ready commands
    pub uid: u64,
    /// The message
    source: Vec<u8>,
}

impl Inspection {
    /// What the problems button says: "No problems", "2 problems"
    pub fn problems_label(&self) -> String {
        match self.problems.len() {
            0 => tr(Text::InspectNoProblems),
            count => tr_args(Text::InspectProblemCount, &[("count", (count as i64).into())]),
        }
    }

    /// The ready command that fetches part `index`'s body: `UID FETCH 4127 (BODY.PEEK[1.2])`
    pub fn fetch_command(&self, index: usize) -> String {
        let Some(part) = self.parts.get(index) else {
            return String::new();
        };
        let section = part.fetch_body.trim_start_matches("BODY");
        format!("UID FETCH {} (BODY.PEEK{section})", self.uid)
    }

    /// The header lines of part `index` (a message's header, or a part's MIME header), each with its line number
    pub fn headers(&self, index: usize) -> Vec<Line> {
        let source = self.source.as_slice();
        let Some(part) = self.parts.get(index) else {
            return Vec::new();
        };
        let block = &source[part.start.min(source.len())..part.body.min(source.len())];
        let text = String::from_utf8_lossy(block);
        let mut lines = Vec::new();
        for (n, raw) in text.split('\n').enumerate() {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            if raw.is_empty() && n > 0 {
                break;
            }
            let shown = crate::view::shown_text(raw);
            let mut line = Line {
                part: Some(index),
                label: (part.header_line + n + 1).to_string(),
                runs: Vec::new(),
            };
            match shown.split_once(':') {
                Some((name, value)) if !name.starts_with([' ', '\t']) && !name.is_empty() => {
                    line.push(format!("{name}:"), RunStyle::Name);
                    line.push(value, RunStyle::Plain);
                }
                _ => line.push(shown, RunStyle::Plain),
            }
            lines.push(line);
        }
        lines
    }

    /// The content of part `index` to read in the inspector: its body as it is in the message, or decoded (text in
    /// its charset, anything else as hex), at most [`MAX_CONTENT`]; and a line about it ("BINARY[1.2], 9,065 bytes,
    /// image/png")
    pub fn content(&self, index: usize, decoded: bool) -> (String, String) {
        let source = self.source.as_slice();
        let Some(part) = self.parts.get(index) else {
            return Default::default();
        };
        let body = &source[part.body.min(source.len())..part.end.min(source.len())];
        if !decoded || matches!(part.kind, Some(PartKind::Message | PartKind::Multipart)) {
            let note = tr_args(
                Text::InspectContentRaw,
                &[
                    ("fetch", part.fetch_body.as_str().into()),
                    ("size", (&crate::format_size(body.len() as u64)).into()),
                ],
            );
            return (shown_content(body), note);
        }
        let bytes = pe_mime::parser::decode_transfer(&part.encoding, body);
        let note = tr_args(
            Text::InspectContentDecoded,
            &[
                ("fetch", (&part.fetch_body.replacen("BODY", "BINARY", 1)).into()),
                ("size", (&crate::format_size(bytes.len() as u64)).into()),
                ("type", part.content_type.as_str().into()),
            ],
        );
        let text = if part.kind == Some(PartKind::Text) {
            let charset = param(&part.params, "charset").unwrap_or("utf-8");
            let text = pe_mime::charset::decode(&bytes[..bytes.len().min(MAX_CONTENT)], charset);
            crate::view::shown_text(&text).replace('\n', "\r\n")
        } else {
            hex(&bytes)
        };
        (text, note)
    }

    /// Part `index` decoded, for Save Part As, with a name to save it under
    pub fn part_file(&self, index: usize) -> Option<(String, Vec<u8>)> {
        let source = self.source.as_slice();
        let part = self.parts.get(index)?;
        let body = &source[part.body.min(source.len())..part.end.min(source.len())];
        let bytes = if part.message || part.kind == Some(PartKind::Multipart) {
            body.to_vec()
        } else {
            pe_mime::parser::decode_transfer(&part.encoding, body)
        };
        let named = param(&part.params, "filename").or(param(&part.params, "name"));
        let content_type = if part.message {
            "message/rfc822"
        } else {
            &part.content_type
        };
        let name = match named {
            Some(name) => pe_mime::parser::safe_filename(Some(name), content_type),
            None => {
                let number = if part.section.is_empty() {
                    "message"
                } else {
                    &part.section
                };
                pe_mime::parser::safe_filename(Some(&format!("part-{number}")), content_type)
            }
        };
        Some((with_extension(name, content_type), bytes))
    }

    /// The server's BODYSTRUCTURE taken in: its lines, its text, and where it disagrees with the copy
    fn add_wire(&mut self, tokens: &[Token]) {
        let sections: HashMap<&str, usize> = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.section.is_empty())
            .map(|(i, p)| (p.section.as_str(), i))
            .collect();
        let mut lines = Vec::new();
        wire_lines(tokens, None, 0, &sections, &mut lines);
        self.wire = lines;
        self.wire_text = Some(list_text(tokens));
        let server = pe_imap::parse_body_structure(tokens);
        let mut problems = compare(&self.parts, &server);
        self.problems.append(&mut problems);
        self.sort_problems();
    }

    fn sort_problems(&mut self) {
        self.problems.sort_by_key(|p| p.part);
        for part in &mut self.parts {
            part.level = Level::None;
        }
        for problem in &self.problems {
            let part = &mut self.parts[problem.part];
            part.level = part.level.max(problem.level);
        }
        for (index, part) in self.parts.iter_mut().enumerate() {
            let count = self.problems.iter().filter(|p| p.part == index).count();
            part.spoken = spoken(part, count);
        }
    }
}

/// The inspection of the message `source` (`size` bytes on the server, for View Source's cut), UID `uid`, titled
/// after `subject`; `wire` is how far the server's BODYSTRUCTURE is
pub fn inspect(source: Vec<u8>, size: usize, uid: u64, subject: &str, wire: &Wire) -> Inspection {
    let source_bytes = source;
    let source = source_bytes.as_slice();
    let mut parts = Vec::new();
    add_message(source, 0, source.len(), None, None, 0, &mut parts);
    describe(source, &mut parts);
    let lines = LineIndex::new(source);
    for part in &mut parts {
        part.header_line = lines.line_of(part.start);
        part.body_line = lines.line_of(part.body);
        part.end_line = (lines.line_of(part.end.saturating_sub(1).max(part.body)) + 1).max(part.body_line);
    }
    let problems = problems_of(source, &parts);
    let subject = crate::view::header_text(subject.as_bytes());
    let subject = subject.trim_end();
    let title = if subject.is_empty() {
        tr(Text::InspectTitleUntitled)
    } else {
        tr_args(Text::InspectTitle, &[("subject", subject.into())])
    };
    let mut inspection = Inspection {
        title,
        parts,
        problems,
        source_text: crate::view::source_text(&source[..source.len().min(crate::view::MAX_SOURCE_TEXT)], size),
        uid,
        ..Default::default()
    };
    inspection.source = source_bytes;
    match wire {
        Wire::Fetched(tokens) => inspection.add_wire(tokens),
        Wire::Fetching | Wire::None => inspection.wire_state = tr(Text::InspectWireFetching),
        Wire::Failed(reason) => {
            inspection.wire_state = tr_args(Text::InspectWireFailed, &[("reason", reason.as_str().into())])
        }
    }
    inspection.sort_problems();
    inspection
}

/// The server's BODYSTRUCTURE in one line, as Copy BODYSTRUCTURE copies it
pub fn body_structure_text(tokens: &[Token]) -> String {
    list_text(tokens)
}

/// Where each line of a source starts, to tell the line of a byte
struct LineIndex(Vec<usize>);

impl LineIndex {
    fn new(source: &[u8]) -> Self {
        let mut starts = vec![0];
        starts.extend(
            source
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(i, _)| i + 1),
        );
        LineIndex(starts)
    }

    fn line_of(&self, at: usize) -> usize {
        self.0.partition_point(|&start| start <= at).saturating_sub(1)
    }
}

/// The message in `source[start..end]` and its parts, attached messages opened too: `prefix` is the part number of
/// the message/rfc822 part it is the body of (None for the whole message), `parent` that part's row
fn add_message(
    source: &[u8],
    start: usize,
    end: usize,
    prefix: Option<&str>,
    parent: Option<usize>,
    messages: usize,
    parts: &mut Vec<InspectPart>,
) {
    let found = outline::outline(&source[start..end]);
    let Some(root) = found.root() else {
        return;
    };
    let depth = parent.map_or(0, |p| parts[p].depth + 1);
    let of = |name: &str| match prefix {
        Some(prefix) => format!("BODY[{prefix}.{name}]"),
        None => format!("BODY[{name}]"),
    };
    // a message whose body is one part: that part is numbered 1 (`2.1` in an attached message), and is the message
    let (section, fetch_body) = if root.is_multipart() {
        (String::new(), of("TEXT"))
    } else {
        let section = prefix.map_or("1".into(), |p| format!("{p}.1"));
        let fetch = format!("BODY[{section}]");
        (section, fetch)
    };
    let index = add_part(root, start, &section, depth, parent, parts);
    parts[index].message = true;
    parts[index].fetch_body = fetch_body;
    parts[index].fetch_headers = of("HEADER");
    add_children(source, start, &found, 0, index, prefix, messages, parts);
}

/// The parts of the outline's part `at` (the row `row`), numbered under `prefix`
#[allow(clippy::too_many_arguments)]
fn add_children(
    source: &[u8],
    start: usize,
    found: &outline::Outline,
    at: usize,
    row: usize,
    prefix: Option<&str>,
    messages: usize,
    parts: &mut Vec<InspectPart>,
) {
    for (n, &child) in found.parts[at].children.iter().enumerate() {
        if parts.len() >= outline::MAX_PARTS {
            return;
        }
        let section = prefix.map_or((n + 1).to_string(), |p| format!("{p}.{}", n + 1));
        let part = &found.parts[child];
        let index = add_part(part, start, &section, parts[row].depth + 1, Some(row), parts);
        parts[index].fetch_body = format!("BODY[{section}]");
        parts[index].fetch_headers = format!("BODY[{section}.MIME]");
        if part.is_multipart() {
            add_children(source, start, found, child, index, Some(&section), messages, parts);
        } else if is_attached_message(part) && messages < MAX_MESSAGES {
            let (body, end) = (start + part.body, start + part.end);
            if body < end {
                add_message(source, body, end, Some(&section), Some(index), messages + 1, parts);
            }
        }
    }
}

/// An attached message whose body can be read as it is (one that is encoded is shown as one part)
fn is_attached_message(part: &Part) -> bool {
    matches!(part.content_type.as_str(), "message/rfc822" | "message/global")
        && matches!(part.transfer_encoding.as_str(), "" | "7bit" | "8bit" | "binary")
}

/// A row for the outline's `part`, which starts at `offset` in the source
fn add_part(
    part: &Part,
    offset: usize,
    section: &str,
    depth: usize,
    parent: Option<usize>,
    parts: &mut Vec<InspectPart>,
) -> usize {
    let index = parts.len();
    // the Content-Disposition's file name with the Content-Type's parameters, as the details show them
    let mut params: Vec<(String, String)> = part.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    if let Some(filename) = part.disposition_params.get("filename") {
        params.retain(|(k, _)| k != "filename");
        params.push(("filename".into(), filename.clone()));
    }
    let encoding = if part.is_multipart() {
        String::new()
    } else if part.transfer_encoding.is_empty() {
        "7bit".to_string()
    } else {
        shown(&part.transfer_encoding)
    };
    let row = InspectPart {
        section: section.to_string(),
        depth,
        parent,
        content_type: shown(&part.content_type),
        kind: Some(PartKind::of(&part.content_type)),
        encoding,
        size: part.end.saturating_sub(part.body) as u64,
        start: offset + part.start,
        body: offset + part.body,
        end: offset + part.end,
        params,
        disposition: part.disposition.clone(),
        ..Default::default()
    };
    if let Some(parent) = parent {
        parts[parent].children.push(index);
    }
    parts.push(row);
    index
}

/// Each part's Content-ID, an attached message's subject and sender, and the details line made of them
fn describe(source: &[u8], parts: &mut [InspectPart]) {
    for index in 0..parts.len() {
        let id = header_value(source, &parts[index], "content-id")
            .map(|id| id.trim().trim_start_matches('<').trim_end_matches('>').to_string())
            .filter(|id| !id.is_empty());
        let summary = parts[index]
            .children
            .first()
            .filter(|_| matches!(parts[index].content_type.as_str(), "message/rfc822" | "message/global"))
            .map(|&inner| {
                let field = |name: &str| {
                    header_value(source, &parts[inner], name)
                        .map(|v| shown(&pe_mime::decode_words(&v)))
                        .unwrap_or_default()
                };
                let (subject, from) = (field("subject"), field("from"));
                match (subject.is_empty(), from.is_empty()) {
                    (false, false) => format!("\"{subject}\", from {from}"),
                    (false, true) => format!("\"{subject}\""),
                    (true, false) => format!("from {from}"),
                    (true, true) => String::new(),
                }
            })
            .filter(|s| !s.is_empty());
        let part = &mut parts[index];
        part.content_id = id;
        part.summary = summary;
        part.details = details(part);
    }
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// A value from mail made safe for a row: one line, control characters gone, not too long
fn shown(value: &str) -> String {
    let line = crate::view::shown_text(&value.replace(['\r', '\n'], " "));
    match line.char_indices().nth(MAX_VALUE) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line,
    }
}

/// A part's parameters, disposition and Content-ID in a line
fn details(part: &InspectPart) -> String {
    let mut out: Vec<String> = Vec::new();
    if let Some(summary) = &part.summary {
        out.push(summary.clone());
    }
    if let Some(boundary) = param(&part.params, "boundary") {
        out.push(format!("boundary \"{}\"", shown(boundary)));
    }
    if let Some(charset) = param(&part.params, "charset") {
        out.push(format!("charset {}", shown(charset)));
    }
    let name = param(&part.params, "filename")
        .or(param(&part.params, "name"))
        .map(pe_mime::decode_words);
    let name = name.as_deref();
    match (part.disposition.as_str(), name) {
        ("", Some(name)) => out.push(format!("\"{}\"", shown(name))),
        ("", None) => {}
        (disposition, Some(name)) => out.push(format!("{} \"{}\"", shown(disposition), shown(name))),
        (disposition, None) => out.push(shown(disposition)),
    }
    for (key, value) in &part.params {
        if !matches!(key.as_str(), "boundary" | "charset" | "name" | "filename") {
            out.push(format!("{} {}", shown(key), shown(value)));
        }
    }
    if let Some(id) = &part.content_id {
        out.push(format!("Content-ID <{}>", shown(id)));
    }
    out.join(", ")
}

/// The problems of each part of a copy
fn problems_of(source: &[u8], parts: &[InspectPart]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut add = |part: usize, level: Level, text: String| problems.push(Problem { part, level, text });
    let ids: Vec<String> = parts
        .iter()
        .filter_map(|p| p.content_id.as_deref())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut referred: Vec<String> = Vec::new();
    let has_plain = parts
        .iter()
        .any(|p| p.content_type == "text/plain" && p.disposition != "attachment");
    for (index, part) in parts.iter().enumerate() {
        // a multipart's or an attached message's lines are its parts': the part that has the long line says so
        let whole = &source[part.start..part.end.min(source.len())];
        if let Some(length) = longest_line(whole).filter(|&l| l > MAX_LINE && part.children.is_empty()) {
            add(
                index,
                Level::Warning,
                tr_args(
                    Text::InspectProblemLongLine,
                    &[("length", (&crate::text::grouped(length as u64)).into())],
                ),
            );
        }
        let body = &source[part.body.min(source.len())..part.end.min(source.len())];
        if part.kind == Some(PartKind::Multipart) {
            match param(&part.params, "boundary").filter(|b| !b.is_empty()) {
                None => add(index, Level::Warning, tr(Text::InspectProblemNoBoundary)),
                Some(boundary) if !closes(body, boundary) => {
                    add(index, Level::Warning, tr(Text::InspectProblemNoClosingBoundary))
                }
                Some(_) if part.children.is_empty() => add(index, Level::Warning, tr(Text::InspectProblemNoParts)),
                Some(_) => {}
            }
            continue;
        }
        if part.message && part.kind != Some(PartKind::Text) && !part.children.is_empty() {
            continue;
        }
        if matches!(part.encoding.as_str(), "7bit") && body.iter().any(|b| *b >= 0x80) {
            add(index, Level::Warning, tr(Text::InspectProblemEightBit));
        }
        if part.encoding == "base64"
            && !body
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=\r\n \t".contains(b))
        {
            add(index, Level::Warning, tr(Text::InspectProblemBadBase64));
        }
        if part.kind == Some(PartKind::Text) && param(&part.params, "charset").is_none() {
            add(index, Level::Note, tr(Text::InspectProblemNoCharset));
        }
        if part.content_type == "text/html" {
            let html = pe_mime::parser::decode_transfer(&part.encoding, body);
            for id in cid_references(&html) {
                referred.push(id.to_ascii_lowercase());
                if !ids.contains(&id.to_ascii_lowercase()) {
                    add(
                        index,
                        Level::Warning,
                        tr_args(Text::InspectProblemCidMissing, &[("id", (&shown(&id)).into())]),
                    );
                }
            }
            if !has_plain {
                add(index, Level::Note, tr(Text::InspectProblemHtmlOnly));
            }
        }
    }
    let has_html = parts.iter().any(|p| p.content_type == "text/html");
    for (index, part) in parts.iter().enumerate() {
        let in_related = part
            .parent
            .is_some_and(|parent| parts[parent].content_type == "multipart/related");
        match &part.content_id {
            Some(id)
                if has_html && part.kind == Some(PartKind::Image) && !referred.contains(&id.to_ascii_lowercase()) =>
            {
                add(index, Level::Note, tr(Text::InspectProblemUnusedCid))
            }
            None if in_related && part.kind == Some(PartKind::Image) => {
                add(index, Level::Note, tr(Text::InspectProblemInlineWithoutCid))
            }
            _ => {}
        }
    }
    if parts.len() >= outline::MAX_PARTS || parts.iter().any(|p| p.depth >= outline::MAX_DEPTH) {
        add(0, Level::Warning, tr(Text::InspectProblemTooMany));
    }
    problems
}

/// The value of header field `name` (lower case) of a part, unfolded
fn header_value(source: &[u8], part: &InspectPart, name: &str) -> Option<String> {
    let block = String::from_utf8_lossy(&source[part.start.min(source.len())..part.body.min(source.len())]);
    let mut found = None;
    let mut current: Option<String> = None;
    for line in block.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.starts_with([' ', '\t']) {
            if let Some(value) = current.as_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
            continue;
        }
        if let Some(value) = current.take() {
            found = Some(value);
        }
        if let Some((field, value)) = line.split_once(':')
            && field.trim().eq_ignore_ascii_case(name)
        {
            current = Some(value.trim().to_string());
        }
    }
    current.or(found)
}

/// The longest line of `bytes`, without its line break
fn longest_line(bytes: &[u8]) -> Option<usize> {
    bytes
        .split(|b| *b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line).len())
        .max()
}

/// Whether a multipart body has its closing delimiter
fn closes(body: &[u8], boundary: &str) -> bool {
    let closing = format!("--{boundary}--");
    body.split(|b| *b == b'\n')
        .any(|line| line.trim_ascii_end().starts_with(closing.as_bytes()))
}

/// The `cid:` links of an HTML body
fn cid_references(html: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(html);
    let lower = text.to_ascii_lowercase();
    let mut found: Vec<String> = Vec::new();
    for (at, _) in lower.match_indices("cid:") {
        let rest = &text[at + 4..];
        let id: String = rest
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '>' | ')' | '<'))
            .collect();
        let id = percent_decoded(id.trim_start_matches('<').trim_end_matches('>'));
        if !id.is_empty() && !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// A `cid:` URL's id with its percent-encoding undone (RFC 2392)
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where the server's BODYSTRUCTURE and the copy disagree: a type or encoding, a part one has and the other not
fn compare(parts: &[InspectPart], server: &BodyStructure) -> Vec<Problem> {
    let mut theirs: HashMap<String, &BodyStructure> = HashMap::new();
    flatten(server, &mut theirs);
    if !server.content_type.starts_with("multipart/") {
        theirs.entry("1".into()).or_insert(server);
    }
    let mut problems = Vec::new();
    let ours: Vec<&str> = parts
        .iter()
        .map(|p| p.section.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    for (index, part) in parts.iter().enumerate() {
        if part.section.is_empty() {
            continue;
        }
        let Some(their) = theirs.get(&part.section) else {
            problems.push(Problem {
                part: index,
                level: Level::Warning,
                text: tr(Text::InspectProblemServerMissing),
            });
            continue;
        };
        let their_encoding = their.encoding.as_deref().unwrap_or("7bit");
        let multipart = part.kind == Some(PartKind::Multipart);
        let same_type = their.content_type.eq_ignore_ascii_case(&part.content_type);
        let same_encoding = multipart || their_encoding.eq_ignore_ascii_case(&part.encoding);
        if !(same_type && same_encoding) {
            let said = if multipart {
                shown(&their.content_type)
            } else {
                format!("{}, {}", shown(&their.content_type), shown(their_encoding))
            };
            problems.push(Problem {
                part: index,
                level: Level::Warning,
                text: tr_args(Text::InspectProblemServerDiffers, &[("server", (&said).into())]),
            });
        }
    }
    let mut extra: Vec<&String> = theirs.keys().filter(|s| !ours.contains(&s.as_str())).collect();
    extra.sort();
    if !extra.is_empty() && !parts.is_empty() {
        let list: Vec<String> = extra.iter().map(|s| shown(s)).collect();
        problems.push(Problem {
            part: 0,
            level: Level::Warning,
            text: tr_args(
                Text::InspectProblemServerExtra,
                &[("sections", (&list.join(", ")).into())],
            ),
        });
    }
    problems
}

/// The server's parts by their numbers, as the copy numbers them: an attached message's body that is one part is
/// `2.1`, where imapflow gives it its wrapper's number
fn flatten<'a>(node: &'a BodyStructure, out: &mut HashMap<String, &'a BodyStructure>) {
    if let Some(section) = &node.part {
        out.entry(section.clone()).or_insert(node);
    }
    if node.content_type == "message/rfc822" || node.content_type == "message/global" {
        for child in &node.children {
            if !child.content_type.starts_with("multipart/")
                && let Some(section) = &node.part
            {
                out.entry(format!("{section}.1")).or_insert(child);
            }
            for grandchild in &child.children {
                flatten(grandchild, out);
            }
        }
        return;
    }
    for child in &node.children {
        flatten(child, out);
    }
}

/// The names of a single part's BODYSTRUCTURE fields by place, after type and subtype (RFC 3501 7.4.2)
const FIELDS: [&str; 5] = ["params", "id", "description", "encoding", "size"];
const TAIL: [&str; 4] = ["md5", "disposition", "language", "location"];
const MULTIPART_TAIL: [&str; 4] = ["params", "disposition", "language", "location"];

/// The lines of the BODYSTRUCTURE list `tokens` of part `section`: a multipart opens on a line, its parts follow, and
/// it closes with its subtype; a part on a line, an attached message's body on lines of their own
fn wire_lines(
    tokens: &[Token],
    section: Option<String>,
    indent: usize,
    sections: &HashMap<&str, usize>,
    lines: &mut Vec<Line>,
) {
    let part = section.as_deref().and_then(|s| sections.get(s).copied());
    let pad = "  ".repeat(indent);
    let label = section.clone().unwrap_or_default();
    if matches!(tokens.first(), Some(Token::List(_))) {
        let count = tokens.iter().take_while(|t| matches!(t, Token::List(_))).count();
        let mut open = Line {
            part,
            label,
            runs: Vec::new(),
        };
        open.push(format!("{pad}("), RunStyle::Punctuation);
        lines.push(open);
        for (i, child) in tokens[..count].iter().filter_map(Token::as_list).enumerate() {
            let number = match &section {
                Some(s) => format!("{s}.{}", i + 1),
                None => (i + 1).to_string(),
            };
            wire_lines(child, Some(number), indent + 1, sections, lines);
        }
        let mut close = Line {
            part,
            ..Default::default()
        };
        close.push(format!("{pad}  "), RunStyle::Punctuation);
        for (i, token) in tokens[count..].iter().enumerate() {
            if i > 0 {
                close.push(" ", RunStyle::Punctuation);
                if let Some(name) = MULTIPART_TAIL.get(i - 1) {
                    close.push(format!("{name}: "), RunStyle::Hint);
                }
            }
            push_token(&mut close, token);
        }
        close.push(")", RunStyle::Punctuation);
        lines.push(close);
        return;
    }
    let mut line = Line {
        part,
        label,
        runs: Vec::new(),
    };
    line.push(format!("{pad}("), RunStyle::Punctuation);
    let message = tokens
        .first()
        .zip(tokens.get(1))
        .and_then(|(t, s)| Some((t.text()?, s.text()?)))
        .is_some_and(|(t, s)| {
            t.eq_ignore_ascii_case("message") && matches!(s.to_ascii_lowercase().as_str(), "rfc822" | "global")
        });
    let text = tokens
        .first()
        .and_then(Token::text)
        .is_some_and(|t| t.eq_ignore_ascii_case("text"));
    let mut names: Vec<&str> = FIELDS.to_vec();
    if message {
        names.extend(["envelope", "body", "lines"]);
    } else if text {
        names.push("lines");
    }
    names.extend(TAIL);
    for (i, token) in tokens.iter().enumerate() {
        if message && i == 8 {
            // the attached message's own structure, on lines of its own under the part
            lines.push(std::mem::take(&mut line));
            if let Some(body) = token.as_list() {
                wire_lines(body, section.clone(), indent + 1, sections, lines);
            }
            line = Line {
                part,
                ..Default::default()
            };
            line.push(format!("{pad} "), RunStyle::Punctuation);
            continue;
        }
        if i > 0 {
            line.push(" ", RunStyle::Punctuation);
        }
        if i >= 2
            && let Some(name) = names.get(i - 2)
        {
            line.push(format!("{name}: "), RunStyle::Hint);
        }
        push_token(&mut line, token);
    }
    line.push(")", RunStyle::Punctuation);
    lines.push(line);
}

/// A token as it goes on the wire, styled
fn push_token(line: &mut Line, token: &Token) {
    match token {
        Token::Nil => line.push("NIL", RunStyle::Nil),
        Token::Atom(atom) => {
            let text = shown(&String::from_utf8_lossy(&atom.value));
            let style = if text.bytes().all(|b| b.is_ascii_digit()) && !text.is_empty() {
                RunStyle::Number
            } else {
                RunStyle::Plain
            };
            line.push(text, style);
        }
        Token::String(value) | Token::Literal(value) => line.push(quoted(value), RunStyle::String),
        Token::Sequence(value) => line.push(shown(value), RunStyle::Plain),
        Token::Text(value) => line.push(shown(&String::from_utf8_lossy(value)), RunStyle::Plain),
        Token::List(items) => {
            line.push("(", RunStyle::Punctuation);
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    line.push(" ", RunStyle::Punctuation);
                }
                push_token(line, item);
            }
            line.push(")", RunStyle::Punctuation);
        }
    }
}

/// A string as IMAP quotes it, made safe to show
fn quoted(value: &[u8]) -> String {
    let text = crate::view::shown_text(&String::from_utf8_lossy(value).replace(['\r', '\n'], " "));
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A list in one line, as it goes on the wire
fn list_text(tokens: &[Token]) -> String {
    let mut line = Line::default();
    push_token(&mut line, &Token::List(tokens.to_vec()));
    line.text(false)
}

/// What a screen reader says of a part with `count` problems
fn spoken(part: &InspectPart, count: usize) -> String {
    let mut words: Vec<String> = Vec::new();
    if !part.section.is_empty() {
        words.push(part.section.clone());
    }
    words.push(part.content_type.clone());
    if part.kind != Some(PartKind::Multipart) {
        words.push(part.encoding.clone());
        words.push(crate::format_size(part.size));
    }
    if !part.details.is_empty() {
        words.push(part.details.clone());
    }
    if count > 0 {
        words.push(tr_args(Text::InspectProblemCount, &[("count", (count as i64).into())]));
    }
    words.join(", ")
}

/// Bytes as hex, 16 a line with their offset and the printable ones beside, the first [`MAX_HEX`] of them
fn hex(bytes: &[u8]) -> String {
    let shown = &bytes[..bytes.len().min(MAX_HEX)];
    let mut out = String::with_capacity(shown.len() * 4 + 64);
    for (row, chunk) in shown.chunks(16).enumerate() {
        let _ = write!(out, "{:08x}  ", row * 16);
        for i in 0..16 {
            match chunk.get(i) {
                Some(b) => {
                    let _ = write!(out, "{b:02x} ");
                }
                None => out.push_str("   "),
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        out.extend(chunk.iter().map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            }
        }));
        out.push_str("|\r\n");
    }
    if bytes.len() > MAX_HEX {
        out.push_str(&tr_args(
            Text::InspectContentMore,
            &[("size", (&crate::format_size((bytes.len() - MAX_HEX) as u64)).into())],
        ));
        out.push_str("\r\n");
    }
    out
}

/// A body as text to read: at most [`MAX_CONTENT`], line breaks `\r\n`, made safe
fn shown_content(body: &[u8]) -> String {
    let cut = &body[..body.len().min(MAX_CONTENT)];
    let mut text = crate::view::source_text(cut, cut.len());
    if body.len() > MAX_CONTENT {
        text.push_str("\r\n");
        text.push_str(&tr_args(
            Text::InspectContentMore,
            &[("size", (&crate::format_size((body.len() - MAX_CONTENT) as u64)).into())],
        ));
    }
    text
}

/// A file name with the extension of its type when it has none
fn with_extension(name: String, content_type: &str) -> String {
    if name.contains('.') {
        return name;
    }
    let extension = match content_type {
        "message/rfc822" | "message/global" => "eml",
        "text/plain" => "txt",
        "text/html" => "html",
        _ => return name,
    };
    format!("{name}.{extension}")
}

/// Where a message is on its server as an IMAP URL (RFC 5092): `imap://user@host:port/mailbox;UIDVALIDITY=n/;UID=n`,
/// the port left out when it is 143, the user, the host and the mailbox percent-encoded as UTF-8
pub fn imap_url(user: &str, host: &str, port: u16, mailbox: &str, uid_validity: Option<u64>, uid: u64) -> String {
    let mut url = format!("imap://{}@{}", percent(user, b""), percent(host, b":[]"));
    if port != 143 {
        let _ = write!(url, ":{port}");
    }
    let _ = write!(url, "/{}", percent(mailbox, b"/"));
    if let Some(validity) = uid_validity {
        let _ = write!(url, ";UIDVALIDITY={validity}");
    }
    let _ = write!(url, "/;UID={uid}");
    url
}

/// Percent-encoding of everything but the unreserved characters and `keep`
fn percent(text: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || keep.contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The rows of Message Properties' General tab
pub(crate) fn properties(
    info: &pe_store::MessageInfo,
    source: &[u8],
    folder: &str,
    account: &str,
    files: i64,
) -> Vec<crate::details::DetailRow> {
    let row = |label: Text, value: String| crate::details::DetailRow {
        label: tr(label),
        value,
    };
    let from = match (info.from_name.trim(), info.from_address.trim()) {
        ("", address) => address.to_string(),
        (name, "") => name.to_string(),
        (name, address) => format!("{name} <{address}>"),
    };
    let mut rows = vec![row(Text::PropertiesType, tr(Text::PropertiesTypeMessage))];
    if !from.is_empty() {
        rows.push(row(Text::PropertiesFrom, shown(&from)));
    }
    rows.push(row(
        Text::PropertiesLocation,
        tr_args(
            Text::PropertiesLocationValue,
            &[("folder", folder.into()), ("account", account.into())],
        ),
    ));
    let size = info.size.unwrap_or(source.len() as u64);
    rows.push(row(Text::PropertiesSize, crate::format_size(size)));
    let attachments = if files == 0 {
        tr(Text::PropertiesAttachmentsNone)
    } else {
        tr_args(Text::PropertiesAttachmentsCount, &[("count", files.into())])
    };
    rows.push(row(Text::PropertiesAttachments, attachments));
    rows.push(row(Text::PropertiesSecurity, security(source)));
    if let Some(sent) = info.date {
        rows.push(row(Text::PropertiesSent, crate::calendar::local_date_time(sent)));
    }
    if let Some(received) = info.internal_date {
        rows.push(row(
            Text::PropertiesReceived,
            crate::calendar::local_date_time(received),
        ));
    }
    rows
}

/// Whether a message is signed or encrypted, by its own structure: OpenPGP/MIME or S/MIME
fn security(source: &[u8]) -> String {
    let found = outline::outline(source);
    let Some(root) = found.root() else {
        return tr(Text::PropertiesSecurityNone);
    };
    let smime = root.param("smime-type").unwrap_or_default().to_ascii_lowercase();
    match root.content_type.as_str() {
        "multipart/signed" => tr(Text::PropertiesSecuritySigned),
        "multipart/encrypted" => tr(Text::PropertiesSecurityEncrypted),
        "application/pkcs7-mime" | "application/x-pkcs7-mime" if smime == "signed-data" => {
            tr(Text::PropertiesSecuritySigned)
        }
        "application/pkcs7-mime" | "application/x-pkcs7-mime" => tr(Text::PropertiesSecurityEncrypted),
        _ => tr(Text::PropertiesSecurityNone),
    }
}
