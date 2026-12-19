//! The keys every generated appearance reads the same way: colours,
//! opacity and border.

use lopdf::{Dictionary, Object};

use crate::flatten::geometry::{num, numbers};

/// The keys every generated appearance reads the same way.
pub(super) struct Style {
    /// `/C` as fill and stroke operators, `None` for an empty (transparent)
    /// or unreadable colour.
    pub stroke: Option<String>,
    pub fill_from_stroke: Option<String>,
    /// `/IC`, the interior colour of shapes, as a fill operator.
    pub interior: Option<String>,
    pub opacity: Option<f64>,
    pub width: f64,
    pub dash: Option<Vec<f64>>,
}

impl Style {
    pub fn of(annot: &Dictionary, subtype: &[u8]) -> Self {
        // A highlight with no colour is yellow in every viewer; anything
        // else with no colour draws black, which is the spec's default.
        let fallback: &[f64] = if subtype == b"Highlight" || subtype == b"Text" {
            &[1.0, 1.0, 0.0]
        } else {
            &[0.0]
        };
        let colour = match annot.get(b"C").ok().and_then(numbers) {
            Some(values) => values,
            None => fallback.to_vec(),
        };
        let interior = annot.get(b"IC").ok().and_then(numbers);
        let opacity = annot
            .get(b"CA")
            .ok()
            .and_then(|object| object.as_float().ok())
            .map(f64::from)
            .filter(|alpha| *alpha < 1.0);
        let (width, dash) = border(annot);
        Style {
            stroke: colour_op(&colour, "G", "RG", "K"),
            fill_from_stroke: colour_op(&colour, "g", "rg", "k"),
            interior: interior.and_then(|values| colour_op(&values, "g", "rg", "k")),
            opacity: opacity.map(|alpha| alpha.clamp(0.0, 1.0)),
            width,
            dash,
        }
    }

    /// The `ExtGState` a generated stream needs, if any: the annotation's
    /// opacity, and the multiply blend every viewer draws highlights with
    /// so the text under them stays readable.
    pub fn graphics_state(&self, subtype: &[u8]) -> Option<Dictionary> {
        let mut state = Dictionary::new();
        if let Some(alpha) = self.opacity {
            state.set("CA", Object::Real(alpha as f32));
            state.set("ca", Object::Real(alpha as f32));
        }
        if subtype == b"Highlight" {
            state.set("BM", "Multiply");
        }
        (!state.is_empty()).then_some(state)
    }

    pub fn stroke_setup(&self, ops: &mut String) -> bool {
        let Some(stroke) = &self.stroke else {
            return false;
        };
        ops.push_str(&format!("{stroke}\n{} w\n", num(self.width)));
        if let Some(dash) = &self.dash {
            let dash: Vec<String> = dash.iter().map(|value| num(*value)).collect();
            ops.push_str(&format!("[{}] 0 d\n", dash.join(" ")));
        }
        true
    }
}

/// `/BS` wins over `/Border`, as the spec has it; one point solid when
/// neither says otherwise.
fn border(annot: &Dictionary) -> (f64, Option<Vec<f64>>) {
    if let Ok(Object::Dictionary(bs)) = annot.get(b"BS") {
        let width = bs
            .get(b"W")
            .ok()
            .and_then(|w| w.as_float().ok())
            .map_or(1.0, f64::from);
        let dashed = bs.get(b"S").ok().and_then(|s| s.as_name().ok()) == Some(b"D".as_slice());
        let dash = dashed.then(|| bs.get(b"D").ok().and_then(numbers).unwrap_or(vec![3.0]));
        return (width, dash);
    }
    if let Some(values) = annot.get(b"Border").ok().and_then(numbers) {
        if let Some(width) = values.get(2) {
            return (*width, None);
        }
    }
    (1.0, None)
}

fn colour_op(values: &[f64], gray: &str, rgb: &str, cmyk: &str) -> Option<String> {
    let operands: Vec<String> = values.iter().map(|value| num(*value)).collect();
    let operator = match values.len() {
        1 => gray,
        3 => rgb,
        4 => cmyk,
        _ => return None,
    };
    Some(format!("{} {operator}", operands.join(" ")))
}
