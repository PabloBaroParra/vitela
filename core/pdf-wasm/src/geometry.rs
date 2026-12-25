//! The wasm-bindgen exports of [`crate::placement`]: free functions, since
//! they need no document — only the page as `Engine::pageDimensions`
//! reported it.

use wasm_bindgen::prelude::*;

use crate::placement::{drawn_point_to_pdf, place_flat_rects, DrawnPage};

fn page(
    width_pt: f32,
    height_pt: f32,
    rotation_degrees: u32,
    origin_x_pt: f32,
    origin_y_pt: f32,
) -> DrawnPage {
    DrawnPage {
        width_pt,
        height_pt,
        rotation_degrees,
        origin_x_pt,
        origin_y_pt,
    }
}

/// Places flattened PDF-space rects on the page as drawn: `left, top, width,
/// height` per rect, in drawn points with a top-left origin. `widthPt`,
/// `heightPt`, `rotationDegrees`, `originXPt` and `originYPt` are the page's
/// `pageDimensions`.
#[wasm_bindgen(js_name = placeRects)]
pub fn place_rects(
    rects: Vec<f32>,
    width_pt: f32,
    height_pt: f32,
    rotation_degrees: u32,
    origin_x_pt: f32,
    origin_y_pt: f32,
) -> Vec<f32> {
    let page = page(
        width_pt,
        height_pt,
        rotation_degrees,
        origin_x_pt,
        origin_y_pt,
    );
    place_flat_rects(&rects, page)
}

/// A point on the drawn page (drawn points, top-left origin) as `[x, y]` in
/// the PDF space `PageCharacters` hit-tests in.
#[wasm_bindgen(js_name = pointToPdf)]
pub fn point_to_pdf(
    x: f64,
    y: f64,
    width_pt: f32,
    height_pt: f32,
    rotation_degrees: u32,
    origin_x_pt: f32,
    origin_y_pt: f32,
) -> Vec<f32> {
    let page = page(
        width_pt,
        height_pt,
        rotation_degrees,
        origin_x_pt,
        origin_y_pt,
    );
    let (pdf_x, pdf_y) = drawn_point_to_pdf(x, y, page);
    vec![pdf_x, pdf_y]
}
