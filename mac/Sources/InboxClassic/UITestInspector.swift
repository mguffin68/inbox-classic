// The UI end-to-end test's step of the Message Inspector (Message > Advanced), as scripts/ui-e2e/SCENARIO.md says
// and docs/message-inspector-plan.md names its pictures: the newsletter's parts, the server's BODYSTRUCTURE, a part's
// headers, the source, a part's content, the dark theme; Copy Message Location and Copy BODYSTRUCTURE.
import AppKit
import CInboxClassic

extension UITest {
    func inspector() async throws {
        step("the message inspector")
        // run alone, the account's first sync may not be done yet
        _ = await waitFor { tree.numberOfRows >= 7 ? true : nil }
        guard let row = await waitFor(30, {
            if let found = listIndex(subject: "October newsletter") { return found }
            _ = selectFolder(named: "Inbox")
            return nil
        }) else {
            check(false, "the newsletter is in the Inbox")
            return
        }
        await selectRow(row)
        check(await waitUntil(15) { (await readerText()).contains("larches are turning") }, "the newsletter is shown")

        // Message > Advanced: its picture, the submenu open over the window
        let messageMenu = NSApp.mainMenu?.items.first { $0.submenu?.title == Text.menuMessage.text }?.submenu
        let advanced = messageMenu?.items.first { $0.submenu?.title == Text.menuAdvanced.text }?.submenu
        let titles = advanced?.items.filter { !$0.isSeparatorItem }.map(\.title) ?? []
        check(titles == [Command.inspectMessage.label, Command.copyBodystructure.label, Command.copyMessageLocation.label,
                         Command.downloadAgain.label], "Message > Advanced has the inspector's commands (\(titles))")
        check(messageMenu?.items.last?.submenu === advanced, "Advanced is last in the Message menu")
        let contextTitles = main.mailbox.messageMenu()?.items.map(\.title) ?? []
        if let source = contextTitles.firstIndex(of: Text.uiMenuViewSource.text) {
            check(contextTitles[safe: source + 1] == Text.menuAdvanced.text,
                  "the message's right-click menu has Advanced after View Source (\(contextTitles))")
        } else {
            check(false, "the message's right-click menu has View Source")
        }
        // a copy of the submenu, not the menu bar's own, pops up over the window
        if let picture = Mailbox.advancedMenu(item: { AppDelegate.shared.item(for: $0) }).submenu {
            let advanced = picture
            var open = false
            let point = NSPoint(x: main.window.frame.width * 0.45, y: main.window.frame.height * 0.62)
            await trackedMenuShot(main.window, "inspect-0-menu", show: {
                open = true
                advanced.popUp(positioning: nil, at: point, in: self.main.window.contentView)
                open = false
            }, cancel: { advanced.cancelTracking() }, closed: { !open })
        }

        // Copy Message Location: the message's IMAP URL
        NSPasteboard.general.clearContents()
        command(.copyMessageLocation)
        let location = await waitFor(5) { NSPasteboard.general.string(forType: .string) }
        check(location?.hasPrefix("imap://testuser@127.0.0.1:") == true && location?.contains("/INBOX;UIDVALIDITY=") == true,
              "Copy Message Location copies the message's IMAP URL (\(location ?? ""))")

        // Inspect Message, by its key
        command(.inspectMessage)
        guard let window = await waitWindow("inspector", 10), let inspector = InspectorWindow.open.last else {
            check(false, "Inspect Message opens the Message Inspector")
            return
        }
        window.setContentSize(NSSize(width: 980, height: 700))
        window.center()
        check(window.title == "Message Inspector: October newsletter", "the window names the message (\(window.title))")
        check(inspector.partCount == 5, "the newsletter's five parts are in the outline (\(inspector.partCount))")
        check(await waitUntil(15) { inspector.hasWire }, "the server's BODYSTRUCTURE is fetched and shown")
        check(inspector.problemsLabel == Text.inspectProblemCount.text(["count": 1]),
              "one problem: HTML with no plain text alternative (\(inspector.problemsLabel))")
        let problems: NSPopUpButton? = find("inspector.problems", in: window)
        check(problems?.itemTitles.contains("1.1  " + Text.inspectProblemHtmlOnly.text) == true,
              "the problems list names it with its part (\(problems?.itemTitles ?? []))")
        check(inspector.select(section: "1.2"), "the picture's part can be chosen")
        let outline: NSOutlineView? = find("inspector.outline", in: window)
        check(outline?.numberOfRows == 5, "the outline is open all the way down (\(outline?.numberOfRows ?? 0) rows)")
        await pause(0.5)
        await shot(window, "inspect-1-outline")

        // Copy BODYSTRUCTURE: the server's, in one line
        NSPasteboard.general.clearContents()
        command(.copyBodystructure)
        let copied = await waitFor(10) { NSPasteboard.general.string(forType: .string) }
        check(copied?.hasPrefix("((") == true && copied?.contains("\"RELATED\"") == true,
              "Copy BODYSTRUCTURE copies the server's BODYSTRUCTURE (\(copied?.prefix(60) ?? ""))")

        inspector.showWire(true)
        let hints: NSButton? = find("inspector.hints", in: window)
        if hints?.state == .off {
            press(hints)
        }
        await pause(0.4)
        let wire = inspector.wireText
        check(wire.contains("encoding: \"BASE64\"") && wire.contains("\"PNG\""), "Wire shows the server's BODYSTRUCTURE with its hints")
        await shot(window, "inspect-2-wire")
        press(hints)
        _ = await waitUntil(3) { !inspector.wireText.contains("encoding:") }
        check(!inspector.wireText.contains("encoding:"), "Hints off leaves the field names out")
        press(hints)
        inspector.showWire(false)

        inspector.choose(.headers)
        await pause(0.4)
        check(inspector.headersText.hasPrefix("Content-Type: image/png"), "Headers shows the picture's own headers (\(inspector.headersText.prefix(40)))")
        await shot(window, "inspect-3-headers")

        inspector.choose(.source)
        await pause(0.4)
        check(inspector.sourceText.contains("Subject: October newsletter") && inspector.sourceText.contains("larches are turning"),
              "Source shows the whole message")
        check(inspector.sourceTinted, "the picture's lines are marked in the source")
        await shot(window, "inspect-4-source")

        inspector.choose(.structure)
        check(inspector.select(section: "2"), "the PDF's part can be chosen")
        inspector.showDecoded(true)
        await pause(0.4)
        check(inspector.contentText.hasPrefix("00000000  25 50 44 46"), "Decoded shows the PDF's bytes (\(inspector.contentText.prefix(30)))")
        let fetch: NSButton? = find("inspector.fetchCommand", in: window)
        check(fetch?.title.hasPrefix("UID FETCH ") == true && fetch?.title.hasSuffix("(BODY.PEEK[2])") == true,
              "the strip has the part's ready FETCH command (\(fetch?.title ?? ""))")
        await shot(window, "inspect-5-decoded")

        let before = NSApp.appearance
        onMain { NSApp.appearance = NSAppearance(named: .darkAqua) }
        _ = inspector.select(section: "1.2")
        await pause(0.8)
        await shot(window, "inspect-6-dark")
        onMain { NSApp.appearance = before }
        await pause(0.4)

        // Download Message Again: the copy is downloaded again, and the inspector reads it and its BODYSTRUCTURE again
        command(.downloadAgain)
        check(await waitUntil(15) { inspector.partCount == 5 && inspector.hasWire },
              "after Download Message Again the inspector shows the new copy and the server's BODYSTRUCTURE")
        check(await waitUntil(15) { (await readerText()).contains("larches are turning") }, "and the reading pane still shows the message")

        // one window a message: Inspect Message again brings it to the front
        command(.inspectMessage)
        await pause(0.5)
        check(InspectorWindow.open.count == 1, "Inspect Message again shows the same window")
        window.performClose(nil)
        check(await waitUntil(5) { !window.isVisible }, "the inspector closes")
    }
}
