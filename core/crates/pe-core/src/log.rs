//! The connection log: a small text file in the profile folder (`inbox-classic.log`, next to the store) with what
//! happened to each account's sign-in and connection, for the user to look at or send when an account will not
//! connect. One line an event: the time in UTC, the account's number, the words. It is never more than two files of
//! 1 MB: past that the file becomes `inbox-classic.log.1` (the one before it goes) and a new one starts.
//!
//! What goes in is what the account's state and the servers said, never a password, a token or anything of the mail:
//! every line passes [`redact`] first, which takes out anything that looks like a token (a long run of the letters
//! tokens are made of, what follows `Bearer`, `access_token=` and the like), so a server or provider that echoes one
//! does not put it in the file.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pe_store::AccountId;

/// The log's file name in the profile folder
pub const LOG_FILE: &str = "inbox-classic.log";
/// How large a log file grows before it is rotated
const LIMIT: u64 = 1024 * 1024;
/// What a run of token letters at least this long is taken for: a token. A GUID (a trace or correlation id, 36) is
/// kept whole.
const TOKEN_LENGTH: usize = 32;
/// What takes the place of a token
const REDACTED: &str = "[redacted]";

pub(crate) struct Log {
    /// The file, None for no log
    path: Option<PathBuf>,
    /// One write at a time, the rotation with it
    lock: Mutex<()>,
}

impl Log {
    /// The log of the store at `store`: in the same folder
    pub(crate) fn beside(store: &Path) -> Log {
        Log {
            path: store.parent().map(|dir| dir.join(LOG_FILE)),
            lock: Mutex::new(()),
        }
    }

    /// No log (a status made by a test)
    #[cfg(test)]
    pub(crate) fn none() -> Log {
        Log {
            path: None,
            lock: Mutex::new(()),
        }
    }

    /// A line about `account` (0: none), redacted; a log that can not be written is let be
    pub(crate) fn write(&self, account: AccountId, text: &str) {
        let Some(path) = &self.path else { return };
        let line = line(crate::worker::unix_now(), account, text);
        let _held = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let size = std::fs::metadata(path).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 > LIMIT {
            let _ = std::fs::rename(path, path.with_extension("log.1"));
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

/// One line of the log: `2026-11-29T10:00:12Z account 3: <words>`, on one line whatever the words hold
fn line(at: i64, account: AccountId, text: &str) -> String {
    let t = pe_mime::date::DateTime::from_timestamp(at);
    let flat: String = redact(text)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z account {account}: {}\n",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        flat.trim()
    )
}

/// The letters a token is made of: base64 and base64url, and what OAuth providers add to theirs (Microsoft's `!*$`,
/// Google's `/`)
fn token_letter(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '=' | '~' | '!' | '*' | '$' | '%')
}

/// A GUID (8-4-4-4-12 hex digits): a trace or correlation id, which is no secret and what support asks for
fn guid(word: &str) -> bool {
    let groups: Vec<&str> = word.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Names whose value is a secret, in `name=value`, `name: value` and JSON's `"name": "value"` (lower case)
const SECRET_KEYS: [&str; 10] = [
    "access_token",
    "refresh_token",
    "id_token",
    "client_secret",
    "password",
    "passwd",
    "secret",
    "token",
    "code",
    "auth",
];

/// Words whose next word is a secret: `Bearer <token>`, `XOAUTH2 <initial response>` (lower case)
const SECRET_BEFORE: [&str; 2] = ["bearer", "xoauth2"];

fn is_key(word: &str) -> bool {
    SECRET_KEYS.contains(&word.to_ascii_lowercase().as_str())
}

fn is_before(word: &str) -> bool {
    SECRET_BEFORE.contains(&word.to_ascii_lowercase().as_str())
}

/// `text` without anything that may be a secret: every run of token letters with a part (dots apart, as a JWT's
/// parts are) of [`TOKEN_LENGTH`] or more but a GUID, the word after `Bearer`, and the value of a name such as
/// `refresh_token=`, `password:` or `"client_secret": "..."`
pub(crate) fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // the next word is a secret
    let mut secret_next = false;
    // a name of a secret was the last word: a `:` or `=` after it makes the next word its value
    let mut named = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let run = rest
            .find(|c: char| !(token_letter(c) || c == '.'))
            .unwrap_or(rest.len());
        if run == 0 {
            out.push(c);
            match c {
                ':' | '=' if named => secret_next = true,
                '"' | '\'' => {}
                c if c.is_whitespace() => {}
                _ => (secret_next, named) = (false, false),
            }
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let word = &rest[..run];
        rest = &rest[run..];
        named = false;
        if secret_next {
            out.push_str(REDACTED);
            secret_next = false;
            continue;
        }
        if let Some((key, value)) = word.split_once('=')
            && is_key(key)
        {
            out.push_str(key);
            out.push('=');
            match value {
                "" => secret_next = true,
                value if is_before(value) => {
                    out.push_str(value);
                    secret_next = true;
                }
                _ => out.push_str(REDACTED),
            }
            continue;
        }
        if word.split('.').any(|part| part.len() >= TOKEN_LENGTH && !guid(part)) {
            out.push_str(REDACTED);
            continue;
        }
        out.push_str(word);
        secret_next = is_before(word);
        named = is_key(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refresh token as Microsoft gives them, an access token (a JWT), Google's refresh token and an XOAUTH2 initial
    /// response (base64 of `user=...^Aauth=Bearer <token>^A^A`)
    const MICROSOFT_REFRESH: &str = "M.C552_BAY.0.U.-CvQ7!Ab3*h$Xk9pZ0LmQnR4sT8uV2wY6zA1bC5dE9fG3hJ7kL1mN5pQ9rS3tU7vW1xY5zA9bC3dE7fG1hJ5kL9mN3pQ7rS1tU5vW9xY3z";
    const JWT: &str = "eyJ0eXAiOiJKV1QiLCJhbGciOiJSUzI1NiJ9.eyJhdWQiOiJodHRwczovL291dGxvb2sub2ZmaWNlLmNvbSIsImlzcyI6Imh0dHBzOi8vc3RzIn0.c2lnbmF0dXJlLXRoYXQtaXMtbG9uZy1lbm91Z2gtdG8tYmUtYS1zaWduYXR1cmU";
    const GOOGLE_REFRESH: &str = "1//0gLkQ8mT2xHqZCgYIARAAGBASNwF-L9IrW3k0fP8u2nC4vB6xA7sD1eF5gH9jK3lM";

    fn xoauth2() -> String {
        use base64::Engine;
        let raw = format!("user=ann@contoso.example\u{1}auth=Bearer {JWT}\u{1}\u{1}");
        base64::engine::general_purpose::STANDARD.encode(raw)
    }

    fn assert_clean(text: &str, secret: &str) {
        let redacted = redact(text);
        assert!(!redacted.contains(secret), "{redacted}");
        for part in secret.split('.').filter(|part| part.len() >= 12) {
            assert!(!redacted.contains(part), "a part of the secret is left: {redacted}");
        }
        assert!(redacted.contains(REDACTED), "{redacted}");
    }

    #[test]
    fn no_token_reaches_the_log() {
        for secret in [MICROSOFT_REFRESH, JWT, GOOGLE_REFRESH, xoauth2().as_str()] {
            assert_clean(&format!("refused: {secret}"), secret);
            assert_clean(&format!("A1 AUTHENTICATE XOAUTH2 {secret}"), secret);
            assert_clean(&format!("refresh_token={secret}&grant_type=refresh_token"), secret);
            assert_clean(&format!("{{\"refresh_token\":\"{secret}\"}}"), secret);
            assert_clean(&format!("Authorization: Bearer {secret}"), secret);
        }
        // a short secret after its key
        assert_eq!(redact("password=hunter2 refused"), "password=[redacted] refused");
        assert_eq!(redact("Bearer abc123"), "Bearer [redacted]");
        assert_eq!(redact("refresh_token: short"), "refresh_token: [redacted]");
        assert_eq!(
            redact(r#"{"client_secret": "abc"}"#),
            r#"{"client_secret": "[redacted]"}"#
        );
        assert_eq!(redact("auth=Bearer abc"), "auth=Bearer [redacted]");
        // the words around a name are no value
        assert_eq!(redact("the password is wrong"), "the password is wrong");
        assert_eq!(redact("535 5.7.8 code 535 refused"), "535 5.7.8 code 535 refused");
    }

    #[test]
    fn what_support_needs_is_kept() {
        let said = "the provider refused the sign-in: invalid_grant: AADSTS70000: The provided grant has expired. \
                    Trace ID: 0f1e2d3c-4b5a-6978-8a9b-0c1d2e3f4a5b Correlation ID: a1b2c3d4-e5f6-a7b8-c9d0-e1f2a3b4c5d6 \
                    Timestamp: 2026-11-29 10:00:00Z";
        assert_eq!(redact(said), said);
        let imap = "the connection to the server failed (User is authenticated but not connected.)";
        assert_eq!(redact(imap), imap);
        let smtp = "5.7.139 Authentication unsuccessful, the user credentials were incorrect. \
                    [AM0PR02CA0001.eurprd02.prod.outlook.com 2026-11-29T10:00:00.000Z]";
        assert_eq!(redact(smtp), smtp);
    }

    #[test]
    fn lines_and_rotation() {
        assert_eq!(
            line(1_795_000_000, 3, "first\nsecond\r"),
            "2026-11-18T11:06:40Z account 3: first second\n"
        );
        let dir = pe_testkit::TempDir::new("log");
        let log = Log::beside(&dir.path().join("store.db"));
        let text = "word ".repeat(200);
        // a line of about 1 KB, more than a megabyte of them
        for _ in 0..1100 {
            log.write(1, &text);
        }
        let current = std::fs::metadata(dir.path().join(LOG_FILE)).unwrap().len();
        let older = std::fs::metadata(dir.path().join("inbox-classic.log.1")).unwrap().len();
        assert!(
            current <= LIMIT && older <= LIMIT && older > LIMIT / 2,
            "{current} {older}"
        );
        // a token written is not in either file
        log.write(2, &format!("Bearer {JWT}"));
        let read = std::fs::read_to_string(dir.path().join(LOG_FILE)).unwrap();
        let last = read.lines().last().unwrap();
        assert!(last.ends_with("account 2: Bearer [redacted]"), "{last}");
    }
}
