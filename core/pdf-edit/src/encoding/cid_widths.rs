//! Glyph widths of a composite (Type0) font, from its descendant CID font's
//! `/W` and `/DW` (PDF 32000-1 §9.7.4.3).
//!
//! A composite font's codes are multi-byte, so the simple `/Widths` table
//! does not apply. Without this, every 2-byte code measured as two missing
//! simple codes — a full em per glyph — and a file that paints one glyph per
//! show-text operator produced runs twice as wide as their glyphs, which
//! overlapped so much that no two of them ever grouped into a word or line.

use std::collections::BTreeMap;

use lopdf::{Document, Object};

use super::{number, resolve, resolved_name};

/// The default `/DW` (§9.7.4.3).
const DEFAULT_WIDTH: f64 = 1000.0;

/// The most `/W` ranges read. Real fonts list a few thousand glyphs at most;
/// the cap only bounds a hostile array.
const MAX_RANGES: usize = 65_536;

/// The bytes per code assumed for a composite font: what Identity-H/V use,
/// and what [`super::FontInfo::decode`] assumes for codes no CMap explains.
pub(super) const CODE_LENGTH: usize = 2;

/// Widths by CID, in glyph space (thousandths of an em).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CidWidths {
    /// `first CID → (last CID, width)`, so a lookup is one range query.
    ranges: BTreeMap<u32, (u32, f64)>,
    default_width: f64,
    /// Whether a code is its own CID. True for Identity-H/V; for any other
    /// CMap this crate cannot map code to CID, so every glyph takes `/DW`.
    identity: bool,
}

impl CidWidths {
    /// Reads `/DescendantFonts[0]`'s `/W` and `/DW`, and the Type0 font's
    /// `/Encoding`. Anything missing or malformed leaves the spec default.
    pub(super) fn read(document: &Document, type0: &lopdf::Dictionary) -> Self {
        let identity = matches!(
            resolved_name(document, type0, b"Encoding").as_deref(),
            Some("Identity-H" | "Identity-V")
        );
        let descendant = type0
            .get(b"DescendantFonts")
            .ok()
            .and_then(|value| resolve(document, value).as_array().ok())
            .and_then(|fonts| fonts.first())
            .and_then(|font| resolve(document, font).as_dict().ok());

        let default_width = descendant
            .and_then(|font| font.get(b"DW").ok())
            .and_then(|value| number(resolve(document, value)))
            .unwrap_or(DEFAULT_WIDTH);
        let ranges = descendant
            .and_then(|font| font.get(b"W").ok())
            .and_then(|value| resolve(document, value).as_array().ok())
            .map(|entries| ranges(document, entries))
            .unwrap_or_default();

        Self {
            ranges,
            default_width,
            identity,
        }
    }

    /// The width of the glyph `code` paints.
    pub(super) fn width(&self, code: u32) -> f64 {
        if !self.identity {
            return self.default_width;
        }
        self.ranges
            .range(..=code)
            .next_back()
            .filter(|(_, (last, _))| code <= *last)
            .map_or(self.default_width, |(_, (_, width))| *width)
    }
}

/// Parses `/W`: `c [w1 w2 …]` gives consecutive CIDs from `c` their own
/// widths; `c_first c_last w` gives a whole range one width.
fn ranges(document: &Document, entries: &[Object]) -> BTreeMap<u32, (u32, f64)> {
    let mut ranges = BTreeMap::new();
    let mut at = 0;
    while at < entries.len() && ranges.len() < MAX_RANGES {
        let Some(first) = cid(resolve(document, &entries[at])) else {
            break;
        };
        match entries.get(at + 1).map(|entry| resolve(document, entry)) {
            Some(Object::Array(widths)) => {
                for (offset, width) in widths.iter().enumerate() {
                    if ranges.len() >= MAX_RANGES {
                        break;
                    }
                    let Some(code) = u32::try_from(offset)
                        .ok()
                        .and_then(|offset| first.checked_add(offset))
                    else {
                        break;
                    };
                    if let Some(width) = number(resolve(document, width)) {
                        ranges.insert(code, (code, width));
                    }
                }
                at += 2;
            }
            Some(last) => {
                let (Some(last), Some(width)) = (
                    cid(last),
                    entries
                        .get(at + 2)
                        .and_then(|width| number(resolve(document, width))),
                ) else {
                    break;
                };
                if last >= first {
                    ranges.insert(first, (last, width));
                }
                at += 3;
            }
            None => break,
        }
    }
    ranges
}

fn cid(object: &Object) -> Option<u32> {
    object
        .as_i64()
        .ok()
        .and_then(|value| u32::try_from(value).ok())
}
