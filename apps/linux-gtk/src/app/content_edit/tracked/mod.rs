//! Items of an open document kept hold of while it is edited, undone, redone
//! and saved: the groups (`super::groups`, #940) and the locks
//! (`super::locks`, #942). Both name page items, whose ids are good only for
//! one base and one queue, so both are followed by the same machinery.
//!
//! It is session state, never written to the PDF, and no undo step.
//!
//! - [`model`] is which items each set holds, however their ids change.
//! - [`follow`] keeps that true across edits, undo and redo, and saves.
//! - [`items`] turns a selection into the keys the sets are made of.

mod follow;
mod items;
mod model;

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

pub(crate) use follow::{found_keys, note_edits, restore_saved, take_saved, watch};
pub(crate) use items::{add_missing, all_of, keys, page_of, placed, shows, subset};
pub(crate) use model::{Key, Kind, Tracked};
