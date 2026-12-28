use super::*;
use crate::model::{pdfs, PageEdit};
use pdf_manip::OpenCredentials;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn three_pages() -> DocumentModel {
    open(&pdfs::text_document(&["one", "two", "three"]))
}

fn user_open_of_the_restricted_document() -> DocumentModel {
    DocumentModel::open(
        &pdfs::restricted_document(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .unwrap()
}

fn rect() -> Rect {
    Rect {
        x: 72.0,
        y: 690.0,
        width: 120.0,
        height: 30.0,
    }
}

fn red() -> Color {
    Color { r: 255, g: 0, b: 0 }
}

fn highlight_on(page: u32) -> AnnotationEdit {
    AnnotationEdit::Add {
        page,
        annotation: NewAnnotation::Highlight {
            rect: rect(),
            color: red(),
        },
    }
}

fn free_text_on(page: u32, contents: &str) -> AnnotationEdit {
    AnnotationEdit::Add {
        page,
        annotation: NewAnnotation::FreeText {
            rect: rect(),
            contents: contents.to_string(),
        },
    }
}

fn change(id: u32, change: AnnotationChange) -> AnnotationEdit {
    AnnotationEdit::Change { id, change }
}

fn duplicate(id: u32) -> AnnotationEdit {
    AnnotationEdit::Duplicate {
        id,
        dx: 10.0,
        dy: -10.0,
    }
}

/// Every annotation the saved bytes carry, as `(subtype, rect)`, read back
/// with lopdf — independent of everything this crate does.
fn saved_annotations(bytes: &[u8]) -> Vec<(String, Vec<f64>)> {
    let document = lopdf::Document::load_mem(bytes).expect("saved bytes parse");
    let mut found = Vec::new();
    for page in document.get_pages().into_values() {
        let Ok(annots) = document
            .get_dictionary(page)
            .and_then(|page| page.get(b"Annots"))
            .and_then(|annots| document.dereference(annots))
            .and_then(|(_, annots)| annots.as_array())
        else {
            continue;
        };
        for annot in annots {
            let (_, annot) = document.dereference(annot).expect("annotation");
            let annot = annot.as_dict().expect("a dictionary");
            let subtype = annot.get(b"Subtype").and_then(lopdf::Object::as_name);
            let subtype = String::from_utf8_lossy(subtype.expect("a subtype")).into_owned();
            let rect = annot
                .get(b"Rect")
                .and_then(lopdf::Object::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|v| v.as_float().ok())
                        .map(f64::from)
                        .collect()
                })
                .unwrap_or_default();
            found.push((subtype, rect));
        }
    }
    found
}

fn subtypes(bytes: &[u8]) -> Vec<String> {
    saved_annotations(bytes)
        .into_iter()
        .map(|(subtype, _)| subtype)
        .collect()
}

#[test]
fn every_kind_is_added_as_one_step_with_its_own_shape() {
    let mut model = three_pages();
    let edits = [
        highlight_on(0),
        AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::Underline {
                rect: rect(),
                color: red(),
            },
        },
        AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::Strikeout {
                rect: rect(),
                color: red(),
            },
        },
        AnnotationEdit::Add {
            page: 1,
            annotation: NewAnnotation::Shape {
                rect: rect(),
                color: red(),
            },
        },
        AnnotationEdit::Add {
            page: 1,
            annotation: NewAnnotation::Ink {
                points: vec![(10.0, 10.0), (20.0, 30.0)],
                color: red(),
            },
        },
        AnnotationEdit::Add {
            page: 2,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "Call back".to_string(),
            },
        },
        free_text_on(2, "Hello box"),
        AnnotationEdit::Add {
            page: 2,
            annotation: NewAnnotation::Stamp {
                image: pdfs::PNG_1X1.to_vec(),
                rect: rect(),
            },
        },
    ];
    let count = edits.len();
    for (expected_id, edit) in edits.into_iter().enumerate() {
        let added = model.apply_annotation_edit(edit).expect("adds");
        assert_eq!(added, Some(expected_id as u32));
    }

    let snapshot = model.annotations();
    assert_eq!(snapshot.len(), count);
    let shapes: Vec<_> = snapshot.iter().map(|view| (view.id, view.page)).collect();
    assert_eq!(
        shapes,
        [
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 1),
            (4, 1),
            (5, 2),
            (6, 2),
            (7, 2)
        ]
    );
    assert!(
        matches!(snapshot[0].shape, AnnotationShape::Highlight { rect: r, color } if r == rect() && color == red())
    );
    assert!(matches!(
        snapshot[1].shape,
        AnnotationShape::Underline { .. }
    ));
    assert!(matches!(
        snapshot[2].shape,
        AnnotationShape::Strikeout { .. }
    ));
    assert!(matches!(snapshot[3].shape, AnnotationShape::Shape { .. }));
    assert!(
        matches!(&snapshot[4].shape, AnnotationShape::Ink { points, .. } if points == &[(10.0, 10.0), (20.0, 30.0)])
    );
    assert!(
        matches!(&snapshot[5].shape, AnnotationShape::Note { contents, .. } if contents == "Call back")
    );
    let AnnotationShape::FreeText {
        contents, layout, ..
    } = &snapshot[6].shape
    else {
        panic!("a free-text box: {:?}", snapshot[6]);
    };
    assert_eq!(contents, "Hello box");
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "Hello box");
    assert!(matches!(snapshot[7].shape, AnnotationShape::Stamp { rect: r } if r == rect()));

    // One undo step each.
    for remaining in (0..count).rev() {
        assert!(model.undo());
        assert_eq!(model.annotations().len(), remaining);
    }
    assert!(!model.can_undo());
}

#[test]
fn each_edit_classifies_like_the_command_it_builds() {
    let mut model = three_pages();
    for edit in [
        highlight_on(0),
        change(0, AnnotationChange::Move { dx: 1.0, dy: 1.0 }),
        duplicate(0),
        AnnotationEdit::Remove { id: 0 },
    ] {
        let class = edit.class();
        model.apply_annotation_edit(edit).expect("records");
        let command = model.document.pending_edits.peek_undo().expect("recorded");
        assert_eq!(class, EditClass::of(command), "{command:?}");
    }
}

#[test]
fn a_highlight_is_saved_and_its_undo_takes_it_out_of_the_save() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(1)).unwrap();

    let saved = saved_annotations(&model.save_to_bytes(false).unwrap());
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].0, "Highlight");
    assert_eq!(saved[0].1, [72.0, 690.0, 192.0, 720.0]);

    assert!(model.undo());
    assert!(subtypes(&model.save_to_bytes(false).unwrap()).is_empty());
    assert!(model.redo());
    assert_eq!(
        subtypes(&model.save_to_bytes(false).unwrap()),
        ["Highlight"]
    );
}

#[test]
fn without_the_annotate_permission_every_annotation_edit_is_refused_first() {
    let mut model = user_open_of_the_restricted_document();
    assert!(!model.annotation_editing_allowed());
    for edit in [
        highlight_on(0),
        // The permission is asked before the position.
        highlight_on(9),
        change(0, AnnotationChange::Restyle(red())),
        duplicate(0),
        AnnotationEdit::Remove { id: 0 },
    ] {
        let err = model.apply_annotation_edit(edit).expect_err("refused");
        assert_eq!(err.kind, ErrorKind::EditNotPermitted);
        assert_eq!(err.message, "annotation editing is not permitted");
    }
    assert!(!model.can_undo());
    // Asked before the id is spent: the owner's first annotation is still 0.
    let mut owner = DocumentModel::open(
        &pdfs::restricted_document(),
        &OpenCredentials::UserAndOwner {
            user: pdfs::USER_PASSWORD.into(),
            owner: pdfs::OWNER_PASSWORD.into(),
        },
    )
    .unwrap();
    assert!(owner.annotation_editing_allowed());
    assert_eq!(
        owner.apply_annotation_edit(highlight_on(0)).unwrap(),
        Some(0)
    );
}

#[test]
fn reading_annotations_and_comments_needs_no_permission() {
    let model = user_open_of_the_restricted_document();
    assert!(model.annotations().is_empty());
    assert!(model.comments().is_empty());
}

#[test]
fn a_page_past_the_end_is_refused_and_records_nothing() {
    let mut model = three_pages();
    let err = model.apply_annotation_edit(highlight_on(3)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::PageIndexOutOfBounds);
    assert!(!model.can_undo());
    assert!(model.annotations().is_empty());
}

#[test]
fn moves_resizes_recolours_and_retexts_each_as_one_step() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.apply_annotation_edit(free_text_on(0, "old")).unwrap();
    let blue = Color { r: 0, g: 0, b: 255 };
    let bigger = Rect {
        width: 200.0,
        height: 60.0,
        ..rect()
    };

    model
        .apply_annotation_edit(change(0, AnnotationChange::Move { dx: 5.0, dy: -10.0 }))
        .unwrap();
    model
        .apply_annotation_edit(change(0, AnnotationChange::Restyle(blue)))
        .unwrap();
    model
        .apply_annotation_edit(change(1, AnnotationChange::Resize(bigger)))
        .unwrap();
    model
        .apply_annotation_edit(change(1, AnnotationChange::SetContents("new".into())))
        .unwrap();

    let snapshot = model.annotations();
    let moved = Rect {
        x: 77.0,
        y: 680.0,
        ..rect()
    };
    assert!(
        matches!(snapshot[0].shape, AnnotationShape::Highlight { rect: r, color } if r == moved && color == blue)
    );
    assert!(
        matches!(&snapshot[1].shape, AnnotationShape::FreeText { rect: r, contents, .. } if *r == bigger && contents == "new")
    );

    // Four changes, four steps, back to the two annotations as added.
    for _ in 0..4 {
        assert!(model.undo());
    }
    let snapshot = model.annotations();
    assert!(
        matches!(snapshot[0].shape, AnnotationShape::Highlight { rect: r, color } if r == rect() && color == red())
    );
    assert!(
        matches!(&snapshot[1].shape, AnnotationShape::FreeText { rect: r, contents, .. } if *r == rect() && contents == "old")
    );
}

#[test]
fn a_retext_to_the_same_text_records_nothing() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(free_text_on(0, "same"))
        .unwrap();

    let answer = model
        .apply_annotation_edit(change(0, AnnotationChange::SetContents("same".into())))
        .expect("the core's no-op is no error");

    assert_eq!(answer, None);
    assert!(model.undo(), "the add is the only step");
    assert!(!model.can_undo());
}

#[test]
fn a_removal_is_one_step_and_its_undo_brings_the_same_id_back() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(2)).unwrap();
    assert_eq!(
        model
            .apply_annotation_edit(AnnotationEdit::Remove { id: 0 })
            .unwrap(),
        None
    );
    assert!(model.annotations().is_empty());

    assert!(model.undo());
    let snapshot = model.annotations();
    assert_eq!((snapshot[0].id, snapshot[0].page), (0, 2));
    // The cursor never reuses a spent id, not even after an undo.
    assert_eq!(
        model.apply_annotation_edit(highlight_on(0)).unwrap(),
        Some(1)
    );
}

/// The model's own annotations are compared, not the snapshot, which leaves
/// out a stamp's image and a comment's author.
#[test]
fn a_duplicate_is_one_step_and_differs_only_in_its_id_and_place() {
    let mut png = Vec::new();
    image::RgbImage::new(2, 1)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let stroke = StrokeChange {
        width_pt: Some(4.0),
        opacity_percent: Some(50.0),
        dash: Some("dashed".into()),
    };
    let originals = [
        highlight_on(1),
        AnnotationEdit::AddStroked {
            page: 1,
            annotation: NewAnnotation::Ink {
                points: vec![(100.0, 100.0), (120.0, 130.0), (140.0, 90.0)],
                color: red(),
            },
            stroke,
        },
        AnnotationEdit::Add {
            page: 1,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "Call back".into(),
            },
        },
        free_text_on(1, "Two\nlines"),
        AnnotationEdit::Add {
            page: 1,
            annotation: NewAnnotation::Stamp {
                image: png,
                rect: rect(),
            },
        },
    ];
    for original in originals {
        let mut model = three_pages();
        model.apply_annotation_edit(original).unwrap();
        // An author, where the kind has one, is copied too.
        let mut before = model.document.annotations.get(core_id(0)).unwrap().clone();
        if let AnnotationKind::TextNote { meta, .. } = &mut before.kind {
            meta.author = Some("Ada".into());
            let after = before.clone();
            let command = pdf_annotate::replace_annotation(&model.document.annotations, after)
                .unwrap()
                .unwrap();
            model.record(command).unwrap();
        }

        let added = model.apply_annotation_edit(duplicate(0)).unwrap();

        assert_eq!(added, Some(1));
        assert_eq!(model.document.annotations.get(core_id(0)), Some(&before));
        let mut expected = before.clone();
        expected.id = core_id(1);
        pdf_annotate::move_annotation(&mut expected, 10.0, -10.0).unwrap();
        assert_eq!(model.document.annotations.get(core_id(1)), Some(&expected));

        assert!(model.undo());
        assert_eq!(model.annotations().len(), 1, "one step, only the copy");
        assert_eq!(model.document.annotations.get(core_id(0)), Some(&before));
        assert!(model.redo());
        assert_eq!(model.annotations()[1].id, 1);
    }
}

#[test]
fn a_locked_comment_is_not_duplicated() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "note".into(),
            },
        })
        .unwrap();
    let locked = pdf_annotate::set_comment_locked(&model.document.annotations, core_id(0), true)
        .unwrap()
        .expect("a change");
    model.record(locked).unwrap();

    let refused = model.apply_annotation_edit(duplicate(0)).unwrap_err();
    let removal = model
        .apply_annotation_edit(AnnotationEdit::Remove { id: 0 })
        .unwrap_err();

    assert_eq!(refused, removal, "refused as a removal is");
    assert_eq!(model.annotations().len(), 1);
}

#[test]
fn an_id_the_session_does_not_hold_is_annotation_not_found() {
    let mut model = three_pages();
    for edit in [
        AnnotationEdit::Remove { id: 4 },
        change(4, AnnotationChange::Move { dx: 1.0, dy: 1.0 }),
        duplicate(4),
    ] {
        let err = model.apply_annotation_edit(edit).unwrap_err();
        assert_eq!(err.kind, ErrorKind::AnnotationNotFound);
        assert_eq!(err.message, "no annotation with id 4");
    }
}

#[test]
fn what_the_core_will_not_build_is_refused_by_kind() {
    let mut model = three_pages();
    let gap = model
        .apply_annotation_edit(free_text_on(0, "日本"))
        .unwrap_err();
    assert_eq!(gap.kind, ErrorKind::EncodingGap);
    assert!(gap.message.contains('日'), "{}", gap.message);

    let image = model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::Stamp {
                image: b"not an image".to_vec(),
                rect: rect(),
            },
        })
        .unwrap_err();
    assert_eq!(image.kind, ErrorKind::InvalidImage);

    model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "note".into(),
            },
        })
        .unwrap();
    let note_id = model.annotations()[0].id;
    let restyle = model
        .apply_annotation_edit(change(note_id, AnnotationChange::Restyle(red())))
        .unwrap_err();
    assert_eq!(restyle.kind, ErrorKind::UnsupportedOperation);
    assert!(model.undo());
    assert!(!model.can_undo(), "only the note was recorded");
}

#[test]
fn annotation_edits_leave_the_preview_fresh_and_a_mixed_history_stales_it_only_where_it_must() {
    let mut model = three_pages();
    model
        .apply_edit(PageEdit::Move {
            from: 0,
            count: 1,
            to: 2,
        })
        .unwrap();
    model.mark_preview_fresh();

    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model
        .apply_annotation_edit(change(0, AnnotationChange::Move { dx: 1.0, dy: 0.0 }))
        .unwrap();
    assert!(
        !model.preview_stale(),
        "an annotation is drawn by the shell"
    );

    assert!(model.undo());
    assert!(model.undo());
    assert!(!model.preview_stale(), "undoing annotation steps");
    assert!(model.redo());
    assert!(!model.preview_stale(), "redoing one");

    assert!(model.undo());
    assert!(model.undo(), "the page move");
    assert!(model.preview_stale(), "the page move is in the preview");
}

#[test]
fn an_annotation_step_over_an_unshown_page_step_taken_back_is_fresh() {
    let mut model = three_pages();
    model
        .apply_edit(PageEdit::Remove { index: 0, count: 1 })
        .unwrap();
    // The refresh failed and the shell took the page step back.
    assert!(model.undo());
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    assert!(!model.preview_stale(), "only the annotation is new");
}

#[test]
fn the_snapshot_follows_the_page_an_annotation_is_on() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(0)).unwrap();

    model
        .apply_edit(PageEdit::Move {
            from: 0,
            count: 1,
            to: 2,
        })
        .unwrap();
    assert_eq!(model.annotations()[0].page, 2);

    assert!(model.undo());
    assert_eq!(model.annotations()[0].page, 0);

    // Removing its page takes the annotation with it, and undo brings both back.
    model
        .apply_edit(PageEdit::Remove { index: 0, count: 1 })
        .unwrap();
    assert!(model.annotations().is_empty());
    assert!(model.undo());
    assert_eq!(model.annotations()[0].page, 0);
}

#[test]
fn comments_list_the_files_own_notes_then_the_sessions() {
    let mut model = open(&pdfs::commented_document(&["one", "two"]));
    model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 0,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "Mine".to_string(),
            },
        })
        .unwrap();

    let comments = model.comments();
    let summary: Vec<_> = comments
        .iter()
        .map(|comment| {
            (
                comment.page,
                comment.contents.as_str(),
                comment.author.as_deref(),
                comment.annotation,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                0,
                pdfs::FILE_NOTE,
                Some(pdfs::FILE_NOTE_AUTHOR),
                Some(AnnotationId(0))
            ),
            (0, "Mine", None, Some(AnnotationId(1))),
        ]
    );
    // The file's note keeps where the file put it.
    assert_eq!(
        comments[0].rect,
        Rect {
            x: 40.0,
            y: 600.0,
            width: 20.0,
            height: 20.0,
        }
    );

    // It follows its page.
    model
        .apply_edit(PageEdit::Move {
            from: 0,
            count: 1,
            to: 1,
        })
        .unwrap();
    assert!(model.comments().iter().all(|comment| comment.page == 1));
}

#[test]
fn comment_threads_carry_replies_and_review_states_and_the_sessions_notes() {
    let mut model = open(&pdfs::reviewed_document(&["one", "two"]));
    model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 1,
            annotation: NewAnnotation::TextNote {
                rect: rect(),
                contents: "Mine".to_string(),
            },
        })
        .unwrap();

    let threads = model.comment_threads();
    let summary: Vec<_> = threads
        .iter()
        .map(|entry| {
            let thread = &entry.thread;
            let listed: Vec<_> = entry
                .listed
                .iter()
                .map(|row| row.contents.as_str())
                .collect();
            let replies: Vec<_> = thread
                .replies
                .iter()
                .map(|reply| reply.contents.as_str())
                .collect();
            let resolved = thread
                .state
                .as_ref()
                .is_some_and(|state| state.status.is_resolved());
            let root = &thread.root;
            (root.page, root.contents.as_str(), replies, resolved, listed)
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                0,
                "Check the totals",
                vec!["Fixed"],
                true,
                vec!["Check the totals", "Fixed", "Completed set by Ben"]
            ),
            (1, "Mine", vec![], false, vec!["Mine"]),
        ]
    );
}

#[test]
fn a_free_text_layout_is_the_one_the_snapshot_carries() {
    let layout =
        free_text_layout("Hello box", 120.0, 30.0, &BoxStyleChange::default()).expect("lays out");
    let mut model = three_pages();
    model
        .apply_annotation_edit(free_text_on(0, "Hello box"))
        .unwrap();
    let AnnotationShape::FreeText { layout: stored, .. } = &model.annotations()[0].shape else {
        unreachable!()
    };
    assert_eq!(&layout, stored);

    assert!(
        free_text_layout("", 120.0, 30.0, &BoxStyleChange::default()).is_ok(),
        "an empty dialog"
    );
    assert_eq!(
        free_text_layout("日", 120.0, 30.0, &BoxStyleChange::default())
            .unwrap_err()
            .kind,
        ErrorKind::EncodingGap
    );
}

#[test]
fn a_placed_stamp_keeps_its_proportions_with_its_top_left_at_the_anchor() {
    let placed = stamp_placement(pdfs::PNG_1X1, (100.0, 500.0)).expect("a PNG");
    assert_eq!(
        placed,
        Rect {
            x: 100.0,
            y: 500.0 - pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
            width: pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
            height: pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
        }
    );
    assert_eq!(
        stamp_placement(b"nope", (0.0, 0.0)).unwrap_err().kind,
        ErrorKind::InvalidImage
    );
}

fn styled(width_pt: f64, opacity_percent: f64, dash: &str) -> StrokeChange {
    StrokeChange {
        width_pt: Some(width_pt),
        opacity_percent: Some(opacity_percent),
        dash: Some(dash.to_string()),
    }
}

fn shape_with(stroke: StrokeChange) -> AnnotationEdit {
    AnnotationEdit::AddStroked {
        page: 0,
        annotation: NewAnnotation::Shape {
            rect: rect(),
            color: red(),
        },
        stroke,
    }
}

fn ink_with(stroke: StrokeChange) -> AnnotationEdit {
    AnnotationEdit::AddStroked {
        page: 0,
        annotation: NewAnnotation::Ink {
            points: vec![(10.0, 10.0), (20.0, 30.0)],
            color: red(),
        },
        stroke,
    }
}

/// The stroke of every shape and ink in the snapshot, as plain values.
fn strokes(model: &DocumentModel) -> Vec<(u8, u8, &'static str)> {
    model
        .annotations()
        .iter()
        .filter_map(|view| match &view.shape {
            AnnotationShape::Shape { stroke, .. } | AnnotationShape::Ink { stroke, .. } => Some((
                stroke.width_pt.get(),
                stroke.opacity.percent(),
                stroke.dash_name(),
            )),
            _ => None,
        })
        .collect()
}

/// `/CA`, `/BS /W` and `/BS /D` of the only `subtype` in the saved bytes.
fn saved_stroke(bytes: &[u8], subtype: &[u8]) -> (Option<f32>, Option<i64>, Option<Vec<i64>>) {
    let document = lopdf::Document::load_mem(bytes).expect("saved bytes parse");
    let dict = document
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find(|dict| {
            dict.get(b"Subtype")
                .and_then(lopdf::Object::as_name)
                .is_ok_and(|name| name == subtype)
        })
        .expect("the annotation");
    let border = dict.get(b"BS").and_then(lopdf::Object::as_dict).ok();
    (
        dict.get(b"CA").and_then(lopdf::Object::as_float).ok(),
        border.and_then(|b| b.get(b"W").and_then(lopdf::Object::as_i64).ok()),
        border.and_then(|b| {
            let lengths = b.get(b"D").and_then(lopdf::Object::as_array).ok()?;
            Some(lengths.iter().filter_map(|v| v.as_i64().ok()).collect())
        }),
    )
}

#[test]
fn a_shape_and_ink_are_added_with_the_stroke_asked_for_as_one_step_and_saved_with_it() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(shape_with(styled(4.0, 50.0, "dashed")))
        .unwrap();
    model
        .apply_annotation_edit(ink_with(styled(2.0, 25.0, "dotted")))
        .unwrap();
    assert_eq!(strokes(&model), [(4, 50, "dashed"), (2, 25, "dotted")]);

    let saved = model.save_to_bytes(false).unwrap();
    assert_eq!(
        saved_stroke(&saved, b"Square"),
        (Some(0.5), Some(4), Some(vec![12, 12]))
    );
    assert_eq!(
        saved_stroke(&saved, b"Ink"),
        (Some(0.25), Some(2), Some(vec![2, 4]))
    );
    assert!(model.undo());
    assert!(model.undo());
    assert!(!model.can_undo());
}

#[test]
fn what_an_added_stroke_leaves_out_is_the_cores_default() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(shape_with(StrokeChange::default()))
        .unwrap();
    model
        .apply_annotation_edit(ink_with(StrokeChange {
            width_pt: Some(3.0),
            ..Default::default()
        }))
        .unwrap();
    assert_eq!(strokes(&model), [(1, 100, "solid"), (3, 100, "solid")]);
}

#[test]
fn a_restroke_changes_only_what_it_names_as_one_step_and_nothing_records_nothing() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(shape_with(styled(4.0, 50.0, "dashed")))
        .unwrap();
    let restroke = |stroke| AnnotationEdit::Restroke { id: 0, stroke };
    let wider = StrokeChange {
        width_pt: Some(12.0),
        ..Default::default()
    };
    model
        .apply_annotation_edit(restroke(wider.clone()))
        .unwrap();
    assert_eq!(strokes(&model), [(12, 50, "dashed")]);
    model.apply_annotation_edit(restroke(wider)).unwrap();
    model
        .apply_annotation_edit(restroke(StrokeChange::default()))
        .unwrap();

    assert!(model.undo(), "the one restroke");
    assert_eq!(strokes(&model), [(4, 50, "dashed")]);
    assert!(model.undo(), "the shape");
    assert!(!model.can_undo());
}

#[test]
fn a_stroke_no_line_can_have_is_refused_and_records_nothing() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(shape_with(StrokeChange::default()))
        .unwrap();
    for stroke in [
        styled(f64::NAN, 100.0, "solid"),
        styled(0.0, 100.0, "solid"),
        styled(-1.0, 100.0, "solid"),
        styled(1.5, 100.0, "solid"),
        styled(256.0, 100.0, "solid"),
        styled(f64::INFINITY, 100.0, "solid"),
        styled(1.0, f64::NAN, "solid"),
        styled(1.0, 0.0, "solid"),
        styled(1.0, 101.0, "solid"),
        styled(1.0, 49.5, "solid"),
        styled(1.0, 100.0, "wavy"),
    ] {
        for edit in [
            shape_with(stroke.clone()),
            ink_with(stroke.clone()),
            AnnotationEdit::Restroke {
                id: 0,
                stroke: stroke.clone(),
            },
        ] {
            let err = model.apply_annotation_edit(edit).unwrap_err();
            assert_eq!(err.kind, ErrorKind::UnsupportedOperation, "{stroke:?}");
        }
    }
    assert_eq!(strokes(&model), [(1, 100, "solid")]);
    assert!(model.undo());
    assert!(!model.can_undo());
}

#[test]
fn only_a_shape_or_ink_the_session_holds_takes_a_stroke() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    let restroke = |id| AnnotationEdit::Restroke {
        id,
        stroke: styled(2.0, 50.0, "solid"),
    };
    let kind = model.apply_annotation_edit(restroke(0)).unwrap_err().kind;
    assert_eq!(kind, ErrorKind::UnsupportedOperation);
    let kind = model.apply_annotation_edit(restroke(9)).unwrap_err().kind;
    assert_eq!(kind, ErrorKind::AnnotationNotFound);

    // The permission is asked first, whatever else is wrong.
    let mut restricted = user_open_of_the_restricted_document();
    for edit in [restroke(9), shape_with(styled(0.0, 0.0, ""))] {
        let kind = restricted.apply_annotation_edit(edit).unwrap_err().kind;
        assert_eq!(kind, ErrorKind::EditNotPermitted);
    }
}

fn looks(font: &str, size_pt: f64, color: Color) -> BoxStyleChange {
    BoxStyleChange {
        font: Some(font.to_string()),
        size_pt: Some(size_pt),
        color: Some(color),
    }
}

fn sized(size_pt: f64) -> BoxStyleChange {
    BoxStyleChange {
        size_pt: Some(size_pt),
        ..Default::default()
    }
}

fn text_box(contents: &str, style: BoxStyleChange) -> AnnotationEdit {
    AnnotationEdit::AddFreeText {
        page: 0,
        rect: rect(),
        contents: contents.to_string(),
        style,
    }
}

fn restyle(style: BoxStyleChange) -> AnnotationEdit {
    AnnotationEdit::RestyleText { id: 0, style }
}

/// The box, the style (font, size, colour) and the lines of the first annotation.
fn first_box(model: &DocumentModel) -> (Rect, (&'static str, f64, Color), FreeTextLayout) {
    match &model.annotations()[0].shape {
        AnnotationShape::FreeText {
            rect,
            style,
            layout,
            ..
        } => (
            *rect,
            (font_name(style.font), style.size_pt, style.color),
            layout.clone(),
        ),
        other => panic!("not a text box: {other:?}"),
    }
}

#[test]
fn a_text_box_is_added_in_the_style_asked_for_as_one_step_and_saved_with_it() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(text_box(
            "Hello box and more",
            looks("courier", 14.5, red()),
        ))
        .unwrap();

    let (placed, style, layout) = first_box(&model);
    assert_eq!((placed, style), (rect(), ("courier", 14.5, red())));
    let asked = free_text_layout(
        "Hello box and more",
        rect().width,
        rect().height,
        &looks("courier", 14.5, red()),
    );
    assert_eq!(
        asked.unwrap(),
        layout,
        "what a preview shows is what it has"
    );

    let saved = model.save_to_bytes(false).unwrap();
    let document = lopdf::Document::load_mem(&saved).unwrap();
    let appearance = document
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find_map(|dict| dict.get(b"DA").ok()?.as_str().ok())
        .map(|da| String::from_utf8_lossy(da).into_owned())
        .expect("a /DA");
    assert!(appearance.contains("/Cour 14.5 Tf"), "{appearance}");
    assert!(model.undo());
    assert!(!model.can_undo());
}

#[test]
fn a_text_box_left_without_a_style_has_the_cores_default() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(text_box("Hello", BoxStyleChange::default()))
        .unwrap();
    let default = pdf_annotate::default_free_text_style();
    assert_eq!(
        first_box(&model).1,
        (font_name(default.font), default.size_pt, default.color)
    );
}

#[test]
fn a_restyle_changes_only_what_it_names_and_what_it_has_records_nothing() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(text_box("Hello", looks("timesRoman", 10.0, red())))
        .unwrap();
    model.apply_annotation_edit(restyle(sized(11.0))).unwrap();
    model.apply_annotation_edit(restyle(sized(11.0))).unwrap();
    model
        .apply_annotation_edit(restyle(BoxStyleChange::default()))
        .unwrap();
    assert_eq!(first_box(&model).1, ("timesRoman", 11.0, red()));

    assert!(model.undo(), "the one restyle");
    assert_eq!(first_box(&model).1, ("timesRoman", 10.0, red()));
    assert!(model.undo(), "the box");
    assert!(!model.can_undo());
}

/// The growth is the core's (`restyle_free_text`); here, that it is given the
/// page under the box and goes in and out with the size.
#[test]
fn a_box_grows_down_with_its_text_in_the_same_step_and_no_further_than_the_page() {
    let mut model = three_pages();
    let contents = "words and more words to fill the box";
    model
        .apply_annotation_edit(text_box(contents, BoxStyleChange::default()))
        .unwrap();
    model.apply_annotation_edit(restyle(sized(30.0))).unwrap();
    let (grown, _, layout) = first_box(&model);
    assert!(grown.height > rect().height);
    assert!((grown.y + grown.height - (rect().y + rect().height)).abs() < 1e-6);
    assert!(!layout.overflow);
    assert!(model.undo());
    assert_eq!(first_box(&model).0, rect());

    let to_the_foot = AnnotationChange::Move {
        dx: 0.0,
        dy: 5.0 - rect().y,
    };
    model.apply_annotation_edit(change(0, to_the_foot)).unwrap();
    let before = first_box(&model);
    let refused = model.apply_annotation_edit(restyle(sized(30.0)));
    assert_eq!(refused.unwrap_err().kind, ErrorKind::TextBoxNoRoom);
    assert_eq!(first_box(&model), before);
}

#[test]
fn a_style_no_text_box_can_have_is_refused_and_records_nothing() {
    let mut model = three_pages();
    let font = |name: &str| BoxStyleChange {
        font: Some(name.to_string()),
        ..Default::default()
    };
    let bad = [
        sized(3.9),
        sized(400.1),
        sized(f64::NAN),
        sized(f64::INFINITY),
        font("Comic Sans"),
        font(""),
    ];
    for style in &bad {
        let refused = model.apply_annotation_edit(text_box("Hello", style.clone()));
        assert_eq!(refused.unwrap_err().kind, ErrorKind::UnsupportedOperation);
        let refused = free_text_layout("Hello", 100.0, 40.0, style);
        assert_eq!(refused.unwrap_err().kind, ErrorKind::UnsupportedOperation);
    }
    assert!(!model.can_undo());
    model
        .apply_annotation_edit(text_box("Hello", sized(4.0)))
        .unwrap();
    for style in bad {
        let refused = model.apply_annotation_edit(restyle(style));
        assert_eq!(refused.unwrap_err().kind, ErrorKind::UnsupportedOperation);
    }
}

#[test]
fn only_a_text_box_the_session_holds_takes_a_style_and_only_when_allowed() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    let refused = model.apply_annotation_edit(restyle(sized(14.0)));
    assert_eq!(refused.unwrap_err().kind, ErrorKind::UnsupportedOperation);
    let missing = AnnotationEdit::RestyleText {
        id: 9,
        style: sized(14.0),
    };
    let refused = model.apply_annotation_edit(missing);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::AnnotationNotFound);

    let mut restricted = user_open_of_the_restricted_document();
    for edit in [
        restyle(sized(14.0)),
        text_box("Hello", BoxStyleChange::default()),
    ] {
        let refused = restricted.apply_annotation_edit(edit);
        assert_eq!(refused.unwrap_err().kind, ErrorKind::EditNotPermitted);
    }
}

/// The bytes of a one-page document whose page is drawn from `drawn` (its
/// `/CropBox`, inside a larger `/MediaBox`) and turned by `rotation`.
fn page_drawn_from(drawn: [i64; 4], rotation: i64) -> Vec<u8> {
    let mut document = lopdf::Document::load_mem(&pdfs::rotated_document(rotation)).unwrap();
    let page = document.page_iter().next().unwrap();
    let page = document.get_dictionary_mut(page).unwrap();
    let [left, bottom, right, top] = drawn;
    let media = [left - 50, bottom - 50, right + 50, top + 50];
    let array = |sides: [i64; 4]| lopdf::Object::Array(sides.map(Into::into).to_vec());
    page.set("MediaBox", array(media));
    page.set("CropBox", array(drawn));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    bytes
}

/// The room under a box ends at the page's own lower edge, wherever its box
/// begins and however it is turned (the text of a box stacks towards smaller
/// y at every turn).
#[test]
fn a_box_grows_to_the_lower_edge_of_a_page_that_does_not_begin_at_zero() {
    for (bottom, rotation) in [
        (300, 0),
        (300, 90),
        (300, 180),
        (300, 270),
        (-400, 0),
        (-400, 90),
    ] {
        let edge = bottom as f64;
        let height = 30.0;
        for (room, fits) in [(120.0, true), (10.0, false)] {
            let mut model = open(&page_drawn_from([100, bottom, 500, bottom + 600], rotation));
            let placed = Rect {
                x: 150.0,
                y: edge + room,
                width: 120.0,
                height,
            };
            model
                .apply_annotation_edit(AnnotationEdit::AddFreeText {
                    page: 0,
                    rect: placed,
                    contents: "words and more words".to_string(),
                    style: sized(12.0),
                })
                .unwrap();
            let outcome = model.apply_annotation_edit(restyle(sized(30.0)));
            let after = first_box(&model).0;
            let at = format!("from {bottom}, turned {rotation}, {room} pt under it");
            if fits {
                outcome.expect(&at);
                assert!(after.height > height && after.y >= edge, "{at}: {after:?}");
                assert!((after.y + after.height - placed.y - height).abs() < 1e-6);
            } else {
                let refused = outcome.expect_err(&at);
                assert_eq!(refused.kind, ErrorKind::TextBoxNoRoom, "{at}");
                assert_eq!(after, placed);
            }
        }
    }
}

/// A new box is held to what a placed one is: the letters have to fit across
/// it and the text on the page under its top. Text that only runs past the
/// box as it was drawn is added, as typing into a placed one allows.
#[test]
fn a_new_box_whose_text_cannot_fit_the_page_is_refused_as_a_placed_one_is() {
    let add = |rect: Rect, contents: &str, size_pt: f64| {
        let mut model = three_pages();
        let outcome = model.apply_annotation_edit(AnnotationEdit::AddFreeText {
            page: 0,
            rect,
            contents: contents.to_string(),
            style: sized(size_pt),
        });
        assert_eq!(model.can_undo(), outcome.is_ok());
        outcome.map_err(|error| error.kind)
    };
    let low = Rect { y: 20.0, ..rect() };
    let words = "words and more words to fill the box";
    assert_eq!(
        add(rect(), "Hello", 400.0),
        Err(ErrorKind::TextBoxTooNarrow)
    );
    assert_eq!(add(low, words, 30.0), Err(ErrorKind::TextBoxNoRoom));
    assert_eq!(add(rect(), words, 30.0), Ok(Some(0)), "clipped, with room");
    assert_eq!(add(low, "Hello", 12.0), Ok(Some(0)));
    // Traced as narrow as a shell lets it, less what its geometry rounds.
    let narrow = Rect {
        width: 28.0 - 1e-5,
        ..rect()
    };
    assert_eq!(add(narrow, "Hi", 24.0), Ok(Some(0)));
}

#[test]
fn a_letter_wider_than_the_box_is_told_apart_from_a_page_with_no_room() {
    let mut model = three_pages();
    model
        .apply_annotation_edit(text_box("Hello", sized(12.0)))
        .unwrap();
    let refused = model.apply_annotation_edit(restyle(sized(200.0)));
    assert_eq!(refused.unwrap_err().kind, ErrorKind::TextBoxTooNarrow);
}
