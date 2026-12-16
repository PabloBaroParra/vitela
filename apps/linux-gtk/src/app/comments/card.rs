//! One comment card (comments panel spec §3.3): avatar, author and date in
//! the header, the text below, then how many replies it has. Read-only for
//! now — no resolve button, no menu, no reply field.

use gtk::prelude::*;
use gtk::{Box as GtkBox, Label, Orientation};

use super::avatar;
use super::date;
use super::model::CardModel;
use crate::app::i18n::{tr, tr_args};
use crate::app::icons::{build_icon, Icon, MUTED_TINT};

/// How wide a card is, in logical pixels: the column less its margins.
pub(crate) const WIDTH: i32 = super::column::WIDTH - 2 * super::column::MARGIN;
/// How many lines of text an unfocused card shows before it ellipsizes.
const COLLAPSED_LINES: i32 = 3;

/// A card on screen and the content it was built from.
pub(crate) struct Card {
    pub(crate) model: CardModel,
    /// The local day its date was worded on, as (year, month, day).
    pub(crate) worded_on: Option<(i32, u8, u8)>,
    pub(crate) root: GtkBox,
    body: Label,
}

impl Card {
    /// Builds the card for `model`, its date worded against `now`.
    pub(crate) fn build(model: CardModel, now: Option<date::Civil>) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        root.add_css_class("comment-card");
        root.set_width_request(WIDTH);
        if model.resolved {
            root.add_css_class("comment-card-resolved");
        }

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.append(&avatar::build(model.author.as_deref()));
        let meta = GtkBox::new(Orientation::Vertical, 0);
        meta.set_hexpand(true);
        meta.set_valign(gtk::Align::Center);
        if let Some(author) = &model.author {
            let name = Label::new(Some(author));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_max_width_chars(1);
            name.set_hexpand(true);
            name.add_css_class("comment-author");
            meta.append(&name);
        }
        let shown_date = model
            .date
            .and_then(date::local)
            .zip(now)
            .map(|(written, now)| date::label(date::classify(written, now)));
        if let Some(text) = &shown_date {
            let when = Label::new(Some(text));
            when.set_xalign(0.0);
            when.add_css_class("comment-date");
            meta.append(&when);
        }
        header.append(&meta);
        if model.locked {
            let lock = build_icon(Icon::Protect, 14, MUTED_TINT);
            lock.set_tooltip_text(Some(&tr("comments-locked")));
            lock.set_can_target(true);
            header.append(&lock);
        }
        if model.resolved {
            let mark = Label::new(Some("✓"));
            mark.add_css_class("comment-resolved-mark");
            mark.set_tooltip_text(Some(&tr("comments-resolved")));
            header.append(&mark);
        }
        root.append(&header);

        let body = Label::new(Some(&model.text));
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        // A wrapping label asks for its whole text on one line as its
        // natural width unless capped, and a `GtkFixed` hands every child its
        // natural width: without this a long comment would widen its card.
        body.set_max_width_chars(1);
        body.add_css_class("comment-body");
        root.append(&body);

        if model.replies > 0 {
            let replies = Label::new(Some(&tr_args(
                "comments-replies",
                &[("count", (model.replies as i64).into())],
            )));
            replies.set_xalign(0.0);
            replies.add_css_class("comment-replies");
            root.append(&replies);
        }

        root.update_property(&[gtk::accessible::Property::Label(&accessible_label(
            &model,
            shown_date.as_deref(),
        ))]);
        let worded_on = now.map(|now| (now.year, now.month, now.day));
        let card = Self {
            model,
            worded_on,
            root,
            body,
        };
        card.set_focused(false);
        card
    }

    /// Shows the card as the focused one — all its text, an accent border —
    /// or as one of the others.
    pub(crate) fn set_focused(&self, focused: bool) {
        if focused {
            self.root.add_css_class("comment-card-focused");
            self.body.set_lines(-1);
            self.body.set_ellipsize(gtk::pango::EllipsizeMode::None);
        } else {
            self.root.remove_css_class("comment-card-focused");
            self.body.set_lines(COLLAPSED_LINES);
            self.body.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
    }

    pub(crate) fn is_focused(&self) -> bool {
        self.root.has_css_class("comment-card-focused")
    }

    /// The card's height at its width, as the column lays it out.
    pub(crate) fn height(&self) -> f64 {
        f64::from(self.root.measure(Orientation::Vertical, WIDTH).1)
    }
}

/// What a screen reader says for a card: who, when, what, and its state.
fn accessible_label(model: &CardModel, date: Option<&str>) -> String {
    let mut parts = Vec::new();
    if let Some(author) = &model.author {
        parts.push(author.clone());
    }
    if let Some(date) = date {
        parts.push(date.to_string());
    }
    parts.push(model.text.clone());
    if model.replies > 0 {
        parts.push(tr_args(
            "comments-replies",
            &[("count", (model.replies as i64).into())],
        ));
    }
    if model.resolved {
        parts.push(tr("comments-resolved"));
    }
    if model.locked {
        parts.push(tr("comments-locked"));
    }
    parts.join(", ")
}
