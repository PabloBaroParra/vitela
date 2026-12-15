//! The colours last applied to an annotation through Restyle (issue #845):
//! newest first, each colour once, at most [`RecentColors::MAX`]. Pure — the
//! toolbar's "Recent colours" menu shows it (`style`), and `session_state`
//! remembers it between runs as `#RRGGBB` text.

use pdf_document::Color;

/// The recently applied colours, newest first, without repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecentColors(Vec<Color>);

impl RecentColors {
    /// How many colours are kept; the oldest goes past this.
    pub(crate) const MAX: usize = 6;

    /// The colours as given, newest first: a repeat keeps its first (newer)
    /// place, and only the first [`Self::MAX`] distinct ones are kept.
    pub(crate) fn from_newest_first(colors: impl IntoIterator<Item = Color>) -> Self {
        let mut recent = Vec::with_capacity(Self::MAX);
        for color in colors {
            if recent.len() == Self::MAX {
                break;
            }
            if !recent.contains(&color) {
                recent.push(color);
            }
        }
        Self(recent)
    }

    /// Newest first.
    pub(crate) fn colors(&self) -> &[Color] {
        &self.0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `color` was just applied: it moves to the front, or is added there,
    /// dropping the oldest past [`Self::MAX`]. Returns whether the list
    /// changed — re-applying the newest colour does not change it.
    pub(crate) fn remember(&mut self, color: Color) -> bool {
        if self.0.first() == Some(&color) {
            return false;
        }
        self.0.retain(|known| *known != color);
        self.0.insert(0, color);
        self.0.truncate(Self::MAX);
        true
    }
}

/// `#RRGGBB`, upper case: the swatch's accessible name and tooltip, and the
/// way the session state file writes a colour.
pub(crate) fn color_hex(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

/// Reads `#rrggbb` in either case; anything else is `None`.
pub(crate) fn parse_color_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color {
        r: channel(0)?,
        g: channel(2)?,
        b: channel(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(level: u8) -> Color {
        Color {
            r: level,
            g: level,
            b: level,
        }
    }

    fn levels(recent: &RecentColors) -> Vec<u8> {
        recent.colors().iter().map(|color| color.r).collect()
    }

    #[test]
    fn a_new_list_is_empty() {
        assert!(RecentColors::default().is_empty());
    }

    #[test]
    fn the_newest_colour_comes_first() {
        let mut recent = RecentColors::default();
        assert!(recent.remember(gray(1)));
        assert!(recent.remember(gray(2)));
        assert!(recent.remember(gray(3)));

        assert_eq!(levels(&recent), [3, 2, 1]);
    }

    #[test]
    fn re_applying_a_colour_moves_it_to_the_front_without_a_duplicate() {
        let mut recent = RecentColors::default();
        for level in [1, 2, 3] {
            recent.remember(gray(level));
        }

        assert!(recent.remember(gray(1)));

        assert_eq!(levels(&recent), [1, 3, 2]);
    }

    #[test]
    fn re_applying_the_newest_colour_changes_nothing() {
        let mut recent = RecentColors::default();
        recent.remember(gray(1));
        recent.remember(gray(2));

        assert!(!recent.remember(gray(2)));

        assert_eq!(levels(&recent), [2, 1]);
    }

    #[test]
    fn only_the_six_newest_colours_are_kept() {
        let mut recent = RecentColors::default();
        for level in 1..=8 {
            recent.remember(gray(level));
        }

        assert_eq!(levels(&recent), [8, 7, 6, 5, 4, 3]);
    }

    #[test]
    fn a_list_read_back_drops_repeats_and_keeps_six() {
        let recent = RecentColors::from_newest_first([1, 2, 1, 3, 4, 2, 5, 6, 7, 8].map(gray));

        assert_eq!(levels(&recent), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_colour_reads_back_from_its_hex() {
        let orange = Color {
            r: 0xFF,
            g: 0x88,
            b: 0x00,
        };

        assert_eq!(color_hex(orange), "#FF8800");
        assert_eq!(parse_color_hex("#FF8800"), Some(orange));
        assert_eq!(parse_color_hex("#ff8800"), Some(orange));
    }

    #[test]
    fn text_that_is_not_a_hex_colour_reads_as_none() {
        for text in [
            "", "#", "FF8800", "#FF880", "#FF88000", "#GG8800", "#+F8800", "# F8800", "#FF 800",
            "#ÿÿÿ",
        ] {
            assert_eq!(parse_color_hex(text), None, "{text:?}");
        }
    }
}
