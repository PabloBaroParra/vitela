//! The saved-signature offer: the signature remembered on this computer, shown
//! before a blank pad, with **Use** / **Draw new** / **Delete**.
//!
//! Shown on white, as the pad is — the ink is black, and a dark theme would
//! otherwise hide it.

use gtk::prelude::*;
use gtk::{cairo, Box as GtkBox, Button, DrawingArea, Orientation, Window};

use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::tr;
use crate::app::selection::stamp_surface;
use crate::app::state::Viewer;

use super::flow;

// Fluent keys for the dialog title and the unreadable-file apology.
const TITLE: &str = "signature-offer-title";
const PREVIEW_WIDTH: i32 = 360;
const PREVIEW_HEIGHT: i32 = 160;
const PREVIEW_PADDING: f64 = 12.0;
const MARGIN: i32 = 12;
const UNSHOWABLE: &str = "signature-offer-unshowable";

/// The offer dialog and its buttons.
#[derive(Clone)]
pub(super) struct OfferView {
    pub(super) window: Window,
    pub(super) use_button: Button,
    pub(super) draw_new: Button,
    pub(super) delete: Button,
    pub(super) cancel: Button,
}

/// Opens the offer for the remembered `png`, for a signature that will be
/// placed on `session_id`'s document.
pub(super) fn open(viewer: &Viewer, session_id: u64, png: Vec<u8>) -> OfferView {
    // Decoded once, here: a PNG of at most 1200 px is small enough to decode on
    // the frame that opens the dialog, and the draw function runs on every
    // frame after it.
    let picture = stamp_surface(png.clone());
    let can_show = picture.is_some();

    let preview = DrawingArea::new();
    preview.set_content_width(PREVIEW_WIDTH);
    preview.set_content_height(PREVIEW_HEIGHT);
    preview.set_hexpand(true);
    preview.update_property(&[gtk::accessible::Property::Label(&tr(
        "signature-offer-preview",
    ))]);
    preview.set_draw_func(move |_, context, width, height| {
        paint(picture.as_ref(), context, width, height)
    });

    let delete = Button::with_label(&tr("signature-delete"));
    let draw_new = Button::with_label(&tr("signature-draw-new"));
    let cancel = Button::with_label(&tr("signature-cancel"));
    let use_button = Button::with_label(&tr("signature-use"));
    use_button.set_sensitive(can_show);
    // Forgetting the saved signature cannot be undone.
    delete.add_css_class("destructive-action");

    let content = GtkBox::new(Orientation::Vertical, 8);
    content.set_margin_top(MARGIN);
    content.set_margin_bottom(MARGIN);
    content.set_margin_start(MARGIN);
    content.set_margin_end(MARGIN);
    content.append(&preview);

    let mut dialog = Window::builder()
        .modal(true)
        .title(tr(TITLE))
        .child(&content);
    if let Some(window) = viewer.window() {
        dialog = dialog.transient_for(&window);
    }
    let window = dialog.build();
    content.append(&action_row(
        &window,
        &[&delete, &draw_new],
        &cancel,
        &use_button,
        Primary::Suggested,
    ));
    flow::track(viewer, &window);
    close_on_escape(&window);
    // GTK would otherwise focus the first button in the row, Delete, and a
    // focused button answers Enter itself: Enter would forget the saved
    // signature. The focus starts on Use, or on Draw new when the saved
    // file cannot be used — never on the one answer that cannot be undone.
    let first_focus = if can_show { &use_button } else { &draw_new };
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(first_focus));

    let view = OfferView {
        window,
        use_button,
        draw_new,
        delete,
        cancel,
    };
    view.use_button.connect_clicked({
        let viewer = viewer.clone();
        let window = view.window.clone();
        move |_| flow::use_saved(&viewer, &window, session_id, png.clone())
    });
    view.draw_new.connect_clicked({
        let viewer = viewer.clone();
        let window = view.window.clone();
        move |_| flow::draw_new(&viewer, &window, session_id)
    });
    view.delete.connect_clicked({
        let viewer = viewer.clone();
        let window = view.window.clone();
        move |_| flow::delete_saved(&viewer, &window)
    });
    view.cancel.connect_clicked({
        let viewer = viewer.clone();
        let window = view.window.clone();
        move |_| flow::dismiss(&viewer, &window)
    });
    view.window.present();
    view
}

/// White sheet, signature fitted inside it and centred — or a plain apology
/// when the saved file is no longer a picture GTK can read.
fn paint(picture: Option<&cairo::ImageSurface>, context: &cairo::Context, width: i32, height: i32) {
    context.set_source_rgb(1.0, 1.0, 1.0);
    let _ = context.paint();
    let Some(picture) = picture else {
        context.set_source_rgb(0.0, 0.0, 0.0);
        context.move_to(PREVIEW_PADDING, f64::from(height) / 2.0);
        let _ = context.show_text(&tr(UNSHOWABLE));
        return;
    };
    let (picture_width, picture_height) = (f64::from(picture.width()), f64::from(picture.height()));
    if picture_width <= 0.0 || picture_height <= 0.0 {
        return;
    }
    let room_width = (f64::from(width) - 2.0 * PREVIEW_PADDING).max(1.0);
    let room_height = (f64::from(height) - 2.0 * PREVIEW_PADDING).max(1.0);
    // Fit, never enlarge: a small signature stays the size it will be drawn.
    let scale = (room_width / picture_width)
        .min(room_height / picture_height)
        .min(1.0);
    let _ = context.save();
    context.translate(
        (f64::from(width) - picture_width * scale) / 2.0,
        (f64::from(height) - picture_height * scale) / 2.0,
    );
    context.scale(scale, scale);
    let _ = context.set_source_surface(picture, 0.0, 0.0);
    let _ = context.paint();
    let _ = context.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::test_support::{a_png, open_document, the_session, Built};

    #[gtk::test]
    fn gtk_ui_the_offer_shows_the_saved_signature_with_use_draw_new_and_delete() {
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);

        let offer = open(viewer, the_session(viewer), a_png());

        assert_eq!(offer.window.title().as_deref(), Some(tr(TITLE).as_str()));
        assert_eq!(offer.use_button.label().as_deref(), Some("Use"));
        assert_eq!(offer.draw_new.label().as_deref(), Some("Draw new"));
        assert_eq!(offer.delete.label().as_deref(), Some("Delete"));
        assert!(offer.use_button.is_sensitive());
    }

    #[gtk::test]
    fn gtk_ui_the_offer_speaks_spanish() {
        use crate::app::i18n::{speak, Language};

        let _spanish = speak(Language::Spanish);
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);

        let offer = open(viewer, the_session(viewer), a_png());

        assert_eq!(offer.window.title().as_deref(), Some("Tu firma"));
        assert_eq!(offer.use_button.label().as_deref(), Some("Usar"));
        assert_eq!(offer.draw_new.label().as_deref(), Some("Dibujar otra"));
        assert_eq!(offer.delete.label().as_deref(), Some("Eliminar"));
        assert_eq!(offer.cancel.label().as_deref(), Some("Cancelar"));
    }

    /// Enter answers whatever button has the focus, and Delete comes first
    /// in the row: the focus must start on Use, never on Delete.
    #[gtk::test]
    fn gtk_ui_the_offer_opens_with_the_focus_on_use() {
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);

        let offer = open(viewer, the_session(viewer), a_png());

        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&offer.window),
            Some(offer.use_button.clone().upcast())
        );
        assert_eq!(
            offer.window.default_widget(),
            Some(offer.use_button.clone().upcast())
        );
    }

    /// With nothing to use, the focus starts on Draw new — still not Delete.
    #[gtk::test]
    fn gtk_ui_an_unusable_saved_file_opens_with_the_focus_on_draw_new() {
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);

        let offer = open(viewer, the_session(viewer), b"not a png".to_vec());

        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&offer.window),
            Some(offer.draw_new.clone().upcast())
        );
    }

    #[gtk::test]
    fn gtk_ui_a_saved_file_that_is_not_a_picture_cannot_be_used() {
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);

        let offer = open(viewer, the_session(viewer), b"not a png".to_vec());

        assert!(!offer.use_button.is_sensitive());
        assert!(offer.delete.is_sensitive(), "it can still be forgotten");
        assert!(offer.draw_new.is_sensitive());
    }

    #[test]
    fn the_offer_paints_a_picture_and_an_apology_without_a_display() {
        let surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 60, 20).expect("an image surface");
        let canvas =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 200, 100).expect("an image surface");
        let context = cairo::Context::new(&canvas).expect("a context");

        paint(Some(&surface), &context, 200, 100);
        paint(None, &context, 200, 100);
    }
}
