//! The round avatar at the head of a card: the author's initials on a
//! colour picked from their name, so one author reads the same on every
//! card and in every session; a neutral note glyph when there is no author
//! (comments panel spec §3.3, §3.5).

use gtk::prelude::*;
use gtk::{cairo, DrawingArea, Label, Overlay};

use crate::app::icons::{build_icon, Icon, MUTED_TINT};

/// How wide and tall an avatar is, in logical pixels.
pub(crate) const EDGE: i32 = 28;

/// The colours an author can get, as RGB. Mid-tone, so white initials read
/// on each in both colour schemes.
const COLOURS: [(u8, u8, u8); 8] = [
    (0x6b, 0x4e, 0xff),
    (0x14, 0x8f, 0x84),
    (0xc2, 0x41, 0x7f),
    (0x2f, 0x6f, 0xd6),
    (0xb4, 0x5f, 0x06),
    (0x3e, 0x8e, 0x41),
    (0x8e, 0x4e, 0xc6),
    (0xc5, 0x30, 0x3f),
];

/// Up to two letters standing for `name`: the first letter of its first and
/// last words, upper-cased. Empty for a name with no letters.
pub(crate) fn initials(name: &str) -> String {
    let first_letter = |word: &str| word.chars().find(|c| c.is_alphabetic());
    let mut letters = name.split_whitespace().filter_map(first_letter);
    let first = letters.next();
    let last = letters.next_back();
    first
        .into_iter()
        .chain(last)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Which of [`COLOURS`] `name` gets. The same name always gets the same
/// one — on every run, whatever the hasher of the day — and case and
/// surrounding space do not count.
pub(crate) fn colour_index(name: &str) -> usize {
    // FNV-1a: stable across runs and Rust versions, which `DefaultHasher`
    // does not promise.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.trim().to_lowercase().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash as usize % COLOURS.len()
}

/// The avatar widget for `author`.
pub(crate) fn build(author: Option<&str>) -> gtk::Widget {
    let overlay = Overlay::new();
    overlay.set_size_request(EDGE, EDGE);
    overlay.set_valign(gtk::Align::Start);
    overlay.add_css_class("comment-avatar");
    let disc = DrawingArea::new();
    disc.set_content_width(EDGE);
    disc.set_content_height(EDGE);
    let colour = author.map(|name| COLOURS[colour_index(name)]);
    disc.set_draw_func(move |area, context, width, height| {
        paint_disc(area, context, width, height, colour);
    });
    overlay.set_child(Some(&disc));
    match author.map(initials).filter(|letters| !letters.is_empty()) {
        Some(letters) => {
            let label = Label::new(Some(&letters));
            label.add_css_class("comment-avatar-initials");
            overlay.add_overlay(&label);
        }
        None => overlay.add_overlay(&build_icon(Icon::Comments, 16, MUTED_TINT)),
    }
    overlay.upcast()
}

fn paint_disc(
    area: &DrawingArea,
    context: &cairo::Context,
    width: i32,
    height: i32,
    colour: Option<(u8, u8, u8)>,
) {
    let radius = f64::from(width.min(height)) / 2.0;
    context.arc(
        f64::from(width) / 2.0,
        f64::from(height) / 2.0,
        radius,
        0.0,
        std::f64::consts::TAU,
    );
    match colour {
        Some((r, g, b)) => context.set_source_rgb(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        ),
        // No author: the widget's own text colour, faint, so the disc
        // follows the colour scheme.
        None => {
            let text = area.color();
            context.set_source_rgba(
                f64::from(text.red()),
                f64::from(text.green()),
                f64::from(text.blue()),
                0.12,
            );
        }
    }
    // A failed fill leaves the disc blank; nothing to report.
    let _ = context.fill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_the_first_and_last_word() {
        assert_eq!(initials("Ana García López"), "AL");
        assert_eq!(initials("Reviewer"), "R");
        assert_eq!(initials("  bea   ruiz "), "BR");
    }

    #[test]
    fn initials_handle_accents_and_other_scripts() {
        assert_eq!(initials("Íñigo Ñúñez"), "ÍÑ");
        assert_eq!(initials("ßeta"), "SS");
    }

    #[test]
    fn a_name_without_letters_has_no_initials() {
        assert_eq!(initials(""), "");
        assert_eq!(initials("   "), "");
        assert_eq!(initials("1234 —"), "");
    }

    #[test]
    fn initials_skip_leading_punctuation_in_a_word() {
        assert_eq!(initials("(Legal) Team"), "LT");
    }

    #[test]
    fn the_same_name_always_gets_the_same_colour() {
        assert_eq!(colour_index("Ana"), colour_index("Ana"));
        assert_eq!(colour_index("Ana"), colour_index("  ana "));
        // Pinned: the value must not drift between runs or releases.
        assert_eq!(colour_index("Ana"), colour_index_reference("ana"));
    }

    #[test]
    fn names_spread_over_the_colours() {
        let names = [
            "Ana", "Bea", "Carlos", "Dolores", "Eva", "Fran", "Gema", "Hugo",
        ];
        let used: std::collections::HashSet<_> = names.iter().map(|n| colour_index(n)).collect();
        assert!(used.len() >= 4, "{used:?}");
        assert!(used.iter().all(|&index| index < COLOURS.len()));
    }

    /// FNV-1a over the trimmed, lower-cased UTF-8, as documented.
    fn colour_index_reference(normalized: &str) -> usize {
        let mut hash: u32 = 0x811c_9dc5;
        for byte in normalized.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        hash as usize % COLOURS.len()
    }
}
