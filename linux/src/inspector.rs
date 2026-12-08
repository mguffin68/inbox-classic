//! The Message Inspector (Message > Advanced > Inspect Message, and View > Message Source on its Source tab): a
//! message's parts as a tree, the server's BODYSTRUCTURE as it was sent (Wire), the headers of the part selected and
//! the source with that part's lines marked, and under every tab a strip about the part selected: its FETCH names to
//! copy and its content, raw or decoded. One window a message, not modal. Everything it shows comes from the core
//! (pe-core `inspect.rs`), made safe to show there; nothing is rendered or decoded here (docs/message-inspector-plan.md).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use pe_core::Event;
use pe_core::inspect::{Inspection, Level, Line, PartKind, RunStyle};

use crate::app::{shell, spawn};
use crate::ui::{self, TITLE};

/// The tab a window opens on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Structure,
    Headers,
    Source,
}

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Tab::Structure => "structure",
            Tab::Headers => "headers",
            Tab::Source => "source",
        }
    }
}

/// Whether Wire shows the names of the BODYSTRUCTURE's fields
const HINTS: &str = "inspector-hints";
const WIDTH: &str = "inspector-width";
const HEIGHT: &str = "inspector-height";

pub const STYLE: &str = "
.inspector-gutter { font-family: monospace; font-feature-settings: 'tnum'; }
.inspector-row { padding: 3px 0; }
.inspector-row .encoding, .inspector-row .details { color: alpha(currentColor, 0.7); }
.inspector-row .size { font-feature-settings: 'tnum'; }
.inspector-bar { padding: 6px 10px; border-bottom: 1px solid alpha(currentColor, 0.12); }
.inspector-strip { padding: 10px 12px 12px 12px; }
.inspector-strip .part-number { font-family: monospace; font-weight: bold; }
.inspector-strip .type { font-weight: bold; }
button.fetch-chip { font-family: monospace; font-weight: normal; padding: 2px 8px; min-height: 0; }
.inspector-level-warning { color: @warning_color; }
.inspector-level-note { color: alpha(currentColor, 0.55); }
.kind-text { color: #1a5fb4; }
.kind-image { color: #813d9c; }
.kind-media { color: #0f6e7d; }
.kind-application { color: #a14c00; }
.kind-message { color: #26763a; }
.kind-multipart, .kind-other { color: alpha(currentColor, 0.65); }
progressbar.size-bar > trough { min-width: 56px; min-height: 4px; }
progressbar.size-bar > trough > progress { min-height: 4px; }
progressbar.size-bar.kind-text > trough > progress { background-color: #1a5fb4; }
progressbar.size-bar.kind-image > trough > progress { background-color: #813d9c; }
progressbar.size-bar.kind-media > trough > progress { background-color: #0f6e7d; }
progressbar.size-bar.kind-application > trough > progress { background-color: #a14c00; }
progressbar.size-bar.kind-message > trough > progress { background-color: #26763a; }
progressbar.size-bar.kind-other > trough > progress { background-color: alpha(currentColor, 0.5); }
.dark .kind-text { color: #8fbcf0; }
.dark .kind-image { color: #dc8add; }
.dark .kind-media { color: #6ad4e2; }
.dark .kind-application { color: #ffa348; }
.dark .kind-message { color: #8ff0a4; }
.dark progressbar.size-bar.kind-text > trough > progress { background-color: #8fbcf0; }
.dark progressbar.size-bar.kind-image > trough > progress { background-color: #dc8add; }
.dark progressbar.size-bar.kind-media > trough > progress { background-color: #6ad4e2; }
.dark progressbar.size-bar.kind-application > trough > progress { background-color: #ffa348; }
.dark progressbar.size-bar.kind-message > trough > progress { background-color: #8ff0a4; }
";

/// The colour class of a kind of part
fn kind_class(kind: Option<PartKind>) -> &'static str {
    match kind {
        Some(PartKind::Text) => "kind-text",
        Some(PartKind::Image) => "kind-image",
        Some(PartKind::Audio | PartKind::Video) => "kind-media",
        Some(PartKind::Application) => "kind-application",
        Some(PartKind::Message) => "kind-message",
        Some(PartKind::Multipart) => "kind-multipart",
        Some(PartKind::Other) | None => "kind-other",
    }
}

const KIND_CLASSES: [&str; 7] = [
    "kind-text",
    "kind-image",
    "kind-media",
    "kind-application",
    "kind-message",
    "kind-multipart",
    "kind-other",
];

/// The icon of a kind of part
fn kind_icon(kind: Option<PartKind>) -> &'static str {
    match kind {
        Some(PartKind::Text) => "ic-document-text-symbolic",
        Some(PartKind::Image) => "ic-image-symbolic",
        Some(PartKind::Audio) => "ic-music-note-2-symbolic",
        Some(PartKind::Video) => "ic-video-symbolic",
        Some(PartKind::Message) => "ic-mail-symbolic",
        Some(PartKind::Multipart) => "ic-folder-symbolic",
        Some(PartKind::Application | PartKind::Other) | None => "ic-document-symbolic",
    }
}

pub struct Inspector {
    pub window: adw::ApplicationWindow,
    folder: i64,
    uid: u64,
    inspection: RefCell<Option<Inspection>>,
    selected: Cell<usize>,
    /// Set while the window itself changes the selection, so the views do not answer each other
    selecting: Cell<bool>,
    toasts: adw::ToastOverlay,
    /// "loading" (the message downloading, or why it could not be) and "ready"
    outer: gtk::Stack,
    loading: adw::StatusPage,
    pub tabs: adw::ViewStack,
    // the Structure tab
    pub outline_button: gtk::ToggleButton,
    pub wire_button: gtk::ToggleButton,
    pub hints: gtk::ToggleButton,
    pub problems: gtk::MenuButton,
    pub copy_structure: gtk::Button,
    structure_stack: gtk::Stack,
    pub outline: gtk::ListView,
    selection: gtk::SingleSelection,
    wire_stack: gtk::Stack,
    wire_state: adw::StatusPage,
    pub wire_view: gtk::TextView,
    /// The rows of each line of Wire's buffer: the part it belongs to
    wire_parts: RefCell<Vec<Option<usize>>>,
    // the Headers tab
    headers_of: gtk::Label,
    pub headers_view: gtk::TextView,
    // the Source tab
    pub source_view: gtk::TextView,
    search_bar: gtk::SearchBar,
    search_entry: gtk::SearchEntry,
    // the strip
    strip_number: gtk::Label,
    strip_type: gtk::Label,
    strip_details: gtk::Label,
    chips: [gtk::Button; 3],
    chip_texts: RefCell<[String; 3]>,
    pub decoded: gtk::ToggleButton,
    pub content_view: gtk::TextView,
    content_note: gtk::Label,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Rc<Inspector>>> = const { RefCell::new(Vec::new()) };
    /// A Copy BODYSTRUCTURE waiting for the server's: the message, and the widget whose clipboard it goes to
    static PENDING_COPY: RefCell<Option<((i64, u64), gtk::Widget)>> = const { RefCell::new(None) };
}

/// The inspectors open now
pub fn windows() -> Vec<Rc<Inspector>> {
    WINDOWS.with(|w| w.borrow().clone())
}

/// The Inspector of `folder`/`uid` on `tab`: the open one brought to the front, or a new one
pub fn open(folder: i64, uid: u64, tab: Tab) {
    if let Some(open) = windows().into_iter().find(|w| w.folder == folder && w.uid == uid) {
        open.tabs.set_visible_child_name(tab.name());
        open.window.present();
        return;
    }
    let inspector = Inspector::new(folder, uid);
    inspector.tabs.set_visible_child_name(tab.name());
    WINDOWS.with(|w| w.borrow_mut().push(inspector.clone()));
    inspector.window.present();
    inspector.load();
}

/// Copy BODYSTRUCTURE of Message > Advanced: the server's BODYSTRUCTURE of `folder`/`uid` on the clipboard of
/// `widget`, fetched first when the core does not have it yet (copied at StructureFetched; a beep when it can not be)
pub fn copy_body_structure(folder: i64, uid: u64, widget: &gtk::Widget) {
    let core = &shell().core;
    if let Some(text) = core.body_structure_text(folder, uid) {
        widget.clipboard().set_text(&text);
        shell().main().set_status(&t!(UiInspectorCopied));
        return;
    }
    if core.fetch_structure(folder, uid).is_err() {
        widget.display().beep();
        return;
    }
    PENDING_COPY.with(|p| *p.borrow_mut() = Some(((folder, uid), widget.clone())));
}

/// The core's events for the inspectors: a message downloaded, the server's BODYSTRUCTURE here
pub fn on_event(event: &Event) {
    match event {
        Event::MessageReady { folder, uid } => {
            for window in windows() {
                if window.folder == *folder && window.uid == *uid && window.inspection.borrow().is_none() {
                    window.load();
                }
            }
        }
        Event::MessageFailed {
            folder, uid, message, ..
        } => {
            for window in windows() {
                if window.folder == *folder && window.uid == *uid && window.inspection.borrow().is_none() {
                    window.loading.set_title(&t!(ReaderFailed));
                    window.loading.set_description(Some(message));
                    window.loading.set_child(None::<&gtk::Widget>);
                }
            }
        }
        Event::StructureFetched { folder, uid } => {
            for window in windows() {
                if window.folder == *folder && window.uid == *uid && window.inspection.borrow().is_some() {
                    window.rebuild();
                }
            }
            let pending = PENDING_COPY.with(|p| {
                let mut p = p.borrow_mut();
                match p.as_ref() {
                    Some((at, _)) if *at == (*folder, *uid) => p.take(),
                    _ => None,
                }
            });
            if let Some((_, widget)) = pending {
                match shell().core.body_structure_text(*folder, *uid) {
                    Some(text) => {
                        widget.clipboard().set_text(&text);
                        shell().main().set_status(&t!(UiInspectorCopied));
                    }
                    None => widget.display().beep(),
                }
            }
        }
        _ => {}
    }
}

/// A read-only monospace text view
fn text_view(name: &str, wrap: bool) -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(true);
    view.set_wrap_mode(if wrap {
        gtk::WrapMode::WordChar
    } else {
        gtk::WrapMode::None
    });
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view.set_left_margin(12);
    view.set_right_margin(12);
    view.set_widget_name(name);
    let buffer = view.buffer();
    let table = buffer.tag_table();
    for (tag, set) in [
        (
            "gutter",
            (|t: &gtk::TextTag| t.set_foreground_rgba(Some(&gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)))) as fn(&gtk::TextTag),
        ),
        ("string", |t| t.set_foreground(Some("#a14c00"))),
        ("number", |t| t.set_foreground(Some("#1a5fb4"))),
        ("nil", |t| {
            t.set_foreground_rgba(Some(&gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)))
        }),
        ("hint", |t| {
            t.set_style(gtk::pango::Style::Italic);
            t.set_foreground_rgba(Some(&gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)));
        }),
        ("punctuation", |t| {
            t.set_foreground_rgba(Some(&gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)))
        }),
        ("name", |t| t.set_weight(700)),
    ] {
        let made = gtk::TextTag::new(Some(tag));
        set(&made);
        table.add(&made);
    }
    for name in ["selected", "selected-body"] {
        table.add(&gtk::TextTag::new(Some(name)));
    }
    view
}

/// The colours of the tags that mark a part's lines and Wire's strings and numbers, for the theme in use
fn tint_tags(view: &gtk::TextView) {
    let dark = adw::StyleManager::default().is_dark();
    let accent = adw::StyleManager::default().accent_color_rgba();
    let table = view.buffer().tag_table();
    let tint = |alpha: f32| gdk::RGBA::new(accent.red(), accent.green(), accent.blue(), alpha);
    if let Some(tag) = table.lookup("selected") {
        tag.set_paragraph_background_rgba(Some(&tint(if dark { 0.24 } else { 0.22 })));
    }
    if let Some(tag) = table.lookup("selected-body") {
        tag.set_paragraph_background_rgba(Some(&tint(if dark { 0.14 } else { 0.08 })));
    }
    if let Some(tag) = table.lookup("string") {
        tag.set_foreground(Some(if dark { "#ffa348" } else { "#a14c00" }));
    }
    if let Some(tag) = table.lookup("number") {
        tag.set_foreground(Some(if dark { "#8fbcf0" } else { "#1a5fb4" }));
    }
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hexpand(true)
        .build()
}

/// A button that copies a FETCH name: the name in monospace and a copy icon
fn chip(name: &str) -> gtk::Button {
    let label = gtk::Label::new(None);
    let icon = gtk::Image::from_icon_name("edit-copy-symbolic");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&label);
    content.append(&icon);
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("fetch-chip");
    button.set_widget_name(name);
    button.set_tooltip_text(Some(&t!(UiInspectorCopy)));
    button
}

fn chip_label(button: &gtk::Button) -> Option<gtk::Label> {
    button.child()?.first_child().and_downcast::<gtk::Label>()
}

impl Inspector {
    fn new(folder: i64, uid: u64) -> Rc<Inspector> {
        let settings = &shell().settings;
        // the Structure tab: its bar, Outline and Wire
        let outline_button = gtk::ToggleButton::with_label(&t!(UiInspectorOutline));
        outline_button.set_widget_name("inspector-outline-button");
        let wire_button = gtk::ToggleButton::with_label(&t!(UiInspectorWire));
        wire_button.set_widget_name("inspector-wire-button");
        wire_button.set_group(Some(&outline_button));
        outline_button.set_active(true);
        let modes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        modes.add_css_class("linked");
        modes.append(&outline_button);
        modes.append(&wire_button);
        let hints = gtk::ToggleButton::with_label(&t!(UiInspectorHints));
        hints.set_widget_name("inspector-hints");
        hints.set_active(settings.bool(HINTS, true));
        let problems = gtk::MenuButton::new();
        problems.set_widget_name("inspector-problems");
        problems.add_css_class("flat");
        let copy_structure = gtk::Button::with_label(&t!(UiInspectorCopyBodystructure));
        copy_structure.set_widget_name("inspector-copy-bodystructure");
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let structure_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        structure_bar.add_css_class("inspector-bar");
        structure_bar.append(&modes);
        structure_bar.append(&hints);
        structure_bar.append(&spacer);
        structure_bar.append(&problems);
        structure_bar.append(&copy_structure);

        let selection = gtk::SingleSelection::new(None::<gio::ListModel>);
        selection.set_autoselect(false);
        let outline = gtk::ListView::new(Some(selection.clone()), None::<gtk::ListItemFactory>);
        outline.set_widget_name("inspector-outline");
        outline.add_css_class("navigation-sidebar");
        outline.update_property(&[gtk::accessible::Property::Label(&t!(UiInspectorParts))]);

        let wire_view = text_view("inspector-wire", true);
        let wire_state = adw::StatusPage::new();
        wire_state.set_widget_name("inspector-wire-state");
        wire_state.add_css_class("compact");
        let wire_stack = gtk::Stack::new();
        wire_stack.add_named(&scrolled(&wire_view), Some("lines"));
        wire_stack.add_named(&wire_state, Some("state"));
        let structure_stack = gtk::Stack::new();
        structure_stack.add_named(&scrolled(&outline), Some("outline"));
        structure_stack.add_named(&wire_stack, Some("wire"));
        let structure = gtk::Box::new(gtk::Orientation::Vertical, 0);
        structure.append(&structure_bar);
        structure.append(&structure_stack);

        // the Headers tab
        let headers_of = gtk::Label::new(None);
        headers_of.set_xalign(0.0);
        headers_of.add_css_class("inspector-bar");
        headers_of.add_css_class("monospace");
        headers_of.set_widget_name("inspector-headers-of");
        let headers_view = text_view("inspector-headers", true);
        let headers = gtk::Box::new(gtk::Orientation::Vertical, 0);
        headers.append(&headers_of);
        headers.append(&scrolled(&headers_view));

        // the Source tab, with Find and Save As
        let source_view = text_view("inspector-source", true);
        let search_entry = gtk::SearchEntry::new();
        search_entry.set_widget_name("inspector-find");
        search_entry.set_hexpand(true);
        let search_bar = gtk::SearchBar::builder()
            .child(&search_entry)
            .show_close_button(true)
            .build();
        search_bar.connect_entry(&search_entry);
        let save = gtk::Button::with_label(&crate::commands::Command::SaveAs.label().replace("...", "\u{2026}"));
        save.set_widget_name("source-save");
        let source_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        source_bar.add_css_class("inspector-bar");
        let find = gtk::ToggleButton::new();
        find.set_icon_name("ic-search-symbolic");
        find.set_tooltip_text(Some(&t!(UiFindInMessageHint)));
        find.bind_property("active", &search_bar, "search-mode-enabled")
            .bidirectional()
            .build();
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        source_bar.append(&spacer);
        source_bar.append(&find);
        source_bar.append(&save);
        let source = gtk::Box::new(gtk::Orientation::Vertical, 0);
        source.append(&source_bar);
        source.append(&search_bar);
        source.append(&scrolled(&source_view));

        let tabs = adw::ViewStack::new();
        tabs.set_widget_name("inspector-tabs");
        tabs.add_titled_with_icon(
            &structure,
            Some("structure"),
            &t!(UiInspectorStructure),
            "ic-text-bullet-list-ltr-symbolic",
        );
        tabs.add_titled_with_icon(
            &headers,
            Some("headers"),
            &t!(UiInspectorHeaders),
            "ic-document-one-page-symbolic",
        );
        tabs.add_titled_with_icon(
            &source,
            Some("source"),
            &t!(UiInspectorSource),
            "ic-document-text-symbolic",
        );

        // the strip about the part selected
        let strip_number = gtk::Label::new(None);
        strip_number.add_css_class("part-number");
        let strip_type = gtk::Label::new(None);
        strip_type.add_css_class("type");
        strip_type.set_widget_name("inspector-strip-type");
        let strip_details = gtk::Label::new(None);
        strip_details.add_css_class("dim-label");
        strip_details.set_ellipsize(gtk::pango::EllipsizeMode::End);
        strip_details.set_xalign(0.0);
        strip_details.set_hexpand(true);
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        heading.append(&strip_number);
        heading.append(&strip_type);
        heading.append(&strip_details);
        let chips = [
            chip("inspector-fetch-body"),
            chip("inspector-fetch-headers"),
            chip("inspector-fetch-command"),
        ];
        let chip_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for chip in &chips {
            chip_row.append(chip);
        }
        let raw = gtk::ToggleButton::with_label(&t!(UiInspectorRaw));
        raw.set_widget_name("inspector-raw");
        let decoded = gtk::ToggleButton::with_label(&t!(UiInspectorDecoded));
        decoded.set_widget_name("inspector-decoded");
        decoded.set_group(Some(&raw));
        decoded.set_active(true);
        let forms = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        forms.add_css_class("linked");
        forms.append(&raw);
        forms.append(&decoded);
        let content_note = gtk::Label::new(None);
        content_note.add_css_class("dim-label");
        content_note.add_css_class("caption");
        content_note.set_xalign(0.0);
        content_note.set_hexpand(true);
        content_note.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content_note.set_widget_name("inspector-content-note");
        let save_part = gtk::Button::with_label(&t!(UiInspectorSavePart));
        save_part.set_widget_name("inspector-save-part");
        let content_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content_bar.append(&forms);
        content_bar.append(&content_note);
        content_bar.append(&save_part);
        let content_view = text_view("inspector-content", true);
        content_view.update_property(&[gtk::accessible::Property::Label(&t!(UiInspectorContent))]);
        let content = gtk::ScrolledWindow::builder()
            .child(&content_view)
            .min_content_height(150)
            .vexpand(true)
            .build();
        content.add_css_class("card");
        let strip = gtk::Box::new(gtk::Orientation::Vertical, 8);
        strip.add_css_class("inspector-strip");
        strip.set_widget_name("inspector-strip");
        strip.append(&heading);
        strip.append(&chip_row);
        strip.append(&content_bar);
        strip.append(&content);

        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(&tabs)
            .end_child(&strip)
            .resize_start_child(true)
            .resize_end_child(false)
            .shrink_end_child(false)
            .vexpand(true)
            .build();
        paned.set_position(400);

        let loading = adw::StatusPage::builder()
            .title(t!(ReaderDownloading))
            .child(&adw::Spinner::new())
            .build();
        loading.set_widget_name("inspector-loading");
        let outer = gtk::Stack::new();
        outer.add_named(&loading, Some("loading"));
        outer.add_named(&paned, Some("ready"));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&outer));

        let switcher = adw::ViewSwitcher::builder()
            .stack(&tabs)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&switcher));
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&toasts));

        let window = adw::ApplicationWindow::builder()
            .application(&shell().application)
            .default_width(settings.int(WIDTH, 960))
            .default_height(settings.int(HEIGHT, 680))
            .content(&toolbar)
            .icon_name(crate::APP_ID)
            .title(t!(InspectTitleUntitled))
            .build();
        window.set_widget_name("inspector-window");

        let this = Rc::new(Inspector {
            window,
            folder,
            uid,
            inspection: RefCell::new(None),
            selected: Cell::new(0),
            selecting: Cell::new(false),
            toasts,
            outer,
            loading,
            tabs,
            outline_button,
            wire_button,
            hints,
            problems,
            copy_structure,
            structure_stack,
            outline,
            selection,
            wire_stack,
            wire_state,
            wire_view,
            wire_parts: RefCell::new(Vec::new()),
            headers_of,
            headers_view,
            source_view,
            search_bar,
            search_entry,
            strip_number,
            strip_type,
            strip_details,
            chips,
            chip_texts: RefCell::new(Default::default()),
            decoded,
            content_view,
            content_note,
        });
        this.connect(&save, &save_part);
        this.restyle();
        this
    }

    fn connect(self: &Rc<Self>, save: &gtk::Button, save_part: &gtk::Button) {
        let weak = Rc::downgrade(self);
        let with = move |f: fn(&Rc<Inspector>)| {
            let weak = weak.clone();
            move || {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            }
        };
        for button in [&self.outline_button, &self.wire_button] {
            let mode = with(|this| this.show_mode());
            button.connect_toggled(move |_| mode());
        }
        let hints = with(|this| {
            shell().settings.set_bool(HINTS, this.hints.is_active());
            this.fill_wire();
        });
        self.hints.connect_toggled(move |_| hints());
        let copy = with(|this| {
            let text = this.inspection.borrow().as_ref().and_then(|i| i.wire_text.clone());
            if let Some(text) = text {
                this.copy(&text);
            }
        });
        self.copy_structure.connect_clicked(move |_| copy());
        let tab = with(|this| this.show_mode());
        self.tabs.connect_visible_child_name_notify(move |_| tab());
        let form = with(|this| this.fill_content());
        self.decoded.connect_toggled(move |_| form());
        for (index, chip) in self.chips.iter().enumerate() {
            let weak = Rc::downgrade(self);
            chip.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    let text = this.chip_texts.borrow()[index].clone();
                    this.copy(&text);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.selection.connect_selected_notify(move |selection| {
            let Some(this) = weak.upgrade() else { return };
            if this.selecting.get() {
                return;
            }
            if let Some(index) = selection
                .selected_item()
                .and_downcast::<gtk::TreeListRow>()
                .and_then(|row| row.item())
                .and_downcast::<glib::BoxedAnyObject>()
                .map(|item| *item.borrow::<usize>())
            {
                this.select(index);
            }
        });
        // Left and Right fold and open the row selected
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let Some(row) = this.selection.selected_item().and_downcast::<gtk::TreeListRow>() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::Left if row.is_expanded() => row.set_expanded(false),
                gdk::Key::Right if row.is_expandable() && !row.is_expanded() => row.set_expanded(true),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.outline.add_controller(keys);
        // a click on a line of Wire selects its part
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let (bx, by) = this
                .wire_view
                .window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
            if let Some(iter) = this.wire_view.iter_at_location(bx, by) {
                let line = iter.line() as usize;
                let part = this.wire_parts.borrow().get(line).copied().flatten();
                if let Some(part) = part {
                    this.select(part);
                }
            }
        });
        self.wire_view.add_controller(click);
        // Find in the source
        let weak = Rc::downgrade(self);
        self.search_entry.connect_search_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.find(false);
            }
        });
        let weak = Rc::downgrade(self);
        self.search_entry.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.find(true);
            }
        });
        let save_message = with(|this| {
            let (folder, uid, window) = (this.folder, this.uid, this.window.clone().upcast::<gtk::Window>());
            spawn(async move { save_message(&window, folder, uid).await });
        });
        save.connect_clicked(move |_| save_message());
        let part = with(|this| {
            let file = this
                .inspection
                .borrow()
                .as_ref()
                .and_then(|i| i.part_file(this.selected.get()));
            let window = this.window.clone().upcast::<gtk::Window>();
            if let Some((name, bytes)) = file {
                spawn(async move {
                    if let Some(path) = ui::save_file(&window, &t!(UiInspectorSavePart), &name, None).await
                        && std::fs::write(&path, bytes).is_err()
                    {
                        ui::alert(&window, TITLE, &t!(UiNotSaved)).await;
                    }
                });
            }
        });
        save_part.connect_clicked(move |_| part());
        // the keys of the tabs, Find, and closing
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.set_scope(gtk::ShortcutScope::Managed);
        for (accel, tab) in [
            ("<Control>1", Tab::Structure),
            ("<Control>2", Tab::Headers),
            ("<Control>3", Tab::Source),
        ] {
            let weak = Rc::downgrade(self);
            shortcuts.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(accel),
                Some(gtk::CallbackAction::new(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        this.tabs.set_visible_child_name(tab.name());
                    }
                    glib::Propagation::Stop
                })),
            ));
        }
        let weak = Rc::downgrade(self);
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::CallbackAction::new(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.tabs.set_visible_child_name(Tab::Source.name());
                    this.search_bar.set_search_mode(true);
                    this.search_entry.grab_focus();
                }
                glib::Propagation::Stop
            })),
        ));
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>w"),
            Some(gtk::NamedAction::new("window.close")),
        ));
        self.window.add_controller(shortcuts);
        self.search_bar.set_key_capture_widget(Some(&self.source_view));
        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |window| {
            if let Some(this) = weak.upgrade() {
                WINDOWS.with(|w| w.borrow_mut().retain(|i| !Rc::ptr_eq(i, &this)));
            }
            let settings = &shell().settings;
            settings.set_int(WIDTH, window.default_width());
            settings.set_int(HEIGHT, window.default_height());
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(self);
        adw::StyleManager::default().connect_dark_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.restyle();
            }
        });
    }

    /// The tag colours of the theme in use
    fn restyle(&self) {
        ui::set_class(&self.window, "dark", adw::StyleManager::default().is_dark());
        for view in [
            &self.wire_view,
            &self.headers_view,
            &self.source_view,
            &self.content_view,
        ] {
            tint_tags(view);
        }
    }

    /// Builds the inspection off the window thread: the message downloaded first when it is not in the store
    fn load(self: &Rc<Self>) {
        let (folder, uid) = (self.folder, self.uid);
        let weak = Rc::downgrade(self);
        spawn(async move {
            let core = shell().core.clone();
            let built = gio::spawn_blocking(move || core.inspect_message(folder, uid).ok().flatten()).await;
            let Some(this) = weak.upgrade() else { return };
            match built.ok().flatten() {
                Some(inspection) => {
                    let first = this.inspection.borrow().is_none();
                    this.show(inspection);
                    if first {
                        // Wire: the server's own, which StructureFetched brings
                        let _ = shell().core.fetch_structure(folder, uid);
                    }
                }
                // MessageReady follows, or MessageFailed
                None => {
                    let _ = shell().core.open_message(folder, uid);
                }
            }
        });
    }

    /// The inspection built again (the server's BODYSTRUCTURE came), keeping the row selected
    fn rebuild(self: &Rc<Self>) {
        self.load();
    }

    fn show(self: &Rc<Self>, inspection: Inspection) {
        let keep = self.selected.get();
        self.window.set_title(Some(&inspection.title));
        let count = inspection.parts.len();
        *self.inspection.borrow_mut() = Some(inspection);
        self.fill_outline();
        self.fill_problems();
        self.fill_wire();
        self.fill_source();
        self.outer.set_visible_child_name("ready");
        self.show_mode();
        self.select(keep.min(count.saturating_sub(1)));
    }

    /// Outline or Wire, and the Structure tab's bar only on that tab
    fn show_mode(&self) {
        let wire = !self.outline_button.is_active();
        self.structure_stack
            .set_visible_child_name(if wire { "wire" } else { "outline" });
        self.hints.set_visible(wire);
    }

    fn copy(&self, text: &str) {
        self.window.clipboard().set_text(text);
        let toast = adw::Toast::new(&t!(UiInspectorCopied));
        toast.set_timeout(2);
        self.toasts.add_toast(toast);
    }

    /// The tree of parts, every part open
    fn fill_outline(self: &Rc<Self>) {
        let inspection = self.inspection.borrow();
        let Some(inspection) = inspection.as_ref() else { return };
        let children: Rc<Vec<Vec<usize>>> = Rc::new(inspection.parts.iter().map(|p| p.children.clone()).collect());
        let root = gio::ListStore::new::<glib::BoxedAnyObject>();
        if !inspection.parts.is_empty() {
            root.append(&glib::BoxedAnyObject::new(0usize));
        }
        let kids = children.clone();
        let tree = gtk::TreeListModel::new(root, false, true, move |item| {
            let index = *item.downcast_ref::<glib::BoxedAnyObject>()?.borrow::<usize>();
            let list = kids.get(index).filter(|c| !c.is_empty())?;
            let store = gio::ListStore::new::<glib::BoxedAnyObject>();
            for &child in list {
                store.append(&glib::BoxedAnyObject::new(child));
            }
            Some(store.upcast())
        });
        let largest = inspection
            .parts
            .iter()
            .filter(|p| p.kind != Some(PartKind::Multipart))
            .map(|p| p.size)
            .max()
            .unwrap_or(0)
            .max(1);
        let rows: Rc<Vec<RowData>> = Rc::new(
            inspection
                .parts
                .iter()
                .map(|p| RowData {
                    fraction: p.size as f64 / largest as f64,
                    ..RowData::of(p)
                })
                .collect(),
        );
        let groups = Rc::new(ColumnGroups::default());
        let factory = gtk::SignalListItemFactory::new();
        let setup_groups = groups.clone();
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            item.set_child(Some(&outline_row(&setup_groups)));
        });
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            let Some(row) = item.item().and_downcast::<gtk::TreeListRow>() else {
                return;
            };
            let Some(index) = row
                .item()
                .and_downcast::<glib::BoxedAnyObject>()
                .map(|o| *o.borrow::<usize>())
            else {
                return;
            };
            if let (Some(child), Some(data)) = (item.child(), rows.get(index)) {
                bind_row(&child, &row, data);
                item.set_accessible_label(&data.spoken);
            }
        });
        self.selecting.set(true);
        self.selection.set_model(Some(&tree));
        self.outline.set_factory(Some(&factory));
        self.selecting.set(false);
    }

    /// The problems button: its label, and the list of the problems, each selecting its part
    fn fill_problems(self: &Rc<Self>) {
        let inspection = self.inspection.borrow();
        let Some(inspection) = inspection.as_ref() else { return };
        let label = inspection.problems_label();
        let content = adw::ButtonContent::builder().label(&label).build();
        let warning = inspection.problems.iter().any(|p| p.level == Level::Warning);
        if !inspection.problems.is_empty() {
            content.set_icon_name(if warning {
                "ic-warning-symbolic"
            } else {
                "dialog-information-symbolic"
            });
        }
        ui::set_class(&content, "inspector-level-warning", warning);
        self.problems.set_child(Some(&content));
        self.problems.set_sensitive(!inspection.problems.is_empty());
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("boxed-list");
        list.set_widget_name("inspector-problem-list");
        for problem in &inspection.problems {
            let part = &inspection.parts[problem.part];
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&problem.text))
                .subtitle(glib::markup_escape_text(&format!(
                    "{}  {}",
                    part.section, part.content_type
                )))
                .activatable(true)
                .build();
            let icon = gtk::Image::from_icon_name(if problem.level == Level::Warning {
                "ic-warning-symbolic"
            } else {
                "dialog-information-symbolic"
            });
            icon.add_css_class(if problem.level == Level::Warning {
                "inspector-level-warning"
            } else {
                "inspector-level-note"
            });
            row.add_prefix(&icon);
            let weak = Rc::downgrade(self);
            let index = problem.part;
            row.connect_activated(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.problems.popdown();
                    this.select(index);
                }
            });
            list.append(&row);
        }
        let popover = gtk::Popover::new();
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .propagate_natural_height(true)
            .max_content_height(360)
            .min_content_width(380)
            .build();
        popover.set_child(Some(&scroll));
        self.problems.set_popover(Some(&popover));
        self.copy_structure.set_sensitive(inspection.wire_text.is_some());
    }

    /// Wire: the server's BODYSTRUCTURE in lines, the part number before each part, Hints or not; what is said of it
    /// while it is not here
    fn fill_wire(&self) {
        let guard = self.inspection.borrow();
        let Some(inspection) = guard.as_ref() else { return };
        if inspection.wire.is_empty() {
            self.wire_state.set_title(&inspection.wire_state);
            self.wire_state.set_child(
                if inspection.wire_state.is_empty() {
                    None
                } else if inspection.wire_text.is_none() && inspection.wire_state.ends_with('…') {
                    Some(adw::Spinner::new().upcast::<gtk::Widget>())
                } else {
                    None
                }
                .as_ref(),
            );
            self.wire_stack.set_visible_child_name("state");
            return;
        }
        self.wire_stack.set_visible_child_name("lines");
        let parts = fill_lines(&self.wire_view, &inspection.wire, self.hints.is_active());
        *self.wire_parts.borrow_mut() = parts;
        drop(guard);
        self.mark_wire();
    }

    fn fill_source(&self) {
        let inspection = self.inspection.borrow();
        let Some(inspection) = inspection.as_ref() else { return };
        self.source_view
            .buffer()
            .set_text(&inspection.source_text.replace("\r\n", "\n"));
    }

    /// Part `index` selected in every tab and the strip
    pub fn select(self: &Rc<Self>, index: usize) {
        let guard = self.inspection.borrow();
        let Some(inspection) = guard.as_ref() else { return };
        let Some(part) = inspection.parts.get(index) else {
            return;
        };
        self.selected.set(index);
        // the outline's row of it
        self.selecting.set(true);
        if let Some(model) = self.selection.model() {
            for at in 0..model.n_items() {
                let found = model
                    .item(at)
                    .and_downcast::<gtk::TreeListRow>()
                    .and_then(|row| row.item())
                    .and_downcast::<glib::BoxedAnyObject>()
                    .is_some_and(|o| *o.borrow::<usize>() == index);
                if found {
                    self.selection.set_selected(at);
                    break;
                }
            }
        }
        self.selecting.set(false);
        // the strip
        self.strip_number.set_text(&part.section);
        self.strip_number.set_visible(!part.section.is_empty());
        self.strip_type.set_text(&part.content_type);
        for class in KIND_CLASSES {
            self.strip_type.remove_css_class(class);
        }
        self.strip_type.add_css_class(kind_class(part.kind));
        self.strip_details.set_text(&part.details);
        self.strip_details.set_tooltip_text(Some(&part.details));
        let texts = [
            part.fetch_body.clone(),
            part.fetch_headers.clone(),
            inspection.fetch_command(index),
        ];
        for (chip, text) in self.chips.iter().zip(texts.iter()) {
            if let Some(label) = chip_label(chip) {
                label.set_text(text);
            }
        }
        *self.chip_texts.borrow_mut() = texts;
        // the Headers tab
        self.headers_of.set_text(&part.fetch_headers);
        let lines = inspection.headers(index);
        fill_lines(&self.headers_view, &lines, true);
        drop(guard);
        self.fill_content();
        self.mark_wire();
        self.mark_source();
    }

    /// The content of the part selected, raw or decoded
    fn fill_content(&self) {
        let inspection = self.inspection.borrow();
        let Some(inspection) = inspection.as_ref() else { return };
        let (text, note) = inspection.content(self.selected.get(), self.decoded.is_active());
        self.content_view.buffer().set_text(&text.replace("\r\n", "\n"));
        self.content_note.set_text(&note);
        self.content_note.set_tooltip_text(Some(&note));
    }

    /// Wire's lines of the part selected marked
    fn mark_wire(&self) {
        let buffer = self.wire_view.buffer();
        buffer.remove_tag_by_name("selected", &buffer.start_iter(), &buffer.end_iter());
        let selected = self.selected.get();
        let parts = self.wire_parts.borrow();
        let mut first = None;
        for (line, part) in parts.iter().enumerate() {
            if *part == Some(selected) {
                first.get_or_insert(line);
                if let (Some(start), Some(mut end)) =
                    (buffer.iter_at_line(line as i32), buffer.iter_at_line(line as i32))
                {
                    end.forward_to_line_end();
                    end.forward_char();
                    buffer.apply_tag_by_name("selected", &start, &end);
                }
            }
        }
        if let Some(line) = first {
            scroll_to_line(&self.wire_view, line);
        }
    }

    /// The source's lines of the part selected marked: its headers, then lighter its body; scrolled to them
    fn mark_source(&self) {
        let inspection = self.inspection.borrow();
        let Some(part) = inspection.as_ref().and_then(|i| i.parts.get(self.selected.get())) else {
            return;
        };
        let buffer = self.source_view.buffer();
        let (start, end) = (buffer.start_iter(), buffer.end_iter());
        buffer.remove_tag_by_name("selected", &start, &end);
        buffer.remove_tag_by_name("selected-body", &start, &end);
        let at = |line: usize| buffer.iter_at_line(line as i32).unwrap_or_else(|| buffer.end_iter());
        buffer.apply_tag_by_name("selected", &at(part.header_line), &at(part.body_line));
        buffer.apply_tag_by_name("selected-body", &at(part.body_line), &at(part.end_line));
        scroll_to_line(&self.source_view, part.header_line);
    }

    /// The next place of what Find has in the source, from the place found last (`again`) or from the top
    fn find(&self, again: bool) {
        let needle = self.search_entry.text();
        let buffer = self.source_view.buffer();
        if needle.is_empty() {
            buffer.place_cursor(&buffer.start_iter());
            return;
        }
        let from = if again {
            buffer.selection_bounds().map_or(buffer.start_iter(), |(_, end)| end)
        } else {
            buffer.start_iter()
        };
        let flags = gtk::TextSearchFlags::CASE_INSENSITIVE;
        let found = from
            .forward_search(&needle, flags, None)
            .or_else(|| buffer.start_iter().forward_search(&needle, flags, None));
        if let Some((mut start, end)) = found {
            buffer.select_range(&start, &end);
            self.source_view.scroll_to_iter(&mut start, 0.1, false, 0.0, 0.0);
        }
    }
}

/// What the UI test reads of a window
#[cfg(feature = "e2e")]
impl Inspector {
    /// Its problems, a line each with the part's number
    pub fn problem_lines(&self) -> Vec<String> {
        let guard = self.inspection.borrow();
        let Some(inspection) = guard.as_ref() else {
            return Vec::new();
        };
        inspection
            .problems
            .iter()
            .map(|p| format!("{} {:?} {}", inspection.parts[p.part].section, p.level, p.text))
            .collect()
    }

    /// The row of the first part `pick` takes
    pub fn part_where(&self, pick: impl Fn(&pe_core::inspect::InspectPart) -> bool) -> Option<usize> {
        self.inspection.borrow().as_ref()?.parts.iter().position(pick)
    }

    pub fn part_count(&self) -> usize {
        self.inspection.borrow().as_ref().map_or(0, |i| i.parts.len())
    }

    pub fn problems_label(&self) -> String {
        self.inspection
            .borrow()
            .as_ref()
            .map(|i| i.problems_label())
            .unwrap_or_default()
    }

    /// Whether Wire has the server's lines
    pub fn wire_here(&self) -> bool {
        self.inspection.borrow().as_ref().is_some_and(|i| !i.wire.is_empty())
    }

    pub fn text(view: &gtk::TextView) -> String {
        let buffer = view.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string()
    }

    /// The source's lines marked as the part selected's headers
    pub fn source_marked(&self) -> String {
        let buffer = self.source_view.buffer();
        let Some(tag) = buffer.tag_table().lookup("selected") else {
            return String::new();
        };
        let mut start = buffer.start_iter();
        if !start.starts_tag(Some(&tag)) && !start.forward_to_tag_toggle(Some(&tag)) {
            return String::new();
        }
        let mut end = start;
        end.forward_to_tag_toggle(Some(&tag));
        buffer.text(&start, &end, false).to_string()
    }

    pub fn content_note(&self) -> String {
        self.content_note.text().to_string()
    }
}

/// The source of `folder`/`uid` saved as a file, as File > Save As saves the message shown
async fn save_message(window: &gtk::Window, folder: i64, uid: u64) {
    let Ok(Some((name, data))) = shell().core.message_source(folder, uid) else {
        ui::alert(window, TITLE, &t!(UiNotDownloaded)).await;
        return;
    };
    let kind = t!(UiFilterMessages);
    let patterns = Some((kind.as_str(), &["*.eml"][..]));
    if let Some(path) = ui::save_file(window, &t!(UiSaveMessageAs), &name, patterns).await
        && std::fs::write(&path, data).is_err()
    {
        ui::alert(window, TITLE, &t!(UiNotSaved)).await;
    }
}

/// Scrolls `view` so its line `line` shows near the top, once it is laid out
fn scroll_to_line(view: &gtk::TextView, line: usize) {
    let view = view.clone();
    glib::idle_add_local_once(move || {
        let buffer = view.buffer();
        if let Some(mut iter) = buffer.iter_at_line(line as i32) {
            view.scroll_to_iter(&mut iter, 0.0, true, 0.0, 0.1);
        }
    });
}

/// `lines` into `view`: the gutter label right aligned before each line, a hanging indent for a line that wraps,
/// the runs in their tags (Hint runs only with `hints`); the part of each line of the buffer
fn fill_lines(view: &gtk::TextView, lines: &[Line], hints: bool) -> Vec<Option<usize>> {
    let buffer = view.buffer();
    buffer.set_text("");
    let width = lines.iter().map(|l| l.label.chars().count()).max().unwrap_or(0);
    let char_px = view.create_pango_layout(Some(&"0".repeat(100))).pixel_size().0 as f64 / 100.0;
    let gutter = if width == 0 { 0 } else { width + 2 };
    let table = buffer.tag_table();
    // a line that wraps goes on under its own text, two places in: the gutter and the line's indent kept clear
    let hang = |line: &Line| {
        let lead = line
            .runs
            .first()
            .map_or(0, |r| r.text.chars().take_while(|c| *c == ' ').count());
        let chars = gutter + lead + if line.runs.is_empty() { 0 } else { 2 };
        let name = format!("hang-{chars}");
        table.lookup(&name).unwrap_or_else(|| {
            let tag = gtk::TextTag::new(Some(&name));
            let px = (chars as f64 * char_px).round() as i32;
            // Pango's negative indent: the first line where it is, the lines it wraps onto `px` in
            tag.set_indent(-px);
            table.add(&tag);
            tag
        })
    };
    let mut parts = Vec::with_capacity(lines.len());
    for (n, line) in lines.iter().enumerate() {
        let start = buffer.end_iter().offset();
        if width > 0 {
            let mut end = buffer.end_iter();
            buffer.insert_with_tags_by_name(&mut end, &format!("{:>width$}  ", line.label), &["gutter"]);
        }
        for run in &line.runs {
            if run.style == RunStyle::Hint && !hints {
                continue;
            }
            let tag = match run.style {
                RunStyle::Plain => None,
                RunStyle::Punctuation => Some("punctuation"),
                RunStyle::String => Some("string"),
                RunStyle::Number => Some("number"),
                RunStyle::Nil => Some("nil"),
                RunStyle::Hint => Some("hint"),
                RunStyle::Name => Some("name"),
            };
            let mut end = buffer.end_iter();
            match tag {
                Some(tag) => buffer.insert_with_tags_by_name(&mut end, &run.text, &[tag]),
                None => buffer.insert(&mut end, &run.text),
            }
        }
        if n + 1 < lines.len() {
            let mut end = buffer.end_iter();
            buffer.insert(&mut end, "\n");
        }
        let (from, to) = (buffer.iter_at_offset(start), buffer.end_iter());
        buffer.apply_tag(&hang(line), &from, &to);
        parts.push(line.part);
    }
    parts
}

/// What a row of the outline shows of a part
struct RowData {
    section: String,
    content_type: String,
    kind: Option<PartKind>,
    encoding: String,
    size: String,
    fraction: f64,
    details: String,
    level: Level,
    spoken: String,
}

impl RowData {
    fn of(part: &pe_core::inspect::InspectPart) -> RowData {
        let multipart = part.kind == Some(PartKind::Multipart);
        RowData {
            section: part.section.clone(),
            content_type: part.content_type.clone(),
            kind: part.kind,
            encoding: part.encoding.clone(),
            size: if multipart {
                String::new()
            } else {
                pe_core::format_size(part.size)
            },
            fraction: 0.0,
            details: part.details.clone(),
            level: part.level,
            spoken: part.spoken.clone(),
        }
    }
}

/// The widths the outline's columns share, so its rows line up
#[derive(Default)]
struct ColumnGroups {
    kind: RefCell<Option<gtk::SizeGroup>>,
}

impl ColumnGroups {
    fn kind(&self) -> gtk::SizeGroup {
        self.kind
            .borrow_mut()
            .get_or_insert_with(|| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal))
            .clone()
    }
}

/// A row of the outline, empty: the gutter (a mark and the part number), the tree expander with the kind's icon and
/// the type, the encoding, the size and its bar, the details
fn outline_row(groups: &ColumnGroups) -> gtk::Widget {
    let mark = gtk::Image::new();
    mark.set_pixel_size(14);
    let number = gtk::Label::new(None);
    number.set_xalign(1.0);
    number.set_width_chars(9);
    number.add_css_class("inspector-gutter");
    number.add_css_class("dim-label");
    let icon = gtk::Image::new();
    let kind = gtk::Label::new(None);
    kind.set_xalign(0.0);
    let typed = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    typed.append(&icon);
    typed.append(&kind);
    let expander = gtk::TreeExpander::new();
    expander.set_child(Some(&typed));
    expander.set_indent_for_icon(true);
    groups.kind().add_widget(&expander);
    let encoding = gtk::Label::new(None);
    encoding.set_xalign(0.0);
    encoding.set_width_chars(16);
    encoding.add_css_class("encoding");
    let size = gtk::Label::new(None);
    size.set_xalign(1.0);
    size.set_width_chars(9);
    size.add_css_class("size");
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("size-bar");
    bar.set_valign(gtk::Align::Center);
    let details = gtk::Label::new(None);
    details.set_xalign(0.0);
    details.set_hexpand(true);
    details.set_ellipsize(gtk::pango::EllipsizeMode::End);
    details.add_css_class("details");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("inspector-row");
    let gutter = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    gutter.append(&mark);
    gutter.append(&number);
    row.append(&gutter);
    row.append(&expander);
    row.append(&encoding);
    row.append(&size);
    row.append(&bar);
    row.append(&details);
    row.upcast()
}

/// A row of the outline filled with part `data`, as `row` of the tree
fn bind_row(widget: &gtk::Widget, row: &gtk::TreeListRow, data: &RowData) {
    let mut children = Vec::new();
    let mut child = widget.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        children.push(c);
    }
    let [gutter, expander, encoding, size, bar, details] = children.as_slice() else {
        return;
    };
    let mark = gutter.first_child().and_downcast::<gtk::Image>();
    let number = gutter.last_child().and_downcast::<gtk::Label>();
    if let Some(mark) = mark {
        mark.remove_css_class("inspector-level-warning");
        mark.remove_css_class("inspector-level-note");
        match data.level {
            Level::Warning => {
                mark.set_icon_name(Some("ic-warning-symbolic"));
                mark.add_css_class("inspector-level-warning");
            }
            Level::Note => {
                mark.set_icon_name(Some("dialog-information-symbolic"));
                mark.add_css_class("inspector-level-note");
            }
            Level::None => mark.set_icon_name(None),
        }
    }
    if let Some(number) = number {
        number.set_text(&data.section);
    }
    if let Some(expander) = expander.downcast_ref::<gtk::TreeExpander>() {
        expander.set_list_row(Some(row));
        if let Some(typed) = expander.child() {
            if let Some(icon) = typed.first_child().and_downcast::<gtk::Image>() {
                icon.set_icon_name(Some(kind_icon(data.kind)));
                for class in KIND_CLASSES {
                    icon.remove_css_class(class);
                }
                icon.add_css_class(kind_class(data.kind));
            }
            if let Some(kind) = typed.last_child().and_downcast::<gtk::Label>() {
                kind.set_text(&data.content_type);
                for class in KIND_CLASSES {
                    kind.remove_css_class(class);
                }
                kind.add_css_class(kind_class(data.kind));
            }
        }
    }
    if let Some(encoding) = encoding.downcast_ref::<gtk::Label>() {
        encoding.set_text(&data.encoding);
    }
    if let Some(size) = size.downcast_ref::<gtk::Label>() {
        size.set_text(&data.size);
    }
    if let Some(bar) = bar.downcast_ref::<gtk::ProgressBar>() {
        for class in KIND_CLASSES {
            bar.remove_css_class(class);
        }
        bar.add_css_class(kind_class(data.kind));
        bar.set_fraction(data.fraction.max(0.04));
        bar.set_opacity(if data.size.is_empty() { 0.0 } else { 1.0 });
    }
    if let Some(details) = details.downcast_ref::<gtk::Label>() {
        details.set_text(&data.details);
        details.set_tooltip_text((!data.details.is_empty()).then_some(data.details.as_str()));
    }
}
