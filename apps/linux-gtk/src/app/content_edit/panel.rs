//! The "Edit" page of the right-hand tools panel: the surface the mode bar's
//! "Edit" mode and Home's "Edit" tile now land on.
//!
//! ## Why a page of its own
//!
//! These five controls used to be one unlabelled `FlowBox` row appended under
//! a "Content" heading in the tab next door (called "Tools" then, "Annotate"
//! now), between the annotation toolbar above and the document-properties
//! panel below. Three problems came with that, and this module exists to fix
//! all three:
//!
//! 1. **"Edit PDF" went nowhere.** The rail button's whole effect was
//!    `content_edit_button.set_active(true)` — a single toggle turning itself
//!    on somewhere inside a scrolling column of a dozen other controls, with
//!    nothing moving on screen to say where. On a document that refuses
//!    content changes it did *nothing at all*, silently, because
//!    `home::tools::apply` skips an insensitive control. Now the Edit mode always
//!    lands on this page, and the page always says what state it is in.
//! 2. **Nothing said what the mode does.** "Edit content" is a mode: it
//!    changes what a *page click* means. The only place that was ever
//!    explained was the status bar, one line, replaced by the next message.
//!    Here each group carries its gesture in writing, permanently.
//! 3. **"Delete image"/"Replace image" looked broken.** They are gated on an
//!    image being selected on the page, so they sit greyed out for as long as
//!    nothing is, with no stated reason. [`EditPanel::image_hint`] is that
//!    reason, and it tracks the selection. "Delete text" carries the same
//!    pair — [`EditPanel::text_hint`], tracking the open inline editor — for
//!    the same reason, from the day it was added.
//!
//! ## What the text card gained afterwards
//!
//! "Delete text" was not part of the move. `pdf-edit::remove_text_run` and
//! `Command::RemoveTextRun` had been complete since Batch 21 — `pdf-save`
//! replays them, the FFI exposes them, and this shell's own overlay already
//! hides a run they remove — and no gesture anywhere in this shell could
//! record one. The image card had had a Delete since T-162; the text card
//! had none, so a page's text could be retyped, moved and inserted, but
//! never taken off.
//!
//! It acts on whichever of two targets exists: the text block a click
//! selected (`block::delete_selected`), or the run an open editor is sitting
//! on (`editor::delete_open_run`) — see [`build_edit_content`] for why this
//! one button must refuse the focus a click would give it.
//!
//! ## Shape
//!
//! Heading, one-line intro, a notice, then a card per half of page content —
//! text and images — each with its controls and the gesture that drives them.
//! The cards, the radius and the muted hint type are Home's and the Organize
//! screen's, so the three read as one application rather than three authors.
//!
//! The canvas stays where it is, which is why this is a panel page and not a
//! fourth `view_stack` screen like `organize`: every gesture described here
//! is a *click on the page*, so the page has to be on screen to make it.

use gtk::prelude::*;
use gtk::{Align, Box as GtkBox, Button, FlowBox, Label, Orientation, SelectionMode, ToggleButton};

use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, ACCENT_TINT, MUTED_TINT};
use crate::app::shortcuts;
use crate::app::state::EditPanel;
use crate::app::tools_panel::panel_heading;

/// Icon edge on a tile. Sized against the label beside it, the same rule
/// `mode_bar::MODE_ICON_PX` follows for the mode bar — these read as a list
/// of commands, not as a launch grid of destinations like Home's 24px tiles.
const EDIT_ICON_PX: i32 = 16;

/// Fluent key shown while there is no document to edit. Stated rather than
/// left to greyed-out controls, which say "not now" without ever saying why.
pub(crate) const NO_DOCUMENT_NOTICE: &str = "edit-no-document";

/// Fluent keys for what the image controls need before they can do anything,
/// and what they can do once they have it. Maintained by
/// `crate::app::update_content_edit_controls`, off the same selection that
/// gates the buttons themselves, so the sentence and the sensitivity can
/// never disagree.
pub(crate) const NO_IMAGE_SELECTED: &str = "edit-no-image-selected";
/// The shapes card with no path selected (B25 T-206).
pub(crate) const NO_SHAPE_SELECTED: &str = "edit-no-shape-selected";
pub(crate) const IMAGE_SELECTED: &str = "edit-image-selected";

/// The third state, and the only temporary one: this image already carries
/// an edit that has not reached disk, so **nothing** can be recorded against
/// it until a save and reopen.
///
/// Why it is a refusal and not an amendment is `command::image_already_edited`'s
/// subject — in short, `pdf-save` replays queued commands against a document
/// it mutates as it goes, and this shell has no live re-render to read a
/// post-edit box back from, so a second command would carry the pre-edit
/// snapshot and fail to resolve, taking the whole save with it.
///
/// One string, four callers. The three refusal sites in
/// `content_edit::image` said this sentence as their own literal, which is
/// three copies of one answer and a drift waiting to happen now that the
/// card says it too. Whoever hears it — from a click on a greyed-out
/// control's explanation or from the status line after a drag — hears the
/// same words.
///
/// **This one must never be latched.** This state ends the moment the
/// document is saved and reopened:
/// `write::preview::edits` carries `document_model` — and with it the
/// `EditLog` this reads — across the refresh, so the answer has to be
/// recomputed from that log every time, never remembered on the selection.
pub(crate) const IMAGE_PENDING_EDIT: &str = "edit-image-pending";

/// Why an inline image with a queued replacement is not moved, resized,
/// mirrored or deleted where the session may not checkpoint: the replacement writes it
/// as an XObject, so an edit naming the inline image could not be replayed
/// by a save (`command::record`).
pub(crate) const IMAGE_REPLACED_UNSAVED: &str = "edit-image-replaced-unsaved";

/// The text card's twin of the two above, maintained by the same call.
///
/// Three states, Windows' three sentences: nothing picked yet — describing
/// the page gesture *is* the answer to "what does Delete text need" — a
/// block a click selected, and a block being retyped in the inline editor.
pub(crate) const NO_TEXT_SELECTED: &str = "edit-no-text-selected";
/// Also what the status line says when a click selects text.
pub(crate) const TEXT_SELECTED: &str = "edit-text-selected";
pub(crate) const TEXT_EDITING: &str = "edit-text-editing";
/// A paragraph being retyped: Enter is a line break there, so the keys differ.
pub(crate) const PARAGRAPH_EDITING: &str = "edit-paragraph-editing";

/// This page's own styling, installed alongside `shell::SHELL_CSS` and
/// `home::HOME_CSS` by `shell::install_shell_css`.
///
/// The palette is the shell's exactly — the named `@vitela_*` colours
/// `theme` defines, in light and dark. The classes are this page's own
/// rather than Home's `.home-card`: a card in the tools panel is a narrower
/// box with tighter padding than one on a full-width launch screen, and
/// borrowing the name would make every future tweak to Home's card silently
/// resize this one.
pub(crate) const EDIT_CSS: &str = r#"
.edit-card {
  background: @vitela_surface;
  border: 1px solid @vitela_border;
  border-radius: 12px;
  padding: 12px;
}

.edit-card-title {
  font-weight: 700;
  color: @vitela_text;
}

.edit-hint {
  font-size: 0.85em;
  color: @vitela_text_muted;
}

.edit-notice {
  background: @vitela_tile;
  border: 1px solid @vitela_accent_soft_border;
  border-radius: 8px;
  padding: 8px 10px;
  color: @vitela_text_secondary;
  font-size: 0.85em;
}

.edit-tile {
  background: @vitela_tile;
  border: 1px solid @vitela_accent_soft_border;
  border-radius: 10px;
  padding: 6px 10px;
  color: @vitela_text_secondary;
  font-weight: 600;
  transition: background-color 120ms ease, border-color 120ms ease;
}

.edit-tile:hover,
.edit-tile:focus-visible {
  background: @vitela_accent_soft;
}

/* An armed mode, not merely a pressed button: the border moves to the accent
   too, because "is this mode on right now" is the one question this page is
   asked most and a background shift alone is easy to miss beside a hover. */
.edit-tile:checked {
  background: @vitela_accent_soft;
  border-color: @vitela_accent;
  color: @vitela_accent;
}

/* Four words, two by two, in the narrowest panel; and the one word button
   under the style toggles. */
.edit-align-buttons .edit-tile,
.edit-copy-format {
  padding: 4px;
  min-width: 0;
  border-radius: 7px;
}

/* The inspector's aspect lock: a compact square beside the size fields,
   marked the way an armed tile is while it holds the proportion. */
.edit-inspector-lock {
  padding: 4px;
  min-width: 0;
  min-height: 0;
  border: 1px solid transparent;
}

.edit-inspector-lock:checked {
  background: @vitela_accent_soft;
  border-color: @vitela_accent;
}

.edit-tile:disabled {
  background: @vitela_tile_disabled;
  border-color: @vitela_border_disabled;
  color: @vitela_text_disabled;
}
"#;

/// The page's controls, handed to `build_ui` to place on the `Viewer`.
///
/// The buttons keep their existing homes as flat `Viewer` fields —
/// `content_edit`, `image` and `home::tools` all address them by name — so
/// this struct only carries them across the module boundary. The labels
/// travel together in [`EditPanel`].
pub(crate) struct EditContent {
    pub(crate) mode: ToggleButton,
    pub(crate) insert_text: ToggleButton,
    pub(crate) delete_text: Button,
    pub(crate) insert_image: ToggleButton,
    pub(crate) delete_image: Button,
    pub(crate) replace_image: Button,
    pub(crate) delete_path: Button,
    pub(crate) add_watermark: Button,
    /// Bold / italic / underline for the text being edited or selected.
    pub(crate) style_toggles: super::style_toggles::StyleToggles,
    pub(crate) copy_format: ToggleButton,
    pub(crate) panel: EditPanel,
}

/// Builds the Edit page and the controls on it. Nothing is wired here: the
/// mode and insert toggles are connected by `content_edit::connect_toggle`/
/// `connect_insert_toggles`, and the two image buttons by `build_ui`, exactly
/// as they were before this page existed.
pub(crate) fn build_edit_content() -> (EditContent, GtkBox) {
    let root = GtkBox::new(Orientation::Vertical, 10);

    root.append(&panel_heading(&tr("edit-heading")));
    root.append(&hint(&tr("edit-description")));

    let availability = Label::new(Some(&tr(NO_DOCUMENT_NOTICE)));
    availability.set_wrap(true);
    availability.set_xalign(0.0);
    availability.add_css_class("edit-notice");
    root.append(&availability);
    let inspector = super::inspector::Inspector::build();
    root.append(&inspector.root);

    // --- text --------------------------------------------------------------
    let (text_card, text_row) = card(&tr("edit-card-text"));
    let mode = ToggleButton::new();
    tile(
        mode.upcast_ref(),
        &tr("edit-mode"),
        Icon::Edit,
        &tr("edit-mode-tooltip"),
    );
    mode.set_sensitive(false);
    let insert_text = ToggleButton::new();
    tile(
        insert_text.upcast_ref(),
        &tr("edit-insert-text"),
        Icon::Text,
        &tr("edit-insert-text-tooltip"),
    );
    insert_text.set_sensitive(false);
    let delete_text = Button::new();
    tile(
        &delete_text,
        &tr("edit-delete-text"),
        Icon::Delete,
        &shortcuts::tooltip_for("edit-delete-text-tooltip", shortcuts::DELETE),
    );
    delete_text.set_sensitive(false);
    // The one control on this page that must not take the keyboard focus when
    // it is clicked, and the reason is the gate it sits behind.
    //
    // "Delete text" can act on the run whose inline editor is open, and that
    // editor closes itself on focus-out (`editor::wire_entry` commits from
    // `EventControllerFocus::leave` — clicking anywhere else is how you
    // finish an edit). A focus-taking button would therefore tear down its
    // own target between the press and the release, leaving GTK to drop the
    // `clicked` signal on a control that had just gone insensitive: a button
    // that does nothing, intermittently, for a reason nothing on screen
    // explains. Refusing the focus keeps the press from disturbing the
    // editor at all.
    //
    // Not `set_focusable(false)`: the button stays reachable by Tab, it
    // simply is not focused *by a click*. Losing keyboard reachability would
    // trade one defect for a worse one.
    delete_text.set_focus_on_click(false);
    text_row.append(&mode);
    text_row.append(&insert_text);
    text_row.append(&delete_text);
    let (style_toggles, style_row) = super::style_toggles::build();
    text_row.append(&style_row);
    let copy_format = super::format_painter::build();
    text_card.append(&copy_format);
    let text_look = super::text_look::TextLookRows::build();
    text_card.append(&text_look.root);
    let text_hint = hint(&tr(NO_TEXT_SELECTED));
    text_card.append(&text_hint);
    root.append(&text_card);

    // --- images ------------------------------------------------------------
    let (image_card, image_row) = card(&tr("edit-card-images"));
    let insert_image = ToggleButton::new();
    tile(
        insert_image.upcast_ref(),
        &tr("edit-insert-image"),
        Icon::Image,
        &tr("edit-insert-image-tooltip"),
    );
    insert_image.set_sensitive(false);
    let replace_image = Button::new();
    tile(
        &replace_image,
        &tr("edit-replace-image"),
        Icon::Image,
        &tr("edit-replace-image-tooltip"),
    );
    replace_image.set_sensitive(false);
    let delete_image = Button::new();
    tile(
        &delete_image,
        &tr("edit-delete-image"),
        Icon::Delete,
        &shortcuts::tooltip_for("edit-delete-image-tooltip", shortcuts::DELETE),
    );
    delete_image.set_sensitive(false);
    image_row.append(&insert_image);
    image_row.append(&replace_image);
    image_row.append(&delete_image);
    let image_hint = hint(&tr(NO_IMAGE_SELECTED));
    image_card.append(&image_hint);
    root.append(&image_card);

    // --- shapes ------------------------------------------------------------
    let (path_card, path_row) = card(&tr("edit-card-shapes"));
    let delete_path = Button::new();
    tile(
        &delete_path,
        &tr("edit-delete-shape"),
        Icon::Delete,
        &shortcuts::tooltip_for("edit-delete-shape-tooltip", shortcuts::DELETE),
    );
    delete_path.set_sensitive(false);
    path_row.append(&delete_path);
    let path_hint = hint(&tr(NO_SHAPE_SELECTED));
    path_card.append(&path_hint);
    root.append(&path_card);

    // --- pages -------------------------------------------------------------
    let (pages_card, pages_row) = card(&tr("edit-card-pages"));
    let add_watermark = Button::new();
    tile(
        &add_watermark,
        &tr("edit-watermark"),
        Icon::Text,
        &tr("edit-watermark-tooltip"),
    );
    add_watermark.set_sensitive(false);
    pages_row.append(&add_watermark);
    pages_card.append(&hint(&tr("edit-watermark-hint")));
    root.append(&pages_card);

    (
        EditContent {
            mode,
            insert_text,
            delete_text,
            insert_image,
            delete_image,
            replace_image,
            delete_path,
            add_watermark,
            style_toggles,
            copy_format,
            panel: EditPanel {
                inspector,
                availability,
                image_hint,
                path_hint,
                text_hint,
                text_look,
            },
        },
        root,
    )
}

/// One titled card and the `FlowBox` its controls go in.
///
/// A `FlowBox` and not a horizontal `GtkBox`, for the reason
/// `editor_toolbar` documents at length and this shell has now relearned
/// three times: a horizontal box reports the *sum* of its children as its own
/// minimum width, and a minimum inside the tools panel becomes the floor the
/// canvas/tools divider cannot be dragged past. Three tiles in a row must be
/// able to become three rows of one.
fn card(title: &str) -> (GtkBox, FlowBox) {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("edit-card");

    let heading = Label::new(Some(title));
    heading.set_xalign(0.0);
    heading.add_css_class("edit-card-title");
    card.append(&heading);

    let row = FlowBox::new();
    row.set_selection_mode(SelectionMode::None);
    row.set_homogeneous(false);
    row.set_row_spacing(6);
    row.set_column_spacing(6);
    card.append(&row);

    (card, row)
}

fn hint(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.add_css_class("edit-hint");
    label
}

/// Dresses `button` — a `Button` or a `ToggleButton` — as an icon-and-label
/// tile with `tooltip` on it.
///
/// The icon is re-tinted whenever the button's sensitivity changes, rather
/// than painted once at build time. Every control on this page is gated on
/// something (a document being open, its permission bits, an image being
/// selected), so a fixed accent would leave a full-strength brand colour
/// inside a greyed-out tile — the one signal on the card still saying "click
/// me", which is exactly what the disabled state exists to deny. Home's grid
/// solves the same problem with `tools::tile_tint`, but its answer is static
/// because a tool tile's availability never changes after build; here it
/// changes on every document open and every image click.
pub(super) fn tile(button: &Button, label: &str, icon: Icon, tooltip: &str) {
    let content = GtkBox::new(Orientation::Horizontal, 8);
    content.set_halign(Align::Start);
    content.append(&build_icon(icon, EDIT_ICON_PX, ACCENT_TINT));
    content.append(&Label::new(Some(label)));

    button.set_child(Some(&content));
    button.add_css_class("edit-tile");
    button.set_tooltip_text(Some(tooltip));
    // A button given a custom child has no label of its own for the
    // accessibility layer to fall back on, so it is stated rather than
    // inferred from whichever descendant happens to hold text.
    button.update_property(&[gtk::accessible::Property::Label(label)]);

    let repaint = {
        let content = content.clone();
        move |sensitive: bool| {
            if let Some(previous) = content.first_child() {
                content.remove(&previous);
            }
            let tint = if sensitive { ACCENT_TINT } else { MUTED_TINT };
            content.prepend(&build_icon(icon, EDIT_ICON_PX, tint));
        }
    };
    repaint(button.is_sensitive());
    button.connect_notify_local(Some("sensitive"), move |button, _| {
        repaint(button.is_sensitive());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn gtk_ui_edit_tiles_keep_localized_labels_tooltips_and_accessible_names() {
        use crate::app::i18n::{speak, Language};
        use gtk::glib::translate::{from_glib_full, ToGlibPtr};

        for language in [Language::English, Language::Spanish] {
            let _language = speak(language);
            let (content, root) = build_edit_content();
            let spanish = language == Language::Spanish;
            let heading = root.first_child().unwrap().downcast::<Label>().unwrap();
            assert_eq!(
                heading.text(),
                if spanish { "Editar PDF" } else { "Edit PDF" }
            );
            let cards: Vec<_> = std::iter::successors(root.first_child(), |w| w.next_sibling())
                .filter(|w| w.has_css_class("edit-card"))
                .map(|w| w.first_child().unwrap().downcast::<Label>().unwrap().text())
                .collect();
            assert_eq!(
                cards,
                if spanish {
                    ["Texto", "Imágenes", "Formas", "Páginas"]
                } else {
                    ["Text", "Images", "Shapes", "Pages"]
                }
            );
            for (button, key, english, spanish_label) in [
                (
                    content.mode.upcast_ref::<Button>(),
                    "edit-mode",
                    "Edit content",
                    "Editar contenido",
                ),
                (
                    content.insert_text.upcast_ref(),
                    "edit-insert-text",
                    "Insert text",
                    "Insertar texto",
                ),
                (
                    &content.delete_text,
                    "edit-delete-text",
                    "Delete text",
                    "Eliminar texto",
                ),
                (
                    content.insert_image.upcast_ref(),
                    "edit-insert-image",
                    "Insert image",
                    "Insertar imagen",
                ),
                (
                    &content.replace_image,
                    "edit-replace-image",
                    "Replace image",
                    "Reemplazar imagen",
                ),
                (
                    &content.delete_image,
                    "edit-delete-image",
                    "Delete image",
                    "Eliminar imagen",
                ),
                (
                    &content.delete_path,
                    "edit-delete-shape",
                    "Delete shape",
                    "Eliminar forma",
                ),
                (
                    &content.add_watermark,
                    "edit-watermark",
                    "Add watermark",
                    "Añadir marca de agua",
                ),
            ] {
                let expected = if spanish { spanish_label } else { english };
                let label = button
                    .child()
                    .unwrap()
                    .last_child()
                    .unwrap()
                    .downcast::<Label>()
                    .unwrap();
                assert_eq!(label.text(), expected);
                // A delete tile does what Delete does on the selection, and
                // names the key the way every other tooltip does.
                let tooltip = if key.starts_with("edit-delete-") {
                    shortcuts::tooltip_for(&format!("{key}-tooltip"), shortcuts::DELETE)
                } else {
                    tr(&format!("{key}-tooltip"))
                };
                assert_eq!(button.tooltip_text().as_deref(), Some(tooltip.as_str()));
                let accessible: &gtk::Accessible = button.as_ref();
                let expected =
                    <str as ToGlibPtr<'_, *const std::ffi::c_char>>::to_glib_none(expected);
                let mismatch: Option<gtk::glib::GString> = unsafe {
                    from_glib_full(gtk::ffi::gtk_test_accessible_check_property(
                        accessible.to_glib_none().0,
                        gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
                        expected.0,
                    ))
                };
                assert!(mismatch.is_none(), "{key}: {mismatch:?}");
            }
        }
    }

    /// Every control on this page starts unusable, because every one of them
    /// needs a document — and the page says so in words rather than leaving
    /// five greyed tiles to be interpreted.
    #[gtk::test]
    fn gtk_ui_the_page_opens_disabled_and_explains_why() {
        let (content, _root) = build_edit_content();

        assert!(!content.mode.is_sensitive());
        assert!(!content.insert_text.is_sensitive());
        assert!(!content.delete_text.is_sensitive());
        assert!(!content.insert_image.is_sensitive());
        assert!(!content.delete_image.is_sensitive());
        assert!(!content.replace_image.is_sensitive());
        assert!(!content.add_watermark.is_sensitive());
        assert_eq!(content.panel.availability.text(), tr(NO_DOCUMENT_NOTICE));
        assert_eq!(content.panel.image_hint.text(), tr(NO_IMAGE_SELECTED));
        assert_eq!(content.panel.text_hint.text(), tr(NO_TEXT_SELECTED));
    }

    /// The property the whole "Delete text" gate rests on, pinned because
    /// nothing about the button looks different when it is lost.
    ///
    /// One target this button deletes is the run whose inline editor is open,
    /// and that editor commits and closes itself the moment the entry loses
    /// focus. A button that took the focus on click would therefore destroy
    /// its own target mid-press and drop the `clicked` signal — a control
    /// that silently does nothing, some of the time. Tab still reaches it:
    /// only the *click* is refused the focus, which is why this asserts
    /// `focus_on_click` and not `focusable`.
    #[gtk::test]
    fn gtk_ui_delete_text_does_not_steal_focus_from_the_editor_it_acts_on() {
        let (content, _root) = build_edit_content();

        assert!(
            !content.delete_text.gets_focus_on_click(),
            "Delete text takes the focus on click, which closes the editor it deletes from"
        );
        assert!(
            content.delete_text.is_focusable(),
            "Delete text stopped being reachable by keyboard"
        );
        // The controls it sits beside keep GTK's default — this is one
        // button's exception, not a page-wide style.
        assert!(content.delete_image.gets_focus_on_click());
    }

    /// The regression [`tile`]'s doc exists for: a disabled tile must not keep
    /// a full-strength accent icon in it. Asserted through the widget the
    /// repaint replaces — a fresh `Image` each time — rather than by reading
    /// pixels, which `icons`' own optical-grid test already covers.
    #[gtk::test]
    fn gtk_ui_a_tile_repaints_its_icon_when_its_sensitivity_changes() {
        let (content, _root) = build_edit_content();
        let icon_of = |button: &ToggleButton| {
            button
                .child()
                .and_then(|child| child.downcast::<GtkBox>().ok())
                .and_then(|content| content.first_child())
                .expect("a tile leads with its icon")
        };

        let disabled = icon_of(&content.mode);
        content.mode.set_sensitive(true);
        let enabled = icon_of(&content.mode);

        assert!(
            disabled != enabled,
            "the tile kept the icon it was painted while disabled"
        );
    }

    /// Each card's controls wrap instead of setting the panel's minimum
    /// width. Same property `editor_toolbar` and `mode_bar` each pin for
    /// their own row — a horizontal `GtkBox` here would make the
    /// widest card the floor the canvas/tools divider cannot pass.
    #[gtk::test]
    fn gtk_ui_a_card_row_wraps_instead_of_setting_the_panels_floor() {
        let (_card, row) = card("Images");
        for label in ["Insert image", "Replace image", "Delete image"] {
            let button = Button::new();
            tile(&button, label, Icon::Image, label);
            row.append(&button);
        }

        let (minimum, _, _, _) = row.measure(Orientation::Horizontal, -1);
        let sum_of_tiles: i32 =
            std::iter::successors(row.first_child(), |child| child.next_sibling())
                .map(|tile| tile.measure(Orientation::Horizontal, -1).1)
                .sum();

        assert!(
            minimum * 2 <= sum_of_tiles,
            "card row minimum {minimum} is not meaningfully below the {sum_of_tiles} its tiles \
             add up to; it is behaving like a plain GtkBox and will floor the tools panel"
        );
    }
}
