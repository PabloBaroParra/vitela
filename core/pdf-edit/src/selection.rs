//! A set of page items edited as one (B25 P3, T-208): what a marquee or a
//! SHIFT+click gathers — text runs, images and vector paths of one page —
//! moved or removed as a single undo step.
//!
//! Like a text block ([`crate::group`]), a selection is not an object in the
//! file. Every edit of it is a [`Command::Batch`] of the ordinary edits of
//! its members, so the save replays it the way it replays them one by one.
//! A "table" the user drags is exactly this: its border paths plus the text
//! inside them, gathered by the marquee.

use std::cmp::Reverse;

use pdf_document::{Affine, Command, ImageItem, PathItem, Rect, TextRun, TransformItem};

/// The members of a selection, each as `read_page_content` (and
/// `read_page_paths`) reads it now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub runs: Vec<TextRun>,
    pub images: Vec<ImageItem>,
    pub paths: Vec<PathItem>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.images.is_empty() && self.paths.is_empty()
    }

    /// Whether every member sits on one page — a move by an offset only
    /// means something there.
    pub fn is_on_one_page(&self) -> bool {
        let mut pages = self
            .runs
            .iter()
            .map(|run| run.page)
            .chain(self.images.iter().map(|image| image.page))
            .chain(self.paths.iter().map(|path| path.page));
        match pages.next() {
            Some(first) => pages.all(|page| page == first),
            None => true,
        }
    }
}

/// Moves every member by `(dx, dy)` points, as one undo step. Each member
/// keeps its size: only the origin of its destination changes.
///
/// Paths go first: a run carries the underline it was given (see
/// `crate::restyle`), so once the line has moved as a member of its own the
/// run no longer finds one to carry, and nothing is moved twice — or looked
/// for where it no longer is. [`remove_selection`] orders them the same way.
pub fn move_selection(selection: &Selection, dx: f64, dy: f64) -> Option<Command> {
    let shift = |bbox: Rect| Rect {
        x: bbox.x + dx,
        y: bbox.y + dy,
        ..bbox
    };
    let mut placed = selection.clone();
    for run in &mut placed.runs {
        run.bbox = shift(run.bbox);
    }
    for image in &mut placed.images {
        image.bbox = shift(image.bbox);
    }
    for path in &mut placed.paths {
        path.bbox = shift(path.bbox);
    }
    place_selection(selection, &placed)
}

/// Moves every member to the box `placed` holds for it, as one undo step —
/// what aligning a selection does, where each member travels its own way.
/// An image or a path whose box changes size is resized to it instead —
/// what matching sizes does (#894). A text run is only ever moved.
///
/// `placed` names the same members as `selection`, in the same order, at
/// their destinations; `None` when it names any other, or nothing. Members
/// go in [`move_selection`]'s order, for its reason.
pub fn place_selection(selection: &Selection, placed: &Selection) -> Option<Command> {
    let same = selection.runs.len() == placed.runs.len()
        && selection.images.len() == placed.images.len()
        && selection.paths.len() == placed.paths.len()
        && (selection.runs.iter().zip(&placed.runs)).all(|(a, b)| a.id == b.id)
        && (selection.images.iter().zip(&placed.images)).all(|(a, b)| a.id == b.id)
        && (selection.paths.iter().zip(&placed.paths)).all(|(a, b)| a.id == b.id);
    if !same {
        return None;
    }
    let runs = (selection.runs.iter().zip(&placed.runs)).map(|(run, to)| Command::MoveTextRun {
        item: run.clone(),
        to: to.bbox,
    });
    let images = (selection.images.iter().zip(&placed.images)).map(|(image, to)| {
        let (item, to) = (image.clone(), to.bbox);
        if resized(image.bbox, to) {
            Command::ResizeImage { item, to }
        } else {
            Command::MoveImage { item, to }
        }
    });
    let paths = (selection.paths.iter().zip(&placed.paths)).map(|(path, to)| {
        let (item, to) = (path.clone(), to.bbox);
        if resized(path.bbox, to) {
            Command::ResizePath { item, to }
        } else {
            Command::MovePath { item, to }
        }
    });
    batch(paths.chain(runs).chain(images).collect())
}

/// Which way a selection is mirrored, in **page space**: a shell showing a
/// turned page maps what its reader calls horizontal onto one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorAxis {
    /// Left and right change places.
    X,
    /// Bottom and top change places.
    Y,
}

/// Mirrors every member about the middle of the box they cover together, as
/// one undo step. `None` when there is nothing to mirror, or text among it:
/// a run has no mirrored form this crate can write.
///
/// One command and not a batch of one per member, for the reason
/// [`Command::TransformContent`] gives.
pub fn mirror_selection(selection: &Selection, axis: MirrorAxis) -> Option<Command> {
    let items = transform_items(selection)?;
    let (x, y) = middle(selection);
    let by = match axis {
        MirrorAxis::X => Affine::mirror_x(x),
        MirrorAxis::Y => Affine::mirror_y(y),
    };
    Some(Command::TransformContent { items, by })
}

/// Turns every member by `degrees` about the middle of the box they cover
/// together, as one undo step and one command, as [`mirror_selection`] does;
/// `None` for the same selections.
///
/// Clockwise as the reader sees it, whatever way the page itself is turned:
/// that turn takes the selection and everything round it along. In page
/// space, whose y axis points up, it is a negative turn.
pub fn rotate_selection(selection: &Selection, degrees: f64) -> Option<Command> {
    let items = transform_items(selection)?;
    let by = Affine::rotation(-degrees, middle(selection));
    Some(Command::TransformContent { items, by })
}

/// The middle of the box the images and shapes of `selection` cover together.
fn middle(selection: &Selection) -> (f64, f64) {
    let boxes = || {
        let images = selection.images.iter().map(|image| image.bbox);
        images.chain(selection.paths.iter().map(|path| path.bbox))
    };
    let middle = |low: fn(Rect) -> f64, size: fn(Rect) -> f64| {
        let from = boxes().map(low).fold(f64::INFINITY, f64::min);
        let to = (boxes().map(|bbox| low(bbox) + size(bbox))).fold(f64::NEG_INFINITY, f64::max);
        (from + to) / 2.0
    };
    (middle(|b| b.x, |b| b.width), middle(|b| b.y, |b| b.height))
}

/// `selection` as what a matrix takes along. `None` when it is empty or has
/// text in it.
pub fn transform_items(selection: &Selection) -> Option<Vec<TransformItem>> {
    let images = selection.images.iter().cloned().map(TransformItem::Image);
    let paths = selection.paths.iter().cloned().map(TransformItem::Path);
    let items: Vec<TransformItem> = images.chain(paths).collect();
    (selection.runs.is_empty() && !items.is_empty()).then_some(items)
}

/// Removes every member, as one undo step.
///
/// Shapes first, for [`move_selection`]'s reason, and each kind last painted
/// first: two equal words, shapes or inline pictures in one place are told
/// apart by their number alone, and a removal numbers those after it
/// anew.
pub fn remove_selection(selection: &Selection) -> Option<Command> {
    let Selection {
        mut runs,
        mut images,
        mut paths,
    } = selection.clone();
    runs.sort_by_key(|run| Reverse(run.id.0));
    images.sort_by_key(|image| Reverse(image.id.0));
    paths.sort_by_key(|path| Reverse(path.id.0));
    let runs = runs.into_iter().map(Command::RemoveTextRun);
    let images = (images.into_iter()).map(|item| Command::RemoveImage { item, source: None });
    let paths = paths.into_iter().map(Command::RemovePath);
    batch(paths.chain(runs).chain(images).collect())
}

/// Whether going from `from` to `to` changes the box's size, not only its
/// place: a path move reads only `to`'s origin, so a new size has to be a
/// resize to land.
fn resized(from: Rect, to: Rect) -> bool {
    (from.width, from.height) != (to.width, to.height)
}

fn batch(children: Vec<Command>) -> Option<Command> {
    (!children.is_empty()).then_some(Command::Batch(children))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{ContentItemId, FontKind, ImageSource, PageId, PathPaint};

    fn rect(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 40.0,
            height: 12.0,
        }
    }

    fn run(id: u64, page: u32) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(page),
            bbox: rect(10.0, 20.0),
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "cell".to_string(),
        }
    }

    fn image(id: u64) -> ImageItem {
        ImageItem {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: rect(100.0, 200.0),
            source: ImageSource::Resource("Im1".to_string()),
        }
    }

    fn path(id: u64) -> PathItem {
        PathItem {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: rect(5.0, 15.0),
            paint: PathPaint::Stroke,
        }
    }

    #[test]
    fn a_move_shifts_every_kind_by_the_same_offset_and_keeps_sizes() {
        let selection = Selection {
            runs: vec![run(1, 0)],
            images: vec![image(2)],
            paths: vec![path(3)],
        };

        let Some(Command::Batch(children)) = move_selection(&selection, 7.0, -3.0) else {
            panic!("a selection move is one batch");
        };

        assert_eq!(
            children,
            [
                Command::MovePath {
                    item: path(3),
                    to: rect(12.0, 12.0),
                },
                Command::MoveTextRun {
                    item: run(1, 0),
                    to: rect(17.0, 17.0),
                },
                Command::MoveImage {
                    item: image(2),
                    to: rect(107.0, 197.0),
                },
            ]
        );
    }

    #[test]
    fn a_mirror_turns_every_member_about_the_middle_of_them_all() {
        // Boxes from 5 to 140 across and 15 to 212 up.
        let selection = Selection {
            images: vec![image(2)],
            paths: vec![path(3)],
            ..Selection::default()
        };
        let items = vec![TransformItem::Image(image(2)), TransformItem::Path(path(3))];
        assert_eq!(
            mirror_selection(&selection, MirrorAxis::X),
            Some(Command::TransformContent {
                items: items.clone(),
                by: Affine::mirror_x(72.5),
            })
        );
        assert_eq!(
            mirror_selection(&selection, MirrorAxis::Y),
            Some(Command::TransformContent {
                items,
                by: Affine::mirror_y(113.5),
            })
        );
    }

    /// Clockwise as seen is a negative turn of page space, about the middle
    /// of the box the members cover together.
    #[test]
    fn a_rotation_turns_every_member_about_the_middle_of_them_all() {
        let selection = Selection {
            images: vec![image(2)],
            paths: vec![path(3)],
            ..Selection::default()
        };
        assert_eq!(
            rotate_selection(&selection, 30.0),
            Some(Command::TransformContent {
                items: vec![TransformItem::Image(image(2)), TransformItem::Path(path(3))],
                by: Affine::rotation(-30.0, (72.5, 113.5)),
            })
        );
        let mut with_text = selection;
        with_text.runs.push(run(1, 0));
        assert_eq!(rotate_selection(&with_text, 30.0), None);
        assert_eq!(rotate_selection(&Selection::default(), 30.0), None);
    }

    #[test]
    fn nothing_or_text_has_no_mirror() {
        let mut selection = Selection::default();
        assert_eq!(mirror_selection(&selection, MirrorAxis::X), None);
        selection.images.push(image(2));
        selection.runs.push(run(1, 0));
        assert_eq!(mirror_selection(&selection, MirrorAxis::X), None);
    }

    #[test]
    fn a_removal_names_every_member_once() {
        let selection = Selection {
            runs: vec![run(1, 0)],
            images: vec![image(2)],
            paths: vec![path(3)],
        };

        let Some(Command::Batch(children)) = remove_selection(&selection) else {
            panic!("a selection removal is one batch");
        };

        assert_eq!(
            children,
            [
                Command::RemovePath(path(3)),
                Command::RemoveTextRun(run(1, 0)),
                Command::RemoveImage {
                    item: image(2),
                    source: None,
                },
            ]
        );
        assert!(children.iter().all(Command::is_batchable));
    }

    #[test]
    fn an_empty_selection_edits_nothing() {
        assert_eq!(move_selection(&Selection::default(), 1.0, 1.0), None);
        assert_eq!(remove_selection(&Selection::default()), None);
    }

    /// Alignment (#762): each member goes to a box of its own, still one
    /// batch, paths first.
    #[test]
    fn a_placement_sends_each_member_to_its_own_box() {
        let selection = Selection {
            runs: vec![run(1, 0)],
            images: vec![image(2)],
            paths: vec![path(3)],
        };
        let mut placed = selection.clone();
        placed.runs[0].bbox = rect(50.0, 20.0);
        placed.images[0].bbox = rect(50.0, 200.0);
        placed.paths[0].bbox = rect(50.0, 15.0);

        let Some(Command::Batch(children)) = place_selection(&selection, &placed) else {
            panic!("a placement is one batch");
        };

        assert_eq!(
            children,
            [
                Command::MovePath {
                    item: path(3),
                    to: rect(50.0, 15.0),
                },
                Command::MoveTextRun {
                    item: run(1, 0),
                    to: rect(50.0, 20.0),
                },
                Command::MoveImage {
                    item: image(2),
                    to: rect(50.0, 200.0),
                },
            ]
        );
    }

    /// Matching sizes (#894): a member whose box changes size is resized,
    /// one that only travels is moved — still one batch, paths first.
    #[test]
    fn a_placement_that_changes_a_size_resizes_that_member() {
        let selection = Selection {
            runs: vec![run(1, 0)],
            images: vec![image(2), image(4)],
            paths: vec![path(3)],
        };
        let mut placed = selection.clone();
        placed.images[0].bbox.width = 80.0;
        placed.images[1].bbox.x = 120.0;
        placed.paths[0].bbox.height = 30.0;

        let Some(Command::Batch(children)) = place_selection(&selection, &placed) else {
            panic!("a placement is one batch");
        };

        assert_eq!(
            children,
            [
                Command::ResizePath {
                    item: path(3),
                    to: placed.paths[0].bbox,
                },
                Command::MoveTextRun {
                    item: run(1, 0),
                    to: rect(10.0, 20.0),
                },
                Command::ResizeImage {
                    item: image(2),
                    to: placed.images[0].bbox,
                },
                Command::MoveImage {
                    item: image(4),
                    to: placed.images[1].bbox,
                },
            ]
        );
        assert!(children.iter().all(Command::is_batchable));
    }

    #[test]
    fn a_placement_naming_other_members_is_refused() {
        let selection = Selection {
            runs: vec![run(1, 0)],
            paths: vec![path(3)],
            ..Selection::default()
        };
        let fewer = Selection {
            runs: vec![run(1, 0)],
            ..Selection::default()
        };
        let other = Selection {
            runs: vec![run(9, 0)],
            paths: vec![path(3)],
            ..Selection::default()
        };
        assert_eq!(place_selection(&selection, &fewer), None);
        assert_eq!(place_selection(&selection, &other), None);
        assert_eq!(
            place_selection(&Selection::default(), &Selection::default()),
            None
        );
    }

    #[test]
    fn members_on_two_pages_are_not_one_page() {
        let mixed = Selection {
            runs: vec![run(1, 0), run(2, 1)],
            ..Selection::default()
        };
        assert!(!mixed.is_on_one_page());
        assert!(Selection {
            runs: vec![run(1, 0)],
            images: vec![image(2)],
            paths: vec![path(3)],
        }
        .is_on_one_page());
    }
}
