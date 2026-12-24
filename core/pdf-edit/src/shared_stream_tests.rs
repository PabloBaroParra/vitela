//! A `/Contents` stream painted more than once: by two pages, as a page
//! duplicated by a tool that shares its content leaves it, or twice by one
//! page. An edit is of one item on one page, so nothing else may change.

use crate::parse::read_page_object_content;
use crate::{
    fixture, move_image, move_path, overlay_pending_content, remove_image, remove_path,
    resize_image, resize_path, transform_content, EditError,
};
use lopdf::{Document, Object, ObjectId};
use pdf_document::{Affine, Command, EditLog, PageContent, PageId, Rect, TransformItem};

const CONTENT: &[u8] = b"q 100 0 0 50 10 20 cm /Im1 Do Q 200 300 m 260 300 l 200 340 l f\n";

fn read(document: &Document, page: ObjectId) -> PageContent {
    read_page_object_content(document, page, PageId(0)).expect("readable page")
}

/// Two pages whose `/Contents` is one stream.
fn two_pages() -> (Document, ObjectId, ObjectId) {
    let (mut document, first) = fixture::document_with_content(CONTENT, fixture::image_resources());
    let copy = document.get_object(first).unwrap().clone();
    let second = document.add_object(copy);
    (document, first, second)
}

/// One page painting one stream twice, the second time 300 to the right.
fn painted_twice() -> (Document, ObjectId) {
    let (mut document, page) = fixture::document_with_streams(
        &[CONTENT, b"1 0 0 1 300 0 cm\n"],
        fixture::image_resources(),
    );
    let page_dict = document.get_dictionary_mut(page).unwrap();
    let Object::Array(streams) = page_dict.get_mut(b"Contents").unwrap() else {
        panic!("an array of streams")
    };
    streams.push(streams[0].clone());
    (document, page)
}

fn moved(from: Rect, width: f64) -> Rect {
    Rect {
        x: from.x + 15.0,
        y: from.y + 5.0,
        width,
        ..from
    }
}

/// Every edit of the `nth` image and of the `nth` shape of `content`.
fn edits(content: &PageContent, nth: usize) -> Vec<Command> {
    let (image, path) = (content.images[nth].clone(), content.paths[nth].clone());
    let mirror = |item, bbox: Rect| Command::TransformContent {
        items: vec![item],
        by: Affine::mirror_x(bbox.x + bbox.width),
    };
    vec![
        Command::MoveImage {
            item: image.clone(),
            to: moved(image.bbox, image.bbox.width),
        },
        Command::ResizeImage {
            item: image.clone(),
            to: moved(image.bbox, 30.0),
        },
        mirror(TransformItem::Image(image.clone()), image.bbox),
        Command::RemoveImage {
            item: image,
            source: None,
        },
        Command::MovePath {
            item: path.clone(),
            to: moved(path.bbox, path.bbox.width),
        },
        Command::ResizePath {
            item: path.clone(),
            to: moved(path.bbox, 30.0),
        },
        mirror(TransformItem::Path(path.clone()), path.bbox),
        Command::RemovePath(path),
    ]
}

fn apply(document: &mut Document, page: ObjectId, command: &Command) -> Result<(), EditError> {
    match command {
        Command::MoveImage { item, to } => move_image(document, page, item, *to),
        Command::ResizeImage { item, to } => resize_image(document, page, item, *to),
        Command::RemoveImage { item, .. } => remove_image(document, page, item),
        Command::MovePath { item, to } => move_path(document, page, item, *to),
        Command::ResizePath { item, to } => resize_path(document, page, item, *to),
        Command::RemovePath(item) => remove_path(document, page, item),
        Command::TransformContent { items, by } => transform_content(document, page, items, *by),
        other => panic!("not one of the edits: {other:?}"),
    }
}

/// The page as the reader is shown it with `command` queued.
fn shown(document: &Document, page: ObjectId, command: &Command) -> PageContent {
    let mut content = read(document, page);
    let mut log = EditLog::new();
    assert!(log.apply(&mut pdf_document::Document::blank(), command.clone()));
    overlay_pending_content(&mut content, &log, PageId(0), document, page);
    content
}

fn boxes(content: &PageContent) -> Vec<Rect> {
    let images = content.images.iter().map(|image| image.bbox);
    let paths = content.paths.iter().map(|path| path.bbox);
    images.chain(paths).collect()
}

fn assert_same_boxes(saved: &PageContent, shown: &PageContent, edit: &Command) {
    let (saved, shown) = (boxes(saved), boxes(shown));
    let same = saved.len() == shown.len()
        && (saved.iter().zip(&shown)).all(|(a, b)| crate::edit::same_rect(*a, *b));
    assert!(same, "{edit:?}\nsaved {saved:?}\nshown {shown:?}");
}

#[test]
fn an_edit_on_one_page_leaves_the_page_sharing_its_stream_alone() {
    let (document, first, second) = two_pages();
    for edit in edits(&read(&document, first), 0) {
        let expected = shown(&document, first, &edit);
        let mut edited = document.clone();
        apply(&mut edited, first, &edit).expect("the edit applies");
        assert_same_boxes(&read(&edited, first), &expected, &edit);
        assert_eq!(read(&edited, second), read(&document, second), "{edit:?}");
        assert_ne!(read(&edited, first), read(&document, first), "{edit:?}");
    }
}

#[test]
fn an_edit_of_one_painting_of_a_stream_leaves_the_other_alone() {
    let (document, page) = painted_twice();
    let content = read(&document, page);
    assert_eq!((content.images.len(), content.paths.len()), (2, 2));
    for nth in [0, 1] {
        for edit in edits(&content, nth) {
            let expected = shown(&document, page, &edit);
            let mut edited = document.clone();
            apply(&mut edited, page, &edit).expect("the edit applies");
            assert_same_boxes(&read(&edited, page), &expected, &edit);
        }
    }
}

/// Both paintings mirrored in one go: each goes through the matrix once.
#[test]
fn both_paintings_of_a_stream_are_each_mirrored_once() {
    let (document, page) = painted_twice();
    let content = read(&document, page);
    let images = content.images.iter().cloned().map(TransformItem::Image);
    let paths = content.paths.iter().cloned().map(TransformItem::Path);
    let edit = Command::TransformContent {
        items: images.chain(paths).collect(),
        by: Affine::mirror_x(400.0),
    };
    let expected = shown(&document, page, &edit);
    let mut edited = document.clone();
    apply(&mut edited, page, &edit).expect("the edit applies");
    assert_same_boxes(&read(&edited, page), &expected, &edit);
}

/// Text goes through the same door as images and shapes.
#[test]
fn text_retyped_or_restyled_on_one_painting_leaves_the_other_alone() {
    type Edit = fn(&mut Document, ObjectId, &pdf_document::TextRun) -> Result<(), EditError>;
    let edits: [Edit; 2] = [
        |document, page, run| crate::replace_text_run(document, page, run, "Bye"),
        |document, page, run| {
            let from = pdf_document::TextRunLook::default();
            let to = pdf_document::TextRunLook {
                italic: true,
                ..from
            };
            crate::restyle_text_run(document, page, run, from, to)
        },
    ];
    let text = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET\n";
    let resources = fixture::helvetica_resources;
    for edit in edits {
        let (mut document, first) = fixture::document_with_content(text, resources());
        let copy = document.get_object(first).unwrap().clone();
        let second = document.add_object(copy);
        let before = read(&document, second);
        edit(&mut document, first, &before.text_runs[0]).expect("the edit applies");
        let contents = |page| read_located_streams(&document, page);
        assert_eq!(read(&document, second), before);
        assert_ne!(contents(first), contents(second));

        let (mut document, page) = fixture::document_with_streams(&[text, text], resources());
        let page_dict = document.get_dictionary_mut(page).unwrap();
        let Object::Array(streams) = page_dict.get_mut(b"Contents").unwrap() else {
            panic!("an array of streams")
        };
        streams[1] = streams[0].clone();
        let runs = read(&document, page).text_runs;
        edit(&mut document, page, &runs[1]).expect("the edit applies");
        let after = read_located_streams(&document, page);
        assert_eq!(after[0], text);
        assert_ne!(after[1], text);
    }
}

fn read_located_streams(document: &Document, page: ObjectId) -> Vec<Vec<u8>> {
    let located = crate::parse::read_located_content(document, page).expect("readable page");
    located.streams.into_iter().map(|s| s.bytes).collect()
}
