// File > Properties of a message, as Outlook Express had it: General (what the message is, where, how large, its
// files, whether it is signed or encrypted, when it was sent and received, in the core's words) and Details (its
// internet headers, with Message Source… opening the Message Inspector on its Source tab).
import AppKit
import CInboxClassic

@MainActor
func messagePropertiesDialog(core: Core, folder: Int64, uid: UInt64, subject: String) {
    guard uid != 0 else {
        inform(Text.uiSelectMessageFirst.text)
        return
    }
    let list = pe_message_properties(core.handle, folder, uid)
    guard let list, let headers = taken(pe_message_headers(core.handle, folder, uid)) else {
        pe_properties_free(list)
        inform(Text.uiNotDownloaded.text)
        return
    }
    defer { pe_properties_free(list) }
    var rows: [(String, String)] = []
    for index in 0..<pe_properties_count(list) {
        let row = pe_properties_get(list, index).pointee
        rows.append((text(row.label), text(row.value)))
    }
    let dialog = PropertiesDialog(subject: subject, rows: rows, headers: headers)
    if dialog.run() {
        InspectorWindow.show(core: core, folder: folder, uid: uid, tab: .source)
    }
}

@MainActor
private final class PropertiesDialog: NSObject {
    private let window: TextDialogWindow
    private var wantsSource = false

    init(subject: String, rows: [(String, String)], headers: String) {
        window = TextDialogWindow(contentRect: NSRect(x: 0, y: 0, width: 560, height: 500), styleMask: [.titled, .resizable],
                                  backing: .buffered, defer: true)
        super.init()
        window.title = subject.isEmpty ? Text.uiProperties.text : Text.uiPropertiesOf.text(["subject": subject])
        window.identifier = NSUserInterfaceItemIdentifier("properties")
        window.minSize = NSSize(width: 440, height: 380)
        window.autorecalculatesKeyViewLoop = true

        let tabs = NSTabView()
        tabs.setAccessibilityIdentifier("properties.tabs")
        let general = NSTabViewItem(identifier: "general")
        general.label = Text.uiPropertiesGeneral.text
        general.view = filling(generalView(subject: subject, rows: rows))
        let details = NSTabViewItem(identifier: "details")
        details.label = Text.uiPropertiesDetails.text
        details.view = filling(detailsView(headers: headers))
        tabs.addTabViewItem(general)
        tabs.addTabViewItem(details)

        let ok = NSButton(title: Text.uiOk.text, target: NSApp, action: #selector(NSApplication.stopModal as (NSApplication) -> () -> Void))
        ok.keyEquivalent = "\r"
        ok.setAccessibilityIdentifier("properties.ok")
        let buttons = NSStackView(views: [NSView(), ok])
        let stack = NSStackView(views: [tabs, buttons])
        stack.orientation = .vertical
        stack.alignment = .width
        stack.spacing = 12
        stack.edgeInsets = NSEdgeInsets(top: 12, left: 20, bottom: 20, right: 20)
        tabs.translatesAutoresizingMaskIntoConstraints = false
        tabs.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -40).isActive = true
        buttons.widthAnchor.constraint(equalTo: tabs.widthAnchor).isActive = true
        tabs.setContentHuggingPriority(.defaultLow, for: .vertical)
        window.contentView = stack
        window.center()
    }

    /// a page that fills its tab: `view` pinned inside a view the tab view sizes
    private func filling(_ view: NSView) -> NSView {
        let page = NSView()
        page.autoresizingMask = [.width, .height]
        view.translatesAutoresizingMaskIntoConstraints = false
        page.addSubview(view)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: page.topAnchor), view.bottomAnchor.constraint(equalTo: page.bottomAnchor),
            view.leadingAnchor.constraint(equalTo: page.leadingAnchor), view.trailingAnchor.constraint(equalTo: page.trailingAnchor),
        ])
        return page
    }

    private func generalView(subject: String, rows: [(String, String)]) -> NSView {
        let title = NSTextField(wrappingLabelWithString: subject.isEmpty ? Text.uiProperties.text : subject)
        title.font = .systemFont(ofSize: NSFont.systemFontSize + 4, weight: .semibold)
        title.setAccessibilityIdentifier("properties.subject")
        let line = NSBox()
        line.boxType = .separator
        let grid = NSGridView(views: rows.enumerated().map { index, row in
            let label = NSTextField(labelWithString: row.0 + ":")
            label.textColor = .secondaryLabelColor
            label.alignment = .right
            let value = NSTextField(wrappingLabelWithString: row.1)
            value.isSelectable = true
            value.setAccessibilityIdentifier("properties.value.\(index)")
            value.setAccessibilityLabel(row.0)
            return [label, value]
        })
        grid.column(at: 0).xPlacement = .trailing
        grid.rowSpacing = 8
        grid.columnSpacing = 10
        grid.rowAlignment = .firstBaseline
        grid.setAccessibilityIdentifier("properties.general")
        let stack = NSStackView(views: [title, line, grid, NSView()])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 14
        stack.edgeInsets = NSEdgeInsets(top: 16, left: 16, bottom: 16, right: 16)
        line.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -32).isActive = true
        title.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -32).isActive = true
        grid.widthAnchor.constraint(lessThanOrEqualTo: stack.widthAnchor, constant: -32).isActive = true
        return stack
    }

    private func detailsView(headers: String) -> NSView {
        let intro = NSTextField(labelWithString: Text.uiInternetHeaders.text)
        let scroll = NSTextView.scrollableTextView()
        let view = scroll.documentView as! NSTextView
        view.isEditable = false
        view.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        view.textContainerInset = NSSize(width: 4, height: 6)
        view.string = headers
        view.setAccessibilityIdentifier("properties.headers")
        scroll.borderType = .lineBorder
        let source = NSButton(title: Text.uiPropertiesSourceButton.opens, target: self, action: #selector(sourceClicked))
        source.setAccessibilityIdentifier("properties.source")
        let buttons = NSStackView(views: [NSView(), source])
        let stack = NSStackView(views: [intro, scroll, buttons])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
        scroll.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -24).isActive = true
        buttons.widthAnchor.constraint(equalTo: scroll.widthAnchor).isActive = true
        scroll.heightAnchor.constraint(greaterThanOrEqualToConstant: 200).isActive = true
        return stack
    }

    @objc private func sourceClicked() {
        wantsSource = true
        NSApp.stopModal()
    }

    /// runs it; whether Message Source… closed it
    func run() -> Bool {
        Modal.opened(window)
        NSApp.runModal(for: window)
        Modal.closed(window)
        window.orderOut(nil)
        return wantsSource
    }
}
