//! Items of an open document kept hold of while it is edited, undone, redone
//! and saved: the groups (`super::groups`, #940) and the locks
//! (`super::locks`, #942). The machinery is `pdf_save::tracked`'s, shared by
//! every shell; [`follow`] lends it this one's session.

mod follow;

#[cfg(test)]
pub(crate) mod testing;

pub(crate) use follow::{note_edits, restore_saved, take_saved, watch};
pub(crate) use pdf_save::tracked::{
    add_missing, all_of, found_keys, item_count, keys, page_of, placed, shows, subset, Key, Kind,
    Tracked, View,
};
