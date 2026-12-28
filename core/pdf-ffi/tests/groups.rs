//! Groups of page items through the FFI: kept on their items through every
//! edit, undo and redo, the checkpoints that number the items anew, and a
//! save.

use std::sync::Arc;

use lopdf::{dictionary, Document, Object, Stream};
use pdf_ffi::{
    apply_edit, carry_tracked_items, group_content_selection, move_content_selection,
    open_from_bytes, read_page_groups, redo, reopen_signed_document, restack_content_selection,
    save_to_bytes, transform_content_selection, undo, ungroup_content_selection, DocumentHandle,
    FfiContentGroup, FfiContentSelection, FfiContentTextRun, FfiContentTransform, FfiEditCommand,
    FfiError, FfiRestack, FfiRestackOutcome, FfiSaveIntent, FfiSignatureAcknowledgement,
    FfiTransformOutcome,
};

/// Three lines, none near another, and two overlapping shapes beside them.
fn page() -> Arc<DocumentHandle> {
    open_page(
        "BT /F1 24 Tf 100 700 Td (Alpha) Tj ET \
                   BT /F1 24 Tf 100 500 Td (Beta) Tj ET \
                   BT /F1 24 Tf 100 300 Td (Gamma) Tj ET \
                   400 100 60 20 re f 440 90 20 60 re f",
    )
}

fn open_page(content: &str) -> Arc<DocumentHandle> {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture serialization");
    open_from_bytes(bytes, None).expect("open")
}

fn line(handle: &DocumentHandle, text: &str) -> FfiContentTextRun {
    let runs = handle.read_page_content(0).expect("read").text_runs;
    let found = runs.into_iter().find(|run| run.text == text);
    found.unwrap_or_else(|| panic!("the page shows {text}"))
}

fn lines(handle: &DocumentHandle, texts: &[&str]) -> FfiContentSelection {
    FfiContentSelection {
        runs: texts.iter().map(|text| line(handle, text)).collect(),
        ..Default::default()
    }
}

/// The shape at `index`, in the order they are painted.
fn shape(handle: &DocumentHandle, index: usize) -> FfiContentSelection {
    FfiContentSelection {
        paths: vec![handle.read_page_paths(0).expect("paths").remove(index)],
        ..Default::default()
    }
}

/// Each group as the texts and the shapes' left edges it holds, sorted.
fn groups(handle: &DocumentHandle) -> Vec<Vec<String>> {
    let runs = handle.read_page_content(0).expect("read").text_runs;
    let paths = handle.read_page_paths(0).expect("paths");
    let groups = read_page_groups(handle, 0).expect("groups");
    let mut named: Vec<Vec<String>> = groups
        .into_iter()
        .map(|group| {
            assert!(group.images.is_empty());
            let texts = runs.iter().filter(|run| group.runs.contains(&run.id));
            let shapes = paths.iter().filter(|path| group.paths.contains(&path.id));
            let texts = texts.map(|run| run.text.clone());
            let mut names: Vec<String> = texts
                .chain(shapes.map(|path| format!("{:.0}", path.bbox.x)))
                .collect();
            assert_eq!(names.len(), group.runs.len() + group.paths.len());
            names.sort();
            names
        })
        .collect();
    named.sort();
    named
}

fn insert(handle: &DocumentHandle, text: &str) {
    let mut item = line(handle, "Gamma");
    item.id = 0;
    item.resource_font_name = "InsertedFont".to_string();
    item.bbox.y = 60.0;
    item.text = text.to_string();
    apply_edit(handle, FfiEditCommand::InsertTextRun { item }).expect("insert");
}

fn retype(handle: &DocumentHandle, from: &str, to: &str) {
    let command = FfiEditCommand::ReplaceTextRunContent {
        item: line(handle, from),
        after: to.to_string(),
    };
    apply_edit(handle, command).expect("retype");
}

fn saved(handle: &DocumentHandle) -> Vec<u8> {
    let acknowledgement = FfiSignatureAcknowledgement::Unacknowledged;
    save_to_bytes(handle, FfiSaveIntent::Default, acknowledgement).expect("save")
}

#[test]
fn a_group_is_no_edit_and_takes_in_the_groups_it_touches() {
    let handle = page();
    let before = saved(&handle);
    assert!(groups(&handle).is_empty());

    group_content_selection(&handle, lines(&handle, &["Alpha", "Beta"])).expect("group");
    assert_eq!(groups(&handle), [["Alpha", "Beta"]]);
    let mut more = shape(&handle, 0);
    more.runs = vec![line(&handle, "Beta")];
    group_content_selection(&handle, more).expect("group");
    assert_eq!(groups(&handle), [["400", "Alpha", "Beta"]]);

    assert!(!handle.can_undo());
    assert_eq!(saved(&handle), before);

    ungroup_content_selection(&handle, lines(&handle, &["Alpha"])).expect("ungroup");
    assert!(groups(&handle).is_empty());
    ungroup_content_selection(&handle, lines(&handle, &["Alpha"])).expect("nothing to do");
}

#[test]
fn one_item_none_or_a_stale_one_is_refused() {
    let handle = page();
    let group = |selection| group_content_selection(&handle, selection).is_err();
    assert!(group(FfiContentSelection::default()));
    assert!(group(lines(&handle, &["Alpha"])));
    let stale = lines(&handle, &["Alpha", "Beta"]);
    move_content_selection(&handle, stale.clone(), 0.0, 50.0).expect("move");
    assert!(group(stale));
    assert!(groups(&handle).is_empty());
}

/// Alpha, a shape, a line just added and one just retyped, in one group: the
/// next change of the retyped one is written into a new base.
fn grouped_with_unsaved_edits() -> Arc<DocumentHandle> {
    let handle = page();
    insert(&handle, "New");
    retype(&handle, "Gamma", "Gamut");
    let mut selection = lines(&handle, &["Alpha", "Gamut", "New"]);
    selection.paths = shape(&handle, 1).paths;
    group_content_selection(&handle, selection).expect("group");
    assert_eq!(handle.content_base_generation(), 0);
    handle
}

fn move_line(handle: &DocumentHandle, text: &str) {
    let item = line(handle, text);
    let mut to = item.bbox;
    to.y += 20.0;
    apply_edit(handle, FfiEditCommand::MoveTextRun { item, to }).expect("move");
}

#[test]
fn a_group_is_followed_into_a_new_base_and_back() {
    let handle = grouped_with_unsaved_edits();
    let pending = line(&handle, "New").id;
    move_line(&handle, "Gamut");
    assert_eq!(handle.content_base_generation(), 1);
    assert_ne!(line(&handle, "New").id, pending, "it is numbered anew");
    let whole = ["440", "Alpha", "Gamut", "New"];
    assert_eq!(groups(&handle), [whole]);

    assert!(undo(&handle), "the move");
    assert_eq!(groups(&handle), [whole]);
    assert!(undo(&handle), "the retype, across the new base");
    assert_eq!(line(&handle, "New").id, pending);
    assert_eq!(groups(&handle), [["440", "Alpha", "Gamma", "New"]]);
    assert!(undo(&handle), "the insertion");
    assert_eq!(groups(&handle), [["440", "Alpha", "Gamma"]]);
    for _ in 0..3 {
        assert!(redo(&handle));
    }
    assert_eq!(groups(&handle), [whole]);

    for _ in 0..3 {
        assert!(undo(&handle));
    }
    insert(&handle, "Other");
    assert_eq!(line(&handle, "Other").id, pending);
    let without = [["440", "Alpha", "Gamma"]];
    assert_eq!(groups(&handle), without, "it has the id and is no member");
}

#[test]
fn a_new_order_and_a_move_after_it_keep_the_group() {
    let handle = page();
    let mut selection = shape(&handle, 0);
    selection.runs = vec![line(&handle, "Alpha")];
    group_content_selection(&handle, selection).expect("group");
    let done = restack_content_selection(&handle, shape(&handle, 0), FfiRestack::ToFront);
    assert!(matches!(done, Ok(FfiRestackOutcome::Done { .. })));
    assert_eq!(groups(&handle), [["400", "Alpha"]]);
    let paths = handle.read_page_paths(0).expect("paths");
    let mut moved = FfiContentSelection {
        paths: paths.into_iter().filter(|it| it.bbox.x < 430.0).collect(),
        ..Default::default()
    };
    moved.runs = vec![line(&handle, "Alpha")];
    move_content_selection(&handle, moved, 5.0, 0.0).expect("move");
    assert_eq!(groups(&handle), [["405", "Alpha"]]);
}

/// An image inside the content stream, replaced and not saved, is written
/// into a new base before it is turned.
#[test]
fn a_turn_into_a_new_base_keeps_the_group() {
    let inline = "BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI";
    let handle = open_page(&format!(
        "q 50 0 0 50 100 500 cm {inline} Q q 40 0 0 20 300 300 cm {inline} Q \
         400 100 60 20 re f"
    ));
    let images = || handle.read_page_content(0).expect("read").images;
    let remove = FfiEditCommand::RemoveImage {
        item: images().remove(0),
        source: None,
    };
    apply_edit(&handle, remove).expect("remove");
    let replace = FfiEditCommand::ReplaceImageSource {
        item: images().remove(0),
        after: gen_fixtures::content_edit::replacement_image_png_bytes(),
    };
    apply_edit(&handle, replace).expect("replace");
    let picture = |handle: &DocumentHandle| FfiContentSelection {
        images: handle.read_page_content(0).expect("read").images,
        ..Default::default()
    };
    let mut both = picture(&handle);
    both.paths = shape(&handle, 0).paths;
    group_content_selection(&handle, both).expect("group");
    let before = read_page_groups(&handle, 0).expect("groups");

    let change = FfiContentTransform::Turn { degrees: 90.0 };
    let done = transform_content_selection(&handle, picture(&handle), change);
    assert!(matches!(done, Ok(FfiTransformOutcome::Done { .. })));
    assert_eq!(handle.content_base_generation(), 1);
    let after = read_page_groups(&handle, 0).expect("groups");
    assert_ne!(after, before, "the image is numbered anew");
    let expected = FfiContentGroup {
        images: vec![images()[0].id],
        paths: vec![shape(&handle, 0).paths[0].id],
        ..Default::default()
    };
    assert_eq!(after, [expected]);
}

#[test]
fn a_save_keeps_the_groups_and_a_reopened_file_is_given_them() {
    let handle = grouped_with_unsaved_edits();
    let mut rest = shape(&handle, 0);
    rest.runs = vec![line(&handle, "Beta")];
    group_content_selection(&handle, rest).expect("group");
    move_line(&handle, "Gamut");
    let both = [vec!["400", "Beta"], vec!["440", "Alpha", "Gamut", "New"]];
    let bytes = saved(&handle);
    assert_eq!(groups(&handle), both);

    let reopened = open_from_bytes(bytes, None).expect("reopen");
    assert!(groups(&reopened).is_empty());
    carry_tracked_items(&handle, &reopened);
    assert_eq!(groups(&reopened), both);
    assert_eq!(groups(&handle), both, "the session it came from keeps them");
    carry_tracked_items(&handle, &handle);
    assert_eq!(groups(&handle), both);
}

/// The shells reopen what they sign through this call alone.
#[test]
fn a_signed_file_reopens_with_the_groups() {
    let handle = grouped_with_unsaved_edits();
    let reopened = reopen_signed_document(&handle, saved(&handle)).expect("reopen");
    assert_eq!(groups(&reopened), [["440", "Alpha", "Gamut", "New"]]);
}

/// An edit the core refuses once it was asked for leaves the groups as they
/// were, and the next one is followed as if it had not been.
#[test]
fn a_refused_edit_leaves_the_groups_alone() {
    let handle = page();
    let mut group = shape(&handle, 1);
    group.runs = vec![line(&handle, "Alpha")];
    group_content_selection(&handle, group).expect("group");
    let retype = |after: &str| FfiEditCommand::ReplaceTextRunContent {
        item: line(&handle, "Alpha"),
        after: after.to_string(),
    };
    let refused = apply_edit(&handle, retype("\u{4e2d}"));
    assert!(
        matches!(refused, Err(FfiError::EncodingGap { .. })),
        "{refused:?}"
    );
    assert!(!handle.can_undo());
    assert_eq!(groups(&handle), [["440", "Alpha"]]);
    apply_edit(&handle, retype("Alphabet")).expect("retype");
    assert_eq!(groups(&handle), [["440", "Alphabet"]]);
    assert!(undo(&handle));
    assert_eq!(groups(&handle), [["440", "Alpha"]]);
}
