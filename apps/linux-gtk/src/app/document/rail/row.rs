//! One row of the page rail: a button holding the page's thumbnail over its
//! number. Clicking it goes to the page.
//!
//! The thumbnail's box is sized from the page's shape when the row is
//! built, before anything is rendered into it — so the rail scrolls over its
//! real length from the start, and a thumbnail landing later changes no
//! layout.

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, ContentFit, Label, Orientation, Picture};

use super::super::{go_to_page, PageShape};
use crate::app::state::Viewer;
use crate::app::thumbnails::ThumbnailKey;

/// The logical width every rail thumbnail is drawn at.
pub(crate) const THUMBNAIL_WIDTH: i32 = 96;

/// The shortest and tallest a thumbnail may be, so a ribbon of a page or a
/// banner does not make a row nobody can click or a row taller than the
/// rail.
const MIN_THUMBNAIL_HEIGHT: i32 = 24;
const MAX_THUMBNAIL_HEIGHT: i32 = 2 * THUMBNAIL_WIDTH;

/// The CSS class of a row's thumbnail (`shell` frames it).
pub(super) const THUMBNAIL_CLASS: &str = "page-thumbnail";

/// The logical size of `shape`'s thumbnail: [`THUMBNAIL_WIDTH`] wide, as
/// tall as the page's proportions make it.
pub(crate) fn thumbnail_size(shape: PageShape) -> (i32, i32) {
    let aspect = f64::from(shape.height_pt) / f64::from(shape.width_pt);
    let height = if aspect.is_finite() && aspect > 0.0 {
        (f64::from(THUMBNAIL_WIDTH) * aspect).round() as i32
    } else {
        // A page with no size to speak of still gets a page-shaped row.
        (f64::from(THUMBNAIL_WIDTH) * 297.0 / 210.0).round() as i32
    };
    (
        THUMBNAIL_WIDTH,
        height.clamp(MIN_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_HEIGHT),
    )
}

pub(crate) struct RailRow {
    pub(crate) button: Button,
    pub(crate) picture: Picture,
    /// The logical size the thumbnail box was given.
    pub(super) size: (i32, i32),
    /// What `picture` shows: the cache entry it was painted from.
    pub(super) shown: Option<(ThumbnailKey, Pixbuf)>,
    /// A render that failed for this key in this cache generation: not
    /// asked again until one of the two moves on.
    pub(super) failed: Option<(ThumbnailKey, u64)>,
}

impl RailRow {
    /// Page `page_index`'s row, its thumbnail box `size` and empty.
    pub(crate) fn build(viewer: &Viewer, page_index: usize, size: (i32, i32)) -> Self {
        let page_number = page_index + 1;
        let picture = Picture::new();
        picture.set_can_shrink(true);
        picture.set_content_fit(ContentFit::Contain);
        picture.set_halign(gtk::Align::Center);
        picture.set_size_request(size.0, size.1);
        picture.add_css_class(THUMBNAIL_CLASS);
        let number = Label::new(Some(&page_number.to_string()));
        number.add_css_class("page-number");
        let content = GtkBox::new(Orientation::Vertical, 4);
        content.append(&picture);
        content.append(&number);

        let button = Button::new();
        button.set_child(Some(&content));
        button.add_css_class("flat");
        let go_to = go_to_page(page_number);
        button.set_tooltip_text(Some(&go_to));
        button.update_property(&[gtk::accessible::Property::Label(&go_to)]);
        button.connect_clicked({
            let viewer = viewer.clone();
            move |_| crate::app::navigate_to_page(&viewer, page_index)
        });
        Self {
            button,
            picture,
            size,
            shown: None,
            failed: None,
        }
    }

    /// Gives the thumbnail box `size` — a page turned or replaced by one of
    /// another shape. Its picture stays until the next pass repaints it.
    pub(crate) fn resize(&mut self, size: (i32, i32)) {
        if self.size != size {
            self.size = size;
            self.picture.set_size_request(size.0, size.1);
        }
    }

    /// Shows `pixbuf`, the cache's entry for `key`. Nothing when it already
    /// does: a pass checks every row near the viewport on every scroll.
    pub(super) fn show(&mut self, key: ThumbnailKey, pixbuf: &Pixbuf) {
        if self
            .shown
            .as_ref()
            .is_some_and(|(_, shown)| shown == pixbuf)
        {
            return;
        }
        self.picture.set_pixbuf(Some(pixbuf));
        self.shown = Some((key, pixbuf.clone()));
        self.failed = None;
    }

    /// Back to the empty placeholder.
    pub(super) fn forget(&mut self) {
        if self.shown.take().is_some() {
            self.picture.set_paintable(gtk::gdk::Paintable::NONE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::PageTurn;
    use pdf_render::PageRotation;

    fn shape(width_pt: f32, height_pt: f32) -> PageShape {
        PageShape {
            width_pt,
            height_pt,
            turn: PageTurn::at_zero(PageRotation::None),
        }
    }

    #[test]
    fn a_thumbnail_has_its_pages_proportions() {
        assert_eq!(thumbnail_size(shape(612.0, 792.0)), (96, 124));
        assert_eq!(thumbnail_size(shape(792.0, 612.0)), (96, 74));
    }

    #[test]
    fn an_extreme_or_empty_page_still_gets_a_usable_row() {
        assert_eq!(thumbnail_size(shape(1000.0, 10.0)).1, MIN_THUMBNAIL_HEIGHT);
        assert_eq!(thumbnail_size(shape(10.0, 1000.0)).1, MAX_THUMBNAIL_HEIGHT);
        assert_eq!(thumbnail_size(shape(0.0, 0.0)), (96, 136));
    }
}
