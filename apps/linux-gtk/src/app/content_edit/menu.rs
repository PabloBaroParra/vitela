//! The selection's right-click menu in Edit PDF mode (issue #922): what the
//! inspector's rows and the keys do to the selected items, one press away.
//!
//! A secondary press inside the selection — the dashed box of a several-item
//! selection, or the box of a single selected text block, image or shape —
//! opens this menu instead of the page's, and keeps the selection; so does
//! the Menu key on the canvas while something is selected
//! (`page_menu::connect_canvas_key`). A press anywhere else, or with the
//! retype box open, still opens the page's menu.
//!
//! Every entry runs what its own door already runs — the inspector's
//! Align, Center on page, Distribute and Match size buttons, Ctrl+X, Ctrl+C,
//! Ctrl+D and Delete — so its refusal, status line and single undo step are
//! that door's. The enablement is read from the same predicates the
//! inspector shows or hides its rows by, and a greyed entry says why.
//!
//! Group and Ungroup (#940) are always there, greyed with the reason when
//! the selection gives them nothing to do. A group is one item to Align and
//! Distribute, and none to Match size (`groups`).
//!
//! Lock (#942) follows them, or Unlock when anything selected is locked.
//! What would change the selection is greyed then, and copying it is not.
//!
//! Bring forward, Send backward, Bring to front and Send to back (#935)
//! are offered as the core answers for the page, greyed with its reason.
//!
//! Mirror horizontally and Mirror vertically (#946) are greyed with the
//! reason for a selection with text in it, or with something the page draws
//! in more than one place. So are Rotate 90° left and Rotate 90° right
//! (#948), which turn the selection; the page's menu turns the page.
//!
//! Repeat on other pages… (#951) follows Duplicate, greyed as copying is, and
//! in a document of one page.
//!
//! A single selected image gets [`image_menu`]'s Replace image… and Extract
//! image… first (issue #924).

use pdf_document::{Rect, Restack};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use super::inspector::{self, align, center, distribute, matching};
use super::transform::{Change, Direction, Quarter};
use super::{
    clipboard, duplicate, geometry, groups, image_menu, locks, multi, offers, repeat, restack,
    transform,
};
use crate::app::context_menu::{Entry, Sections};
use crate::app::i18n::tr;
use crate::app::shortcuts;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::z_order;

/// Said when an entry runs after the selection it was offered for changed.
const SELECTION_GONE: &str = "edit-menu-selection-gone";

/// The selection as the menu was opened over it: its page and members.
type Held = (usize, Selection);

/// What the menu acts on in `session`: the selected items and their page,
/// unless the retype box owns the page.
fn held(session: &DocumentSession) -> Option<Held> {
    if session.content_editor.is_some() {
        return None;
    }
    clipboard::current_selection(session)
}

/// Whether a press at `point` (PDF page space) on page `page_index` is
/// inside the selection, within `reach` of its box — where a group drag
/// would grab it. Only in content-edit mode.
pub(crate) fn hits(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    if !super::mode_is_active(viewer) {
        return false;
    }
    let state = viewer.state.borrow();
    let Some((page, members)) = state.session.as_ref().and_then(held) else {
        return false;
    };
    page == page_index
        && multi::union(&members).is_some_and(|bbox| geometry::contains(grown(bbox, reach), point))
}

fn grown(rect: Rect, by: f64) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + 2.0 * by,
        height: rect.height + 2.0 * by,
    }
}

/// Whether a secondary press at `point` opens this menu: one inside the
/// selection, or on an item of a group, which selects the group first as a
/// click on it does.
pub(crate) fn takes(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    hits(viewer, page_index, point, reach) || groups::select_at(viewer, page_index, point, reach)
}

/// Whether the Menu key should open this menu: content-edit mode with
/// something selected and no retype box open.
pub(crate) fn is_offered(viewer: &Viewer) -> bool {
    super::mode_is_active(viewer)
        && viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(held)
            .is_some()
}

/// What the menu needs to know of the selection.
struct Found {
    held: Held,
    several: bool,
    image: bool,
    centerable: bool,
    rotation: PageRotation,
    /// The groups in the selection.
    groups: Vec<Selection>,
    /// Why Group and Ungroup are greyed.
    grouping: [Option<&'static str>; 2],
    /// Why the selection cannot change, when it is locked.
    locked: Option<String>,
    locking: Option<locks::act::Act>,
}

/// The selection's menu, as things stand. Empty when there is nothing
/// selected to act on.
pub(crate) fn entries(viewer: &Viewer) -> Sections {
    let found = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(|session| {
            let held = held(session)?;
            let target = inspector::selected(session)?;
            let rotation = session.pages.get(held.0)?.rotation();
            let several = session.content_selection.is_some();
            let image = !several && session.selected_image.is_some();
            let centerable = center::can_center(session, target);
            let groups = groups::partition(session, &held.1);
            let grouping = groups::act::refusals(session).unwrap_or_default();
            Some(Found {
                held,
                several,
                image,
                centerable,
                rotation,
                groups,
                grouping,
                locked: locks::selected_refusal(session),
                locking: locks::act::offered(session),
            })
        })
    };
    let Some(Found {
        held,
        several,
        image,
        centerable,
        rotation,
        groups,
        grouping,
        locked,
        locking,
    }) = found
    else {
        return Vec::new();
    };
    let members = held.1.clone();
    let copying = viewer.content_edit_refusal();
    // What changes the selection asks for one thing more than what copies it.
    let refusal = copying.clone().or(locked);
    // Each entry acts on the selection the menu was opened over, and on
    // nothing once that has changed.
    let on_it = |run: Box<dyn Fn(&Viewer)>| {
        let viewer = viewer.clone();
        let held = held.clone();
        move || {
            if still_held(&viewer, &held) {
                run(&viewer);
            } else {
                viewer.refuse(&tr(SELECTION_GONE));
            }
        }
    };

    let mut arrange = Vec::new();
    if several {
        arrange.push(submenu(
            "edit-inspector-align",
            refusal.clone().or_else(|| {
                (!align::can_align(&members, &groups)).then(|| tr("edit-menu-align-needs"))
            }),
            align::Edge::ALL
                .into_iter()
                .map(|edge| {
                    Entry::new(
                        tr(align_label(edge)),
                        on_it(Box::new(move |viewer| align::align(viewer, edge))),
                    )
                })
                .collect(),
        ));
    }
    arrange.push(submenu(
        "edit-inspector-center",
        refusal
            .clone()
            .or_else(|| (!centerable).then(|| tr("edit-menu-center-needs"))),
        center::Direction::ALL
            .into_iter()
            .map(|direction| {
                Entry::new(
                    tr(center_label(direction)),
                    on_it(Box::new(move |viewer| center::center(viewer, direction))),
                )
            })
            .collect(),
    ));
    if several {
        arrange.push(submenu(
            "edit-inspector-distribute",
            refusal.clone().or_else(|| {
                (!distribute::can_distribute(&members, &groups))
                    .then(|| tr("edit-menu-distribute-needs"))
            }),
            distribute::Direction::ALL
                .into_iter()
                .map(|direction| {
                    Entry::new(
                        tr(distribute_label(direction)),
                        on_it(Box::new(move |viewer| {
                            distribute::distribute(viewer, direction)
                        })),
                    )
                })
                .collect(),
        ));
        let sides =
            matching::Side::ALL.map(|side| matching::can_match(&members, &groups, side, rotation));
        // Grouped items keep their size: where they are what is missing, the
        // reason is the group.
        let match_reason = |sides: &[matching::Side], needs: &'static str| {
            let ungrouped = |side: &_| matching::can_match(&members, &[], *side, rotation);
            tr(if sides.iter().any(ungrouped) {
                "edit-menu-match-grouped"
            } else {
                needs
            })
        };
        arrange.push(submenu(
            "edit-inspector-match",
            refusal.clone().or_else(|| {
                (!sides.contains(&true))
                    .then(|| match_reason(&matching::Side::ALL, "edit-menu-match-needs"))
            }),
            matching::Side::ALL
                .into_iter()
                .zip(sides)
                .map(|(side, offered)| {
                    Entry::new(
                        tr(match_label(side)),
                        on_it(Box::new(move |viewer| matching::match_side(viewer, side))),
                    )
                    .refused(
                        (!offered).then(|| match_reason(&[side], "edit-menu-match-side-needs")),
                    )
                })
                .collect(),
        ));
    }

    // Asked of the page once, as the menu opens: everything offered when the
    // core cannot tell without recording.
    let refusals = offers::refusals(viewer).unwrap_or_default();
    let change = |name: &str, change: Change, refused: &Option<String>| {
        let run = on_it(Box::new(move |viewer| transform::transform(viewer, change)));
        Entry::new(tr(name), run).refused(refused.clone())
    };
    arrange.extend(Direction::ALL.map(|direction| {
        let (name, by) = (direction.name_key(), Change::Mirror(direction));
        change(name, by, &refusals.mirror)
    }));
    arrange.extend(
        Quarter::ALL.map(|quarter| change(quarter.name_key(), quarter.change(), &refusals.rotate)),
    );

    let copy_refusal = viewer.text_extraction_refusal();
    let cut = Entry::new(
        tr("shortcuts-cut"),
        on_it(Box::new(|viewer| {
            clipboard::try_cut(viewer);
        })),
    )
    .shortcut(shortcuts::CUT)
    .refused(copy_refusal.clone().or_else(|| refusal.clone()));
    let copy = Entry::new(
        tr("shortcuts-copy"),
        on_it(Box::new(|viewer| {
            clipboard::try_copy(viewer);
        })),
    )
    .shortcut(shortcuts::COPY)
    .refused(copy_refusal.clone());
    let duplicate = Entry::new(
        tr("annotate-menu-duplicate"),
        on_it(Box::new(duplicate::duplicate)),
    )
    .shortcut(shortcuts::DUPLICATE)
    .refused(copying.clone());
    let repeat = Entry::new(tr("edit-menu-repeat"), on_it(Box::new(repeat::begin)))
        .refused(copy_refusal.or(copying).or_else(|| repeat::refusal(viewer)));
    let delete = Entry::new(
        tr("annotate-delete"),
        on_it(Box::new(|viewer| {
            super::delete_selection(viewer);
        })),
    )
    .shortcut(shortcuts::DELETE)
    .refused(refusal);

    let order = Restack::ALL
        .into_iter()
        .zip(refusals.order)
        .map(|(to, refused)| {
            Entry::new(
                tr(z_order::label_key(to)),
                on_it(Box::new(move |viewer| restack::restack(viewer, to))),
            )
            .shortcut(z_order::shortcut(to))
            .refused(refused)
        })
        .collect();

    let mut grouping = groups::act::entries(grouping, |run| Box::new(on_it(run)));
    grouping.extend(locking.map(|act| locks::act::entry(act, |run| Box::new(on_it(run)))));

    let mut sections = Vec::new();
    if image {
        sections.push(image_menu::entries(viewer, |run| Box::new(on_it(run))));
    }
    sections.extend([
        arrange,
        order,
        grouping,
        vec![cut, copy, duplicate, repeat],
        vec![delete],
    ]);
    sections
}

/// A submenu entry reading `key` that opens `entries`, or a greyed entry
/// saying `refusal` when there is one.
fn submenu(key: &str, refusal: Option<String>, entries: Vec<Entry>) -> Entry {
    match refusal {
        None => Entry::submenu(tr(key), vec![entries]),
        refused => Entry::new(tr(key), || {}).refused(refused),
    }
}

/// Whether the selection is still the one in `held`.
fn still_held(viewer: &Viewer, held: &Held) -> bool {
    super::mode_is_active(viewer)
        && viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(self::held)
            .is_some_and(|now| now == *held)
}

fn align_label(edge: align::Edge) -> &'static str {
    match edge {
        align::Edge::Left => "edit-menu-align-left",
        align::Edge::Center => "edit-menu-align-center",
        align::Edge::Right => "edit-menu-align-right",
        align::Edge::Top => "edit-menu-align-top",
        align::Edge::Middle => "edit-menu-align-middle",
        align::Edge::Bottom => "edit-menu-align-bottom",
    }
}

fn center_label(direction: center::Direction) -> &'static str {
    match direction {
        center::Direction::Horizontal => "edit-menu-center-horizontal",
        center::Direction::Vertical => "edit-menu-center-vertical",
    }
}

fn distribute_label(direction: distribute::Direction) -> &'static str {
    match direction {
        distribute::Direction::Horizontal => "edit-menu-distribute-horizontal",
        distribute::Direction::Vertical => "edit-menu-distribute-vertical",
    }
}

fn match_label(side: matching::Side) -> &'static str {
    match side {
        matching::Side::Width => "edit-menu-match-width",
        matching::Side::Height => "edit-menu-match-height",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};

    #[test]
    fn every_menu_label_and_reason_exists_in_both_languages() {
        let keys = align::Edge::ALL
            .map(align_label)
            .into_iter()
            .chain(center::Direction::ALL.map(center_label))
            .chain(distribute::Direction::ALL.map(distribute_label))
            .chain(matching::Side::ALL.map(match_label))
            .chain([
                SELECTION_GONE,
                "edit-menu-align-needs",
                "edit-menu-center-needs",
                "edit-menu-distribute-needs",
                "edit-menu-match-grouped",
                "edit-menu-match-needs",
                "edit-menu-match-side-needs",
            ])
            .chain(groups::act::MESSAGE_KEYS);
        for key in keys {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }
}
