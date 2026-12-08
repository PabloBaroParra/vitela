//! One card of the Pages view: the widgets it is made of, the two labels
//! that are kept current without a re-render, and the three buttons in its
//! footer — the two quarter-turns and the delete.
//!
//! Split out of [`super`] alongside [`super::drop`] the way the Documents
//! view splits into `documents::card` and `documents::gap`: this half owns
//! what a card *is*, that half owns where a dragged one lands, and the parent
//! owns the grid they live in.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, Box as GtkBox, Button, DragSource, FlowBox, Label, Orientation, Picture};
use pdf_document::{BlockSource, PageId};

use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, ACCENT_TINT};
use crate::app::state::{Card, Cards, Viewer};

use super::request::ThumbnailRequest;

use super::super::command::{delete_page, rotate_page};
use super::super::documents::source_name;

/// The icon edge every footer button wears. Small, and the same for all
/// three: a 140px card has room for a page number and three of these, and
/// nothing else.
const FOOTER_ICON_PX: i32 = 16;

/// A quarter-turn, in the sign `Command::RotatePage` reads — negative
/// anticlockwise, positive clockwise.
pub(super) const QUARTER_TURN_DEGREES: i32 = 90;

/// Logical card size. Larger than Home's recents preview (`THUMB_WIDTH_PX`
/// there is 108): this grid is the whole point of the screen, not one card
/// among several.
pub(in crate::app::organize) const CARD_WIDTH_PX: i32 = 140;
pub(in crate::app::organize) const CARD_HEIGHT_PX: i32 = 180;

/// Builds one card: a thumbnail placeholder, the provenance line
/// [`relabel_sources`] fills in, its page-number label and a delete button —
/// plus the drag source that lets the whole card be picked up and dropped
/// elsewhere in the grid.
pub(super) fn build_card(viewer: &Viewer, grid: &FlowBox, cards: &Cards, id: PageId) -> Card {
    let card = GtkBox::new(Orientation::Vertical, 6);
    card.add_css_class("organize-card");

    let picture = Picture::new();
    picture.add_css_class("organize-thumb");
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(CARD_WIDTH_PX, CARD_HEIGHT_PX);
    // The thumbnail takes every pixel the card has spare, so the footer stays
    // *at* the foot of the card. Without it nothing in this box expands, GTK
    // packs all three children from the top, and whatever height the grid
    // hands the card beyond what they need falls as blank space underneath
    // the buttons. A quarter-turn is what makes that visible: the rendered
    // page goes from portrait to landscape, the `Picture`'s natural height
    // drops by the aspect ratio, and the row does not shrink with it.
    picture.set_vexpand(true);
    card.append(&picture);

    // A line of its own under the thumbnail rather than a second column
    // beside the page number: a file name is as long as it is, and a card
    // 140px wide has no column to spare. Ellipsized with the full name on the
    // tooltip, so a long name costs the card its width and never its height.
    let source_label = Label::new(None);
    source_label.set_xalign(0.0);
    source_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    source_label.set_visible(false);
    source_label.add_css_class("organize-card-source");
    card.append(&source_label);

    // Tighter than the 6px the card's own children sit at: the footer is the
    // one row that has to hold four things across 140px.
    let footer = GtkBox::new(Orientation::Horizontal, 2);
    let number_label = Label::new(None);
    number_label.set_hexpand(true);
    number_label.set_xalign(0.0);
    footer.append(&number_label);

    // Left before right, and both before Delete — the destructive button
    // stays at the end of the row, where it was before the turns joined it.
    // (`super::super::tests::delete_button` reads it as the footer's last
    // child, and so, more importantly, does a user's muscle memory.)
    let rotate_left_button = footer_button(Icon::RotateLeft, &tr("organize-page-rotate-left"));
    footer.append(&rotate_left_button);
    let rotate_right_button = footer_button(Icon::RotateRight, &tr("organize-page-rotate-right"));
    footer.append(&rotate_right_button);

    let delete_button = footer_button(Icon::Delete, &tr("organize-page-delete"));
    footer.append(&delete_button);
    card.append(&footer);

    let drag_source = DragSource::new();
    drag_source.set_actions(gdk::DragAction::MOVE);
    // The page's own id, not the card's position: see [`super`]'s header.
    // And the rest of the grid built first (`drop::drag_started`): the drop
    // is resolved against every card.
    drag_source.connect_prepare({
        let viewer = viewer.clone();
        move |_, _, _| {
            super::drop::drag_started(&viewer);
            Some(gdk::ContentProvider::for_value(&glib::Value::from(id.0)))
        }
    });
    card.add_controller(drag_source);

    for (button, delta_degrees) in [
        (&rotate_left_button, -QUARTER_TURN_DEGREES),
        (&rotate_right_button, QUARTER_TURN_DEGREES),
    ] {
        button.connect_clicked({
            let viewer = viewer.clone();
            // The page's own id, not the position this card holds now — the
            // same reason the drag source above carries one. Nothing else
            // about the card has to be renumbered or removed, so unlike the
            // delete below this handler has no grid work to do at all: the
            // turn changes the page's angle and `rotate_page` owns everything
            // that follows from it.
            move |_| {
                rotate_page(&viewer, id, delta_degrees);
            }
        });
    }

    delete_button.connect_clicked({
        let viewer = viewer.clone();
        let grid = grid.clone();
        let cards = cards.clone();
        let card = card.clone();
        move |_| delete_card(&viewer, &grid, &cards, &card)
    });

    Card {
        id,
        root: card,
        number: number_label,
        source: source_label,
        picture,
        thumbnail_request: Rc::new(Cell::new(ThumbnailRequest::NONE)),
    }
}

/// Deletes the page `card` shows, and the card with it: the card's Delete
/// button, and its context menu's Delete page.
pub(super) fn delete_card(viewer: &Viewer, grid: &FlowBox, cards: &Cards, card: &GtkBox) {
    // The whole page list on the grid before a position in it is trusted to
    // name the same page in the model.
    super::build::complete_build(viewer);
    let Some(index) = cards.position(card) else {
        return;
    };
    if delete_page(viewer, index) {
        grid.remove(card);
        cards.remove(index);
        renumber(cards);
        // Deleting the last page of an imported PDF can leave a page list
        // with a single source in it, and every surviving card still naming
        // one.
        relabel_sources(viewer);
    }
}

/// One flat, icon-only button of a card's footer, named for screen readers
/// and for the tooltip with the same words.
///
/// The tooltip is set while the button is hidden. On a visible widget,
/// `set_tooltip_text` asks GTK to re-run the tooltip query at the pointer,
/// and on X11 that is a synchronous round trip to the server for the pointer
/// position. Three buttons a card made it 0.6 ms of every card's 0.7 ms, and
/// 900 ms of blocked main loop for the Pages grid of a 1600-page document
/// (measured in the release build, `docs/perf-baseline.md`). A button that
/// is not on screen yet has no tooltip to update, so nothing is lost.
fn footer_button(icon: Icon, label: &str) -> Button {
    let button = Button::new();
    button.set_child(Some(&build_icon(icon, FOOTER_ICON_PX, ACCENT_TINT)));
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.set_visible(false);
    button.set_tooltip_text(Some(label));
    button.set_visible(true);
    button
}

/// Makes the grid show the order `cards` now holds: the sort re-read, and
/// every page number current. The shared end of every reorder.
pub(super) fn show_order(viewer: &Viewer) {
    viewer.organize.grid.invalidate_sort();
    renumber(&viewer.organize.cards);
}

/// Relabels every card's page-number to its current position — cheap text
/// updates, never a re-render, called after any move or delete.
pub(super) fn renumber(cards: &Cards) {
    for (position, card) in cards.snapshot().iter().enumerate() {
        card.number.set_text(&(position + 1).to_string());
    }
}

/// Rewrites every card's provenance line from the model as it stands, and
/// hides the line on the cards that have nothing to say.
///
/// Called after a rebuild, a reconcile, each batch of a background build and
/// a delete — the things that can change *how many* sources the page list
/// holds, or which cards there are to label. A move cannot: it permutes pages
/// that keep the source they came in with, and each line travels with the
/// card it belongs to.
pub(super) fn relabel_sources(viewer: &Viewer) {
    let names = source_names(viewer);
    let cards = viewer.organize.cards.snapshot();
    // Fewer cards than pages is a grid still being built (`super::build`):
    // the cards it holds are the first pages, in order, and are labelled.
    // More cards than pages is a grid that has drifted from the model, and
    // naming its cards from it would put the wrong file on them.
    if names.len() < cards.len() {
        return;
    }
    for (card, name) in cards.iter().zip(names) {
        match name {
            Some(name) => {
                card.source.set_text(&name);
                card.source.set_tooltip_text(Some(&name));
                card.source.set_visible(true);
            }
            None => {
                card.source.set_text("");
                card.source.set_tooltip_text(None);
                card.source.set_visible(false);
            }
        }
    }
}

/// The provenance line for each model page, in model order — `None` for a
/// page whose source needs no naming on its card.
///
/// Every page of a document assembled from a single PDF gets `None`: naming
/// the one source on all fifty cards is noise, and the checklist asks for
/// provenance "without overloading the card". The moment a second source is
/// in the page list, every card says which PDF its page came from, including
/// the pages of the document that was opened.
fn source_names(viewer: &Viewer) -> Vec<Option<String>> {
    let state = viewer.state.borrow();
    let Some(session) = state.session.as_ref() else {
        return Vec::new();
    };
    let Some(model) = session.document_model.as_ref() else {
        return Vec::new();
    };
    let sources: Vec<BlockSource> = model
        .pages
        .iter()
        .map(|page| BlockSource::from(page.origin))
        .collect();
    let mixed = sources.windows(2).any(|pair| pair[0] != pair[1]);
    if !mixed {
        return vec![None; sources.len()];
    }
    sources
        .into_iter()
        .map(|source| {
            Some(source_name(session, source).unwrap_or_else(|| tr("organize-blank-page")))
        })
        .collect()
}
