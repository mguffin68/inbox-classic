# Message Inspector and Message > Advanced

The plan the user reviewed: https://claude.ai/artifact/7mSMvp1K95u1gbpwVUVxWp. Decisions: no Developer menu and no
setting; an always present **Advanced** submenu of the Message menu (and of the message's right-click menu); one
**Message Inspector** window that replaces the Message Source window; Message Properties gets Outlook Express's
**General** tab back; an IMAP protocol log comes later.

## What the core gives (pe-core `inspect.rs`, C API `pe-ffi/src/inspect.rs`)

- `pe_inspect(core, folder, uid)` (Linux: `Core::inspect_message`): NULL while the source is not in the store. Then
  `pe_message_open` and wait for `MessageReady`, showing the catalog's `reader-downloading` meanwhile. Title, parts
  (tree order, `depth`, `parent`, `child_count`), problems, Source text, Wire lines, problems label.
- `pe_message_fetch_structure` (Linux: `Core::fetch_structure`) once the window opens: `StructureFetched`
  (`Event::StructureFetched { folder, uid }`) follows; build the inspection again then, keeping the selected row and
  the scroll. While Wire has no lines, it shows `pe_inspection_wire_state` in the middle of its area.
- `pe_inspection_headers(part)`: the Headers tab of the selected row (a line each, its gutter label the line number).
- `pe_inspection_content(part, decoded, &note)`: the inspector strip's Raw/Decoded text and the line under it.
- `pe_inspection_part_file(part)`: Save Part As (the save panel the app uses for attachments, the name given).
- `pe_message_body_structure`, `pe_message_location`, `pe_message_download_again`: the submenu's other commands.
- `pe_message_properties`: Properties' General tab, label and value rows.

Every string is made safe by the core. Nothing is rendered as HTML, no web view is used, no picture is decoded by the
app (a decoded picture shows as hex, Save Part As keeps it).

## The commands (core/commands.toml, menu message, submenu advanced, `one`)

| Command                 | Key                              | Does                                                                                   |
| ----------------------- | -------------------------------- | -------------------------------------------------------------------------------------- |
| `inspect_message`       | Mod+Alt+I (Ctrl+Alt+I, ⌥⌘I)      | opens the Inspector of the selected message on Structure                               |
| `copy_bodystructure`    |                                  | copies `pe_message_body_structure`; when NULL fetches it and copies at StructureFetched |
| `copy_message_location` |                                  | copies `pe_message_location` (an RFC 5092 IMAP URL)                                    |
| `download_again`        |                                  | `pe_message_download_again`; the reading pane shows the download as for any open      |

The submenu is labelled by `menu-advanced` ("A&dvanced"). It goes last in the Message menu, after a separator. The
message's right-click menu gets the same submenu right after View Source. View > Message Source (`view_source`,
Ctrl+U) opens the same Inspector on its Source tab. A Copy BODYSTRUCTURE that can not fetch beeps (no dialog).

## The window

One window a message: opening it again brings the open one to the front, on the tab asked for. Not modal, resizable,
about 960 by 680 at first, remembered as the platform remembers its windows. Title from `pe_inspection_title`.

- **Top bar.** The tabs Structure, Headers, Source (`ui-inspector-*`), as the platform does tabs in a window's top
  (Mac: a segmented control in the toolbar; Linux: an `AdwViewSwitcher` in the header bar; Windows: a tab control).
  Mod+1, Mod+2, Mod+3 switch them. On the Structure tab only: Outline and Wire (a smaller segmented control),
  Hints (a check or toggle, Wire only, remembered in the app's preferences, on at first), the problems button (its
  label `pe_inspection_problems_label`; a list of the problems, a row each with its part number and its level's
  mark; choosing one selects its part), Copy BODYSTRUCTURE (enabled once `pe_inspection_body_structure` is not NULL).
- **Outline.** A tree of the parts, all open at first, a row each: the gutter (section number, dimmed, right
  aligned, a warning or note mark before it for the row's `level`), the media type in its kind's colour with a small
  icon of the kind, the encoding, the size with a thin bar (`size_fraction`, the kind's colour), the details. A
  multipart shows no encoding, size or bar. Each row's accessible text is `spoken`.
- **Wire.** The lines of `pe_inspection_wire_line`, monospace, the gutter label before each, the runs in their
  styles (String, Number, Nil, Hint italic and dimmed, Punctuation dimmed); Hints off leaves out the Hint runs.
  Clicking a line selects its part.
- **Headers.** `pe_inspection_headers` of the selected row: monospace, field names bold, the line number in the
  gutter. Above it one line says whose headers they are: the row's `fetch_headers`.
- **Source.** `pe_inspection_source`, monospace, with line numbers in a gutter where the platform's text view makes
  that cheap. The selected row's header lines (`header_line` to `body_line`) have the selection tint, its body
  lines (`body_line` to `end_line`) a lighter tint, and the view scrolls to `header_line` when the selection
  changes. Find (Mod+F) as the platform's text view finds. Save As… (the message, as File > Save As does).
- **The strip under every tab.** The selected row: its number, its type in its colour, its details. Buttons that
  copy `fetch_body`, `fetch_headers` and `fetch_command`, monospace, each with a copy icon. Raw and Decoded (a
  segmented control, Decoded at first), a read-only monospace view of about 8 lines with `pe_inspection_content`,
  the note under it, and Save Part As…. A splitter between the tab's area and the strip.
- **Selection** is one for all tabs: Up and Down move between parts in Outline, Left and Right fold.

### Colours

One colour a kind, from the platform's own palette where it has the hue, readable on both themes (WCAG AA):
text blue, image purple, audio and video teal, application orange, message green, multipart and other grey. Never
the only signal: the type is written beside it.

## Message Properties

Tabs **General** and **Details** (`ui-properties-general`, `ui-properties-details`). General: the subject large at
the top, then the label and value rows of `pe_message_properties` in two columns. Details: the headers as today,
and a Message Source… button (`ui-properties-source-button`) that opens the Inspector on Source.

## UI tests and pictures

The scenario's newsletter (October newsletter: mixed > related > HTML and a PNG, and a PDF; the PNG's base64 is one
12,089 character line where a seed keeps it so; the HTML has no plain text alternative, a note on every platform). Steps and picture names, the same on every platform:

- `inspect-1-outline`: Inspect Message from Message > Advanced (the menu's picture `inspect-0-menu` with the
  submenu open, where the platform can show an open submenu), Outline with the PNG part selected, after
  StructureFetched; the test checks the parts' count and the problems its seed has (the HTML-only note on every platform, the long line where the seed keeps the PNG on one line).
- `inspect-2-wire`: Wire with Hints on; the test checks a line is labelled 1.2.
- `inspect-3-headers`: Headers of the PNG part; the test checks a line starts with `Content-Type:`.
- `inspect-4-source`: Source with the PNG part's lines tinted.
- `inspect-5-decoded`: the strip with the PDF part selected, Decoded.
- `inspect-6-dark`: Outline in the dark theme.
- `read-15-source`: View > Message Source opens the Inspector on Source (as before, the name kept).
- `read-7-properties`: Properties on its General tab; `read-7b-properties-details` on Details.

`scripts/feature-map.mjs` lists them; `scripts/ui-e2e/SCENARIO.md` says the steps.
