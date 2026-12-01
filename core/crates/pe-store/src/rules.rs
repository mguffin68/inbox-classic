//! Message rules: a search query and what to do with the new mail of an Inbox that matches it, kept in the order the
//! user put them in (pe-core rules.rs runs them)

use rusqlite::{OptionalExtension, params};

use crate::{AccountId, FolderId, Result, Store};

pub type RuleId = i64;

/// A message rule
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rule {
    pub id: RuleId,
    pub enabled: bool,
    pub name: String,
    /// The account whose Inbox it is for, None for every account's
    pub account: Option<AccountId>,
    /// What the new mail has to match, in the search box's words
    pub query: String,
    /// Moved to this folder (of the account the folder is in)
    pub move_to: Option<FolderId>,
    pub mark_read: bool,
    pub flag: bool,
    pub archive: bool,
    pub junk: bool,
    /// Into Deleted Items
    pub remove: bool,
    /// Not announced as new mail
    pub quiet: bool,
}

impl Rule {
    /// Whether it does anything with what it matches
    pub fn acts(&self) -> bool {
        self.mark_read || self.flag || self.quiet || self.archive || self.junk || self.remove || self.move_to.is_some()
    }

    /// Whether it runs on the new mail of `account`'s Inbox
    pub fn applies_to(&self, account: AccountId) -> bool {
        self.enabled && self.account.is_none_or(|a| a == account) && !self.query.trim().is_empty()
    }
}

const COLUMNS: &str = "id, enabled, name, account_id, query, move_to, mark_read, flag, archive, junk, remove, quiet";

/// The rules' order: by rank, then by what they match and their name, so two rules of one rank are in the same order
/// on every computer
const ORDER: &str = "ORDER BY position, query, name, id";

fn from_row(row: &rusqlite::Row) -> rusqlite::Result<Rule> {
    Ok(Rule {
        id: row.get(0)?,
        enabled: row.get(1)?,
        name: row.get(2)?,
        account: row.get(3)?,
        query: row.get(4)?,
        move_to: row.get(5)?,
        mark_read: row.get(6)?,
        flag: row.get(7)?,
        archive: row.get(8)?,
        junk: row.get(9)?,
        remove: row.get(10)?,
        quiet: row.get(11)?,
    })
}

impl Store {
    /// The rules, in their order
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut statement = self
            .db
            .prepare_cached(&format!("SELECT {COLUMNS} FROM rules {ORDER}"))?;
        statement.query_map([], from_row)?.collect()
    }

    pub fn rule(&self, id: RuleId) -> Result<Option<Rule>> {
        self.db
            .query_row(&format!("SELECT {COLUMNS} FROM rules WHERE id = ?1"), [id], from_row)
            .optional()
    }

    /// Saves a rule: a new one (id 0) last, its id; one there is changed where it is
    pub fn save_rule(&self, rule: &Rule) -> Result<RuleId> {
        let values = params![
            rule.enabled,
            rule.name,
            rule.account,
            rule.query,
            rule.move_to,
            rule.mark_read,
            rule.flag,
            rule.archive,
            rule.junk,
            rule.remove,
            rule.quiet,
            rule.id,
        ];
        if rule.id != 0 {
            self.db.execute(
                "UPDATE rules SET enabled = ?1, name = ?2, account_id = ?3, query = ?4, move_to = ?5, mark_read = ?6, \
                 flag = ?7, archive = ?8, junk = ?9, remove = ?10, quiet = ?11 WHERE id = ?12",
                values,
            )?;
            return Ok(rule.id);
        }
        self.db.execute(
            &format!(
                "INSERT INTO rules (enabled, name, account_id, query, move_to, mark_read, flag, archive, junk, remove, \
                 quiet, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, \
                 (SELECT COALESCE(MAX(position), 0) + {} FROM rules) + 0 * ?12)",
                crate::rank::RANK_GAP
            ),
            values,
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// The folder a rule moves to before it is here: `path` of `account`, kept until [`Store::resolve_rule_targets`]
    /// finds it (a rule imported from a setup file, its account not synced yet)
    pub fn set_rule_pending_target(&self, id: RuleId, account: AccountId, path: &str) -> Result<()> {
        self.db.execute(
            "UPDATE rules SET move_account = ?1, move_path = ?2 WHERE id = ?3",
            params![account, path, id],
        )?;
        Ok(())
    }

    /// The folder a rule waits for: (account, path), None when it waits for none
    pub fn rule_pending_target(&self, id: RuleId) -> Result<Option<(AccountId, String)>> {
        Ok(self
            .db
            .query_row("SELECT move_account, move_path FROM rules WHERE id = ?1", [id], |row| {
                Ok((row.get::<_, Option<AccountId>>(0)?, row.get::<_, Option<String>>(1)?))
            })
            .optional()?
            .and_then(|(account, path)| Some((account?, path?))))
    }

    /// The rules waiting for a folder that is here now move to it; how many
    pub fn resolve_rule_targets(&self) -> Result<u64> {
        let changed = self.db.execute(
            "UPDATE rules SET move_to = (SELECT f.id FROM folders f WHERE f.account_id = rules.move_account \
             AND f.path = rules.move_path), move_account = NULL, move_path = NULL \
             WHERE move_path IS NOT NULL AND EXISTS (SELECT 1 FROM folders f WHERE f.account_id = rules.move_account \
             AND f.path = rules.move_path)",
            [],
        )?;
        Ok(changed as u64)
    }

    pub fn delete_rule(&self, id: RuleId) -> Result<()> {
        self.db.execute("DELETE FROM rules WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Moves a rule one place up (earlier) or down; false when it is first or last already. Only its rank changes,
    /// as an account's does ([`crate::rank`]).
    pub fn move_rule(&self, id: RuleId, up: bool) -> Result<bool> {
        let order = self.rule_ranks()?;
        let Some(at) = order.iter().position(|&(rule, _)| rule == id) else {
            return Ok(false);
        };
        let index = match up {
            true => at.checked_sub(1),
            false => Some(at + 1).filter(|&to| to < order.len()),
        };
        let Some(index) = index else {
            return Ok(false);
        };
        for (rule, rank) in crate::rank::moved(&order, id, index).unwrap_or_default() {
            self.set_rule_rank(rule, rank)?;
        }
        Ok(true)
    }

    /// Each rule's rank, in the rules' order: what settings sync carries as their order
    pub fn rule_ranks(&self) -> Result<Vec<(RuleId, i64)>> {
        self.db
            .prepare_cached(&format!("SELECT id, position FROM rules {ORDER}"))?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    /// Sets a rule's rank: its place among the others (settings sync, from another computer)
    pub fn set_rule_rank(&self, id: RuleId, rank: i64) -> Result<()> {
        self.db
            .execute("UPDATE rules SET position = ?2 WHERE id = ?1", params![id, rank])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AccountSettings;

    #[test]
    fn rules_are_kept_in_order_changed_moved_and_deleted() {
        let store = Store::open_in_memory().unwrap();
        let account = store.add_account(&AccountSettings::example("a@example.com")).unwrap();
        let rule = |name: &str| Rule {
            enabled: true,
            name: name.into(),
            query: format!("from:{name}"),
            mark_read: true,
            ..Default::default()
        };
        let first = store.save_rule(&rule("one")).unwrap();
        let second = store
            .save_rule(&Rule {
                account: Some(account),
                ..rule("two")
            })
            .unwrap();
        let names = |store: &Store| store.rules().unwrap().into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(names(&store), ["one", "two"]);
        assert!(store.move_rule(second, true).unwrap());
        assert_eq!(names(&store), ["two", "one"]);
        assert!(!store.move_rule(second, true).unwrap());
        assert!(!store.move_rule(first, false).unwrap());
        let mut changed = store.rule(first).unwrap().unwrap();
        changed.enabled = false;
        changed.query = "list:news".into();
        store.save_rule(&changed).unwrap();
        assert_eq!(store.rule(first).unwrap().unwrap(), changed);
        store.delete_rule(second).unwrap();
        assert_eq!(names(&store), ["one"]);
        // an account that goes takes its rules along
        store
            .save_rule(&Rule {
                account: Some(account),
                ..rule("three")
            })
            .unwrap();
        store.remove_account(account).unwrap();
        assert_eq!(names(&store), ["one"]);
    }

    #[test]
    fn a_rule_moved_changes_only_its_own_rank_and_ties_go_by_what_rules_match() {
        let store = Store::open_in_memory().unwrap();
        let ids: Vec<RuleId> = ["c", "b", "a"]
            .iter()
            .map(|name| {
                store
                    .save_rule(&Rule {
                        enabled: true,
                        name: (*name).into(),
                        query: format!("from:{name}"),
                        mark_read: true,
                        ..Default::default()
                    })
                    .unwrap()
            })
            .collect();
        let before = store.rule_ranks().unwrap();
        assert!(store.move_rule(ids[2], true).unwrap());
        let after = store.rule_ranks().unwrap();
        assert_eq!(
            after.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [ids[0], ids[2], ids[1]]
        );
        let changed: Vec<_> = after.iter().filter(|rank| !before.contains(rank)).collect();
        assert_eq!(changed.len(), 1, "{before:?} {after:?}");
        // one rank for all: the order by what they match, the same on every computer
        for id in &ids {
            store.set_rule_rank(*id, 7).unwrap();
        }
        let names: Vec<String> = store.rules().unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn a_rule_waits_for_its_folder_by_path() {
        use crate::FolderInfo;
        let store = Store::open_in_memory().unwrap();
        let account = store.add_account(&AccountSettings::example("a@example.com")).unwrap();
        let id = store
            .save_rule(&Rule {
                enabled: true,
                name: "news".into(),
                query: "list:news".into(),
                ..Default::default()
            })
            .unwrap();
        store.set_rule_pending_target(id, account, "Lists/News").unwrap();
        assert_eq!(
            store.rule_pending_target(id).unwrap(),
            Some((account, "Lists/News".to_string()))
        );
        let folder = |path: &str| FolderInfo {
            path: path.into(),
            name: path.into(),
            delimiter: Some("/".into()),
            subscribed: true,
            selectable: true,
            ..Default::default()
        };
        // another folder: still waiting
        store.set_folders(account, &[folder("INBOX")]).unwrap();
        assert_eq!(store.rule(id).unwrap().unwrap().move_to, None);
        assert!(store.rule_pending_target(id).unwrap().is_some());
        // its folder synced: it moves there
        store
            .set_folders(account, &[folder("INBOX"), folder("Lists/News")])
            .unwrap();
        let news = store.find_folder(account, "Lists/News").unwrap().unwrap().id;
        assert_eq!(store.rule(id).unwrap().unwrap().move_to, Some(news));
        assert_eq!(store.rule_pending_target(id).unwrap(), None);
        // the account gone: nothing waits
        store.set_rule_pending_target(id, account, "Other").unwrap();
        store.remove_account(account).unwrap();
        assert_eq!(store.rule_pending_target(id).unwrap(), None);
    }
}
