//! Align and Distribute count a group as one item; Match size leaves it
//! alone.

use pdf_document::{ContentItemId, PathItem, PathPaint, Rect};

use super::super::{units, Unit};
use super::*;
use crate::app::content_edit::inspector::align::{aligned, can_align, Edge};
use crate::app::content_edit::inspector::distribute::{
    can_distribute, distributed, Direction, Spread,
};
use crate::app::content_edit::inspector::matching::{can_match, matched, Matched, Side};

const NONE: PageRotation = PageRotation::None;

fn shape(id: u64, x: f64, y: f64, side: f64) -> PathItem {
    PathItem {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: Rect {
            x,
            y,
            width: side,
            height: side,
        },
        paint: PathPaint::Fill,
    }
}

fn of(paths: &[PathItem]) -> Selection {
    Selection {
        paths: paths.to_vec(),
        ..Selection::default()
    }
}

fn lefts(selection: &Selection) -> Vec<f64> {
    selection.paths.iter().map(|path| path.bbox.x).collect()
}

/// Two grouped shapes 10 apart, and a loose one to their left.
fn a_group_and_a_loose_one() -> (Selection, Vec<Selection>) {
    let all = [
        shape(0, 100.0, 0.0, 20.0),
        shape(1, 130.0, 50.0, 20.0),
        shape(2, 40.0, 100.0, 30.0),
    ];
    (of(&all), vec![of(&all[..2])])
}

#[test]
fn align_moves_a_group_by_its_own_edge_and_keeps_its_shape() {
    let (all, groups) = a_group_and_a_loose_one();
    let placed = aligned(&all, &groups, Edge::Left, NONE).expect("two items");
    assert_eq!(lefts(&placed), [40.0, 70.0, 40.0]);
    let placed = aligned(&all, &groups, Edge::Right, NONE).expect("two items");
    assert_eq!(lefts(&placed), [100.0, 130.0, 120.0]);
}

#[test]
fn a_lone_group_has_nothing_to_align_with() {
    let (all, groups) = a_group_and_a_loose_one();
    assert!(can_align(&all, &groups));
    assert!(!can_align(&groups[0], &groups));
    assert!(can_align(&groups[0], &[]), "loose, it would");
}

#[test]
fn distribute_spaces_groups_and_loose_items_alike() {
    let all = [
        shape(0, 0.0, 0.0, 10.0),
        shape(1, 20.0, 0.0, 10.0),
        shape(2, 30.0, 0.0, 10.0),
        shape(3, 90.0, 0.0, 10.0),
    ];
    let groups = [of(&all[1..3])];
    let all = of(&all);
    let Some(Spread::Moved(placed)) = distributed(&all, &groups, Direction::Horizontal, NONE)
    else {
        panic!("three items spread");
    };
    // 100 wide, 40 of it covered, two gaps of 30.
    assert_eq!(lefts(&placed), [0.0, 40.0, 50.0, 90.0]);
    let two = Selection {
        paths: all.paths[..3].to_vec(),
        ..Selection::default()
    };
    assert!(can_distribute(&two, &[]));
    assert!(!can_distribute(&two, &groups), "two items with the group");
}

#[test]
fn match_size_leaves_what_is_grouped_alone() {
    let all = [
        shape(0, 0.0, 0.0, 90.0),
        shape(1, 200.0, 0.0, 10.0),
        shape(2, 300.0, 0.0, 20.0),
        shape(3, 400.0, 0.0, 30.0),
    ];
    let groups = [of(&all[..2])];
    let all = of(&all);
    let Some(Matched::Resized(placed)) = matched(&all, &groups, Side::Width, NONE, &[]) else {
        panic!("two loose shapes match");
    };
    let widths: Vec<f64> = placed.paths.iter().map(|path| path.bbox.width).collect();
    assert_eq!(widths, [90.0, 10.0, 30.0, 30.0]);
    assert!(!can_match(&groups[0], &groups, Side::Width, NONE));
}

#[test]
fn every_item_is_in_exactly_one_unit() {
    let (all, groups) = a_group_and_a_loose_one();
    let units = units(&all, &groups);
    assert_eq!(units.len(), 2);
    for path in &all.paths {
        let item = (crate::app::content_edit::tracked::Kind::Path, path.id);
        assert_eq!(
            units
                .iter()
                .flat_map(Unit::items)
                .filter(|held| *held == item)
                .count(),
            1
        );
    }
}

/// Through the inspector's own door: the group lands as one, as one step.
#[gtk::test]
fn gtk_ui_the_align_button_moves_a_group_as_one_item() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    let align = &viewer.edit_panel.inspector.align;
    assert!(!align.button(Edge::Left).is_sensitive(), "a lone group");
    shift_click(&fixture, GREEN);
    assert!(align.button(Edge::Left).is_sensitive());

    align.button(Edge::Right).emit_clicked();
    settle(viewer);

    let lefts: Vec<_> = shown(viewer)
        .paths
        .iter()
        .map(|p| p.bbox.x.round())
        .collect();
    assert_eq!(lefts, [220.0, 370.0, 400.0]);
    assert_eq!(entries(viewer).len(), 1);
}
