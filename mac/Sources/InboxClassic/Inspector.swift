// The Message Inspector (Message > Advanced > Inspect Message, and View > Message Source): a message's parts as the
// core reads them (Outline), the server's BODYSTRUCTURE as it sent it (Wire), the headers of a part, and the source,
// with a strip under them that tells about the part selected. Everything shown comes from the core
// (pe-core inspect.rs), made safe there; this window only lays it out. docs/message-inspector-plan.md.
import AppKit
import CInboxClassic

/// The window of the inspector: Cmd+1, Cmd+2 and Cmd+3 choose its tabs
final class InspectorFrame: NSWindow {
    var tabKey: ((Int) -> Void)?

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if modifiers == .command, let key = event.charactersIgnoringModifiers, let number = Int(key), (1...3).contains(number) {
            tabKey?(number - 1)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

/// The colour and the symbol of a kind of part: the same hue in both themes, readable on each (never the only sign:
/// the type is written beside it)
enum PartLook {
    static func color(_ kind: PePartKind) -> NSColor {
        switch kind {
        case PE_PART_KIND_TEXT: return .lightDark(0x0B62C4, 0x7AB8FF)
        case PE_PART_KIND_IMAGE: return .lightDark(0x7A3FD1, 0xC59BFF)
        case PE_PART_KIND_AUDIO, PE_PART_KIND_VIDEO: return .lightDark(0x0A7A80, 0x4FD1D9)
        case PE_PART_KIND_APPLICATION: return .lightDark(0xB34700, 0xFFA867)
        case PE_PART_KIND_MESSAGE: return .lightDark(0x1C7C3A, 0x5FD483)
        default: return .secondaryLabelColor
        }
    }

    static func symbol(_ kind: PePartKind) -> String {
        switch kind {
        case PE_PART_KIND_MULTIPART: return "square.stack"
        case PE_PART_KIND_MESSAGE: return "envelope"
        case PE_PART_KIND_TEXT: return "doc.plaintext"
        case PE_PART_KIND_IMAGE: return "photo"
        case PE_PART_KIND_AUDIO: return "waveform"
        case PE_PART_KIND_VIDEO: return "film"
        case PE_PART_KIND_APPLICATION: return "doc"
        default: return "questionmark.square.dashed"
        }
    }

    /// The colours of Wire's runs
    static func runColor(_ style: PeRunStyle) -> NSColor {
        switch style {
        case PE_RUN_STYLE_STRING: return .lightDark(0x8A2C00, 0xF0A070)
        case PE_RUN_STYLE_NUMBER: return .lightDark(0x0B5394, 0x9CC8FF)
        case PE_RUN_STYLE_NIL, PE_RUN_STYLE_PUNCTUATION, PE_RUN_STYLE_HINT: return .secondaryLabelColor
        default: return .labelColor
        }
    }

    static func problemImage(_ level: PeProblemLevel) -> NSImage? {
        switch level {
        case PE_PROBLEM_LEVEL_WARNING:
            let image = NSImage(systemSymbolName: "exclamationmark.triangle.fill", accessibilityDescription: nil)
            return image?.withSymbolConfiguration(.init(paletteColors: [.black, .systemYellow]))
        case PE_PROBLEM_LEVEL_NOTE:
            return NSImage(systemSymbolName: "info.circle", accessibilityDescription: nil)?
                .withSymbolConfiguration(.init(paletteColors: [.secondaryLabelColor]))
        default: return nil
        }
    }
}

/// A part of the outline: its row in the inspection and its parts
final class PartNode: NSObject {
    let index: Int
    var children: [PartNode] = []
    init(_ index: Int) { self.index = index }
}

/// A cell of the outline whose coloured words and marks turn to the selection's text colour on a selected row
final class PartCell: NSTableCellView {
    var colored: [(NSTextField, NSColor)] = []
    var tinted: [(NSImageView, NSColor)] = []
    var bars: [(SizeBar, NSColor)] = []

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet {
            let selected = backgroundStyle == .emphasized
            for (field, color) in colored {
                field.textColor = selected ? .alternateSelectedControlTextColor : color
            }
            for (image, color) in tinted {
                image.contentTintColor = selected ? .alternateSelectedControlTextColor : color
            }
            for (bar, color) in bars {
                bar.color = selected ? .alternateSelectedControlTextColor : color
            }
        }
    }
}

/// Views on top of each other, one shown: the inspector's tabs and Outline and Wire
final class PageStack: NSView {
    private(set) var pages: [NSView] = []

    func set(_ views: [NSView]) {
        pages = views
        for (index, view) in views.enumerated() {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: topAnchor), view.bottomAnchor.constraint(equalTo: bottomAnchor),
                view.leadingAnchor.constraint(equalTo: leadingAnchor), view.trailingAnchor.constraint(equalTo: trailingAnchor),
            ])
            view.isHidden = index != 0
        }
    }

    func show(_ index: Int) {
        for (at, view) in pages.enumerated() {
            view.isHidden = at != index
        }
    }
}

/// The thin bar of a part's size against the largest part's
final class SizeBar: NSView {
    var fraction: CGFloat = 0 { didSet { needsDisplay = true } }
    var color: NSColor = .secondaryLabelColor { didSet { needsDisplay = true } }

    override var intrinsicContentSize: NSSize { NSSize(width: 56, height: 5) }

    override func draw(_ dirtyRect: NSRect) {
        let track = NSBezierPath(roundedRect: bounds, xRadius: bounds.height / 2, yRadius: bounds.height / 2)
        NSColor.quaternaryLabelColor.setFill()
        track.fill()
        guard fraction > 0 else { return }
        var filled = bounds
        filled.size.width = max(bounds.height, bounds.width * min(fraction, 1))
        color.setFill()
        NSBezierPath(roundedRect: filled, xRadius: bounds.height / 2, yRadius: bounds.height / 2).fill()
    }
}

/// The gutter of a text view: a label for each line (a part number, a line number), right aligned, dimmed
final class GutterRuler: NSRulerView {
    /// where each line starts in the text (UTF-16), and its label
    var starts: [Int] = []
    var labels: [String] = []
    /// a mark before a line's label (a problem of the part that starts there)
    var marks: [Int: NSImage] = [:]
    private let font = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)

    init(scroll: NSScrollView) {
        super.init(scrollView: scroll, orientation: .verticalRuler)
        clientView = scroll.documentView
        ruleThickness = 52
        // the ruler's bounds move with the document: nothing it draws may land outside it (on the bar above)
        clipsToBounds = true
    }

    required init(coder: NSCoder) { fatalError() }

    func set(starts: [Int], labels: [String], marks: [Int: NSImage] = [:]) {
        self.starts = starts
        self.labels = labels
        self.marks = marks
        let widest = labels.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        ruleThickness = max(36, ceil(widest) + (marks.isEmpty ? 20 : 34))
        needsDisplay = true
    }

    override func drawHashMarksAndLabels(in rect: NSRect) {
        NSColor.textBackgroundColor.setFill()
        rect.fill()
        NSColor.separatorColor.setFill()
        NSRect(x: bounds.maxX - 1, y: rect.minY, width: 1, height: rect.height).intersection(visibleRect).fill()
        guard let text = clientView as? NSTextView, let layout = text.layoutManager, let container = text.textContainer,
              !starts.isEmpty else { return }
        let visible = text.visibleRect
        let glyphs = layout.glyphRange(forBoundingRect: visible, in: container)
        let chars = layout.characterRange(forGlyphRange: glyphs, actualGlyphRange: nil)
        var line = max(0, (starts.lastIndex { $0 <= chars.location }) ?? 0)
        let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.tertiaryLabelColor]
        let inset = text.textContainerInset.height
        while line < starts.count && starts[line] <= NSMaxRange(chars) {
            let glyph = layout.glyphIndexForCharacter(at: min(starts[line], max(0, text.string.utf16.count - 1)))
            if text.string.utf16.count > 0 {
                let fragment = layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
                let y = fragment.minY + inset - visible.minY + convert(NSPoint.zero, from: text).y
                let label = labels[safe: line] ?? ""
                if !label.isEmpty {
                    let size = (label as NSString).size(withAttributes: attributes)
                    let top = y + (fragment.height - size.height) / 2
                    (label as NSString).draw(at: NSPoint(x: ruleThickness - size.width - 8, y: top), withAttributes: attributes)
                }
                if let mark = marks[line] {
                    mark.draw(in: NSRect(x: 6, y: y + (fragment.height - 12) / 2, width: 12, height: 12))
                }
            }
            line += 1
        }
    }

    override var isFlipped: Bool { true }
}

extension Array {
    subscript(safe index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}

@MainActor
final class InspectorWindow: NSObject, NSWindowDelegate, NSToolbarDelegate, NSOutlineViewDataSource, NSOutlineViewDelegate,
    NSTextViewDelegate, NSSplitViewDelegate {
    enum Tab: Int {
        case structure, headers, source
    }

    /// the inspectors open now, one a message
    private(set) static var open: [InspectorWindow] = []

    let core: Core
    let folder: Int64
    let uid: UInt64
    let window: InspectorFrame
    private var inspection: OpaquePointer?
    private var nodes: [PartNode] = []
    private var roots: [PartNode] = []
    private var selected = 0
    private var tab: Tab = .structure
    private var wireMode = false
    private var decoded = true
    private var failed: String?
    /// an inspection being built off the main thread
    private var building = false
    /// Wire's text being set: its selection moves by itself, not by a click
    private var fillingWire = false

    // the parts
    private let tabs = NSSegmentedControl()
    private let pages = PageStack()
    private let modes = NSSegmentedControl()
    private let modePages = PageStack()
    private let hints = NSButton(checkboxWithTitle: Text.uiInspectorHints.text, target: nil, action: nil)
    private let problems = NSPopUpButton(frame: .zero, pullsDown: true)
    private let copyStructure = NSButton(title: Text.uiInspectorCopyBodystructure.text, target: nil, action: nil)
    private let outline = NSOutlineView()
    private let wire: NSScrollView
    private let wireRuler: GutterRuler
    private let wireState = NSTextField(labelWithString: "")
    private let wireSpinner = NSProgressIndicator()
    private let headerWhose = NSTextField(labelWithString: "")
    private let headerType = NSTextField(labelWithString: "")
    private let headers: NSScrollView
    private let headersRuler: GutterRuler
    private let source: NSScrollView
    private let sourceRuler: GutterRuler
    private var sourceStarts: [Int] = []
    /// where each line of Wire starts (UTF-16) and the part it belongs to
    private var wireStarts: [Int] = []
    private var wireParts: [Int] = []
    private let waiting = NSTextField(labelWithString: Text.readerDownloading.text)
    private let split = NSSplitView()
    // the strip
    private let stripNumber = NSTextField(labelWithString: "")
    private let stripType = NSTextField(labelWithString: "")
    private let stripDetails = NSTextField(labelWithString: "")
    private let fetchBody = NSButton(title: "", target: nil, action: nil)
    private let fetchHeaders = NSButton(title: "", target: nil, action: nil)
    private let fetchCommand = NSButton(title: "", target: nil, action: nil)
    private let rawDecoded = NSSegmentedControl()
    private let contentNote = NSTextField(labelWithString: "")
    private let savePart = NSButton(title: Text.uiInspectorSavePart.text, target: nil, action: nil)
    private let content: NSScrollView

    private static let hintsKey = "inspectorHints"
    private var hintsOn: Bool {
        get { UserDefaults.standard.object(forKey: Self.hintsKey) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: Self.hintsKey) }
    }

    // ---- opening ----

    /// the inspector of the message `uid` of `folder`, on `tab`: the one open brought to the front, or a new one
    @discardableResult
    static func show(core: Core, folder: Int64, uid: UInt64, tab: Tab) -> InspectorWindow? {
        guard uid != 0 else {
            inform(Text.uiSelectMessageFirst.text)
            return nil
        }
        if let shown = open.first(where: { $0.folder == folder && $0.uid == uid }) {
            shown.choose(tab)
            shown.window.makeKeyAndOrderFront(nil)
            return shown
        }
        let made = InspectorWindow(core: core, folder: folder, uid: uid)
        if let last = open.last?.window {
            made.window.setFrameTopLeftPoint(made.window.cascadeTopLeft(from: NSPoint(x: last.frame.minX, y: last.frame.maxY)))
        } else if TestHooks.testing || !made.window.setFrameUsingName("Inspector") {
            made.window.center()
        }
        open.append(made)
        made.choose(tab)
        made.build()
        made.window.makeKeyAndOrderFront(nil)
        return made
    }

    /// the inspector in front
    static var key: InspectorWindow? { open.first { $0.window.isKeyWindow } }

    /// the core's events: the message here, its BODYSTRUCTURE here (and a Copy BODYSTRUCTURE that waited for it)
    static func onEvent(_ event: CoreEvent) {
        if event.kind == PE_EVENT_KIND_STRUCTURE_FETCHED, let core = AppDelegate.shared.core {
            var failed = false
            copyOrBeep(taken(pe_message_body_structure_to_copy(core.handle, event.folder, event.uid, &failed)), beep: failed)
        }
        for shown in open where shown.folder == event.folder && shown.uid == event.uid {
            shown.onEvent(event)
        }
    }

    /// Copy BODYSTRUCTURE: the server's, now, or once the core has fetched it (`onEvent`)
    static func copyBodyStructure(core: Core, folder: Int64, uid: UInt64) {
        guard uid != 0 else { return }
        var waiting = false
        copyOrBeep(taken(pe_message_copy_body_structure(core.handle, folder, uid, &waiting)), beep: !waiting)
    }

    /// `text` copied; a beep when there is none and `beep` says it will not come
    private static func copyOrBeep(_ text: String?, beep: Bool) {
        if let text {
            copyString(text)
        } else if beep {
            NSSound.beep()
        }
    }

    /// Copy Message Location: an IMAP URL
    static func copyLocation(core: Core, folder: Int64, uid: UInt64) {
        guard uid != 0, let text = taken(pe_message_location(core.handle, folder, uid)) else {
            NSSound.beep()
            return
        }
        copyString(text)
    }

    /// Download Message Again
    static func downloadAgain(core: Core, folder: Int64, uid: UInt64) {
        if uid == 0 || !pe_message_download_again(core.handle, folder, uid) {
            NSSound.beep()
        }
    }

    static func copyString(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    private init(core: Core, folder: Int64, uid: UInt64) {
        self.core = core
        self.folder = folder
        self.uid = uid
        window = InspectorFrame(contentRect: NSRect(x: 0, y: 0, width: 960, height: 680),
                                styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        wire = NSTextView.scrollableTextView()
        headers = NSTextView.scrollableTextView()
        source = NSTextView.scrollableTextView()
        content = NSTextView.scrollableTextView()
        wireRuler = GutterRuler(scroll: wire)
        headersRuler = GutterRuler(scroll: headers)
        sourceRuler = GutterRuler(scroll: source)
        super.init()
        window.identifier = NSUserInterfaceItemIdentifier("inspector")
        window.title = Text.inspectTitleUntitled.text
        window.minSize = NSSize(width: 640, height: 460)
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.tabKey = { [weak self] index in self?.choose(Tab(rawValue: index) ?? .structure) }
        if !TestHooks.testing {
            window.setFrameAutosaveName("Inspector")
        }
        layOut()
    }

    // ---- the window ----

    private func layOut() {
        tabs.segmentStyle = .automatic
        tabs.trackingMode = .selectOne
        tabs.segmentCount = 3
        for (index, word) in [Text.uiInspectorStructure, .uiInspectorHeaders, .uiInspectorSource].enumerated() {
            tabs.setLabel(word.text, forSegment: index)
            tabs.setWidth(0, forSegment: index)
        }
        tabs.target = self
        tabs.action = #selector(tabChosen)
        tabs.setAccessibilityIdentifier("inspector.tabs")
        let toolbar = NSToolbar(identifier: "inspector")
        toolbar.delegate = self
        toolbar.displayMode = .iconOnly
        window.toolbar = toolbar
        window.toolbarStyle = .unified

        pages.set([structurePage(), headersPage(), sourcePage()])

        split.isVertical = false
        split.dividerStyle = .thin
        split.delegate = self
        split.addArrangedSubview(pages)
        split.addArrangedSubview(strip())
        split.setHoldingPriority(.defaultLow, forSubviewAt: 0)
        split.setHoldingPriority(.defaultHigh + 1, forSubviewAt: 1)

        waiting.font = .systemFont(ofSize: NSFont.systemFontSize + 2)
        waiting.textColor = .secondaryLabelColor
        waiting.alignment = .center
        waiting.setAccessibilityIdentifier("inspector.waiting")

        let root = NSView()
        for view in [split, waiting] {
            view.translatesAutoresizingMaskIntoConstraints = false
            root.addSubview(view)
        }
        NSLayoutConstraint.activate([
            split.topAnchor.constraint(equalTo: root.topAnchor),
            split.bottomAnchor.constraint(equalTo: root.bottomAnchor),
            split.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            split.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            waiting.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            waiting.centerYAnchor.constraint(equalTo: root.centerYAnchor),
            waiting.widthAnchor.constraint(lessThanOrEqualTo: root.widthAnchor, constant: -64),
        ])
        waiting.maximumNumberOfLines = 0
        window.contentView = root
        window.layoutIfNeeded()
        split.setPosition(window.contentLayoutRect.height - 232, ofDividerAt: 0)
    }

    private static let tabsItem = NSToolbarItem.Identifier("inspector.tabs")

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] { [.flexibleSpace, Self.tabsItem] }
    // the tabs on the right, so the title (the message's subject) has the room
    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] { [.flexibleSpace, Self.tabsItem] }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier identifier: NSToolbarItem.Identifier,
                 willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        let item = NSToolbarItem(itemIdentifier: identifier)
        item.view = tabs
        item.label = Text.uiInspectorStructure.text
        return item
    }

    /// a bar over a page: its controls on one line, the platform's small size
    private func bar(_ views: [NSView]) -> NSView {
        let stack = NSStackView(views: views)
        stack.orientation = .horizontal
        stack.alignment = .centerY
        stack.spacing = 10
        stack.edgeInsets = NSEdgeInsets(top: 6, left: 12, bottom: 6, right: 12)
        let box = NSVisualEffectView()
        box.material = .headerView
        box.blendingMode = .withinWindow
        stack.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(stack)
        let line = NSBox()
        line.boxType = .separator
        line.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(line)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: box.topAnchor),
            stack.bottomAnchor.constraint(equalTo: box.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            line.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            line.bottomAnchor.constraint(equalTo: box.bottomAnchor),
            box.heightAnchor.constraint(equalToConstant: 36),
        ])
        return box
    }

    private func page(bar: NSView, body: NSView) -> NSView {
        let stack = NSStackView(views: [bar, body])
        stack.orientation = .vertical
        stack.spacing = 0
        stack.alignment = .width
        stack.setHuggingPriority(.defaultLow, for: .vertical)
        return stack
    }

    private func small(_ control: NSControl) {
        control.controlSize = .small
        control.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
    }

    private func structurePage() -> NSView {
        modes.segmentCount = 2
        modes.trackingMode = .selectOne
        modes.setLabel(Text.uiInspectorOutline.text, forSegment: 0)
        modes.setLabel(Text.uiInspectorWire.text, forSegment: 1)
        modes.selectedSegment = 0
        modes.target = self
        modes.action = #selector(modeChosen)
        modes.setAccessibilityIdentifier("inspector.modes")
        small(modes)
        hints.state = hintsOn ? .on : .off
        hints.target = self
        hints.action = #selector(hintsChanged)
        hints.setAccessibilityIdentifier("inspector.hints")
        hints.isHidden = true
        small(hints)
        problems.target = self
        problems.action = #selector(problemChosen)
        problems.setAccessibilityIdentifier("inspector.problems")
        (problems.cell as? NSPopUpButtonCell)?.arrowPosition = .arrowAtBottom
        problems.isBordered = false
        small(problems)
        copyStructure.bezelStyle = .push
        copyStructure.target = self
        copyStructure.action = #selector(copyStructureClicked)
        copyStructure.setAccessibilityIdentifier("inspector.copyStructure")
        small(copyStructure)
        let spacer = NSView()
        spacer.setContentHuggingPriority(.init(1), for: .horizontal)
        let structureBar = bar([modes, hints, spacer, problems, copyStructure])

        // the outline: a column each of the part number, the type, the encoding, the size, the details
        outline.headerView = nil
        outline.style = .inset
        outline.rowSizeStyle = .custom
        outline.rowHeight = 24
        outline.usesAlternatingRowBackgroundColors = false
        outline.indentationPerLevel = 14
        outline.intercellSpacing = NSSize(width: 10, height: 2)
        for (id, width) in [("number", 72.0), ("type", 220.0), ("encoding", 120.0), ("size", 150.0), ("details", 360.0)] {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(id))
            column.width = width
            column.minWidth = id == "details" ? 120 : width * 0.6
            outline.addTableColumn(column)
        }
        outline.outlineTableColumn = outline.tableColumns[1]
        outline.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        outline.dataSource = self
        outline.delegate = self
        outline.setAccessibilityIdentifier("inspector.outline")
        outline.setAccessibilityLabel(Text.uiInspectorParts.text)
        let outlineScroll = NSScrollView()
        outlineScroll.documentView = outline
        outlineScroll.hasVerticalScroller = true
        outlineScroll.drawsBackground = false
        outlineScroll.automaticallyAdjustsContentInsets = false
        outlineScroll.contentInsets = NSEdgeInsetsZero

        // Wire
        let wireView = wire.documentView as! NSTextView
        setUpText(wireView, id: "inspector.wire")
        wireView.delegate = self
        wire.verticalRulerView = wireRuler
        wire.hasVerticalRuler = true
        wire.rulersVisible = true
        wireState.textColor = .secondaryLabelColor
        wireState.alignment = .center
        wireState.maximumNumberOfLines = 0
        wireState.setAccessibilityIdentifier("inspector.wireState")
        wireSpinner.style = .spinning
        wireSpinner.controlSize = .small
        let wireBox = NSView()
        let stateStack = NSStackView(views: [wireSpinner, wireState])
        stateStack.orientation = .vertical
        stateStack.spacing = 8
        for view in [wire, stateStack] {
            view.translatesAutoresizingMaskIntoConstraints = false
            wireBox.addSubview(view)
        }
        NSLayoutConstraint.activate([
            wire.topAnchor.constraint(equalTo: wireBox.topAnchor), wire.bottomAnchor.constraint(equalTo: wireBox.bottomAnchor),
            wire.leadingAnchor.constraint(equalTo: wireBox.leadingAnchor), wire.trailingAnchor.constraint(equalTo: wireBox.trailingAnchor),
            stateStack.centerXAnchor.constraint(equalTo: wireBox.centerXAnchor),
            stateStack.centerYAnchor.constraint(equalTo: wireBox.centerYAnchor),
            stateStack.widthAnchor.constraint(lessThanOrEqualTo: wireBox.widthAnchor, constant: -64),
        ])

        modePages.set([outlineScroll, wireBox])
        return page(bar: structureBar, body: modePages)
    }

    private func headersPage() -> NSView {
        headerWhose.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .medium)
        headerWhose.textColor = .secondaryLabelColor
        headerWhose.setAccessibilityIdentifier("inspector.headersOf")
        let view = headers.documentView as! NSTextView
        setUpText(view, id: "inspector.headers")
        headers.verticalRulerView = headersRuler
        headers.hasVerticalRuler = true
        headers.rulersVisible = true
        let spacer = NSView()
        spacer.setContentHuggingPriority(.init(1), for: .horizontal)
        headerType.font = .systemFont(ofSize: NSFont.smallSystemFontSize, weight: .semibold)
        return page(bar: bar([headerType, headerWhose, spacer]), body: headers)
    }

    private func sourcePage() -> NSView {
        let view = source.documentView as! NSTextView
        setUpText(view, id: "inspector.source")
        source.verticalRulerView = sourceRuler
        source.hasVerticalRuler = true
        source.rulersVisible = true
        let save = NSButton(title: Command.saveAs.label, target: self, action: #selector(saveMessage))
        save.setAccessibilityIdentifier("source.save")
        small(save)
        let spacer = NSView()
        spacer.setContentHuggingPriority(.init(1), for: .horizontal)
        return page(bar: bar([spacer, save]), body: source)
    }

    private func setUpText(_ view: NSTextView, id: String) {
        view.enclosingScrollView?.automaticallyAdjustsContentInsets = false
        view.enclosingScrollView?.contentInsets = NSEdgeInsetsZero
        view.isEditable = false
        view.isSelectable = true
        view.isRichText = true
        view.usesFindBar = true
        view.isIncrementalSearchingEnabled = true
        view.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        view.textContainerInset = NSSize(width: 6, height: 8)
        view.setAccessibilityIdentifier(id)
        // long lines run on (a base64 line can be thousands of characters): scrolled sideways, not wrapped
        view.isHorizontallyResizable = true
        view.textContainer?.widthTracksTextView = false
        view.textContainer?.containerSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        view.enclosingScrollView?.hasHorizontalScroller = true
        view.enclosingScrollView?.autohidesScrollers = true
    }

    /// the strip under the tabs: the part selected, its FETCH names, its content raw or decoded, Save Part As
    private func strip() -> NSView {
        stripNumber.font = .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .semibold)
        stripType.font = .systemFont(ofSize: NSFont.systemFontSize, weight: .semibold)
        stripDetails.textColor = .secondaryLabelColor
        stripDetails.lineBreakMode = .byTruncatingTail
        stripDetails.setContentCompressionResistancePriority(.init(1), for: .horizontal)
        stripType.setAccessibilityIdentifier("inspector.stripType")
        let title = NSStackView(views: [stripNumber, stripType, stripDetails])
        title.spacing = 8
        title.alignment = .firstBaseline

        for (button, id) in [(fetchBody, "inspector.fetchBody"), (fetchHeaders, "inspector.fetchHeaders"),
                             (fetchCommand, "inspector.fetchCommand")] {
            button.bezelStyle = .push
            button.controlSize = .small
            button.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            button.image = NSImage(systemSymbolName: "doc.on.doc", accessibilityDescription: Text.uiInspectorCopy.text)?
                .withSymbolConfiguration(.init(pointSize: 10, weight: .regular))
            button.imagePosition = .imageTrailing
            button.toolTip = Text.uiInspectorCopy.text
            button.target = self
            button.action = #selector(copyFetch(_:))
            button.setAccessibilityIdentifier(id)
        }
        let fetches = NSStackView(views: [fetchBody, fetchHeaders, fetchCommand])
        fetches.spacing = 6

        rawDecoded.segmentCount = 2
        rawDecoded.trackingMode = .selectOne
        rawDecoded.setLabel(Text.uiInspectorRaw.text, forSegment: 0)
        rawDecoded.setLabel(Text.uiInspectorDecoded.text, forSegment: 1)
        rawDecoded.selectedSegment = 1
        rawDecoded.target = self
        rawDecoded.action = #selector(rawDecodedChosen)
        rawDecoded.setAccessibilityIdentifier("inspector.decoded")
        small(rawDecoded)
        contentNote.textColor = .secondaryLabelColor
        contentNote.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        contentNote.lineBreakMode = .byTruncatingTail
        contentNote.setContentCompressionResistancePriority(.init(1), for: .horizontal)
        contentNote.setAccessibilityIdentifier("inspector.contentNote")
        savePart.target = self
        savePart.action = #selector(savePartClicked)
        savePart.setAccessibilityIdentifier("inspector.savePart")
        small(savePart)
        let spacer = NSView()
        spacer.setContentHuggingPriority(.init(1), for: .horizontal)
        let contentBar = NSStackView(views: [rawDecoded, contentNote, spacer, savePart])
        contentBar.spacing = 10
        contentBar.alignment = .centerY

        let view = content.documentView as! NSTextView
        setUpText(view, id: "inspector.content")
        view.setAccessibilityLabel(Text.uiInspectorContent.text)
        content.borderType = .lineBorder
        content.heightAnchor.constraint(greaterThanOrEqualToConstant: 60).isActive = true

        let stack = NSStackView(views: [title, fetches, contentBar, content])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 14, bottom: 12, right: 14)
        for view in [title, contentBar, content] {
            view.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -28).isActive = true
        }
        stack.setHuggingPriority(.defaultLow, for: .vertical)
        let box = NSVisualEffectView()
        box.material = .windowBackground
        box.blendingMode = .withinWindow
        stack.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: box.topAnchor), stack.bottomAnchor.constraint(equalTo: box.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: box.leadingAnchor), stack.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            box.heightAnchor.constraint(greaterThanOrEqualToConstant: 170),
        ])
        return box
    }

    func splitView(_ splitView: NSSplitView, constrainMinCoordinate proposed: CGFloat, ofSubviewAt index: Int) -> CGFloat {
        max(proposed, 160)
    }

    func splitView(_ splitView: NSSplitView, constrainMaxCoordinate proposed: CGFloat, ofSubviewAt index: Int) -> CGFloat {
        min(proposed, splitView.bounds.height - 170)
    }

    func windowWillClose(_ notification: Notification) {
        Self.open.removeAll { $0 === self }
        if let inspection {
            pe_inspection_free(inspection)
            self.inspection = nil
        }
    }

    // ---- what it shows ----

    /// the inspection built off the main thread (reading and reading through a large message takes a while); none
    /// while the message is downloaded for it (MessageReady follows)
    private func build() {
        guard !building else { return }
        building = true
        let (handle, folder, uid) = (Handed(value: core.handle), folder, uid)
        inBackground({ Handed(value: pe_inspect(handle.value, folder, uid)) }) { [weak self] made in
            // closed meanwhile
            guard let self, Self.open.contains(where: { $0 === self }) else {
                pe_inspection_free(made.value)
                return
            }
            self.building = false
            guard let made = made.value else {
                self.showWaiting(self.failed ?? Text.readerDownloading.text)
                return
            }
            if let old = self.inspection {
                pe_inspection_free(old)
            }
            self.inspection = made
            // what came while it was built (its BODYSTRUCTURE) taken in at once
            _ = pe_inspection_refresh(self.core.handle, made)
            self.show(whole: true)
        }
    }

    /// what the inspection says, read again: all of it, or (`whole` false) all but the Source text, which is as it was
    private func show(whole: Bool) {
        guard let inspection else { return }
        waiting.isHidden = true
        split.isHidden = false
        tabs.isEnabled = true
        window.title = text(pe_inspection_title(inspection))
        let count = pe_inspection_part_count(inspection)
        nodes = (0..<count).map { PartNode($0) }
        roots = []
        for index in 0..<count {
            let parent = pe_inspection_part(inspection, index).pointee.parent
            if parent >= 0 && Int(parent) < count {
                nodes[Int(parent)].children.append(nodes[index])
            } else {
                roots.append(nodes[index])
            }
        }
        selected = min(selected, max(0, count - 1))
        outline.reloadData()
        outline.expandItem(nil, expandChildren: true)
        fillProblems()
        fillWire()
        if whole {
            fillSource()
        }
        selectRow(selected)
    }

    private func showWaiting(_ words: String) {
        waiting.stringValue = words
        waiting.isHidden = false
        split.isHidden = true
        tabs.isEnabled = false
    }

    private func onEvent(_ event: CoreEvent) {
        switch event.kind {
        case PE_EVENT_KIND_MESSAGE_READY, PE_EVENT_KIND_STRUCTURE_FETCHED:
            failed = nil
            guard let inspection else {
                build()
                return
            }
            // the server's BODYSTRUCTURE taken in, or all of it again from a copy downloaded again; nothing for a
            // MessageReady of the same copy (the message selected in the main window again)
            switch pe_inspection_refresh(core.handle, inspection) {
            case PE_REFRESHED_WIRE: show(whole: false)
            case PE_REFRESHED_WHOLE: show(whole: true)
            default: break
            }
        case PE_EVENT_KIND_MESSAGE_FAILED:
            if inspection == nil {
                failed = event.message.isEmpty ? Text.readerFailed.text : event.message
                showWaiting(failed ?? "")
            }
        default:
            break
        }
    }

    private func part(_ index: Int) -> PeInspectPart? {
        guard let inspection, index >= 0, index < pe_inspection_part_count(inspection) else { return nil }
        return pe_inspection_part(inspection, index).pointee
    }

    private func fillProblems() {
        guard let inspection else { return }
        problems.removeAllItems()
        let count = pe_inspection_problem_count(inspection)
        problems.addItem(withTitle: text(pe_inspection_problems_label(inspection)))
        problems.item(at: 0)?.image = PartLook.problemImage(pe_inspection_problems_level(inspection))
        for index in 0..<count {
            let problem = pe_inspection_problem(inspection, index).pointee
            let section = part(problem.part).map { text($0.section) } ?? ""
            let item = NSMenuItem(title: (section.isEmpty ? "" : section + "  ") + text(problem.text), action: nil, keyEquivalent: "")
            item.image = PartLook.problemImage(problem.level)
            item.tag = problem.part
            problems.menu?.addItem(item)
        }
        problems.isEnabled = count > 0
        copyStructure.isEnabled = pe_inspection_body_structure(inspection) != nil
    }

    /// Wire: the server's BODYSTRUCTURE in lines, or where its fetch is
    private func fillWire() {
        guard let inspection else { return }
        let view = wire.documentView as! NSTextView
        let count = pe_inspection_wire_count(inspection)
        wire.isHidden = count == 0
        wireState.isHidden = count > 0
        wireSpinner.isHidden = count > 0 || !pe_inspection_wire_fetching(inspection)
        if count == 0 {
            wireStarts = []
            wireParts = []
            wireState.stringValue = text(pe_inspection_wire_state(inspection))
            wireSpinner.startAnimation(nil)
            return
        }
        wireSpinner.stopAnimation(nil)
        let font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        let hintFont = NSFontManager.shared.convert(font, toHaveTrait: .italicFontMask)
        let built = NSMutableAttributedString()
        var labels: [String] = []
        var starts: [Int] = []
        var marks: [Int: NSImage] = [:]
        wireParts = []
        for index in 0..<count {
            let line = pe_inspection_wire_line(inspection, index).pointee
            starts.append(built.length)
            wireParts.append(Int(line.part))
            labels.append(text(line.label))
            if !text(line.label).isEmpty, let part = part(Int(line.part)), let mark = PartLook.problemImage(part.level) {
                marks[index] = mark
            }
            for run in 0..<line.run_count {
                let piece = line.runs[run]
                if piece.style == PE_RUN_STYLE_HINT && !hintsOn { continue }
                built.append(NSAttributedString(string: text(piece.text), attributes: [
                    .font: piece.style == PE_RUN_STYLE_HINT ? hintFont : font,
                    .foregroundColor: PartLook.runColor(piece.style),
                ]))
            }
            built.append(NSAttributedString(string: "\n", attributes: [.font: font]))
        }
        wireStarts = starts
        fillingWire = true
        view.textStorage?.setAttributedString(built)
        fillingWire = false
        wireRuler.set(starts: starts, labels: labels, marks: marks)
    }

    private func fillSource() {
        guard let inspection else { return }
        let view = source.documentView as! NSTextView
        let string = text(pe_inspection_source(inspection))
        view.textStorage?.setAttributedString(NSAttributedString(string: string, attributes: [
            .font: NSFont.monospacedSystemFont(ofSize: 12, weight: .regular),
            .foregroundColor: NSColor.labelColor,
        ]))
        // where each line starts (UTF-16, as the text view counts), and its number
        var starts = [0]
        for (at, unit) in string.utf16.enumerated() where unit == 0x0A {
            starts.append(at + 1)
        }
        sourceStarts = starts
        sourceRuler.set(starts: starts, labels: starts.indices.map { String($0 + 1) })
    }

    /// the UTF-16 range of lines `from` to `to` (not included) of a text view whose lines start at `starts`
    private func lineRange(_ starts: [Int], _ from: Int, _ to: Int, of view: NSScrollView) -> NSRange? {
        guard from < starts.count, from < to else { return nil }
        let start = starts[from]
        let end = to < starts.count ? starts[to] : ((view.documentView as? NSTextView)?.string.utf16.count ?? start)
        return NSRange(location: start, length: max(0, end - start))
    }

    // ---- the selection, one for every tab ----

    private func selectRow(_ index: Int) {
        selected = index
        if index < nodes.count {
            let row = outline.row(forItem: nodes[index])
            if row >= 0 && outline.selectedRow != row {
                outline.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
                outline.scrollRowToVisible(row)
            }
        }
        showSelected()
    }

    private func showSelected() {
        guard let inspection, let part = part(selected) else { return }
        let kind = part.kind
        let section = text(part.section)
        stripNumber.stringValue = section
        stripNumber.isHidden = section.isEmpty
        stripType.stringValue = text(part.content_type)
        stripType.textColor = PartLook.color(kind)
        stripDetails.stringValue = text(part.details)
        stripDetails.toolTip = text(part.details)
        fetchBody.title = text(part.fetch_body)
        fetchHeaders.title = text(part.fetch_headers)
        fetchCommand.title = text(part.fetch_command)
        showContent()

        // Headers: the part's
        headerWhose.stringValue = text(part.fetch_headers)
        headerType.stringValue = (section.isEmpty ? "" : section + "  ") + text(part.content_type)
        headerType.textColor = PartLook.color(kind)
        let lines = pe_inspection_headers(inspection, selected)
        defer { pe_lines_free(lines) }
        let font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        let bold = NSFont.monospacedSystemFont(ofSize: 12, weight: .semibold)
        let built = NSMutableAttributedString()
        var starts: [Int] = []
        var labels: [String] = []
        for index in 0..<pe_lines_count(lines) {
            let line = pe_lines_get(lines, index).pointee
            starts.append(built.length)
            labels.append(text(line.label))
            for run in 0..<line.run_count {
                let piece = line.runs[run]
                built.append(NSAttributedString(string: text(piece.text), attributes: [
                    .font: piece.style == PE_RUN_STYLE_NAME ? bold : font, .foregroundColor: NSColor.labelColor,
                ]))
            }
            built.append(NSAttributedString(string: "\n", attributes: [.font: font]))
        }
        (headers.documentView as? NSTextView)?.textStorage?.setAttributedString(built)
        headersRuler.set(starts: starts, labels: labels)

        // Source: the part's lines tinted, scrolled to
        if let view = source.documentView as? NSTextView, let layout = view.layoutManager {
            let whole = NSRange(location: 0, length: view.string.utf16.count)
            layout.removeTemporaryAttribute(.backgroundColor, forCharacterRange: whole)
            let tint = NSColor.selectedContentBackgroundColor.withAlphaComponent(0.22)
            let light = NSColor.selectedContentBackgroundColor.withAlphaComponent(0.08)
            if let head = lineRange(sourceStarts, part.header_line, part.body_line, of: source) {
                layout.addTemporaryAttribute(.backgroundColor, value: tint, forCharacterRange: head)
                if part.tint_body, let body = lineRange(sourceStarts, part.body_line, part.end_line, of: source) {
                    layout.addTemporaryAttribute(.backgroundColor, value: light, forCharacterRange: body)
                }
                view.scrollRangeToVisible(NSRange(location: head.location, length: 0))
            }
        }

        // Wire: the part's lines tinted
        if let view = wire.documentView as? NSTextView, let layout = view.layoutManager {
            let length = view.string.utf16.count
            layout.removeTemporaryAttribute(.backgroundColor, forCharacterRange: NSRange(location: 0, length: length))
            let tint = NSColor.selectedContentBackgroundColor.withAlphaComponent(0.16)
            if let range = lineRange(wireStarts, part.wire_first, part.wire_end, of: wire) {
                layout.addTemporaryAttribute(.backgroundColor, value: tint, forCharacterRange: range)
                view.scrollRangeToVisible(NSRange(location: range.location, length: 0))
            }
        }
    }

    private func showContent() {
        guard let inspection, let part = part(selected) else { return }
        // a multipart and an attached message are shown as they are: nothing to decode
        let decodable = part.kind != PE_PART_KIND_MULTIPART && part.kind != PE_PART_KIND_MESSAGE
        rawDecoded.isEnabled = decodable
        rawDecoded.selectedSegment = decodable && decoded ? 1 : 0
        var note: UnsafeMutablePointer<CChar>?
        let body = taken(pe_inspection_content(inspection, selected, decodable && decoded, &note)) ?? ""
        contentNote.stringValue = taken(note) ?? ""
        let view = content.documentView as! NSTextView
        view.textStorage?.setAttributedString(NSAttributedString(string: body, attributes: [
            .font: NSFont.monospacedSystemFont(ofSize: 11, weight: .regular), .foregroundColor: NSColor.labelColor,
        ]))
        view.scrollRangeToVisible(NSRange(location: 0, length: 0))
    }

    // ---- the outline ----

    func outlineView(_ outlineView: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        (item as? PartNode)?.children.count ?? roots.count
    }

    func outlineView(_ outlineView: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        (item as? PartNode)?.children[index] ?? roots[index]
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool {
        !((item as? PartNode)?.children.isEmpty ?? true)
    }

    func outlineView(_ outlineView: NSOutlineView, viewFor tableColumn: NSTableColumn?, item: Any) -> NSView? {
        guard let node = item as? PartNode, let part = part(node.index), let column = tableColumn?.identifier.rawValue else { return nil }
        let multipart = part.kind == PE_PART_KIND_MULTIPART
        let cell = PartCell()
        func label(_ string: String, color: NSColor = .labelColor, font: NSFont = .systemFont(ofSize: NSFont.systemFontSize),
                   align: NSTextAlignment = .left) -> NSTextField {
            let field = NSTextField(labelWithString: string)
            field.textColor = color
            field.font = font
            field.alignment = align
            field.lineBreakMode = .byTruncatingTail
            field.translatesAutoresizingMaskIntoConstraints = false
            field.setContentCompressionResistancePriority(.init(1), for: .horizontal)
            cell.colored.append((field, color))
            return field
        }
        var views: [NSView] = []
        switch column {
        case "number":
            let stack = NSStackView()
            stack.spacing = 4
            if let mark = PartLook.problemImage(part.level) {
                let image = NSImageView(image: mark)
                image.setContentHuggingPriority(.required, for: .horizontal)
                stack.addView(image, in: .leading)
            }
            let number = label(text(part.section), color: .tertiaryLabelColor,
                               font: .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular), align: .right)
            stack.addView(number, in: .trailing)
            views = [stack]
        case "type":
            let icon = NSImageView(image: NSImage(systemSymbolName: PartLook.symbol(part.kind), accessibilityDescription: nil) ?? NSImage())
            icon.contentTintColor = PartLook.color(part.kind)
            cell.tinted.append((icon, PartLook.color(part.kind)))
            icon.symbolConfiguration = .init(pointSize: 12, weight: .regular)
            icon.setContentHuggingPriority(.required, for: .horizontal)
            let type = label(text(part.content_type), color: multipart ? .labelColor : PartLook.color(part.kind),
                             font: .systemFont(ofSize: NSFont.systemFontSize, weight: .medium))
            let stack = NSStackView(views: [icon, type])
            stack.spacing = 6
            views = [stack]
        case "encoding":
            views = [label(text(part.encoding), color: .secondaryLabelColor)]
        case "size":
            if !multipart {
                let size = label(text(part.size), color: .secondaryLabelColor,
                                 font: .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular), align: .right)
                size.widthAnchor.constraint(equalToConstant: 68).isActive = true
                let bar = SizeBar()
                bar.fraction = CGFloat(part.size_fraction)
                bar.color = PartLook.color(part.kind)
                cell.bars.append((bar, PartLook.color(part.kind)))
                bar.widthAnchor.constraint(equalToConstant: 56).isActive = true
                bar.heightAnchor.constraint(equalToConstant: 5).isActive = true
                let stack = NSStackView(views: [size, bar])
                stack.spacing = 8
                stack.alignment = .centerY
                views = [stack]
            }
        default:
            let details = label(text(part.details), color: .secondaryLabelColor)
            details.toolTip = text(part.details)
            views = [details]
        }
        for view in views {
            view.translatesAutoresizingMaskIntoConstraints = false
            cell.addSubview(view)
            NSLayoutConstraint.activate([
                view.leadingAnchor.constraint(equalTo: cell.leadingAnchor),
                view.trailingAnchor.constraint(lessThanOrEqualTo: cell.trailingAnchor),
                view.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            ])
            if column == "number" {
                view.trailingAnchor.constraint(equalTo: cell.trailingAnchor).isActive = true
            }
        }
        cell.setAccessibilityLabel(text(part.spoken))
        return cell
    }

    func outlineViewSelectionDidChange(_ notification: Notification) {
        guard let node = outline.item(atRow: outline.selectedRow) as? PartNode, node.index != selected else { return }
        selected = node.index
        showSelected()
    }

    func outlineView(_ outlineView: NSOutlineView, rowViewForItem item: Any) -> NSTableRowView? {
        let row = NSTableRowView()
        row.setAccessibilityLabel((item as? PartNode).flatMap { part($0.index) }.map { text($0.spoken) })
        return row
    }

    // ---- Wire's clicks ----

    func textViewDidChangeSelection(_ notification: Notification) {
        guard !fillingWire, let view = notification.object as? NSTextView, view === wire.documentView else { return }
        let at = view.selectedRange().location
        guard let line = wireStarts.lastIndex(where: { $0 <= at }), line < wireParts.count else { return }
        let part = wireParts[line]
        if part >= 0 && part != selected {
            selectRow(part)
        }
    }

    // ---- the controls ----

    func choose(_ chosen: Tab) {
        tab = chosen
        tabs.selectedSegment = chosen.rawValue
        pages.show(chosen.rawValue)
        let first: NSView? = switch chosen {
        case .structure: wireMode ? wire.documentView : outline
        case .headers: headers.documentView
        case .source: source.documentView
        }
        window.makeFirstResponder(first)
    }

    @objc private func tabChosen() {
        choose(Tab(rawValue: tabs.selectedSegment) ?? .structure)
    }

    @objc private func modeChosen() {
        wireMode = modes.selectedSegment == 1
        modePages.show(modes.selectedSegment)
        hints.isHidden = !wireMode
        window.makeFirstResponder(wireMode ? wire.documentView : outline)
        showSelected()
    }

    /// Outline or Wire, as the test chooses them
    func showWire(_ on: Bool) {
        modes.selectedSegment = on ? 1 : 0
        modeChosen()
    }

    @objc private func hintsChanged() {
        hintsOn = hints.state == .on
        fillWire()
        showSelected()
    }

    @objc private func problemChosen() {
        guard let item = problems.selectedItem, problems.indexOfSelectedItem > 0 else { return }
        if wireMode {
            showWire(false)
        }
        selectRow(item.tag)
    }

    @objc private func copyStructureClicked() {
        guard let inspection, let text = pe_inspection_body_structure(inspection) else { return }
        Self.copyString(String(cString: text))
        flash(copyStructure)
    }

    @objc private func copyFetch(_ sender: NSButton) {
        Self.copyString(sender.title)
        flash(sender)
    }

    /// a copy button says Copied for a moment
    private func flash(_ button: NSButton) {
        let title = button.title
        let image = button.image
        button.image = NSImage(systemSymbolName: "checkmark", accessibilityDescription: Text.uiInspectorCopied.text)?
            .withSymbolConfiguration(.init(pointSize: 10, weight: .semibold))
        NSAccessibility.post(element: button, notification: .announcementRequested,
                             userInfo: [.announcement: Text.uiInspectorCopied.text])
        after(1.2) { [weak button] in
            button?.image = image
            button?.title = title
        }
    }

    @objc private func rawDecodedChosen() {
        decoded = rawDecoded.selectedSegment == 1
        showContent()
    }

    /// Raw or Decoded, as the test chooses them
    func showDecoded(_ on: Bool) {
        rawDecoded.selectedSegment = on ? 1 : 0
        rawDecodedChosen()
    }

    /// a part selected by its row, as the test selects one
    func select(section: String) -> Bool {
        guard let index = (0..<nodes.count).first(where: { part($0).map { text($0.section) } == section }) else { return false }
        selectRow(index)
        return true
    }

    @objc private func savePartClicked() {
        guard let inspection else { return }
        var length = 0
        var name: UnsafeMutablePointer<CChar>?
        let data = takenBytes(pe_inspection_part_file(inspection, selected, &length, &name), length)
        let suggested = taken(name) ?? "part"
        guard let data, let url = saveFilePanel(name: suggested, title: Text.uiInspectorSavePart.text) else { return }
        if !writeDownloaded(data, to: url) {
            inform(Text.uiNotSaved.text, style: .error, in: window)
        }
    }

    @objc private func saveMessage() {
        AppDelegate.shared.main?.mailbox.saveMessageAs(folder: folder, uid: uid)
    }

    // ---- for the test ----

    var partCount: Int { inspection.map { pe_inspection_part_count($0) } ?? 0 }
    var problemsLabel: String { inspection.map { text(pe_inspection_problems_label($0)) } ?? "" }
    var hasWire: Bool { inspection.map { pe_inspection_wire_count($0) > 0 } ?? false }
    var wireText: String { (wire.documentView as? NSTextView)?.string ?? "" }
    var headersText: String { (headers.documentView as? NSTextView)?.string ?? "" }
    var sourceText: String { (source.documentView as? NSTextView)?.string ?? "" }
    var contentText: String { (content.documentView as? NSTextView)?.string ?? "" }
    var selectedSection: String { part(selected).map { text($0.section) } ?? "" }
    var sourceTinted: Bool {
        guard let view = source.documentView as? NSTextView, let layout = view.layoutManager, let part = part(selected),
              let head = lineRange(sourceStarts, part.header_line, part.body_line, of: source), head.length > 0 else {
            return false
        }
        return layout.temporaryAttribute(.backgroundColor, atCharacterIndex: head.location, effectiveRange: nil) != nil
    }
}
