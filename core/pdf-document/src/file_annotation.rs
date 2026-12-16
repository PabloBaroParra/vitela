//! Where the comments the opened file already carried came from (comments
//! panel spec §5.2, "own it once").
//!
//! On open, `pdf_save` lifts every comment thread of the file into the
//! [`crate::AnnotationSet`], so a file comment is edited, replied to,
//! resolved, locked and removed like one the session made. What the model
//! cannot hold is the rest of the file's dictionary: its `/AP`, its colour,
//! its exact `/QuadPoints`, its popup, keys of other editors. So each lifted
//! annotation is paired here with the object it came from and with the value
//! it was lifted as. A save writes that object back **in place**, touching
//! only the keys whose model value differs from [`FileAnnotation::lifted`];
//! an annotation that still equals it is not written at all.
//!
//! The record never changes after open. An entry whose annotation the set no
//! longer holds is a file comment the session removed, which is how a save
//! knows to take it out of its page's `/Annots`.

use std::collections::BTreeMap;

use crate::annotation::{Annotation, AnnotationId};

/// An indirect object of the opened file: its number and generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileObjectId {
    pub number: u32,
    pub generation: u16,
}

/// One annotation lifted from the opened file.
#[derive(Debug, Clone, PartialEq)]
pub struct FileAnnotation {
    /// The annotation's own object in the opened file.
    pub object: FileObjectId,
    /// The file's `/Subtype` for it (`Highlight`, `Text`, `FreeText`, ...).
    /// A root keeps it in its kind as well; a reply's kind has no room for
    /// it, and a free-text reply draws its own words (`/AP`), so its text
    /// cannot be retyped.
    pub subtype: String,
    /// The annotation as it was lifted. A save writes back only what the
    /// live annotation changed against it.
    pub lifted: Annotation,
    /// `/M`, or `/CreationDate` without one, exactly as the file wrote it —
    /// shown while the annotation keeps the dates it was lifted with.
    pub date: Option<String>,
}

/// Every annotation lifted from the opened file, by id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileAnnotations {
    entries: BTreeMap<AnnotationId, FileAnnotation>,
    certified_unchangeable: bool,
}

impl FileAnnotations {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `entry` under its lifted annotation's id.
    pub fn insert(&mut self, entry: FileAnnotation) {
        self.entries.insert(entry.lifted.id, entry);
    }

    pub fn get(&self, id: AnnotationId) -> Option<&FileAnnotation> {
        self.entries.get(&id)
    }

    /// Records whether the opened file is certified with a DocMDP
    /// permission that allows no annotation change (ISO 32000-1 §12.8.2.2,
    /// `/P` 1 or 2): its comments are then not to be edited or removed.
    pub fn set_certified_unchangeable(&mut self, unchangeable: bool) {
        self.certified_unchangeable = unchangeable;
    }

    /// Whether the opened file's certification forbids changing the
    /// annotations it carries ([`Self::set_certified_unchangeable`]).
    pub fn certified_unchangeable(&self) -> bool {
        self.certified_unchangeable
    }

    /// Whether annotation `id` came from the opened file.
    pub fn contains(&self, id: AnnotationId) -> bool {
        self.entries.contains_key(&id)
    }

    /// Every entry, in id order.
    pub fn iter(&self) -> impl Iterator<Item = &FileAnnotation> {
        self.entries.values()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// One past the highest id recorded here, or `0` when empty.
    pub(crate) fn id_floor(&self) -> u64 {
        self.entries
            .keys()
            .next_back()
            .map_or(0, |id| id.0.saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{AnnotationKind, CommentMeta, Rect};
    use crate::document::PageId;

    fn entry(id: u64, number: u32) -> FileAnnotation {
        FileAnnotation {
            object: FileObjectId {
                number,
                generation: 0,
            },
            subtype: "Text".to_string(),
            lifted: Annotation {
                id: AnnotationId(id),
                page: PageId(0),
                kind: AnnotationKind::FileComment {
                    subtype: "Text".to_string(),
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 20.0,
                        height: 20.0,
                    },
                    contents: "Hi".to_string(),
                    meta: CommentMeta::default(),
                },
            },
            date: None,
        }
    }

    #[test]
    fn an_entry_is_found_by_its_lifted_id() {
        let mut file = FileAnnotations::new();
        file.insert(entry(3, 12));

        assert!(file.contains(AnnotationId(3)));
        assert_eq!(
            file.get(AnnotationId(3)).map(|entry| entry.object.number),
            Some(12)
        );
        assert!(!file.contains(AnnotationId(4)));
    }

    #[test]
    fn the_id_floor_is_one_past_the_highest_id() {
        let mut file = FileAnnotations::new();
        assert_eq!(file.id_floor(), 0);

        file.insert(entry(5, 1));
        file.insert(entry(2, 2));

        assert_eq!(file.id_floor(), 6);
    }
}
