//! The top editor toolbar: open/save/print, history, the page readout, zoom,
//! and find — everything that acts on the document as a whole, above the
//! three-column shell.
//!
//! Bundled outline icons keep the command bar compact without depending on
//! the desktop icon theme. Labels remain available to assistive technology.
//!
//! ## Why a `FlowBox` of groups and not one horizontal `GtkBox`
//!
//! This is the same lesson `annotations::add_annotation_toolbar` already
//! carries, applied to the bar it never covered. A horizontal `GtkBox`
//! reports the *sum* of its children's widths as its own **minimum**, and a
//! minimum propagates all the way up: it becomes the window's minimum width.
//! Fifteen labelled controls in one box asked for roughly 1300px before the
//! canvas, the page rail, and the two side panels were counted at all, so on
//! any window narrower than that — a 1366px laptop, a tiled/maximized window
//! the compositor sizes for us, or simply the 1000px this shell opens at —
//! GTK had no choice but to clip, and controls at the end of the row silently
//! went off-screen.
//!
//! A `FlowBox` reports only its widest single child as a minimum and wraps
//! the rest onto more rows. The children here are *groups*, not individual
//! buttons, so what wraps is "the whole zoom cluster", never "Zoom in alone,
//! two rows away from Zoom out". The widest group is what now sets the floor,
//! which is a few hundred pixels rather than the whole bar.
//!
//! Do not flatten these groups back into one box, and do not "fix" a future
//! overflow by widening the window.

use gtk::prelude::*;
use gtk::{
    gio, AccessibleRole, Box as GtkBox, Button, CheckButton, Entry, FlowBox, Label, MenuButton,
    Orientation, Popover, SelectionMode, ToggleButton,
};

use super::document::SAMPLES_OFFERED;
use super::i18n::tr;
use super::icons::{build_icon, Icon, NEUTRAL_TINT};
use super::layout::Zoom;
use super::shortcuts;

/// How many groups [`build_editor_toolbar`] appends. `FlowBox` defaults to a
/// cap of seven children per line, which would force a wrap even on a window
/// wide enough for all of them; stating the real count lets the bar use one
/// row whenever it fits and wrap only when it genuinely has to.
const GROUP_COUNT: u32 = 8;

/// The face of the arrow beside Save that opens the Save as menu.
const SAVE_AS_MARKER: &str = "\u{25be}";

/// A compact search field keeps the popover usable on narrow windows.
const FIND_ENTRY_CHARS: i32 = 14;

/// Room for a three-digit page number in the page field; a longer one
/// scrolls inside it. Any wider and the bar no longer fits one row on an
/// 900px-wide window (`gtk_ui_toolbar_fits_one_row_…`).
const PAGE_ENTRY_CHARS: i32 = 3;

/// The zoom menu's presets, in menu order: each one's target id and the
/// zoom it sets. The ids are the `zoom.preset` action's parameter.
pub(crate) const ZOOM_PRESETS: [(&str, Zoom); 9] = [
    ("fit-width", Zoom::FitWidth),
    ("fit-page", Zoom::FitPage),
    ("50", Zoom::Custom(0.50)),
    ("75", Zoom::Custom(0.75)),
    ("100", Zoom::Custom(1.00)),
    ("125", Zoom::Custom(1.25)),
    ("150", Zoom::Custom(1.50)),
    ("200", Zoom::Custom(2.00)),
    ("400", Zoom::Custom(4.00)),
];

/// The zoom a preset id stands for; `None` for an id the menu never sends.
pub(crate) fn zoom_preset(id: &str) -> Option<Zoom> {
    ZOOM_PRESETS
        .into_iter()
        .find(|(preset, _)| *preset == id)
        .map(|(_, zoom)| zoom)
}

/// The key that sets the same zoom as preset `id`, for the menu to show.
fn zoom_preset_shortcut(id: &str) -> Option<shortcuts::Shortcut> {
    let zoom = zoom_preset(id)?;
    super::window_commands::ZOOM_KEYS
        .into_iter()
        .find(|(_, keyed)| *keyed == zoom)
        .map(|(shortcut, _)| shortcut)
}

/// The Open sample menu, its items naming `sample.*` in `actions`.
///
/// A `gio::Menu` bound through `menu-model` (rather than a hand-built
/// `Popover` of `Button`s) so GTK owns the popup/dismiss/keyboard-nav state
/// machine — a manually-toggled Popover left the button needing a second
/// click to reopen after a selection.
fn sample_button(actions: &gio::SimpleActionGroup) -> MenuButton {
    let button = MenuButton::new();
    button.set_child(Some(&button_content(
        Icon::Sample,
        &tr("editor-sample"),
        false,
    )));
    button.set_tooltip_text(Some(&tr("editor-sample")));
    button.update_property(&[gtk::accessible::Property::Label(&tr("editor-sample"))]);
    let menu = gio::Menu::new();
    menu.append(Some(&tr("editor-sample-plain")), Some("sample.plain"));
    menu.append(Some(&tr("editor-sample-aes128")), Some("sample.aes128"));
    menu.append(Some(&tr("editor-sample-rc4128")), Some("sample.rc4128"));
    button.set_menu_model(Some(&menu));
    button.insert_action_group("sample", Some(actions));
    button
}

/// What a preset reads as in the menu: the fit modes by the name their
/// buttons carry, the fixed sizes as the percentage the readout shows.
fn zoom_preset_label(id: &str) -> String {
    match id {
        "fit-width" => tr("editor-fit-width"),
        "fit-page" => tr("editor-fit-page"),
        percent => format!("{percent}%"),
    }
}

/// The toolbar widgets `build_ui` still has to wire up after construction.
///
/// Undo and Redo are built and appended like the rest but are absent here on
/// purpose: they are bound to `win.undo`/`win.redo` inside this module, so no
/// caller downstream ever needs to address them again (the same reasoning as
/// the mode bar never handing its buttons back).
pub(crate) struct EditorToolbar {
    /// The bar itself, for `build_ui` to place.
    pub(crate) root: FlowBox,
    pub(crate) open: Button,
    /// Carries the `sample.*` actions the Open sample menu items name. Built
    /// in every build, so `build_ui` wires it the same way; only a debug
    /// build has the menu that reaches it ([`SAMPLES_OFFERED`]).
    pub(crate) sample_actions: gio::SimpleActionGroup,
    pub(crate) print: Button,
    /// Writes the pages out as PNG/JPEG files. Sits with Save and
    /// Print because all three are ways the document leaves the app;
    /// `document::show_document` gates all three on the same page count.
    pub(crate) export: Button,
    pub(crate) save: Button,
    /// The arrow beside Save, whose menu holds Save as. Bound to
    /// `win.save-as` and to Save's sensitivity inside this module, so
    /// `build_ui` has nothing to wire; here for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) save_as: MenuButton,
    /// The current page's number, which the user can type over to go to
    /// another page — see `page_field`.
    pub(crate) page_entry: Entry,
    /// "/ 12" beside [`Self::page_entry`].
    pub(crate) page_total: Label,
    pub(crate) zoom_out: Button,
    /// The face of [`Self::zoom_menu`]: the current zoom, "100%".
    pub(crate) zoom_label: Label,
    /// Opens the zoom presets ([`ZOOM_PRESETS`]). Its items name
    /// `zoom.preset`, which `build_ui` adds to [`Self::zoom_actions`].
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) zoom_menu: MenuButton,
    pub(crate) zoom_actions: gio::SimpleActionGroup,
    pub(crate) zoom_in: Button,
    pub(crate) fit_width: Button,
    pub(crate) fit_page: Button,
    /// Whether the page-thumbnail column is on screen. The *state* of the
    /// panel lives here rather than in the panel itself, so a drag that
    /// collapses it and a click that hides it are the same fact — see
    /// `build_ui`'s `connect_panel_collapse`.
    pub(crate) show_pages: ToggleButton,
    /// Twin of [`Self::show_pages`] for the tools column.
    pub(crate) show_tools: ToggleButton,
    /// Shows or hides the comments column for the current document. Off,
    /// and insensitive, until a document with comments opens — see
    /// `comments::Column::apply_visibility`.
    pub(crate) show_comments: ToggleButton,
    pub(crate) search_entry: Entry,
    pub(crate) find_previous: Button,
    pub(crate) find_next: Button,
    pub(crate) match_case: CheckButton,
    pub(crate) search_count: Label,
}

pub(crate) fn build_editor_toolbar() -> EditorToolbar {
    build_editor_toolbar_offering(SAMPLES_OFFERED)
}

/// [`build_editor_toolbar`], with the Open sample menu or without it — the
/// tests build the release toolbar through this.
fn build_editor_toolbar_offering(samples_offered: bool) -> EditorToolbar {
    let root = FlowBox::new();
    root.add_css_class("editor-toolbar");
    root.set_selection_mode(SelectionMode::None);
    root.set_homogeneous(false);
    root.set_column_spacing(0);
    root.set_row_spacing(4);
    root.set_valign(gtk::Align::Start);
    root.set_max_children_per_line(GROUP_COUNT);

    // --- documents in ------------------------------------------------------
    let documents = group(&root, &tr("editor-group-document"));
    let open = icon_button(&tr("editor-open"), Icon::Files);
    open.set_child(Some(&button_content(
        Icon::Files,
        &tr("editor-open-short"),
        true,
    )));
    open.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-open",
        shortcuts::OPEN,
    )));
    documents.append(&open);
    let sample_actions = gio::SimpleActionGroup::new();
    if samples_offered {
        documents.append(&sample_button(&sample_actions));
    }

    // --- documents out -----------------------------------------------------
    let output = group(&root, &tr("editor-group-output"));
    let save = icon_button(&tr("editor-save"), Icon::Save);
    save.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-save",
        shortcuts::SAVE,
    )));
    save.set_sensitive(false);
    // Save is the button; Save as sits behind the arrow beside it, the way
    // a split button offers the less common of two commands. A menu rather
    // than a second icon button: the bundled set has one Save icon, and two
    // identical icons side by side would say nothing about which is which.
    // It names the window action, so the click, Ctrl+Shift+S and the palette
    // all reach one handler, and it follows Save's sensitivity — whatever
    // decides there is nothing to save decides it for both.
    let save_as = MenuButton::new();
    save_as.add_css_class("toolbar-save-as");
    // A symbol rather than the menu button's own arrow, which is an
    // icon-theme lookup this crate never makes (see `shell`).
    save_as.set_child(Some(&Label::new(Some(SAVE_AS_MARKER))));
    save_as.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-save-as",
        shortcuts::SAVE_AS,
    )));
    save_as.update_property(&[gtk::accessible::Property::Label(&tr("editor-save-as"))]);
    let save_menu = gio::Menu::new();
    save_menu.append(Some(&tr("editor-save-as")), Some("win.save-as"));
    save_as.set_menu_model(Some(&save_menu));
    save.bind_property("sensitive", &save_as, "sensitive")
        .sync_create()
        .build();
    let print = icon_button(&tr("editor-print"), Icon::Print);
    print.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-print",
        shortcuts::PRINT,
    )));
    print.set_sensitive(false);
    let export = icon_button(&tr("editor-export"), Icon::ExportImages);
    export.set_tooltip_text(Some(&tr("editor-export-tooltip")));
    export.set_sensitive(false);
    output.append(&save);
    output.append(&save_as);
    output.append(&print);
    output.append(&export);

    // --- history -----------------------------------------------------------
    // Bound to the actions rather than wired to a handler, so GTK greys them
    // out whenever `win.undo`/`win.redo` are disabled. Offering Redo when the
    // history has nothing to redo is a promise the toolbar cannot keep: the
    // click is accepted, nothing changes, and the status line has to explain
    // it after the fact. The accelerators were already gated on `can_undo`/
    // `can_redo`; this is the same gate reaching the buttons, from the same
    // source, instead of a second copy of the rule kept in step by hand.
    let history = group(&root, &tr("editor-group-history"));
    let undo = icon_button(&tr("editor-undo"), Icon::Undo);
    undo.set_action_name(Some("win.undo"));
    undo.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-undo",
        shortcuts::UNDO,
    )));
    let redo = icon_button(&tr("editor-redo"), Icon::Redo);
    redo.set_action_name(Some("win.redo"));
    redo.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-redo",
        shortcuts::REDO,
    )));
    history.append(&undo);
    history.append(&redo);

    // --- where you are -----------------------------------------------------
    // "[3] / 12": the first page on screen, `last_visible`, in a field the
    // user can type another number into — see `page_field`, which keeps it
    // and `render::update_viewport`, which reports each new page. Kept up
    // here rather than duplicating the descriptive "Showing pages X-Y of N."
    // status line.
    let position = group(&root, &tr("editor-group-position"));
    let page_entry = Entry::builder()
        .text("\u{2013}")
        .width_chars(PAGE_ENTRY_CHARS)
        .max_width_chars(PAGE_ENTRY_CHARS)
        .xalign(1.0)
        .input_purpose(gtk::InputPurpose::Digits)
        .build();
    page_entry.add_css_class("page-entry");
    page_entry.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-go-to-page",
        shortcuts::GO_TO_PAGE,
    )));
    page_entry.update_property(&[gtk::accessible::Property::Label(&tr("editor-go-to-page"))]);
    let page_total = Label::new(Some("/ \u{2013}"));
    page_total.add_css_class("page-total");
    page_total.set_tooltip_text(Some(&tr("editor-page-position-tooltip")));
    position.append(&page_entry);
    position.append(&page_total);

    // --- zoom --------------------------------------------------------------
    // Its own group, separate from the fit commands below: stepping the zoom
    // and choosing a fit mode are different gestures, and keeping them apart
    // halves the width of the widest group the bar has to guarantee room for.
    let zoom = group(&root, &tr("editor-group-zoom"));
    let zoom_out = icon_button(&tr("editor-zoom-out"), Icon::ZoomOut);
    // The effective zoom at the current scroll position — see
    // `layout::current_zoom_factor`, which this and `step_zoom`'s ladder both
    // read from so the two can never disagree about "current".
    let zoom_label = Label::new(Some("100%"));
    zoom_label.add_css_class("zoom-indicator");
    // The readout is the button that opens the presets, as in other
    // viewers: the number says where the zoom is, the click says where it
    // can go. A `gio::Menu` for the same reason as Open sample's.
    let zoom_menu = MenuButton::new();
    zoom_menu.add_css_class("zoom-menu");
    zoom_menu.set_child(Some(&zoom_label));
    zoom_menu.set_tooltip_text(Some(&tr("editor-zoom-level")));
    zoom_menu.update_property(&[gtk::accessible::Property::Label(&tr("editor-zoom-level"))]);
    let zoom_presets = gio::Menu::new();
    for (id, _) in ZOOM_PRESETS {
        let item = gio::MenuItem::new(Some(&zoom_preset_label(id)), None);
        item.set_action_and_target_value(Some("zoom.preset"), Some(&id.to_variant()));
        if let Some(shortcut) = zoom_preset_shortcut(id) {
            // GTK draws it beside the label, as for every menu's keys.
            item.set_attribute_value("accel", Some(&shortcut.accel.to_variant()));
        }
        zoom_presets.append_item(&item);
    }
    // Below the presets, the view's own switch: whether the canvas shows
    // annotations (`annotation_visibility`). A check item, because
    // `win.show-annotations` carries a boolean state.
    let view_options = gio::Menu::new();
    view_options.append(
        Some(&tr("view-show-annotations")),
        Some(&format!("win.{}", shortcuts::SHOW_ANNOTATIONS.action)),
    );
    let zoom_sections = gio::Menu::new();
    zoom_sections.append_section(None, &zoom_presets);
    zoom_sections.append_section(None, &view_options);
    zoom_menu.set_menu_model(Some(&zoom_sections));
    let zoom_actions = gio::SimpleActionGroup::new();
    zoom_menu.insert_action_group("zoom", Some(&zoom_actions));
    let zoom_in = icon_button(&tr("editor-zoom-in"), Icon::ZoomIn);
    zoom_out.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-zoom-out",
        shortcuts::ZOOM_OUT,
    )));
    zoom_in.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-zoom-in",
        shortcuts::ZOOM_IN,
    )));
    zoom.append(&zoom_out);
    zoom.append(&zoom_menu);
    zoom.append(&zoom_in);

    let fit = group(&root, &tr("editor-group-fit"));
    let fit_width = icon_button(&tr("editor-fit-width"), Icon::FitWidth);
    let fit_page = icon_button(&tr("editor-fit-page"), Icon::FitPage);
    fit_width.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-fit-width",
        shortcuts::FIT_WIDTH,
    )));
    fit_page.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-fit-page",
        shortcuts::FIT_PAGE,
    )));
    fit.append(&fit_width);
    fit.append(&fit_page);

    // --- the side columns --------------------------------------------------
    // Toggles, not commands: a side column is either on screen or it is not,
    // and that is exactly what a `ToggleButton` says. They start pressed
    // because both columns start open. `build_ui` connects them to the
    // panels and to the divider drags that can also collapse a column.
    let panels = group(&root, &tr("editor-group-panels"));
    let show_pages = ToggleButton::with_label(&tr("editor-pages"));
    decorate_button(&show_pages, &tr("editor-pages"), Icon::PanelLeft);
    show_pages.set_active(true);
    let show_tools = ToggleButton::with_label(&tr("editor-tools"));
    decorate_button(&show_tools, &tr("editor-tools"), Icon::PanelRight);
    show_tools.set_active(true);
    show_pages.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-pages",
        shortcuts::TOGGLE_PAGES,
    )));
    show_tools.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-tools",
        shortcuts::TOGGLE_TOOLS,
    )));
    let show_comments = ToggleButton::with_label(&tr("editor-comments"));
    decorate_button(&show_comments, &tr("editor-comments"), Icon::Comments);
    show_comments.set_sensitive(false);
    panels.append(&show_pages);
    panels.append(&show_comments);
    panels.append(&show_tools);

    // --- find --------------------------------------------------------------
    let find = group(&root, &tr("editor-group-find"));
    find.add_css_class("toolbar-group-last");
    let search_button = MenuButton::new();
    search_button.set_child(Some(&button_content(
        Icon::Search,
        &tr("editor-find"),
        false,
    )));
    search_button.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-find",
        shortcuts::FIND,
    )));
    search_button.update_property(&[gtk::accessible::Property::Label(&tr("editor-find"))]);
    let search_popover = Popover::new();
    search_popover.add_css_class("toolbar-search");
    let search_content = GtkBox::new(Orientation::Vertical, 8);
    let search_title = Label::new(Some(&tr("editor-find")));
    search_title.set_xalign(0.0);
    search_title.add_css_class("panel-heading");
    search_content.append(&search_title);
    let search_row = GtkBox::new(Orientation::Horizontal, 4);
    // The same matcher `pdf-ffi` uses, so this shell and the other
    // platforms agree on what a match is; "Match case" off (the default)
    // asks it to ignore case.
    let search_entry = Entry::builder()
        .placeholder_text(tr("editor-find"))
        .width_chars(FIND_ENTRY_CHARS)
        .max_width_chars(FIND_ENTRY_CHARS)
        .build();
    search_entry.update_property(&[gtk::accessible::Property::Label(&tr(
        "editor-search-document",
    ))]);
    let find_previous = icon_button(&tr("editor-find-previous"), Icon::Previous);
    let find_next = icon_button(&tr("editor-find-next"), Icon::Next);
    find_previous.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-find-previous",
        shortcuts::FIND_PREVIOUS,
    )));
    find_next.set_tooltip_text(Some(&shortcuts::tooltip_for(
        "editor-find-next",
        shortcuts::FIND_NEXT,
    )));
    find_previous.set_sensitive(false);
    find_next.set_sensitive(false);
    search_row.append(&search_entry);
    search_row.append(&find_previous);
    search_row.append(&find_next);
    search_content.append(&search_row);
    let search_options = GtkBox::new(Orientation::Horizontal, 8);
    let match_case = CheckButton::with_label(&tr("editor-find-match-case"));
    let search_count = Label::new(None);
    search_count.set_hexpand(true);
    search_count.set_xalign(1.0);
    search_count.add_css_class("dim-label");
    search_count.add_css_class("numeric");
    search_options.append(&match_case);
    search_options.append(&search_count);
    search_content.append(&search_options);
    let search_hint = Label::new(Some(&tr("editor-find-hint")));
    search_hint.set_xalign(0.0);
    search_hint.add_css_class("dim-label");
    search_content.append(&search_hint);
    search_popover.set_child(Some(&search_content));
    search_popover.connect_show({
        let entry = search_entry.clone();
        move |_| {
            entry.grab_focus();
        }
    });
    search_button.set_popover(Some(&search_popover));
    find.append(&search_button);

    EditorToolbar {
        root,
        open,
        sample_actions,
        print,
        save,
        save_as,
        export,
        page_entry,
        page_total,
        zoom_out,
        zoom_label,
        zoom_menu,
        zoom_actions,
        zoom_in,
        fit_width,
        fit_page,
        show_pages,
        show_tools,
        show_comments,
        search_entry,
        find_previous,
        find_next,
        match_case,
        search_count,
    }
}

fn icon_button(label: &str, icon: Icon) -> Button {
    let button = Button::new();
    decorate_button(&button, label, icon);
    button
}

fn decorate_button(button: &impl IsA<Button>, label: &str, icon: Icon) {
    let button = button.as_ref();
    button.set_child(Some(&button_content(icon, label, false)));
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
}

fn button_content(icon: Icon, label: &str, show_label: bool) -> GtkBox {
    let content = GtkBox::new(Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    let image = build_icon(icon, 18, NEUTRAL_TINT);
    let caption = Label::new(Some(label));
    // Missing SVG loaders must leave usable text controls, not blank buttons.
    caption.set_visible(show_label || image.paintable().is_none());
    image.set_visible(image.paintable().is_some());
    image.connect_notify_local(Some("paintable"), {
        let caption = caption.downgrade();
        move |image, _| {
            image.set_visible(image.paintable().is_some());
            if let Some(caption) = caption.upgrade() {
                caption.set_visible(show_label || image.paintable().is_none());
            }
        }
    });
    content.append(&image);
    content.append(&caption);
    content
}

/// Appends one labelled group to `bar` and returns it for its controls to be
/// added to.
///
/// The `Group` accessible role plus a label is what turns the visual
/// clustering into something a screen reader can also hear: a plain `GtkBox`
/// has a generic role, and labelling a generic container announces a name
/// with no structure attached to it.
fn group(bar: &FlowBox, label: &str) -> GtkBox {
    let group = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(2)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Start)
        .accessible_role(AccessibleRole::Group)
        .build();
    group.update_property(&[gtk::accessible::Property::Label(label)]);
    group.add_css_class("toolbar-group");
    bar.append(&group);
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tooltips of every widget under `root`, depth first.
    fn tooltips(root: &gtk::Widget) -> Vec<String> {
        let mut found = Vec::new();
        let mut child = root.first_child();
        while let Some(widget) = child {
            found.extend(widget.tooltip_text().map(|text| text.to_string()));
            found.extend(tooltips(&widget));
            child = widget.next_sibling();
        }
        found
    }

    /// The Open sample menu prints the encrypted samples' passwords: a
    /// developer's tool, built into debug builds and left out of a release.
    #[gtk::test]
    fn gtk_ui_open_sample_is_offered_only_where_samples_are() {
        let debug = build_editor_toolbar_offering(true);
        let release = build_editor_toolbar_offering(false);

        assert!(tooltips(debug.root.upcast_ref()).contains(&"Open sample".to_string()));
        let shipped = tooltips(release.root.upcast_ref());
        assert!(
            !shipped.iter().any(|tip| tip.contains("sample")),
            "no sample in the release toolbar: {shipped:?}"
        );
        assert!(shipped.iter().any(|tip| tip.starts_with("Open PDF")));
    }

    #[gtk::test]
    fn gtk_ui_toolbar_fits_one_row_at_desktop_width_and_wraps_when_narrow() {
        super::super::shell::install_shell_css();
        let toolbar = build_editor_toolbar();
        toolbar.page_entry.set_text("1");
        toolbar.page_total.set_text("/ 12");
        // 900 rather than the 860 it once was: the comments toggle joined
        // the panels group. Still one row inside the default 1000px window.
        let (_, desktop_height, _, _) = toolbar.root.measure(Orientation::Vertical, 900);
        let (_, narrow_height, _, _) = toolbar.root.measure(Orientation::Vertical, 560);
        assert!(
            desktop_height <= 64,
            "desktop toolbar is {desktop_height}px tall"
        );
        assert!(narrow_height > desktop_height, "narrow toolbar must reflow");
        assert!(
            narrow_height <= 112,
            "narrow toolbar is {narrow_height}px tall"
        );
    }

    #[gtk::test]
    fn gtk_ui_toolbar_icons_keep_accessible_names_and_tooltips() {
        assert_toolbar_names(false);
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        assert_toolbar_names(true);
    }

    fn assert_toolbar_names(spanish: bool) {
        use gtk::glib::translate::{from_glib_full, ToGlibPtr};

        let toolbar = build_editor_toolbar();
        for (button, english, translated) in [
            (&toolbar.open, "Open PDF…", "Abrir PDF…"),
            (&toolbar.save, "Save", "Guardar"),
            (&toolbar.print, "Print", "Imprimir"),
            (&toolbar.export, "Export images", "Exportar imágenes"),
            (&toolbar.zoom_out, "Zoom out", "Alejar"),
            (&toolbar.zoom_in, "Zoom in", "Acercar"),
            (&toolbar.fit_width, "Fit width", "Ajustar al ancho"),
            (&toolbar.fit_page, "Fit page", "Ajustar a la página"),
            (toolbar.show_pages.upcast_ref(), "Pages", "Páginas"),
            (toolbar.show_tools.upcast_ref(), "Tools", "Herramientas"),
            (
                toolbar.show_comments.upcast_ref(),
                "Comments",
                "Comentarios",
            ),
            (
                &toolbar.find_previous,
                "Previous match",
                "Coincidencia anterior",
            ),
            (&toolbar.find_next, "Next match", "Coincidencia siguiente"),
        ] {
            let label = if spanish { translated } else { english };
            let accessible: &gtk::Accessible = button.as_ref();
            let expected = <str as ToGlibPtr<'_, *const std::ffi::c_char>>::to_glib_none(label);
            let mismatch: Option<gtk::glib::GString> = unsafe {
                from_glib_full(gtk::ffi::gtk_test_accessible_check_property(
                    accessible.to_glib_none().0,
                    gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
                    expected.0,
                ))
            };
            assert!(mismatch.is_none(), "{label}: {mismatch:?}");
            let tooltip = if button == &toolbar.export {
                if spanish {
                    "Exportar páginas como imágenes"
                } else {
                    "Export pages as images"
                }
            } else {
                label
            };
            assert!(button
                .tooltip_text()
                .is_some_and(|text| text.starts_with(tooltip)));
        }
    }

    /// The controls that have a key say so, like Open, Save, Print and Find
    /// always did — with the key read from the shortcut table.
    #[gtk::test]
    fn gtk_ui_history_zoom_fit_and_panel_tooltips_name_their_shortcut() {
        let toolbar = build_editor_toolbar();
        // Each group is wrapped in a `FlowBoxChild`; history sits two
        // groups before zoom.
        let history = toolbar
            .zoom_out
            .parent()
            .and_then(|zoom| zoom.parent())
            .and_then(|zoom| zoom.prev_sibling())
            .and_then(|position| position.prev_sibling())
            .and_then(|history| history.first_child())
            .expect("the history group sits two groups before zoom");
        let tooltip = |widget: Option<gtk::Widget>| {
            widget
                .and_then(|widget| widget.tooltip_text())
                .map(String::from)
        };
        assert_eq!(
            tooltip(history.first_child()).as_deref(),
            Some("Undo (Ctrl+Z)")
        );
        assert_eq!(
            tooltip(history.last_child()).as_deref(),
            Some("Redo (Ctrl+Y)")
        );
        for (button, expected) in [
            (&toolbar.zoom_out, "Zoom out (Ctrl+-)"),
            (&toolbar.zoom_in, "Zoom in (Ctrl++)"),
            (&toolbar.fit_width, "Fit width (Ctrl+1)"),
            (&toolbar.fit_page, "Fit page (Ctrl+2)"),
            (toolbar.show_pages.upcast_ref(), "Pages (F9)"),
            (toolbar.show_tools.upcast_ref(), "Tools (Shift+F9)"),
        ] {
            assert_eq!(button.tooltip_text().as_deref(), Some(expected));
        }
    }

    /// Every one of them is the table's own key: a key that moves there
    /// moves here.
    #[gtk::test]
    fn gtk_ui_a_tooltip_s_key_is_the_one_in_the_shortcut_table() {
        let toolbar = build_editor_toolbar();
        for (button, label_key, shortcut) in [
            (&toolbar.zoom_out, "editor-zoom-out", shortcuts::ZOOM_OUT),
            (&toolbar.zoom_in, "editor-zoom-in", shortcuts::ZOOM_IN),
            (&toolbar.fit_width, "editor-fit-width", shortcuts::FIT_WIDTH),
            (&toolbar.fit_page, "editor-fit-page", shortcuts::FIT_PAGE),
        ] {
            // Without a key the tooltip would be the bare label, and the
            // comparison below would hold without naming one.
            assert!(
                shortcuts::accel_label(shortcut.accel).is_some(),
                "it parses"
            );
            assert_eq!(
                button.tooltip_text().as_deref(),
                Some(shortcuts::tooltip_for(label_key, shortcut).as_str())
            );
        }
    }

    /// The document commands' tooltips name their key the same way.
    #[gtk::test]
    fn gtk_ui_open_print_and_find_tooltips_name_their_shortcut() {
        let toolbar = build_editor_toolbar();
        let find = toolbar
            .search_entry
            .ancestor(gtk::MenuButton::static_type())
            .expect("the Find entry sits behind a menu button");

        assert_eq!(
            toolbar.open.tooltip_text().as_deref(),
            Some("Open PDF… (Ctrl+O)")
        );
        assert_eq!(
            toolbar.print.tooltip_text().as_deref(),
            Some("Print (Ctrl+P)")
        );
        assert_eq!(
            find.tooltip_text().as_deref(),
            Some("Find in document (Ctrl+F)")
        );
    }

    /// The zoom readout opens the presets: the two fit modes by their
    /// buttons' names, then the fixed sizes as the readout prints them, each
    /// naming `zoom.preset` with an id [`zoom_preset`] knows.
    #[gtk::test]
    fn gtk_ui_the_zoom_readout_opens_the_presets() {
        let toolbar = build_editor_toolbar();

        assert!(toolbar.zoom_label.is_ancestor(&toolbar.zoom_menu));
        assert_eq!(
            toolbar.zoom_menu.tooltip_text().as_deref(),
            Some("Zoom level")
        );
        let sections = toolbar.zoom_menu.menu_model().expect("a zoom menu");
        assert_eq!(sections.n_items(), 2, "the presets, then the view options");
        let section = |index: i32| {
            sections
                .item_link(index, "section")
                .expect("a menu section")
        };
        let view = section(1);
        assert_eq!(view.n_items(), 1);
        assert_eq!(
            view.item_attribute_value(0, "action", None)
                .and_then(|value| value.get::<String>())
                .as_deref(),
            Some("win.show-annotations")
        );
        assert_eq!(
            view.item_attribute_value(0, "label", None)
                .and_then(|value| value.get::<String>())
                .as_deref(),
            Some("Show annotations")
        );
        let menu = section(0);
        let attribute = |index: i32, name: &str| -> Option<String> {
            menu.item_attribute_value(index, name, None)
                .and_then(|value| value.get::<String>())
        };
        let items: Vec<(String, String)> = (0..menu.n_items())
            .map(|index| {
                assert_eq!(attribute(index, "action").as_deref(), Some("zoom.preset"));
                (
                    attribute(index, "label").expect("a label"),
                    attribute(index, "target").expect("a target"),
                )
            })
            .collect();
        let labels: Vec<&str> = items.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Fit width",
                "Fit page",
                "50%",
                "75%",
                "100%",
                "125%",
                "150%",
                "200%",
                "400%"
            ]
        );
        let zooms: Vec<Option<Zoom>> = items
            .iter()
            .map(|(_, target)| zoom_preset(target))
            .collect();
        assert_eq!(
            zooms,
            [
                Some(Zoom::FitWidth),
                Some(Zoom::FitPage),
                Some(Zoom::Custom(0.5)),
                Some(Zoom::Custom(0.75)),
                Some(Zoom::Custom(1.0)),
                Some(Zoom::Custom(1.25)),
                Some(Zoom::Custom(1.5)),
                Some(Zoom::Custom(2.0)),
                Some(Zoom::Custom(4.0)),
            ]
        );
        assert_eq!(zoom_preset("300"), None);
    }

    /// A preset that sets what a key sets shows that key, read from the
    /// bindings: Fit width Ctrl+1, Fit page Ctrl+2, 100% Ctrl+0. The rest
    /// have none.
    #[gtk::test]
    fn gtk_ui_the_zoom_presets_show_the_key_that_sets_them() {
        let toolbar = build_editor_toolbar();
        let sections = toolbar.zoom_menu.menu_model().expect("a zoom menu");
        let menu = sections.item_link(0, "section").expect("the presets");
        let shown: Vec<(String, Option<String>)> = (0..menu.n_items())
            .map(|index| {
                let read = |name: &str| {
                    menu.item_attribute_value(index, name, None)
                        .and_then(|value| value.get::<String>())
                };
                (read("target").expect("a target"), read("accel"))
            })
            .collect();
        for (target, accel) in &shown {
            let expected = crate::app::window_commands::ZOOM_KEYS
                .iter()
                .find(|(_, zoom)| Some(*zoom) == zoom_preset(target))
                .map(|(shortcut, _)| shortcut.accel.to_owned());
            assert_eq!(accel, &expected, "{target}");
        }
        let keyed: Vec<(&str, &str)> = shown
            .iter()
            .filter_map(|(target, accel)| Some((target.as_str(), accel.as_deref()?)))
            .collect();
        assert_eq!(
            keyed,
            [
                ("fit-width", shortcuts::FIT_WIDTH.accel),
                ("fit-page", shortcuts::FIT_PAGE.accel),
                ("100", shortcuts::ZOOM_RESET.accel),
            ]
        );
    }

    /// The page field says what it does and which key reaches it.
    #[gtk::test]
    fn gtk_ui_the_page_field_names_itself_and_its_key() {
        let toolbar = build_editor_toolbar();

        assert_eq!(
            toolbar.page_entry.tooltip_text().as_deref(),
            Some("Go to page (Ctrl+L)")
        );
        assert!(toolbar.page_entry.is_editable());
        assert_eq!(
            toolbar.page_entry.next_sibling().as_ref(),
            Some(toolbar.page_total.upcast_ref::<gtk::Widget>())
        );
    }

    /// Save is the button and Save as is behind the arrow beside it: named
    /// for assistive technology, pointing at the window action, and greyed
    /// out exactly when Save is.
    #[gtk::test]
    fn gtk_ui_save_as_sits_beside_save_and_follows_it() {
        let toolbar = build_editor_toolbar();

        assert_eq!(
            toolbar.save.next_sibling().as_ref(),
            Some(toolbar.save_as.upcast_ref::<gtk::Widget>())
        );
        assert_eq!(
            toolbar.save.tooltip_text().as_deref(),
            Some("Save (Ctrl+S)")
        );
        assert_eq!(
            toolbar.save_as.tooltip_text().as_deref(),
            Some("Save as… (Ctrl+Shift+S)")
        );
        let menu = toolbar.save_as.menu_model().expect("the arrow has a menu");
        let attribute = |name: &str| {
            menu.item_attribute_value(0, name, None)
                .and_then(|value| value.get::<String>())
        };
        assert_eq!(menu.n_items(), 1);
        assert_eq!(attribute("label").as_deref(), Some("Save as…"));
        assert_eq!(attribute("action").as_deref(), Some("win.save-as"));

        assert!(!toolbar.save_as.is_sensitive(), "nothing to save yet");
        toolbar.save.set_sensitive(true);
        assert!(toolbar.save_as.is_sensitive());
        toolbar.save.set_sensitive(false);
        assert!(!toolbar.save_as.is_sensitive());
    }

    #[gtk::test]
    fn gtk_ui_toolbar_falls_back_to_text_if_an_icon_cannot_render() {
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        let content = button_content(Icon::Print, &tr("editor-print"), false);
        let image = content
            .first_child()
            .unwrap()
            .downcast::<gtk::Image>()
            .unwrap();
        let caption = content.last_child().unwrap().downcast::<Label>().unwrap();
        let paintable = image.paintable().expect("bundled Print icon must render");
        assert!(!caption.is_visible());
        image.set_paintable(None::<&gtk::gdk::Paintable>);
        assert!(caption.is_visible());
        assert_eq!(caption.text(), "Imprimir");
        assert!(!image.is_visible());
        image.set_paintable(Some(&paintable));
        assert!(!caption.is_visible());
        assert!(image.is_visible());
    }

    /// The property the whole module exists for: the bar's *minimum* width is
    /// one group, not the sum of every control, so a window narrower than the
    /// full bar wraps it instead of clipping controls off the right edge.
    ///
    /// Measured against the sum of the groups rather than against the
    /// `FlowBox`'s own natural width, and as a ratio rather than a pixel
    /// count. The sum is exactly what the old flat `GtkBox` demanded, so it
    /// is the number this has to beat — whereas `FlowBox`'s reported natural
    /// width turns out to be environment-dependent (it came back equal to the
    /// minimum under CI's Xvfb while reporting 1366px against the same 301px
    /// minimum locally), which made the original form of this assertion fail
    /// for a reason that had nothing to do with the property under test.
    #[gtk::test]
    fn gtk_ui_toolbar_minimum_width_is_one_group_not_the_whole_bar() {
        let toolbar = build_editor_toolbar();

        let (minimum, _, _, _) = toolbar.root.measure(Orientation::Horizontal, -1);
        let sum_of_groups = sum_of_child_widths(&toolbar.root);

        assert!(
            minimum * 2 <= sum_of_groups,
            "toolbar minimum {minimum} is not meaningfully below the {sum_of_groups} its groups \
             add up to; it is behaving like the plain GtkBox it replaced and will clip instead \
             of wrapping"
        );
    }

    /// What a horizontal `GtkBox` of the same children would have reported as
    /// its own minimum: the sum of their natural widths.
    fn sum_of_child_widths(container: &impl IsA<gtk::Widget>) -> i32 {
        std::iter::successors(container.as_ref().first_child(), |child| {
            child.next_sibling()
        })
        .map(|child| child.measure(Orientation::Horizontal, -1).1)
        .sum()
    }

    /// A wrap must move whole groups. `FlowBox`'s default cap of seven
    /// children per line happens to equal the group count today, so a group
    /// added without raising [`GROUP_COUNT`] would start the bar off already
    /// wrapped on a window with room to spare.
    #[gtk::test]
    fn gtk_ui_every_toolbar_group_can_share_one_row_when_wide_enough() {
        let toolbar = build_editor_toolbar();

        let groups = std::iter::successors(toolbar.root.first_child(), |child| child.next_sibling())
            .count() as u32;

        assert_eq!(groups, GROUP_COUNT);
        assert!(toolbar.root.max_children_per_line() >= groups);
    }
}
