// The reading pane's stack of a message or a conversation (stack.h): its rows and headers drawn here, its buttons push
// buttons, each open message's body a WebView2 of its own in a window of its own, moved as the stack scrolls. The
// wheel over a body scrolls the stack (a body is as tall as its document): WebView2 keeps the wheel for itself, so a
// low-level mouse hook, set while a stack with bodies is shown, hands the wheel over the stack to it instead (and tells
// it of a click in a body, which may open a folded "..." and so change the body's height).
#include "stack.h"

#include <windowsx.h>

#include "app.h"
#include "icons.h"

#include <algorithm>
#include <cmath>

namespace {

// the property of a frame's button: its icon (ToolbarIcon) plus one
const wchar_t* const kButtonIcon = L"InboxClassicStackIcon";

constexpr wchar_t kClass[] = L"InboxClassicStack";
// the geometry at 96 DPI: the margins, the room between the items, the room inside a message of a conversation (where
// the selected one's etched frame goes), a row's height, a frame's header (without and with the line saying where it is
// filed), the gap's row
constexpr int kMargin = 8;
constexpr int kSpacing = 6;
constexpr int kPad = 4;
constexpr int kRow = 28;
constexpr int kHeader = 44;
constexpr int kFoundIn = 18;
constexpr int kGapRow = 22;
constexpr int kArrow = 20;
constexpr int kRowPicture = 20;
constexpr int kFramePicture = 32;
constexpr int kButtonHeight = 23;
// the triangle after the line under a sender, which opens its details
constexpr int kGlyph = 14;
// a body before it was measured
constexpr int kBodyDefault = 120;
// the room a card's line keeps around the rows in it, at any DPI
constexpr int kEdge = 2;
// the stack's own messages: the wheel the hook took (wParam the delta), a click the hook saw (lParam the window under
// it), the layout for the heights measured in one tick; and the measuring timer
constexpr UINT kWheel = WM_APP + 41;
constexpr UINT kClicked = WM_APP + 42;
constexpr UINT kPlace = WM_APP + 43;
constexpr UINT kShowBodies = WM_APP + 44;
constexpr UINT_PTR kMeasureTimer = 1;
// a body measured every tick (400 ms) while its pictures arrive, then every 5th; settled after 5 slow readings in a row
// found the same height, or after a minute of them in any case
constexpr int kFastTicks = 15;
constexpr int kSlowEvery = 5;
constexpr int kSteadyReadings = 5;
constexpr int kGiveUpTicks = kFastTicks + kSlowEvery * 30;

// the stacks shown, for the wheel hook
std::vector<HWND> g_stacks;
HHOOK g_hook = nullptr;

void DrawLine(HDC dc, const std::wstring& text, RECT box, UINT format) {
    DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &box, format | DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER);
}

int LineWidth(HDC dc, HFONT font, const std::wstring& text) {
    return static_cast<int>(Measure(dc, font, text, 0, DT_NOPREFIX).cx);
}

}  // namespace

ConversationStack::ConversationStack() : pictures_(std::make_unique<ListPictures>()) {}

ConversationStack::~ConversationStack() = default;

ConversationStack::Entry ConversationStack::Copy(const PeConversationEntry& e) {
    Entry entry;
    entry.folder = e.folder;
    entry.uid = e.uid;
    entry.index = e.index;
    entry.from = Text(e.from);
    entry.when = Text(e.when);
    entry.words = Text(e.words);
    entry.to = Text(e.to);
    entry.inFolder = Text(e.in_folder);
    entry.foundIn = Text(e.found_in);
    entry.note = Text(e.note);
    entry.reactions = Text(e.reactions);
    entry.initials = Text(e.initials);
    entry.hiddenText = Text(e.hidden_text);
    entry.date = e.date;
    entry.draft = e.draft;
    entry.unread = e.unread;
    entry.open = e.open;
    entry.selected = e.selected;
    entry.attachments = e.attachments;
    entry.picture = e.picture;
    entry.hiddenBefore = e.hidden_before;
    return entry;
}

void ConversationStack::Create(HWND parent, PeCore* core, Hooks hooks) {
    core_ = core;
    hooks_ = std::move(hooks);
    pictures_->Init(core);
    static bool registered = false;
    if (!registered) {
        WNDCLASSW type = {};
        type.lpfnWndProc = Proc;
        type.hInstance = GetModuleHandleW(nullptr);
        type.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        type.lpszClassName = kClass;
        type.style = CS_DBLCLKS;
        RegisterClassW(&type);
        registered = true;
    }
    // framed by a line, as the folder tree and the list beside it (look.cpp)
    hwnd_ = CreateWindowExW(WS_EX_CONTROLPARENT | WS_EX_CLIENTEDGE, kClass, L"", WS_CHILD | WS_VSCROLL | WS_TABSTOP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0,
                            0, 0, parent, nullptr, GetModuleHandleW(nullptr), this);
    LOGFONTW font = {};
    GetObjectW(UiFont(), sizeof(font), &font);
    font.lfWeight = FW_BOLD;
    bold_ = CreateFontIndirectW(&font);
    font.lfHeight = font.lfHeight * 5 / 4;
    title_ = CreateFontIndirectW(&font);
    GetObjectW(UiFont(), sizeof(font), &font);
    font.lfUnderline = TRUE;
    underline_ = CreateFontIndirectW(&font);
}

void ConversationStack::Destroy() {
    // the hook let go with the frames
    Clear();
    if (pictureDc_) {
        DeleteDC(pictureDc_);
        pictureDc_ = nullptr;
    }
    pictures_->Clear();
    DeleteObject(bold_);
    DeleteObject(title_);
    DeleteObject(underline_);
    bold_ = title_ = underline_ = nullptr;
    // the tooltip goes with the stack's window, its owner
    tips_ = nullptr;
}

void ConversationStack::Show(PeMessageView* view, bool pictures, bool start) {
    view_ = view;
    const PeMessageInfo* info = pe_message_view_info(view);
    if (!info) {
        Clear();
        return;
    }
    conversation_ = info->conversation_count > 0;
    subject_ = Text(conversation_ ? info->conversation_subject : info->subject);
    summary_ = Text(info->conversation_line);
    // the frames of messages no longer open let go (after the new ones are in); their buttons made again for each one
    std::map<Key, Frame> kept;
    for (auto& [key, frame] : frames_) {
        DropButtons(frame);
    }
    std::vector<Row> rows;
    std::vector<Gap> gaps;
    std::vector<Item> items;
    // a message alone too is the core's one entry, its key 0, 0
    for (size_t place = 0; place < info->conversation_entry_count; place++) {
        const PeConversationEntry* given = pe_conversation_entry(view, place);
        if (!given) {
            continue;
        }
        Entry entry = Copy(*given);
        if (entry.hiddenBefore > 0) {
            gaps.push_back({entry.index, entry.hiddenText, {}});
            items.push_back({Item::GapItem, {0, 0}, gaps.size() - 1});
        }
        if (!entry.open) {
            rows.push_back({entry, {}});
            items.push_back({Item::RowItem, {0, 0}, rows.size() - 1});
            continue;
        }
        Key key{entry.folder, entry.uid};
        Frame frame;
        if (auto found = frames_.find(key); found != frames_.end()) {
            frame = std::move(found->second);
            frames_.erase(found);
        }
        PeMessageView* own = const_cast<PeMessageView*>(pe_conversation_entry_view(view, place));
        const PeMessageInfo* shown = pe_message_view_info(own);
        std::wstring document = shown ? Text(shown->document) : L"";
        std::wstring token = shown && shown->preview_token ? Text(shown->preview_token) : L"";
        bool allowed = entry.selected && pictures;
        // another document (the next message alone, its pictures now, built again, its previews under the new view's
        // token): loaded into the WebView2 there
        bool changed = document != frame.document || token != frame.token || allowed != frame.pictures;
        // its details; another message's (the next one alone) folded at first
        std::vector<std::pair<std::wstring, std::wstring>> details;
        for (size_t i = 0; const PeDetail* row = pe_message_view_detail(own, i); i++) {
            details.emplace_back(Text(row->label), Text(row->value));
        }
        if (details != frame.details) {
            frame.details = std::move(details);
            frame.expanded = false;
        }
        frame.entry = entry;
        frame.view = own;
        frame.document = std::move(document);
        frame.token = std::move(token);
        frame.pictures = allowed;
        if (frame.body && changed && shown) {
            LoadBody(frame, shown);
        }
        // a frame not selected names its files under its body; a click selects it, and its strip offers them
        frame.files.clear();
        for (size_t i = 0; !entry.selected && entry.attachments && shown && i < shown->attachment_count; i++) {
            if (const PeAttachment* file = pe_message_view_attachment(own, i)) {
                frame.files += (frame.files.empty() ? L"" : L", ") + Text(file->filename);
            }
        }
        // its buttons: Reply, Reply All, Forward and More; a draft's Edit and More
        struct ButtonOf {
            std::wstring label;
            WORD command;
            int icon;
        };
        std::vector<ButtonOf> buttons;
        if (entry.draft) {
            buttons.push_back({core::T(PE_TEXT_UI_CONVERSATION_EDIT), WORD{0}, ICON_MAIL_EDIT});
        } else {
            buttons.push_back({core::T(PE_TEXT_UI_TB_REPLY), WORD{IDM_REPLY}, ICON_ARROW_REPLY});
            buttons.push_back({core::T(PE_TEXT_UI_TB_REPLY_ALL), WORD{IDM_REPLY_ALL}, ICON_ARROW_REPLY_ALL});
            buttons.push_back({core::T(PE_TEXT_UI_TB_FORWARD), WORD{IDM_FORWARD}, ICON_ARROW_FORWARD});
        }
        buttons.push_back({core::T(PE_TEXT_UI_CONVERSATION_MORE) + L" \x25BE", WORD{1}, ICON_MORE_HORIZONTAL});
        for (auto& [label, command, icon] : buttons) {
            // icon buttons with the words a tooltip (and the button's name), as Windows 11's and new Outlook's, drawn flat
            // with the icon (WM_DRAWITEM), a tint under the mouse, as Windows 11's subtle buttons
            HWND button = CreateChild(hwnd_, L"BUTTON", label.c_str(), WS_TABSTOP | BS_OWNERDRAW, nextId_, {});
            SetPropW(button, kButtonIcon, reinterpret_cast<HANDLE>(static_cast<INT_PTR>(icon + 1)));
            look::TrackHover(button);
            tips_ = AddTip(tips_, hwnd_, button, label);
            frame.buttons.push_back({button, command});
            nextId_ = nextId_ >= 30000 ? 100 : nextId_ + 1;
        }
        kept.emplace(key, std::move(frame));
        items.push_back({Item::FrameItem, key, 0});
    }
    // what is shown taken in at once, so nothing drawn or laid out meanwhile finds a frame missing; the frames no
    // longer open let go after
    std::swap(frames_, kept);
    rows_ = std::move(rows);
    gaps_ = std::move(gaps);
    items_ = std::move(items);
    hot_ = -1;
    hotLine_.reset();
    for (auto& [key, frame] : kept) {
        LetGo(frame);
    }
    if (start) {
        scroll_ = 0;
    }
    Layout();
    if (start) {
        // the selected message at the top; the title kept in view when the message starts on the first screen
        if (Frame* selected = SelectedFrame()) {
            RECT client;
            GetClientRect(hwnd_, &client);
            ScrollTo(selected->rect.top < client.bottom ? 0 : selected->rect.top - Scale(kMargin));
        }
    }
    Live();
    InvalidateRect(hwnd_, nullptr, FALSE);
    if (std::find(g_stacks.begin(), g_stacks.end(), hwnd_) == g_stacks.end()) {
        g_stacks.push_back(hwnd_);
    }
    if (!g_hook) {
        g_hook = SetWindowsHookExW(WH_MOUSE_LL, MouseHook, GetModuleHandleW(nullptr), 0);
    }
}

void ConversationStack::Clear() {
    KillTimer(hwnd_, kMeasureTimer);
    for (auto& [key, frame] : frames_) {
        LetGo(frame);
        DropButtons(frame);
    }
    frames_.clear();
    rows_.clear();
    gaps_.clear();
    items_.clear();
    view_ = nullptr;
    conversation_ = false;
    scroll_ = 0;
    std::erase(g_stacks, hwnd_);
    if (g_stacks.empty() && g_hook) {
        UnhookWindowsHookEx(g_hook);
        g_hook = nullptr;
    }
}

void ConversationStack::Move(const RECT& bounds) {
    MoveWindow(hwnd_, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top, TRUE);
}

void ConversationStack::SetVisible(bool visible) {
    ShowWindow(hwnd_, visible ? SW_SHOW : SW_HIDE);
}

ConversationStack::Frame* ConversationStack::SelectedFrame() {
    for (auto& [key, frame] : frames_) {
        if (frame.entry.selected) {
            return &frame;
        }
    }
    return nullptr;
}

int64_t ConversationStack::TestPreviews(const std::wstring& query) {
    Frame* frame = SelectedFrame();
    if (!frame || !frame->body) {
        return -1;
    }
    // "placed": 1 when every frame's buttons and body stand where Paint draws its header and well, at the scroll of now
    if (query == L"placed") {
        auto top = [this](HWND child) {
            RECT r;
            GetWindowRect(child, &r);
            MapWindowPoints(nullptr, hwnd_, reinterpret_cast<POINT*>(&r), 2);
            return static_cast<int>(r.top);
        };
        for (auto& [key, each] : frames_) {
            // at the middle of its name's band, whatever its details under it
            int buttonTop = each.band + (Scale(kHeader) - Scale(kButtonHeight)) / 2 - scroll_;
            bool buttons = each.buttons.empty() || top(each.buttons.front().first) == buttonTop;
            RECT client;
            GetClientRect(hwnd_, &client);
            int seenTop = std::clamp(static_cast<int>(each.bodyRect.top) - scroll_, static_cast<int>(client.top), static_cast<int>(client.bottom));
            if (!buttons || (each.host && top(each.host) != seenTop)) {
                return 0;
            }
        }
        return 1;
    }
    int bodyTop = frame->bodyRect.top;
    if (query == L"scroll" || query.starts_with(L"scroll:")) {
        if (query.size() > 7) {
            ScrollTo(bodyTop + _wtoi(query.c_str() + 7));
        }
        return std::max(0, scroll_ - bodyTop) + 1;
    }
    // "tall": the body's height in pixels times 10, plus 1 when its document is taller than a body is made, so that
    // it scrolls by itself
    if (query == L"tall") {
        return static_cast<int64_t>(frame->height) * 10 + (frame->scrollsItself ? 1 : 0);
    }
    int64_t answer = frame->body->TestPreviews(query);
    bool point = answer > 0 && query != L"state" && query != L"overflow" && query != L"tiles" && query != L"inline" &&
                 !query.starts_with(L"text:") && !query.starts_with(L"part:") && !query.starts_with(L"partframe:") && query != L"menu";
    if (point) {
        POINT origin = {0, 0};
        ClientToScreen(hwnd_, &origin);
        if (!ScrolledInSight(static_cast<int>(answer % 100000) - origin.y)) {
            return -1;
        }
    }
    return answer;
}

bool ConversationStack::ScrolledInSight(int y) {
    RECT client;
    GetClientRect(hwnd_, &client);
    if (y >= Scale(8) && y <= client.bottom - Scale(8)) {
        return true;
    }
    ScrollTo(scroll_ + y - (client.bottom - client.top) / 2);
    return false;
}

Preview* ConversationStack::SelectedBody() {
    Frame* frame = SelectedFrame();
    return frame ? frame->body.get() : nullptr;
}

int ConversationStack::PictureLeft(int boxLeft) const {
    // in a conversation after the arrow, inside the room for the selected one's frame; alone at the margin, as the title
    return conversation_ ? boxLeft + Scale(kPad + 4 + kArrow + 2) : Scale(kMargin);
}

int ConversationStack::HeaderRight(int boxRight) const {
    return boxRight - (conversation_ ? Scale(kPad + 4) : Scale(kMargin));
}

void ConversationStack::Layout() {
    RECT client;
    GetClientRect(hwnd_, &client);
    int width = client.right - client.left;
    // a conversation's messages inside the margins; a message alone across the pane: its header, its body under it
    // from edge to edge
    int left = conversation_ ? Scale(kMargin) : 0;
    int inner = conversation_ ? std::max(0, width - 2 * Scale(kMargin)) : width;
    int pad = conversation_ ? Scale(kPad) : 0;
    int y = Scale(kMargin);
    // the title: the subject, and under it how many messages and who wrote
    HDC dc = GetDC(hwnd_);
    HGDIOBJ old = SelectObject(dc, title_);
    TEXTMETRICW metrics = {};
    GetTextMetricsW(dc, &metrics);
    int titleLine = metrics.tmHeight;
    SelectObject(dc, UiFont());
    GetTextMetricsW(dc, &metrics);
    SelectObject(dc, old);
    ReleaseDC(hwnd_, dc);
    titleHeight_ = titleLine + (summary_.empty() ? 0 : metrics.tmHeight + Scale(2));
    y += titleHeight_ + Scale(kSpacing);
    int boxTop = y;
    for (size_t i = 0; i < items_.size(); i++) {
        const Item& item = items_[i];
        switch (item.kind) {
        case Item::GapItem: {
            Gap& gap = gaps_[item.place];
            gap.rect = {left, y, left + inner, y + Scale(kGapRow)};
            y = gap.rect.bottom + Scale(kSpacing);
            break;
        }
        case Item::RowItem: {
            // rows next to each other touch: one card, as a list, a line between them
            Row& row = rows_[item.place];
            row.first = i == 0 || items_[i - 1].kind != Item::RowItem;
            row.last = i + 1 == items_.size() || items_[i + 1].kind != Item::RowItem;
            y += row.first ? kEdge : 0;
            boxTop = row.first ? y : boxTop;
            row.boxTop = boxTop;
            row.rect = {left + kEdge, y, left + inner - kEdge, y + Scale(kRow)};
            y = row.rect.bottom + (row.last ? kEdge + Scale(kSpacing) : 0);
            break;
        }
        case Item::FrameItem: {
            auto found = frames_.find(item.key);
            if (found == frames_.end()) {
                break;
            }
            Frame& frame = found->second;
            int top = y;
            frame.headerTop = top + pad;
            // the band of its name, under the line saying where it is filed
            frame.band = frame.headerTop + (frame.entry.foundIn.empty() ? 0 : Scale(kFoundIn));
            int band = frame.band;
            // its buttons at the right of its header
            int right = HeaderRight(left + inner);
            int buttonTop = band + (Scale(kHeader) - Scale(kButtonHeight)) / 2 - scroll_;
            for (auto it = frame.buttons.rbegin(); it != frame.buttons.rend(); ++it) {
                int buttonWidth = Scale(kButtonHeight + 9);
                right -= buttonWidth;
                MoveWindow(it->first, right, buttonTop, buttonWidth, Scale(kButtonHeight), TRUE);
                right -= Scale(4);
            }
            // the selected one's paper clip left of its buttons
            if (frame.entry.selected && hooks_.placeClip) {
                if (int clip = hooks_.placeClip(right, buttonTop + Scale(kButtonHeight) / 2); clip > 0) {
                    right -= clip + Scale(4);
                }
            }
            // the line under its sender, and its details under the band while open
            int textLeft = PictureLeft(left) + Scale(kFramePicture + 10);
            frame.header = band - frame.headerTop + Scale(kHeader) + LayoutDetails(frame, textLeft, right - Scale(8), HeaderRight(left + inner), band);
            int inside = frame.headerTop + frame.header;
            // the selected one's Reactions line under its header
            if (frame.entry.selected && hooks_.placeReactions) {
                inside += hooks_.placeReactions(textLeft, inside - scroll_, HeaderRight(left + inner) - textLeft);
            }
            // its files under its header, before its body, as Tab reaches them
            int stripLeft = conversation_ ? left + pad : Scale(kMargin);
            int stripRight = conversation_ ? left + inner - pad : width - Scale(kMargin);
            if (frame.entry.selected && hooks_.placeFiles) {
                int files = hooks_.placeFiles(stripLeft, inside - scroll_ + Scale(2), stripRight - stripLeft);
                if (files > 0) {
                    inside += files + Scale(6);
                }
            }
            // its body: in a conversation in its card; alone under the header's line, from edge to edge
            int edge = conversation_ ? kEdge : 1;
            int inset = conversation_ ? pad + kEdge : 0;
            int body = frame.height > 0 ? frame.height : Scale(kBodyDefault);
            frame.bodyRect = {left + inset, inside + edge, left + inner - inset, inside + edge + body};
            PlaceBody(frame, client);
            inside += edge + body + (conversation_ ? kEdge : 0);
            // a message not selected names its files under its body
            if (!frame.entry.selected && !frame.files.empty()) {
                inside += Scale(kFoundIn + 2);
            }
            // a card's body ends with the document's own margin: the card's padding is above its header only
            frame.rect = {left, top, left + inner, inside + (conversation_ ? Scale(2) : pad)};
            y = frame.rect.bottom + Scale(kSpacing);
            break;
        }
        }
    }
    // a message alone ends at its body's end (the white under it is the pane's own)
    total_ = conversation_ ? y + Scale(kMargin) : y - Scale(kSpacing);
    SCROLLINFO scroll = {sizeof(scroll), SIF_RANGE | SIF_PAGE | SIF_POS};
    scroll.nMin = 0;
    scroll.nMax = std::max(0, total_ - 1);
    scroll.nPage = static_cast<UINT>(std::max(0L, client.bottom - client.top));
    // shorter now (a message folded, the conversation shown again): scrolled less, and the windows placed above at the
    // old place placed again, or they stand apart from what Paint draws; the height does not depend on it, so once
    if (int most = std::max(0, total_ - static_cast<int>(scroll.nPage)); scroll_ > most) {
        scroll_ = most;
        Layout();
        return;
    }
    scroll.nPos = scroll_;
    SetScrollInfo(hwnd_, SB_VERT, &scroll, TRUE);
}

void ConversationStack::PlaceBody(Frame& frame, const RECT& client) {
    if (!frame.host) {
        return;
    }
    // where the whole body is now, and the part of it in the pane: no window of it reaches past the pane's edges
    RECT whole = frame.bodyRect;
    OffsetRect(&whole, 0, -scroll_);
    RECT seen = whole;
    seen.top = std::clamp(whole.top, client.top, client.bottom);
    seen.bottom = std::clamp(whole.bottom, seen.top, client.bottom);
    int width = std::max(0, static_cast<int>(whole.right - whole.left));
    frame.inSight = seen.bottom - seen.top;
    MoveWindow(frame.host, seen.left, seen.top, width, frame.inSight, TRUE);
    if (!frame.body) {
        return;
    }
    frame.body->Resize({0, 0, width, frame.inSight});
    // the part above the pane's top scrolled out of its window; a body that scrolls by itself keeps its own scroll
    if (int above = seen.top - whole.top; !frame.scrollsItself && above != frame.scrolled) {
        frame.scrolled = above;
        frame.body->ScrollDocument(above);
    }
}

std::wstring ConversationStack::LineWords(const Frame& frame) const {
    if (frame.expanded && !frame.details.empty()) {
        return core::T(PE_TEXT_UI_CONVERSATION_HIDE_DETAILS);
    }
    std::wstring words = frame.entry.to;
    if (!frame.entry.when.empty()) {
        words += (words.empty() ? L"" : L" \x00B7 ") + frame.entry.when;
    }
    return words;
}

int ConversationStack::LayoutDetails(Frame& frame, int textLeft, int lineRight, int rowsRight, int band) {
    HDC dc = GetDC(hwnd_);
    HGDIOBJ old = SelectObject(dc, UiFont());
    // the line: as wide as its words and the triangle after them, within its room
    int lineHeight = Scale(kHeader) / 2 - Scale(4);
    int words = LineWidth(dc, UiFont(), LineWords(frame));
    int glyph = frame.details.empty() ? 0 : Scale(kGlyph);
    frame.cut = !frame.expanded && words + glyph > lineRight - textLeft;
    int lineTop = band + Scale(4) + lineHeight;
    frame.line = {textLeft, lineTop, std::max(textLeft, std::min(lineRight, textLeft + words + glyph)), lineTop + lineHeight + Scale(2)};
    frame.detailRects.clear();
    int height = 0;
    if (frame.expanded && !frame.details.empty()) {
        // the labels in a column as wide as the widest, the values after it, each wrapped to the room it has
        frame.labelWidth = 0;
        for (const auto& [label, value] : frame.details) {
            frame.labelWidth = std::max(frame.labelWidth, LineWidth(dc, UiFont(), label));
        }
        int valueLeft = textLeft + frame.labelWidth + Scale(10);
        int y = band + Scale(kHeader);
        for (const auto& [label, value] : frame.details) {
            RECT box = {valueLeft, y, std::max(valueLeft + Scale(40), rowsRight), y};
            DrawTextW(dc, value.c_str(), static_cast<int>(value.size()), &box, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
            box.right = std::max(valueLeft + Scale(40), rowsRight);
            frame.detailRects.push_back(box);
            y = box.bottom + Scale(3);
        }
        height = y - (band + Scale(kHeader)) + Scale(5);
    }
    SelectObject(dc, old);
    ReleaseDC(hwnd_, dc);
    return height;
}

ConversationStack::Frame* ConversationStack::LineAt(POINT point) {
    POINT at = {point.x, point.y + scroll_};
    for (auto& [key, frame] : frames_) {
        if (!frame.details.empty() && PtInRect(&frame.line, at)) {
            return &frame;
        }
    }
    return nullptr;
}

bool ConversationStack::CopyDetail(POINT screen) {
    POINT point = screen;
    ScreenToClient(hwnd_, &point);
    point.y += scroll_;
    for (auto& [key, frame] : frames_) {
        for (size_t i = 0; i < frame.detailRects.size(); i++) {
            RECT row = frame.detailRects[i];
            row.left = frame.line.left;
            if (!PtInRect(&row, point)) {
                continue;
            }
            HMENU menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, core::T(PE_TEXT_UI_BUTTON_COPY).c_str());
            UINT chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, screen.x, screen.y, 0, hwnd_, nullptr);
            DestroyMenu(menu);
            if (chosen == 1) {
                CopyText(hwnd_, frame.details[i].second);
            }
            return true;
        }
    }
    return false;
}

void ConversationStack::PlaceChildren() {
    Layout();
    // the frames and their buttons drawn again together, so nothing is left where a button was before (the bodies'
    // WebView2 windows are not touched: they draw themselves)
    InvalidateRect(hwnd_, nullptr, FALSE);
    for (auto& [key, frame] : frames_) {
        for (auto& [button, command] : frame.buttons) {
            InvalidateRect(button, nullptr, TRUE);
        }
    }
}

void ConversationStack::ScrollTo(int y) {
    RECT client;
    GetClientRect(hwnd_, &client);
    int most = std::max(0, total_ - static_cast<int>(client.bottom - client.top));
    int to = std::clamp(y, 0, most);
    if (to == scroll_) {
        return;
    }
    scroll_ = to;
    PlaceChildren();
    Live();
    UpdateWindow(hwnd_);
}

void ConversationStack::Live() {
    RECT client;
    GetClientRect(hwnd_, &client);
    int page = std::max(400, static_cast<int>(client.bottom - client.top));
    int top = scroll_ - 2 * page, bottom = scroll_ + 3 * page;
    bool made = false;
    for (auto& [key, frame] : frames_) {
        bool soon = frame.entry.selected || (frame.rect.bottom >= top && frame.rect.top <= bottom);
        if (soon && !frame.body) {
            MakeBody(frame);
            made = true;
        } else if (!soon && frame.body) {
            LetGo(frame);
        }
    }
    if (made) {
        Layout();
    }
}

void ConversationStack::MakeBody(Frame& frame) {
    const PeMessageInfo* info = pe_message_view_info(frame.view);
    if (!info) {
        return;
    }
    if (!spares_.empty()) {
        // a body let go before, its window shown again where Layout places it
        frame.host = spares_.back().host;
        frame.body = std::move(spares_.back().body);
        spares_.pop_back();
        SetWindowTextW(frame.host, L"");
        ShowWindow(frame.host, SW_SHOWNA);
        // its WebView2 too, hidden when it was let go (or made hidden, if it came after): once the stack is done
        ShowBodiesLater();
    } else {
        frame.host = CreateChild(hwnd_, L"STATIC", nullptr, WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, {});
        frame.body = std::make_unique<Preview>();
        frame.body->InStack();
        frame.body->ServePreviews(core_);
        // Alt and a letter from the message reach its window's buttons (the security bar's Details), as from the pane's
        frame.body->TakeMnemonics();
        HWND host = frame.host;
        frame.body->Create(host, [host](const std::wstring& error) { SetWindowTextW(host, error.c_str()); }, GetAncestor(hwnd_, GA_ROOT),
                           hooks_.findTimer);
        if (hooks_.links) {
            frame.body->SetLinks(hooks_.links);
        }
        if (hooks_.keys) {
            frame.body->SetKeys(hooks_.keys);
        }
    }
    // a click in the body (it takes the keyboard): its message selected
    Key key{frame.entry.folder, frame.entry.uid};
    frame.body->OnFocus([this, key]() {
        auto found = frames_.find(key);
        if (found != frames_.end() && !found->second.entry.selected && hooks_.click) {
            size_t index = found->second.entry.index;
            // after the WebView2's event
            PostMessageW(hwnd_, WM_COMMAND, MAKEWPARAM(0, 0), static_cast<LPARAM>(index) + 1);
        }
    });
    // View > Text Size: its height changes with it
    frame.body->OnZoom([this, key]() {
        if (auto found = frames_.find(key); found != frames_.end()) {
            Unsettle(found->second);
        }
    });
    LoadBody(frame, info);
}

void ConversationStack::LoadBody(Frame& frame, const PeMessageInfo* info) {
    std::vector<std::string> parts;
    for (size_t i = 0; i < info->part_count; i++) {
        const char* part = pe_message_view_part(frame.view, i);
        parts.emplace_back(part ? part : "");
    }
    frame.body->Show(frame.document, frame.pictures || info->pictures_loaded, std::move(parts), info->preview_token);
    // the new document scrolled to the part in sight once it is loaded (Preview keeps the scroll for it), and measured
    // anew whether it scrolls by itself
    frame.scrolled = -1;
    frame.scrollsItself = false;
    Unsettle(frame);
}

void ConversationStack::Unsettle(Frame& frame) {
    frame.measured = 0;
    frame.steady = 0;
    frame.settled = false;
    SetTimer(hwnd_, kMeasureTimer, 400, nullptr);
}

void ConversationStack::DropButtons(Frame& frame) {
    // out of the stack's one tooltip too: a tooltip of each button's own would stay until the stack goes, four windows
    // for every message shown
    for (auto& [button, command] : frame.buttons) {
        RemoveTip(tips_, hwnd_, button);
        DestroyWindow(button);
    }
    frame.buttons.clear();
}

void ConversationStack::LetGo(Frame& frame) {
    if (!frame.body || !frame.host) {
        return;
    }
    // kept for the next body (spares_): out of sight, its document and pictures let go, nothing it says reaching the
    // frame it showed
    ShowWindow(frame.host, SW_HIDE);
    frame.body->OnFocus(nullptr);
    frame.body->OnZoom(nullptr);
    frame.body->Clear();
    spares_.push_back({std::exchange(frame.host, nullptr), std::move(frame.body)});
    ShowBodiesLater();
}

void ConversationStack::ShowBodiesLater() {
    // a WebView2 told to show or hide may run messages before it returns (WM_SIZE, a click, the list's next message),
    // which make and let go bodies and change frames_: never from inside Live's loop or MakeBody, once after them
    if (!showBodiesPosted_) {
        showBodiesPosted_ = PostMessageW(hwnd_, kShowBodies, 0, 0) != FALSE;
    }
}

void ConversationStack::ShowBodies() {
    showBodiesPosted_ = false;
    // each body's WebView2 shown as its window is: the frames' shown, the spares' hidden. The bodies are never freed
    // while the stack lives, so the list taken first stays good while each is told; a change meanwhile posts again
    std::vector<std::pair<Preview*, bool>> bodies;
    for (auto& [key, frame] : frames_) {
        if (frame.body) {
            bodies.emplace_back(frame.body.get(), true);
        }
    }
    for (auto& spare : spares_) {
        if (spare.body) {
            bodies.emplace_back(spare.body.get(), false);
        }
    }
    for (auto [body, visible] : bodies) {
        body->SetVisible(visible);
    }
}

void ConversationStack::MeasureBodies() {
    bool measuring = false;
    for (auto& [key, frame] : frames_) {
        if (!frame.body || frame.settled) {
            continue;
        }
        // every tick while its pictures arrive, then every 5th, until its height stays the same a while (a body whose
        // readings never come, its WebView2 not made, given up after a minute)
        int tick = frame.measured++;
        if (tick >= kGiveUpTicks) {
            frame.settled = true;
            continue;
        }
        measuring = true;
        bool slow = tick >= kFastTicks;
        if (slow && tick % kSlowEvery != 0) {
            continue;
        }
        Key at = key;
        frame.body->MeasureHeight([this, at, slow](int pixels, bool scrollsItself, bool windowTall) {
            auto found = frames_.find(at);
            if (found == frames_.end()) {
                return;
            }
            Frame& measured = found->second;
            // a document as tall as its window says nothing of its height while the window holds only the part in sight
            if (windowTall && measured.inSight < (measured.height > 0 ? measured.height : Scale(kBodyDefault))) {
                return;
            }
            if (scrollsItself && !measured.scrollsItself && measured.body) {
                measured.body->ScrollsItself();
            }
            measured.scrollsItself = scrollsItself;
            // as tall as its document (its own 8 pixel margins), so a short message's card has the same room under
            // its words as over its header; the floor only keeps an empty document visible
            int height = std::max(Scale(24), pixels);
            if (std::abs(height - measured.height) < 2) {
                measured.settled = slow && ++measured.steady >= kSteadyReadings;
                return;
            }
            measured.steady = 0;
            measured.height = height;
            // the heights read in one tick laid out once
            if (!std::exchange(placePosted_, true)) {
                PostMessageW(hwnd_, kPlace, 0, 0);
            }
        });
    }
    if (!measuring) {
        KillTimer(hwnd_, kMeasureTimer);
    }
}

const ConversationStack::Entry* ConversationStack::Hit(POINT point, bool* arrow, bool* gap) {
    int y = point.y + scroll_;
    if (arrow) {
        *arrow = false;
    }
    if (gap) {
        *gap = false;
    }
    for (const Gap& g : gaps_) {
        if (y >= g.rect.top && y < g.rect.bottom) {
            if (gap) {
                *gap = true;
            }
            static Entry entry;
            entry.index = g.index;
            return &entry;
        }
    }
    for (const Row& row : rows_) {
        if (y >= row.rect.top && y < row.rect.bottom && point.x >= row.rect.left && point.x < row.rect.right) {
            if (arrow) {
                *arrow = point.x < row.rect.left + Scale(kArrow + 4);
            }
            return &row.entry;
        }
    }
    for (const auto& [key, frame] : frames_) {
        if (y >= frame.rect.top && y < frame.rect.bottom && point.x >= frame.rect.left && point.x < frame.rect.right) {
            if (arrow) {
                *arrow = y < frame.band + Scale(kHeader) && point.x < PictureLeft(frame.rect.left);
            }
            return &frame.entry;
        }
    }
    return nullptr;
}

void ConversationStack::Click(POINT point, bool twice) {
    // the line under a sender: its details open or folded; the second click of a double-click folds them back as they
    // were and opens the message's window, as on the rest of the header
    if (Frame* frame = LineAt(point)) {
        frame->expanded = !frame->expanded;
        Entry entry = frame->entry;
        PlaceChildren();
        Live();
        if (twice && hooks_.openWindow) {
            hooks_.openWindow(entry.folder, entry.uid);
        } else if (!entry.selected && conversation_ && hooks_.click) {
            hooks_.click(PE_CONVERSATION_CLICK_SELECT, entry.index);
        }
        return;
    }
    bool arrow = false, gap = false;
    const Entry* entry = Hit(point, &arrow, &gap);
    if (!entry || !hooks_.click) {
        return;
    }
    if (gap) {
        hooks_.click(PE_CONVERSATION_CLICK_SHOW_MIDDLE, entry->index);
        return;
    }
    if (twice && hooks_.openWindow) {
        hooks_.openWindow(entry->folder, entry->uid);
        return;
    }
    // a message alone has no arrow
    if (arrow && conversation_) {
        hooks_.click(PE_CONVERSATION_CLICK_TOGGLE, entry->index);
    } else if (!entry->selected && conversation_) {
        hooks_.click(PE_CONVERSATION_CLICK_SELECT, entry->index);
    }
}

void ConversationStack::SetSelectedPicture(HBITMAP bitmap, int size) {
    selectedPicture_ = bitmap;
    selectedPictureSize_ = size;
    InvalidateRect(hwnd_, nullptr, FALSE);
}

void ConversationStack::InvalidateLine(const std::optional<Key>& key) {
    if (auto found = key ? frames_.find(*key) : frames_.end(); found != frames_.end()) {
        RECT box = found->second.line;
        OffsetRect(&box, 0, -scroll_);
        InvalidateRect(hwnd_, &box, FALSE);
    }
}

void ConversationStack::InvalidateRow(int row) {
    if (row < 0 || static_cast<size_t>(row) >= rows_.size()) {
        return;
    }
    RECT box = rows_[row].rect;
    OffsetRect(&box, 0, -scroll_);
    InvalidateRect(hwnd_, &box, FALSE);
}

void ConversationStack::PaintPicture(HDC dc, const RECT& box, const Entry& entry) {
    int size = box.right - box.left;
    // a circle on the window's color, as Windows 11's (and the Mac's and Linux's) contacts
    COLORREF around = look::Color(look::Role::Window);
    if (entry.selected && selectedPicture_ && selectedPictureSize_ > 0) {
        if (!pictureDc_) {
            pictureDc_ = CreateCompatibleDC(dc);
        }
        HGDIOBJ old = SelectObject(pictureDc_, selectedPicture_);
        BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
        AlphaBlend(dc, box.left, box.top, size, size, pictureDc_, 0, 0, selectedPictureSize_, selectedPictureSize_, blend);
        SelectObject(pictureDc_, old);
        look::CircleOff(dc, box, around);
        return;
    }
    // else its picture, or the initials, quiet, a shade off the white, as the list draws them
    DrawSenderPicture(dc, box, pictures_->Get(entry.picture, size), pictureDc_, entry.initials, bold_, look::Color(look::Role::Initials),
                      look::Color(look::Role::GrayText));
    look::CircleOff(dc, box, around);
}

void ConversationStack::PaintRow(HDC dc, const Row& row, int offset) {
    RECT box = row.rect;
    OffsetRect(&box, 0, -offset);
    // a line between the rows of a card (Paint draws its line); the row under the mouse a shade of gray, no accent
    bool hot = hot_ >= 0 && static_cast<size_t>(hot_) < rows_.size() && &rows_[hot_] == &row;
    SetDCBrushColor(dc, look::Color(hot ? look::Role::HotRow : look::Role::Well));
    FillRect(dc, &box, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    if (!row.first) {
        RECT line = {box.left, box.top, box.right, box.top + 1};
        FillRect(dc, &line, look::Brush(look::Role::Divider));
    }
    const Entry& entry = row.entry;
    int x = box.left + Scale(4);
    // the arrow: folded
    DrawMarlettGlyph(dc, {x, box.top, x + Scale(kArrow), box.bottom}, L'4', Scale(12), look::Color(look::Role::GrayText));
    x += Scale(kArrow + 2);
    int picture = Scale(kRowPicture);
    PaintPicture(dc, {x, box.top + (box.bottom - box.top - picture) / 2, x + picture, box.top + (box.bottom - box.top - picture) / 2 + picture},
                 entry);
    x += picture + Scale(8);
    // the date at the right
    std::wstring date = entry.date > 0 ? ListDate(entry.date) : L"";
    HGDIOBJ old = SelectObject(dc, UiFont());
    int dateWidth = LineWidth(dc, UiFont(), date);
    int right = box.right - Scale(8) - dateWidth;
    SetTextColor(dc, look::Color(look::Role::GrayText));
    DrawLine(dc, date, {right, box.top, box.right - Scale(8), box.bottom}, DT_LEFT);
    right -= Scale(10);
    // the paper clip and the reactions before the date
    if (!entry.reactions.empty()) {
        int reactionsWidth = LineWidth(dc, UiFont(), entry.reactions);
        DrawLine(dc, entry.reactions, {right - reactionsWidth, box.top, right, box.bottom}, DT_LEFT);
        right -= reactionsWidth + Scale(8);
    }
    if (entry.attachments) {
        std::wstring clip = L"\U0001F4CE";
        int clipWidth = LineWidth(dc, UiFont(), clip);
        DrawLine(dc, clip, {right - clipWidth, box.top, right, box.bottom}, DT_LEFT);
        right -= clipWidth + Scale(8);
    }
    // the sender, bold while unread; where it is filed and its state; its first words
    HFONT nameFont = entry.unread ? bold_ : UiFont();
    SelectObject(dc, nameFont);
    SetTextColor(dc, look::Color(look::Role::Text));
    int nameWidth = std::min(LineWidth(dc, nameFont, entry.from), std::max(0, (right - x) / 2));
    DrawLine(dc, entry.from, {x, box.top, x + nameWidth, box.bottom}, DT_LEFT | DT_END_ELLIPSIS);
    x += nameWidth + Scale(10);
    SelectObject(dc, UiFont());
    SetTextColor(dc, look::Color(look::Role::GrayText));
    for (const std::wstring& chip : {entry.inFolder, entry.note}) {
        if (chip.empty() || x >= right) {
            continue;
        }
        std::wstring words = L"[" + chip + L"]";
        int chipWidth = std::min(LineWidth(dc, UiFont(), words), right - x);
        DrawLine(dc, words, {x, box.top, x + chipWidth, box.bottom}, DT_LEFT | DT_END_ELLIPSIS);
        x += chipWidth + Scale(8);
    }
    if (x < right) {
        DrawLine(dc, entry.words, {x, box.top, right, box.bottom}, DT_LEFT | DT_END_ELLIPSIS);
    }
    SelectObject(dc, old);
}

void ConversationStack::PaintFrame(HDC dc, const Frame& frame, int offset) {
    RECT box = frame.rect;
    OffsetRect(&box, 0, -offset);
    bool selected = frame.entry.selected;
    // a conversation's messages cards of one line on the window's color, the selected one's line the accent, each body
    // in its card; a message alone its header over its body, a line between them
    if (conversation_) {
        HGDIOBJ brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        HGDIOBJ pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, look::Color(selected ? look::Role::Accent : look::Role::Line));
        RoundRect(dc, box.left, box.top, box.right, box.bottom, Scale(8), Scale(8));
        SelectObject(dc, pen);
        SelectObject(dc, brush);
    }
    RECT body = frame.bodyRect;
    OffsetRect(&body, 0, -offset);
    if (conversation_) {
        // white where no body window is yet (one let go far from what is seen draws nothing)
        if (!frame.host) {
            FillRect(dc, &body, look::Brush(look::Role::Well));
        }
    } else {
        RECT line = {box.left, body.top - 1, box.right, body.top};
        FillRect(dc, &line, look::Brush(look::Role::Line));
    }
    const Entry& entry = frame.entry;
    int top = frame.headerTop - offset;
    HGDIOBJ old = SelectObject(dc, UiFont());
    SetBkMode(dc, TRANSPARENT);
    if (!entry.foundIn.empty()) {
        SetTextColor(dc, look::Color(look::Role::GrayText));
        DrawLine(dc, entry.foundIn, {PictureLeft(box.left), top + Scale(2), HeaderRight(box.right), top + Scale(kFoundIn)},
                 DT_LEFT | DT_END_ELLIPSIS);
        top += Scale(kFoundIn);
    }
    int x = PictureLeft(box.left);
    if (conversation_) {
        DrawMarlettGlyph(dc, {x - Scale(kArrow + 2), top, x - Scale(2), top + Scale(kHeader)}, L'6', Scale(12), look::Color(look::Role::FaceText));
    }
    int picture = Scale(kFramePicture);
    int pictureTop = top + (Scale(kHeader) - picture) / 2;
    PaintPicture(dc, {x, pictureTop, x + picture, pictureTop + picture}, entry);
    x += picture + Scale(10);
    // the room left of its buttons
    int right = HeaderRight(box.right);
    for (const auto& [button, command] : frame.buttons) {
        RECT place;
        GetWindowRect(button, &place);
        MapWindowPoints(nullptr, hwnd_, reinterpret_cast<POINT*>(&place), 2);
        right = std::min(right, static_cast<int>(place.left) - Scale(8));
    }
    int lineHeight = Scale(kHeader) / 2 - Scale(4);
    SelectObject(dc, bold_);
    SetTextColor(dc, look::Color(look::Role::FaceText));
    DrawLine(dc, entry.from, {x, top + Scale(4), right, top + Scale(4) + lineHeight}, DT_LEFT | DT_END_ELLIPSIS);
    // the line under the sender, underlined under the mouse as a link, a triangle after it saying it opens; its
    // details under the band while open, the labels gray in a column before the values
    bool hot = hotLine_ == Key{entry.folder, entry.uid};
    HFONT lineFont = hot ? underline_ : UiFont();
    SelectObject(dc, lineFont);
    SetTextColor(dc, look::Color(look::Role::GrayText));
    RECT lineBox = frame.line;
    OffsetRect(&lineBox, 0, -offset);
    lineBox.right = std::min(static_cast<int>(lineBox.right), right);
    int glyph = frame.details.empty() ? 0 : Scale(kGlyph);
    DrawLine(dc, LineWords(frame), {lineBox.left, lineBox.top, std::max(static_cast<int>(lineBox.left), static_cast<int>(lineBox.right) - glyph), lineBox.bottom},
             DT_LEFT | DT_END_ELLIPSIS);
    if (glyph > 0) {
        DrawMarlettGlyph(dc, {lineBox.right - glyph, lineBox.top, lineBox.right, lineBox.bottom}, frame.expanded ? L'5' : L'6', Scale(9),
                         look::Color(look::Role::GrayText));
    }
    SelectObject(dc, UiFont());
    // the rows Layout placed: none while folded
    for (size_t i = 0; i < frame.detailRects.size(); i++) {
        RECT value = frame.detailRects[i];
        OffsetRect(&value, 0, -offset);
        RECT label = {lineBox.left, value.top, lineBox.left + frame.labelWidth, value.bottom};
        SetTextColor(dc, look::Color(look::Role::GrayText));
        const std::wstring& name = frame.details[i].first;
        DrawTextW(dc, name.c_str(), static_cast<int>(name.size()), &label, DT_RIGHT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX);
        SetTextColor(dc, look::Color(look::Role::FaceText));
        const std::wstring& words = frame.details[i].second;
        DrawTextW(dc, words.c_str(), static_cast<int>(words.size()), &value, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
    }
    // a frame not selected names its files under its body; a click selects it, and its strip offers them
    if (!selected && !frame.files.empty()) {
        int line = body.bottom + (conversation_ ? kEdge : 0) + Scale(2);
        DrawLine(dc, L"\U0001F4CE " + frame.files, {body.left + Scale(2), line, body.right, line + Scale(kFoundIn)}, DT_LEFT | DT_END_ELLIPSIS);
    }
    SelectObject(dc, old);
}

void ConversationStack::Paint(HDC target, const RECT& dirty) {
    RECT client;
    GetClientRect(hwnd_, &client);
    // drawn off screen first, so scrolling does not flicker
    HDC dc = CreateCompatibleDC(target);
    HBITMAP bitmap = CreateCompatibleBitmap(target, client.right, client.bottom);
    HGDIOBJ oldBitmap = SelectObject(dc, bitmap);
    // the window's color, the messages' cards on it; under a message alone its body's white to the bottom
    FillRect(dc, &client, look::Brush(look::Role::Window));
    if (!conversation_ && !frames_.empty()) {
        const Frame& alone = frames_.begin()->second;
        RECT white = {0, alone.bodyRect.top - scroll_, client.right, client.bottom};
        FillRect(dc, &white, look::Brush(look::Role::Window));
    }
    SetBkMode(dc, TRANSPARENT);
    int left = Scale(kMargin), right = client.right - Scale(kMargin);
    int y = Scale(kMargin) - scroll_;
    HGDIOBJ old = SelectObject(dc, title_);
    SetTextColor(dc, look::Color(look::Role::FaceText));
    TEXTMETRICW metrics = {};
    GetTextMetricsW(dc, &metrics);
    DrawLine(dc, subject_, {left, y, right, y + metrics.tmHeight}, DT_LEFT | DT_END_ELLIPSIS);
    y += metrics.tmHeight + Scale(2);
    SelectObject(dc, UiFont());
    GetTextMetricsW(dc, &metrics);
    SetTextColor(dc, look::Color(look::Role::GrayText));
    DrawLine(dc, summary_, {left, y, right, y + metrics.tmHeight}, DT_LEFT | DT_END_ELLIPSIS);
    for (size_t i = 0; i < items_.size(); i++) {
        const Item& item = items_[i];
        switch (item.kind) {
        case Item::GapItem: {
            // "n more messages" between two etched lines
            const Gap& gap = gaps_[item.place];
            RECT box = gap.rect;
            OffsetRect(&box, 0, -scroll_);
            SetTextColor(dc, look::Color(look::Role::Accent));
            DrawLine(dc, gap.words, box, DT_CENTER);
            int words = LineWidth(dc, UiFont(), gap.words);
            int middle = (box.top + box.bottom) / 2;
            RECT before = {box.left, middle, (box.left + box.right - words) / 2 - Scale(8), middle + kEdge};
            RECT after = {(box.left + box.right + words) / 2 + Scale(8), middle, box.right, middle + kEdge};
            look::Frame(dc, before, look::Edge::Rule);
            look::Frame(dc, after, look::Edge::Rule);
            break;
        }
        case Item::RowItem: {
            // the rows next to each other one card, as a list
            const Row& row = rows_[item.place];
            if (row.last) {
                RECT well = {row.rect.left - kEdge, row.boxTop - kEdge - scroll_, row.rect.right + kEdge, row.rect.bottom + kEdge - scroll_};
                look::Frame(dc, well, look::Edge::Sunken);
            }
            PaintRow(dc, row, scroll_);
            break;
        }
        case Item::FrameItem:
            if (auto found = frames_.find(item.key); found != frames_.end()) {
                PaintFrame(dc, found->second, scroll_);
            }
            break;
        }
    }
    SelectObject(dc, old);
    BitBlt(target, dirty.left, dirty.top, dirty.right - dirty.left, dirty.bottom - dirty.top, dc, dirty.left, dirty.top, SRCCOPY);
    SelectObject(dc, oldBitmap);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

void ConversationStack::PictureReady(uint64_t request) {
    if (pictures_->Ready(request)) {
        InvalidateRect(hwnd_, nullptr, FALSE);
    }
}

LRESULT CALLBACK ConversationStack::MouseHook(int code, WPARAM wParam, LPARAM lParam) {
    if (code == HC_ACTION && (wParam == WM_MOUSEWHEEL || wParam == WM_LBUTTONUP)) {
        const auto* mouse = reinterpret_cast<const MSLLHOOKSTRUCT*>(lParam);
        for (HWND stack : g_stacks) {
            if (!IsWindowVisible(stack) || GetForegroundWindow() != GetAncestor(stack, GA_ROOT)) {
                continue;
            }
            RECT place;
            GetWindowRect(stack, &place);
            HWND under = WindowFromPoint(mouse->pt);
            if (!PtInRect(&place, mouse->pt) || !under || (under != stack && !IsChild(stack, under))) {
                continue;
            }
            // a click: the body under it measured again, the click its own
            if (wParam == WM_LBUTTONUP) {
                PostMessageW(stack, kClicked, 0, reinterpret_cast<LPARAM>(under));
                break;
            }
            // over the stack, its bodies too (WebView2's windows are its children): the stack scrolls, not a body, but
            // for one taller than a body is made
            auto* shown = reinterpret_cast<ConversationStack*>(GetWindowLongPtrW(stack, GWLP_USERDATA));
            if (GetAsyncKeyState(VK_CONTROL) >= 0 && !(shown && shown->ScrollsItself(under))) {
                PostMessageW(stack, kWheel, static_cast<WPARAM>(static_cast<short>(HIWORD(mouse->mouseData))), 0);
                return 1;
            }
            break;
        }
    }
    return CallNextHookEx(g_hook, code, wParam, lParam);
}

bool ConversationStack::ScrollsItself(HWND under) const {
    return std::any_of(frames_.begin(), frames_.end(), [under](const auto& entry) {
        const Frame& frame = entry.second;
        return frame.scrollsItself && frame.host && (under == frame.host || IsChild(frame.host, under));
    });
}

LRESULT CALLBACK ConversationStack::Proc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam) {
    ConversationStack* stack = reinterpret_cast<ConversationStack*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    if (message == WM_NCCREATE) {
        stack = static_cast<ConversationStack*>(reinterpret_cast<CREATESTRUCTW*>(lParam)->lpCreateParams);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(stack));
        stack->hwnd_ = hwnd;
    }
    return stack ? stack->Handle(message, wParam, lParam) : DefWindowProcW(hwnd, message, wParam, lParam);
}

LRESULT ConversationStack::Handle(UINT message, WPARAM wParam, LPARAM lParam) {
    switch (message) {
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd_, &paint);
        Paint(dc, paint.rcPaint);
        EndPaint(hwnd_, &paint);
        return 0;
    }
    case WM_ERASEBKGND:
        // a flat toolbar of ours (the paper clip) asks for what is behind it with its own DC, its origin moved to ours;
        // the stack's own background is drawn in WM_PAINT
        if (auto dc = reinterpret_cast<HDC>(wParam); WindowFromDC(dc) != hwnd_) {
            RECT behind;
            GetClipBox(dc, &behind);
            Paint(dc, behind);
        }
        return 1;
    case WM_SIZE:
        PlaceChildren();
        Live();
        // the bodies as wide as the stack: their heights change with it
        if (int width = LOWORD(lParam); width != width_) {
            width_ = width;
            for (auto& [key, frame] : frames_) {
                if (frame.body) {
                    Unsettle(frame);
                }
            }
        }
        return 0;
    case WM_VSCROLL: {
        SCROLLINFO info = {sizeof(info), SIF_ALL};
        GetScrollInfo(hwnd_, SB_VERT, &info);
        int line = Scale(kRow), page = static_cast<int>(info.nPage);
        int to = scroll_;
        switch (LOWORD(wParam)) {
        case SB_LINEUP: to -= line; break;
        case SB_LINEDOWN: to += line; break;
        case SB_PAGEUP: to -= page; break;
        case SB_PAGEDOWN: to += page; break;
        case SB_THUMBTRACK:
        case SB_THUMBPOSITION: to = info.nTrackPos; break;
        case SB_TOP: to = 0; break;
        case SB_BOTTOM: to = total_; break;
        default: break;
        }
        ScrollTo(to);
        return 0;
    }
    case WM_MOUSEWHEEL:
    case kWheel: {
        int delta = message == kWheel ? static_cast<int>(static_cast<short>(wParam)) : GET_WHEEL_DELTA_WPARAM(wParam);
        UINT lines = 3;
        SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &lines, 0);
        ScrollTo(scroll_ - delta * static_cast<int>(lines) * Scale(16) / WHEEL_DELTA);
        return 0;
    }
    case WM_LBUTTONDOWN:
        SetFocus(hwnd_);
        Click({GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)}, false);
        return 0;
    case WM_LBUTTONDBLCLK:
        Click({GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)}, true);
        return 0;
    case WM_MOUSEMOVE: {
        // the line under a sender, underlined under the mouse
        std::optional<Key> line;
        if (Frame* frame = LineAt({GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)})) {
            line = Key{frame->entry.folder, frame->entry.uid};
        }
        if (line != hotLine_) {
            InvalidateLine(std::exchange(hotLine_, line));
            InvalidateLine(hotLine_);
            TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE, hwnd_, 0};
            TrackMouseEvent(&track);
        }
        int y = GET_Y_LPARAM(lParam) + scroll_, hot = -1;
        for (size_t i = 0; i < rows_.size(); i++) {
            if (y >= rows_[i].rect.top && y < rows_[i].rect.bottom) {
                hot = static_cast<int>(i);
            }
        }
        if (hot != hot_) {
            InvalidateRow(std::exchange(hot_, hot));
            InvalidateRow(hot_);
            TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE, hwnd_, 0};
            TrackMouseEvent(&track);
        }
        return 0;
    }
    case WM_MOUSELEAVE:
        InvalidateRow(std::exchange(hot_, -1));
        InvalidateLine(std::exchange(hotLine_, std::nullopt));
        return 0;
    case WM_SETCURSOR:
        // a hand over the line under a sender, which opens its details
        if (LOWORD(lParam) == HTCLIENT) {
            POINT point;
            GetCursorPos(&point);
            ScreenToClient(hwnd_, &point);
            if (LineAt(point)) {
                SetCursor(LoadCursorW(nullptr, IDC_HAND));
                return TRUE;
            }
        }
        break;
    case WM_GETDLGCODE:
        return DLGC_WANTARROWS;
    case WM_KEYDOWN:
        // Left and Right: every message folded but the selected one, or every one open, as Left and Right close and
        // open a conversation's row in the list; Up, Down, Page Up and Down, Home and End scroll
        if (hooks_.click && (wParam == VK_LEFT || wParam == VK_RIGHT)) {
            hooks_.click(wParam == VK_LEFT ? PE_CONVERSATION_CLICK_FOLD_ALL : PE_CONVERSATION_CLICK_OPEN_ALL, 0);
            return 0;
        }
        switch (wParam) {
        case VK_UP: return Handle(WM_VSCROLL, SB_LINEUP, 0);
        case VK_DOWN: return Handle(WM_VSCROLL, SB_LINEDOWN, 0);
        case VK_PRIOR: return Handle(WM_VSCROLL, SB_PAGEUP, 0);
        case VK_NEXT: return Handle(WM_VSCROLL, SB_PAGEDOWN, 0);
        case VK_HOME: return Handle(WM_VSCROLL, SB_TOP, 0);
        case VK_END: return Handle(WM_VSCROLL, SB_BOTTOM, 0);
        default: break;
        }
        if (hooks_.keys && hooks_.keys(static_cast<UINT>(wParam))) {
            return 0;
        }
        break;
    case WM_TIMER:
        if (wParam == kMeasureTimer) {
            MeasureBodies();
        }
        return 0;
    case kPlace:
        placePosted_ = false;
        PlaceChildren();
        return 0;
    case kClicked:
        // a click in a body may have opened or closed a folded "..."
        for (auto& [key, frame] : frames_) {
            HWND under = reinterpret_cast<HWND>(lParam);
            if (frame.body && frame.host && (under == frame.host || IsChild(frame.host, under))) {
                Unsettle(frame);
            }
        }
        return 0;
    case kShowBodies:
        ShowBodies();
        return 0;
    case WM_COMMAND: {
        // a body took the keyboard (MakeBody posts it): its message selected
        if (LOWORD(wParam) == 0 && lParam > 0 && hooks_.click) {
            hooks_.click(PE_CONVERSATION_CLICK_SELECT, static_cast<size_t>(lParam - 1));
            return 0;
        }
        // a frame's button
        HWND from = reinterpret_cast<HWND>(lParam);
        for (auto& [key, frame] : frames_) {
            for (auto& [button, command] : frame.buttons) {
                if (button != from) {
                    continue;
                }
                const Entry& entry = frame.entry;
                if (command == 1 && hooks_.more) {
                    RECT place;
                    GetWindowRect(button, &place);
                    hooks_.more(entry.folder, entry.uid, {place.left, place.bottom});
                } else if (command == 0 && hooks_.edit) {
                    hooks_.edit(entry.folder, entry.uid);
                } else if (hooks_.command) {
                    hooks_.command(command, entry.folder, entry.uid);
                }
                return 0;
            }
        }
        // the selected frame's own (the strip, the Reactions line): to the window the reader is in
        return SendMessageW(GetParent(hwnd_), message, wParam, lParam);
    }
    case WM_CONTEXTMENU:
        // a detail's value: Copy
        if (reinterpret_cast<HWND>(wParam) == hwnd_ && lParam != -1 && CopyDetail({GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)})) {
            return 0;
        }
        return SendMessageW(GetParent(hwnd_), message, wParam, lParam);
    case WM_DRAWITEM: {
        // a frame's own button: flat, its icon in the middle
        const auto& item = *reinterpret_cast<const DRAWITEMSTRUCT*>(lParam);
        if (auto icon = reinterpret_cast<INT_PTR>(GetPropW(item.hwndItem, kButtonIcon)); icon > 0) {
            RECT face = look::FlatButton(item, (item.itemState & ODS_SELECTED) != 0, look::Role::Window);
            int size = 0;
            ImageList_GetIconSize(IconList(IconSet::Toolbar), &size, &size);
            // from the command bar's icons as they are now: in the ink of the mode, which can change while the app runs
            ImageList_Draw(IconList(IconSet::Toolbar), static_cast<int>(icon - 1), item.hDC, (face.left + face.right - size) / 2,
                           (face.top + face.bottom - size) / 2, ILD_TRANSPARENT);
            if ((item.itemState & ODS_FOCUS) && !(item.itemState & ODS_NOFOCUSRECT)) {
                RECT focus = item.rcItem;
                InflateRect(&focus, -2, -2);
                DrawFocusRect(item.hDC, &focus);
            }
            return TRUE;
        }
        return SendMessageW(GetParent(hwnd_), message, wParam, lParam);
    }
    case WM_NOTIFY:
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN:
        // the selected frame's own controls (the strip, the Reactions line): handled by the window the reader is in
        return SendMessageW(GetParent(hwnd_), message, wParam, lParam);
    default:
        break;
    }
    return DefWindowProcW(hwnd_, message, wParam, lParam);
}

int64_t ConversationStack::Test(const std::wstring& ask) {
    // the frames and rows in the stack's order, and the counts the UI test reads: frames, rows, bodies made, the selected
    // frame's place among the frames, whether every frame was measured (as tall as its document)
    std::vector<const Entry*> order;
    int64_t frames = 0, rows = 0, live = 0, selected = 0;
    bool tall = true;
    for (const Item& item : items_) {
        if (item.kind == Item::RowItem) {
            order.push_back(&rows_[item.place].entry);
            rows++;
            continue;
        }
        auto found = item.kind == Item::FrameItem ? frames_.find(item.key) : frames_.end();
        if (found == frames_.end()) {
            continue;
        }
        const Frame& frame = found->second;
        order.push_back(&frame.entry);
        frames++;
        live += frame.body ? 1 : 0;
        selected = frame.entry.selected ? frames : selected;
        tall = tall && frame.height > 0;
    }
    if (ask == L"shown") {
        return (tall && frames > 0 ? 1000 : 0) + frames * 100 + rows * 10 + selected;
    }
    if (ask == L"picture") {
        // whether the selected frame shows its message's own drawn picture (a brand's logo, a contact's picture)
        return selectedPicture_ && SelectedFrame() ? 1 : 0;
    }
    if (ask == L"frames" || ask == L"rows" || ask == L"gaps" || ask == L"live" || ask == L"selected") {
        return ask == L"frames" ? frames : ask == L"rows" ? rows : ask == L"gaps" ? static_cast<int64_t>(gaps_.size()) : ask == L"live" ? live : selected;
    }
    if (ask == L"middle") {
        if (gaps_.empty() || !hooks_.click) {
            return -1;
        }
        hooks_.click(PE_CONVERSATION_CLICK_SHOW_MIDDLE, gaps_.front().index);
        return 1;
    }
    // "<verb> <n>[ <rest>]"
    size_t space = ask.find(L' ');
    if (space == std::wstring::npos) {
        return -1;
    }
    std::wstring verb = ask.substr(0, space);
    std::wstring rest = ask.substr(space + 1);
    size_t number = static_cast<size_t>(_wtoi(rest.c_str()));
    size_t after = rest.find(L' ');
    std::wstring tail = after == std::wstring::npos ? L"" : rest.substr(after + 1);
    if (number >= order.size()) {
        return -1;
    }
    const Entry& entry = *order[number];
    if (verb == L"select" && hooks_.click) {
        hooks_.click(PE_CONVERSATION_CLICK_SELECT, entry.index);
        return 1;
    }
    if (verb == L"toggle" && hooks_.click) {
        hooks_.click(PE_CONVERSATION_CLICK_TOGGLE, entry.index);
        return 1;
    }
    if (verb == L"details" || verb == L"detailstate" || verb == L"detail" || verb == L"linepoint") {
        auto found = frames_.find({entry.folder, entry.uid});
        if (found == frames_.end() || found->second.details.empty()) {
            return -1;
        }
        Frame& frame = found->second;
        if (verb == L"details") {
            RECT line = frame.line;
            Click({line.left + 2, (line.top + line.bottom) / 2 - scroll_}, false);
            return 1;
        }
        // "linepoint": where on the screen the line under its sender is, x * 100000 + y, for a click of the real mouse;
        // -1 after scrolling it into sight, to be asked again
        if (verb == L"linepoint") {
            POINT at = {frame.line.left + Scale(4), (frame.line.top + frame.line.bottom) / 2 - scroll_};
            if (!ScrolledInSight(at.y)) {
                return -1;
            }
            ClientToScreen(hwnd_, &at);
            return static_cast<int64_t>(at.x) * 100000 + at.y;
        }
        if (verb == L"detailstate") {
            return static_cast<int64_t>(frame.detailRects.size() * 100) + (frame.expanded ? 10 : 0) + (frame.cut ? 1 : 0);
        }
        size_t bar = tail.find(L'|');
        if (bar == std::wstring::npos || !frame.expanded) {
            return 0;
        }
        std::wstring label = tail.substr(0, bar), words = tail.substr(bar + 1);
        return std::any_of(frame.details.begin(), frame.details.end(), [&](const auto& row) { return row.first == label && row.second.find(words) != std::wstring::npos; }) ? 1 : 0;
    }
    if (verb == L"text") {
        auto found = frames_.find({entry.folder, entry.uid});
        return found != frames_.end() && found->second.document.find(tail) != std::wstring::npos ? 1 : 0;
    }
    if (verb == L"button") {
        auto found = frames_.find({entry.folder, entry.uid});
        if (found == frames_.end()) {
            return -1;
        }
        WORD wanted = tail == L"reply" ? IDM_REPLY : tail == L"replyall" ? IDM_REPLY_ALL : tail == L"forward" ? IDM_FORWARD : tail == L"edit" ? 0 : 1;
        for (auto& [button, command] : found->second.buttons) {
            if (command == wanted) {
                SendMessageW(button, BM_CLICK, 0, 0);
                return 1;
            }
        }
        return -1;
    }
    return -1;
}
