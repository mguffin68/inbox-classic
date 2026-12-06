//! Connections to mail servers, shared by IMAP (pe-imap) and SMTP (pe-smtp), and the pictures of messages from the
//! internet (`picture`), only from its public addresses (`address`), through the system's proxy (`proxy`).
#![forbid(unsafe_code)]

pub mod address;
pub mod http;
pub mod picture;
pub mod proxy;
pub mod session;
pub mod stream;
pub mod tls;

pub use session::{Credentials, Direction, WireLog};
pub use stream::{Error, Security, Stream};
pub use tls::{TlsFailure, TlsFailureKind, Trust};
