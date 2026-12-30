//! GTK annotation toolbar, the two-step placement gesture behind it, and the
//! adapter from those UI actions to the undoable `pdf-annotate` command
//! surface.
//!
//! Creating an annotation takes two steps: arm a tool on the toolbar, then
//! draw it on a page. The drag half is driven from `selection`, which owns the
//! per-page gesture — an armed tool claims the drag that would otherwise
//! select text.
//!
//! Split by responsibility rather than by size:
//!
//! - [`toolbar`] builds the controls, wires their shortcuts, and owns every
//!   rule about when a control is sensitive.
//! - [`command`] is the single door to the document's undoable `EditLog`.
//!   Every mutation goes through it, so the annotate-permission refusal lives
//!   in exactly one place.
//! - [`builder`] turns a finished gesture into an `Annotation`.
//! - [`geometry`] is the pointer maths — pure functions over rects and points,
//!   with no GTK and no session state.
//! - [`gesture`] runs the press/move/release lifecycles.
//! - [`note`] asks for a sticky note's text before it is recorded, and
//!   [`tooltip`] shows that text again when the pointer rests on the note.
//! - [`freetext`] asks for a text box's text (and retypes one later), and
//!   refuses what Helvetica cannot show.
//! - [`duplicate`] is Ctrl+D: an offset copy of the selection, one undo step.
//! - [`appearance`] is the card with the selected annotation's look.
//! - [`edit`] and [`style`] implement the operations on an existing selection.
//! - [`recent_colors`] is the pure list behind the "Recent colours" menu.
//! - [`smoothing`] is the pure "Smooth strokes" maths for a freehand ink
//!   stroke, applied by [`builder`].

mod appearance;
mod builder;
pub(crate) mod command;
mod duplicate;
mod edit;
mod freetext;
mod geometry;
mod gesture;
pub(crate) mod menu;
mod note;
pub(crate) mod recent_colors;
mod restack;
mod smoothing;
mod style;
mod toolbar;
mod tooltip;

#[cfg(test)]
mod keep_tool_tests;
#[cfg(test)]
mod test_support;

pub(crate) use appearance::{font_label, name_control, narrow_list, release_focus, AppearanceCard};
pub(crate) use builder::{
    placement_preview, stamp_from_image_bytes, DEFAULT_MARKUP_COLOR, MARKUP_PRESETS,
};
pub(crate) use command::connect_history_shortcuts;
pub(crate) use duplicate::{duplicate, duplicate_by as duplicate_moved, shifted};
pub(crate) use edit::nudge_selection as nudge;
pub(crate) use geometry::{bounds, note_icon_rect};
pub(crate) use gesture::{
    begin_annotation_drag, begin_placement, drag_preview, extend_annotation_drag, extend_placement,
    finish_annotation_drag, finish_placement, grid_placement, select_at,
};
pub(crate) use note::{prompt_for_note_at, prompt_for_note_on_selection};
pub(crate) use recent_colors::{color_hex, RecentColors};
#[cfg(test)]
pub(crate) use restack::refusal_keys as restack_refusal_keys;
pub(crate) use restack::restack;
pub(crate) use style::{
    choose_color, color_swatch, paint_color_chip, remember_recent_color, show_recent_colors,
};
pub(crate) use toolbar::{
    add_annotation_toolbar, connect_annotation_toolbar, connect_delete_shortcut, disarm,
    markup_text_selection, release_tool, text_input_has_focus, update_annotation_controls,
};
pub(crate) use tooltip::note_tooltip;

/// Reported when the selected annotation is gone by the time the operation
/// acting on it runs.
///
/// Shared rather than duplicated: the toolbar edits and the direct-manipulation
/// drag can both outlive the annotation they name, and a user who hits the race
/// from either direction should be told the same thing.
const SELECTION_GONE: &str = "annotate-selection-gone";
