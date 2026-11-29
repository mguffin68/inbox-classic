//! How a message reached the account's provider: whether the server that handed it over used TLS, as the provider's
//! own Received line says (RFC 5321 4.4, the `with` protocols of RFC 3848 and 8314).
//!
//! The same rule as [`crate::authres`]: a sender can write any Received line into a message, but not above the
//! server that receives it, which puts its line on top of everything the sender wrote. So the lines are read from the
//! top, and only while the provider wrote them:
//!
//! - a line without `from` (a relay inside the provider: Gmail's top line, `by` an address) is passed over while its
//!   `by` is the provider's or an address;
//! - the first line with `from` must be `by` one of the provider's servers ([`Verifiers::relays`]): it says how the
//!   message came in, and its `with` and comments say whether over TLS;
//! - that line is the last one read, also when the host it came from has a name under the provider's: the name the
//!   provider looked up for an address is whatever the address's owner put in its reverse DNS, so a sender could call
//!   its own server `x.google.com` and have a line of its own read next. A message that only passed between the
//!   provider's own servers is answered for that last hop, which the provider wrote.
//!
//! Anything else ends the walk without an answer: a line in other hands, a host that names itself the provider's
//! without the provider saying so (Microsoft's lines carry no looked-up names), a line with nothing to tell.

use crate::authres::{Verifiers, headers};
use pe_mime::parser::Header;

/// How the message came into the provider
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transit {
    /// Over TLS, with its version when the line names it ("1.3")
    Encrypted(Option<String>),
    /// In the clear
    Plain,
}

/// One Received line, its clauses
#[derive(Debug, Default)]
struct Line {
    /// The name the provider found for the sending host's address, from the comment after `from`; None without one
    from_looked_up: Option<String>,
    /// The name the sending host gave itself (HELO); None without `from`
    from_named: Option<String>,
    by: Option<String>,
    /// The `with` protocol, upper case
    with: Option<String>,
    /// The comments the provider wrote of its own session, for their TLS words: not the one after `from` (the name it
    /// looked up for the sending host, which that host's owner chooses), nor an `envelope-from` (the sender's address);
    /// the clauses' own words (the HELO name the sender gave, the `for` address) are never in it
    text: String,
}

/// A host name as a Received line writes it: lower case, without brackets or a trailing dot; None for an address
fn host(word: &str) -> Option<String> {
    let word = word
        .trim()
        .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    let word = word.trim_end_matches('.').to_ascii_lowercase();
    let is_name = word.contains('.')
        && word.parse::<std::net::IpAddr>().is_err()
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && word.chars().any(|c| c.is_ascii_alphabetic());
    is_name.then_some(word)
}

/// Whether `word` is an address (`by 2002:a05:...`, `[10.0.0.1]`)
fn is_address(word: &str) -> bool {
    let word = word.trim_matches(|c| c == '[' || c == ']');
    word.parse::<std::net::IpAddr>().is_ok()
        || word
            .strip_prefix("IPv6:")
            .is_some_and(|w| w.parse::<std::net::IpAddr>().is_ok())
}

fn parse(value: &str) -> Line {
    // its date after the last `;` is no clause
    let text = value.rsplit_once(';').map_or(value, |(clauses, _)| clauses);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = text.split(' ').collect();
    let mut line = Line::default();
    let mut depth = 0usize;
    // the place of the comment after `from`, and whether the comment open is kept
    let (mut from_comment, mut keeping) = (None, false);
    let mut kept: Vec<&str> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let opening = word.matches('(').count();
        let closing = word.matches(')').count();
        let next = words.get(at + 1).copied();
        if depth == 0 && opening > 0 {
            keeping = from_comment != Some(at) && !word.to_ascii_lowercase().starts_with("(envelope-from");
        }
        if keeping && (depth > 0 || opening > 0) {
            kept.push(word);
        }
        if depth == 0 && opening == 0 {
            match word.to_ascii_lowercase().as_str() {
                "from" if line.from_named.is_none() => {
                    line.from_named = Some(next.unwrap_or_default().trim_end_matches('.').to_ascii_lowercase());
                    // the comment right after it: the name the provider looked up, first
                    if let Some(comment) = words.get(at + 2).filter(|w| w.starts_with('(')) {
                        line.from_looked_up = host(comment);
                        from_comment = Some(at + 2);
                    }
                }
                "by" if line.by.is_none() => line.by = next.map(|w| w.trim_end_matches('.').to_ascii_lowercase()),
                "with" if line.with.is_none() => line.with = next.map(|w| w.to_ascii_uppercase()),
                _ => {}
            }
        }
        depth = (depth + opening).saturating_sub(closing);
    }
    line.text = kept.join(" ");
    line
}

/// What the line says of TLS: Some(version) when it says it was used ("1.3", or None without one), None when not
fn tls(line: &Line) -> Option<Option<String>> {
    let upper = line.text.to_ascii_uppercase();
    // `version=TLS1_3` (Gmail, Microsoft), `using TLSv1.3` (Postfix), `(TLS1.3)` (Exim): only where the provider
    // names the version it used, never a word that merely holds it
    let version = upper.match_indices("TLS").find_map(|(at, _)| {
        let before = &upper[..at];
        if !(before.ends_with("VERSION=") || before.ends_with("USING ") || before.ends_with('(')) {
            return None;
        }
        let rest = upper[at + 3..].trim_start_matches(['V', ' ']);
        let mut chars = rest.chars();
        let (major, sep, minor) = (chars.next()?, chars.next()?, chars.next()?);
        (major == '1' && (sep == '.' || sep == '_') && minor.is_ascii_digit()).then(|| format!("1.{minor}"))
    });
    let secure_with = matches!(
        line.with.as_deref(),
        Some("ESMTPS" | "ESMTPSA" | "SMTPS" | "LMTPS" | "LMTPSA" | "UTF8SMTPS" | "UTF8SMTPSA" | "UTF8LMTPS" | "HTTPS")
    );
    let says =
        secure_with || version.is_some() || upper.contains("GOOGLE TRANSPORT SECURITY") || upper.contains("USING TLS");
    says.then_some(version)
}

/// How the message reached the provider `verifiers` describe, None when its Received lines do not say it for sure
pub fn of(all: &[Header], verifiers: &Verifiers) -> Option<Transit> {
    let lines: Vec<Line> = headers(all, "received").map(parse).collect();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let by = line.by.as_deref()?;
        let by_provider = verifiers.relays(by);
        if line.from_named.is_none() {
            // a relay inside the provider
            if !(by_provider || is_address(by)) {
                return None;
            }
            at += 1;
            continue;
        }
        if !by_provider {
            return None;
        }
        // no looked-up name: a host that calls itself the provider's may be anyone
        if line.from_looked_up.is_none() && line.from_named.as_deref().is_some_and(|named| verifiers.relays(named)) {
            return None;
        }
        return Some(match tls(line) {
            Some(version) => Transit::Encrypted(version),
            None if line.with.is_some() => Transit::Plain,
            None => return None,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn received(lines: &[&str]) -> Vec<Header> {
        lines
            .iter()
            .map(|value| Header {
                key: "received".into(),
                original_key: "Received".into(),
                value: value.to_string(),
            })
            .collect()
    }

    fn gmail() -> Verifiers {
        Verifiers::of_host("someone@gmail.com", "imap.gmail.com")
    }

    #[test]
    fn gmail_says_tls_of_the_server_it_came_from() {
        let all = received(&[
            "by 2002:a05:7300:5a8c:b0:1a2:3b4c:5d6e with SMTP id t12csp1234567dyc; Sun, 29 Nov 2026 07:12:44 -0800 (PST)",
            "from mail.shop.com (mail.shop.com. [192.0.2.10]) by mx.google.com with ESMTPS id x1si123.45.2026.11.29 for <someone@gmail.com> (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384 bits=256/256); Sun, 29 Nov 2026 07:12:44 -0800 (PST)",
            "from localhost (localhost [127.0.0.1]) by mail.shop.com (Postfix) with ESMTP id 4F2; Sun, 29 Nov 2026 15:12:40 +0000",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Encrypted(Some("1.3".into()))));
    }

    #[test]
    fn words_the_sender_chose_say_nothing_of_tls() {
        // a HELO name, a looked-up name and an envelope sender that hold TLS and a version, on a plain line
        for line in [
            "from tls1.3.attacker.example (mail.attacker.example. [198.51.100.7]) by mx.google.com with ESMTP id a1 for <someone+tls1.3@gmail.com>; Sun, 29 Nov 2026 07:12:44 -0800",
            "from mail.attacker.example (tlsv1.2.attacker.example. [198.51.100.7]) by mx.google.com with ESMTP id a1; Sun, 29 Nov 2026 07:12:44 -0800",
            "from mail.attacker.example (mail.attacker.example. [198.51.100.7]) by mx.google.com with ESMTP (envelope-from <x@tls1.3.attacker.example>) id a1; Sun, 29 Nov 2026 07:12:44 -0800",
        ] {
            assert_eq!(of(&received(&[line]), &gmail()), Some(Transit::Plain), "{line}");
        }
    }

    #[test]
    fn postfix_and_exim_name_their_version() {
        let postfix = "from mail.shop.com (mail.shop.com [192.0.2.10]) (using TLSv1.3 with cipher TLS_AES_256_GCM_SHA384 (256/256 bits)) (No client certificate requested) by mx.google.com (Postfix) with ESMTPS id 4F2; Sun, 29 Nov 2026 07:12:44 -0800";
        assert_eq!(
            of(&received(&[postfix]), &gmail()),
            Some(Transit::Encrypted(Some("1.3".into())))
        );
        let exim = "from mail.shop.com ([192.0.2.10] helo=mail.shop.com) by mx.google.com with esmtps (TLS1.2) tls TLS_ECDHE (Exim 4.97) id 1x; Sun, 29 Nov 2026 07:12:44 -0800";
        assert_eq!(
            of(&received(&[exim]), &gmail()),
            Some(Transit::Encrypted(Some("1.2".into())))
        );
    }

    #[test]
    fn plain_esmtp_is_in_the_clear() {
        let all = received(&[
            "from mail.shop.com (mail.shop.com. [192.0.2.10]) by mx.google.com with ESMTP id x1si; Sun, 29 Nov 2026 07:12:44 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Plain));
    }

    #[test]
    fn a_sender_writing_below_the_provider_is_never_read() {
        // the provider's line says plain; the sender's own lines below it claim TLS
        let all = received(&[
            "from mail.evil.example (mail.evil.example. [198.51.100.7]) by mx.google.com with ESMTP id a1; Sun, 29 Nov 2026 07:12:44 -0800",
            "from mx.google.com (mx.google.com. [142.250.1.1]) by mx.google.com with ESMTPS (version=TLS1_3); Sun, 29 Nov 2026 07:12:40 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Plain));
    }

    #[test]
    fn a_host_naming_itself_the_providers_does_not_open_the_lines_below() {
        // it says HELO mx.google.com, but the provider found another name for its address
        let all = received(&[
            "from mx.google.com (attacker.example. [198.51.100.7]) by mx.google.com with ESMTP id a1; Sun, 29 Nov 2026 07:12:44 -0800",
            "from x (x [1.2.3.4]) by attacker.example with ESMTPS (version=TLS1_3); Sun, 29 Nov 2026 07:12:40 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Plain));
    }

    #[test]
    fn between_the_providers_own_hosts_only_the_last_hop_is_read() {
        let all = received(&[
            "from relay.google.com (relay.google.com. [10.0.0.2]) by mx.google.com with SMTP id a1; Sun, 29 Nov 2026 07:12:44 -0800",
            "from mail.shop.com (mail.shop.com. [192.0.2.10]) by relay.google.com with ESMTPS (version=TLS1_2 cipher=X); Sun, 29 Nov 2026 07:12:40 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Plain));
    }

    #[test]
    fn a_reverse_dns_name_under_the_provider_does_not_open_the_lines_below() {
        // the sender set its address's reverse DNS to a Google name and wrote the next line itself
        let all = received(&[
            "from mail.evil.example (x.google.com. [198.51.100.7]) by mx.google.com with ESMTP id a1; Sun, 29 Nov 2026 07:12:44 -0800",
            "from y (y [1.2.3.4]) by x.google.com with ESMTPS (version=TLS1_3 cipher=X); Sun, 29 Nov 2026 07:12:40 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Plain));
    }

    #[test]
    fn mail_from_the_providers_own_host_says_how_it_came_from_there() {
        // Gmail to Gmail: the next line is no line of mail-sor's, so the walk ends at this one
        let all = received(&[
            "by 2002:a05:7300:5a8c:b0:1a2:3b4c:5d6e with SMTP id t12; Sun, 29 Nov 2026 07:12:44 -0800",
            "from mail-sor-f41.google.com (mail-sor-f41.google.com. [209.85.220.41]) by mx.google.com with SMTPS id a1 for <someone@gmail.com> (Google Transport Security); Sun, 29 Nov 2026 07:12:44 -0800",
            "from evil (evil [1.2.3.4]) by mx.google.com with ESMTP; Sun, 29 Nov 2026 07:12:40 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), Some(Transit::Encrypted(None)));
    }

    #[test]
    fn a_line_in_other_hands_on_top_gives_no_answer() {
        let all = received(&[
            "from mail.shop.com (mail.shop.com. [192.0.2.10]) by mx.other.example with ESMTPS (version=TLS1_3); Sun, 29 Nov 2026 07:12:44 -0800",
        ]);
        assert_eq!(of(&all, &gmail()), None);
        assert_eq!(of(&[], &gmail()), None);
    }

    #[test]
    fn microsoft_lines_without_looked_up_names_give_no_answer_inside() {
        let outlook = Verifiers::of_host("someone@outlook.com", "outlook.office365.com");
        let all = received(&[
            "from AM0PR02MB1234.eurprd02.prod.outlook.com (2603:10a6:208:12::34) by AM9PR02MB5678.eurprd02.prod.outlook.com with HTTPS; Sun, 29 Nov 2026 15:12:44 +0000",
            "from mail.shop.com (192.0.2.10) by AM0PR02MB1234.eurprd02.prod.outlook.com (2603:10a6:208:12::34) with Microsoft SMTP Server (version=TLS1_3, cipher=TLS_AES_256_GCM_SHA384) id 15.20; Sun, 29 Nov 2026 15:12:43 +0000",
        ]);
        assert_eq!(of(&all, &outlook), None);
    }

    #[test]
    fn postfix_says_tls_in_its_comment() {
        let zone = Verifiers::of_host("someone@zone.ee", "mail.zone.eu");
        let all = received(&[
            "from mail.shop.com (mail.shop.com [192.0.2.10]) (using TLSv1.3 with cipher TLS_AES_256_GCM_SHA384 (256/256 bits)) (No client certificate requested) by mx1.zonemx.eu (Postfix) with ESMTPS id 4N; Sun, 29 Nov 2026 15:12:44 +0000",
        ]);
        assert_eq!(of(&all, &zone), Some(Transit::Encrypted(Some("1.3".into()))));
    }
}
