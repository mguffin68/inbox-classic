//! A contact's keys as its window shows them: one row for each address of the card, in the card's order, as the
//! window has the addresses now (added or removed since it opened, saved or not). Each row is that address's key in
//! use (still one per address: nothing is ever encrypted to two keys for one address), in the words and colour the
//! compose window gives a recipient, with its own Find Key and the decision about a newer key waiting for it. A key
//! holding several of the card's addresses shows on each of their rows. The words come from the core's own data: the
//! address, the fingerprint and where the key came from, never a key's user id.

use pe_i18n::{Text, tr_args};
use pe_store::normal_address;

use crate::compose_keys::RecipientKey;
use crate::keys::{KeySource, fingerprint_tail};
use crate::protect::Tone;
use crate::worker::unix_now;
use crate::{Core, Result};

/// The key of one address of a card, a row of its window's keys
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressKey {
    /// The address as the card has it
    pub address: String,
    /// The key in use for it (upper case hex), for Verify; None without one
    pub fingerprint: Option<String>,
    pub key: RecipientKey,
    /// The colour of its mark: green verified, blue found or own, amber for a key that can not be used, grey for none
    pub tone: Tone,
    /// The key in words: "Key verified", "Key not verified", "No key", "No key: none was found on 3 May 2027. Ask them
    /// to send you their public key."
    pub text: String,
    /// The key in use in short, the last four groups of its fingerprint and where it came from: "21C0 9F3A 77B2 0D4E
    /// · From keys.openpgp.org"; empty without one
    pub detail: String,
    /// "A different key for bob@example.net was found on 3 May 2027.", when one waits for the user's decision (Use
    /// the New Key or Keep the Current One)
    pub pending: Option<String>,
    /// The row offers Find Key: the address is one, has no key that can encrypt, and is not the user's own
    pub offers_find: bool,
    /// Find Key can be clicked now: not while it is looked up, nor within a minute of the last time
    pub can_find: bool,
    /// Verify applies: a correspondent's key in use
    pub can_verify: bool,
}

impl Core {
    /// The key of each of `addresses` (a card's, as its window has them now, the default first), a row each; an
    /// address given twice is a row each, one that is not a mailbox a row with no key and no Find Key
    pub fn contact_address_keys(&self, addresses: &[String]) -> Result<Vec<AddressKey>> {
        let now = unix_now();
        addresses.iter().map(|address| self.address_key(address, now)).collect()
    }

    fn address_key(&self, shown: &str, now: i64) -> Result<AddressKey> {
        let address = normal_address(shown);
        let (key, mut text, pending) = self.recipient_key(&address, "", now)?;
        // looked up in vain: the row says so with what to do, the one place that says it
        if key == RecipientKey::Missing
            && let Some((at, false)) = self.store().pgp_lookup(&address)?
        {
            text = tr_args(
                Text::PgpContactNotFound,
                &[("date", (&crate::calendar::local_date(at)).into())],
            );
        }
        let fingerprint = match key {
            RecipientKey::Own | RecipientKey::Looking | RecipientKey::Missing => None,
            RecipientKey::Verified | RecipientKey::Found | RecipientKey::Unusable => {
                self.store().pgp_peer(&address)?.and_then(|peer| peer.fingerprint)
            }
        };
        // from the stored key itself: its fingerprint and where it came from, nothing a key says of itself
        let detail = match &fingerprint {
            Some(fingerprint) => self.store().pgp_key(fingerprint)?.map_or_else(String::new, |stored| {
                let tail = fingerprint_tail(&pe_pgp::grouped(fingerprint));
                format!("{tail} \u{b7} {}", KeySource::words(&stored.source))
            }),
            None => String::new(),
        };
        let offers_find = !key.usable() && key != RecipientKey::Own && crate::book::is_mailbox(shown);
        let can_find = offers_find && self.may_ask_again(&address, now)?;
        Ok(AddressKey {
            address: shown.trim().to_string(),
            can_verify: fingerprint.is_some(),
            fingerprint,
            // a contact without a key is nothing to warn about here, as it is for a message to encrypt
            tone: match key {
                RecipientKey::Missing => Tone::Neutral,
                _ => key.tone(),
            },
            key,
            text,
            detail,
            pending,
            offers_find,
            can_find,
        })
    }

    /// Find Key on one address of a contact's window, saved or not: looked up in its domain's Web Key Directory, then
    /// on keys.openpgp.org (unless Settings turns it off), as Recipients' Keys' Find Key does: not within a minute of
    /// the last time, nor while it is looked up. [`crate::Event::KeysFound`] follows with the request; None when it
    /// can not be asked now ([`AddressKey::can_find`]).
    pub fn contact_find_key(&self, address: &str) -> Result<Option<u64>> {
        // the row says what became of the address, so the words under the rows do not say it again
        self.find_key_again(address, crate::lookup::Misses::OnRows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_form_is_the_last_four_groups() {
        assert_eq!(
            fingerprint_tail("8A3F 21C0 9F3A 77B2 0D4E  1111 2222 3333 4444 5555"),
            "2222 3333 4444 5555"
        );
        assert_eq!(fingerprint_tail("AB CD"), "AB CD");
    }
}
