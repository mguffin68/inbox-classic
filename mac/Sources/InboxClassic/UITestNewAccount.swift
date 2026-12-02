// The UI end-to-end test's step of a large new account (42e of scripts/ui-e2e/SCENARIO.md): an ImapKit of its own
// with 1,500 messages in its Inbox, whose server holds the first batch of the download 15 seconds and each later one 5,
// so the window is seen while the first download runs: the folders first, the spinners in the folder list, the words
// in the middle of the empty list, then the bar over the list and the status bar with how far it is, and nothing of it
// once it is done. The account and its server go again at the end.
import AppKit
import CInboxClassic

extension UITest {
    func newAccount() async throws {
        step("a large new account")
        let core = main.core
        // the tree of the accounts there before (when this step runs alone, once the first account's folders came)
        _ = await waitUntil(60) { core.folderTree(chosen: nil).rows.contains { $0.folder != 0 } }
        let before = core.folderTree(chosen: nil).rows.map(\.key)
        let (server, ports) = try startBigHarness()
        defer { server.terminate() }
        let port = { (name: String) in UInt16(ports[name] as? Int ?? 0) }
        let id: Int64 = "Big Mailbox".withCString { name in
            "bigmail@inboxclassic.test".withCString { email in
                "bigmail".withCString { user in
                    "127.0.0.1".withCString { host in
                        // ImapKit's SMTP server takes AUTH after STARTTLS only
                        var settings = PeAccountSettings(name: name, email: email, username: user, imap_host: host,
                                                         imap_port: port("imap"), imap_security: PE_SECURITY_PLAIN,
                                                         smtp_host: host, smtp_port: port("smtp"),
                                                         smtp_security: PE_SECURITY_START_TLS)
                        return "testpass3".withCString { pe_account_add(core.handle, &settings, $0) }
                    }
                }
            }
        }
        guard id > 0 else { throw Failed(description: "the large account could not be added") }
        _ = "Big Mailbox".withCString { pe_account_set_name(core.handle, id, $0) }
        var removed = false
        defer {
            if !removed {
                pe_account_remove(core.handle, id)
                main.mailbox.reload()
            }
        }
        main.mailbox.reload()
        main.syncAsked()
        core.sync(id)

        // the folders first: the Inbox under All Inboxes while none of its messages is here
        let inboxRow = { self.treeRow { $0.kind == PE_TREE_ROW_KIND_ACCOUNT_INBOX && $0.account == id } }
        let heading = { self.treeRow { $0.kind == PE_TREE_ROW_KIND_ACCOUNT && $0.account == id } }
        let shownEarly = await waitUntil(60) { inboxRow() != nil }
        let inbox = core.folders(id).first { $0.specialUse == PE_SPECIAL_USE_INBOX }
        check(shownEarly && inbox?.total == 0 && core.folders(id).count > 3,
              "the account's folders are in the tree and its Inbox under All Inboxes before any message (\(inbox?.total ?? 99))")
        guard let inbox else { throw Failed(description: "the large account has no Inbox") }

        // the quiet spinners, with the core's words as their tooltip
        let spinner = { (row: Int?) -> DownloadSpinner? in
            let cell = row.flatMap { self.tree.view(atColumn: 0, row: $0, makeIfNecessary: true) }
            return (cell as? FolderCell)?.spinner ?? (cell as? HeadingCell)?.spinner
        }
        let spins = { (row: Int?) -> Bool in
            guard let row, let node = self.treeNode(row), let shown = spinner(row) else { return false }
            return shown.shown && node.row.downloadRunning && !node.row.downloadTooltip.isEmpty
                && shown.toolTip == node.row.downloadTooltip && shown.accessibilityLabel() == node.row.downloadTooltip
        }
        // a folder waiting its turn: no spinner, its row's tooltip says it waits
        let waits = { (row: Int?) -> Bool in
            guard let row, let node = self.treeNode(row), let shown = spinner(row),
                  let cell = self.tree.view(atColumn: 0, row: row, makeIfNecessary: true) else { return false }
            return !shown.shown && node.row.downloading && !node.row.downloadRunning
                && cell.toolTip == Text.firstDownloadWaiting.text
        }
        let archive = { self.treeRow { $0.account == id && $0.folder != 0 && self.main.mailbox.info(ofFolder: $0.folder)?.specialUse == PE_SPECIAL_USE_ARCHIVE } }
        check(await waitUntil(30) { spins(inboxRow()) && spins(heading()) },
              "its Inbox, downloading now, and its heading spin, with the core's words as their tooltip")
        check(await waitUntil(20) { waits(archive()) }, "a folder waiting its turn does not spin, its tooltip says it waits")
        let first = treeRow { $0.kind == PE_TREE_ROW_KIND_ACCOUNT_INBOX && $0.account != id }
        check(spinner(first)?.shown == false, "the account synced before does not")

        // its Inbox, still empty: downloading, not empty
        if let row = inboxRow() { tree.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false) }
        let empty = await waitUntil(30) {
            main.mailbox.folder == inbox.id && main.mailbox.total == 0
                && main.mailbox.firstDownload?.running == true && self.emptyWords.title == Text.firstDownloadStarting.text
        }
        check(empty && emptyWords.more == Text.firstDownloadNote.text,
              "the empty Inbox says Downloading messages… with the note, the core's words (\(emptyWords))")
        check(main.mailbox.downloadBar.text.isEmpty, "with no bar over the empty list")
        await shot(main.window, "new-account-1-folders")

        // the first batch: the newest first, the bar and the status bar say how far
        let sep = Text.groupSeparator.text
        let words = Text.firstDownloadProgress.text(["done": "500", "total": "1\(sep)500"])
        let batch = await waitUntil(60) { main.mailbox.total == 500 && main.mailbox.downloadBar.text == words }
        check(batch, "after the first batch the bar says \(words) (\(main.mailbox.downloadBar.text), \(main.mailbox.total) listed)")
        check(listedSubjects().first == "Message 1500" && !listedSubjects().contains("Message 1"),
              "the newest are listed first (\(listedSubjects().first ?? "none"))")
        check(abs(main.mailbox.downloadBar.fraction - 1.0 / 3.0) < 0.01, "its progress bar at a third (\(main.mailbox.downloadBar.fraction))")
        let progress = core.downloadStatusText
        check(progress != nil && statusBar == progress && progress!.contains("Big Mailbox"),
              "the status bar says the account's progress (\(statusBar))")
        await shot(main.window, "new-account-2-downloading")

        // done: nothing of it left
        let done = await waitUntil(120) {
            main.mailbox.total == 1500 && main.mailbox.firstDownload == nil && heading().map { !spins($0) } ?? false
        }
        check(done && main.mailbox.downloadBar.text.isEmpty && !spins(inboxRow()) && !waits(archive())
              && spinner(archive())?.shown == false && treeNode(archive() ?? -1)?.row.downloading == false,
              "once downloaded the bar and the spinners are gone, the list has all 1,500 (\(main.mailbox.total))")
        check(await waitUntil(30) { core.downloadStatusText == nil && statusBar != progress },
              "and the status bar no longer says the download (\(statusBar))")
        await shot(main.window, "new-account-3-done")

        pe_account_remove(core.handle, id)
        removed = true
        main.mailbox.reload()
        let after = await waitFor(20) { () -> [String]? in
            let keys = core.folderTree(chosen: nil).rows.map(\.key)
            return keys == before ? keys : nil
        } ?? core.folderTree(chosen: nil).rows.map(\.key)
        check(after == before, "the account removed, the tree is as it was before (\(before) to \(after))")
        if let all = treeRow(PE_TREE_ROW_KIND_ALL_INBOXES) {
            tree.selectRowIndexes(IndexSet(integer: all), byExtendingSelection: false)
        }
    }

    /// the title and the words under it in the middle of the list
    var emptyWords: (title: String, more: String) {
        let stack = find("list.empty", in: main.window) as NSStackView?
        let fields = stack?.arrangedSubviews.compactMap { $0 as? NSTextField } ?? []
        let shown = { (index: Int) in fields.count > index && !fields[index].isHidden ? fields[index].stringValue : "" }
        return (shown(0), shown(1))
    }

    /// an ImapKit of its own with 1,500 messages in its Inbox, the first summary FETCH held 15 seconds and every later
    /// one 5: the process (stopped at the end of the step) and its ports
    func startBigHarness() throws -> (Process, [String: Any]) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["node", "harness.mjs"]
        process.currentDirectoryURL = repo.appendingPathComponent("core/e2e")
        let input = Pipe()
        let output = Pipe()
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        let config = #"{"users":{"bigmail":{"password":"testpass3"}},"fill":{"INBOX":1500},"script":[{"on":"command","command":"UID FETCH","match":"ENVELOPE","nth":1,"times":1,"delay":15000},{"on":"command","command":"UID FETCH","match":"ENVELOPE","delay":5000}]}"#
        input.fileHandleForWriting.write(Data((config + "\n").utf8))
        var line = Data()
        while true {
            let byte = output.fileHandleForReading.readData(ofLength: 1)
            if byte.isEmpty || byte == Data("\n".utf8) { break }
            line.append(byte)
        }
        guard let parsed = try JSONSerialization.jsonObject(with: line) as? [String: Any] else {
            process.terminate()
            throw Failed(description: "the large account's ImapKit did not say its ports")
        }
        return (process, parsed)
    }
}
