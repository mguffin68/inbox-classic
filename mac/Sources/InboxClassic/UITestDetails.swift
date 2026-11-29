// The UI end-to-end test's step of a message's details: the same scenario as the other platforms'
// (scripts/ui-e2e/SCENARIO.md, "A message's details").
import AppKit
import CInboxClassic

extension UITest {
    /// the shop's message to eight people with long names, over TLS 1.3 as the provider's Received line says, its
    /// domain's signature passed by the provider
    private func detailsMessage(_ subject: String, id: String, replyTo: String? = nil) -> String {
        let names = ["Annabel Fairweather-Lindqvist", "Bartholomew Okonkwo-Raskin", "Cordelia Vanterpool",
                     "Dashiell Montgomery-Ashby", "Evangelina Throckmorton", "Florentyna Wojciechowska",
                     "Gwendolyn Abernathy-Pryce"]
        let to = names.map { "\($0) <\($0.split(separator: " ")[0].lowercased())@shop.example>" }
            + ["Hieronymus Featherstonehaugh <hieronymus.featherstonehaugh@shop.example>", "testuser@inboxclassic.test"]
        let date = "Mon, 8 Sep 2025 11:00:00 +0000"
        let thread = replyTo.map { "In-Reply-To: <\($0)>\r\nReferences: <\($0)>\r\n" } ?? ""
        return "Received: from mail.shop.example (mail.shop.example. [192.0.2.10]) by mx.inboxclassic.test with ESMTPS id "
            + "d1 (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384); \(date)\r\n"
            + "Authentication-Results: mx.inboxclassic.test; dkim=pass header.d=shop.example; spf=pass\r\n"
            + "From: Shop Team <team@shop.example>\r\nTo: \(to.joined(separator: ", "))\r\nSubject: \(subject)\r\n"
            + "Date: \(date)\r\nMessage-ID: <\(id)>\r\n\(thread)MIME-Version: 1.0\r\n"
            + "Content-Type: text/plain; charset=utf-8\r\n\r\nThe shop opens at nine tomorrow.\r\n"
    }

    /// whether `rows` name everyone in full, the TLS 1.3 transit and the shop's signature
    private func detailsComplete(_ rows: [(label: String, value: String)]) -> Bool {
        func value(_ label: Text) -> String? { rows.first { $0.label == label.text }?.value }
        return value(.headerTo)?.contains("hieronymus.featherstonehaugh@shop.example") == true
            && value(.headerFrom)?.contains("team@shop.example") == true
            && value(.detailsTransit) == Text.detailsTransitTlsVersion.text(["version": "1.3"])
            && value(.detailsSignedBy) == "shop.example"
    }

    /// the line under the sender, cut short for eight recipients, clicked open to the details in the header and clicked
    /// folded again; then the same in a frame of its conversation that is not the selected one
    func messageDetails() async throws {
        step("a message's details")
        let subject = "Everyone at the shop"
        try await addMessage(detailsMessage(subject, id: "everyone@shop.example"))
        // the Inbox chosen again while the tree may still be filling after the account was added
        for _ in 0..<6 where listIndex(subject: subject) == nil {
            selectFolder(named: "Inbox")
            command(.sync)
            _ = await waitUntil(10) { self.listIndex(subject: subject) != nil }
        }
        guard let row = listIndex(subject: subject) else {
            let listed = (0..<list.numberOfRows).compactMap { main.mailbox.row($0)?.subject }
            check(false, "the shop's message to eight people is listed (\(listed))")
            return
        }
        // another message first: a message alone is always the same frame, which held that one's details before
        await selectRow(row == 0 ? 1 : 0)
        let stack = main.mailbox.reader.stack
        if let first = stack.frameViews.first {
            first.pressDetailsForTest()
        }
        await selectRow(row)
        check(await waitUntil(15) { stack.frameViews.count == 1 && stack.frameViews[0].detailsForTest.line.contains("Annabel") },
              "the shop's message opens")
        guard let frame = stack.frameViews.first else { return }
        check(frame.detailsForTest.cut, "the line under its sender is cut short (\(frame.detailsForTest.line))")
        await shot(main.window, "read-header-details-folded")
        onMain { frame.pressDetailsForTest() }
        check(await waitUntil(5) { self.detailsComplete(frame.detailsForTest.rows) },
              "clicked, the header shows the details: everyone in full, the delivery over TLS 1.3 and the shop's signature (\(frame.detailsForTest.rows))")
        check(frame.detailsForTest.line == Text.uiConversationHideDetails.text, "the line says Hide Details")
        check(frame.detailViewsForTest == 2 * frame.detailsForTest.rows.count,
              "only this message's rows are in the header (\(frame.detailViewsForTest) views for \(frame.detailsForTest.rows.count) rows)")
        await shot(main.window, "read-header-details")
        let before = NSApp.appearance
        onMain { NSApp.appearance = NSAppearance(named: .darkAqua) }
        await pause(1)
        await shot(main.window, "read-header-details-dark")
        onMain { NSApp.appearance = before }
        onMain { frame.pressDetailsForTest() }
        check(await waitUntil(5) { frame.detailsForTest.rows.isEmpty && frame.detailsForTest.line.contains("Annabel") },
              "clicked again, the details fold back into the line")
        // as VoiceOver presses it (and Space on it, the same action): open, then folded again
        let pressed = frame.accessibilityPressDetailsForTest()
        let openedByPress = await waitUntil(5) { self.detailsComplete(frame.detailsForTest.rows) }
        check(pressed && openedByPress,
              "pressed by VoiceOver, the line opens the details too")
        _ = frame.accessibilityPressDetailsForTest()
        check(await waitUntil(5) { frame.detailsForTest.rows.isEmpty }, "and folds them again")

        // a reply: the conversation's frames, the details of the one not selected
        try await addMessage(detailsMessage("Re: \(subject)", id: "everyone-2@shop.example", replyTo: "everyone@shop.example"))
        command(.sync)
        // the conversation's row, once the two are threaded
        let threaded = {
            (0..<self.list.numberOfRows).first { self.main.mailbox.row($0)?.subject == subject && self.main.mailbox.row($0)?.threadCount == 2 }
        }
        let head = await waitFor(30) { threaded() }
        check(head != nil, "the reply comes into the conversation")
        if let head {
            // shown alone before: another row first, so selecting it shows it anew, as a conversation
            await selectRow(head == 0 ? 1 : 0)
            await selectRow(head)
        }
        command(.openAllMessages)
        check(await waitUntil(20) { stack.frameViews.count == 2 }, "both messages open (\(stack.frameViews.count))")
        guard let other = stack.frameViews.first(where: { !$0.selected }) else {
            check(false, "a frame is not the selected one")
            return
        }
        onMain { other.pressDetailsForTest() }
        check(await waitUntil(5) { self.detailsComplete(other.detailsForTest.rows) },
              "in a conversation, a frame not selected opens its details too (\(other.detailsForTest.rows))")
        await shot(main.window, "read-header-details-conversation")
        onMain { other.pressDetailsForTest() }

        // the messages taken away again, so the steps after it find the Inbox as before
        for message in await messages("INBOX") where raw(message).contains("Message-ID: <everyone") {
            if let uid = message["uid"] as? Int {
                try await restCall("DELETE", "\(rest)/INBOX/messages/\(uid)")
            }
        }
        command(.sync)
        _ = await waitUntil(20) { self.listIndex(subject: subject) == nil }
    }
}
