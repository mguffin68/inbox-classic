//! Computers syncing through one folder, as they do through a sync client: each a core of its own with its passwords
//! in memory. What one adds, changes and removes reaches the others; clashing edits are settled the same on every
//! computer with the losing one kept; the same thing added on two is one; folding keeps everything.

use pe_store::{AccountSettings, Auth, Card, Security};
use pe_testkit::TempDir;

use super::backend::Folder;
use super::engine::{Me, Outcome, SETTLE_MILLIS};
use super::items::Choice;
use super::stamp::Clock;
use super::vault::{self, Vault};
use crate::{Core, Options, PasswordStore};

struct Computer {
    _dir: TempDir,
    core: Core,
    device: String,
    clock: Clock,
    /// The accounts whose sync started
    syncs: std::sync::Arc<std::sync::Mutex<Vec<pe_store::AccountId>>>,
}

impl Computer {
    fn new(device: &str) -> Computer {
        let dir = TempDir::new("pe-sync");
        let options = Options {
            passwords: PasswordStore::Memory,
            ..Default::default()
        };
        let syncs = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let started = syncs.clone();
        let core = Core::open_with(dir.path().join("store.db"), options, move |event| {
            if let crate::Event::SyncStarted { account } = event {
                started.lock().unwrap().push(account);
            }
        })
        .unwrap();
        Computer {
            _dir: dir,
            core,
            device: device.into(),
            clock: Clock::new(device),
            syncs,
        }
    }

    fn sync(&self, vault: &Vault<'_>) -> Outcome {
        let me = Me {
            device: &self.device,
            name: &self.device,
            clock: &self.clock,
            choice: Choice::default(),
        };
        self.core.sync_once(vault, &me, &[]).unwrap()
    }

    fn card(&self, address: &str) -> Option<Card> {
        self.core
            .cards("")
            .unwrap()
            .into_iter()
            .find(|c| c.addresses.first().is_some_and(|a| a == address))
    }
}

fn settings(email: &str) -> AccountSettings {
    AccountSettings {
        name: "Ann Example".into(),
        email: email.into(),
        username: email.into(),
        imap_host: "127.0.0.1".into(),
        imap_port: 9,
        imap_security: Security::Tls,
        smtp_host: "127.0.0.1".into(),
        smtp_port: 9,
        smtp_security: Security::StartTls,
        auth: Auth::Password,
    }
}

fn card(name: &str, address: &str) -> Card {
    Card {
        name: name.into(),
        addresses: vec![address.into()],
        ..Default::default()
    }
}

fn vault(dir: &TempDir) -> (Folder, String, super::crypt::VaultKey) {
    SETTLE_MILLIS.set(0);
    let place = Folder::new(&dir.path().join("vault"));
    let (id, key) = vault::create_vault(&place, "correct horse").unwrap();
    (place, id, key)
}

#[test]
fn what_one_computer_does_reaches_the_other() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));

    // an account with its password, and a card
    let ann = mac.core.add_account(&settings("ann@example.com"), "ann-pw").unwrap();
    mac.core.set_signature(ann, "<p>Regards</p>").unwrap();
    mac.core.save_card(&card("Bo Lee", "bo@example.org")).unwrap();
    assert!(mac.sync(&vault).sent > 0);
    let got = pc.sync(&vault);
    assert!(got.applied > 0 && got.skipped == 0, "{got:?}");
    let accounts = pc.core.store().accounts().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].settings.email, "ann@example.com");
    assert_eq!(
        pc.core
            .secrets
            .get(crate::secrets::Key::Account(accounts[0].id))
            .as_deref(),
        Some("ann-pw")
    );
    assert_eq!(pc.card("bo@example.org").unwrap().name, "Bo Lee");

    // nothing more to send either way
    assert_eq!(pc.sync(&vault).sent, 0, "applied changes are not sent back");
    assert_eq!(mac.sync(&vault).applied, 0);

    // a change on the second, back on the first
    let mut bo = pc.card("bo@example.org").unwrap();
    bo.company = "Lee and Sons".into();
    pc.core.save_card(&bo).unwrap();
    pc.sync(&vault);
    mac.sync(&vault);
    assert_eq!(mac.card("bo@example.org").unwrap().company, "Lee and Sons");

    // removed on one, removed on the other, with the notice for an account
    pc.core.remove_account(accounts[0].id).unwrap();
    pc.sync(&vault);
    let removed = mac.sync(&vault);
    assert_eq!(removed.removed_accounts.len(), 1, "{removed:?}");
    assert!(mac.core.store().accounts().unwrap().is_empty());
    // how things were is kept, and reads back with the account
    let points = mac.core.settings_sync_restore_points();
    assert_eq!(points.len(), 1);
    let before = mac.core.settings_sync_restore_point(&points[0].path).unwrap();
    assert!(before.encrypted && before.accounts.iter().any(|a| a.email == "ann@example.com"));
}

#[test]
fn clashing_edits_end_the_same_everywhere_and_the_loser_is_kept() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    mac.core.save_card(&card("Bo Lee", "bo@example.org")).unwrap();
    mac.sync(&vault);
    pc.sync(&vault);

    // both change the same field before either syncs; the one that syncs later wins on both
    let mut on_mac = mac.card("bo@example.org").unwrap();
    on_mac.notes = "from the mac".into();
    mac.core.save_card(&on_mac).unwrap();
    let mut on_pc = pc.card("bo@example.org").unwrap();
    on_pc.notes = "from the pc".into();
    // and different fields: both kept
    on_pc.nickname = "Bobby".into();
    pc.core.save_card(&on_pc).unwrap();
    mac.sync(&vault);
    let clash = pc.sync(&vault);
    assert_eq!(clash.lost, 1, "the mac's edit is kept in the pc's history");
    mac.sync(&vault);
    for computer in [&mac, &pc] {
        let bo = computer.card("bo@example.org").unwrap();
        assert_eq!(
            (bo.notes.as_str(), bo.nickname.as_str()),
            ("from the pc", "Bobby"),
            "{}",
            computer.device
        );
    }
    let kept = pc.core.store().lost_edits().unwrap();
    assert_eq!(kept[0].value, "\"from the mac\"");
}

#[test]
fn the_same_thing_added_on_two_computers_is_one() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    mac.core.save_card(&card("Bo Lee", "bo@example.org")).unwrap();
    pc.core.save_card(&card("Bo Lee", "bo@example.org")).unwrap();
    pc.core.save_card(&card("Cy Dee", "cy@example.org")).unwrap();
    for _ in 0..2 {
        mac.sync(&vault);
        pc.sync(&vault);
    }
    for computer in [&mac, &pc] {
        assert_eq!(computer.core.cards("").unwrap().len(), 2, "{}", computer.device);
    }
    let ids = |c: &Computer| c.core.store().sync_ids("card").unwrap();
    assert_eq!(ids(&mac), ids(&pc), "both name each card by the same id");
}

#[test]
fn folding_keeps_everything_for_a_computer_that_joins_later() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let mac = Computer::new("mac");
    for at in 0..5 {
        mac.core
            .save_card(&card(&format!("Person {at}"), &format!("p{at}@example.org")))
            .unwrap();
        mac.sync(&vault);
    }
    let me = Me {
        device: "mac",
        name: "mac",
        clock: &mac.clock,
        choice: Choice::default(),
    };
    assert!(super::engine::fold(&vault, me.device, me.name).unwrap());
    assert_eq!(vault.batches("mac").unwrap().len(), 1, "only the newest batch stays");
    let late = Computer::new("laptop");
    late.sync(&vault);
    assert_eq!(late.core.cards("").unwrap().len(), 5);
    // and the mac goes on from its newest batch
    mac.core.save_card(&card("Person 5", "p5@example.org")).unwrap();
    mac.sync(&vault);
    late.sync(&vault);
    assert_eq!(late.core.cards("").unwrap().len(), 6);
}

#[test]
fn a_computer_taken_out_stops_and_what_it_wrote_stays() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, lost) = (Computer::new("mac"), Computer::new("lost"));
    lost.core.save_card(&card("Bo Lee", "bo@example.org")).unwrap();
    lost.sync(&vault);
    mac.sync(&vault);
    assert!(super::engine::fold(&vault, "mac", "mac").unwrap());
    assert!(super::engine::remove_device(&vault, "mac", "mac", "lost").unwrap());
    assert_eq!(vault.devices().unwrap(), ["mac"]);
    let me = Me {
        device: "lost",
        name: "lost",
        clock: &lost.clock,
        choice: Choice::default(),
    };
    assert!(
        lost.core.sync_once(&vault, &me, &[]).is_err(),
        "it is told, and writes nothing"
    );
    assert_eq!(vault.devices().unwrap(), ["mac"]);
    // a computer that joins later still gets the card
    let late = Computer::new("late");
    late.sync(&vault);
    assert!(late.card("bo@example.org").is_some());
}

#[test]
fn a_clash_of_secrets_keeps_none_of_them_aside() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    let ann = mac.core.add_account(&settings("ann@example.com"), "first").unwrap();
    mac.sync(&vault);
    pc.sync(&vault);
    let on_pc = pc.core.store().accounts().unwrap()[0].id;
    // a new password on both before either syncs
    mac.core
        .secrets
        .set(crate::secrets::Key::Account(ann), "from-the-mac")
        .unwrap();
    pc.core
        .secrets
        .set(crate::secrets::Key::Account(on_pc), "from-the-pc")
        .unwrap();
    mac.sync(&vault);
    pc.sync(&vault);
    mac.sync(&vault);
    for computer in [&mac, &pc] {
        assert!(
            computer.core.store().lost_edits().unwrap().is_empty(),
            "{}",
            computer.device
        );
    }
    // and both end with the same one
    let secret = |c: &Computer, id| c.core.secrets.get(crate::secrets::Key::Account(id));
    assert_eq!(secret(&mac, ann), secret(&pc, on_pc));
}

/// An account that signs in through the browser on `computer`, signed in just now with `token`
fn signed_in_account(computer: &Computer, token: &str) -> pe_store::AccountId {
    let auth = Auth::OAuth2("google".into());
    let google = pe_oauth::Provider::builtin(pe_oauth::ProviderKind::Google);
    let settings = crate::with_provider(&settings("bob@gmail.example"), &google, &auth);
    let id = computer.core.add_account(&settings, token).unwrap();
    computer.core.signed_in(id).unwrap();
    id
}

fn token(computer: &Computer, id: pe_store::AccountId) -> Option<String> {
    computer.core.secrets.get(crate::secrets::Key::Account(id))
}

/// A refresh token goes to the other computers only with a sign-in: one the provider rotated stays where it was
/// rotated, each computer rotating its own; a new sign-in reaches the others
#[test]
fn only_a_new_sign_in_carries_a_refresh_token() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    let bob = signed_in_account(&mac, "grant-1");
    mac.sync(&vault);
    pc.sync(&vault);
    let on_pc = pc.core.store().accounts().unwrap()[0].id;
    assert_eq!(
        token(&pc, on_pc).as_deref(),
        Some("grant-1"),
        "the account came with its sign-in"
    );
    assert!(pc.core.store().account_signed_in_at(on_pc).unwrap() > 0);

    // the provider rotated it on the mac: not sent, the pc keeps its own
    let generation = mac.core.secrets.generation(bob);
    mac.core
        .secrets
        .set_unless_changed(bob, "rotated-on-mac", generation)
        .unwrap();
    assert_eq!(mac.sync(&vault).sent, 0, "a rotation is not carried");
    pc.sync(&vault);
    assert_eq!(token(&pc, on_pc).as_deref(), Some("grant-1"));
    // and rotated on the pc too: neither goes anywhere
    let generation = pc.core.secrets.generation(on_pc);
    pc.core
        .secrets
        .set_unless_changed(on_pc, "rotated-on-pc", generation)
        .unwrap();
    assert_eq!(pc.sync(&vault).sent, 0);
    mac.sync(&vault);
    assert_eq!(token(&mac, bob).as_deref(), Some("rotated-on-mac"));

    // signed in again on the pc: the mac takes it, while it was connected without a new sync of its own
    std::thread::sleep(std::time::Duration::from_millis(5));
    pc.core
        .secrets
        .set(crate::secrets::Key::Account(on_pc), "grant-2")
        .unwrap();
    pc.core.signed_in(on_pc).unwrap();
    assert!(pc.sync(&vault).sent > 0);
    mac.syncs.lock().unwrap().clear();
    mac.sync(&vault);
    assert_eq!(token(&mac, bob).as_deref(), Some("grant-2"));
    assert_eq!(
        mac.core.store().account_signed_in_at(bob).unwrap(),
        pc.core.store().account_signed_in_at(on_pc).unwrap()
    );
    assert!(
        mac.syncs.lock().unwrap().is_empty(),
        "a connected account goes on as it was"
    );
    // nothing more either way
    assert_eq!(mac.sync(&vault).sent, 0);
    assert_eq!(pc.sync(&vault).sent, 0);
}

/// A sign-in older than the one here is never taken: each keeps its own newer one, and the newer reaches the other
#[test]
fn an_older_sign_in_is_not_taken() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    let bob = signed_in_account(&mac, "grant-1");
    mac.sync(&vault);
    pc.sync(&vault);
    let on_pc = pc.core.store().accounts().unwrap()[0].id;

    // signed in on the mac first, then on the pc, the mac syncing last: the pc's sign-in is the newer one
    mac.core
        .secrets
        .set(crate::secrets::Key::Account(bob), "older")
        .unwrap();
    mac.core.signed_in(bob).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    pc.core
        .secrets
        .set(crate::secrets::Key::Account(on_pc), "newer")
        .unwrap();
    pc.core.signed_in(on_pc).unwrap();
    // the mac keeps its own in the clash, the pc does not take it and sends its newer one again, which the mac takes
    for _ in 0..3 {
        pc.sync(&vault);
        mac.sync(&vault);
        assert_eq!(
            token(&pc, on_pc).as_deref(),
            Some("newer"),
            "the older one is not taken"
        );
    }
    assert_eq!(
        token(&mac, bob).as_deref(),
        Some("newer"),
        "the newer one reached the other"
    );
}

/// A token from another computer for an account here that is stuck (it needs a sign-in) is taken, though no newer
/// sign-in came with it, and the account syncs at once
#[test]
fn a_stuck_account_takes_the_other_computers_token_and_syncs() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    let bob = signed_in_account(&mac, "grant-1");
    mac.sync(&vault);
    pc.sync(&vault);
    let on_pc = pc.core.store().accounts().unwrap()[0].id;

    // the pc's token stopped working; the mac signs in again
    pc.core.status.refused(on_pc, crate::SignInReason::Refused);
    std::thread::sleep(std::time::Duration::from_millis(5));
    mac.core
        .secrets
        .set(crate::secrets::Key::Account(bob), "grant-2")
        .unwrap();
    mac.core.signed_in(bob).unwrap();
    mac.sync(&vault);
    pc.sync(&vault);
    assert_eq!(token(&pc, on_pc).as_deref(), Some("grant-2"));
    let started = || pc.syncs.lock().unwrap().contains(&on_pc);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !started() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(started(), "the stuck account syncs with the token it got");
}

/// The accounts' addresses in their order on `computer`
fn order(computer: &Computer) -> Vec<String> {
    let accounts = computer.core.store().accounts().unwrap();
    accounts.into_iter().map(|a| a.settings.email).collect()
}

/// The account of `email` on `computer`
fn id_of(computer: &Computer, email: &str) -> pe_store::AccountId {
    let accounts = computer.core.store().accounts().unwrap();
    accounts.iter().find(|a| a.settings.email == email).unwrap().id
}

/// The account of `email` on `computer` moved to `index`
fn move_to(computer: &Computer, email: &str, index: usize) {
    computer.core.move_account(id_of(computer, email), index).unwrap();
}

fn add_accounts(computer: &Computer, names: &[&str]) {
    for name in names {
        computer
            .core
            .add_account(&settings(&format!("{name}@example.com")), "pw")
            .unwrap();
    }
}

fn emails(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| format!("{name}@example.com")).collect()
}

/// The accounts' order (All Inboxes and the folder list) reaches a computer that joins, and a reorder the others
#[test]
fn the_order_of_the_accounts_reaches_the_others() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_accounts(&mac, &["a", "b", "c"]);
    move_to(&mac, "c@example.com", 0);
    mac.sync(&vault);
    pc.sync(&vault);
    assert_eq!(
        order(&pc),
        emails(&["c", "a", "b"]),
        "the order comes with the accounts"
    );
    assert_eq!(pc.sync(&vault).sent, 0, "and is not sent back");

    // a move on one, the same on the other, with only the account moved sent
    move_to(&pc, "b@example.com", 0);
    assert_eq!(pc.sync(&vault).sent, 1, "one account's rank");
    let got = mac.sync(&vault);
    assert_eq!((got.applied, got.lost), (1, 0), "{got:?}");
    assert_eq!(order(&mac), emails(&["b", "c", "a"]));
    let tree = mac.core.folder_tree().unwrap();
    let headings: Vec<&str> = tree
        .iter()
        .filter(|row| row.kind == crate::tree::TreeRowKind::Account)
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(headings.len(), 3);
    let titles = crate::account_titles(&mac.core.store().accounts().unwrap());
    assert_eq!(headings, titles, "the folder list follows the order");
    assert_eq!(mac.sync(&vault).sent, 0);
}

/// Two computers moving accounts before either syncs: moves of different accounts both stay, a move of the same
/// account settles on the later one, the same on both
#[test]
fn moves_made_on_two_computers_meanwhile_settle_the_same() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_accounts(&mac, &["a", "b", "c", "d"]);
    mac.sync(&vault);
    pc.sync(&vault);

    // different accounts: d to the top on the mac, a to the end on the pc
    move_to(&mac, "d@example.com", 0);
    move_to(&pc, "a@example.com", 3);
    mac.sync(&vault);
    pc.sync(&vault);
    mac.sync(&vault);
    assert_eq!(order(&mac), emails(&["d", "b", "c", "a"]));
    assert_eq!(order(&pc), order(&mac));

    // the same account: b to the top on the mac, then to the end on the pc, which syncs later and wins
    move_to(&mac, "b@example.com", 0);
    move_to(&pc, "b@example.com", 3);
    mac.sync(&vault);
    let clash = pc.sync(&vault);
    assert_eq!(clash.lost, 1, "the mac's move is kept in the pc's history");
    mac.sync(&vault);
    assert_eq!(order(&pc), emails(&["d", "c", "a", "b"]));
    assert_eq!(order(&mac), order(&pc));
    assert_eq!((mac.sync(&vault).sent, pc.sync(&vault).sent), (0, 0));
}

/// An account that only one computer has keeps its place there among the others, the same on both once it is synced;
/// accounts added and removed through sync leave the others in their order
#[test]
fn accounts_coming_and_going_leave_the_others_in_their_order() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_accounts(&mac, &["b", "c", "d"]);
    move_to(&mac, "d@example.com", 0);
    // the pc's own account, first there, joins the mac's
    add_accounts(&pc, &["a"]);
    mac.sync(&vault);
    pc.sync(&vault);
    mac.sync(&vault);
    assert_eq!(order(&mac), order(&pc));
    let mac_ones: Vec<String> = order(&pc).into_iter().filter(|e| e != "a@example.com").collect();
    assert_eq!(mac_ones, emails(&["d", "b", "c"]), "the mac's order stays");
    assert!(order(&pc).contains(&"a@example.com".to_string()));

    // one removed on the pc: the mac's others stay where they were, and no rank is sent for them
    let before: Vec<String> = order(&mac).into_iter().filter(|e| e != "b@example.com").collect();
    pc.core.remove_account(id_of(&pc, "b@example.com")).unwrap();
    assert_eq!(
        pc.sync(&vault).sent,
        2,
        "only the removal of the account and its password"
    );
    mac.sync(&vault);
    assert_eq!(order(&mac), before);

    // one added on the mac comes last on the pc too
    add_accounts(&mac, &["e"]);
    mac.sync(&vault);
    pc.sync(&vault);
    let mut expected = before.clone();
    expected.push("e@example.com".into());
    assert_eq!(order(&pc), expected);
    assert_eq!(order(&mac), expected);
}

/// A `position` from a version before ranks (an account's or a rule's index) no longer moves it
#[test]
fn an_older_versions_position_is_left_alone() {
    let pc = Computer::new("pc");
    add_accounts(&pc, &["a", "b"]);
    add_rules(&pc, &["one", "two"]);
    let one = rule_natural(&pc, "one");
    let a = super::items::account_natural("a@example.com", "127.0.0.1");
    for (kind, natural) in [("account", a), ("rule", one)] {
        let mut fields = pc
            .core
            .sync_snapshot(&Choice::default(), &[])
            .unwrap()
            .into_iter()
            .find(|item| item.kind == kind && item.natural == natural)
            .unwrap()
            .fields;
        assert!(
            !fields.contains_key("position") && fields.contains_key(super::items::RANK),
            "{kind}"
        );
        fields.remove(super::items::RANK);
        fields.insert("position".into(), serde_json::json!(1));
        assert!(pc.core.sync_update(kind, &natural, &fields).unwrap());
    }
    assert_eq!(order(&pc), emails(&["a", "b"]));
    assert_eq!(rules(&pc), ["one", "two"]);
}

/// Rules that mark the mail from `name@example.org` read, named `name`, added in turn
fn add_rules(computer: &Computer, names: &[&str]) {
    for name in names {
        computer
            .core
            .save_rule(&pe_store::Rule {
                enabled: true,
                name: name.to_string(),
                query: format!("from:{name}@example.org"),
                mark_read: true,
                ..Default::default()
            })
            .unwrap();
    }
}

/// The rules' names in their order on `computer`: the order they run in
fn rules(computer: &Computer) -> Vec<String> {
    computer
        .core
        .store()
        .rules()
        .unwrap()
        .into_iter()
        .map(|r| r.name)
        .collect()
}

fn rule_id(computer: &Computer, name: &str) -> pe_store::RuleId {
    let rules = computer.core.store().rules().unwrap();
    rules.iter().find(|r| r.name == name).unwrap().id
}

/// The sync natural key of the rule `name` on `computer`
fn rule_natural(computer: &Computer, name: &str) -> String {
    let items = computer.core.sync_snapshot(&Choice::default(), &[]).unwrap();
    items
        .into_iter()
        .find(|item| item.kind == "rule" && item.label == name)
        .unwrap()
        .natural
}

/// The rule `name` on `computer` moved up or down a step at a time, as Move Up and Move Down do, to `index`
fn move_rule_to(computer: &Computer, name: &str, index: usize) {
    let id = rule_id(computer, name);
    loop {
        let at = rules(computer).iter().position(|r| r == name).unwrap();
        if at == index {
            return;
        }
        assert!(computer.core.move_rule(id, index < at).unwrap());
    }
}

/// The rules' order (the order they run in) reaches a computer that joins, and a move the others, only the rule
/// moved sent
#[test]
fn the_order_of_the_rules_reaches_the_others() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_rules(&mac, &["one", "two", "three"]);
    move_rule_to(&mac, "three", 0);
    mac.sync(&vault);
    pc.sync(&vault);
    assert_eq!(rules(&pc), ["three", "one", "two"], "the order comes with the rules");
    assert_eq!(pc.sync(&vault).sent, 0, "and is not sent back");

    move_rule_to(&pc, "two", 1);
    assert_eq!(pc.sync(&vault).sent, 1, "one rule's rank");
    let got = mac.sync(&vault);
    assert_eq!((got.applied, got.lost), (1, 0), "{got:?}");
    assert_eq!(rules(&mac), ["three", "two", "one"]);
    assert_eq!(mac.sync(&vault).sent, 0);
}

/// Rules moved on two computers before either syncs: moves of different rules both stay, a move of the same rule
/// settles on the later one, the same on both
#[test]
fn rules_moved_on_two_computers_meanwhile_settle_the_same() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_rules(&mac, &["a", "b", "c", "d"]);
    mac.sync(&vault);
    pc.sync(&vault);

    // different rules: d to the top on the mac, a to the end on the pc
    move_rule_to(&mac, "d", 0);
    move_rule_to(&pc, "a", 3);
    mac.sync(&vault);
    pc.sync(&vault);
    mac.sync(&vault);
    assert_eq!(rules(&mac), ["d", "b", "c", "a"]);
    assert_eq!(rules(&pc), rules(&mac));

    // the same rule: b to the top on the mac, then to the end on the pc, which syncs later and wins
    move_rule_to(&mac, "b", 0);
    move_rule_to(&pc, "b", 3);
    mac.sync(&vault);
    let clash = pc.sync(&vault);
    assert_eq!(clash.lost, 1, "the mac's move is kept in the pc's history");
    mac.sync(&vault);
    assert_eq!(rules(&pc), ["d", "c", "a", "b"]);
    assert_eq!(rules(&mac), rules(&pc));
    assert_eq!((mac.sync(&vault).sent, pc.sync(&vault).sent), (0, 0));
}

/// A rule only one computer has keeps its place there among the others, the same on both once synced; rules added
/// and removed through sync leave the others in their order
#[test]
fn rules_coming_and_going_leave_the_others_in_their_order() {
    let dir = TempDir::new("pe-sync-vault");
    let (place, id, key) = vault(&dir);
    let vault = Vault { place: &place, id, key };
    let (mac, pc) = (Computer::new("mac"), Computer::new("pc"));
    add_rules(&mac, &["b", "c", "d"]);
    move_rule_to(&mac, "d", 0);
    add_rules(&pc, &["a"]);
    mac.sync(&vault);
    pc.sync(&vault);
    mac.sync(&vault);
    assert_eq!(rules(&mac), rules(&pc));
    let mac_ones: Vec<String> = rules(&pc).into_iter().filter(|r| r != "a").collect();
    assert_eq!(mac_ones, ["d", "b", "c"], "the mac's order stays");
    assert_eq!(rules(&pc).len(), 4);

    // one removed on the pc: the mac's others stay where they were, only the removal sent
    let before: Vec<String> = rules(&mac).into_iter().filter(|r| r != "b").collect();
    pc.core.delete_rule(rule_id(&pc, "b")).unwrap();
    assert_eq!(pc.sync(&vault).sent, 1, "only the removal");
    mac.sync(&vault);
    assert_eq!(rules(&mac), before);

    // one added on the mac comes last on the pc too
    add_rules(&mac, &["e"]);
    mac.sync(&vault);
    pc.sync(&vault);
    let mut expected = before.clone();
    expected.push("e".into());
    assert_eq!(rules(&pc), expected);
    assert_eq!(rules(&mac), expected);
}
