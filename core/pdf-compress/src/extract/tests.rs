use lopdf::{Document, Object, ObjectId, Stream};
use pdf_document::{ImageItem, PageId};

use super::*;
use crate::test_fixtures::{grey_image, jpeg_image, painted_once, rgb_image};

/// The document's one page and the image it paints.
fn page_and_item(document: &Document) -> (ObjectId, ImageItem) {
    let page = *document.get_pages().get(&1).expect("one page");
    let item = pdf_edit::read_page_content(document, PageId(0))
        .expect("the page parses")
        .images
        .into_iter()
        .next()
        .expect("one image");
    (page, item)
}

fn samples_of(document: &Document, id: ObjectId) -> Vec<u8> {
    codec::open(document, id).expect("decodes").samples
}

fn with_mask(image: Stream, mask: Stream) -> (Document, ObjectId, ObjectId) {
    let (mut document, id) = painted_once(image, (100.0, 100.0));
    let mask_id = document.add_object(mask);
    document
        .get_object_mut(id)
        .and_then(Object::as_stream_mut)
        .expect("the image")
        .dict
        .set("SMask", mask_id);
    (document, id, mask_id)
}

#[test]
fn a_grey_image_comes_out_as_a_png_of_its_own_samples() {
    let mut image = grey_image(5, 3);
    image.compress().expect("flates");
    let (document, id) = painted_once(image, (100.0, 60.0));
    let (page, item) = page_and_item(&document);

    assert_eq!(extractable(&document, page, &item), Ok(ImageFormat::Png));
    let bytes = extract_image(&document, page, &item, ImageFormat::Png).expect("extracts");

    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .expect("a PNG")
        .into_luma8();
    assert_eq!(decoded.dimensions(), (5, 3));
    assert_eq!(decoded.into_raw(), samples_of(&document, id));
}

#[test]
fn an_rgb_image_comes_out_as_an_rgb_png() {
    let (document, id) = painted_once(rgb_image(4, 4), (100.0, 100.0));
    let (page, item) = page_and_item(&document);

    let bytes = extract_image(&document, page, &item, ImageFormat::Png).expect("extracts");

    let decoded = image::load_from_memory(&bytes).expect("decodes");
    assert_eq!(decoded.color(), image::ColorType::Rgb8);
    assert_eq!(decoded.into_rgb8().into_raw(), samples_of(&document, id));
}

#[test]
fn a_plain_jpeg_is_written_byte_for_byte() {
    let image = jpeg_image(16, 8, 80);
    let stored = image.content.clone();
    let (document, _) = painted_once(image, (100.0, 50.0));
    let (page, item) = page_and_item(&document);

    assert_eq!(extractable(&document, page, &item), Ok(ImageFormat::Jpeg));
    assert_eq!(
        extract_image(&document, page, &item, ImageFormat::Jpeg),
        Ok(stored)
    );
}

#[test]
fn a_jpeg_asked_for_as_png_is_decoded() {
    let (document, id) = painted_once(jpeg_image(16, 8, 80), (100.0, 50.0));
    let (page, item) = page_and_item(&document);

    let bytes = extract_image(&document, page, &item, ImageFormat::Png).expect("extracts");

    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .expect("a PNG")
        .into_rgb8();
    assert_eq!(decoded.dimensions(), (16, 8));
    assert_eq!(decoded.into_raw(), samples_of(&document, id));
}

#[test]
fn a_soft_mask_becomes_the_png_s_alpha() {
    let (document, id, mask) = with_mask(rgb_image(4, 2), grey_image(4, 2));
    let (page, item) = page_and_item(&document);

    assert_eq!(extractable(&document, page, &item), Ok(ImageFormat::Png));
    let bytes = extract_image(&document, page, &item, ImageFormat::Png).expect("extracts");

    let decoded = image::load_from_memory(&bytes)
        .expect("decodes")
        .into_rgba8();
    let colour = samples_of(&document, id);
    let alpha = samples_of(&document, mask);
    for (n, pixel) in decoded.pixels().enumerate() {
        assert_eq!(pixel.0[..3], colour[n * 3..n * 3 + 3], "pixel {n}");
        assert_eq!(pixel.0[3], alpha[n], "pixel {n}");
    }
}

#[test]
fn a_masked_jpeg_is_not_passed_through_as_its_opaque_stream() {
    let image = jpeg_image(4, 2, 80);
    let stored = image.content.clone();
    let (document, _, _) = with_mask(image, grey_image(4, 2));
    let (page, item) = page_and_item(&document);

    assert_eq!(extractable(&document, page, &item), Ok(ImageFormat::Png));
    let jpeg = extract_image(&document, page, &item, ImageFormat::Jpeg).expect("extracts");
    assert_ne!(
        jpeg, stored,
        "flattened onto white, not the stream as stored"
    );
    assert_eq!(
        image::guess_format(&jpeg).expect("a known format"),
        image::ImageFormat::Jpeg
    );
}

#[test]
fn transparency_asked_for_as_jpeg_is_flattened_onto_white() {
    let samples = [0, 0, 0, 200, 100, 50];
    assert_eq!(
        on_white(&samples, &[0, 255], Channels::Rgb),
        vec![255, 255, 255, 200, 100, 50]
    );
    assert_eq!(on_white(&[0], &[128], Channels::Grey), vec![127]);
}

#[test]
fn an_encoding_the_decoder_refuses_is_refused_before_any_sample_is_read() {
    let mut image = rgb_image(2, 2);
    image.dict.set(
        "ColorSpace",
        vec![
            "Indexed".into(),
            "DeviceRGB".into(),
            1.into(),
            Object::string_literal(vec![0u8; 6]),
        ],
    );
    let (document, _) = painted_once(image, (10.0, 10.0));
    let (page, item) = page_and_item(&document);

    assert_eq!(
        extractable(&document, page, &item),
        Err(ExtractRefusal::Unsupported)
    );
    assert_eq!(
        extract_image(&document, page, &item, ImageFormat::Png),
        Err(ExtractRefusal::Unsupported)
    );
}

#[test]
fn a_soft_mask_of_another_size_is_refused() {
    let (document, _, _) = with_mask(rgb_image(4, 2), grey_image(2, 2));
    let (page, item) = page_and_item(&document);

    assert_eq!(
        extractable(&document, page, &item),
        Err(ExtractRefusal::Unsupported)
    );
}

#[test]
fn an_inline_image_is_refused() {
    let (mut document, _) = painted_once(grey_image(1, 1), (10.0, 10.0));
    let page = *document.get_pages().get(&1).expect("one page");
    document
        .change_page_content(
            page,
            b"q 10 0 0 10 0 0 cm BI /W 1 /H 1 /CS /G /BPC 8 ID a EI Q".to_vec(),
        )
        .expect("the page takes the content");
    let (page, item) = page_and_item(&document);

    assert_eq!(
        extractable(&document, page, &item),
        Err(ExtractRefusal::Inline)
    );
}

#[test]
fn an_image_the_page_no_longer_paints_is_not_found() {
    let (document, _) = painted_once(grey_image(2, 2), (10.0, 10.0));
    let (page, mut item) = page_and_item(&document);
    item.bbox.x += 50.0;

    assert!(matches!(
        extractable(&document, page, &item),
        Err(ExtractRefusal::NotFound(_))
    ));
}

#[test]
fn a_file_extension_names_its_format() {
    assert_eq!(ImageFormat::of_extension("PNG"), Some(ImageFormat::Png));
    assert_eq!(ImageFormat::of_extension("jpeg"), Some(ImageFormat::Jpeg));
    assert_eq!(ImageFormat::of_extension("Jpg"), Some(ImageFormat::Jpeg));
    assert_eq!(ImageFormat::of_extension("tiff"), None);
    assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
}

#[test]
fn a_premultiplied_soft_mask_is_refused() {
    let mut mask = grey_image(4, 2);
    mask.dict.set("Matte", vec![0.into(), 0.into(), 0.into()]);
    let (document, _, _) = with_mask(rgb_image(4, 2), mask);
    let (page, item) = page_and_item(&document);

    assert_eq!(
        extractable(&document, page, &item),
        Err(ExtractRefusal::Unsupported)
    );
}
