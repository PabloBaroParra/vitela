//! Who gets a key and how far it moves the view: the ownership rule the
//! parent module documents, and the size of each step.

use super::bindings::Nav;

/// What has the keyboard focus, as far as these keys are concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Focus {
    /// Nothing has it.
    #[default]
    Nowhere,
    /// The canvas, or something on it that is not a text field.
    Canvas,
    /// A control with no use for the paging keys — a button, a toggle, a
    /// toolbar group, anything not named below. It keeps the arrows, which
    /// move the focus.
    Control,
    /// A control that moves something of its own with these keys: a text
    /// field, a list, a slider, a drop-down. It keeps every key.
    Keyed,
}

/// Everything the ownership rule reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Context {
    /// The editor is the screen on show, with pages to scroll.
    pub(crate) document_on_screen: bool,
    pub(crate) palette_open: bool,
    /// The focus is inside a popover.
    pub(crate) popover_focused: bool,
    pub(crate) focus: Focus,
}

/// Whether `nav`'s key is the canvas's to take in `context`. See the
/// [parent module](super) documentation for the rule.
pub(crate) fn takes(nav: Nav, context: Context) -> bool {
    if !context.document_on_screen || context.palette_open || context.popover_focused {
        return false;
    }
    match context.focus {
        Focus::Nowhere | Focus::Canvas => true,
        Focus::Control => !nav.is_arrow(),
        Focus::Keyed => false,
    }
}

/// Whether an arrow may move the selection instead of scrolling (#898): only
/// where a bare arrow would scroll — the canvas holds the focus, or nothing
/// does. A text field, the inline editor, a popover, the palette and every
/// other control keep the arrows, Shift+arrows included.
pub(crate) fn nudges(context: Context) -> bool {
    context.document_on_screen
        && !context.palette_open
        && !context.popover_focused
        && matches!(context.focus, Focus::Nowhere | Focus::Canvas)
}

/// The share of a viewport Page Up and Page Down move by: a few lines of
/// the previous view stay on screen to read on from.
pub(super) const PAGE_SHARE: f64 = 0.9;
/// The share of a viewport one arrow press moves by.
const LINE_SHARE: f64 = 0.1;
/// The least one arrow press moves, for a viewport too small for a tenth of
/// it to be a visible step.
const LINE_MINIMUM: f64 = 24.0;

/// How far a relative move scrolls a viewport `page_size` long, signed, or
/// `None` for the moves that go to a fixed place.
pub(crate) fn step(nav: Nav, page_size: f64) -> Option<f64> {
    let page = page_size * PAGE_SHARE;
    let line = (page_size * LINE_SHARE).max(LINE_MINIMUM);
    match nav {
        Nav::PageUp => Some(-page),
        Nav::PageDown => Some(page),
        Nav::LineUp | Nav::Left => Some(-line),
        Nav::LineDown | Nav::Right => Some(line),
        Nav::FirstPage | Nav::LastPage | Nav::NextPage | Nav::PreviousPage => None,
    }
}

/// The page Next page or Previous page goes to from page `from` of `count`:
/// the one after or before it, or `from` itself at either end — the key
/// still lands the focus on a page there. `None` for the other moves, and
/// for a document with no pages.
pub(crate) fn neighbour(nav: Nav, from: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let from = from.min(last);
    match nav {
        Nav::NextPage => Some((from + 1).min(last)),
        Nav::PreviousPage => Some(from.saturating_sub(1)),
        _ => None,
    }
}

/// Where End takes a view at `value`: the top of the last page, so it can
/// be read from its start — or the very end of the document when the view
/// is already there or past it, which is also where a one-page document
/// goes at once. `bottom` is the furthest the view scrolls.
pub(crate) fn end_target(value: f64, last_page_top: f64, bottom: f64) -> f64 {
    let top = last_page_top.min(bottom);
    if value + 0.5 >= top {
        bottom
    } else {
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_screen(focus: Focus) -> Context {
        Context {
            document_on_screen: true,
            focus,
            ..Context::default()
        }
    }

    const EVERY_NAV: [Nav; 10] = [
        Nav::PageUp,
        Nav::PageDown,
        Nav::FirstPage,
        Nav::LastPage,
        Nav::LineUp,
        Nav::LineDown,
        Nav::Left,
        Nav::Right,
        Nav::NextPage,
        Nav::PreviousPage,
    ];

    #[test]
    fn turning_the_page_steps_one_page_and_stays_put_at_either_end() {
        assert_eq!(neighbour(Nav::NextPage, 2, 5), Some(3));
        assert_eq!(neighbour(Nav::PreviousPage, 2, 5), Some(1));
        assert_eq!(neighbour(Nav::NextPage, 4, 5), Some(4));
        assert_eq!(neighbour(Nav::PreviousPage, 0, 5), Some(0));
        assert_eq!(neighbour(Nav::NextPage, 9, 5), Some(4), "a stale index");
        assert_eq!(neighbour(Nav::NextPage, 0, 0), None);
        assert_eq!(neighbour(Nav::PageDown, 0, 5), None);
    }

    #[test]
    fn with_the_focus_on_the_canvas_or_nowhere_every_key_scrolls() {
        for focus in [Focus::Nowhere, Focus::Canvas] {
            for nav in EVERY_NAV {
                assert!(takes(nav, on_screen(focus)), "{nav:?} {focus:?}");
            }
        }
    }

    /// A button moves the focus with the arrows and does nothing with the
    /// paging keys.
    #[test]
    fn a_focused_control_keeps_the_arrows_and_gives_up_the_paging_keys() {
        let context = on_screen(Focus::Control);
        for nav in [
            Nav::PageUp,
            Nav::PageDown,
            Nav::FirstPage,
            Nav::LastPage,
            Nav::NextPage,
            Nav::PreviousPage,
        ] {
            assert!(takes(nav, context), "{nav:?}");
        }
        for nav in [Nav::LineUp, Nav::LineDown, Nav::Left, Nav::Right] {
            assert!(!takes(nav, context), "{nav:?}");
        }
    }

    #[test]
    fn a_text_field_a_list_or_a_slider_keeps_every_key() {
        for nav in EVERY_NAV {
            assert!(!takes(nav, on_screen(Focus::Keyed)), "{nav:?}");
        }
    }

    #[test]
    fn the_palette_a_popover_and_another_screen_keep_every_key() {
        for context in [
            Context {
                palette_open: true,
                ..on_screen(Focus::Nowhere)
            },
            Context {
                popover_focused: true,
                ..on_screen(Focus::Canvas)
            },
            Context {
                document_on_screen: false,
                ..on_screen(Focus::Nowhere)
            },
        ] {
            for nav in EVERY_NAV {
                assert!(!takes(nav, context), "{nav:?} {context:?}");
            }
        }
    }

    /// #898: the arrows move a selection only where they would scroll; a
    /// focused control, a text field, a popover, the palette and another
    /// screen keep them.
    #[test]
    fn only_the_canvas_or_no_focus_lets_an_arrow_move_the_selection() {
        assert!(nudges(on_screen(Focus::Canvas)));
        assert!(nudges(on_screen(Focus::Nowhere)));
        for context in [
            on_screen(Focus::Control),
            on_screen(Focus::Keyed),
            Context {
                palette_open: true,
                ..on_screen(Focus::Canvas)
            },
            Context {
                popover_focused: true,
                ..on_screen(Focus::Canvas)
            },
            Context {
                document_on_screen: false,
                ..on_screen(Focus::Canvas)
            },
        ] {
            assert!(!nudges(context), "{context:?}");
        }
    }

    #[test]
    fn a_page_is_most_of_a_viewport_and_a_line_a_tenth_of_one() {
        assert_eq!(step(Nav::PageDown, 800.0), Some(720.0));
        assert_eq!(step(Nav::PageUp, 800.0), Some(-720.0));
        assert_eq!(step(Nav::LineDown, 800.0), Some(80.0));
        assert_eq!(step(Nav::LineUp, 800.0), Some(-80.0));
        assert_eq!(step(Nav::Right, 800.0), Some(80.0));
        assert_eq!(step(Nav::Left, 800.0), Some(-80.0));
    }

    #[test]
    fn a_line_is_never_too_small_to_see() {
        assert_eq!(step(Nav::LineDown, 100.0), Some(LINE_MINIMUM));
    }

    #[test]
    fn end_goes_to_the_top_of_the_last_page_and_then_to_the_end_of_it() {
        // Three pages; the last one starts at 2000 and the view stops at 2600.
        assert_eq!(end_target(0.0, 2000.0, 2600.0), 2000.0);
        assert_eq!(end_target(1999.0, 2000.0, 2600.0), 2000.0);
        assert_eq!(end_target(2000.0, 2000.0, 2600.0), 2600.0);
        assert_eq!(end_target(2300.0, 2000.0, 2600.0), 2600.0);
    }

    /// One page: its top is where the view already is.
    #[test]
    fn end_on_a_one_page_document_goes_straight_to_its_end() {
        assert_eq!(end_target(0.0, 0.0, 900.0), 900.0);
    }

    /// A last page shorter than the viewport cannot be scrolled to its top.
    #[test]
    fn end_never_asks_for_more_than_the_view_can_scroll() {
        assert_eq!(end_target(0.0, 2000.0, 1700.0), 1700.0);
        assert_eq!(end_target(1700.0, 2000.0, 1700.0), 1700.0);
    }

    #[test]
    fn home_and_end_go_to_a_place_not_by_a_step() {
        assert_eq!(step(Nav::FirstPage, 800.0), None);
        assert_eq!(step(Nav::LastPage, 800.0), None);
        assert_eq!(step(Nav::NextPage, 800.0), None);
        assert_eq!(step(Nav::PreviousPage, 800.0), None);
    }
}
