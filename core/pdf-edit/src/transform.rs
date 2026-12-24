//! Images and shapes taken through a matrix of page space: mirrored (#946)
//! or turned (#948).
//!
//! An image is placed by a matrix, so it goes through as a `cm` in a `q`/`Q`
//! of its own; its samples are never read. A path has its coordinates
//! rewritten, for the reason [`crate::path`] gives: a `cm` would take the pen
//! along, and the line has to stay as wide as it was. Only where the pen is
//! not round does it have to go along for that ([`path_turned`]).
//!
//! Every item is found before the first is written. Mirroring two equal
//! shapes about their middle swaps their boxes, so after the first the page
//! holds two of the second and nothing of the first: looked for then, the
//! second item would be a coin flip.
//!
//! The page is parsed once for all of them and each stream written once,
//! every item of it in one pass: a parse is the cost of an edit, and a
//! drawing selected whole is hundreds of shapes. Only a second form needs
//! another parse, since writing one form can copy the form the next is in.

use crate::edit::{apply_edits, image_through, own_scope, resolve_image, scope_stream, splice};
use crate::error::EditError;
use crate::parse::matrix::Matrix;
use crate::parse::{read_located_content, FormStep, LocatedContent};
use crate::path::{path_turned, resolve_path};
use lopdf::{Document, ObjectId};
use pdf_document::{Affine, TransformItem};
use std::ops::Range;

/// Why items cannot be taken through a matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformRefusal {
    /// The matrix flattens what goes through it, or holds a number that is
    /// not finite.
    Collapses,
    /// An item is part of a form the page draws more than once under one
    /// name: the form has one stream, so every drawing of it would change.
    DrawnAgain,
    /// The box an item covers after the matrix cannot be told, so the next
    /// edit would look for it in the wrong place.
    Unmeasured,
}

impl std::fmt::Display for TransformRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Collapses => "the matrix flattens the page or is not made of finite numbers",
            Self::DrawnAgain => "part of it belongs to a form the page draws more than once",
            Self::Unmeasured => "the place it would take on the page cannot be told",
        })
    }
}

/// An item by its place in the page's parse. Going through a matrix neither
/// adds nor removes an item, so it is good for the whole edit.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Image(usize),
    Path(usize),
}

/// Where an item's operators are: the forms down to them, the stream there,
/// and the bytes in it.
type Operators<'a> = (&'a [FormStep], usize, &'a Range<usize>);

impl Place {
    fn operators(self, located: &LocatedContent) -> Operators<'_> {
        match self {
            Place::Image(index) => {
                let image = &located.images[index];
                (&image.form_path, image.stream_index, &image.operation_span)
            }
            Place::Path(index) => {
                let path = &located.paths[index];
                (&path.form_path, path.stream_index, &path.operation_span)
            }
        }
    }
}

impl From<Affine> for Matrix {
    fn from(by: Affine) -> Self {
        Matrix::new(by.a, by.b, by.c, by.d, by.e, by.f)
    }
}

/// Whether [`transform_content`] can take `items` through a matrix that maps
/// the page back and forth, without writing anything.
///
/// An error is an item this page does not hold as named: the caller does not
/// know, and should let the edit itself decide.
pub fn transform_offer(
    document: &Document,
    page_object: ObjectId,
    items: &[TransformItem],
) -> Result<Result<(), TransformRefusal>, EditError> {
    let located = read_located_content(document, page_object)?;
    match places_of(&located, items) {
        Ok(_) => Ok(Ok(())),
        Err(EditError::NotTransformable(refusal)) => Ok(Err(refusal)),
        Err(error) => Err(error),
    }
}

/// Takes every one of `items` through `by`, a matrix of page space.
///
/// All or nothing up to the first write: a matrix that cannot be drawn
/// through, an item that is not there, and one that shares its operators with
/// another place on the page are refused before anything changes.
pub fn transform_content(
    document: &mut Document,
    page_object: ObjectId,
    items: &[TransformItem],
    by: Affine,
) -> Result<(), EditError> {
    if !by.is_invertible() {
        return Err(EditError::NotTransformable(TransformRefusal::Collapses));
    }
    let mut located = read_located_content(document, page_object)?;
    let mut form_written = false;
    for places in by_stream(&located, places_of(&located, items)?) {
        let in_form = !places[0].operators(&located).0.is_empty();
        if in_form && form_written {
            located = read_located_content(document, page_object)?;
        }
        form_written |= in_form;
        write_stream(document, page_object, &located, &places, by.into())?;
    }
    Ok(())
}

/// Rewrites one stream with every one of `places`, all painted by it.
fn write_stream(
    document: &mut Document,
    page_object: ObjectId,
    located: &LocatedContent,
    places: &[Place],
    by: Matrix,
) -> Result<(), EditError> {
    let (form_path, stream_index, _) = places[0].operators(located);
    let stream = scope_stream(document, located, form_path, stream_index)?;
    let mut edits = Vec::with_capacity(places.len());
    for place in places {
        edits.push(match place {
            Place::Image(index) => image_through(&located.images[*index], &stream, by)?,
            Place::Path(index) => path_turned(&located.paths[*index], &stream, by)?,
        });
    }
    let bytes = apply_edits(&stream.bytes, edits)?;
    let scope = own_scope(document, page_object, form_path, stream_index, &stream)?;
    let whole = 0..stream.bytes.len();
    splice(document, scope.stream_object, &stream, whole, &bytes)
}

/// `places` put together by the stream that paints them.
fn by_stream(located: &LocatedContent, places: Vec<Place>) -> Vec<Vec<Place>> {
    let mut streams: Vec<Vec<Place>> = Vec::new();
    for place in places {
        let (forms, index, _) = place.operators(located);
        let found = streams.iter_mut().find(|stream| {
            let (other_forms, other_index, _) = stream[0].operators(located);
            other_index == index && same_forms(other_forms, forms)
        });
        match found {
            Some(stream) => stream.push(place),
            None => streams.push(vec![place]),
        }
    }
    streams
}

/// Each item's place, once.
fn places_of(located: &LocatedContent, items: &[TransformItem]) -> Result<Vec<Place>, EditError> {
    let mut places = Vec::with_capacity(items.len());
    for item in items {
        let place = place_of(located, item)?;
        if drawn_again(located, place) {
            return Err(EditError::NotTransformable(TransformRefusal::DrawnAgain));
        }
        if !places.contains(&place) {
            places.push(place);
        }
    }
    Ok(places)
}

fn place_of(located: &LocatedContent, item: &TransformItem) -> Result<Place, EditError> {
    match item {
        TransformItem::Image(item) => {
            let found = resolve_image(located, item)?;
            let index = (located.images.iter()).position(|image| image.item.id == found.item.id);
            index
                .map(Place::Image)
                .ok_or(EditError::ItemNotFound(item.id))
        }
        TransformItem::Path(item) => {
            let found = resolve_path(located, item)?;
            let index = (located.paths.iter()).position(|path| path.item.id == found.item.id);
            index
                .map(Place::Path)
                .ok_or(EditError::ItemNotFound(item.id))
        }
    }
}

/// Whether the operators that paint `place` paint another item too: a form
/// drawn twice under one name has one stream for both, so writing one of them
/// takes the other along — and writing both takes each through twice.
///
/// Only a form does that. A stream a page's `/Contents` lists twice gets a
/// copy for the one painting that is edited ([`own_scope`]).
fn drawn_again(located: &LocatedContent, place: Place) -> bool {
    let (forms, _, span) = place.operators(located);
    let count = match place {
        _ if forms.is_empty() => return false,
        Place::Image(_) => located.images.len(),
        Place::Path(_) => located.paths.len(),
    };
    let nth = |index| match place {
        Place::Image(_) => Place::Image(index),
        Place::Path(_) => Place::Path(index),
    };
    (0..count).map(nth).any(|other| {
        let (other_forms, _, other_span) = other.operators(located);
        other != place && other_span == span && same_forms(other_forms, forms)
    })
}

/// Whether two ways down from the page go by the same names, and so end in
/// the same form.
pub(crate) fn same_forms(a: &[FormStep], b: &[FormStep]) -> bool {
    a.len() == b.len() && (a.iter().zip(b)).all(|(a, b)| a.resource_name == b.resource_name)
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod tests;
