//! The Message Inspector (inspect.rs) on the structure fixtures ImapKit Desktop's Structure view is tested with
//! (`fixtures/structure`, from imapkit-desktop's `shell/fixtures/structure`): the part numbers, depths, types and
//! encodings agree with ImapKit Desktop's golden outlines (`<name>.outline.txt`, made from ImapKit's own
//! BODYSTRUCTURE), and the whole of each row is kept in `<name>.inspect.txt` (`PE_UPDATE_GOLDEN=1` writes them).

use std::path::{Path, PathBuf};

use pe_core::inspect::{self, Inspection, Level, RunStyle, Wire};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structure")
}

fn names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|name| name.strip_suffix(".eml").map(str::to_string))
        .collect();
    names.sort();
    names
}

fn inspect_fixture(name: &str) -> (Vec<u8>, Inspection) {
    let source = std::fs::read(fixtures().join(format!("{name}.eml"))).unwrap();
    let inspection = inspect::inspect(source.clone(), source.len(), 7, "Sample", &Wire::None);
    (source, inspection)
}

/// `<number> | <depth> | <type> | <encoding>` as ImapKit Desktop's golden files have them
fn shape(inspection: &Inspection) -> Vec<String> {
    inspection
        .parts
        .iter()
        .map(|p| {
            let multipart = p.content_type.starts_with("multipart/");
            let number = if p.section.is_empty() { "-" } else { &p.section };
            let encoding = if multipart { "-" } else { &p.encoding };
            format!("{number} | {} | {} | {encoding}", p.depth, p.content_type)
        })
        .collect()
}

#[test]
fn parts_are_numbered_and_nested_as_imapkit_numbers_them() {
    let names = names();
    assert!(names.len() >= 13, "the fixtures are there: {names:?}");
    for name in names {
        let (_, inspection) = inspect_fixture(&name);
        let golden = std::fs::read_to_string(fixtures().join(format!("{name}.outline.txt"))).unwrap();
        let expected: Vec<String> = golden
            .lines()
            .map(|line| line.split(" | ").take(4).collect::<Vec<_>>().join(" | "))
            .collect();
        assert_eq!(shape(&inspection), expected, "{name}");
    }
}

/// Every field of every row, and the problems, as the inspector shows them
fn rows(inspection: &Inspection) -> String {
    let mut out = String::new();
    for (index, p) in inspection.parts.iter().enumerate() {
        let problems: Vec<String> = inspection
            .problems
            .iter()
            .filter(|problem| problem.part == index)
            .map(|problem| format!("{:?}: {}", problem.level, problem.text))
            .collect();
        out.push_str(&format!(
            "{} | {} | {} | {} | {} | lines {}-{}-{} | {} | {} | {} | {}\n",
            if p.section.is_empty() { "-" } else { &p.section },
            p.depth,
            p.content_type,
            p.encoding,
            p.size,
            p.header_line,
            p.body_line,
            p.end_line,
            p.fetch_body,
            p.fetch_headers,
            if p.details.is_empty() { "-" } else { &p.details },
            if problems.is_empty() {
                "-".to_string()
            } else {
                problems.join("; ")
            },
        ));
    }
    out
}

#[test]
fn rows_match_their_golden_files() {
    let update = std::env::var_os("PE_UPDATE_GOLDEN").is_some();
    for name in names() {
        let (_, inspection) = inspect_fixture(&name);
        let path = fixtures().join(format!("{name}.inspect.txt"));
        let actual = rows(&inspection);
        if update {
            std::fs::write(&path, &actual).unwrap();
            continue;
        }
        let golden =
            std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path:?}: PE_UPDATE_GOLDEN=1 writes it"));
        assert_eq!(actual, golden, "{name}");
    }
}

#[test]
fn a_part_lies_where_its_lines_say() {
    let (source, inspection) = inspect_fixture("mixed-alternative-related");
    let lines: Vec<&[u8]> = source.split(|b| *b == b'\n').collect();
    let png = inspection.parts.iter().find(|p| p.content_type == "image/png").unwrap();
    assert_eq!(png.section, "1.2.2");
    assert_eq!(png.fetch_body, "BODY[1.2.2]");
    assert_eq!(png.fetch_headers, "BODY[1.2.2.MIME]");
    assert!(lines[png.header_line].starts_with(b"Content-Type: image/png"));
    assert!(png.body_line > png.header_line && png.end_line > png.body_line);
    // the line after the part is its multipart's delimiter
    assert!(lines[png.end_line].starts_with(b"--r"));
    // the source text has the same lines
    let shown: Vec<&str> = inspection.source_text.split("\r\n").collect();
    assert!(shown[png.header_line].starts_with("Content-Type: image/png"));
    let root = &inspection.parts[0];
    assert_eq!(
        (root.fetch_body.as_str(), root.fetch_headers.as_str()),
        ("BODY[TEXT]", "BODY[HEADER]")
    );
    assert_eq!(inspection.parts[6].fetch_command, "UID FETCH 7 (BODY.PEEK[2])");
    assert!(!root.tint_body && png.tint_body);
    assert_eq!(png.size_text, pe_core::format_size(96));
    assert!(
        png.size_fraction > 0.0 && png.size_fraction < 1.0 && root.size_text.is_empty() && root.size_fraction == 0.0
    );
}

#[test]
fn an_attached_message_is_opened_and_numbered_under_its_part() {
    let (_, inspection) = inspect_fixture("forward-chain");
    let inner = inspection
        .parts
        .iter()
        .find(|p| p.section.is_empty() && p.depth == 2)
        .unwrap();
    assert_eq!(inner.fetch_body, "BODY[2.TEXT]");
    assert_eq!(inner.fetch_headers, "BODY[2.HEADER]");
    let headers = inspection.headers(inspection.parts.iter().position(|p| std::ptr::eq(p, inner)).unwrap());
    assert!(headers.iter().any(|l| {
        l.runs
            .first()
            .is_some_and(|r| r.style == RunStyle::Name && r.text == "Subject:")
    }));
}

#[test]
fn the_problems_of_broken_messages_are_found() {
    let problems = |name: &str| {
        let (_, inspection) = inspect_fixture(name);
        inspection.problems
    };
    assert!(
        problems("missing-boundary")
            .iter()
            .any(|p| p.part == 0 && p.level == Level::Warning)
    );
    let cid = problems("unmatched-cid");
    assert!(cid.iter().any(|p| p.part == 1 && p.text.contains("cid:")));
    assert!(problems("mixed-alternative-related").is_empty());
    let deep = problems("deep-nesting");
    assert!(deep.iter().all(|p| p.level != Level::Warning), "{deep:?}");
}

/// The fixture's BODYSTRUCTURE as ImapKit sends it
const MIXED: &str = "* 1 FETCH (UID 7 BODYSTRUCTURE (((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \
    \"QUOTED-PRINTABLE\" 38 0 NIL NIL NIL NIL)((\"TEXT\" \"HTML\" (\"CHARSET\" \"utf-8\") NIL NIL \"7BIT\" 65 0 NIL NIL \
    NIL NIL)(\"IMAGE\" \"PNG\" NIL \"<logo@example.com>\" NIL \"BASE64\" 96 NIL (\"INLINE\" (\"FILENAME\" \"logo.png\")) \
    NIL NIL) \"RELATED\" (\"BOUNDARY\" \"r\") NIL NIL NIL) \"ALTERNATIVE\" (\"BOUNDARY\" \"a\") NIL NIL NIL)(\"APPLICATION\" \
    \"PDF\" NIL NIL NIL \"BASE64\" 104 NIL (\"ATTACHMENT\" (\"FILENAME\" \"invoice.pdf\")) NIL NIL) \"MIXED\" \
    (\"BOUNDARY\" \"m\") NIL NIL NIL))";

fn wire_tokens(response: &str) -> Vec<pe_imap::Token> {
    let parsed = pe_imap::parse(response.as_bytes(), Vec::new()).unwrap();
    let pe_imap::Token::List(items) = &parsed.attributes[1] else {
        panic!("a FETCH")
    };
    items[3].as_list().unwrap().to_vec()
}

#[test]
fn the_servers_body_structure_is_shown_and_compared() {
    let source = std::fs::read(fixtures().join("mixed-alternative-related.eml")).unwrap();
    let tokens = wire_tokens(MIXED);
    let inspection = inspect::inspect(
        source.clone(),
        source.len(),
        7,
        "Sample",
        &Wire::Fetched(std::sync::Arc::new(tokens.clone())),
    );
    assert!(inspection.problems.is_empty(), "{:?}", inspection.problems);
    assert!(inspection.wire_state.is_empty());
    let text = inspection.wire_text.clone().unwrap();
    assert!(text.starts_with("(((\"TEXT\" \"PLAIN\""));
    assert!(text.ends_with("\"MIXED\" (\"BOUNDARY\" \"m\") NIL NIL NIL)"));
    // a line for each part and one for each multipart's end, each labelled with its part number where it starts
    let labels: Vec<&str> = inspection
        .wire
        .iter()
        .map(|l| l.label.as_str())
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(labels, ["1", "1.1", "1.2", "1.2.1", "1.2.2", "2"]);
    let png = inspection.wire.iter().find(|l| l.label == "1.2.2").unwrap();
    assert_eq!(png.part, inspection.parts.iter().position(|p| p.section == "1.2.2"));
    assert!(png.text(true).contains("encoding: \"BASE64\""));
    assert!(!png.text(false).contains("encoding:"));
    assert!(png.runs.iter().any(|r| r.style == RunStyle::Number && r.text == "96"));

    // a server that says otherwise
    let other = MIXED.replace("\"IMAGE\" \"PNG\"", "\"IMAGE\" \"JPEG\"");
    let inspection = inspect::inspect(
        source.clone(),
        source.len(),
        7,
        "Sample",
        &Wire::Fetched(std::sync::Arc::new(wire_tokens(&other))),
    );
    let png = inspection.parts.iter().position(|p| p.section == "1.2.2").unwrap();
    assert!(
        inspection
            .problems
            .iter()
            .any(|p| p.part == png && p.text.contains("image/jpeg, base64"))
    );
    assert_eq!(inspection.parts[png].level, Level::Warning);

    let failed = inspect::inspect(source.clone(), source.len(), 7, "", &Wire::Failed("NO gone".into()));
    assert!(failed.wire.is_empty() && failed.wire_state.contains("NO gone"));
}

#[test]
fn a_parts_content_raw_decoded_and_as_a_file() {
    let (_, inspection) = inspect_fixture("mixed-alternative-related");
    let plain = inspection.parts.iter().position(|p| p.section == "1.1").unwrap();
    let (raw, note) = inspection.content(plain, false);
    let (decoded, decoded_note) = inspection.content(plain, true);
    assert_ne!(raw, decoded);
    assert!(note.contains("BODY[1.1]"));
    assert!(decoded_note.contains("BINARY[1.1]") && decoded_note.contains("text/plain"));
    let png = inspection.parts.iter().position(|p| p.section == "1.2.2").unwrap();
    let (hex, _) = inspection.content(png, true);
    assert!(hex.starts_with("00000000  89 50 4e 47"), "{hex}");
    let (name, bytes) = inspection.part_file(png).unwrap();
    assert_eq!(name, "logo.png");
    assert!(bytes.starts_with(b"\x89PNG"));
    let (name, _) = inspection.part_file(0).unwrap();
    assert_eq!(name, "part-message.eml");
}

#[test]
fn a_message_location_is_an_imap_url() {
    assert_eq!(
        inspect::imap_url(
            "me@example.com",
            "imap.example.com",
            993,
            "Work/Ünits 1",
            Some(1700000000),
            4127
        ),
        "imap://me%40example.com@imap.example.com:993/Work/%C3%9Cnits%201;UIDVALIDITY=1700000000/;UID=4127"
    );
    assert_eq!(
        inspect::imap_url("u", "h", 143, "INBOX", None, 1),
        "imap://u@h/INBOX/;UID=1"
    );
}

#[test]
fn values_from_mail_are_made_safe() {
    let raw = b"From: a@example.com\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\n\
        Content-Type: application/octet-stream; name=\"evil\x1b[31m\xe2\x80\xaename.txt\"\r\n\r\nx\r\n--b--\r\n";
    let inspection = inspect::inspect(raw.to_vec(), raw.len(), 1, "s", &Wire::None);
    let details = &inspection.parts[1].details;
    assert!(
        !details.chars().any(|c| c.is_control() || c == '\u{202e}'),
        "{details:?}"
    );
}

#[test]
fn a_long_line_is_the_problem_of_its_own_part_only() {
    let line = "A".repeat(1200);
    let raw = format!(
        "Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n--m\r\nContent-Type: multipart/related; boundary=\"r\"\r\n\r\n\
         --r\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\n\r\n{line}\r\n--r--\r\n--m--\r\n"
    );
    let inspection = inspect::inspect(raw.clone().into_bytes(), raw.len(), 1, "s", &Wire::None);
    let warned: Vec<&str> = inspection
        .problems
        .iter()
        .filter(|p| p.level == Level::Warning)
        .map(|p| inspection.parts[p.part].section.as_str())
        .collect();
    assert_eq!(warned, ["1.1"], "{:?}", inspection.problems);
}

#[test]
fn a_message_of_one_part_is_decoded_as_its_part() {
    let raw = b"From: a@example.com\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nSGVsbG8=\r\n";
    let inspection = inspect::inspect(raw.to_vec(), raw.len(), 1, "s", &Wire::None);
    let (text, note) = inspection.content(0, true);
    assert_eq!(text.trim_end(), "Hello", "{note}");
    assert!(note.contains("BINARY[1]"), "{note}");
}

#[test]
fn a_parts_lines_in_wire_and_the_worst_problem() {
    let source = std::fs::read(fixtures().join("mixed-alternative-related.eml")).unwrap();
    let inspection = inspect::inspect(
        source.clone(),
        source.len(),
        7,
        "Sample",
        &Wire::Fetched(std::sync::Arc::new(wire_tokens(MIXED))),
    );
    assert!(!inspection.wire_fetching);
    assert_eq!(inspection.problems_level(), Level::None);
    // a multipart's lines in Wire hold its parts' lines
    let related = inspection.parts.iter().find(|p| p.section == "1.2").unwrap();
    let png = inspection.parts.iter().find(|p| p.section == "1.2.2").unwrap();
    let (first, end) = related.wire_lines.unwrap();
    let (png_first, png_end) = png.wire_lines.unwrap();
    assert!(
        first < png_first && png_end < end,
        "{:?} {:?}",
        related.wire_lines,
        png.wire_lines
    );
    assert_eq!(inspection.wire[png_first].label, "1.2.2");

    let fetching = inspect::inspect(source.clone(), source.len(), 7, "Sample", &Wire::Fetching);
    assert!(fetching.wire_fetching && fetching.parts.iter().all(|p| p.wire_lines.is_none()));
    let (_, broken) = inspect_fixture("missing-boundary");
    assert_eq!(broken.problems_level(), Level::Warning);
}

#[test]
fn a_large_part_is_decoded_only_as_far_as_it_is_shown() {
    use base64::Engine as _;
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
    let lines: Vec<&str> = encoded
        .as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    let raw = format!(
        "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: application/octet-stream\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--b--\r\n",
        lines.join("\r\n")
    );
    let inspection = inspect::inspect(raw.clone().into_bytes(), raw.len(), 1, "s", &Wire::None);
    let (hex, note) = inspection.content(1, true);
    // the whole part's size, though only its start is shown
    assert!(note.contains(&pe_core::format_size(200_000)), "{note}");
    assert!(hex.starts_with("00000000  00 01 02 03"));
    assert!(hex.lines().count() < 4200, "{}", hex.lines().count());
    let (_, bytes) = inspection.part_file(1).unwrap();
    assert_eq!(bytes, data);
}
