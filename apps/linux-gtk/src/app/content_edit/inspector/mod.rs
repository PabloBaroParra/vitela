//! Physical dimensions in the Edit PDF sidebar. A selection keeps its own
//! page number even if the user scrolls to another page.
//!
//! A selected object also gets X, Y, W and H fields (#884), in the chosen
//! unit and counted from the displayed page's top-left corner as the rulers
//! are (`frame`). Enter or leaving a field records the same command a drag
//! would (`apply`); anything the page cannot take puts the field back. With
//! nothing selected the page size stays a read-only line.
//!
//! Several items also get a row of align buttons (#886, `align`), three or
//! more two that space them evenly (#892, `distribute`), two images or
//! shapes two that give them one width or height (#894, `matching`), and
//! any selection two buttons that center it on the page (#888, `center`),
//! two that mirror its images and shapes (#946, `mirror`), a field that
//! turns them (#948, `angle`), one image four that crop it (#963, `crop`),
//! four that change its place in the page's paint order (#935, `order`),
//! Group and Ungroup (#940, `grouping`), and Lock or Unlock (#942,
//! `locking`). A group moves and restacks as one item; only `matching`
//! leaves its items out. With anything selected locked, every control but
//! Unlock is greyed and a note under the title says why. The buttons repeat
//! it on their tooltips; Group and Ungroup have wording of their own, and
//! give any other reason they have first.

pub(crate) mod align;
pub(crate) mod angle;
mod apply;
mod asked;
pub(crate) mod center;
pub(crate) mod crop;
pub(crate) mod distribute;
pub(crate) mod frame;
pub(crate) mod grouping;
pub(crate) mod locking;
pub(crate) mod matching;
pub(crate) mod mirror;
pub(crate) mod nudge;
pub(crate) mod order;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    glib, Box as GtkBox, Entry, EventControllerFocus, Grid, InputPurpose, Label, Orientation,
    ToggleButton,
};
use pdf_document::Rect;
use pdf_edit::{is_flat, ImageFrame, ImageTurn, Selection};
use pdf_render::PageRotation;

use crate::app::content_edit::offers::Refusals;
use crate::app::content_edit::{groups, locks};
use crate::app::i18n::{coordinate, dimensions, tr, tr_args};
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::measure_unit::MeasureUnit;
use crate::app::shortcuts::tooltip_with;
use crate::app::state::{DocumentSession, Viewer, ViewerState};

pub(crate) use asked::{stamp, BeforeEdit, Stamp};
use frame::Field;

/// What is selected, as far as the fields care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A text block a click selected: it moves, its size is the font's.
    Text,
    /// A run open in the inline editor: the editor owns it until it closes.
    Editing,
    Image,
    Shape,
    /// Several items, read and moved as their union — grouped (#940) or
    /// not.
    Group,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Text | Self::Editing => "edit-inspector-text",
            Self::Image => "edit-inspector-image",
            Self::Shape => "edit-inspector-shape",
            Self::Group => "edit-inspector-group",
        }
    }

    fn moves(self) -> bool {
        self != Self::Editing
    }

    /// What a corner drag can resize.
    fn resizes(self) -> bool {
        matches!(self, Self::Image | Self::Shape)
    }
}

/// The selection the fields describe: its kind, page and PDF-space box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Target {
    pub(crate) kind: Kind,
    pub(crate) page_index: usize,
    pub(crate) rect: Rect,
}

/// What a field's text is about: a selection, and the document it is in.
/// Another tab may have an object just like it in the same place, and what is
/// typed for one is not for the other.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Subject {
    session_id: u64,
    target: Target,
}

impl Subject {
    /// Whether it is still what is selected in the document in front: only
    /// then may what was typed for it be done.
    fn is_in_front(self, state: &ViewerState) -> bool {
        self.session_id == state.session_id
            && state.session.as_ref().and_then(selected) == Some(self.target)
    }
}

/// What the fields were last written with, so a refresh can tell a field
/// the reader is typing in from one that is merely stale.
#[derive(Default)]
struct Written {
    of: Cell<Option<Subject>>,
    unit: Cell<MeasureUnit>,
    texts: RefCell<[String; 4]>,
    /// The kind the lock's default was last set for.
    lock_kind: Cell<Option<Kind>>,
    /// What the lock was set to before an oblique image forced it on.
    lock_chosen: Cell<Option<bool>>,
}

#[derive(Clone)]
pub(crate) struct Inspector {
    pub(crate) root: GtkBox,
    title: Label,
    size: Label,
    /// Why every control below is greyed, shown while the selection is locked.
    pub(crate) locked_note: Label,
    /// The X/Y/W/H grid, shown while something is selected.
    pub(crate) geometry: Grid,
    fields: [Entry; 4],
    units: [Label; 2],
    pub(crate) lock: ToggleButton,
    /// Shown whenever something is selected.
    pub(crate) center: center::CenterRow,
    /// Shown in the multi-selection view only.
    pub(crate) align: align::AlignRow,
    /// Shown in the multi-selection view only, under the align row.
    pub(crate) distribute: distribute::DistributeRow,
    /// Shown in the multi-selection view only, under the distribute row.
    pub(crate) matching: matching::MatchRow,
    /// Shown with the order row, under the fields.
    pub(crate) angle: angle::AngleRow,
    /// Shown with the order row, above it.
    pub(crate) mirror: mirror::MirrorRow,
    /// Shown for one image, under the mirror row.
    pub(crate) crop: crop::CropCard,
    /// Shown whenever something is selected and no retype box is open.
    pub(crate) order: order::OrderRow,
    /// Shown with the order row.
    pub(crate) grouping: grouping::GroupingRow,
    /// Shown with the order row.
    pub(crate) locking: locking::LockingRow,
    written: Rc<Written>,
    /// How the selected image lies on its page, and what is hidden of it.
    frame: asked::Asked<Option<ImageFrame>>,
}

impl Inspector {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("edit-notice");
        root.set_visible(false);
        let title = Label::new(None);
        title.add_css_class("edit-card-title");
        let size = Label::new(None);
        for label in [&title, &size] {
            label.set_xalign(0.0);
            label.set_wrap(true);
            root.append(label);
        }

        let locked_note = Label::new(None);
        locked_note.set_xalign(0.0);
        locked_note.set_wrap(true);
        locked_note.add_css_class("edit-hint");
        locked_note.set_visible(false);
        root.append(&locked_note);

        let geometry = Grid::new();
        geometry.set_column_spacing(4);
        geometry.set_row_spacing(4);
        geometry.set_visible(false);
        let fields = Field::ALL.map(|field| {
            let entry = Entry::new();
            // Narrow, so the grid fits the narrowest tools panel.
            entry.set_width_chars(4);
            entry.set_max_width_chars(8);
            entry.set_hexpand(true);
            entry.set_input_purpose(InputPurpose::Number);
            let caption = Label::new(Some(&tr(caption_key(field))));
            caption.set_mnemonic_widget(Some(&entry));
            let (column, row) = match field {
                Field::X => (0, 0),
                Field::Y => (2, 0),
                Field::Width => (0, 1),
                Field::Height => (2, 1),
            };
            geometry.attach(&caption, column, row, 1, 1);
            geometry.attach(&entry, column + 1, row, 1, 1);
            entry
        });
        let units = [0, 1].map(|row| {
            let unit = Label::new(None);
            unit.add_css_class("edit-hint");
            geometry.attach(&unit, 4, row, 1, 1);
            unit
        });
        let lock = ToggleButton::new();
        lock.set_child(Some(&build_icon(Icon::AspectLock, 16, NEUTRAL_TINT)));
        lock.add_css_class("edit-inspector-lock");
        lock.set_tooltip_text(Some(&tr("edit-inspector-lock")));
        lock.update_property(&[gtk::accessible::Property::Label(&tr("edit-inspector-lock"))]);
        lock.set_valign(gtk::Align::Center);
        geometry.attach(&lock, 5, 0, 1, 2);
        root.append(&geometry);
        let angle = angle::AngleRow::build();
        root.append(&angle.root);
        let center = center::CenterRow::build();
        root.append(&center.root);
        let align = align::AlignRow::build();
        root.append(&align.root);
        let distribute = distribute::DistributeRow::build();
        root.append(&distribute.root);
        let matching = matching::MatchRow::build();
        root.append(&matching.root);
        let mirror = mirror::MirrorRow::build();
        root.append(&mirror.root);
        let crop = crop::CropCard::build();
        root.append(&crop.root);
        let order = order::OrderRow::build();
        root.append(&order.root);
        let grouping = grouping::GroupingRow::build();
        root.append(&grouping.root);
        let locking = locking::LockingRow::build();
        root.append(&locking.root);

        Self {
            root,
            title,
            size,
            locked_note,
            geometry,
            fields,
            units,
            lock,
            center,
            align,
            distribute,
            matching,
            angle,
            mirror,
            crop,
            order,
            grouping,
            locking,
            written: Rc::default(),
            frame: asked::Asked::default(),
        }
    }

    pub(crate) fn field(&self, field: Field) -> &Entry {
        &self.fields[field.index()]
    }

    /// How the text of `members` looks, asked of the page once for as long as
    /// neither changes.
    pub(crate) fn text_look(
        &self,
        session: &DocumentSession,
        members: &Selection,
    ) -> Option<crate::app::content_edit::text_look::Look> {
        self.order.text_look(session, members)
    }

    /// How the selected image lies on its page, and what is hidden of it.
    /// `None` for any other selection, and for an image that cannot be read.
    fn image_frame(&self, session: &DocumentSession, target: Target) -> Option<ImageFrame> {
        let selected = session.selected_image.as_ref();
        let image = selected
            .filter(|_| target.kind == Kind::Image)?
            .item
            .clone();
        let members = Selection {
            images: vec![image],
            ..Selection::default()
        };
        self.frame.get(session, members, |members| {
            super::crop::image_frame(session, &members.images[0])
        })
    }

    /// Whether some of the selected image is hidden, which the panel knows
    /// once it has shown that image.
    pub(crate) fn is_cropped(&self, session: &DocumentSession) -> bool {
        selected(session)
            .and_then(|target| self.image_frame(session, target))
            .is_some_and(|frame| !frame.crop().is_none())
    }

    /// How it is turned, by [`Self::image_frame`], and the angle the reader
    /// sees the image at.
    ///
    /// The page's own turn is asked for with an image to read it for, and
    /// not before: on a page not read yet the asking is a read of the file.
    fn seen_turn(&self, session: &DocumentSession, target: Target) -> Option<(ImageTurn, f64)> {
        let turn = self.image_frame(session, target)?.turn();
        let page = session.pages.get(target.page_index)?.rotation();
        Some((turn, turn.clockwise(page.degrees())))
    }

    /// What the crop card shows. `None` for anything but one image.
    fn crop_reading(
        &self,
        session: &DocumentSession,
        subject: Subject,
        unit: MeasureUnit,
    ) -> Option<crop::Reading> {
        let target = subject.target;
        if target.kind != Kind::Image {
            return None;
        }
        Some(crop::Reading {
            subject,
            unit,
            frame: self.image_frame(session, target),
            page: (session.pages.get(target.page_index)?.rotation()).degrees(),
        })
    }

    /// The angle the reader sees the selected image at, as the angle field
    /// has it. `None` for what has none.
    pub(crate) fn seen_angle(&self, session: &DocumentSession) -> Option<f64> {
        let (_, seen) = self.seen_turn(session, selected(session)?)?;
        Some(seen)
    }
}

fn caption_key(field: Field) -> &'static str {
    match field {
        Field::X => "edit-inspector-x",
        Field::Y => "edit-inspector-y",
        Field::Width => "edit-inspector-width",
        Field::Height => "edit-inspector-height",
    }
}

fn name_key(field: Field) -> &'static str {
    match field {
        Field::X => "edit-inspector-x-name",
        Field::Y => "edit-inspector-y-name",
        Field::Width => "edit-inspector-width-name",
        Field::Height => "edit-inspector-height-name",
    }
}

/// Commits a field on Enter and when focus leaves it, and wires the rows'
/// buttons.
pub(crate) fn connect(viewer: &Viewer) {
    align::connect(viewer);
    distribute::connect(viewer);
    matching::connect(viewer);
    center::connect(viewer);
    angle::connect(viewer);
    mirror::connect(viewer);
    crop::connect(viewer);
    order::connect(viewer);
    grouping::connect(viewer);
    locking::connect(viewer);
    for field in Field::ALL {
        let entry = viewer.edit_panel.inspector.field(field);
        on_commit(viewer, entry, move |viewer| commit(viewer, field));
    }
}

/// Runs `commit` on Enter in `entry` and when the focus leaves it.
pub(crate) fn on_commit(viewer: &Viewer, entry: &Entry, commit: impl Fn(&Viewer) + Copy + 'static) {
    entry.connect_activate({
        let viewer = viewer.clone();
        move |_| commit(&viewer)
    });
    on_leave(viewer, entry, commit);
}

/// Runs `commit` when the focus leaves `entry`.
pub(crate) fn on_leave(viewer: &Viewer, entry: &Entry, commit: impl Fn(&Viewer) + Copy + 'static) {
    let focus = EventControllerFocus::new();
    focus.connect_leave({
        let viewer = viewer.clone();
        // Deferred: focus can leave from inside a handler that holds the
        // session borrowed — a press on the canvas, a window switch.
        move |_| {
            let viewer = viewer.clone();
            glib::idle_add_local_once(move || commit(&viewer));
        }
    });
    entry.add_controller(focus);
}

pub(crate) fn selected(session: &DocumentSession) -> Option<Target> {
    let target = |kind, page_index, rect| {
        Some(Target {
            kind,
            page_index,
            rect,
        })
    };
    if let Some(editor) = &session.content_editor {
        return target(Kind::Editing, editor.page_index, editor.run.bbox);
    }
    if let Some(group) = &session.content_selection {
        return target(
            Kind::Group,
            group.page_index,
            super::multi::union(&group.members)?,
        );
    }
    if let Some(text) = &session.selected_text_block {
        return target(Kind::Text, text.page_index, text.run.bbox);
    }
    if let Some(image) = &session.selected_image {
        return target(Kind::Image, image.page_index, image.item.bbox);
    }
    session
        .selected_path
        .as_ref()
        .and_then(|shape| target(Kind::Shape, shape.page_index, shape.item.bbox))
}

/// What the inspector shows right now.
struct Summary {
    title: String,
    size: String,
    /// The selection and its displayed box, when there is one.
    geometry: Option<(Target, frame::Shown)>,
    editable: bool,
    /// Why the selection cannot change though the document can: it is
    /// locked.
    locked: Option<String>,
    /// For a several-item selection, whether it has anything to align;
    /// `None` for anything else.
    alignable: Option<bool>,
    /// For a several-item selection, whether it has enough to space
    /// evenly; `None` for anything else.
    distributable: Option<bool>,
    /// For a several-item selection, whether it has a width and a height
    /// to match; `None` for anything else.
    matchable: Option<[bool; 2]>,
    /// For any selection, whether it can travel to the page's middle;
    /// `None` with nothing selected.
    centerable: Option<bool>,
}

/// A selection at the cursor readout's precision, the page as the footer
/// shows it.
fn summary(session: &DocumentSession, unit: MeasureUnit) -> Option<Summary> {
    if let Some(target) = selected(session) {
        let page = session.pages.get(target.page_index)?;
        // Content boxes are unrotated PDF coordinates; page slots already
        // include the turn, so only swap the axes for selected objects.
        let rect = target.rect;
        let (width, height) = match page.rotation() {
            PageRotation::Clockwise90 | PageRotation::Clockwise270 => (rect.height, rect.width),
            _ => (rect.width, rect.height),
        };
        // The rows for several items, with each group counted as one.
        let several = session
            .content_selection
            .as_ref()
            .filter(|_| target.kind == Kind::Group)
            .map(|held| (&held.members, groups::partition(session, &held.members)));
        return Some(Summary {
            title: tr_args(
                target.kind.title(),
                &[("page", (target.page_index + 1).into())],
            ),
            size: dimensions(unit, width, height, unit.coordinate_decimals()),
            geometry: Some((target, frame::shown(rect, page.placement()))),
            editable: session.content_edit_access.refusal().is_none(),
            locked: locks::selected_refusal(session),
            alignable: several
                .as_ref()
                .map(|(members, groups)| align::can_align(members, groups)),
            distributable: several
                .as_ref()
                .map(|(members, groups)| distribute::can_distribute(members, groups)),
            matchable: several.as_ref().map(|(members, groups)| {
                matching::Side::ALL
                    .map(|side| matching::can_match(members, groups, side, page.rotation()))
            }),
            centerable: Some(center::can_center(session, target)),
        });
    }
    let index = session.last_visible.map_or(0, |(first, _)| first);
    let page = session.pages.get(index)?;
    Some(Summary {
        title: tr_args("edit-inspector-page", &[("page", (index + 1).into())]),
        size: dimensions(
            unit,
            page.width_pt.into(),
            page.height_pt.into(),
            unit.size_decimals(),
        ),
        geometry: None,
        editable: false,
        locked: None,
        alignable: None,
        distributable: None,
        matchable: None,
        centerable: None,
    })
}

/// The document as it is before an edit about to be recorded, for
/// [`after_edit`].
pub(crate) fn before_edit(viewer: &Viewer) -> Option<BeforeEdit> {
    let state = viewer.state.borrow();
    state.session.as_ref().map(BeforeEdit::of)
}

/// An edit was recorded and counted in `edit_revision`, and the content
/// selection may have outlived it: what is known of that stays known where
/// the edit left the pages' content alone, and is asked for again where not.
pub(crate) fn after_edit(viewer: &Viewer, before: Option<BeforeEdit>) {
    if let Some((session, before)) = viewer.state.borrow().session.as_ref().zip(before) {
        let inspector = &viewer.edit_panel.inspector;
        inspector.order.asked.carry_over(session, before);
        inspector.frame.carry_over(session, before);
    }
    crate::app::update_content_edit_controls(viewer);
}

pub(crate) fn refresh(viewer: &Viewer) {
    let inspector = &viewer.edit_panel.inspector;
    let unit = viewer.page_grid.unit();
    let summary = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| summary(session, unit));
    let document_refusal = viewer.content_edit_refusal();
    let refusals = match document_refusal.clone() {
        Some(refusal) => viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(crate::app::content_edit::restack::can_restack)
            .then(|| Refusals::all(refusal)),
        None => viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| inspector.order.refusals(session)),
    };
    let target = summary.as_ref().and_then(|summary| summary.geometry);
    let target = target.map(|(target, _)| target);
    let session_id = viewer.state.borrow().session_id;
    let about = |target| Subject { session_id, target };
    let turn = target.and_then(|target| {
        let state = viewer.state.borrow();
        inspector.seen_turn(state.session.as_ref()?, target)
    });
    let reading = turn.map_or(angle::Reading::By, |(_, seen)| angle::Reading::At(seen));
    inspector
        .order
        .show(refusals.as_ref().map(|refusals| refusals.order.clone()));
    inspector
        .mirror
        .show(refusals.as_ref().map(|refusals| refusals.mirror.clone()));
    let cropping = target.and_then(|target| {
        let state = viewer.state.borrow();
        inspector.crop_reading(state.session.as_ref()?, about(target), unit)
    });
    let locked = summary
        .as_ref()
        .and_then(|summary| summary.locked.as_deref());
    inspector
        .crop
        .show(cropping, document_refusal.as_deref().or(locked));
    inspector.angle.show(
        refusals.map(|refusals| refusals.rotate),
        target.map(about),
        reading,
    );
    inspector.grouping.show(
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(groups::act::refusals),
    );
    inspector.locking.show(
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(locks::act::offered),
    );
    let Some(summary) = summary else {
        inspector.root.set_visible(false);
        inspector.written.of.set(None);
        return;
    };
    inspector.title.set_text(&summary.title);
    inspector.size.set_text(&summary.size);
    inspector.size.set_visible(summary.geometry.is_none());
    inspector.root.set_visible(true);
    let locked = summary.locked.as_deref();
    inspector.locked_note.set_visible(locked.is_some());
    inspector.locked_note.set_text(locked.unwrap_or_default());
    inspector.center.show(
        summary
            .centerable
            .map(|centerable| centerable && summary.editable),
        locked,
    );
    inspector.align.show(
        summary
            .alignable
            .map(|alignable| alignable && summary.editable),
        locked,
    );
    inspector.distribute.show(
        summary
            .distributable
            .map(|distributable| distributable && summary.editable),
        locked,
    );
    inspector.matching.show(
        summary
            .matchable
            .map(|sides| sides.map(|side| side && summary.editable)),
        locked,
    );
    match summary.geometry {
        Some((target, shown)) => {
            show_fields(
                inspector,
                about(target),
                shown,
                unit,
                summary.editable,
                locked,
            );
            show_lock(
                inspector,
                target,
                shown,
                summary.editable && locked.is_none(),
                turn.is_some_and(|(turn, _)| turn.is_oblique()),
                locked,
            );
        }
        None => {
            inspector.geometry.set_visible(false);
            inspector.written.of.set(None);
            inspector.written.lock_kind.set(None);
        }
    }
}

fn show_fields(
    inspector: &Inspector,
    subject: Subject,
    shown: frame::Shown,
    unit: MeasureUnit,
    editable: bool,
    locked: Option<&str>,
) {
    let target = subject.target;
    let editable = editable && locked.is_none();
    let written = &inspector.written;
    // The same box of the same document in the same unit: a field whose text differs from what
    // was written is being typed in, and is left alone. Anything else is
    // a new reading, and wins over a half-typed value.
    let same = written.of.get() == Some(subject) && written.unit.get() == unit;
    let mut texts = written.texts.borrow_mut();
    for field in Field::ALL {
        let entry = inspector.field(field);
        let text = coordinate(unit, field.of(shown));
        // What was half typed into a field that is now greyed is dropped.
        let typing = same && editable && entry.text() != texts[field.index()];
        if !typing {
            entry.set_text(&text);
        }
        texts[field.index()] = text;
        let flat = field.is_size() && is_flat(field.of(shown));
        let open = if field.is_size() {
            target.kind.resizes() && !flat
        } else {
            target.kind.moves()
        };
        entry.set_sensitive(editable && open);
        entry.set_tooltip_text(locked);
        entry.update_property(&[gtk::accessible::Property::Label(&tr_args(
            name_key(field),
            &[("unit", unit.symbol().into())],
        ))]);
    }
    drop(texts);
    for label in &inspector.units {
        label.set_text(unit.symbol());
    }
    written.of.set(Some(subject));
    written.unit.set(unit);
    inspector.geometry.set_visible(true);
}

/// The proportions toggle: the reader's to set, but for an image whose sides
/// do not run along the page's, which any other proportions would slant. For
/// that one it is on and says why, and the next one gets back what the
/// reader had set.
fn show_lock(
    inspector: &Inspector,
    target: Target,
    shown: frame::Shown,
    editable: bool,
    oblique: bool,
    locked: Option<&str>,
) {
    let kind = &inspector.written.lock_kind;
    let chosen = &inspector.written.lock_chosen;
    if kind.get() != Some(target.kind) {
        kind.set(Some(target.kind));
        // A picture distorted by one typed side is almost never wanted; a
        // shape or a rule often is.
        inspector.lock.set_active(target.kind == Kind::Image);
        chosen.set(None);
    }
    if oblique {
        if chosen.get().is_none() {
            chosen.set(Some(inspector.lock.is_active()));
        }
        inspector.lock.set_active(true);
    } else if let Some(chosen) = chosen.take() {
        inspector.lock.set_active(chosen);
    }
    inspector.lock.set_sensitive(
        editable
            && !oblique
            && target.kind.resizes()
            && !is_flat(shown.width)
            && !is_flat(shown.height),
    );
    let oblique = oblique.then(|| tr("edit-inspector-lock-oblique"));
    let reason = locked.or(oblique.as_deref());
    inspector
        .lock
        .set_tooltip_text(Some(&tooltip_with(tr("edit-inspector-lock"), reason)));
}

/// Puts `field` back to what it last read.
fn revert(inspector: &Inspector, field: Field) {
    let text = inspector.written.texts.borrow()[field.index()].clone();
    inspector.field(field).set_text(&text);
}

/// Records what was typed into `field`, or puts the field back.
fn commit(viewer: &Viewer, field: Field) {
    let inspector = &viewer.edit_panel.inspector;
    let entry = inspector.field(field);
    let typed = entry.text();
    let shown_text = inspector.written.texts.borrow()[field.index()].clone();
    if typed == shown_text || !entry.is_sensitive() {
        return;
    }
    let Some(subject) = inspector.written.of.get() else {
        return revert(inspector, field);
    };
    let target = subject.target;
    let unit = inspector.written.unit.get();
    let placement = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        // The fields describe a selection that is no longer there, or one in
        // another document: a value typed for it must not land on whatever
        // replaced it.
        if !subject.is_in_front(&state) {
            drop(state);
            return revert(inspector, field);
        }
        match session.pages.get(target.page_index) {
            Some(page) => page.placement(),
            None => return,
        }
    };
    let Some(value) = frame::parse_length(&typed).map(|value| unit.to_points(value)) else {
        viewer.refuse(&tr("edit-inspector-invalid"));
        return revert(inspector, field);
    };
    // Retyped as it reads: the box is already there, to the field's
    // precision.
    if coordinate(unit, value) == shown_text {
        return revert(inspector, field);
    }
    let was = frame::shown(target.rect, placement);
    let now = frame::edited(was, field, value, inspector.lock.is_active());
    if !frame::accepts(was, now, placement) {
        viewer.refuse(&tr("edit-inspector-invalid"));
        return revert(inspector, field);
    }
    let to = frame::to_pdf(target.rect, was, now, placement.rotation);
    apply::apply(viewer, target, to);
    // Whatever the edit did, the fields read the session again: the box
    // where it landed, or where it stayed when the edit was refused.
    inspector.written.of.set(None);
    refresh(viewer);
}

#[cfg(test)]
mod display_tests {
    use super::*;
    use crate::app::content_edit::{block, resolve_click, test_support::Fixture};
    use crate::app::i18n::{speak, Language};
    use crate::app::measure_unit::MeasureUnit;

    #[gtk::test]
    fn gtk_ui_inspector_follows_the_visible_page_and_hides_without_a_document() {
        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let inspector = &viewer.edit_panel.inspector;
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("document");
            let mut second = crate::app::test_fixtures::page_slot(gtk::Overlay::new());
            second.width_pt = 612.0;
            second.height_pt = 792.0;
            session.pages.push(second);
            session.last_visible = Some((1, 1));
        }
        refresh(viewer);
        assert_eq!(inspector.title.text(), "Page 2");
        assert_eq!(inspector.size.text(), "216 × 279 mm");
        viewer.state.borrow_mut().session = None;
        refresh(viewer);
        assert!(!inspector.root.get_visible());
    }

    #[gtk::test]
    fn gtk_ui_inspector_returns_to_the_rotated_page_when_text_is_cleared() {
        let _language = speak(Language::Spanish);
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let inspector = &viewer.edit_panel.inspector;
        resolve_click(viewer, 0, Fixture::middle(&fixture.runs[0]));
        assert!(inspector.root.get_visible());
        assert_eq!(inspector.title.text(), "Texto · Página 1");
        assert!(inspector.size.text().contains(','));
        block::clear(viewer);
        assert_eq!(inspector.title.text(), "Página 1");
        assert_eq!(inspector.size.text(), "297 × 210 mm");
    }

    /// Issue #855: the page and a selection read in the chosen unit, and
    /// switching relabels the sidebar at once.
    #[gtk::test]
    fn gtk_ui_inspector_reads_and_relabels_in_the_chosen_unit() {
        let fixture = Fixture::new(PageRotation::None);
        let viewer = fixture.viewer();
        let inspector = &viewer.edit_panel.inspector;
        refresh(viewer);
        for (unit, text) in [
            (MeasureUnit::Cm, "21.0 × 29.7 cm"),
            (MeasureUnit::In, "8.26 × 11.69 in"),
            (MeasureUnit::Pt, "595 × 842 pt"),
            (MeasureUnit::Mm, "210 × 297 mm"),
        ] {
            viewer.page_grid.set_unit(unit);
            assert_eq!(inspector.size.text(), text, "{unit:?}");
        }
        resolve_click(viewer, 0, Fixture::middle(&fixture.runs[0]));
        let bbox = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().expect("document");
            session
                .selected_text_block
                .as_ref()
                .expect("a block")
                .run
                .bbox
        };
        viewer.page_grid.set_unit(MeasureUnit::Pt);
        assert_eq!(
            inspector.size.text(),
            format!("{:.1} × {:.1} pt", bbox.width, bbox.height)
        );
        viewer.page_grid.set_unit(MeasureUnit::Mm);
        assert_eq!(
            inspector.size.text(),
            format!(
                "{:.1} × {:.1} mm",
                bbox.width * 25.4 / 72.0,
                bbox.height * 25.4 / 72.0
            )
        );
    }
}
