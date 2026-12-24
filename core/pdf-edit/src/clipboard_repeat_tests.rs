//! One clip on many pages (#951).

use super::*;
use crate::edit::same_rect;
use crate::fixture;
use crate::pending::{overlay_pending_content, pending_item_id, pending_log_index, PendingPage};
use pdf_document::{Affine, Command, EditLog, TransformItem};

fn at(x: f64, y: f64) -> Rect {
    Rect {
        x,
        y,
        width: 0.0,
        height: 0.0,
    }
}

/// A word in a font written out in the page's own resources, a frame and a
/// picture.
fn clip() -> ContentClip {
    let (document, page) = fixture::document_with_content(
        b"q 2 w 1 0 0 RG 100 600 200 50 re S Q \
          BT /F1 12 Tf 110 620 Td (Total) Tj ET \
          q 30 0 0 20 400 600 cm /Im1 Do Q",
        fixture::text_and_image_resources(),
    );
    let content = read_page_object_content(&document, page, PageId(0)).expect("readable");
    let everything = Selection {
        runs: content.text_runs,
        images: content.images,
        paths: content.paths,
    };
    copy_selection(&document, page, &everything).expect("copied")
}

/// A document of `count` pages with an empty page tree entry each, the first
/// `turned` of them leaving a doubled scale behind.
fn target(count: usize, turned: usize) -> (Document, Vec<ObjectId>) {
    let (mut document, first) = fixture::document_with_content(
        b"BT /F1 10 Tf (Mine) Tj ET",
        fixture::helvetica_resources(),
    );
    let mut pages = vec![first];
    for _ in 1..count {
        let mut page = document.get_dictionary(first).expect("a page").clone();
        let content = document.add_object(Stream::new(dictionary! {}, b"0 g".to_vec()));
        page.set("Contents", content);
        pages.push(document.add_object(page));
    }
    for page in &pages[..turned] {
        append_to_content(&mut document, *page, b" 2 0 0 2 7 9 cm ").expect("appended");
    }
    (document, pages)
}

fn read(document: &Document, page: ObjectId) -> PageContent {
    read_page_object_content(document, page, PageId(0)).expect("readable")
}

fn count(document: &Document, key: &[u8], value: &[u8]) -> usize {
    document
        .objects
        .values()
        .filter(|object| {
            let dict = match object {
                Object::Dictionary(dict) => dict,
                Object::Stream(stream) => &stream.dict,
                _ => return false,
            };
            dict.get(key).and_then(Object::as_name).ok() == Some(value)
        })
        .count()
}

#[test]
fn every_page_gets_its_copy_and_the_file_gets_the_resources_once() {
    let clip = clip();
    let (mut document, pages) = target(5, 2);
    let places: Vec<_> = pages
        .iter()
        .enumerate()
        .map(|(nth, page)| (*page, at(10.0 * nth as f64, 300.0)))
        .collect();
    let before = document.objects.len();
    repeat_clip(&mut document, &clip, &places).expect("repeated");

    for (page, to) in &places {
        let content = read(&document, *page);
        let run = content.text_runs.iter().find(|run| run.text == "Total");
        let predicted = pasted_content(&clip, *to, PageId(0)).expect("predicted");
        assert!(same_rect(
            run.expect("copied").bbox,
            predicted.text_runs[0].bbox
        ));
        assert!(same_rect(content.images[0].bbox, predicted.images[0].bbox));
        assert!(same_rect(content.paths[0].bbox, predicted.paths[0].bbox));
    }
    // One font, one picture, and a content stream for each page.
    assert_eq!(document.objects.len() - before, 2 + pages.len());
    assert_eq!(count(&document, b"Subtype", b"Image"), 1);
    assert_eq!(count(&document, b"BaseFont", b"Helvetica"), 1);
}

#[test]
fn a_copy_can_be_changed_without_touching_the_others() {
    let clip = clip();
    let (mut document, pages) = target(3, 0);
    let places: Vec<_> = pages.iter().map(|page| (*page, at(10.0, 300.0))).collect();
    repeat_clip(&mut document, &clip, &places).expect("repeated");
    let untouched = read(&document, pages[2]);

    let image = read(&document, pages[1]).images[0].clone();
    crate::remove_image(&mut document, pages[1], &image).expect("removed");
    assert!(read(&document, pages[1]).images.is_empty());
    assert_eq!(read(&document, pages[2]), untouched);
}

#[test]
fn one_page_that_cannot_take_it_leaves_every_page_as_it_was() {
    let (mut document, pages) = target(3, 0);
    append_to_content(&mut document, pages[2], b" 0 0 0 0 0 0 cm ").expect("appended");
    let before = document.objects.clone();
    let places: Vec<_> = pages.iter().map(|page| (*page, at(10.0, 300.0))).collect();

    assert!(repeat_clip(&mut document, &clip(), &places).is_err());
    assert_eq!(document.objects, before);
    assert!(check_clip(&clip()).is_ok());
    assert!(check_page_takes_content(&document, pages[1]).is_ok());
    assert!(check_page_takes_content(&document, pages[2]).is_err());
}

#[test]
fn a_clip_that_names_what_it_does_not_carry_writes_nothing() {
    let (mut forged, _) = fixture::document_with_content(b"/Im9 Do", Dictionary::new());
    let mut pdf = Vec::new();
    forged.save_to(&mut pdf).expect("saved");
    let forged = ContentClip { pdf, ..clip() };
    let (mut document, pages) = target(2, 0);
    let before = document.objects.clone();

    let places = [(pages[0], at(0.0, 0.0)), (pages[1], at(0.0, 0.0))];
    assert!(matches!(
        repeat_clip(&mut document, &forged, &places),
        Err(EditError::InvalidClip(_))
    ));
    assert_eq!(document.objects, before);
    assert!(check_clip(&forged).is_err());
}

/// The queue shows each page its own copy, at that page's own box, and no
/// copy to a page the command does not name.
#[test]
fn a_pending_repeat_shows_on_each_page_it_names() {
    let clip = clip();
    let mut model = pdf_document::Document::with_pages(
        (0..3)
            .map(|id| {
                pdf_document::Page::blank(
                    PageId(id),
                    pdf_document::PageSize::A4,
                    pdf_document::Orientation::Portrait,
                )
            })
            .collect(),
    );
    let places = vec![(PageId(1), at(10.0, 300.0)), (PageId(2), at(40.0, 100.0))];
    let mut log = EditLog::new();
    assert!(log.apply(
        &mut model,
        Command::RepeatContent {
            clip: clip.clone(),
            places: places.clone(),
        }
    ));
    let (document, pages) = target(3, 0);

    let shown = |page: usize| {
        let mut content = PageContent::default();
        overlay_pending_content(
            &mut content,
            &log,
            PageId(page as u32),
            &document,
            pages[page],
        );
        content
    };
    assert_eq!(shown(0), PageContent::default());
    for (page, to) in &places {
        let content = shown(page.0 as usize);
        let expected = pasted_content(&clip, *to, *page).expect("predicted");
        assert_eq!(content.text_runs[0].id, pending_item_id(0, 0));
        assert_eq!(pending_log_index(content.paths[0].id), Some(0));
        assert_eq!(content.text_runs[0].page, *page);
        assert!(same_rect(
            content.text_runs[0].bbox,
            expected.text_runs[0].bbox
        ));
        assert!(same_rect(content.images[0].bbox, expected.images[0].bbox));
        assert!(same_rect(content.paths[0].bbox, expected.paths[0].bbox));
    }

    // And what it draws there can be measured through a matrix.
    let item = TransformItem::Image(shown(2).images[0].clone());
    assert!(log.apply(
        &mut model,
        Command::TransformContent {
            items: vec![item.clone()],
            by: Affine::mirror_x(0.0),
        }
    ));
    let mut page = PendingPage::read(
        PageContent::default(),
        &log,
        PageId(2),
        &document,
        pages[2],
        &mut Default::default(),
    );
    assert!(page.measures(&item));
    let expected = pasted_content(&clip, places[1].1, PageId(2)).expect("predicted");
    let was = expected.images[0].bbox;
    assert!(same_rect(
        page.content.images[0].bbox,
        Rect {
            x: -was.x - was.width,
            ..was
        }
    ));
}
