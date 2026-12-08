//! The Message Inspector through C (Message > Advanced > Inspect Message, and View > Message Source): a message's
//! parts, its problems, the server's BODYSTRUCTURE, a part's header lines and content, and the Advanced submenu's
//! other commands (Copy BODYSTRUCTURE, Copy Message Location, Download Message Again). Message Properties' General
//! tab is here too. The core makes every string safe to show; the apps lay them out.

use std::ffi::c_char;
use std::ptr::{null, null_mut};

use std::ffi::CString;

use pe_core::inspect::{Inspection, Level, Line, PartKind, Refreshed, RunStyle};

use crate::core::{PeCore, PeDetail, Rows, Strings, handed, take_back, with};
use crate::into_c_string;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PePartKind {
    Multipart = 0,
    Message = 1,
    Text = 2,
    Image = 3,
    Audio = 4,
    Video = 5,
    Application = 6,
    Other = 7,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeProblemLevel {
    None = 0,
    /// Worth knowing, not wrong
    Note = 1,
    /// Against the standards, or a client may read it differently
    Warning = 2,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeRunStyle {
    Plain = 0,
    /// Brackets and spaces
    Punctuation = 1,
    String = 2,
    Number = 3,
    Nil = 4,
    /// The name of a BODYSTRUCTURE field (Wire's hints): left out while Hints is off, and never copied
    Hint = 5,
    /// A header field's name
    Name = 6,
}

/// One part, a row of the outline, owned by its `PeInspection`
#[repr(C)]
pub struct PeInspectPart {
    /// Its IMAP part number ("1.2"); empty for a message whose body is a multipart, which has none of its own
    pub section: *const c_char,
    /// 0 for the message, one more a level
    pub depth: usize,
    /// The row of the part it is in, -1 for the message
    pub parent: i64,
    pub child_count: usize,
    /// `type/subtype`, lower case
    pub content_type: *const c_char,
    pub kind: PePartKind,
    /// Content-Transfer-Encoding ("base64"); empty for a multipart
    pub encoding: *const c_char,
    /// Its size, "12 KB"; empty for a multipart
    pub size: *const c_char,
    /// Its size against the largest part of the message, 0 to 1, for a size bar (0 for a multipart)
    pub size_fraction: f64,
    /// Its parameters, file name and Content-ID: `charset utf-8, attachment "a.pdf"`
    pub details: *const c_char,
    /// The worst of its problems
    pub level: PeProblemLevel,
    /// Its lines in the source text (`pe_inspection_source`), counted from 0: where its headers start, where its body
    /// starts, and the line after its last
    pub header_line: usize,
    pub body_line: usize,
    pub end_line: usize,
    /// Whether its body's lines are tinted too when it is selected (not for the whole message, whose body is all of
    /// it)
    pub tint_body: bool,
    /// Its lines in Wire (`pe_inspection_wire_line`): the first and the one after its last, a multipart's parts'
    /// included; both 0 while Wire has none of it
    pub wire_first: usize,
    pub wire_end: usize,
    /// The FETCH names of its body and of its headers: `BODY[1.2]`, `BODY[1.2.MIME]`
    pub fetch_body: *const c_char,
    pub fetch_headers: *const c_char,
    /// The ready command: `UID FETCH 4127 (BODY.PEEK[1.2])`
    pub fetch_command: *const c_char,
    /// What a screen reader says of the row
    pub spoken: *const c_char,
}

/// One problem: the row it is about, how bad, in words
#[repr(C)]
pub struct PeProblem {
    pub part: usize,
    pub level: PeProblemLevel,
    pub text: *const c_char,
}

/// A piece of a line, in one style
#[repr(C)]
pub struct PeRun {
    pub text: *const c_char,
    pub style: PeRunStyle,
}

/// A line of Wire or of a part's headers
#[repr(C)]
pub struct PeLine {
    /// The row of the part it belongs to, -1 for none
    pub part: i64,
    /// What the gutter shows: the part number where a part starts (Wire), the line number in the source (Headers)
    pub label: *const c_char,
    pub runs: *const PeRun,
    pub run_count: usize,
}

/// Lines with their runs and strings; free with `pe_lines_free`
pub struct PeLines {
    lines: Vec<PeLine>,
    _runs: Vec<Vec<PeRun>>,
    _strings: Strings,
}

fn lines_of(source: &[Line]) -> PeLines {
    let mut strings = Strings::default();
    let mut runs: Vec<Vec<PeRun>> = Vec::with_capacity(source.len());
    let mut lines = Vec::with_capacity(source.len());
    for line in source {
        let these: Vec<PeRun> = line
            .runs
            .iter()
            .map(|run| PeRun {
                text: strings.add(&run.text),
                style: run_style(run.style),
            })
            .collect();
        lines.push(PeLine {
            part: line.part.map_or(-1, |p| p as i64),
            label: strings.add(&line.label),
            // the runs' heap stays where it is when the Vec is moved into `runs`
            runs: these.as_ptr(),
            run_count: these.len(),
        });
        runs.push(these);
    }
    PeLines {
        lines,
        _runs: runs,
        _strings: strings,
    }
}

fn run_style(style: RunStyle) -> PeRunStyle {
    match style {
        RunStyle::Plain => PeRunStyle::Plain,
        RunStyle::Punctuation => PeRunStyle::Punctuation,
        RunStyle::String => PeRunStyle::String,
        RunStyle::Number => PeRunStyle::Number,
        RunStyle::Nil => PeRunStyle::Nil,
        RunStyle::Hint => PeRunStyle::Hint,
        RunStyle::Name => PeRunStyle::Name,
    }
}

fn level(level: Level) -> PeProblemLevel {
    match level {
        Level::None => PeProblemLevel::None,
        Level::Note => PeProblemLevel::Note,
        Level::Warning => PeProblemLevel::Warning,
    }
}

fn kind(kind: PartKind) -> PePartKind {
    match kind {
        PartKind::Multipart => PePartKind::Multipart,
        PartKind::Message => PePartKind::Message,
        PartKind::Text => PePartKind::Text,
        PartKind::Image => PePartKind::Image,
        PartKind::Audio => PePartKind::Audio,
        PartKind::Video => PePartKind::Video,
        PartKind::Application => PePartKind::Application,
        PartKind::Other => PePartKind::Other,
    }
}

/// What the Message Inspector shows of a message; free with `pe_inspection_free`
pub struct PeInspection {
    folder: i64,
    uid: u64,
    inspection: Inspection,
    /// The Source text, kept apart: a refresh that takes in the server's BODYSTRUCTURE does not copy it again
    source: CString,
    rows: InspectionRows,
}

/// The rows and strings of an inspection handed to C
struct InspectionRows {
    parts: Rows<PeInspectPart>,
    problems: Rows<PeProblem>,
    wire: PeLines,
    _strings: Strings,
    title: *const c_char,
    wire_state: *const c_char,
    body_structure: *const c_char,
    problems_label: *const c_char,
}

fn rows_of(inspection: &Inspection) -> InspectionRows {
    let parts = Rows::new(&inspection.parts, |p, strings| {
        let (wire_first, wire_end) = p.wire_lines.unwrap_or((0, 0));
        PeInspectPart {
            section: strings.add(&p.section),
            depth: p.depth,
            parent: p.parent.map_or(-1, |i| i as i64),
            child_count: p.children.len(),
            content_type: strings.add(&p.content_type),
            kind: kind(p.kind),
            encoding: strings.add(&p.encoding),
            size: strings.add(&p.size_text),
            size_fraction: p.size_fraction,
            details: strings.add(&p.details),
            level: level(p.level),
            header_line: p.header_line,
            body_line: p.body_line,
            end_line: p.end_line,
            tint_body: p.tint_body,
            wire_first,
            wire_end,
            fetch_body: strings.add(&p.fetch_body),
            fetch_headers: strings.add(&p.fetch_headers),
            fetch_command: strings.add(&p.fetch_command),
            spoken: strings.add(&p.spoken),
        }
    });
    let problems = Rows::new(&inspection.problems, |p, strings| PeProblem {
        part: p.part,
        level: level(p.level),
        text: strings.add(&p.text),
    });
    let mut strings = Strings::default();
    InspectionRows {
        parts,
        problems,
        wire: lines_of(&inspection.wire),
        title: strings.add(&inspection.title),
        wire_state: strings.add(&inspection.wire_state),
        body_structure: inspection.wire_text.as_deref().map_or(null(), |t| strings.add(t)),
        problems_label: strings.add(&inspection.problems_label()),
        _strings: strings,
    }
}

fn inspection_handle(folder: i64, uid: u64, mut inspection: Inspection) -> PeInspection {
    // moved, not copied: the text can be 4 MB
    let source = crate::c_string(std::mem::take(&mut inspection.source_text));
    PeInspection {
        folder,
        uid,
        rows: rows_of(&inspection),
        inspection,
        source,
    }
}

/// The Message Inspector of `folder`/`uid`: NULL while its source is not in the store (it is downloaded now,
/// `MessageReady` follows: call it again then). The server's BODYSTRUCTURE is fetched when it was not asked for yet:
/// at `StructureFetched` (and at `MessageReady`, after Download Message Again) call `pe_inspection_refresh`.
///
/// # Safety
/// `core` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspect(core: *const PeCore, folder: i64, uid: u64) -> *mut PeInspection {
    // SAFETY: as the caller guarantees
    let found = unsafe { with(core, None, |core| core.inspect_message(folder, uid).ok().flatten()) };
    found.map_or(null_mut(), |inspection| {
        handed(inspection_handle(folder, uid, inspection))
    })
}

/// # Safety
/// `inspection` must be NULL or not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_free(inspection: *mut PeInspection) {
    // SAFETY: as the caller guarantees
    unsafe { take_back(inspection) }
}

/// Reads a string field of a live inspection; NULL for none
unsafe fn field(inspection: *const PeInspection, get: impl Fn(&PeInspection) -> *const c_char) -> *const c_char {
    // SAFETY: the caller gives NULL or a live inspection
    unsafe { inspection.as_ref() }.map_or(null(), get)
}

/// The window's title: "Message Inspector: October newsletter"; owned by the inspection
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_title(inspection: *const PeInspection) -> *const c_char {
    // SAFETY: as the caller guarantees
    unsafe { field(inspection, |i| i.rows.title) }
}

/// The Source tab: the message as text safe to show (line breaks `\r\n`, cut short past 4 MB); its lines are the
/// ones the parts' `header_line`, `body_line` and `end_line` count. Owned by the inspection.
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_source(inspection: *const PeInspection) -> *const c_char {
    // SAFETY: as the caller guarantees
    unsafe { field(inspection, |i| i.source.as_ptr()) }
}

/// Where the server's BODYSTRUCTURE is, for Wire while it has no lines: "Fetching the server's BODYSTRUCTURE…" or
/// why it could not be fetched; empty once it is here. Owned by the inspection.
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_wire_state(inspection: *const PeInspection) -> *const c_char {
    // SAFETY: as the caller guarantees
    unsafe { field(inspection, |i| i.rows.wire_state) }
}

/// The server's BODYSTRUCTURE in one line, what Copy BODYSTRUCTURE copies; NULL until it is fetched. Owned by the
/// inspection.
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_body_structure(inspection: *const PeInspection) -> *const c_char {
    // SAFETY: as the caller guarantees
    unsafe { field(inspection, |i| i.rows.body_structure) }
}

/// What the problems button says: "No problems", "2 problems". Owned by the inspection.
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_problems_label(inspection: *const PeInspection) -> *const c_char {
    // SAFETY: as the caller guarantees
    unsafe { field(inspection, |i| i.rows.problems_label) }
}

/// What `pe_inspection_refresh` changed
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeRefreshed {
    /// Nothing: the window keeps what it shows
    Nothing = 0,
    /// The rows, the problems and Wire (the server's BODYSTRUCTURE came): read them again, the Source text is as it was
    Wire = 1,
    /// All of it (the copy was downloaded again): read everything again, the Source text too
    Whole = 2,
}

/// An open inspection after `MessageReady` or `StructureFetched` of its message: the server's BODYSTRUCTURE taken in
/// once it is here, or all of it built again from a copy downloaded again. Unless it says Nothing, every row, line
/// and string read from the inspection before is gone: read them again.
///
/// # Safety
/// `core` must be live, `inspection` NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_refresh(core: *const PeCore, inspection: *mut PeInspection) -> PeRefreshed {
    // SAFETY: as the caller guarantees
    let Some(handle) = (unsafe { inspection.as_mut() }) else {
        return PeRefreshed::Nothing;
    };
    let (folder, uid) = (handle.folder, handle.uid);
    // SAFETY: as the caller guarantees
    let refreshed = unsafe {
        with(core, Refreshed::Nothing, |core| {
            core.refresh_inspection(folder, uid, &mut handle.inspection)
                .unwrap_or(Refreshed::Nothing)
        })
    };
    match refreshed {
        Refreshed::Nothing => PeRefreshed::Nothing,
        Refreshed::Wire => {
            handle.rows = rows_of(&handle.inspection);
            PeRefreshed::Wire
        }
        Refreshed::Whole => {
            let whole = std::mem::take(&mut handle.inspection);
            *handle = inspection_handle(folder, uid, whole);
            PeRefreshed::Whole
        }
    }
}

/// The worst of the problems, for the problems button's mark
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_problems_level(inspection: *const PeInspection) -> PeProblemLevel {
    // SAFETY: as the caller guarantees
    unsafe { inspection.as_ref() }.map_or(PeProblemLevel::None, |i| level(i.inspection.problems_level()))
}

/// Whether the server's BODYSTRUCTURE is being fetched (Wire shows `pe_inspection_wire_state` with a spinner)
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_wire_fetching(inspection: *const PeInspection) -> bool {
    // SAFETY: as the caller guarantees
    unsafe { inspection.as_ref() }.is_some_and(|i| i.inspection.wire_fetching)
}

/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_part_count(inspection: *const PeInspection) -> usize {
    // SAFETY: as the caller guarantees
    Rows::count(unsafe { inspection.as_ref() }.map(|i| &i.rows.parts))
}

/// The row `index` of the outline, in tree order (a part's parts follow it); NULL past the end
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_part(inspection: *const PeInspection, index: usize) -> *const PeInspectPart {
    // SAFETY: as the caller guarantees
    Rows::get(unsafe { inspection.as_ref() }.map(|i| &i.rows.parts), index)
}

/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_problem_count(inspection: *const PeInspection) -> usize {
    // SAFETY: as the caller guarantees
    Rows::count(unsafe { inspection.as_ref() }.map(|i| &i.rows.problems))
}

/// The problem `index`, by the order of the rows they are about
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_problem(inspection: *const PeInspection, index: usize) -> *const PeProblem {
    // SAFETY: as the caller guarantees
    Rows::get(unsafe { inspection.as_ref() }.map(|i| &i.rows.problems), index)
}

/// How many lines Wire has (0 until the server's BODYSTRUCTURE is fetched)
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_wire_count(inspection: *const PeInspection) -> usize {
    // SAFETY: as the caller guarantees
    unsafe { inspection.as_ref() }.map_or(0, |i| i.rows.wire.lines.len())
}

/// The line `index` of Wire; NULL past the end
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_wire_line(inspection: *const PeInspection, index: usize) -> *const PeLine {
    // SAFETY: as the caller guarantees
    unsafe { inspection.as_ref() }
        .and_then(|i| i.rows.wire.lines.get(index))
        .map_or(null(), |line| line)
}

/// The Headers tab for the row `part`: a message's header, or a part's MIME header, a line each with its line
/// number in the source; free with `pe_lines_free`
///
/// # Safety
/// `inspection` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_headers(inspection: *const PeInspection, part: usize) -> *mut PeLines {
    // SAFETY: as the caller guarantees
    let Some(inspection) = (unsafe { inspection.as_ref() }) else {
        return null_mut();
    };
    handed(lines_of(&inspection.inspection.headers(part)))
}

/// # Safety
/// `lines` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_lines_count(lines: *const PeLines) -> usize {
    // SAFETY: as the caller guarantees
    unsafe { lines.as_ref() }.map_or(0, |l| l.lines.len())
}

/// # Safety
/// `lines` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_lines_get(lines: *const PeLines, index: usize) -> *const PeLine {
    // SAFETY: as the caller guarantees
    unsafe { lines.as_ref() }
        .and_then(|l| l.lines.get(index))
        .map_or(null(), |line| line)
}

/// # Safety
/// `lines` must be NULL or not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_lines_free(lines: *mut PeLines) {
    // SAFETY: as the caller guarantees
    unsafe { take_back(lines) }
}

/// The content of the row `part` to read: its body as sent, or `decoded` (text in its charset, anything else as hex),
/// at most 1 MB, as text safe to show (line breaks `\r\n`); `note` gets the line under it ("BINARY[1.2], 9 KB
/// decoded, image/png"). Free both with `pe_string_free`; NULL for no such part.
///
/// # Safety
/// `inspection` must be NULL or live; `note` NULL or a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_content(
    inspection: *const PeInspection,
    part: usize,
    decoded: bool,
    note: *mut *mut c_char,
) -> *mut c_char {
    // SAFETY: as the caller guarantees
    let Some(inspection) = (unsafe { inspection.as_ref() }) else {
        return null_mut();
    };
    if part >= inspection.inspection.parts.len() {
        return null_mut();
    }
    let (text, line) = crate::guard(|| inspection.inspection.content(part, decoded)).unwrap_or_default();
    // SAFETY: the caller gave NULL or a valid pointer
    if let Some(note) = unsafe { note.as_mut() } {
        *note = into_c_string(line);
    }
    into_c_string(text)
}

/// Save Part As: the row `part` decoded (a message or a multipart as it is), `len` bytes, and in `filename` the name
/// to save it under (free with `pe_string_free`); free the bytes with `pe_bytes_free`. NULL for no such part.
///
/// # Safety
/// `inspection` must be NULL or live; `len` and `filename` valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_inspection_part_file(
    inspection: *const PeInspection,
    part: usize,
    len: *mut usize,
    filename: *mut *mut c_char,
) -> *mut u8 {
    if len.is_null() || filename.is_null() {
        return null_mut();
    }
    // SAFETY: as the caller guarantees
    let Some(inspection) = (unsafe { inspection.as_ref() }) else {
        return null_mut();
    };
    let Some((name, bytes)) = crate::guard(|| inspection.inspection.part_file(part)).flatten() else {
        return null_mut();
    };
    let bytes = bytes.into_boxed_slice();
    // SAFETY: the caller gave valid pointers
    unsafe {
        *len = bytes.len();
        *filename = into_c_string(name);
    }
    Box::into_raw(bytes).cast()
}

/// Copy BODYSTRUCTURE: the server's BODYSTRUCTURE of `folder`/`uid` in one line to copy now (free with
/// `pe_string_free`). NULL when it is fetched first: then `waiting` is true and at `StructureFetched`
/// `pe_message_body_structure_to_copy` gives it; with `waiting` false it can not be fetched (beep).
///
/// # Safety
/// `core` must be live, `waiting` a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_message_copy_body_structure(
    core: *const PeCore,
    folder: i64,
    uid: u64,
    waiting: *mut bool,
) -> *mut c_char {
    // SAFETY: as the caller guarantees
    let outcome = unsafe { with(core, None, |core| core.copy_body_structure(folder, uid).ok()) };
    // SAFETY: the caller gave a valid pointer
    if let Some(waiting) = unsafe { waiting.as_mut() } {
        *waiting = matches!(outcome, Some(None));
    }
    outcome.flatten().map_or(null_mut(), into_c_string)
}

/// At `StructureFetched`: the text a waiting Copy BODYSTRUCTURE copies now (free with `pe_string_free`); NULL when
/// none waited for it, or with `failed` true when it could not be fetched (beep)
///
/// # Safety
/// `core` must be live, `failed` a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_message_body_structure_to_copy(
    core: *const PeCore,
    folder: i64,
    uid: u64,
    failed: *mut bool,
) -> *mut c_char {
    // SAFETY: as the caller guarantees
    let outcome = unsafe { with(core, None, |core| core.body_structure_to_copy(folder, uid)) };
    // SAFETY: the caller gave a valid pointer
    if let Some(failed) = unsafe { failed.as_mut() } {
        *failed = matches!(outcome, Some(Err(())));
    }
    match outcome {
        Some(Ok(text)) => into_c_string(text),
        _ => null_mut(),
    }
}

/// Copy Message Location: where `folder`/`uid` is on its server, an IMAP URL (RFC 5092); NULL when there is no
/// such folder. Free with `pe_string_free`.
///
/// # Safety
/// `core` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_message_location(core: *const PeCore, folder: i64, uid: u64) -> *mut c_char {
    // SAFETY: as the caller guarantees
    let text = unsafe { with(core, None, |core| core.message_location(folder, uid).ok()) };
    text.map_or(null_mut(), into_c_string)
}

/// Download Message Again: the copy in the store forgotten and the message downloaded again; `MessageReady`
/// follows as after `pe_message_open`
///
/// # Safety
/// `core` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_message_download_again(core: *const PeCore, folder: i64, uid: u64) -> bool {
    // SAFETY: as the caller guarantees
    unsafe { with(core, false, |core| core.download_again(folder, uid).is_ok()) }
}

/// Message Properties' General tab, its rows as the details of a message (`PeDetail`); free with
/// `pe_properties_free`
pub struct PeProperties(Rows<PeDetail>);

/// Message Properties' General tab of `folder`/`uid`: what it is, where, how large, its files, whether it is signed
/// or encrypted, when it was sent and received; NULL while its source is not in the store
///
/// # Safety
/// `core` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_message_properties(core: *const PeCore, folder: i64, uid: u64) -> *mut PeProperties {
    // SAFETY: as the caller guarantees
    let rows = unsafe { with(core, None, |core| core.message_properties(folder, uid).ok().flatten()) };
    rows.map_or(null_mut(), |rows| {
        handed(PeProperties(Rows::new(&rows, |row, strings| PeDetail {
            label: strings.add(&row.label),
            value: strings.add(&row.value),
        })))
    })
}

/// # Safety
/// `list` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_properties_count(list: *const PeProperties) -> usize {
    // SAFETY: as the caller guarantees
    Rows::count(unsafe { list.as_ref() }.map(|l| &l.0))
}

/// # Safety
/// `list` must be NULL or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_properties_get(list: *const PeProperties, index: usize) -> *const PeDetail {
    // SAFETY: as the caller guarantees
    Rows::get(unsafe { list.as_ref() }.map(|l| &l.0), index)
}

/// # Safety
/// `list` must be NULL or not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_properties_free(list: *mut PeProperties) {
    // SAFETY: as the caller guarantees
    unsafe { take_back(list) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_keep_their_runs_and_strings() {
        let line = Line {
            part: Some(2),
            label: "1.2".into(),
            runs: vec![
                pe_core::inspect::Run {
                    text: "(".into(),
                    style: RunStyle::Punctuation,
                },
                pe_core::inspect::Run {
                    text: "size: ".into(),
                    style: RunStyle::Hint,
                },
            ],
        };
        let lines = lines_of(&[line]);
        let first = &lines.lines[0];
        assert_eq!(first.part, 2);
        assert_eq!(first.run_count, 2);
        // SAFETY: the runs and strings live as long as `lines`
        let second = unsafe { &*first.runs.add(1) };
        assert_eq!(second.style, PeRunStyle::Hint);
        // SAFETY: as above
        assert_eq!(
            unsafe { std::ffi::CStr::from_ptr(second.text) }.to_str().unwrap(),
            "size: "
        );
    }
}
