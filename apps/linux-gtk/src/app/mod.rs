//! GTK4 shell application: window bootstrap, signal wiring, and the shared
//! constants the feature modules render against.
//!
//! The feature modules form a small dependency graph rather than a strict
//! layering: `document` drives `layout`/`render`/`search` on open, `render`
//! reads geometry from `layout`, and `print` reuses `render`'s rasterizer.
//! Cyclic references between sibling modules are fine — it is all one crate.

mod annotation_visibility;
mod annotations;
mod arming;
mod brand;
mod canvas_keys;
mod comments;
mod content_edit;
mod context_menu;
mod dialog;
mod document;
mod drag_copy;
mod duplicate;
mod editor_toolbar;
mod escape;
mod export;
mod feedback;
mod forms;
mod freetext_overlay;
mod guides;
mod home;
mod i18n;
mod icons;
mod input;
mod layout;
mod measure_unit;
mod metadata;
mod mode_bar;
mod nudge;
mod organize;
mod page_field;
mod page_grid;
mod page_menu;
mod page_stack;
mod palette;
mod pan;
mod perf;
mod print;
mod protect;
mod recovery;
mod render;
mod resident_pages;
mod rulers;
mod save_state;
mod search;
mod selection;
mod selection_toolbar;
mod session_state;
mod shell;
mod shortcuts;
mod side_panel;
mod sign;
mod signature;
mod state;
mod tabs;
mod theme;
mod thumbnails;
mod tools_panel;
mod wheel_zoom;
mod window_commands;
mod write;
mod z_order;

#[cfg(test)]
mod test_fixtures;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod ui_tests;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    gio, glib, Application, ApplicationWindow, Box as GtkBox, Label, Orientation, Overlay, Paned,
    PolicyType, ScrolledWindow, Stack,
};

use annotations::add_annotation_toolbar;
use brand::build_app_mark;
use document::{
    confirm_closing_edits, new_blank_document, open_sample, show_file_chooser, SampleKind,
};
use editor_toolbar::build_editor_toolbar;
use home::{build_home, EDITOR_PAGE, HOME_PAGE};
use i18n::tr;
use layout::{current_zoom_factor, refresh_layout, set_zoom, Zoom};
use print::print_document;
use render::update_viewport;
use shell::install_shell_css;
use side_panel::{collapsible, Column};
use sign::{build_sign_content, connect_sign_toolbar};
use state::{Viewer, ViewerState};
use write::{save, save_as};

const APPLICATION_ID: &str = "org.vitela.Pdf";
/// Vertical gap between stacked page widgets. Shared by the page box in
/// [`build_ui`] and the geometry walks in `layout` that must mirror it.
pub(crate) const PAGE_GAP: i32 = 12;
/// How wide the tools column opens, in logical pixels. Never forced: a panel
/// whose controls need more still gets it, since a narrower column folds.
const TOOLS_PANEL_WIDTH: i32 = 360;
/// The window's size on a first run, and whenever no earlier size is
/// remembered (`session_state`).
const DEFAULT_WINDOW_SIZE: (i32, i32) = (1000, 800);

/// Private construction result shared by production startup and crate-local GTK tests.
#[derive(Clone)]
struct BuiltUi {
    window: ApplicationWindow,
    viewer: Viewer,
    /// Read by tests only: production wires the bar once and never looks
    /// at it again — it follows the stacks on its own.
    #[cfg_attr(not(test), allow(dead_code))]
    mode_bar: mode_bar::ModeBar,
    /// Read by tests only, like `mode_bar`: production reaches the palette
    /// through `win.command-palette`.
    #[cfg_attr(not(test), allow(dead_code))]
    palette: palette::Palette,
    /// The dividers and panel toggles whose state `session_state` restores
    /// and remembers.
    chrome: session_state::Chrome,
}

pub fn run() -> glib::ExitCode {
    let application = Application::builder()
        .application_id(APPLICATION_ID)
        // The shipped .desktop entry launches with `Exec=vitela %F`; without
        // this flag GApplication rejects the file argument outright instead
        // of emitting `open` below.
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    let built_ui: Rc<RefCell<Option<BuiltUi>>> = Rc::new(RefCell::new(None));

    application.connect_activate({
        let built_ui = built_ui.clone();
        move |application| {
            let first = built_ui.borrow().is_none();
            let ui = ensure_built(&built_ui, application);
            if first {
                // Before the window is shown: it opens at the size it had.
                session_state::install(&ui.window, &ui.viewer, &ui.chrome);
            }
            ui.window.present();
            if first {
                recovery::install(&ui.window, &ui.viewer);
            }
        }
    });
    // The PDF fonts the text editor loaded live in a per-process temp dir.
    application.connect_shutdown(|_| content_edit::camouflage::remove_font_files());
    application.connect_open({
        let built_ui = built_ui.clone();
        move |application, files, _hint| {
            let first = built_ui.borrow().is_none();
            let ui = ensure_built(&built_ui, application);
            if first {
                session_state::install(&ui.window, &ui.viewer, &ui.chrome);
            }
            ui.window.present();
            // A file-manager "Open With" of several files opens one tab each.
            let paths: Vec<_> = files.iter().filter_map(gio::File::path).collect();
            // Offered beside the file being opened: a restore is queued behind
            // it and opens in a tab of its own.
            if first {
                recovery::install(&ui.window, &ui.viewer);
            }
            tabs::open_paths(&ui.window, &ui.viewer, paths);
        }
    });
    application.run()
}

/// Builds the window on the first `activate`/`open` and reuses it for every
/// later one, so a second file-manager launch opens a tab in the already-open
/// window instead of spawning a second window.
fn ensure_built(built_ui: &Rc<RefCell<Option<BuiltUi>>>, application: &Application) -> BuiltUi {
    if let Some(built) = built_ui.borrow().as_ref() {
        return built.clone();
    }
    let built = build_ui(application);
    *built_ui.borrow_mut() = Some(built.clone());
    built
}

fn build_ui(application: &Application) -> BuiltUi {
    install_shell_css();
    let window = ApplicationWindow::builder()
        .application(application)
        .default_width(DEFAULT_WINDOW_SIZE.0)
        .default_height(DEFAULT_WINDOW_SIZE.1)
        .title("Vitela")
        .build();

    // Built as one unit by its own module — grouped, and wrapping onto more
    // rows instead of clipping when the window is narrow. See
    // `editor_toolbar` for why that is not optional. Destructured here so the
    // wiring below reads against the controls themselves rather than through
    // a struct that exists only to carry them across the module boundary.
    let editor_toolbar::EditorToolbar {
        root: toolbar,
        open: open_button,
        sample_actions,
        print: print_button,
        save: save_button,
        save_as: _,
        export: export_button,
        page_entry,
        page_total,
        zoom_out,
        zoom_label,
        zoom_menu: _,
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
    } = build_editor_toolbar();

    let status = Label::new(Some(&tr(document::idle_status_key(
        document::SAMPLES_OFFERED,
    ))));
    status.set_xalign(0.0);
    // A status line is the least important thing on screen and the widest
    // string in the shell, and an un-ellipsized `Label` reports its full text
    // width as a *minimum* — which becomes the window's. Ellipsizing lets a
    // long message shorten itself rather than force the window wider than the
    // screen; `status.text()` still returns the message in full.
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    // Ellipsizing costs the user the tail of every long message. Mirroring
    // the text into the tooltip keeps it readable without letting it drive
    // the window's width again. Wired to the property rather than to the
    // callers, so a message added later cannot forget to bring its tooltip
    // along.
    //
    // This line carries ambient information only — the visible pages, an
    // armed tool, work in progress. Failures, refusals and finished work are
    // toasts (`feedback`), which the next message here cannot overwrite.
    status.connect_label_notify(|label| label.set_tooltip_text(Some(&label.text())));

    // Its own row rather than more widgets on this one: twelve annotation
    // controls do not belong in the same horizontal budget as open/zoom/
    // search/print, and stacking them there pushed the window's minimum width
    // past the screen (see `annotations::add_annotation_toolbar`).
    let (annotation_toolbar, annotation_row) = add_annotation_toolbar();
    // The content-edit controls and the page they live on, built as one unit
    // by their own module — the tools panel's "Edit" page, which is where the
    // mode bar's "Edit" mode lands. They used to be five bare
    // buttons appended here and dropped into a "Content" section of the Tools
    // tab; `content_edit::panel` documents what that cost the user.
    //
    // Destructured, like `editor_toolbar` above, so the wiring below reads
    // against the controls themselves rather than through a struct that only
    // exists to carry them across the module boundary.
    let (edit_controls, edit_content) = content_edit::panel::build_edit_content();
    let content_edit::panel::EditContent {
        mode: content_edit_button,
        insert_text: insert_text_button,
        delete_text: delete_text_button,
        insert_image: insert_image_button,
        delete_image: delete_image_button,
        replace_image: replace_image_button,
        delete_path: delete_path_button,
        add_watermark: add_watermark_button,
        style_toggles,
        copy_format,
        panel: edit_panel,
    } = edit_controls;

    // The forms-edit toolbar and style inspector (T-141), destined for the
    // tools panel's "Fill & Sign" page rather than this row — see
    // `tools_panel::build_tools_panel`'s `forms_content` parameter.
    let (form_field_toolbar, forms_content) = forms::build_forms_content();
    // The signing section of the same "Fill & Sign" page (Batch B23 Fase 2),
    // destined for `tools_panel::build_tools_panel`'s `sign_content`
    // parameter alongside `forms_content` — see that function for how the
    // two are stacked on one page.
    let (
        choose_signing_certificate,
        choose_pkcs11_certificate,
        choose_nss_certificate,
        signed_indicator,
        sign_content,
    ) = build_sign_content();
    // The drawn-signature entry joins the same section (T-088).
    let draw_signature = signature::build_draw_signature_button(&sign_content);

    let pages = GtkBox::new(Orientation::Vertical, PAGE_GAP);
    pages.set_halign(gtk::Align::Center);
    let scroll = ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&pages)
        .build();
    scroll.add_css_class("canvas-frame");
    scroll.update_property(&[gtk::accessible::Property::Label(&tr(
        "editor-document-pages",
    ))]);

    // The mark rides above the scroller instead of replacing it, so the view
    // keeps its allocation while the empty state is up: the fit width the
    // layout module measures from `scroll` is right on the first paint of a
    // document rather than one resize behind it.
    let app_mark = build_app_mark();
    let page_area = Overlay::new();
    // Explicit rather than left to propagate from `scroll`: this is the one
    // pane that must claim the space the two `Paned`s below leave over, and
    // that has to be a stated fact about `page_area` itself, not an inference
    // GTK draws from its child — see `tools_panel`'s `set_hexpand(false)` for
    // why an inferred answer is not to be trusted here.
    page_area.set_hexpand(true);
    page_area.set_child(Some(&scroll));
    page_area.add_overlay(&app_mark);
    // Above the pages, beside whatever is selected in content-edit mode.
    let content_quick_actions = content_edit::quick_actions::build();
    page_area.add_overlay(&content_quick_actions.root);
    let selection_toolbar = selection_toolbar::Toolbar::build();
    page_area.add_overlay(&selection_toolbar.root);

    let page_navigation = GtkBox::new(Orientation::Vertical, 4);
    page_navigation.add_css_class("page-navigation");
    page_navigation.update_property(&[gtk::accessible::Property::Label(&tr("editor-pages"))]);
    let page_navigation_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(PolicyType::Never)
        .child(&page_navigation)
        .build();
    let navigation_panel = GtkBox::new(Orientation::Vertical, 10);
    navigation_panel.add_css_class("navigation-panel");
    navigation_panel.set_hexpand(false);
    navigation_panel.set_width_request(144);
    let navigation_heading = Label::new(Some(&tr("editor-pages")));
    navigation_heading.set_xalign(0.0);
    navigation_heading.add_css_class("panel-heading");
    navigation_panel.append(&navigation_heading);
    navigation_panel.append(&page_navigation_scroll);

    let (metadata_panel, metadata_content) = metadata::build_metadata_panel();
    let (tools_content, tools_stack) = tools_panel::build_tools_panel(
        &annotation_row,
        &annotation_toolbar.appearance.root,
        &edit_content,
        &forms_content,
        &sign_content,
        &metadata_content,
    );
    let tools_panel = GtkBox::new(Orientation::Vertical, 10);
    tools_panel.add_css_class("tools-panel");
    tools_panel.update_property(&[gtk::accessible::Property::Label(&tr("editor-tools-panel"))]);
    tools_panel.set_hexpand(false);
    // No `width_request`. The 220 that used to be here was never the real
    // floor anyway — the old tab strip's own 400px was — and with the strip
    // gone (the mode bar drives the pages now), the honest minimum is
    // whatever the controls inside actually need. A hard request on top of
    // that would only make the divider collapse the column earlier than it
    // has to. The *initial* width is the `Paned` position below, not a
    // minimum.
    tools_panel.append(&tools_content);
    let tools_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(PolicyType::Never)
        .child(&tools_panel)
        .build();

    // Each column goes into the `Paned` through a slot that can fold it away
    // while staying visible itself — which is what keeps the divider's own
    // separator on screen to drag back. See `side_panel::collapsible`.
    let navigation_slot = collapsible(&navigation_panel);
    let tools_slot = collapsible(&tools_scroll);

    // Nav | (canvas | tools), both boundaries user-draggable — a plain
    // `GtkBox` has no drag handle of its own, so the three-column layout
    // needs two nested `Paned`s rather than one flat row.
    let canvas_tools_paned = Paned::new(Orientation::Horizontal);
    canvas_tools_paned.set_wide_handle(true);
    canvas_tools_paned.set_hexpand(true);
    let (rulers, canvas) = rulers::build(&page_area);
    // The comments column rides beside the canvas, inside the pane the
    // tools divider resizes, at a fixed width of its own: the divider and
    // the tools column's remembered width stay exactly as they were.
    let comments_column = comments::Column::build(show_comments);
    let canvas_row = GtkBox::new(Orientation::Horizontal, 0);
    canvas_row.set_hexpand(true);
    canvas.set_hexpand(true);
    canvas_row.append(&canvas);
    canvas_row.append(&comments_column.root);
    canvas_tools_paned.set_start_child(Some(&canvas_row));
    canvas_tools_paned.set_end_child(Some(&tools_slot));
    // The canvas absorbs a window resize; the tools panel keeps the width the
    // user last dragged it to, the same way a code editor's side panel does.
    // `resize_*_child` (window resize) and `shrink_*_child` (how far a drag
    // may push a boundary) are different axes; only the first is pinned here —
    // `side_panel::connect` explains why `shrink_*_child` must stay `true`.
    canvas_tools_paned.set_resize_start_child(true);
    canvas_tools_paned.set_resize_end_child(false);
    // The tools column's opening width, from its own (right) edge — a start
    // position here would scale the panel with the window instead of the page.
    side_panel::open_at(&canvas_tools_paned, Column::End, TOOLS_PANEL_WIDTH);

    let nav_paned = Paned::new(Orientation::Horizontal);
    nav_paned.set_wide_handle(true);
    nav_paned.set_hexpand(true);
    nav_paned.set_start_child(Some(&navigation_slot));
    nav_paned.set_end_child(Some(&canvas_tools_paned));
    nav_paned.set_resize_start_child(false);
    nav_paned.set_resize_end_child(true);
    nav_paned.set_position(144);

    // Both columns, both directions: the toggle folds a column away and
    // brings it back, and so does dragging the divider across the width the
    // column needs to draw in.
    side_panel::connect(&nav_paned, Column::Start, &navigation_slot, &show_pages);
    side_panel::connect(&canvas_tools_paned, Column::End, &tools_slot, &show_tools);

    // The editor is one page of the window's view stack; Home (added below,
    // once the `Viewer` it wires against exists) is the other. The toolbar
    // rides *inside* this page rather than above the stack: every control on
    // it acts on the open document — zoom, print, find-in-page — and none of
    // them mean anything on Home, which carries a header of its own.
    let editor_page = GtkBox::new(Orientation::Vertical, 0);
    nav_paned.set_vexpand(true);
    editor_page.append(&toolbar);
    editor_page.append(&nav_paned);

    let view_stack = Stack::new();
    view_stack.set_hexpand(true);
    view_stack.set_vexpand(true);
    // Same reasoning as `tools_panel`'s own stack: left homogeneous, the
    // stack would allocate every page the size of the widest and tallest
    // one, so Home's two-column body would become the editor's minimum size
    // — and the editor's, Home's.
    view_stack.set_hhomogeneous(false);
    view_stack.set_vhomogeneous(false);
    view_stack.add_named(&editor_page, Some(EDITOR_PAGE));

    let (organize_panel, organize_page) = organize::build_organize_panel();
    view_stack.add_named(&organize_page, Some(organize::ORGANIZE_PAGE));

    // The mode bar and the status bar stay outside the stack: switching
    // views must not move the navigation or drop the last message shown.
    let mode_bar = mode_bar::build_mode_bar();
    let main = GtkBox::new(Orientation::Horizontal, 0);
    main.add_css_class("editor-main");
    main.set_vexpand(true);
    // The tab strip rides above the stack rather than inside the editor
    // page, so it stays put between the editor and Organize — the two
    // screens that show the active document. `tabs` hides it everywhere else.
    let tab_strip = tabs::build_strip();
    let stage = GtkBox::new(Orientation::Vertical, 0);
    stage.set_hexpand(true);
    stage.set_vexpand(true);
    stage.append(&tab_strip.root);
    stage.append(&view_stack);
    main.append(&stage);

    let footer = GtkBox::new(Orientation::Horizontal, 12);
    footer.add_css_class("status-bar");
    status.set_hexpand(true);
    footer.append(&status);
    let footer_page = Label::new(None);
    footer_page.set_tooltip_text(Some(&tr("editor-footer-page-tooltip")));
    footer_page.set_visible(false);
    view_stack.connect_visible_child_name_notify({
        let page = footer_page.clone();
        move |stack| {
            page.set_visible(
                stack.visible_child_name().as_deref() == Some(EDITOR_PAGE)
                    && !page.text().is_empty(),
            );
        }
    });
    footer.append(&footer_page);
    let page_dimensions = Label::new(None);
    page_dimensions.set_tooltip_text(Some(&tr("editor-page-dimensions")));
    page_dimensions.set_visible(false);
    view_stack.connect_visible_child_name_notify({
        let dimensions = page_dimensions.clone();
        move |stack| {
            dimensions.set_visible(
                stack.visible_child_name().as_deref() == Some(EDITOR_PAGE)
                    && !dimensions.text().is_empty(),
            );
        }
    });
    footer.append(&page_dimensions);
    let footer_zoom = Label::new(None);
    footer_zoom.set_tooltip_text(Some(&tr("editor-effective-zoom")));
    footer_zoom.set_visible(false);
    zoom_label
        .bind_property("label", &footer_zoom, "label")
        .sync_create()
        .build();
    view_stack.connect_visible_child_name_notify({
        let zoom = footer_zoom.clone();
        move |stack| zoom.set_visible(stack.visible_child_name().as_deref() == Some(EDITOR_PAGE))
    });
    footer.append(&footer_zoom);
    // Beside the readouts rather than in the status line: it stays when the
    // next message replaces the last. `tabs::sync` writes and shows it.
    let save_state = save_state::build_label();
    footer.append(&save_state);
    let pointer_coordinates = Label::new(None);
    pointer_coordinates.set_tooltip_text(Some(&tr("editor-pointer-tooltip")));
    pointer_coordinates.set_visible(false);
    view_stack.connect_visible_child_name_notify({
        let coordinates = pointer_coordinates.clone();
        move |stack| {
            if stack.visible_child_name().as_deref() != Some(EDITOR_PAGE) {
                coordinates.set_text("");
                coordinates.set_visible(false);
            }
        }
    });
    footer.append(&pointer_coordinates);
    footer.append(&rulers.toggle);
    footer.append(&rulers.clear);
    let page_grid = page_grid::PageGrid::build();
    footer.append(&page_grid.menu);
    let content = GtkBox::new(Orientation::Vertical, 0);
    content.add_css_class("vitela-shell");
    content.append(&mode_bar.root);
    content.append(&main);
    content.append(&footer);
    // The window's content sits in an overlay so the command palette can
    // float over every screen without a window of its own (B27 decision 5).
    // An overlay sizes and allocates to its main child alone, so the layout
    // under it is unchanged.
    let root = Overlay::new();
    root.set_child(Some(&content));
    // Outcomes — errors, refusals, finished work — float over the content
    // instead of sharing the status line the viewport keeps rewriting. On
    // the root overlay, not the page area: Home and Organize report too.
    let feedback = feedback::Feedback::new();
    root.add_overlay(feedback.toasts.widget());
    window.set_child(Some(&root));

    // A `SimpleAction` starts enabled, and `update_annotation_controls` — the
    // one place that maintains these — returns early when no document is open.
    // Without this the toolbar would offer Undo and Redo on an empty window,
    // before any history exists to act on. `print_button` and `save_button`
    // start closed for the same reason, a few lines above.
    let undo_action = gio::SimpleAction::new(shortcuts::UNDO.action, None);
    let redo_action = gio::SimpleAction::new(shortcuts::REDO.action, None);
    undo_action.set_enabled(false);
    redo_action.set_enabled(false);

    let viewer = Viewer {
        view_stack,
        tools_stack,
        scroll,
        pages,
        page_navigation,
        metadata: metadata_panel,
        organize: organize_panel,
        app_mark,
        status,
        footer_page,
        page_dimensions,
        footer_zoom,
        save_state,
        pointer_coordinates,
        rulers,
        page_grid,
        feedback,
        page_entry,
        page_total,
        zoom_label,
        search_entry,
        find_previous,
        find_next,
        match_case,
        search_count,
        print_button,
        save_button,
        export_button,
        undo_action,
        redo_action,
        annotation_buttons: annotation_toolbar,
        content_edit_button,
        insert_text_button,
        delete_text_button,
        insert_image_button,
        delete_image_button,
        replace_image_button,
        delete_path_button,
        add_watermark_button,
        edit_panel,
        content_quick_actions,
        selection_toolbar,
        style_toggles,
        copy_format,
        forms: form_field_toolbar,
        choose_signing_certificate,
        choose_pkcs11_certificate,
        choose_nss_certificate,
        signed_indicator,
        draw_signature,
        state: Rc::new(RefCell::new(ViewerState {
            generation: 0,
            session_id: 0,
            session: None,
            viewport_deferred: false,
            active_tool: None,
            keep_tool_armed: false,
            drawing_styles: state::DrawingStyles::default(),
            recent_colors: annotations::RecentColors::default(),
            markup_color: annotations::DEFAULT_MARKUP_COLOR,
            content_edit_mode: false,
            content_insert_mode: None,
            content_clip: None,
            format_painter: Default::default(),
            preview_refresh_in_flight: false,
            pending_view: None,
            preview_refresh_pending: None,
            form_edit_mode: false,
            form_field_kind: None,
            password_dialog: None,
            import_password_dialog: None,
            import_cancellation: None,
            pfx_dialog: None,
            pkcs11_dialog: None,
            nss_dialog: None,
            sign_picker_dialog: None,
            pending_tool: None,
            palette_open: false,
            annotations_hidden: false,
            signature: state::SignatureState {
                store: signature::default_store(),
                dialog: None,
                armed: None,
            },
        })),
        // Disabled until `recovery::install` — which only `run` calls — gives
        // it a directory, so a window built by a test never writes one.
        recovery: Default::default(),
        remembered: Default::default(),
        tabs: Default::default(),
        tab_strip,
        blocking_prompts: Default::default(),
        jobs_in_flight: Default::default(),
        writing: Default::default(),
        hand_shown: Default::default(),
        thumbnails: thumbnails::Thumbnails::new(),
        rail_pass_scheduled: Default::default(),
        comments: comments_column,
    };

    // Built last, and by its own module: every control on Home acts through
    // the `Viewer`, so there is nothing for this function to wire afterwards
    // — unlike `editor_toolbar`, whose controls it has to connect itself.
    let home = build_home(&window, &viewer);
    viewer.view_stack.add_named(&home.root, Some(HOME_PAGE));
    viewer.view_stack.set_visible_child_name(HOME_PAGE);
    connect_viewport_updates(&viewer);
    rulers::connect(&viewer);
    guides::connect(&viewer, &page_area);
    page_grid::connect(&viewer);
    document::rail::connect(&viewer, &page_navigation_scroll);
    tabs::connect(&viewer);
    write::connect_pending_view(&viewer);
    search::connect(application, &window, &viewer);
    annotations::connect_annotation_toolbar(&viewer);
    content_edit::connect_toggle(&viewer);
    content_edit::connect_insert_toggles(&viewer);
    content_edit::inspector::connect(&viewer);
    content_edit::quick_actions::connect(&viewer);
    selection_toolbar::connect(&viewer);
    forms::connect_forms_toolbar(&viewer);
    connect_sign_toolbar(&window, &viewer);
    signature::connect_signature(&viewer);
    metadata::connect_metadata_panel(&viewer);
    organize::connect_organize_panel(&window, &viewer);
    viewer.delete_text_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| content_edit::block::delete_text(&viewer)
    });
    viewer.delete_image_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| content_edit::image::delete_selected(&viewer)
    });
    viewer.delete_path_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            content_edit::path::delete_selected(&viewer);
        }
    });
    viewer.replace_image_button.connect_clicked({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_| content_edit::image::replace_selected(&window, &viewer)
    });
    viewer.add_watermark_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| content_edit::watermark::begin_watermark(&viewer)
    });
    // After Home is on the stack, so the first sync already reads it.
    mode_bar::connect(&mode_bar, &window, &viewer);
    // Window-level, not page-level: the pointer is rarely over the page that
    // holds the selection by the time the user reaches for Ctrl+C.
    selection::connect_copy(application, &window, &viewer);
    input::connect_paste(application, &window, &viewer);
    input::connect_window_file_drop(&page_area, &viewer);
    wheel_zoom::connect(&page_area, &viewer);
    pan::connect(&window, &page_area, &viewer);
    canvas_keys::connect(&window, &page_area, &viewer);
    page_menu::connect_canvas_key(&viewer);
    annotations::connect_delete_shortcut(application, &window, &viewer);
    duplicate::connect_shortcut(application, &window, &viewer);
    z_order::connect_shortcuts(application, &window, &viewer);
    content_edit::groups::act::connect_shortcuts(application, &window, &viewer);
    content_edit::locks::act::connect_shortcut(application, &window, &viewer);
    escape::connect(application, &window, &viewer);
    content_edit::block::connect_retype_shortcut(application, &window, &viewer);
    content_edit::style_toggles::connect(application, &window, &viewer);
    content_edit::text_look::connect(&viewer);
    content_edit::format_painter::connect(application, &window, &viewer);
    content_edit::clipboard::connect_cut_shortcut(application, &window, &viewer);
    annotations::connect_history_shortcuts(application, &window, &viewer);
    zoom_out.connect_clicked({
        let viewer = viewer.clone();
        move |_| step_zoom(&viewer, false)
    });
    zoom_in.connect_clicked({
        let viewer = viewer.clone();
        move |_| step_zoom(&viewer, true)
    });
    fit_width.connect_clicked({
        let viewer = viewer.clone();
        move |_| set_zoom(&viewer, Zoom::FitWidth)
    });
    fit_page.connect_clicked({
        let viewer = viewer.clone();
        move |_| set_zoom(&viewer, Zoom::FitPage)
    });
    // The zoom menu's presets: one action, the preset's id its parameter.
    let zoom_preset = gio::SimpleAction::new("preset", Some(glib::VariantTy::STRING));
    zoom_preset.connect_activate({
        let viewer = viewer.clone();
        move |_, parameter| {
            if let Some(zoom) = parameter
                .and_then(|parameter| parameter.str())
                .and_then(editor_toolbar::zoom_preset)
            {
                set_zoom(&viewer, zoom);
            }
        }
    });
    zoom_actions.add_action(&zoom_preset);
    page_field::connect(application, &window, &viewer);
    viewer.print_button.connect_clicked({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_| print_document(&window, &viewer)
    });
    viewer.save_button.connect_clicked({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_| save(&window, &viewer)
    });
    // No accelerator of its own: the export dialog is a deliberate stop, not
    // a gesture to repeat, and the standard shortcut set has no slot for it.
    viewer.export_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| export::begin_export(&viewer)
    });
    window.connect_close_request({
        let viewer = viewer.clone();
        move |window| confirm_closing_edits(window, &viewer)
    });
    let palette = palette::install(&window, &viewer, &root);
    connect_standard_shortcuts(application, &window, &viewer, &palette);
    window_commands::connect(application, &window, &viewer, &show_pages, &show_tools);
    annotation_visibility::connect(application, &window, &viewer);
    tabs::connect_shortcuts(application, &window, &viewer);
    comments::connect(application, &window, &viewer);
    shortcuts::help::connect(application, &window);
    // After every text-editing key is bound (copy, paste, cut, history,
    // above), so its first sync sees them all.
    shortcuts::connect_search_field_handoff(
        application,
        &window,
        [
            viewer.search_entry.clone().upcast(),
            palette.search_field(),
            viewer.page_entry.clone().upcast(),
        ],
    );

    open_button.connect_clicked({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_| show_file_chooser(&window, &viewer)
    });
    let action_sample_plain = gio::SimpleAction::new("plain", None);
    action_sample_plain.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| open_sample(&window, &viewer, SampleKind::Plain)
    });
    sample_actions.add_action(&action_sample_plain);
    let action_sample_aes128 = gio::SimpleAction::new("aes128", None);
    action_sample_aes128.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| open_sample(&window, &viewer, SampleKind::Aes128)
    });
    sample_actions.add_action(&action_sample_aes128);
    let action_sample_rc4128 = gio::SimpleAction::new("rc4128", None);
    action_sample_rc4128.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| open_sample(&window, &viewer, SampleKind::Rc4128)
    });
    sample_actions.add_action(&action_sample_rc4128);

    BuiltUi {
        window,
        viewer,
        mode_bar,
        palette,
        chrome: session_state::Chrome {
            pages_paned: nav_paned,
            tools_paned: canvas_tools_paned,
            show_pages,
            show_tools,
        },
    }
}

pub(crate) fn navigate_to_page(viewer: &Viewer, page_index: usize) {
    let offset = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        if page_index >= session.page_stack.len() {
            return;
        }
        session.page_stack.top(page_index)
    };
    viewer.scroll.vadjustment().set_value(offset);
}

/// Adds the standard window commands that already have shell handlers. Copy,
/// undo, and redo are installed by their feature modules because their enabled
/// state is owned there; Find and its two steps by `search`, the view
/// commands by `window_commands`, the tab steps by `tabs`.
fn connect_standard_shortcuts(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
    palette: &palette::Palette,
) {
    let open = gio::SimpleAction::new(shortcuts::OPEN.action, None);
    open.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| show_file_chooser(&window, &viewer)
    });
    window.add_action(&open);
    shortcuts::OPEN.install(application);

    let save_action = gio::SimpleAction::new(shortcuts::SAVE.action, None);
    save_action.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| save(&window, &viewer)
    });
    window.add_action(&save_action);
    shortcuts::SAVE.install(application);

    let save_as_action = gio::SimpleAction::new(shortcuts::SAVE_AS.action, None);
    save_as_action.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| save_as(&window, &viewer)
    });
    window.add_action(&save_as_action);
    shortcuts::SAVE_AS.install(application);

    let print = gio::SimpleAction::new(shortcuts::PRINT.action, None);
    print.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| print_document(&window, &viewer)
    });
    window.add_action(&print);
    shortcuts::PRINT.install(application);

    let new = gio::SimpleAction::new(shortcuts::NEW.action, None);
    new.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| new_blank_document(&window, &viewer)
    });
    window.add_action(&new);
    shortcuts::NEW.install(application);

    let close_tab = gio::SimpleAction::new(shortcuts::CLOSE_TAB.action, None);
    close_tab.connect_activate({
        let window = window.clone();
        let viewer = viewer.clone();
        move |_, _| tabs::close::close_active(&window, &viewer)
    });
    window.add_action(&close_tab);
    shortcuts::CLOSE_TAB.install(application);

    let command_palette = gio::SimpleAction::new(shortcuts::COMMAND_PALETTE.action, None);
    command_palette.connect_activate({
        let palette = palette.clone();
        move |_, _| palette.toggle()
    });
    window.add_action(&command_palette);
    shortcuts::COMMAND_PALETTE.install(application);
}

/// Whether the Edit page's three target-gated controls are usable, and
/// applies it — the content-edit twin of
/// `annotations::toolbar::update_annotation_controls`.
///
/// The three do not share a gate, only a shape. "Delete image" and "Replace
/// image" (T-162) wait on an image being **selected** — and on two further
/// conditions of their own, which [`content_edit::ImageControls`] owns;
/// "Delete text" waits on a text block being **selected** by a click, or on
/// an inline editor being **open over an existing run** (F2, a double
/// click). Both halves still answer the same question, so they are answered
/// in one place: a control that is off, and a sentence saying what it is
/// waiting for.
///
/// Called wherever `update_annotation_controls` already is (document
/// open/close, content-edit mode toggle, and every undo/redo step —
/// `annotations::command::history`), after every image
/// select/deselect/delete/replace inside `content_edit::image`, and from
/// every open and every teardown of an editor in `content_edit::editor`.
///
/// Called often, and deliberately: the image half's answer depends on the
/// `EditLog`, which every one of those moments can change, and it is
/// recomputed rather than cached precisely so that none of them can leave it
/// stale. Resolving it is a log scan — see [`content_edit::image_controls`].
pub(crate) fn update_content_edit_controls(viewer: &Viewer) {
    content_edit::inspector::refresh(viewer);
    let state = viewer.state.borrow();
    // The image half is one value, resolved where the reasoning about it
    // lives (`content_edit::image_controls`); this function's remaining job
    // for it is to spend that value on widgets. The text half is still
    // answered inline because its only question is the one below.
    let images = content_edit::image_controls(state.session.as_ref());
    let editable = state
        .session
        .as_ref()
        .filter(|session| session.content_edit_access.refusal().is_none());
    // An insertion's blank box is not a target: there is no run on the page
    // to remove, and nothing recorded for it to undo.
    let text_editing = editable.is_some_and(|session| {
        session
            .content_editor
            .as_ref()
            .is_some_and(|editor| !editor.is_insertion)
    });
    let paragraph_editing = editable.is_some_and(|session| {
        session.content_editor.as_ref().is_some_and(|editor| {
            matches!(
                editor.field,
                crate::app::state::EditorField::Paragraph { .. }
            )
        })
    });
    let text_selected = editable.is_some_and(|session| session.selected_text_block.is_some());
    let text_enabled = text_editing || text_selected;
    // The run or block Delete text would remove: an unsaved insertion is
    // removable only through a checkpoint (`content_edit::editor::removable`).
    let text_removable = editable.is_some_and(|session| {
        let target = session
            .content_editor
            .as_ref()
            .map(|editor| (&editor.run, &editor.block))
            .or_else(|| {
                session
                    .selected_text_block
                    .as_ref()
                    .map(|selected| (&selected.run, &selected.block))
            });
        target.is_some_and(|(run, block)| content_edit::editor::removable(session, run, block))
    });
    let locked = (state.session.as_ref())
        .is_some_and(|session| content_edit::locks::selected_refusal(session).is_some());
    let paths_enabled = state.session.as_ref().is_some_and(|session| {
        session.content_edit_access.refusal().is_none() && session.selected_path.is_some()
    });
    drop(state);
    viewer
        .delete_image_button
        .set_sensitive(images.delete_enabled());
    viewer
        .replace_image_button
        .set_sensitive(images.replace_enabled());
    viewer.edit_panel.image_hint.set_text(&images.hint());
    viewer
        .delete_path_button
        .set_sensitive(paths_enabled && !locked);
    viewer
        .edit_panel
        .path_hint
        .set_text(&tr(if paths_enabled && locked {
            content_edit::locks::LOCKED
        } else if paths_enabled {
            content_edit::path::PATH_SELECTED
        } else {
            content_edit::panel::NO_SHAPE_SELECTED
        }));
    viewer
        .delete_text_button
        .set_sensitive(text_enabled && text_removable && !locked);
    // The Delete key's action is enabled off the path, image and text block
    // selections too; Esc and F2 off the selections they act on.
    annotations::update_annotation_controls(viewer);
    content_edit::clipboard::update_cut_action(viewer);
    // Esc's action, and the armed tool's cursor on pages built or brought
    // back since it was armed: every session install and tab switch ends
    // here.
    arming::sync(viewer);
    content_edit::block::update_retype_action(viewer);
    content_edit::style_toggles::update(viewer);
    content_edit::text_look::refresh(viewer);
    content_edit::format_painter::update(viewer);
    // The floating bar offers the same doors, so it follows the same
    // refresh — an inline editor opening or closing reaches only this.
    content_edit::quick_actions::sync(viewer);
    viewer
        .edit_panel
        .text_hint
        .set_text(&tr(if paragraph_editing {
            content_edit::panel::PARAGRAPH_EDITING
        } else if text_editing {
            content_edit::panel::TEXT_EDITING
        } else if text_selected && locked {
            content_edit::locks::LOCKED
        } else if text_selected {
            content_edit::panel::TEXT_SELECTED
        } else {
            content_edit::panel::NO_TEXT_SELECTED
        }));
}

fn step_zoom(viewer: &Viewer, increase: bool) {
    step_zoom_from(viewer, increase, current_zoom_factor(viewer));
}

fn step_zoom_from(viewer: &Viewer, increase: bool, current: f64) {
    const LADDER: [f64; 12] = [
        0.10, 0.25, 0.50, 0.75, 1.00, 1.25, 1.50, 2.00, 3.00, 4.00, 6.00, 8.00,
    ];
    let factor = if increase {
        LADDER
            .into_iter()
            .find(|rung| *rung > current + 1e-9)
            .unwrap_or(8.0)
    } else {
        LADDER
            .into_iter()
            .rev()
            .find(|rung| *rung < current - 1e-9)
            .unwrap_or(0.10)
    };
    set_zoom(viewer, Zoom::Custom(factor));
}

fn connect_viewport_updates(viewer: &Viewer) {
    let adjustment = viewer.scroll.vadjustment();
    adjustment.connect_value_changed({
        let viewer = viewer.clone();
        move |_| update_viewport(&viewer)
    });
    adjustment.connect_page_size_notify({
        let viewer = viewer.clone();
        move |_| update_viewport(&viewer)
    });
    adjustment.connect_page_size_notify({
        let viewer = viewer.clone();
        move |_| refresh_layout(&viewer)
    });
    // GtkWidget has no "width" GObject property, so `notify::width` would
    // never fire. The horizontal adjustment's page size tracks the
    // viewport width and changes on every horizontal resize. The vertical
    // adjustment similarly signals height changes; `refresh_layout` reads the
    // ScrolledWindow allocation rather than either adjustment's page size.
    let hadjustment = viewer.scroll.hadjustment();
    hadjustment.connect_page_size_notify({
        let viewer = viewer.clone();
        move |_| refresh_layout(&viewer)
    });
}
