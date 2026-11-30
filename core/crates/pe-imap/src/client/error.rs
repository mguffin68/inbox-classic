use std::fmt;

use crate::error::{CompileError, ParseError};

/// What kind of failure an error is, for what the app does about it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The network or the server is not reachable or stopped answering: try again later
    Network,
    /// TLS failed or could not be had (a certificate to show the user, STARTTLS missing)
    Security,
    /// The credentials were refused, or no method fits them: ask the user
    Authentication,
    /// The server refused a command
    Refused,
    /// The server sent something that is not IMAP
    Protocol,
    /// The connection is closed
    Closed,
    /// The command can not be made with what the caller gave
    Usage,
}

#[derive(Debug)]
pub enum Error {
    /// Connecting, TLS, or reading and writing failed. A TLS failure carries the certificate the
    /// server presented, for the user to look at and pin.
    Net(pe_net::Error),
    /// Waiting for the server took too long
    Timeout,
    /// The server sent something that is not IMAP
    Protocol(ParseError),
    /// A value that can not be written into a command
    Command(CompileError),
    /// The server answered NO or BAD
    Refused {
        command: String,
        status: String,
        /// The response code, `TRYCREATE`, `NONEXISTENT`, ...
        code: Option<String>,
        text: String,
    },
    AuthenticationFailed {
        code: Option<String>,
        text: String,
    },
    /// The server offers no authentication method that fits the credentials
    NoAuthenticationMethod,
    /// The connection is closed, with the server's BYE text if it sent one
    Closed(Option<String>),
    /// STARTTLS was required but the server does not offer it
    StartTlsUnavailable,
    /// The server sent plaintext after agreeing to STARTTLS and before the handshake
    StartTlsInjection,
    /// A command needs a selected mailbox
    NoMailboxSelected,
    /// The server lacks the extension a command needs
    Unsupported(&'static str),
    TooManyResponses,
    Unexpected(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Net(error) => error.fmt(f),
            Error::Timeout => f.write_str("the server did not answer in time"),
            Error::Protocol(error) => write!(f, "invalid response from the server: {error}"),
            Error::Command(error) => write!(f, "invalid command: {error}"),
            Error::Refused {
                command, status, text, ..
            } => write!(f, "{command} failed ({status}): {text}"),
            Error::AuthenticationFailed { code: Some(code), text } if is_privacy_required(code) => {
                write!(
                    f,
                    "the server takes the password only over an encrypted connection: {text}"
                )
            }
            Error::AuthenticationFailed { text, .. } => write!(f, "authentication failed: {text}"),
            Error::NoAuthenticationMethod => f.write_str("the server offers no usable authentication method"),
            Error::Closed(Some(text)) => write!(f, "the server closed the connection: {text}"),
            Error::Closed(None) => f.write_str("the connection is closed"),
            Error::StartTlsUnavailable => f.write_str("the server does not offer STARTTLS"),
            Error::StartTlsInjection => f.write_str("the server sent unencrypted data during STARTTLS"),
            Error::NoMailboxSelected => f.write_str("no mailbox is selected"),
            Error::Unsupported(extension) => write!(f, "the server does not support {extension}"),
            Error::TooManyResponses => f.write_str("the server sent too many responses"),
            Error::Unexpected(text) => write!(f, "unexpected response: {text}"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    pub fn kind(&self) -> ErrorKind {
        match self {
            // the provider turned IMAP off for the mailbox, said at sign-in or in a BYE: the account's sign-in to see
            // to, in the mailbox's settings
            _ if self.is_imap_disabled() => ErrorKind::Authentication,
            Error::Net(pe_net::Error::Tls(_)) | Error::StartTlsUnavailable | Error::StartTlsInjection => {
                ErrorKind::Security
            }
            Error::Net(_) | Error::Timeout => ErrorKind::Network,
            // PRIVACYREQUIRED (RFC 5530): the password is taken only over an encrypted connection, typing it again
            // does not help
            Error::AuthenticationFailed { code: Some(code), .. } if is_privacy_required(code) => ErrorKind::Security,
            // a server that has too many connections, is not available now or tripped over itself refuses the sign-in
            // for that alone: the credentials may be good, so it is a connection that failed, tried again later
            Error::AuthenticationFailed { .. } if self.is_temporary_refusal() => ErrorKind::Network,
            Error::AuthenticationFailed { .. } | Error::NoAuthenticationMethod => ErrorKind::Authentication,
            Error::Refused { .. } => ErrorKind::Refused,
            Error::Protocol(_) | Error::TooManyResponses | Error::Unexpected(_) => ErrorKind::Protocol,
            Error::Closed(_) => ErrorKind::Closed,
            Error::Command(_) | Error::NoMailboxSelected | Error::Unsupported(_) => ErrorKind::Usage,
        }
    }
}

impl Error {
    /// The server refused one more connection: too many are open already (`[LIMIT]`, `[INUSE]`, `[UNAVAILABLE]` at
    /// sign-in, or words such as Gmail's "Too many simultaneous connections" and Dovecot's "Maximum number of
    /// connections", in a BYE too), at the greeting or at sign-in. An app with a connection to spare does without it.
    pub fn is_connection_limit(&self) -> bool {
        let Some((code, text)) = self.said() else {
            return false;
        };
        let limit_code = code.is_some_and(|code| {
            ["LIMIT", "INUSE", "UNAVAILABLE"]
                .iter()
                .any(|known| code.eq_ignore_ascii_case(known))
        });
        let text = text.to_ascii_lowercase();
        let in_words = text.contains("connection")
            && ["too many", "maximum number", "limit", "exceeded"]
                .iter()
                .any(|words| text.contains(words));
        limit_code || in_words
    }

    /// The provider says IMAP is turned off for this mailbox, at sign-in or in a BYE: Gmail's "Your account is not
    /// enabled for IMAP use" and "IMAP access is disabled for your domain", and plain words such as "IMAP is
    /// disabled". Signing in again does not help; the mailbox's settings do. Microsoft's "User is authenticated but not
    /// connected" is not one of them: see [`Error::is_mailbox_unreachable`].
    pub fn is_imap_disabled(&self) -> bool {
        let Some((_, text)) = self.said() else {
            return false;
        };
        let text = text.to_ascii_lowercase();
        [
            "not enabled for imap",
            "imap access is disabled",
            "imap is disabled",
            "imap is not enabled",
            "imap access is not enabled",
        ]
        .iter()
        .any(|words| text.contains(words))
    }

    /// Exchange Online's "User is authenticated but not connected.": its front end took the sign-in but could not
    /// reach the mailbox's back end (a failover, a mailbox being moved, a throttled back end). It is temporary and
    /// tried again like `[UNAVAILABLE]`; Exchange says the same, for good, when IMAP is turned off for the mailbox, so
    /// only an answer that lasts through fresh sign-ins over a long time counts as that (pe-core decides when). As
    /// EmailEngine's login-failure.js tells it.
    pub fn is_mailbox_unreachable(&self) -> bool {
        self.said()
            .is_some_and(|(_, text)| text.to_ascii_lowercase().contains("authenticated but not connected"))
    }

    /// A sign-in the server refused for its own temporary reasons, not for the credentials: the RFC 5530 codes of a
    /// server that can not serve the sign-in now (`[UNAVAILABLE]`, `[SERVERBUG]`, `[INUSE]`, `[LIMIT]`), too many
    /// connections said in words ([`Error::is_connection_limit`]), or [`Error::is_mailbox_unreachable`]. IMAP turned
    /// off is never one, whatever code it comes with. `[AUTHENTICATIONFAILED]`, `[AUTHORIZATIONFAILED]`, `[EXPIRED]`
    /// and `[PRIVACYREQUIRED]` are the server's verdict on the credentials.
    pub fn is_temporary_refusal(&self) -> bool {
        if self.is_imap_disabled() {
            return false;
        }
        // [UNAVAILABLE], [INUSE] and [LIMIT] are connection limits already
        let temporary = self
            .said()
            .and_then(|(code, _)| code)
            .is_some_and(|code| code.eq_ignore_ascii_case("SERVERBUG"));
        temporary || self.is_connection_limit() || self.is_mailbox_unreachable()
    }

    /// The response code and the words of a refusal or a BYE
    fn said(&self) -> Option<(Option<&str>, &str)> {
        match self {
            Error::Closed(Some(text)) => Some((None, text)),
            Error::AuthenticationFailed { code, text } | Error::Refused { code, text, .. } => {
                Some((code.as_deref(), text))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_limits_are_told_from_other_refusals() {
        let closed = |text: &str| Error::Closed(Some(text.into()));
        let login = |code: Option<&str>, text: &str| Error::AuthenticationFailed {
            code: code.map(Into::into),
            text: text.into(),
        };
        assert!(closed("Too many connections").is_connection_limit());
        assert!(
            closed("Maximum number of connections from user+IP exceeded (mail_max_userip_connections=10)")
                .is_connection_limit()
        );
        assert!(login(Some("ALERT"), "Too many simultaneous connections. (Failure)").is_connection_limit());
        assert!(login(Some("LIMIT"), "Try later").is_connection_limit());
        assert!(login(Some("UNAVAILABLE"), "Backend down").is_connection_limit());
        assert!(!login(Some("AUTHENTICATIONFAILED"), "Invalid credentials").is_connection_limit());
        assert!(!login(None, "Login failed").is_connection_limit());
        assert!(!closed("Autologout; idle for too long").is_connection_limit());
        assert!(!Error::Closed(None).is_connection_limit());
        assert!(!Error::Timeout.is_connection_limit());
    }

    #[test]
    fn a_full_or_unavailable_server_is_no_refused_sign_in() {
        let login = |code: Option<&str>, text: &str| Error::AuthenticationFailed {
            code: code.map(Into::into),
            text: text.into(),
        };
        for full in [
            login(Some("LIMIT"), "Try later"),
            login(Some("INUSE"), "Mailbox in use"),
            login(Some("UNAVAILABLE"), "Backend down"),
            login(Some("ALERT"), "Too many simultaneous connections. (Failure)"),
        ] {
            assert_eq!(full.kind(), ErrorKind::Network, "{full}");
        }
        assert_eq!(
            login(Some("AUTHENTICATIONFAILED"), "Invalid credentials").kind(),
            ErrorKind::Authentication
        );
    }

    #[test]
    fn imap_turned_off_is_told_from_a_wrong_password() {
        let login = |code: Option<&str>, text: &str| Error::AuthenticationFailed {
            code: code.map(Into::into),
            text: text.into(),
        };
        for off in [
            login(
                Some("ALERT"),
                "Your account is not enabled for IMAP use. Please visit your Gmail settings page and enable your \
                 account for IMAP access. (Failure)",
            ),
            login(
                Some("ALERT"),
                "IMAP access is disabled for your domain. Please contact your domain administrator for questions \
                 about this feature. (Failure)",
            ),
            login(Some("UNAVAILABLE"), "IMAP is disabled for this mailbox"),
        ] {
            assert!(off.is_imap_disabled(), "{off}");
            assert_eq!(off.kind(), ErrorKind::Authentication, "{off}");
        }
        let bye = Error::Closed(Some("Your account is not enabled for IMAP use. (Failure)".into()));
        assert!(bye.is_imap_disabled());
        assert_eq!(bye.kind(), ErrorKind::Authentication);
        assert!(!login(Some("AUTHENTICATIONFAILED"), "Invalid credentials").is_imap_disabled());
        assert!(!login(None, "AUTHENTICATE failed.").is_imap_disabled());
        assert!(!login(None, "User is authenticated but not connected.").is_imap_disabled());
        assert!(!Error::Timeout.is_imap_disabled());
    }

    /// What each answer to a sign-in means, as EmailEngine's login-failure.js tells them: the server's own temporary
    /// trouble is a connection that failed, tried again later; a verdict on the credentials asks the user
    #[test]
    fn each_refused_sign_in_is_told_temporary_or_not() {
        let login = |code: Option<&str>, text: &str| Error::AuthenticationFailed {
            code: code.map(Into::into),
            text: text.into(),
        };
        for temporary in [
            login(None, "User is authenticated but not connected."),
            login(None, "USER IS AUTHENTICATED BUT NOT CONNECTED"),
            login(Some("UNAVAILABLE"), "Backend down"),
            login(
                Some("SERVERBUG"),
                "Internal error occurred. Refer to server log for more information.",
            ),
            login(Some("serverbug"), "Oops"),
            login(Some("INUSE"), "Mailbox in use"),
            login(Some("LIMIT"), "Try later"),
            login(Some("ALERT"), "Too many simultaneous connections. (Failure)"),
        ] {
            assert!(temporary.is_temporary_refusal(), "{temporary}");
            assert_eq!(temporary.kind(), ErrorKind::Network, "{temporary}");
        }
        for verdict in [
            login(Some("AUTHENTICATIONFAILED"), "Invalid credentials (Failure)"),
            login(Some("AUTHORIZATIONFAILED"), "Not allowed"),
            login(Some("EXPIRED"), "Password expired"),
            login(None, "AUTHENTICATE failed."),
            login(None, "LOGIN failed."),
            login(Some("UNAVAILABLE"), "IMAP is disabled for this mailbox"),
            login(Some("ALERT"), "Your account is not enabled for IMAP use. (Failure)"),
        ] {
            assert!(!verdict.is_temporary_refusal(), "{verdict}");
            assert_eq!(verdict.kind(), ErrorKind::Authentication, "{verdict}");
        }
        let unreachable = login(None, "User is authenticated but not connected.");
        assert!(unreachable.is_mailbox_unreachable() && !unreachable.is_imap_disabled());
        // in a BYE too: a closed connection, tried again
        let bye = Error::Closed(Some("User is authenticated but not connected.".into()));
        assert!(bye.is_mailbox_unreachable());
        assert_eq!(bye.kind(), ErrorKind::Closed);
        assert!(!login(None, "Invalid credentials").is_mailbox_unreachable());
        assert!(!Error::Timeout.is_mailbox_unreachable() && !Error::Timeout.is_temporary_refusal());
    }
}

fn is_privacy_required(code: &str) -> bool {
    code.eq_ignore_ascii_case("PRIVACYREQUIRED")
}

impl From<pe_net::Error> for Error {
    fn from(error: pe_net::Error) -> Self {
        Error::Net(error)
    }
}

impl From<ParseError> for Error {
    fn from(error: ParseError) -> Self {
        Error::Protocol(error)
    }
}

impl From<CompileError> for Error {
    fn from(error: CompileError) -> Self {
        Error::Command(error)
    }
}

#[cfg(test)]
mod privacy_tests {
    use super::*;

    #[test]
    fn a_login_refused_for_lack_of_encryption_is_a_security_problem() {
        let refused = |code: Option<&str>| Error::AuthenticationFailed {
            code: code.map(str::to_string),
            text: "x".into(),
        };
        assert_eq!(refused(Some("PRIVACYREQUIRED")).kind(), ErrorKind::Security);
        assert!(
            refused(Some("privacyrequired"))
                .to_string()
                .contains("encrypted connection")
        );
        assert_eq!(refused(Some("AUTHENTICATIONFAILED")).kind(), ErrorKind::Authentication);
        assert_eq!(refused(None).kind(), ErrorKind::Authentication);
    }
}
