// The first download of a new account's folders over the message list: a thin, quiet bar with the core's words
// ("Downloading messages: 500 of 1,500") and a small progress bar, as Mail's activity shows a mailbox being fetched.
// It shows while the list has rows; an empty list says it in its middle instead (Mailbox.updateEmptyText).
import AppKit

final class DownloadBar: NSView {
    var heightConstraint: NSLayoutConstraint?
    private let label = NSTextField(labelWithString: "")
    private let progress = NSProgressIndicator()
    private let line = NSBox()

    init() {
        super.init(frame: .zero)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        label.lineBreakMode = .byTruncatingTail
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        label.setContentHuggingPriority(.defaultLow, for: .horizontal)
        progress.style = .bar
        progress.controlSize = .small
        progress.minValue = 0
        progress.maxValue = 1
        progress.isDisplayedWhenStopped = true
        progress.setAccessibilityIdentifier("list.download.progress")
        line.boxType = .separator
        let row = NSStackView(views: [label, progress])
        row.spacing = 10
        row.alignment = .centerY
        for view in [row, line] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),
            row.centerYAnchor.constraint(equalTo: centerYAnchor),
            progress.widthAnchor.constraint(equalToConstant: 120),
            line.leadingAnchor.constraint(equalTo: leadingAnchor),
            line.trailingAnchor.constraint(equalTo: trailingAnchor),
            line.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        clipsToBounds = true
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityIdentifier("list.download")
    }

    required init?(coder: NSCoder) { fatalError() }

    /// the bar's height when shown
    static let height: CGFloat = 24

    /// the words and progress of `download`; nil hides the bar
    func show(_ download: FirstDownload?) {
        isHidden = download == nil
        heightConstraint?.constant = download == nil ? 0 : DownloadBar.height
        guard let download else {
            progress.stopAnimation(nil)
            return
        }
        label.stringValue = download.text
        setAccessibilityLabel(download.text)
        // waiting for its turn: an empty bar, not a moving one
        let known = download.total > 0 || !download.running
        progress.isIndeterminate = !known
        if known {
            progress.stopAnimation(nil)
            progress.doubleValue = download.total > 0 ? Double(download.done) / Double(download.total) : 0
        } else {
            progress.startAnimation(nil)
        }
    }

    /// what it says, empty while hidden (the UI test)
    var text: String { isHidden ? "" : label.stringValue }

    /// how far its progress bar is, 0 to 1 (the UI test)
    var fraction: Double { progress.doubleValue }
}
