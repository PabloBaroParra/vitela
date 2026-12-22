//! One comment card (comments panel spec §3.3): avatar, author and date,
//! the ✓ resolve button and the ⋮ menu in the header; the text below; then
//! how many replies it has — or, on the focused card, the replies
//! themselves and a "Reply" field.
//!
//! The widgets only. What the buttons do to the document is wired by
//! `actions` (through `refresh::connect_card`), which has the viewer.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    gdk, glib, Box as GtkBox, Button, EventControllerKey, Label, MenuButton, Orientation, Popover,
    TextView,
};

use super::avatar;
use super::date;
use super::model::{CardKey, CardModel, ReplyModel};
use crate::app::i18n::{tr, tr_args};
use crate::app::icons::{build_icon, Icon, MUTED_TINT};

/// How wide a card is, in logical pixels: the column less its margins.
pub(crate) const WIDTH: i32 = super::column::WIDTH - 2 * super::column::MARGIN;
/// How many lines of text an unfocused card shows before it ellipsizes.
const COLLAPSED_LINES: i32 = 3;
/// A composer's style class: it gets the text-editing keys (`shortcuts`).
pub(crate) const COMPOSER: &str = "comment-field";

/// A card on screen and the content it was built from.
pub(crate) struct Card {
    pub(crate) model: CardModel,
    /// The model's key, for the card's own handlers: a save may change it
    /// under them (`refresh::carry_over`).
    pub(crate) key: Rc<Cell<CardKey>>,
    /// The local day its date was worded on, as (year, month, day).
    pub(crate) worded_on: Option<(i32, u8, u8)>,
    /// What the comments search looks in, folded (`filter::haystack`).
    pub(crate) searchable: String,
    /// Whether the comments search leaves it on screen.
    pub(crate) shown: bool,
    pub(crate) root: GtkBox,
    body: Label,
    /// ✓: resolves an open thread, reopens a resolved one.
    pub(crate) resolve: Button,
    /// The ⋮ menu's entries; the menu button itself holds no state.
    pub(crate) edit: Button,
    pub(crate) copy: Button,
    /// Says "Lock" or "Unlock", whichever the comment is not.
    pub(crate) lock: Button,
    pub(crate) delete: Button,
    /// The root's text, editable, in place of [`Self::body`] while editing.
    pub(crate) editor: Composer,
    /// "N replies": what an unfocused card shows of its replies.
    reply_count: Option<Label>,
    /// The replies and the reply field: what a focused card shows.
    thread: GtkBox,
    pub(crate) reply: Composer,
}

/// A text field with a confirm and a cancel button below it: Ctrl+Enter
/// confirms, Escape cancels.
pub(crate) struct Composer {
    pub(crate) root: GtkBox,
    pub(crate) view: TextView,
    pub(crate) confirm: Button,
    pub(crate) cancel: Button,
}

impl Composer {
    fn build(confirm_key: &str) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        let view = TextView::new();
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_accepts_tab(false);
        view.set_top_margin(4);
        view.set_bottom_margin(4);
        view.set_left_margin(6);
        view.set_right_margin(6);
        view.add_css_class(COMPOSER);
        view.update_property(&[gtk::accessible::Property::Label(&tr(confirm_key))]);
        root.append(&view);
        let buttons = GtkBox::new(Orientation::Horizontal, 6);
        buttons.set_halign(gtk::Align::End);
        let cancel = Button::with_label(&tr("comments-cancel"));
        cancel.add_css_class("flat");
        let confirm = Button::with_label(&tr(confirm_key));
        confirm.add_css_class("suggested-action");
        buttons.append(&cancel);
        buttons.append(&confirm);
        root.append(&buttons);

        let keys = EventControllerKey::new();
        // Capture: ahead of the text view, which would take Return itself.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let confirm = confirm.clone();
            let cancel = cancel.clone();
            move |_, key, _, modifiers| match key {
                gdk::Key::Return | gdk::Key::KP_Enter
                    if modifiers.contains(gdk::ModifierType::CONTROL_MASK) =>
                {
                    confirm.emit_clicked();
                    glib::Propagation::Stop
                }
                gdk::Key::Escape => {
                    cancel.emit_clicked();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        view.add_controller(keys);
        Self {
            root,
            view,
            confirm,
            cancel,
        }
    }

    /// What the field holds.
    pub(crate) fn text(&self) -> String {
        let buffer = self.view.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    pub(crate) fn set_text(&self, text: &str) {
        self.view.buffer().set_text(text);
    }
}

impl Card {
    /// Builds the card for `model`, its dates worded against `now`.
    pub(crate) fn build(model: CardModel, now: Option<date::Civil>) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        root.add_css_class("comment-card");
        root.set_width_request(WIDTH);
        if model.resolved {
            root.add_css_class("comment-card-resolved");
        }
        let editable = model.editable();
        let changeable = model.changeable();

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.append(&avatar::build(model.author.as_deref()));
        let shown_date = worded(model.date, now);
        header.append(&meta_lines(model.author.as_deref(), shown_date.as_deref()));
        if model.locked {
            let lock = build_icon(Icon::Protect, 14, MUTED_TINT);
            lock.set_tooltip_text(Some(&tr("comments-locked")));
            lock.set_can_target(true);
            header.append(&lock);
        }
        let resolve = Button::with_label("✓");
        resolve.add_css_class("flat");
        resolve.add_css_class("comment-resolve");
        resolve.set_valign(gtk::Align::Center);
        let resolve_key = if model.resolved {
            resolve.add_css_class("comment-resolve-on");
            "comments-reopen"
        } else {
            "comments-resolve"
        };
        resolve.set_tooltip_text(Some(&tr(if !editable {
            "comments-read-only"
        } else if model.locked {
            "annotate-comment-locked-change"
        } else {
            resolve_key
        })));
        resolve.update_property(&[gtk::accessible::Property::Label(&tr(resolve_key))]);
        resolve.set_sensitive(changeable);
        header.append(&resolve);

        let entries = GtkBox::new(Orientation::Vertical, 0);
        let entry = |key: &str| {
            let button = Button::with_label(&tr(key));
            button.add_css_class("flat");
            if let Some(label) = button.child().and_downcast::<Label>() {
                label.set_xalign(0.0);
            }
            entries.append(&button);
            button
        };
        let edit = entry("comments-edit");
        let copy = entry("comments-copy");
        let lock = entry(if model.locked {
            "comments-unlock"
        } else {
            "comments-lock"
        });
        lock.set_tooltip_text(Some(&tr("comments-lock-tooltip")));
        let delete = entry("comments-delete-thread");
        edit.set_sensitive(model.text_editable && changeable);
        delete.set_sensitive(changeable);
        // Unlocking is always allowed: it is the way out of the freeze.
        lock.set_sensitive(editable);
        let popover = Popover::new();
        popover.set_child(Some(&entries));
        let more = MenuButton::new();
        // A child, not a label: a labelled menu button draws an arrow too.
        more.set_child(Some(&Label::new(Some("⋮"))));
        more.set_has_frame(false);
        more.set_valign(gtk::Align::Center);
        more.set_tooltip_text(Some(&tr("comments-more")));
        more.update_property(&[gtk::accessible::Property::Label(&tr("comments-more"))]);
        more.set_popover(Some(&popover));
        for button in [&edit, &copy, &lock, &delete] {
            let weak = popover.downgrade();
            button.connect_clicked(move |_| {
                if let Some(popover) = weak.upgrade() {
                    popover.popdown();
                }
            });
        }
        header.append(&more);
        root.append(&header);

        let body = Label::new(Some(&model.text));
        wrapping(&body);
        body.add_css_class("comment-body");
        root.append(&body);

        let editor = Composer::build("comments-save");
        editor.root.set_visible(false);
        root.append(&editor.root);

        let reply_count = (!model.replies.is_empty()).then(|| {
            let count = Label::new(Some(&replies_label(model.replies.len())));
            count.set_xalign(0.0);
            count.add_css_class("comment-replies");
            root.append(&count);
            count
        });

        let thread = GtkBox::new(Orientation::Vertical, 8);
        for reply in &model.replies {
            thread.append(&reply_row(reply, now));
        }
        let reply = Composer::build("comments-reply");
        // A locked thread takes no replies (spec §9.5).
        reply.root.set_visible(changeable);
        thread.append(&reply.root);
        root.append(&thread);

        root.update_property(&[gtk::accessible::Property::Label(&accessible_label(
            &model,
            shown_date.as_deref(),
        ))]);
        let worded_on = now.map(|now| (now.year, now.month, now.day));
        let searchable = super::filter::haystack(&model);
        let card = Self {
            key: Rc::new(Cell::new(model.key)),
            model,
            worded_on,
            searchable,
            shown: true,
            root,
            body,
            resolve,
            edit,
            copy,
            lock,
            delete,
            editor,
            reply_count,
            thread,
            reply,
        };
        card.set_focused(false);
        card
    }

    /// Shows the card as the focused one — all its text, an accent border,
    /// its replies and the reply field — or as one of the others.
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
        self.thread.set_visible(focused);
        if let Some(count) = &self.reply_count {
            count.set_visible(!focused);
        }
    }

    /// Styles the card as hovered: the pointer rests on it, or on its
    /// anchor on the canvas.
    pub(crate) fn set_hovered(&self, hovered: bool) {
        if hovered {
            self.root.add_css_class("comment-card-hovered");
        } else {
            self.root.remove_css_class("comment-card-hovered");
        }
    }

    pub(crate) fn is_focused(&self) -> bool {
        self.root.has_css_class("comment-card-focused")
    }

    /// Swaps the text for an editable copy of it (spec §3.3 "Editar").
    pub(crate) fn start_editing(&self) {
        self.editor.set_text(&self.model.text);
        self.body.set_visible(false);
        self.editor.root.set_visible(true);
        self.editor.view.grab_focus();
    }

    /// Puts the text back, discarding whatever the editor holds.
    pub(crate) fn stop_editing(&self) {
        self.editor.root.set_visible(false);
        self.body.set_visible(true);
    }

    pub(crate) fn is_editing(&self) -> bool {
        self.editor.root.is_visible()
    }

    /// Whether a rebuild would lose something: it is open, being edited, or
    /// holds a reply not sent.
    pub(crate) fn is_in_use(&self) -> bool {
        self.is_focused() || self.is_editing() || !self.reply.text().is_empty()
    }

    /// Makes it the card of `model`, which it shows already
    /// ([`CardModel::shows`]).
    pub(crate) fn renumber(&mut self, model: CardModel) {
        self.key.set(model.key);
        self.model = model;
    }

    /// The card's height at its width, as the column lays it out.
    pub(crate) fn height(&self) -> f64 {
        f64::from(self.root.measure(Orientation::Vertical, WIDTH).1)
    }
}

/// `date` as a card words it against `now`.
fn worded(date: Option<pdf_document::PdfDate>, now: Option<date::Civil>) -> Option<String> {
    date.and_then(date::local)
        .zip(now)
        .map(|(written, now)| date::label(date::classify(written, now)))
}

/// The author over the date, each only when there is one (spec §3.5).
fn meta_lines(author: Option<&str>, date: Option<&str>) -> GtkBox {
    let meta = GtkBox::new(Orientation::Vertical, 0);
    meta.set_hexpand(true);
    meta.set_valign(gtk::Align::Center);
    if let Some(author) = author {
        let name = Label::new(Some(author));
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(1);
        name.set_hexpand(true);
        name.add_css_class("comment-author");
        meta.append(&name);
    }
    if let Some(text) = date {
        let when = Label::new(Some(text));
        when.set_xalign(0.0);
        when.add_css_class("comment-date");
        meta.append(&when);
    }
    meta
}

/// One reply under its root: who and when, as a card's header says it,
/// then its text.
fn reply_row(reply: &ReplyModel, now: Option<date::Civil>) -> GtkBox {
    let row = GtkBox::new(Orientation::Vertical, 2);
    row.add_css_class("comment-reply");
    let shown_date = worded(reply.date, now);
    if reply.author.is_some() || shown_date.is_some() {
        let header = GtkBox::new(Orientation::Horizontal, 8);
        if reply.author.is_some() {
            header.append(&avatar::build(reply.author.as_deref()));
        }
        header.append(&meta_lines(reply.author.as_deref(), shown_date.as_deref()));
        row.append(&header);
    }
    let text = Label::new(Some(&reply.text));
    wrapping(&text);
    text.add_css_class("comment-body");
    row.append(&text);
    row
}

fn wrapping(label: &Label) {
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    // A wrapping label asks for its whole text on one line as its natural
    // width unless capped, and a `GtkFixed` hands every child its natural
    // width: without this a long comment would widen its card.
    label.set_max_width_chars(1);
}

fn replies_label(count: usize) -> String {
    tr_args("comments-replies", &[("count", (count as i64).into())])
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
    if !model.replies.is_empty() {
        parts.push(replies_label(model.replies.len()));
    }
    if model.resolved {
        parts.push(tr("comments-resolved"));
    }
    if model.locked {
        parts.push(tr("comments-locked"));
    }
    parts.join(", ")
}
