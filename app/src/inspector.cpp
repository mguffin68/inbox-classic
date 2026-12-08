// The Message Inspector (Message > Advanced > Inspect Message, View > Message Source): a message's parts as the core
// reads them (pe_inspect), the server's BODYSTRUCTURE as it sent it, the selected part's headers and the whole source,
// with a strip under them about the selected part (its FETCH names, its content raw or decoded, Save Part As). One
// window a message, not modal; docs/message-inspector-plan.md. Message Properties' General and Details tabs are here
// too. Every word and value comes from the core, made safe there; nothing here reads mail.
#include "app.h"

#include <commdlg.h>
#include <richedit.h>
#include <uxtheme.h>
#include <windowsx.h>

#include <algorithm>
#include <atomic>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <thread>
#include <utility>
#include <vector>

namespace {

const wchar_t* kInspectorClass = L"InboxClassicInspector";
const wchar_t* kHintsPreference = L"InspectorHints";
const wchar_t* kStripPreference = L"InspectorStrip";

// the controls of an inspector window, ids of its own
enum : int {
    IDC_I_TABS = 100,
    IDC_I_OUTLINE,
    IDC_I_WIRE_MODE,
    IDC_I_HINTS,
    IDC_I_PROBLEMS,
    IDC_I_COPY_STRUCTURE,
    IDC_I_LIST,
    IDC_I_WIRE,
    IDC_I_WHOSE,
    IDC_I_HEADERS,
    IDC_I_SOURCE,
    IDC_I_FIND,
    IDC_I_SAVE,
    IDC_I_STATE,
    IDC_I_TITLE,
    IDC_I_COPY_BODY,
    IDC_I_COPY_HEADERS,
    IDC_I_COPY_FETCH,
    IDC_I_RAW,
    IDC_I_DECODED,
    IDC_I_SAVE_PART,
    IDC_I_CONTENT,
    IDC_I_NOTE,
};

// a copy button says Copied for a moment (its timer's id is its own)
constexpr UINT kCopiedMilliseconds = 1200;
// an inspection built on a worker thread, handed to the window (lParam: the PeInspection, NULL while downloading)
constexpr UINT WM_INSPECTED = WM_APP + 1;
// the menu of the problems, items from this id on
constexpr UINT kProblemItem = 1000;

enum Column { COL_PART, COL_TYPE, COL_ENCODING, COL_SIZE, COL_DETAILS, COL_COUNT };

using Inspection = std::unique_ptr<PeInspection, core::Deleter<pe_inspection_free>>;
using Lines = std::unique_ptr<PeLines, core::Deleter<pe_lines_free>>;

struct Inspector {
    HWND hwnd = nullptr;
    PeCore* core = nullptr;
    int64_t folder = 0;
    uint64_t uid = 0;
    Inspection inspection;
    // waiting for the message to be downloaded (pe_inspect gave nothing yet), or for the inspection being built
    bool downloading = false;
    bool building = false;
    InspectorTab tab = InspectorTab::Structure;
    bool wire = false;
    bool hints = true;
    bool decoded = true;
    // the selected part (a row of pe_inspection_part), the parts folded in the outline, the rows the outline shows
    size_t selected = 0;
    std::vector<bool> folded;
    std::vector<size_t> rows;
    // Wire's lines' parts, line by line (a click selects its line's part), and the lines tinted now in Wire and in
    // Source (-1 for none)
    std::vector<int64_t> wireParts;
    std::pair<int, int> wireTint = {-1, -1};
    std::pair<int, int> sourceTint = {-1, -1};
    int stripHeight = 0;
    bool dragging = false;
    int dragFrom = 0;
    HWND tabs = nullptr, outline = nullptr, wireMode = nullptr, hintsBox = nullptr, problems = nullptr, copyStructure = nullptr;
    HWND list = nullptr, wireView = nullptr, whose = nullptr, headers = nullptr, source = nullptr, find = nullptr, save = nullptr;
    HWND state = nullptr, title = nullptr, raw = nullptr;
    // the strip's copy buttons: the part's body, its headers, its FETCH command (IDC_I_COPY_BODY on)
    HWND copies[3] = {};
    HWND decodedButton = nullptr, savePart = nullptr, content = nullptr, note = nullptr, tip = nullptr;
    HFONT mono = nullptr, bold = nullptr, icons = nullptr;
    HIMAGELIST rowHeight = nullptr;
    // the texts the list's cells hand out (LVN_GETDISPINFO)
    std::wstring cell;
    std::wstring copyLabels[3];
};

std::vector<Inspector*> g_inspectors;
// the inspections being built on worker threads: the core waits for them before it closes (DestroyInspectors)
std::atomic<int> g_building = 0;

// the open inspector `match` takes, nullptr for none
Inspector* FindInspector(const std::function<bool(const Inspector&)>& match) {
    auto found = std::find_if(g_inspectors.begin(), g_inspectors.end(), [&](const Inspector* state) { return match(*state); });
    return found == g_inspectors.end() ? nullptr : *found;
}

// the server's BODYSTRUCTURE the core gave (`text`, freed here) on the clipboard, or a beep when there is none
void CopyOrBeep(HWND owner, char* text) {
    core::String owned(text);
    if (!owned || !CopyText(owner, Text(owned.get()))) {
        MessageBeep(MB_OK);
    }
}

Inspector* StateOf(HWND hwnd) {
    return reinterpret_cast<Inspector*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
}

const PeInspectPart* Part(const Inspector& state, size_t index) {
    return state.inspection ? pe_inspection_part(state.inspection.get(), index) : nullptr;
}

size_t PartCount(const Inspector& state) {
    return state.inspection ? pe_inspection_part_count(state.inspection.get()) : 0;
}

look::Role KindRole(PePartKind kind) {
    switch (kind) {
    case PE_PART_KIND_TEXT:
        return look::Role::KindText;
    case PE_PART_KIND_IMAGE:
        return look::Role::KindImage;
    case PE_PART_KIND_AUDIO:
    case PE_PART_KIND_VIDEO:
        return look::Role::KindMedia;
    case PE_PART_KIND_APPLICATION:
        return look::Role::KindApplication;
    case PE_PART_KIND_MESSAGE:
        return look::Role::KindMessage;
    case PE_PART_KIND_MULTIPART:
    case PE_PART_KIND_OTHER:
        break;
    }
    return look::Role::KindMultipart;
}

// the icon of a kind, a glyph of Segoe Fluent Icons (Segoe MDL2 Assets has the same code points)
const wchar_t* KindIcon(PePartKind kind) {
    switch (kind) {
    case PE_PART_KIND_TEXT:
        return L"\uE8A5";  // Document
    case PE_PART_KIND_IMAGE:
        return L"\uEB9F";  // Photo
    case PE_PART_KIND_AUDIO:
        return L"\uE8D6";  // Audio
    case PE_PART_KIND_VIDEO:
        return L"\uE714";  // Video
    case PE_PART_KIND_APPLICATION:
        return L"\uE7C3";  // Page
    case PE_PART_KIND_MESSAGE:
        return L"\uE715";  // Mail
    case PE_PART_KIND_MULTIPART:
        return L"\uE8B7";  // Folder
    case PE_PART_KIND_OTHER:
        break;
    }
    return L"\uE7C3";
}

constexpr const wchar_t* kWarningIcon = L"\uE7BA";
constexpr const wchar_t* kNoteIcon = L"\uE946";
constexpr const wchar_t* kOpenIcon = L"\uE70D";
constexpr const wchar_t* kClosedIcon = L"\uE76C";
constexpr const wchar_t* kCopyIcon = L"\uE8C8";

HFONT IconFont(int height) {
    HFONT font = CreateFontW(-height, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                             CLEARTYPE_QUALITY, DEFAULT_PITCH, L"Segoe Fluent Icons");
    // Windows 10 has the same glyphs in Segoe MDL2 Assets
    wchar_t face[LF_FACESIZE] = L"";
    HDC dc = GetDC(nullptr);
    HGDIOBJ old = SelectObject(dc, font);
    GetTextFaceW(dc, LF_FACESIZE, face);
    SelectObject(dc, old);
    ReleaseDC(nullptr, dc);
    if (_wcsicmp(face, L"Segoe Fluent Icons") != 0) {
        DeleteObject(font);
        font = CreateFontW(-height, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                           CLEARTYPE_QUALITY, DEFAULT_PITCH, L"Segoe MDL2 Assets");
    }
    return font;
}

// WM_SETREDRAW off for a while, and on again only for a control that was shown: WM_SETREDRAW TRUE shows a hidden one
struct NoRedraw {
    HWND control;
    bool shown;
    explicit NoRedraw(HWND window) : control(window), shown((GetWindowLongPtrW(window, GWL_STYLE) & WS_VISIBLE) != 0) {
        if (shown) {
            SendMessageW(control, WM_SETREDRAW, FALSE, 0);
        }
    }
    ~NoRedraw() {
        if (shown) {
            SendMessageW(control, WM_SETREDRAW, TRUE, 0);
            InvalidateRect(control, nullptr, TRUE);
        }
    }
    NoRedraw(const NoRedraw&) = delete;
    NoRedraw& operator=(const NoRedraw&) = delete;
};

// ---- rich text ----

// the RTF of lines in runs of colours, bold and italic, in Consolas, built for EM_STREAMIN
struct Rtf {
    std::vector<COLORREF> colors;
    std::string body;

    int ColorIndex(COLORREF color) {
        auto at = std::find(colors.begin(), colors.end(), color);
        if (at == colors.end()) {
            colors.push_back(color);
            at = colors.end() - 1;
        }
        return static_cast<int>(at - colors.begin()) + 1;
    }

    void Run(const std::wstring& text, COLORREF color, bool bold = false, bool italic = false) {
        if (text.empty()) {
            return;
        }
        body += "{\\cf" + std::to_string(ColorIndex(color)) + (bold ? "\\b" : "") + (italic ? "\\i" : "") + " ";
        for (wchar_t c : text) {
            if (c == L'\\' || c == L'{' || c == L'}') {
                body += '\\';
                body += static_cast<char>(c);
            } else if (c == L'\t') {
                body += "\\tab ";
            } else if (c == L'\r' || c == L'\n') {
                // a line is one paragraph: breaks inside a run are not the core's
                body += ' ';
            } else if (c < 0x80) {
                body += static_cast<char>(c);
            } else {
                body += "\\u" + std::to_string(static_cast<int16_t>(c)) + "?";
            }
        }
        body += "}";
    }

    void Break() { body += "\\par\n"; }

    std::string Done() const {
        std::string out = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fmodern Consolas;}}{\\colortbl;";
        for (COLORREF color : colors) {
            out += "\\red" + std::to_string(GetRValue(color)) + "\\green" + std::to_string(GetGValue(color)) + "\\blue" +
                   std::to_string(GetBValue(color)) + ";";
        }
        out += "}\\f0\\fs20 " + body + "}";
        return out;
    }
};

DWORD CALLBACK StreamOut(DWORD_PTR cookie, LPBYTE buffer, LONG size, LONG* done) {
    auto* rest = reinterpret_cast<std::string_view*>(cookie);
    LONG take = static_cast<LONG>(std::min<size_t>(static_cast<size_t>(size), rest->size()));
    memcpy(buffer, rest->data(), static_cast<size_t>(take));
    rest->remove_prefix(static_cast<size_t>(take));
    *done = take;
    return 0;
}

void SetRtf(HWND edit, const Rtf& rtf) {
    std::string text = rtf.Done();
    std::string_view rest = text;
    EDITSTREAM stream = {reinterpret_cast<DWORD_PTR>(&rest), 0, StreamOut};
    LRESULT events = SendMessageW(edit, EM_SETEVENTMASK, 0, 0);
    SendMessageW(edit, EM_STREAMIN, SF_RTF, reinterpret_cast<LPARAM>(&stream));
    SendMessageW(edit, EM_SETEVENTMASK, 0, events);
}

// a read-only rich edit control for mail data: Consolas, no wrapping (lines as the message has them), the window's
// colours
HWND CreateCodeView(HWND parent, int id, HFONT font) {
    static HMODULE library = LoadLibraryW(L"Msftedit.dll");
    (void)library;
    HWND edit = CreateChild(parent, MSFTEDIT_CLASS, L"", WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | ES_MULTILINE | ES_READONLY |
                                                            ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_NOHIDESEL | ES_SAVESEL,
                            id, {}, 0);
    SendMessageW(edit, WM_SETFONT, reinterpret_cast<WPARAM>(font), FALSE);
    // no wrapping: a line of the message is a line here
    SendMessageW(edit, EM_SETTARGETDEVICE, 0, 1);
    SendMessageW(edit, EM_EXLIMITTEXT, 0, 64 * 1024 * 1024);
    // room between the text and its frame
    SendMessageW(edit, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, MAKELPARAM(Scale(6), Scale(6)));
    return edit;
}

void ColorCodeView(HWND edit) {
    SendMessageW(edit, EM_SETBKGNDCOLOR, 0, look::Color(look::Role::Window));
    CHARFORMAT2W format = {};
    format.cbSize = sizeof(format);
    format.dwMask = CFM_COLOR | CFM_FACE | CFM_SIZE;
    format.crTextColor = look::Color(look::Role::Text);
    wcscpy_s(format.szFaceName, L"Consolas");
    format.yHeight = 200;
    SendMessageW(edit, EM_SETCHARFORMAT, SCF_DEFAULT, reinterpret_cast<LPARAM>(&format));
    SetWindowTheme(edit, look::Dark() ? L"DarkMode_Explorer" : nullptr, nullptr);
}

// the character where `line` starts, the text's end past the last line
LONG LineStart(HWND edit, int line) {
    LRESULT at = SendMessageW(edit, EM_LINEINDEX, static_cast<WPARAM>(line), 0);
    return at < 0 ? static_cast<LONG>(GetWindowTextLengthW(edit)) : static_cast<LONG>(at);
}

// the background of lines `from` to `to` (not included) in `back`, or the window's again (no colour of its own)
void TintLines(HWND edit, int from, int to, std::optional<COLORREF> back) {
    if (from < 0 || to <= from) {
        return;
    }
    // done through the selection, which is put back, the view not scrolled and no selection change told
    LRESULT events = SendMessageW(edit, EM_SETEVENTMASK, 0, 0);
    POINT scroll = {};
    SendMessageW(edit, EM_GETSCROLLPOS, 0, reinterpret_cast<LPARAM>(&scroll));
    NoRedraw quiet(edit);
    CHARRANGE kept = {};
    SendMessageW(edit, EM_EXGETSEL, 0, reinterpret_cast<LPARAM>(&kept));
    CHARRANGE range = {LineStart(edit, from), LineStart(edit, to)};
    SendMessageW(edit, EM_EXSETSEL, 0, reinterpret_cast<LPARAM>(&range));
    CHARFORMAT2W format = {};
    format.cbSize = sizeof(format);
    format.dwMask = CFM_BACKCOLOR;
    if (back) {
        format.crBackColor = *back;
    } else {
        format.dwEffects = CFE_AUTOBACKCOLOR;
    }
    SendMessageW(edit, EM_SETCHARFORMAT, SCF_SELECTION, reinterpret_cast<LPARAM>(&format));
    SendMessageW(edit, EM_EXSETSEL, 0, reinterpret_cast<LPARAM>(&kept));
    SendMessageW(edit, EM_SETSCROLLPOS, 0, reinterpret_cast<LPARAM>(&scroll));
    SendMessageW(edit, EM_SETEVENTMASK, 0, events);
}

// `line` near the top of the view, a line of context above it
void ScrollToLine(HWND edit, int line) {
    int first = static_cast<int>(SendMessageW(edit, EM_GETFIRSTVISIBLELINE, 0, 0));
    SendMessageW(edit, EM_LINESCROLL, 0, std::max(line - 1, 0) - first);
}

COLORREF StyleColor(PeRunStyle style) {
    switch (style) {
    case PE_RUN_STYLE_STRING:
        return look::Color(look::Role::CodeString);
    case PE_RUN_STYLE_NUMBER:
        return look::Color(look::Role::CodeNumber);
    case PE_RUN_STYLE_NIL:
    case PE_RUN_STYLE_HINT:
    case PE_RUN_STYLE_PUNCTUATION:
        return look::Color(look::Role::GrayText);
    case PE_RUN_STYLE_PLAIN:
    case PE_RUN_STYLE_NAME:
        break;
    }
    return look::Color(look::Role::Text);
}

// lines of the core in `edit`: each with its gutter label padded before it (gray), its runs in their styles
void ShowLines(HWND edit, const std::vector<const PeLine*>& lines, bool hints, size_t gutter) {
    Rtf rtf;
    for (const PeLine* line : lines) {
        std::wstring label = Text(line->label);
        if (gutter) {
            label.resize(std::max(label.size(), gutter), L' ');
            rtf.Run(label + L"  ", look::Color(look::Role::GrayText));
        }
        for (size_t i = 0; i < line->run_count; ++i) {
            const PeRun& run = line->runs[i];
            if (run.style == PE_RUN_STYLE_HINT && !hints) {
                continue;
            }
            rtf.Run(Text(run.text), StyleColor(run.style), run.style == PE_RUN_STYLE_NAME, run.style == PE_RUN_STYLE_HINT);
        }
        rtf.Break();
    }
    SetRtf(edit, rtf);
}

// ---- building and showing ----

void Layout(Inspector& state);
void ShowSelection(Inspector& state, bool scroll);

// `each` for every part `index` is in, from its parent up
void ForParents(const Inspector& state, size_t index, const std::function<void(size_t)>& each) {
    for (int64_t parent = Part(state, index)->parent; parent >= 0; parent = Part(state, static_cast<size_t>(parent))->parent) {
        each(static_cast<size_t>(parent));
    }
}

// the rows the outline shows: every part whose parents are open
void BuildRows(Inspector& state) {
    state.rows.clear();
    size_t count = PartCount(state);
    state.folded.resize(count, false);
    for (size_t i = 0; i < count; ++i) {
        bool shown = true;
        ForParents(state, i, [&](size_t parent) { shown = shown && !state.folded[parent]; });
        if (shown) {
            state.rows.push_back(i);
        }
    }
    ListView_SetItemCountEx(state.list, static_cast<int>(state.rows.size()), LVSICF_NOSCROLL);
    std::vector<std::wstring> spoken;
    for (size_t row : state.rows) {
        spoken.push_back(Text(Part(state, row)->spoken));
    }
    SetItemDescriptions(state.list, spoken);
    InvalidateRect(state.list, nullptr, FALSE);
}

void ShowWire(Inspector& state) {
    std::vector<const PeLine*> lines;
    size_t count = state.inspection ? pe_inspection_wire_count(state.inspection.get()) : 0;
    size_t gutter = 0;
    state.wireParts.clear();
    for (size_t i = 0; i < count; ++i) {
        const PeLine* line = pe_inspection_wire_line(state.inspection.get(), i);
        lines.push_back(line);
        state.wireParts.push_back(line->part);
        gutter = std::max(gutter, Text(line->label).size());
    }
    NoRedraw quiet(state.wireView);
    ShowLines(state.wireView, lines, state.hints, std::max<size_t>(gutter, 3));
    state.wireTint = {-1, -1};
}

void ShowHeaders(Inspector& state) {
    const PeInspectPart* part = Part(state, state.selected);
    SetWindowTextW(state.whose, part ? Text(part->fetch_headers).c_str() : L"");
    Lines lines(state.inspection ? pe_inspection_headers(state.inspection.get(), state.selected) : nullptr);
    std::vector<const PeLine*> shown;
    for (size_t i = 0, count = pe_lines_count(lines.get()); i < count; ++i) {
        shown.push_back(pe_lines_get(lines.get(), i));
    }
    NoRedraw quiet(state.headers);
    // the line numbers of the source in the gutter
    size_t gutter = shown.empty() ? 0 : Text(shown.back()->label).size();
    ShowLines(state.headers, shown, true, gutter);
}

void ShowContent(Inspector& state) {
    char* note = nullptr;
    core::String text(state.inspection ? pe_inspection_content(state.inspection.get(), state.selected, state.decoded, &note) : nullptr);
    core::String noteText(note);
    SetWindowTextW(state.content, Text(text.get()).c_str());
    SetWindowTextW(state.note, Text(noteText.get()).c_str());
    InvalidateRect(state.raw, nullptr, FALSE);
    InvalidateRect(state.decodedButton, nullptr, FALSE);
}

// the strip's copy buttons: the FETCH names of the selected part
void ShowStrip(Inspector& state) {
    const PeInspectPart* part = Part(state, state.selected);
    state.copyLabels[0] = part ? Text(part->fetch_body) : L"";
    state.copyLabels[1] = part ? Text(part->fetch_headers) : L"";
    state.copyLabels[2] = part ? Text(part->fetch_command) : L"";
    for (int i = 0; i < 3; ++i) {
        KillTimer(state.hwnd, IDC_I_COPY_BODY + i);
        SetWindowTextW(state.copies[i], state.copyLabels[i].c_str());
    }
    InvalidateRect(state.title, nullptr, TRUE);
    ShowContent(state);
    Layout(state);
}

// the state's words in the middle of the area (downloading, fetching the BODYSTRUCTURE), or nothing
std::wstring StateWords(const Inspector& state) {
    if (state.downloading) {
        return core::T(PE_TEXT_READER_DOWNLOADING);
    }
    if (state.tab == InspectorTab::Structure && state.wire && state.inspection &&
        pe_inspection_wire_count(state.inspection.get()) == 0) {
        return Text(pe_inspection_wire_state(state.inspection.get()));
    }
    return L"";
}

void ShowTab(Inspector& state) {
    bool ready = state.inspection != nullptr;
    bool structure = state.tab == InspectorTab::Structure, headers = state.tab == InspectorTab::Headers,
         source = state.tab == InspectorTab::Source;
    std::wstring words = StateWords(state);
    auto show = [](HWND control, bool on) { ShowWindow(control, on ? SW_SHOWNA : SW_HIDE); };
    show(state.outline, structure && ready);
    show(state.wireMode, structure && ready);
    show(state.hintsBox, structure && ready && state.wire);
    show(state.problems, structure && ready);
    show(state.copyStructure, structure && ready);
    show(state.list, structure && ready && !state.wire);
    show(state.wireView, structure && ready && state.wire && words.empty());
    show(state.whose, headers && ready);
    show(state.headers, headers && ready);
    show(state.find, source && ready);
    show(state.save, source && ready);
    show(state.source, source && ready);
    SetWindowTextW(state.state, words.c_str());
    show(state.state, !words.empty());
    for (HWND strip : {state.title, state.copies[0], state.copies[1], state.copies[2], state.raw, state.decodedButton, state.savePart,
                       state.content, state.note}) {
        show(strip, ready);
    }
    InvalidateRect(state.outline, nullptr, FALSE);
    InvalidateRect(state.wireMode, nullptr, FALSE);
    Layout(state);
    InvalidateRect(state.hwnd, nullptr, TRUE);
}

// the inspection built on a worker thread (reading and parsing a large message takes a while), posted back as
// WM_INSPECTED; nothing new while one is under way
void Build(Inspector& state) {
    if (state.building) {
        return;
    }
    state.building = true;
    ++g_building;
    std::thread([core = state.core, folder = state.folder, uid = state.uid, window = state.hwnd] {
        PeInspection* found = pe_inspect(core, folder, uid);
        if (!PostMessageW(window, WM_INSPECTED, 0, reinterpret_cast<LPARAM>(found))) {
            pe_inspection_free(found);
        }
        --g_building;
    }).detach();
}

// what the inspection says shown again, the selected part and the scroll kept; with `whole` the source too (a new
// inspection, or one whose copy was downloaded again), not when only the server's BODYSTRUCTURE came
void ShowInspection(Inspector& state, bool whole) {
    PeInspection* found = state.inspection.get();
    int wireTop = static_cast<int>(SendMessageW(state.wireView, EM_GETFIRSTVISIBLELINE, 0, 0));
    int sourceTop = static_cast<int>(SendMessageW(state.source, EM_GETFIRSTVISIBLELINE, 0, 0));
    SetWindowTextW(state.hwnd, Text(pe_inspection_title(found)).c_str());
    size_t count = pe_inspection_part_count(found);
    bool first = state.folded.empty();
    if (state.selected >= count) {
        state.selected = 0;
    }
    if (whole) {
        state.folded.assign(count, false);
        NoRedraw quiet(state.source);
        SETTEXTEX set = {ST_DEFAULT, 1200};
        SendMessageW(state.source, EM_SETTEXTEX, reinterpret_cast<WPARAM>(&set),
                     reinterpret_cast<LPARAM>(Text(pe_inspection_source(found)).c_str()));
        state.sourceTint = {-1, -1};
    }
    SetWindowTextW(state.problems, Text(pe_inspection_problems_label(found)).c_str());
    EnableWindow(state.problems, pe_inspection_problem_count(found) > 0);
    EnableWindow(state.copyStructure, pe_inspection_body_structure(found) != nullptr);
    BuildRows(state);
    ShowWire(state);
    if (!first) {
        SendMessageW(state.wireView, EM_LINESCROLL, 0, wireTop);
        ScrollToLine(state.source, sourceTop + 1);
    }
    ShowSelection(state, first);
    ShowTab(state);
}

// WM_INSPECTED: the inspection built, or NULL while the message is downloaded (MessageReady builds it again)
void Inspected(Inspector& state, PeInspection* found) {
    state.building = false;
    if (!found) {
        state.downloading = true;
        SetWindowTextW(state.hwnd, core::T(PE_TEXT_INSPECT_TITLE_UNTITLED).c_str());
        ShowTab(state);
        return;
    }
    state.downloading = false;
    state.inspection.reset(found);
    ShowInspection(state, true);
}

// the row of the outline that shows part `index`, -1 when it is folded away
int RowOf(const Inspector& state, size_t index) {
    auto at = std::find(state.rows.begin(), state.rows.end(), index);
    return at == state.rows.end() ? -1 : static_cast<int>(at - state.rows.begin());
}

// the part selected shown everywhere: the outline's row, Wire's and the source's lines tinted, the headers, the strip
void ShowSelection(Inspector& state, bool scroll) {
    const PeInspectPart* part = Part(state, state.selected);
    if (!part) {
        return;
    }
    // its parents open, so its row is there
    bool opened = false;
    ForParents(state, state.selected, [&](size_t parent) {
        opened = opened || state.folded[parent];
        state.folded[parent] = false;
    });
    if (opened) {
        BuildRows(state);
    }
    if (int row = RowOf(state, state.selected); row >= 0) {
        ListView_SetItemState(state.list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_SetItemState(state.list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_EnsureVisible(state.list, row, FALSE);
    }
    COLORREF strong = look::Color(look::Role::Selected);
    COLORREF light = look::Mix(strong, look::Color(look::Role::Window), 140);
    // Wire: the part's lines (a multipart's opening to its closing), as the core gives them
    TintLines(state.wireView, state.wireTint.first, state.wireTint.second, std::nullopt);
    state.wireTint = {-1, -1};
    if (part->wire_end > part->wire_first) {
        state.wireTint = {static_cast<int>(part->wire_first), static_cast<int>(part->wire_end)};
    }
    TintLines(state.wireView, state.wireTint.first, state.wireTint.second, strong);
    if (scroll && state.wireTint.first >= 0) {
        ScrollToLine(state.wireView, state.wireTint.first);
    }
    // the source: its headers in the selection's tint, its body lighter
    TintLines(state.source, state.sourceTint.first, state.sourceTint.second, std::nullopt);
    int head = static_cast<int>(part->header_line), body = static_cast<int>(part->body_line), end = static_cast<int>(part->end_line);
    TintLines(state.source, head, body, strong);
    // not the whole message's body, which is all of the rest
    if (part->tint_body) {
        TintLines(state.source, body, end, light);
    }
    state.sourceTint = {head, part->tint_body ? end : body};
    if (scroll) {
        ScrollToLine(state.source, head);
    }
    ShowHeaders(state);
    ShowStrip(state);
}

void Select(Inspector& state, size_t index, bool scroll = true) {
    if (index >= PartCount(state)) {
        return;
    }
    state.selected = index;
    ShowSelection(state, scroll);
}

// ---- layout ----

int StripLeast() {
    return Scale(150);
}

void Layout(Inspector& state) {
    RECT client;
    GetClientRect(state.hwnd, &client);
    int pad = Scale(10), gap = Scale(6), bar = Scale(30), splitter = Scale(8);
    int width = client.right, height = client.bottom;
    int strip = std::clamp(state.stripHeight, StripLeast(), std::max(StripLeast(), height - Scale(220)));
    int tabsBottom = height - pad - strip - splitter;
    RECT tabs = {pad, pad, width - pad, tabsBottom};
    MoveWindow(state.tabs, tabs.left, tabs.top, tabs.right - tabs.left, tabs.bottom - tabs.top, TRUE);
    RECT display = tabs;
    TabCtrl_AdjustRect(state.tabs, FALSE, &display);
    InflateRect(&display, -Scale(8), -Scale(8));
    // the bar over the tab's content
    int y = display.top, x = display.left, right = display.right;
    auto place = [](HWND control, int left, int top, int w, int h) { MoveWindow(control, left, top, w, h, TRUE); };
    std::wstring outlineWords = core::T(PE_TEXT_UI_INSPECTOR_OUTLINE), wireWords = core::T(PE_TEXT_UI_INSPECTOR_WIRE);
    int segment = ButtonWidth({outlineWords, wireWords}, 72);
    place(state.outline, x, y, segment, bar);
    place(state.wireMode, x + segment, y, segment, bar);
    int hintsWidth = TextWidth(state.hintsBox, nullptr) + Scale(28);
    place(state.hintsBox, x + 2 * segment + Scale(14), y + (bar - Scale(20)) / 2, hintsWidth, Scale(20));
    int copyWidth = ButtonWidth({GetWindowString(state.copyStructure)});
    place(state.copyStructure, right - copyWidth, y, copyWidth, bar);
    int problemsWidth = ButtonWidth({GetWindowString(state.problems)}) + Scale(24);
    place(state.problems, right - copyWidth - Scale(8) - problemsWidth, y, problemsWidth, bar);
    place(state.whose, x, y + Scale(6), right - x, Scale(20));
    int saveWidth = ButtonWidth({GetWindowString(state.save)});
    place(state.save, right - saveWidth, y, saveWidth, bar);
    place(state.find, x, y + Scale(2), std::min(Scale(280), right - x - saveWidth - Scale(8)), bar - Scale(4));
    // the tab's content under the bar
    RECT area = {x, y + bar + gap, right, display.bottom};
    for (HWND content : {state.list, state.wireView, state.headers, state.source}) {
        place(content, area.left, area.top, area.right - area.left, area.bottom - area.top);
    }
    // the details take what the other columns leave, so the outline needs no scroll bar sideways
    RECT listClient;
    GetClientRect(state.list, &listClient);
    int others = 0;
    for (int column = 0; column < COL_DETAILS; ++column) {
        others += ListView_GetColumnWidth(state.list, column);
    }
    ListView_SetColumnWidth(state.list, COL_DETAILS, std::max(Scale(160), static_cast<int>(listClient.right) - others));
    place(state.state, area.left, area.top + (area.bottom - area.top) / 2 - Scale(12), area.right - area.left, Scale(24));
    // the strip: the part's line, its copy buttons with Raw, Decoded and Save Part As, its content, the note
    int top = tabsBottom + splitter;
    int line = Scale(22);
    place(state.title, pad, top, width - 2 * pad, line);
    top += line + Scale(4);
    int left = pad;
    const HWND* copies = state.copies;
    HDC dc = GetDC(state.hwnd);
    for (int i = 0; i < 3; ++i) {
        std::wstring words = GetWindowString(copies[i]);
        int w = Measure(dc, state.mono, words, 0, DT_NOPREFIX).cx + Scale(42);
        place(copies[i], left, top, w, bar);
        left += w + Scale(6);
    }
    ReleaseDC(state.hwnd, dc);
    int partWidth = ButtonWidth({GetWindowString(state.savePart)});
    place(state.savePart, width - pad - partWidth, top, partWidth, bar);
    std::wstring rawWords = core::T(PE_TEXT_UI_INSPECTOR_RAW), decodedWords = core::T(PE_TEXT_UI_INSPECTOR_DECODED);
    int rawWidth = ButtonWidth({rawWords, decodedWords}, 72);
    int segmentsLeft = width - pad - partWidth - Scale(12) - 2 * rawWidth;
    place(state.raw, segmentsLeft, top, rawWidth, bar);
    place(state.decodedButton, segmentsLeft + rawWidth, top, rawWidth, bar);
    top += bar + Scale(6);
    int noteHeight = Scale(20);
    place(state.content, pad, top, width - 2 * pad, std::max(height - pad - noteHeight - Scale(4) - top, Scale(40)));
    place(state.note, pad, height - pad - noteHeight, width - 2 * pad, noteHeight);
}

// where the splitter between the tabs and the strip is, in client coordinates
RECT SplitterRect(const Inspector& state) {
    RECT tabs;
    GetWindowRect(state.tabs, &tabs);
    MapWindowPoints(nullptr, state.hwnd, reinterpret_cast<POINT*>(&tabs), 2);
    RECT client;
    GetClientRect(state.hwnd, &client);
    return {client.left, tabs.bottom, client.right, tabs.bottom + Scale(8)};
}

// ---- drawing ----

void DrawIcon(HDC dc, HFONT font, const wchar_t* glyph, RECT box, COLORREF color) {
    HGDIOBJ old = SelectObject(dc, font);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, glyph, -1, &box, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old);
}

void DrawWords(HDC dc, HFONT font, const std::wstring& words, RECT box, COLORREF color, UINT align = DT_LEFT) {
    HGDIOBJ old = SelectObject(dc, font);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, words.c_str(), static_cast<int>(words.size()), &box,
              align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}

// the outline's cells, each drawn here on the row's band: the part number (and its mark), the type with its fold
// arrow and its kind's icon in the kind's colour, the encoding, the size with its bar, the details
void DrawCell(Inspector& state, HDC dc, int row, int column) {
    if (row < 0 || static_cast<size_t>(row) >= state.rows.size()) {
        return;
    }
    size_t index = state.rows[static_cast<size_t>(row)];
    const PeInspectPart* part = Part(state, index);
    RECT cell = {};
    ListView_GetSubItemRect(state.list, row, column, LVIR_BOUNDS, &cell);
    if (column == 0) {
        // the first column's bounds are the whole row's
        cell.right = cell.left + ListView_GetColumnWidth(state.list, 0);
    }
    bool selected = index == state.selected;
    bool focused = GetFocus() == state.list;
    look::Role back = selected ? (focused ? look::Role::Selected : look::Role::SelectedIdle) : look::Role::Window;
    FillRect(dc, &cell, look::Brush(back));
    COLORREF ink = look::Color(selected ? (focused ? look::Role::SelectedText : look::Role::SelectedIdleText) : look::Role::Text);
    COLORREF gray = look::Color(look::Role::GrayText);
    COLORREF kind = look::Color(KindRole(part->kind));
    HFONT font = UiFont();
    RECT box = cell;
    box.left += Scale(8);
    box.right -= Scale(8);
    bool multipart = part->kind == PE_PART_KIND_MULTIPART;
    switch (column) {
    case COL_PART: {
        // the mark of its problems, then its number, both under the column's heading
        RECT mark = {box.left - Scale(2), box.top, box.left + Scale(14), box.bottom};
        if (part->level != PE_PROBLEM_LEVEL_NONE) {
            bool warning = part->level == PE_PROBLEM_LEVEL_WARNING;
            DrawIcon(dc, state.icons, warning ? kWarningIcon : kNoteIcon, mark,
                     look::Color(warning ? look::Role::WarningFrame : look::Role::GrayText));
        }
        box.left = mark.right + Scale(4);
        DrawWords(dc, font, Text(part->section), box, gray);
        break;
    }
    case COL_TYPE: {
        box.left += static_cast<int>(part->depth) * Scale(16);
        RECT arrow = {box.left, box.top, box.left + Scale(16), box.bottom};
        if (part->child_count > 0) {
            DrawIcon(dc, state.icons, state.folded[index] ? kClosedIcon : kOpenIcon, arrow, gray);
        }
        RECT icon = {arrow.right + Scale(2), box.top, arrow.right + Scale(20), box.bottom};
        DrawIcon(dc, state.icons, KindIcon(part->kind), icon, kind);
        box.left = icon.right + Scale(6);
        DrawWords(dc, multipart ? font : state.bold, Text(part->content_type), box, kind);
        break;
    }
    case COL_ENCODING:
        DrawWords(dc, font, Text(part->encoding), box, ink);
        break;
    case COL_SIZE: {
        if (multipart) {
            break;
        }
        int barWidth = Scale(44);
        RECT words = box;
        words.right -= barWidth + Scale(8);
        DrawWords(dc, font, Text(part->size), words, ink, DT_RIGHT);
        RECT track = {box.right - barWidth, (box.top + box.bottom) / 2 - Scale(2), box.right, (box.top + box.bottom) / 2 + Scale(2)};
        SetDCBrushColor(dc, look::Mix(look::Color(look::Role::Line), look::Color(back), 40));
        FillRect(dc, &track, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        int filled = static_cast<int>(std::lround(part->size_fraction * barWidth));
        if (part->size_fraction > 0 && filled < Scale(2)) {
            filled = Scale(2);
        }
        RECT fill = {track.left, track.top, track.left + filled, track.bottom};
        SetDCBrushColor(dc, kind);
        FillRect(dc, &fill, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        break;
    }
    case COL_DETAILS:
        DrawWords(dc, font, Text(part->details), box, ink);
        break;
    }
}

// the strip's line about the selected part: its number, its type in its colour, its details
void DrawTitle(const Inspector& state, const DRAWITEMSTRUCT& item) {
    FillRect(item.hDC, &item.rcItem, look::Brush(look::Role::Face));
    const PeInspectPart* part = Part(state, state.selected);
    if (!part) {
        return;
    }
    RECT box = item.rcItem;
    auto draw = [&](HFONT font, const std::wstring& words, COLORREF color) {
        if (words.empty()) {
            return;
        }
        RECT measured = box;
        HGDIOBJ old = SelectObject(item.hDC, font);
        DrawTextW(item.hDC, words.c_str(), static_cast<int>(words.size()), &measured, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(item.hDC, old);
        DrawWords(item.hDC, font, words, box, color);
        box.left = std::min(box.right, measured.right + Scale(10));
    };
    draw(state.bold, Text(part->section), look::Color(look::Role::FaceText));
    draw(state.bold, Text(part->content_type), look::Color(KindRole(part->kind)));
    draw(UiFont(), Text(part->details), look::Color(look::Role::GrayText));
}

// a half of a segmented control (Outline and Wire, Raw and Decoded): the pair one themed button with a line between,
// the one chosen tinted, its words semibold, a short accent bar under them
void DrawSegment(const Inspector& state, const DRAWITEMSTRUCT& item, HWND partner, bool chosen) {
    look::PushButtonFace(item, false, partner);
    RECT face = item.rcItem;
    if (chosen) {
        RECT tint = face;
        InflateRect(&tint, -Scale(3), -Scale(3));
        SetDCBrushColor(item.hDC, look::Color(look::Role::Selected));
        FillRect(item.hDC, &tint, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        int bar = Scale(16);
        RECT accent = {(face.left + face.right - bar) / 2, face.bottom - Scale(6), (face.left + face.right + bar) / 2, face.bottom - Scale(4)};
        SetDCBrushColor(item.hDC, look::Color(look::Role::Accent));
        FillRect(item.hDC, &accent, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    }
    bool disabled = (item.itemState & ODS_DISABLED) != 0;
    DrawWords(item.hDC, chosen ? state.bold : UiFont(), GetWindowString(item.hwndItem), face,
              look::Color(disabled ? look::Role::GrayText : look::Role::FaceText), DT_CENTER);
    if ((item.itemState & ODS_FOCUS) && !(item.itemState & ODS_NOFOCUSRECT)) {
        RECT focus = face;
        InflateRect(&focus, -Scale(3), -Scale(3));
        DrawFocusRect(item.hDC, &focus);
    }
}

// a push button with a glyph before its words: the problems (a warning sign) and the copy buttons (monospace words)
void DrawIconButton(const Inspector& state, const DRAWITEMSTRUCT& item, const wchar_t* glyph, COLORREF glyphColor, HFONT font) {
    look::PushButtonFace(item, (item.itemState & ODS_SELECTED) != 0);
    bool disabled = (item.itemState & ODS_DISABLED) != 0;
    RECT face = item.rcItem;
    std::wstring words = GetWindowString(item.hwndItem);
    HGDIOBJ old = SelectObject(item.hDC, font);
    SIZE size = {};
    GetTextExtentPoint32W(item.hDC, words.c_str(), static_cast<int>(words.size()), &size);
    SelectObject(item.hDC, old);
    int iconWidth = glyph ? Scale(16) + Scale(6) : 0;
    int left = static_cast<int>(face.left) + std::max(Scale(10), static_cast<int>(face.right - face.left - size.cx - iconWidth) / 2);
    if (glyph) {
        RECT icon = {left, face.top, left + Scale(16), face.bottom};
        DrawIcon(item.hDC, state.icons, glyph, icon, disabled ? look::Color(look::Role::GrayText) : glyphColor);
    }
    RECT box = {left + iconWidth, face.top, face.right - Scale(6), face.bottom};
    DrawWords(item.hDC, font, words, box, look::Color(disabled ? look::Role::GrayText : look::Role::FaceText));
    if ((item.itemState & ODS_FOCUS) && !(item.itemState & ODS_NOFOCUSRECT)) {
        RECT focus = face;
        InflateRect(&focus, -Scale(3), -Scale(3));
        DrawFocusRect(item.hDC, &focus);
    }
}

bool OnDrawItem(Inspector& state, const DRAWITEMSTRUCT& item) {
    switch (item.CtlID) {
    case IDC_I_TITLE:
        DrawTitle(state, item);
        return true;
    case IDC_I_OUTLINE:
        DrawSegment(state, item, state.wireMode, !state.wire);
        return true;
    case IDC_I_WIRE_MODE:
        DrawSegment(state, item, state.outline, state.wire);
        return true;
    case IDC_I_RAW:
        DrawSegment(state, item, state.decodedButton, !state.decoded);
        return true;
    case IDC_I_DECODED:
        DrawSegment(state, item, state.raw, state.decoded);
        return true;
    case IDC_I_PROBLEMS: {
        // the sign of the worst of them: a warning, or a note's
        PeProblemLevel worst = pe_inspection_problems_level(state.inspection.get());
        bool warning = worst == PE_PROBLEM_LEVEL_WARNING;
        DrawIconButton(state, item, worst == PE_PROBLEM_LEVEL_NONE ? nullptr : warning ? kWarningIcon : kNoteIcon,
                       look::Color(warning ? look::Role::WarningFrame : look::Role::GrayText), UiFont());
        return true;
    }
    case IDC_I_COPY_BODY:
    case IDC_I_COPY_HEADERS:
    case IDC_I_COPY_FETCH:
        DrawIconButton(state, item, kCopyIcon, look::Color(look::Role::GrayText), state.mono);
        return true;
    }
    return false;
}

// ---- actions ----

void Fold(Inspector& state, size_t index, bool fold) {
    const PeInspectPart* part = Part(state, index);
    if (!part || part->child_count == 0 || state.folded[index] == fold) {
        return;
    }
    state.folded[index] = fold;
    BuildRows(state);
    if (int row = RowOf(state, state.selected); row < 0) {
        // the selected part folded away: its folded parent is selected
        Select(state, index, false);
    } else {
        ListView_SetItemState(state.list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    }
}

void ProblemsMenu(Inspector& state) {
    if (!state.inspection) {
        return;
    }
    HMENU menu = CreatePopupMenu();
    size_t count = pe_inspection_problem_count(state.inspection.get());
    for (size_t i = 0; i < count; ++i) {
        const PeProblem* problem = pe_inspection_problem(state.inspection.get(), i);
        const PeInspectPart* part = Part(state, problem->part);
        std::wstring words = Text(problem->text);
        std::replace(words.begin(), words.end(), L'&', L'+');
        std::wstring section = part ? Text(part->section) : L"";
        AppendMenuW(menu, MF_STRING, kProblemItem + i, (section.empty() ? words : words + L"\t" + section).c_str());
    }
    RECT button;
    GetWindowRect(state.problems, &button);
    UINT chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_TOPALIGN, button.right, button.bottom, 0, state.hwnd, nullptr);
    DestroyMenu(menu);
    // the inspection may have been refreshed while the menu was open: its problems are read again
    const PeProblem* problem = chosen >= kProblemItem && state.inspection
                                   ? pe_inspection_problem(state.inspection.get(), chosen - kProblemItem)
                                   : nullptr;
    if (problem) {
        Select(state, problem->part);
        SetFocus(state.wire ? state.wireView : state.list);
    }
}

void SwitchTab(Inspector& state, InspectorTab tab) {
    state.tab = tab;
    TabCtrl_SetCurSel(state.tabs, static_cast<int>(tab));
    ShowTab(state);
    if (state.inspection) {
        HWND focus = tab == InspectorTab::Source ? state.source : tab == InspectorTab::Headers ? state.headers : state.wire ? state.wireView : state.list;
        SetFocus(focus);
    }
}

void SetWireMode(Inspector& state, bool wire) {
    state.wire = wire;
    ShowTab(state);
    SetFocus(wire ? state.wireView : state.list);
}

// Find in the Source tab: the next place of the words after the selection, from the top again past the end
void FindNext(Inspector& state) {
    std::wstring words = GetWindowString(state.find);
    if (words.empty()) {
        return;
    }
    CHARRANGE at = {};
    SendMessageW(state.source, EM_EXGETSEL, 0, reinterpret_cast<LPARAM>(&at));
    FINDTEXTEXW find = {};
    find.lpstrText = words.c_str();
    find.chrg = {at.cpMax, -1};
    LRESULT found = SendMessageW(state.source, EM_FINDTEXTEXW, FR_DOWN, reinterpret_cast<LPARAM>(&find));
    if (found < 0) {
        find.chrg = {0, -1};
        found = SendMessageW(state.source, EM_FINDTEXTEXW, FR_DOWN, reinterpret_cast<LPARAM>(&find));
    }
    if (found < 0) {
        MessageBeep(MB_OK);
        return;
    }
    SendMessageW(state.source, EM_EXSETSEL, 0, reinterpret_cast<LPARAM>(&find.chrgText));
    SendMessageW(state.source, EM_SCROLLCARET, 0, 0);
}

void Copied(Inspector& state, HWND button, int index) {
    if (CopyText(state.hwnd, state.copyLabels[index])) {
        SetWindowTextW(button, core::T(PE_TEXT_UI_INSPECTOR_COPIED).c_str());
        SetTimer(state.hwnd, IDC_I_COPY_BODY + index, kCopiedMilliseconds, nullptr);
    }
}

void SavePart(Inspector& state) {
    if (!state.inspection) {
        return;
    }
    size_t length = 0;
    char* name = nullptr;
    uint8_t* data = pe_inspection_part_file(state.inspection.get(), state.selected, &length, &name);
    if (!data) {
        pe_string_free(name);
        return;
    }
    std::wstring title = core::Plain(PE_TEXT_UI_INSPECTOR_SAVE_PART);
    SaveBytesAs(state.hwnd, data, length, name, PE_TEXT_UI_NOT_SAVED, title.c_str());
}

void OnCommand(Inspector& state, int id) {
    switch (id) {
    case IDC_I_OUTLINE:
        SetWireMode(state, false);
        return;
    case IDC_I_WIRE_MODE:
        SetWireMode(state, true);
        return;
    case IDC_I_HINTS:
        state.hints = Button_GetCheck(state.hintsBox) == BST_CHECKED;
        SetPreference(kHintsPreference, state.hints ? 1 : 0);
        ShowWire(state);
        ShowSelection(state, false);
        return;
    case IDC_I_PROBLEMS:
        ProblemsMenu(state);
        return;
    case IDC_I_COPY_STRUCTURE:
        if (const char* text = state.inspection ? pe_inspection_body_structure(state.inspection.get()) : nullptr) {
            CopyText(state.hwnd, Text(text));
        }
        return;
    case IDC_I_SAVE:
        SaveMessageAs(state.hwnd, state.core, state.folder, state.uid);
        return;
    case IDC_I_COPY_BODY:
    case IDC_I_COPY_HEADERS:
    case IDC_I_COPY_FETCH:
        Copied(state, state.copies[id - IDC_I_COPY_BODY], id - IDC_I_COPY_BODY);
        return;
    case IDC_I_RAW:
    case IDC_I_DECODED:
        state.decoded = id == IDC_I_DECODED;
        ShowContent(state);
        return;
    case IDC_I_SAVE_PART:
        SavePart(state);
        return;
    }
}

void OnNotify(Inspector& state, NMHDR* header, LRESULT& result) {
    if (header->hwndFrom == state.tabs && header->code == TCN_SELCHANGE) {
        SwitchTab(state, static_cast<InspectorTab>(TabCtrl_GetCurSel(state.tabs)));
        return;
    }
    if (header->hwndFrom == state.list) {
        switch (header->code) {
        case LVN_GETDISPINFOW: {
            auto* info = reinterpret_cast<NMLVDISPINFOW*>(header);
            if (!(info->item.mask & LVIF_TEXT) || info->item.iItem < 0 || static_cast<size_t>(info->item.iItem) >= state.rows.size()) {
                return;
            }
            const PeInspectPart* part = Part(state, state.rows[static_cast<size_t>(info->item.iItem)]);
            const char* fields[] = {part->section, part->content_type, part->encoding, part->size, part->details};
            state.cell = Text(fields[std::clamp(info->item.iSubItem, 0, COL_COUNT - 1)]);
            info->item.pszText = state.cell.data();
            return;
        }
        case LVN_ITEMCHANGED: {
            auto* change = reinterpret_cast<NMLISTVIEW*>(header);
            if ((change->uNewState & LVIS_SELECTED) && !(change->uOldState & LVIS_SELECTED) && change->iItem >= 0 &&
                static_cast<size_t>(change->iItem) < state.rows.size()) {
                size_t index = state.rows[static_cast<size_t>(change->iItem)];
                if (index != state.selected) {
                    state.selected = index;
                    ShowSelection(state, true);
                }
            }
            return;
        }
        case NM_CLICK:
        case NM_DBLCLK: {
            auto* click = reinterpret_cast<NMITEMACTIVATE*>(header);
            if (click->iItem < 0 || static_cast<size_t>(click->iItem) >= state.rows.size()) {
                return;
            }
            size_t index = state.rows[static_cast<size_t>(click->iItem)];
            const PeInspectPart* part = Part(state, index);
            RECT cell = {};
            ListView_GetSubItemRect(state.list, click->iItem, COL_TYPE, LVIR_BOUNDS, &cell);
            int arrowLeft = cell.left + Scale(8) + static_cast<int>(part->depth) * Scale(16);
            bool onArrow = click->ptAction.x >= arrowLeft && click->ptAction.x < arrowLeft + Scale(16);
            if (part->child_count > 0 && (onArrow || header->code == NM_DBLCLK)) {
                Fold(state, index, !state.folded[index]);
            }
            return;
        }
        case LVN_KEYDOWN: {
            auto* key = reinterpret_cast<NMLVKEYDOWN*>(header);
            const PeInspectPart* part = Part(state, state.selected);
            if (!part) {
                return;
            }
            if (key->wVKey == VK_LEFT) {
                if (part->child_count > 0 && !state.folded[state.selected]) {
                    Fold(state, state.selected, true);
                } else if (part->parent >= 0) {
                    Select(state, static_cast<size_t>(part->parent));
                }
            } else if (key->wVKey == VK_RIGHT && part->child_count > 0) {
                Fold(state, state.selected, false);
            }
            return;
        }
        case NM_SETFOCUS:
        case NM_KILLFOCUS:
            InvalidateRect(state.list, nullptr, FALSE);
            return;
        case NM_CUSTOMDRAW: {
            auto* draw = reinterpret_cast<NMLVCUSTOMDRAW*>(header);
            if (draw->nmcd.dwDrawStage == CDDS_PREPAINT) {
                result = CDRF_NOTIFYITEMDRAW;
            } else if (draw->nmcd.dwDrawStage == CDDS_ITEMPREPAINT) {
                result = CDRF_NOTIFYSUBITEMDRAW;
            } else if (draw->nmcd.dwDrawStage == (CDDS_ITEMPREPAINT | CDDS_SUBITEM)) {
                DrawCell(state, draw->nmcd.hdc, static_cast<int>(draw->nmcd.dwItemSpec), draw->iSubItem);
                result = CDRF_SKIPDEFAULT;
            }
            return;
        }
        }
        return;
    }
    if (header->hwndFrom == state.wireView && header->code == EN_SELCHANGE) {
        // a click in Wire selects the part of its line
        auto* change = reinterpret_cast<SELCHANGE*>(header);
        int line = static_cast<int>(SendMessageW(state.wireView, EM_EXLINEFROMCHAR, 0, change->chrg.cpMin));
        if (line >= 0 && static_cast<size_t>(line) < state.wireParts.size() && state.wireParts[static_cast<size_t>(line)] >= 0) {
            size_t index = static_cast<size_t>(state.wireParts[static_cast<size_t>(line)]);
            if (index != state.selected) {
                state.selected = index;
                ShowSelection(state, false);
            }
        }
    }
}

// ---- the window ----

LRESULT CALLBACK InspectorProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam) {
    Inspector* state = StateOf(hwnd);
    if (!state) {
        return DefWindowProcW(hwnd, message, wParam, lParam);
    }
    switch (message) {
    case WM_INSPECTED:
        Inspected(*state, reinterpret_cast<PeInspection*>(lParam));
        return 0;
    case WM_COMMAND:
        OnCommand(*state, LOWORD(wParam));
        return 0;
    case WM_NOTIFY: {
        LRESULT result = 0;
        OnNotify(*state, reinterpret_cast<NMHDR*>(lParam), result);
        return result;
    }
    case WM_DRAWITEM:
        if (OnDrawItem(*state, *reinterpret_cast<const DRAWITEMSTRUCT*>(lParam))) {
            return TRUE;
        }
        break;
    case WM_TIMER:
        if (wParam >= IDC_I_COPY_BODY && wParam <= IDC_I_COPY_FETCH) {
            KillTimer(hwnd, wParam);
            size_t index = wParam - IDC_I_COPY_BODY;
            SetWindowTextW(state->copies[index], state->copyLabels[index].c_str());
        }
        return 0;
    case WM_SIZE:
        Layout(*state);
        InvalidateRect(hwnd, nullptr, TRUE);
        return 0;
    case WM_GETMINMAXINFO: {
        auto* limits = reinterpret_cast<MINMAXINFO*>(lParam);
        limits->ptMinTrackSize = {Scale(560), Scale(480)};
        return 0;
    }
    case WM_SETCURSOR: {
        POINT at;
        GetCursorPos(&at);
        ScreenToClient(hwnd, &at);
        RECT splitter = SplitterRect(*state);
        if (reinterpret_cast<HWND>(wParam) == hwnd && PtInRect(&splitter, at)) {
            SetCursor(LoadCursorW(nullptr, IDC_SIZENS));
            return TRUE;
        }
        break;
    }
    case WM_LBUTTONDOWN: {
        POINT at = {GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)};
        RECT splitter = SplitterRect(*state);
        if (PtInRect(&splitter, at)) {
            state->dragging = true;
            state->dragFrom = at.y + state->stripHeight;
            SetCapture(hwnd);
        }
        return 0;
    }
    case WM_MOUSEMOVE:
        if (state->dragging) {
            RECT client;
            GetClientRect(hwnd, &client);
            int most = std::max(StripLeast(), static_cast<int>(client.bottom) - Scale(220));
            state->stripHeight = std::clamp(static_cast<int>(state->dragFrom - GET_Y_LPARAM(lParam)), StripLeast(), most);
            Layout(*state);
        }
        return 0;
    case WM_LBUTTONUP:
    case WM_CAPTURECHANGED:
        if (state->dragging) {
            state->dragging = false;
            if (message == WM_LBUTTONUP) {
                ReleaseCapture();
            }
            SetPreference(kStripPreference, static_cast<DWORD>(MulDiv(state->stripHeight, 96, Scale(96))));
        }
        return 0;
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN: {
        // the bar's controls lie on the tab strip's pane, the strip's on the window's face
        int id = GetDlgCtrlID(reinterpret_cast<HWND>(lParam));
        HDC dc = reinterpret_cast<HDC>(wParam);
        if (id == IDC_I_NOTE || id == IDC_I_WHOSE || id == IDC_I_STATE) {
            SetTextColor(dc, look::Color(look::Role::GrayText));
        }
        if (id == IDC_I_HINTS || id == IDC_I_WHOSE || id == IDC_I_STATE) {
            return TabPaneColor(dc);
        }
        return ButtonFaceColor(dc);
    }
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        // the splitter's grip: a short line in its middle
        RECT splitter = SplitterRect(*state);
        int middle = (splitter.left + splitter.right) / 2, y = (splitter.top + splitter.bottom) / 2;
        RECT grip = {middle - Scale(16), y - 1, middle + Scale(16), y + 1};
        SetDCBrushColor(dc, look::Color(look::Role::Line));
        FillRect(dc, &grip, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_CLOSE:
        DestroyWindow(hwnd);
        return 0;
    case WM_NCDESTROY:
        std::erase(g_inspectors, state);
        DeleteObject(state->mono);
        DeleteObject(state->icons);
        ImageList_Destroy(state->rowHeight);
        delete state;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        break;
    }
    return DefWindowProcW(hwnd, message, wParam, lParam);
}

// the colours of the moment in the code views (look's OnChange): their backgrounds, then everything shown again
void Recolor() {
    for (Inspector* state : g_inspectors) {
        for (HWND edit : {state->wireView, state->headers, state->source, state->content}) {
            ColorCodeView(edit);
        }
        if (state->inspection) {
            ShowWire(*state);
            state->sourceTint = {-1, -1};
            ShowSelection(*state, false);
        }
        InvalidateRect(state->hwnd, nullptr, TRUE);
    }
}

HWND CreateSegment(HWND parent, PeText text, int id) {
    HWND button = CreateChild(parent, L"BUTTON", core::T(text).c_str(), WS_TABSTOP | BS_OWNERDRAW, id, {});
    look::TrackHover(button);
    return button;
}

Inspector* CreateInspector(PeCore* core, int64_t folder, uint64_t uid) {
    static bool registered = false;
    if (!registered) {
        WNDCLASSEXW windowClass = {sizeof(windowClass)};
        windowClass.lpfnWndProc = InspectorProc;
        windowClass.hInstance = GetModuleHandleW(nullptr);
        windowClass.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        SetAppIcons(windowClass);
        windowClass.hbrBackground = look::ClassBackground(look::Role::Face);
        windowClass.lpszClassName = kInspectorClass;
        RegisterClassExW(&windowClass);
        look::OnChange(Recolor);
        registered = true;
    }
    HWND hwnd = CreateWindowExW(WS_EX_CONTROLPARENT | WS_EX_APPWINDOW, kInspectorClass, core::T(PE_TEXT_INSPECT_TITLE_UNTITLED).c_str(),
                                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, Scale(980), Scale(720), nullptr,
                                nullptr, GetModuleHandleW(nullptr), nullptr);
    if (!hwnd) {
        return nullptr;
    }
    look::DecorateWindow(hwnd, look::WindowKind::Main);
    auto* state = new Inspector;
    state->hwnd = hwnd;
    state->core = core;
    state->folder = folder;
    state->uid = uid;
    state->hints = GetPreference(kHintsPreference, 1) != 0;
    state->stripHeight = Scale(static_cast<int>(GetPreference(kStripPreference, 240)));
    state->mono = CreateFontW(-Scale(13), 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                              CLEARTYPE_QUALITY, FIXED_PITCH | FF_MODERN, L"Consolas");
    state->bold = look::Semibold(UiFont());
    state->icons = IconFont(Scale(13));
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(state));
    // the tab strip first, sent under its pane's controls once they are made (as Options has it)
    state->tabs = CreateChild(hwnd, WC_TABCONTROLW, nullptr, WS_CLIPSIBLINGS | WS_TABSTOP, IDC_I_TABS, {});
    for (PeText tab : {PE_TEXT_UI_INSPECTOR_STRUCTURE, PE_TEXT_UI_INSPECTOR_HEADERS, PE_TEXT_UI_INSPECTOR_SOURCE}) {
        std::wstring label = core::Plain(tab);
        TCITEMW item = {};
        item.mask = TCIF_TEXT;
        item.pszText = label.data();
        TabCtrl_InsertItem(state->tabs, TabCtrl_GetItemCount(state->tabs), &item);
    }
    state->outline = CreateSegment(hwnd, PE_TEXT_UI_INSPECTOR_OUTLINE, IDC_I_OUTLINE);
    state->wireMode = CreateSegment(hwnd, PE_TEXT_UI_INSPECTOR_WIRE, IDC_I_WIRE_MODE);
    state->hintsBox = CreateChild(hwnd, L"BUTTON", core::T(PE_TEXT_UI_INSPECTOR_HINTS).c_str(), WS_TABSTOP | BS_AUTOCHECKBOX, IDC_I_HINTS, {});
    Button_SetCheck(state->hintsBox, state->hints ? BST_CHECKED : BST_UNCHECKED);
    state->problems = CreateChild(hwnd, L"BUTTON", L"", WS_TABSTOP | BS_OWNERDRAW, IDC_I_PROBLEMS, {});
    look::TrackHover(state->problems);
    state->copyStructure = CreateChild(hwnd, L"BUTTON", core::T(PE_TEXT_UI_INSPECTOR_COPY_BODYSTRUCTURE).c_str(), WS_TABSTOP,
                                       IDC_I_COPY_STRUCTURE, {});
    state->list = CreateChild(hwnd, WC_LISTVIEWW, L"",
                              WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER, IDC_I_LIST,
                              {}, 0);
    ListView_SetExtendedListViewStyle(state->list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER);
    // rows as tall as Windows 11's lists: an empty image list of that height sets it
    state->rowHeight = ImageList_Create(1, Scale(26), ILC_COLOR32, 0, 1);
    ListView_SetImageList(state->list, state->rowHeight, LVSIL_SMALL);
    SetAccessibleName(state->list, core::Plain(PE_TEXT_UI_INSPECTOR_PARTS));
    const std::pair<PeText, int> columns[] = {
        {PE_TEXT_WIN_INSPECTOR_COLUMN_PART, 84},  {PE_TEXT_WIN_INSPECTOR_COLUMN_TYPE, 280}, {PE_TEXT_WIN_INSPECTOR_COLUMN_ENCODING, 130},
        {PE_TEXT_WIN_INSPECTOR_COLUMN_SIZE, 140}, {PE_TEXT_WIN_INSPECTOR_COLUMN_DETAILS, 360},
    };
    for (int i = 0; i < COL_COUNT; ++i) {
        std::wstring label = core::Plain(columns[i].first);
        LVCOLUMNW column = {};
        column.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
        column.fmt = i == COL_SIZE ? LVCFMT_RIGHT : LVCFMT_LEFT;
        column.cx = Scale(columns[i].second);
        column.pszText = label.data();
        ListView_InsertColumn(state->list, i, &column);
    }
    state->wireView = CreateCodeView(hwnd, IDC_I_WIRE, state->mono);
    // a click in Wire selects the part of its line
    SendMessageW(state->wireView, EM_SETEVENTMASK, 0, ENM_SELCHANGE);
    state->whose = CreateChild(hwnd, L"STATIC", L"", SS_LEFT | SS_NOPREFIX, IDC_I_WHOSE, {});
    SendMessageW(state->whose, WM_SETFONT, reinterpret_cast<WPARAM>(state->mono), FALSE);
    state->headers = CreateCodeView(hwnd, IDC_I_HEADERS, state->mono);
    state->find = CreateChild(hwnd, L"EDIT", L"", WS_TABSTOP | ES_AUTOHSCROLL, IDC_I_FIND, {}, WS_EX_CLIENTEDGE);
    std::wstring cue = core::Plain(PE_TEXT_WIN_INSPECTOR_FIND_CUE);
    Edit_SetCueBannerTextFocused(state->find, cue.c_str(), TRUE);
    state->save = CreateChild(hwnd, L"BUTTON", core::T(PE_TEXT_WIN_SAVE_AS_BUTTON).c_str(), WS_TABSTOP, IDC_I_SAVE, {});
    state->source = CreateCodeView(hwnd, IDC_I_SOURCE, state->mono);
    SetAccessibleName(state->source, core::Plain(PE_TEXT_UI_INSPECTOR_SOURCE));
    state->state = CreateChild(hwnd, L"STATIC", L"", SS_CENTER | SS_NOPREFIX, IDC_I_STATE, {});
    state->title = CreateChild(hwnd, L"STATIC", L"", SS_OWNERDRAW, IDC_I_TITLE, {});
    std::wstring copy = core::Plain(PE_TEXT_UI_INSPECTOR_COPY);
    for (int i = 0; i < 3; ++i) {
        state->copies[i] = CreateChild(hwnd, L"BUTTON", L"", WS_TABSTOP | BS_OWNERDRAW, IDC_I_COPY_BODY + i, {});
        look::TrackHover(state->copies[i]);
        state->tip = AddTip(state->tip, hwnd, state->copies[i], copy);
    }
    state->raw = CreateSegment(hwnd, PE_TEXT_UI_INSPECTOR_RAW, IDC_I_RAW);
    state->decodedButton = CreateSegment(hwnd, PE_TEXT_UI_INSPECTOR_DECODED, IDC_I_DECODED);
    state->savePart = CreateChild(hwnd, L"BUTTON", core::T(PE_TEXT_UI_INSPECTOR_SAVE_PART).c_str(), WS_TABSTOP, IDC_I_SAVE_PART, {});
    state->content = CreateCodeView(hwnd, IDC_I_CONTENT, state->mono);
    SetAccessibleName(state->content, core::Plain(PE_TEXT_UI_INSPECTOR_CONTENT));
    state->note = CreateChild(hwnd, L"STATIC", L"", SS_LEFT | SS_NOPREFIX | SS_ENDELLIPSIS, IDC_I_NOTE, {});
    for (HWND edit : {state->wireView, state->headers, state->source, state->content}) {
        ColorCodeView(edit);
    }
    SetWindowPos(state->tabs, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    g_inspectors.push_back(state);
    Layout(*state);
    return state;
}

Inspector* Front() {
    HWND active = GetForegroundWindow();
    Inspector* found = FindInspector([&](const Inspector& state) { return state.hwnd == active; });
    return found ? found : g_inspectors.empty() ? nullptr : g_inspectors.back();
}

// ---- Message Properties ----

const wchar_t* kPropertiesClass = L"InboxClassicProperties";

enum : int {
    IDC_P_TABS = 200,
    IDC_P_SUBJECT,
    IDC_P_LABEL,
    IDC_P_VALUE = 300,
    IDC_P_INTRO = 400,
    IDC_P_HEADERS,
    IDC_P_SOURCE,
};

struct PropertiesState {
    bool done = false;
    bool source = false;
    HWND tabs = nullptr;
    std::vector<HWND> general;
    std::vector<HWND> details;
    HFONT subject = nullptr;
};

void ShowPropertiesTab(PropertiesState& state) {
    bool general = TabCtrl_GetCurSel(state.tabs) == 0;
    for (HWND control : state.general) {
        ShowWindow(control, general ? SW_SHOWNA : SW_HIDE);
    }
    for (HWND control : state.details) {
        ShowWindow(control, general ? SW_HIDE : SW_SHOWNA);
    }
}

LRESULT CALLBACK PropertiesProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam) {
    auto* state = reinterpret_cast<PropertiesState*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    if (!state) {
        return DefWindowProcW(hwnd, message, wParam, lParam);
    }
    switch (message) {
    case WM_COMMAND:
        if (LOWORD(wParam) == IDOK || LOWORD(wParam) == IDCANCEL) {
            state->done = true;
        } else if (LOWORD(wParam) == IDC_P_SOURCE) {
            state->source = true;
            state->done = true;
        }
        return 0;
    case WM_NOTIFY:
        if (reinterpret_cast<NMHDR*>(lParam)->code == TCN_SELCHANGE) {
            ShowPropertiesTab(*state);
        }
        return 0;
    case WM_MODAL_KEY:
        // Ctrl+Tab and Ctrl+Shift+Tab between the tabs, as in Options
        if (wParam == VK_TAB && (GetKeyState(VK_CONTROL) & 0x8000)) {
            TabCtrl_SetCurSel(state->tabs, 1 - TabCtrl_GetCurSel(state->tabs));
            ShowPropertiesTab(*state);
            return TRUE;
        }
        return FALSE;
    case WM_CLOSE:
        state->done = true;
        return 0;
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN: {
        int id = GetDlgCtrlID(reinterpret_cast<HWND>(lParam));
        HDC dc = reinterpret_cast<HDC>(wParam);
        if (id == IDC_P_LABEL) {
            SetTextColor(dc, look::Color(look::Role::GrayText));
        }
        if (id == IDOK) {
            return ButtonFaceColor(dc);
        }
        if (id == IDC_P_HEADERS) {
            // the read-only box white, as a document is
            SetBkColor(dc, look::Color(look::Role::Window));
            return reinterpret_cast<LRESULT>(look::Brush(look::Role::Window));
        }
        return TabPaneColor(dc);
    }
    }
    return DefWindowProcW(hwnd, message, wParam, lParam);
}

}  // namespace

void SaveMessageAs(HWND owner, PeCore* core, int64_t folder, uint64_t uid) {
    size_t length = 0;
    char* name = nullptr;
    uint8_t* data = pe_message_source(core, folder, uid, &length, &name);
    if (!data) {
        pe_string_free(name);
        MessageBoxApp(owner, core::T(PE_TEXT_UI_NOT_DOWNLOADED).c_str(), L"Inbox Classic", MB_OK | MB_ICONINFORMATION);
        return;
    }
    std::wstring filter = FileFilter({{core::T(PE_TEXT_UI_FILTER_MESSAGES), L"*.eml"}, {core::T(PE_TEXT_UI_FILTER_ALL), L"*.*"}});
    std::wstring title = core::Plain(PE_TEXT_UI_SAVE_MESSAGE_AS);
    SaveBytesAs(owner, data, length, name, PE_TEXT_UI_NOT_SAVED, title.c_str(), filter.c_str(), L"eml");
}

void OpenInspector(PeCore* core, int64_t folder, uint64_t uid, InspectorTab tab) {
    Inspector* state = FindInspector([&](const Inspector& open) { return open.folder == folder && open.uid == uid; });
    if (!state) {
        state = CreateInspector(core, folder, uid);
        if (!state) {
            return;
        }
        // the core downloads the message and fetches the server's BODYSTRUCTURE for it: MessageReady and
        // StructureFetched say when
        Build(*state);
        ShowWindow(state->hwnd, SW_SHOW);
    }
    SwitchTab(*state, tab);
    if (IsIconic(state->hwnd)) {
        ShowWindow(state->hwnd, SW_RESTORE);
    }
    SetForegroundWindow(state->hwnd);
}

void DestroyInspectors() {
    for (Inspector* state : std::vector<Inspector*>(g_inspectors)) {
        DestroyWindow(state->hwnd);
    }
    // the core closes next: the inspections being built finish first (their windows are gone, so they are freed)
    while (g_building > 0) {
        Sleep(10);
    }
}

void CopyBodyStructure(HWND owner, PeCore* core, int64_t folder, uint64_t uid) {
    bool waiting = false;
    char* text = pe_message_copy_body_structure(core, folder, uid, &waiting);
    // fetched first: the core keeps it waiting, StructureFetched copies it
    if (text || !waiting) {
        CopyOrBeep(owner, text);
    }
}

void InspectorsEvent(PeCore* core, const UiEvent& event) {
    if (event.kind != PE_EVENT_KIND_STRUCTURE_FETCHED && event.kind != PE_EVENT_KIND_MESSAGE_READY) {
        return;
    }
    if (event.kind == PE_EVENT_KIND_STRUCTURE_FETCHED) {
        // a Copy BODYSTRUCTURE waiting for it
        bool failed = false;
        char* text = pe_message_body_structure_to_copy(core, event.folder, event.uid, &failed);
        if (text || failed) {
            CopyOrBeep(GetForegroundWindow(), text);
        }
    }
    Inspector* state = FindInspector([&](const Inspector& open) { return open.folder == event.folder && open.uid == event.uid; });
    if (!state) {
        return;
    }
    if (!state->inspection) {
        // the download it waited for is here
        if (state->downloading) {
            Build(*state);
        }
        return;
    }
    switch (pe_inspection_refresh(core, state->inspection.get())) {
    case PE_REFRESHED_NOTHING:
        break;
    case PE_REFRESHED_WIRE:
        ShowInspection(*state, false);
        break;
    case PE_REFRESHED_WHOLE:
        ShowInspection(*state, true);
        break;
    }
}

bool InspectorKey(const MSG& msg) {
    if (msg.message != WM_KEYDOWN) {
        return false;
    }
    HWND root = GetAncestor(msg.hwnd, GA_ROOT);
    Inspector* state = FindInspector([&](const Inspector& open) { return open.hwnd == root; });
    if (!state) {
        return false;
    }
    bool control = (GetKeyState(VK_CONTROL) & 0x8000) != 0;
    if (control && msg.wParam >= '1' && msg.wParam <= '3') {
        SwitchTab(*state, static_cast<InspectorTab>(msg.wParam - '1'));
        return true;
    }
    if (control && msg.wParam == 'F') {
        SwitchTab(*state, InspectorTab::Source);
        SetFocus(state->find);
        Edit_SetSel(state->find, 0, -1);
        return true;
    }
    if ((msg.wParam == VK_RETURN && msg.hwnd == state->find) || msg.wParam == VK_F3) {
        FindNext(*state);
        return true;
    }
    return false;
}

LRESULT InspectorTest(const std::wstring& query) {
    Inspector* state = Front();
    if (!state) {
        return 0;
    }
    std::wstring word = query.substr(0, query.find(L' '));
    std::wstring rest = query.size() > word.size() ? query.substr(word.size() + 1) : L"";
    PeInspection* found = state->inspection.get();
    if (word == L"current") {
        return static_cast<LRESULT>(state->tab) + 10;
    }
    if (word == L"ready") {
        return found ? 11 : 10;
    }
    if (!found) {
        return 0;
    }
    if (word == L"parts") {
        return static_cast<LRESULT>(pe_inspection_part_count(found)) + 10;
    }
    if (word == L"problems") {
        return static_cast<LRESULT>(pe_inspection_problem_count(found)) + 10;
    }
    if (word == L"wire") {
        return static_cast<LRESULT>(pe_inspection_wire_count(found)) + 10;
    }
    if (word == L"label") {
        for (size_t i = 0, count = pe_inspection_wire_count(found); i < count; ++i) {
            if (Text(pe_inspection_wire_line(found, i)->label) == rest) {
                return 11;
            }
        }
        return 10;
    }
    if (word == L"select") {
        for (size_t i = 0, count = pe_inspection_part_count(found); i < count; ++i) {
            const PeInspectPart* part = pe_inspection_part(found, i);
            if (Text(part->section) == rest || Text(part->content_type) == rest) {
                Select(*state, i);
                return 11;
            }
        }
        return 10;
    }
    if (word == L"tab") {
        SwitchTab(*state, static_cast<InspectorTab>(std::clamp(_wtoi(rest.c_str()), 0, 2)));
        return 11;
    }
    if (word == L"mode") {
        SetWireMode(*state, rest == L"wire");
        return 11;
    }
    if (word == L"decoded") {
        state->decoded = rest != L"0";
        ShowContent(*state);
        return 11;
    }
    if (word == L"tinted") {
        // the line `rest` of the source tinted: 11 when it has the selection's tint, 10 not
        LONG at = LineStart(state->source, _wtoi(rest.c_str()));
        CHARRANGE range = {at, at + 1}, kept = {};
        SendMessageW(state->source, EM_EXGETSEL, 0, reinterpret_cast<LPARAM>(&kept));
        SendMessageW(state->source, EM_EXSETSEL, 0, reinterpret_cast<LPARAM>(&range));
        CHARFORMAT2W format = {};
        format.cbSize = sizeof(format);
        SendMessageW(state->source, EM_GETCHARFORMAT, SCF_SELECTION, reinterpret_cast<LPARAM>(&format));
        SendMessageW(state->source, EM_EXSETSEL, 0, reinterpret_cast<LPARAM>(&kept));
        return !(format.dwEffects & CFE_AUTOBACKCOLOR) && format.crBackColor == look::Color(look::Role::Selected) ? 11 : 10;
    }
    if (word == L"line") {
        // the first line of the selected part's headers in the source: where its tint starts
        const PeInspectPart* part = pe_inspection_part(found, state->selected);
        return part ? static_cast<LRESULT>(part->header_line) + 10 : 0;
    }
    return 0;
}

void MessagePropertiesDialog(HWND owner, PeCore* core, int64_t folder, uint64_t uid, const std::wstring& subject,
                             const std::wstring& headers) {
    std::unique_ptr<PeProperties, core::Deleter<pe_properties_free>> rows(pe_message_properties(core, folder, uid));
    RegisterDialogClass(kPropertiesClass, PropertiesProc);
    int pad = Scale(10), width = Scale(500), height = Scale(470), buttonHeight = Scale(25);
    std::wstring title = subject.empty() ? core::Title(PE_TEXT_CMD_PROPERTIES) : core::T(PE_TEXT_UI_PROPERTIES_OF, {{"subject", subject}});
    HWND dialog = CreateModalWindow(owner, kPropertiesClass, title.c_str(), width, height);
    PropertiesState state;
    SetWindowLongPtrW(dialog, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(&state));
    RECT tabBounds = {pad, pad, width - pad, height - 2 * pad - buttonHeight};
    state.tabs = CreateChild(dialog, WC_TABCONTROLW, nullptr, WS_CLIPSIBLINGS | WS_TABSTOP, IDC_P_TABS, tabBounds);
    for (PeText tab : {PE_TEXT_UI_PROPERTIES_GENERAL, PE_TEXT_UI_PROPERTIES_DETAILS}) {
        std::wstring label = core::Plain(tab);
        TCITEMW item = {};
        item.mask = TCIF_TEXT;
        item.pszText = label.data();
        TabCtrl_InsertItem(state.tabs, TabCtrl_GetItemCount(state.tabs), &item);
    }
    RECT display = tabBounds;
    TabCtrl_AdjustRect(state.tabs, FALSE, &display);
    InflateRect(&display, -Scale(12), -Scale(12));
    // General: the subject large, a rule, then a label and its value a row, as Outlook Express's General tab
    LOGFONTW large = {};
    GetObjectW(UiFont(), sizeof(large), &large);
    large.lfHeight = -Scale(16);
    large.lfWeight = FW_SEMIBOLD;
    state.subject = CreateFontIndirectW(&large);
    std::wstring shownSubject = subject.empty() ? core::Title(PE_TEXT_CMD_PROPERTIES) : subject;
    HWND heading = CreateChild(dialog, L"STATIC", shownSubject.c_str(), SS_LEFT | SS_NOPREFIX | SS_ENDELLIPSIS, IDC_P_SUBJECT,
                               {display.left, display.top, display.right, display.top + Scale(26)});
    SendMessageW(heading, WM_SETFONT, reinterpret_cast<WPARAM>(state.subject), FALSE);
    state.general.push_back(heading);
    int y = display.top + Scale(34);
    HWND rule = CreateChild(dialog, L"STATIC", L"", SS_ETCHEDHORZ, 0, {display.left, y, display.right, y + 1});
    state.general.push_back(rule);
    y += Scale(12);
    std::vector<std::wstring> labels;
    for (size_t i = 0, count = pe_properties_count(rows.get()); i < count; ++i) {
        labels.push_back(Text(pe_properties_get(rows.get(), i)->label));
    }
    int labelWidth = labels.empty() ? 0 : LabelWidth(labels, 80, 16);
    for (size_t i = 0; i < labels.size(); ++i) {
        const PeDetail* row = pe_properties_get(rows.get(), i);
        std::wstring value = Text(row->value);
        SIZE size = MeasureText(value, display.right - display.left - labelWidth, DT_NOPREFIX | DT_WORDBREAK);
        int rowHeight = std::max<int>(Scale(20), size.cy + Scale(2));
        state.general.push_back(CreateChild(dialog, L"STATIC", (labels[i] + L":").c_str(), SS_LEFT | SS_NOPREFIX, IDC_P_LABEL,
                                            {display.left, y, display.left + labelWidth, y + Scale(20)}));
        state.general.push_back(CreateChild(dialog, L"STATIC", value.c_str(), SS_LEFT | SS_NOPREFIX, IDC_P_VALUE + static_cast<int>(i),
                                            {display.left + labelWidth, y, display.right, y + rowHeight}));
        y += rowHeight + Scale(6);
    }
    // Details: the headers, and Message Source... that opens the inspector on Source
    std::wstring source = core::T(PE_TEXT_UI_PROPERTIES_SOURCE_BUTTON);
    int sourceWidth = ButtonWidth({source}, 110);
    state.details.push_back(CreateChild(dialog, L"STATIC", core::T(PE_TEXT_UI_INTERNET_HEADERS).c_str(), SS_LEFT | SS_NOPREFIX, IDC_P_INTRO,
                                        {display.left, display.top, display.right, display.top + Scale(20)}));
    HWND box = CreateChild(dialog, L"EDIT", headers.c_str(), WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | ES_AUTOHSCROLL,
                           IDC_P_HEADERS, {display.left, display.top + Scale(24), display.right, display.bottom - buttonHeight - Scale(10)},
                           WS_EX_CLIENTEDGE);
    state.details.push_back(box);
    state.details.push_back(CreateChild(dialog, L"BUTTON", source.c_str(), WS_TABSTOP, IDC_P_SOURCE,
                                        {display.right - sourceWidth, display.bottom - buttonHeight, display.right, display.bottom}));
    std::wstring ok = core::T(PE_TEXT_UI_OK);
    int okWidth = ButtonWidth({ok});
    CreateChild(dialog, L"BUTTON", ok.c_str(), WS_TABSTOP | BS_DEFPUSHBUTTON, IDOK,
                {width - pad - okWidth, height - pad - buttonHeight, width - pad, height - pad});
    SetWindowPos(state.tabs, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    TabCtrl_SetCurSel(state.tabs, 0);
    ShowPropertiesTab(state);
    RunModal(dialog, state.tabs, state.done);
    DeleteObject(state.subject);
    if (state.source) {
        OpenInspector(core, folder, uid, InspectorTab::Source);
    }
}
