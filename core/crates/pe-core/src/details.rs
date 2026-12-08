//! A message's details, as its header shows them when its line of recipients is clicked open: everyone it names in
//! full, when it was sent, and what the provider and the core found out about it (how it came in, who signed it, its
//! OpenPGP state). Each row a label and its value, in the reader's words; the apps lay them out.

use crate::authres::{Verdict, Verifiers, aligned};
use crate::transit::Transit;
use pe_i18n::{Text, tr, tr_args};
use pe_mime::parser::{Message, ParsedAddress, text_addresses};

/// One line of the details: its label ("To") and its value
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DetailRow {
    pub label: String,
    pub value: String,
}

pub(crate) fn row(label: Text, value: String) -> Option<DetailRow> {
    (!value.trim().is_empty()).then(|| DetailRow {
        label: tr(label),
        value,
    })
}

/// The addresses of `list`, lower case, a group's members flattened
fn addresses(list: &[ParsedAddress]) -> Vec<String> {
    let mut all: Vec<String> = list
        .iter()
        .flat_map(|a| a.mailboxes())
        .map(|m| m.address.to_ascii_lowercase())
        .collect();
    all.sort();
    all
}

/// What the transit line says
fn transit_text(transit: &Transit) -> String {
    match transit {
        Transit::Encrypted(Some(version)) => {
            tr_args(Text::DetailsTransitTlsVersion, &[("version", version.as_str().into())])
        }
        Transit::Encrypted(None) => tr(Text::DetailsTransitTls),
        Transit::Plain => tr(Text::DetailsTransitPlain),
    }
}

/// The domains of the DKIM signatures the provider passed that are aligned with the From domain, each once
fn aligned_signers(message: &Message, verifiers: &Verifiers) -> Vec<String> {
    let Some(ParsedAddress::Mailbox(from)) = &message.from else {
        return Vec::new();
    };
    let mut signers: Vec<String> = Verdict::of(&message.headers, verifiers)
        .map(|verdict| verdict.signers())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| aligned(d, &from.address))
        .collect();
    signers.sort();
    signers.dedup();
    signers
}

/// The details of `message`: From, To, Cc, Reply-To when it differs from From, the date as `date` says it; then how
/// it came in, the aligned signers and `protection` (an OpenPGP message's bar), each only when there is something to
/// say
pub(crate) fn of(message: &Message, date: &str, verifiers: &Verifiers, protection: Option<&str>) -> Vec<DetailRow> {
    let from = message.from.as_slice();
    let reply_to = if addresses(&message.reply_to) == addresses(from) {
        String::new()
    } else {
        text_addresses(&message.reply_to)
    };
    [
        row(Text::HeaderFrom, text_addresses(from)),
        row(Text::HeaderTo, text_addresses(&message.to)),
        row(Text::HeaderCc, text_addresses(&message.cc)),
        row(Text::HeaderReplyTo, reply_to),
        row(Text::HeaderDate, date.to_string()),
        row(
            Text::DetailsTransit,
            crate::transit::of(&message.headers, verifiers)
                .map(|t| transit_text(&t))
                .unwrap_or_default(),
        ),
        row(Text::DetailsSignedBy, aligned_signers(message, verifiers).join(", ")),
        row(Text::HeaderSecurity, protection.unwrap_or_default().to_string()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(source: &str) -> Vec<(String, String)> {
        let message = pe_mime::parser::parse(source.as_bytes()).unwrap();
        let verifiers = Verifiers::of_host("someone@gmail.com", "imap.gmail.com");
        of(&message, "Sunday", &verifiers, None)
            .into_iter()
            .map(|r| (r.label, r.value))
            .collect()
    }

    #[test]
    fn everyone_in_full_and_what_the_provider_found() {
        let rows = details(
            "Received: from mail.shop.com (mail.shop.com. [192.0.2.10]) by mx.google.com with ESMTPS id a1 \
             (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384 bits=256/256); Sun, 29 Nov 2026 07:12:44 -0800\r\n\
             Authentication-Results: mx.google.com; dkim=pass header.i=@news.shop.com header.s=s1; \
             dkim=pass header.i=@esp.example header.s=s2; spf=pass smtp.mailfrom=shop.com\r\n\
             From: Shop <news@shop.com>\r\n\
             To: Ann <ann@example.com>, Bob <bob@example.com>, Carol <carol@example.com>\r\n\
             Cc: Dave <dave@example.com>\r\n\
             Reply-To: Help <help@shop.com>\r\n\
             Subject: Hi\r\n\r\nHello\r\n",
        );
        let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels,
            ["From", "To", "Cc", "Reply-To", "Date", "Delivery", "Signed by"]
        );
        assert!(rows[1].1.contains("Carol <carol@example.com>"), "{rows:?}");
        assert_eq!(rows[5].1, "Encrypted connection (TLS 1.3)");
        // the email service's own signature is not the sender's
        assert_eq!(rows[6].1, "news.shop.com");
    }

    #[test]
    fn says_nothing_it_does_not_know() {
        // a verdict in a name Gmail accounts do not trust, no Received line, Reply-To the same as From
        let rows = details(
            "Authentication-Results: evil.example; dkim=pass header.d=shop.com\r\n\
             From: Shop <news@shop.com>\r\nTo: ann@example.com\r\nReply-To: NEWS@shop.com\r\n\r\nHi\r\n",
        );
        let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["From", "To", "Date"]);
    }
}
