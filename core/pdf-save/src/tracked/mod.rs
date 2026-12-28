//! Items of an open document kept hold of while it is edited, undone, redone
//! and saved: groups (#940) and locks (#942). Both name page items, whose ids
//! are good only for one base and one queue, so both are followed by the same
//! machinery.
//!
//! It is session state, never written to the PDF, and no undo step. A shell
//! keeps one [`Tracked`] beside its [`crate::Checkpoints`], lends both through
//! [`TrackedSession`], and starts a fresh one whenever it opens a file.
//!
//! - [`model`] is which items each set holds, however their ids change.
//! - [`follow`] keeps that true across edits, undo and redo, and saves.
//! - [`items`] turns a selection into the keys the sets are made of.
//! - [`view`] reads the groups off a page.

mod follow;
mod items;
mod model;
mod view;

#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod tests;

pub use follow::{found_keys, restore_saved, take_saved, watch, Saved, TrackedSession, Watch};
pub use items::{add_missing, all_of, item_count, keys, page_of, placed, shows, subset, Placed};
pub use model::{Key, Kind, Tracked};
pub use view::View;
