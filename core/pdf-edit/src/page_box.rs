//! The box of a page the reader sees, and how the page is turned: what a
//! page says itself or takes from the page tree above it.

use lopdf::{Document, Object, ObjectId};
use pdf_document::Rect;

/// How deep `/Parent` inheritance is followed, matching the resource lookups
/// in [`crate::insert`].
const MAX_INHERITANCE_DEPTH: usize = 32;

/// US Letter, which a page with no usable box is read as.
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

/// The part of the page a reader shows: its `/CropBox` as far as it lies on
/// the `/MediaBox`, or all of the `/MediaBox` when the two do not meet.
pub fn visible_page_box(document: &Document, page_object: ObjectId) -> Rect {
    let has_area = |b: &[f64; 4]| b[0] < b[2] && b[1] < b[3];
    let media = page_box(document, page_object, b"MediaBox")
        .filter(has_area)
        .unwrap_or(LETTER);
    let [left, bottom, right, top] = page_box(document, page_object, b"CropBox")
        .map(|crop| {
            [
                crop[0].max(media[0]),
                crop[1].max(media[1]),
                crop[2].min(media[2]),
                crop[3].min(media[3]),
            ]
        })
        .filter(has_area)
        .unwrap_or(media);
    Rect {
        x: left,
        y: bottom,
        width: right - left,
        height: top - bottom,
    }
}

/// The box `key` names, as `[left, bottom, right, top]`.
pub(crate) fn page_box(document: &Document, page_object: ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    inherited(document, page_object, key).and_then(|object| corners(document, &object))
}

fn corners(document: &Document, object: &Object) -> Option<[f64; 4]> {
    let object = match object {
        Object::Reference(id) => document.get_object(*id).ok()?,
        other => other,
    };
    let Object::Array(items) = object else {
        return None;
    };
    let numbers: Vec<f64> = items
        .iter()
        .map(|item| item.as_float().ok().map(f64::from))
        .collect::<Option<_>>()?;
    let [x1, y1, x2, y2] = numbers.as_slice() else {
        return None;
    };
    Some([x1.min(*x2), y1.min(*y2), x1.max(*x2), y1.max(*y2)])
}

/// The page's `/Rotate`, normalised to `0..360`. A value that is not a
/// multiple of 90 is invalid per the spec and read as no rotation. The same
/// turn `pdf_manip::page_rotation_degrees`, which this crate cannot call,
/// gives the document model.
pub fn page_rotation(document: &Document, page_object: ObjectId) -> i64 {
    let degrees = inherited(document, page_object, b"Rotate")
        .and_then(|object| match object {
            Object::Reference(id) => document.get_object(id).and_then(Object::as_i64).ok(),
            direct => direct.as_i64().ok(),
        })
        .unwrap_or(0)
        .rem_euclid(360);
    if degrees % 90 == 0 {
        degrees
    } else {
        0
    }
}

/// `key` on the page, or on the nearest `/Parent` that defines it.
fn inherited(document: &Document, page_object: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = document.get_dictionary(page_object).ok()?;
    for _ in 0..MAX_INHERITANCE_DEPTH {
        if let Ok(value) = current.get(key) {
            return Some(value.clone());
        }
        let Ok(Object::Reference(parent)) = current.get(b"Parent") else {
            return None;
        };
        current = document.get_dictionary(*parent).ok()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::document_with_content;
    use lopdf::Dictionary;

    fn boxed(media: [i64; 4], crop: Option<[i64; 4]>) -> Rect {
        let (mut document, page) = document_with_content(b"", Dictionary::new());
        let array = |b: [i64; 4]| Object::Array(b.into_iter().map(Object::Integer).collect());
        let dict = document
            .get_object_mut(page)
            .and_then(Object::as_dict_mut)
            .expect("the page");
        dict.set("MediaBox", array(media));
        if let Some(crop) = crop {
            dict.set("CropBox", array(crop));
        }
        visible_page_box(&document, page)
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_visible_box_is_the_crop_box_as_far_as_it_is_on_the_page() {
        let media = [10, 20, 310, 420];
        assert_eq!(boxed(media, None), rect(10.0, 20.0, 300.0, 400.0));
        assert_eq!(
            boxed(media, Some([50, 60, 150, 260])),
            rect(50.0, 60.0, 100.0, 200.0)
        );
        // Corners the other way round, and one past the edge of the page.
        assert_eq!(
            boxed(media, Some([150, 260, 0, 60])),
            rect(10.0, 60.0, 140.0, 200.0)
        );
        assert_eq!(
            boxed(media, Some([500, 500, 600, 600])),
            rect(10.0, 20.0, 300.0, 400.0)
        );
    }

    #[test]
    fn boxes_and_turns_are_taken_from_the_tree_above() {
        let (mut document, page) = document_with_content(b"", Dictionary::new());
        let dict = |document: &mut Document, id, key: &str, value: Object| {
            document
                .get_object_mut(id)
                .and_then(Object::as_dict_mut)
                .expect("a dictionary")
                .set(key, value);
        };
        let parent = document
            .get_dictionary(page)
            .and_then(|page| page.get(b"Parent"))
            .and_then(Object::as_reference)
            .expect("a parent");
        let crop = [5, 6, 105, 206].map(Object::Integer).to_vec();
        dict(&mut document, parent, "CropBox", Object::Array(crop));
        dict(&mut document, parent, "Rotate", 90.into());

        assert_eq!(
            visible_page_box(&document, page),
            rect(5.0, 6.0, 100.0, 200.0)
        );
        assert_eq!(page_rotation(&document, page), 90);
        dict(&mut document, page, "Rotate", 0.into());
        assert_eq!(page_rotation(&document, page), 0);
        let indirect = document.add_object(270);
        dict(&mut document, page, "Rotate", indirect.into());
        assert_eq!(page_rotation(&document, page), 270);
    }
}
