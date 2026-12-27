//! Opacity, stroke width and dash of an annotation across the UniFFI boundary.

use std::sync::Arc;

use pdf_ffi::{
    apply_edit, create_document_with_blank_page, redo, undo, DocumentHandle, FfiAnnotationKind,
    FfiAnnotationStyle, FfiColor, FfiDashPattern, FfiEditCommand, FfiError, FfiOrientation,
    FfiPageSize, FfiPoint, FfiRect, FfiStroke,
};

const RECT: FfiRect = FfiRect {
    x: 100.0,
    y: 500.0,
    width: 200.0,
    height: 60.0,
};
const COLOR: FfiColor = FfiColor { r: 1, g: 2, b: 3 };

/// A page with a highlight, a shape, an ink stroke and a note, in that order.
fn drawn() -> Arc<DocumentHandle> {
    let handle = create_document_with_blank_page(FfiPageSize::A4, FfiOrientation::Portrait)
        .expect("blank document");
    let (page, rect, color) = (0, RECT, COLOR);
    for command in [
        FfiEditCommand::AddHighlight { page, rect, color },
        FfiEditCommand::AddShape { page, rect, color },
        FfiEditCommand::AddInk {
            page,
            points: vec![FfiPoint { x: 1.0, y: 1.0 }, FfiPoint { x: 9.0, y: 9.0 }],
            color,
        },
        FfiEditCommand::AddTextNote {
            page,
            rect,
            contents: "note".to_string(),
        },
    ] {
        apply_edit(&handle, command).expect("add");
    }
    handle
}

fn styles(handle: &DocumentHandle) -> Vec<Option<FfiAnnotationStyle>> {
    let annotations = handle.annotations();
    annotations.into_iter().map(|a| a.style).collect()
}

fn set(handle: &DocumentHandle, index: usize, style: FfiAnnotationStyle) -> Result<(), FfiError> {
    let annotation_id = handle.annotations()[index].id;
    apply_edit(
        handle,
        FfiEditCommand::SetAnnotationStyle {
            annotation_id,
            style,
        },
    )
}

fn line(opacity_percent: u8, width_pt: u8, dash: FfiDashPattern) -> FfiAnnotationStyle {
    FfiAnnotationStyle {
        opacity_percent,
        stroke: Some(FfiStroke { width_pt, dash }),
    }
}

fn markup(opacity_percent: u8) -> FfiAnnotationStyle {
    FfiAnnotationStyle {
        opacity_percent,
        stroke: None,
    }
}

#[test]
fn a_new_annotation_reports_the_style_it_is_drawn_in() {
    let solid = Some(line(100, 1, FfiDashPattern::Solid));

    assert_eq!(styles(&drawn()), [Some(markup(100)), solid, solid, None]);
}

#[test]
fn a_style_is_set_as_one_undo_step() {
    let handle = drawn();
    let before = styles(&handle);
    for (index, style) in [
        (0, markup(25)),
        (1, line(75, 4, FfiDashPattern::Dashed)),
        (2, line(10, 255, FfiDashPattern::Dotted)),
    ] {
        set(&handle, index, style).expect("set style");
        assert_eq!(styles(&handle)[index], Some(style));

        assert!(undo(&handle));
        assert_eq!(styles(&handle), before);
        assert!(redo(&handle));
        assert_eq!(styles(&handle)[index], Some(style));
        assert!(undo(&handle));
    }
}

#[test]
fn the_style_it_already_has_records_no_step() {
    let handle = drawn();
    set(&handle, 1, line(100, 1, FfiDashPattern::Solid)).expect("same style");

    assert!(undo(&handle));

    assert_eq!(handle.annotations().len(), 3, "undo took back the note");
}

#[test]
fn a_style_the_annotation_cannot_have_is_refused_and_changes_nothing() {
    let handle = drawn();
    let before = styles(&handle);
    for (index, style) in [
        (0, markup(0)),
        (0, markup(101)),
        (0, line(50, 1, FfiDashPattern::Solid)),
        (1, line(50, 0, FfiDashPattern::Solid)),
        (1, markup(50)),
        (3, markup(50)),
    ] {
        assert!(
            matches!(
                set(&handle, index, style),
                Err(FfiError::UnsupportedOperation { .. })
            ),
            "{index}: {style:?}"
        );
    }
    let unknown = FfiEditCommand::SetAnnotationStyle {
        annotation_id: 999,
        style: markup(50),
    };

    assert!(matches!(
        apply_edit(&handle, unknown),
        Err(FfiError::AnnotationNotFound { annotation_id: 999 })
    ));
    assert_eq!(styles(&handle), before);
}

#[test]
fn a_shape_and_an_ink_stroke_are_added_in_a_chosen_style_as_one_step() {
    let handle = drawn();
    let (page, rect, color) = (0, RECT, COLOR);
    let points = vec![FfiPoint { x: 1.0, y: 1.0 }, FfiPoint { x: 9.0, y: 9.0 }];
    let add = |style| {
        [
            FfiEditCommand::AddStyledShape {
                page,
                rect,
                color,
                style,
            },
            FfiEditCommand::AddStyledInk {
                page,
                points: points.clone(),
                color,
                style,
            },
        ]
    };

    let style = line(25, 6, FfiDashPattern::Dotted);
    for command in add(style) {
        apply_edit(&handle, command).expect("add");
        assert_eq!(styles(&handle).last(), Some(&Some(style)));
        assert!(undo(&handle));
        assert_eq!(handle.annotations().len(), 4, "one step");
    }

    for command in add(line(0, 6, FfiDashPattern::Solid)) {
        assert!(apply_edit(&handle, command).is_err());
        assert_eq!(handle.annotations().len(), 4);
    }
}

#[test]
fn a_duplicate_keeps_the_look_and_is_one_step() {
    let handle = drawn();
    let style = line(25, 6, FfiDashPattern::Dotted);
    set(&handle, 1, style).expect("restyle");
    let annotation_id = handle.annotations()[1].id;
    let (dx, dy) = (10.0, -10.0);

    let duplicate = FfiEditCommand::DuplicateAnnotation {
        annotation_id,
        dx,
        dy,
    };
    apply_edit(&handle, duplicate).expect("duplicate");
    let copy = handle.annotations().pop().expect("a copy");
    assert_ne!(copy.id, annotation_id);
    assert_eq!(copy.style, Some(style));
    let moved = FfiRect {
        x: RECT.x + dx,
        y: RECT.y + dy,
        ..RECT
    };
    let expected = FfiAnnotationKind::Shape {
        rect: moved,
        color: COLOR,
    };
    assert_eq!(copy.kind, expected);

    assert!(undo(&handle));
    assert_eq!(handle.annotations().len(), 4, "one step");
}
