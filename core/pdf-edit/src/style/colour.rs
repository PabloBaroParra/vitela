//! The colours a run is painted in, read back as RGB — or not at all: a
//! pattern, a separation or a space of Lab numbers has no RGB this crate
//! could name, and saying black for it would be a lie the reader then acts
//! on.

use lopdf::{Dictionary, Document, Object};

use super::dictionary_at;
use crate::parse::{dereference, tokenize, LocatedTextRun, Operand};

/// The operators that set one of the two colours.
struct Family {
    space: &'static str,
    components: [&'static str; 2],
    device: [&'static str; 3],
}

const FILL: Family = Family {
    space: "cs",
    components: ["sc", "scn"],
    device: ["g", "rg", "k"],
};
const STROKE: Family = Family {
    space: "CS",
    components: ["SC", "SCN"],
    device: ["G", "RG", "K"],
};

/// The fill colour of `located`, whose names `resources` hold, or `None`
/// where it cannot be told.
pub(crate) fn fill_of(
    document: &Document,
    resources: &Dictionary,
    located: &LocatedTextRun,
) -> Option<[f64; 3]> {
    if located.foreign_fill {
        return None;
    }
    read(document, resources, &located.paint_state, &FILL)
}

/// The same for the stroke colour, which a stroked bold is thickened in.
pub(crate) fn stroke_of(
    document: &Document,
    resources: &Dictionary,
    located: &LocatedTextRun,
) -> Option<[f64; 3]> {
    if located.foreign_stroke {
        return None;
    }
    read(document, resources, &located.paint_state, &STROKE)
}

/// The colour `paint_state` leaves set: this crate's own output, one optional
/// space and one colour of each family.
fn read(
    document: &Document,
    resources: &Dictionary,
    paint_state: &[u8],
    family: &Family,
) -> Option<[f64; 3]> {
    let mut colour = Some([0.0; 3]);
    let mut components = None;
    for operation in tokenize(paint_state).unwrap_or_default() {
        let operator = operation.operator.as_str();
        let numbers =
            || -> Option<Vec<f64>> { operation.operands.iter().map(Operand::as_f64).collect() };
        if family.device.contains(&operator) {
            colour = numbers().and_then(|numbers| device_rgb(&numbers));
        } else if operator == family.space {
            components = match operation.operands.first() {
                Some(Operand::Name(name)) => components_of(document, resources, name),
                _ => None,
            };
            // A new space starts at its initial colour: black.
            colour = components.map(|_| [0.0; 3]);
        } else if family.components.contains(&operator) {
            colour = numbers()
                .filter(|numbers| components == Some(numbers.len()))
                .and_then(|numbers| device_rgb(&numbers));
        }
    }
    colour
}

/// How many numbers a colour takes in the space `name`, when they read as
/// gray, RGB or CMYK.
fn components_of(document: &Document, resources: &Dictionary, name: &str) -> Option<usize> {
    if let Some(count) = device_components(name.as_bytes()) {
        return Some(count);
    }
    let spaces = dictionary_at(document, resources.get(b"ColorSpace").ok()?)?;
    let space = dereference(document, spaces.get(name.as_bytes()).ok()?)?;
    if let Ok(name) = space.as_name() {
        return device_components(name);
    }
    let [family, rest @ ..] = space.as_array().ok()?.as_slice() else {
        return None;
    };
    match dereference(document, family)?.as_name().ok()? {
        b"ICCBased" => {
            let profile = dereference(document, rest.first()?)?.as_stream().ok()?;
            let count = dereference(document, profile.dict.get(b"N").ok()?)?;
            match count {
                Object::Integer(count @ (1 | 3 | 4)) => Some(*count as usize),
                _ => None,
            }
        }
        family => device_components(family),
    }
}

fn device_components(name: &[u8]) -> Option<usize> {
    match name {
        b"DeviceGray" | b"CalGray" | b"G" => Some(1),
        b"DeviceRGB" | b"CalRGB" | b"RGB" => Some(3),
        b"DeviceCMYK" | b"CMYK" => Some(4),
        _ => None,
    }
}

/// A gray, RGB or CMYK colour's components as RGB, by how many there are.
fn device_rgb(components: &[f64]) -> Option<[f64; 3]> {
    let clamp = |value: f64| value.clamp(0.0, 1.0);
    match *components {
        [gray] => Some([clamp(gray); 3]),
        [r, g, b] => Some([clamp(r), clamp(g), clamp(b)]),
        [c, m, y, k] => {
            let k = clamp(k);
            Some([
                (1.0 - clamp(c)) * (1.0 - k),
                (1.0 - clamp(m)) * (1.0 - k),
                (1.0 - clamp(y)) * (1.0 - k),
            ])
        }
        _ => None,
    }
}
