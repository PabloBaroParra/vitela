//! The comments the opened file carried, made editable (comments panel spec
//! §5.2, phase 2): lifted into the model on open, written back in place on
//! save.
//!
//! ## Lift
//!
//! [`lift`] reads every base page's comments (`pdf_manip`'s
//! `LopdfDocument::comments`) and threads them with the rules
//! [`crate::comment_threads`] reads them by (spec §4). Every thread root
//! becomes an [`AnnotationKind::FileComment`], every reply an
//! [`AnnotationKind::Reply`] and every review state an
//! [`AnnotationKind::ReviewState`], each with a fresh id and a
//! [`FileAnnotation`] naming its object. What threads nothing — a link, a
//! widget, a highlight without text, a `/RT /Group` member, a `/Marked`
//! state — is not lifted and stays in the file as it always did. Neither is a
//! comment written inline in `/Annots`: with no object of its own there is
//! nothing to write it back into, and no `/IRT` can name it. Nor one whose
//! `/Annots` entry names an object that is only a reference to another: a
//! save writes a lifted comment back into the object its entry names. An
//! object a malformed file lists twice, on one page or on two, is lifted
//! once, where it is first listed.
//!
//! A textless highlight that someone replied to is not lifted either: the
//! reply reads as a root of its own (spec §4's orphan rule) and is lifted as
//! one, keeping its `/IRT` in the file.
//!
//! Imported PDFs' comments are not lifted (yet): they stay read-only, read
//! from their source by [`crate::comment_threads`].
//!
//! ## Own it once
//!
//! A lifted annotation keeps its object. A save never appends it to
//! `/Annots` — it is already there — and writes it only when it differs
//! from [`FileAnnotation::lifted`], and then only the keys that differ
//! ([`edited`]): `/AP`, `/C`, `/QuadPoints`, its popup and keys of other
//! editors stay as the file had them. An untouched one costs nothing: an
//! incremental save writes neither it nor its page. One the session removed
//! is taken out of every page's `/Annots` that lists it, with every
//! annotation whose `/IRT` or `/Parent` named it and the pop-up its
//! `/Popup` names when that really is its own (a `/Popup` whose `/Parent`
//! is the comment). An annotation the model still holds never leaves with
//! it.
//!
//! Lifted annotations are drawn by the page render from their own
//! dictionaries — never by a shell's overlay, which knows no `FileComment`
//! and draws no reply or state — so a preview keeps them too
//! (`crate::save_preview`, `crate::session_preview`).

use std::collections::{HashMap, HashSet};

use lopdf::{Dictionary, Object, ObjectId};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, CommentMeta, Document, FileAnnotation,
    FileAnnotations, FileObjectId, PageId, PageOrigin, ReviewStatus,
};
use pdf_manip::{LopdfDocument, PdfComment};

use crate::comments::{file_meta, review_status, thread_roots};
use crate::error::SaveError;

/// Lifts the comment threads of `base`'s pages into `document` — one just
/// built from `base`, whose pages are still the file's own.
///
/// Records, too, whether the file's certification forbids changing them
/// (`crate::check_file_comment_edit`).
pub(crate) fn lift(base: &LopdfDocument, document: &mut Document) {
    document
        .file_annotations
        .set_certified_unchangeable(matches!(
            pdf_manip::certification_permission(base),
            Some(1 | 2)
        ));
    let file = base.comments();
    let raw = base.as_lopdf();
    let mut next = document.next_annotation_id().0;
    let pages: Vec<(PageId, usize)> = document
        .pages
        .iter()
        .filter_map(|page| match page.origin {
            PageOrigin::Base { page_index } => Some((page.id, page_index as usize)),
            _ => None,
        })
        .collect();
    // Every object met so far, on any page: one listed twice, or on two
    // pages, is lifted where it is first listed and nowhere else.
    let mut seen: HashSet<ObjectId> = HashSet::new();
    for (page, index) in pages {
        let Some(entries) = file.get(index) else {
            continue;
        };
        let liftable: Vec<bool> = entries
            .iter()
            .map(|entry| {
                entry.object.is_some_and(|object| {
                    // A save writes a lifted comment back into its own
                    // object, so one that is only a reference to another
                    // stays the file's, read-only.
                    let own = matches!(raw.objects.get(&object), Some(Object::Dictionary(_)));
                    seen.insert(object) && own
                })
            })
            .collect();
        for entry in lift_page(page, entries, &liftable, &mut next) {
            document.annotations.insert(entry.lifted.clone());
            document.file_annotations.insert(entry);
        }
    }
}

/// What an entry of a page is lifted as.
enum Role {
    Root,
    Reply,
    State(ReviewStatus),
}

/// The annotations `entries` — one page's comments, in `/Annots` order —
/// lift as. Only an entry `liftable` marks is lifted; a child is lifted only
/// with its root.
fn lift_page(
    page: PageId,
    entries: &[PdfComment],
    liftable: &[bool],
    next: &mut u64,
) -> Vec<FileAnnotation> {
    // An `/IRT` names an object, which a page may list twice: it names the
    // first listing, the one that can be lifted.
    let mut by_object: HashMap<ObjectId, usize> = HashMap::new();
    for (at, entry) in entries.iter().enumerate() {
        if let Some(object) = entry.object {
            by_object.entry(object).or_insert(at);
        }
    }
    let parent = |at: usize| by_object.get(&entries[at].in_reply_to?).copied();
    let has_text = |at: usize| !entries[at].contents.trim().is_empty();
    let is_state = |at: usize| entries[at].state_model.is_some();
    let roots = thread_roots(
        entries.len(),
        parent,
        |at| has_text(at) && !is_state(at),
        |at| !entries[at].grouped,
    );
    let role = |at: usize| -> Option<Role> {
        if !liftable[at] {
            return None;
        }
        let root = roots[at]?;
        if root == at {
            return Some(Role::Root);
        }
        if !liftable[root] {
            return None;
        }
        if is_state(at) {
            let entry = &entries[at];
            review_status(entry.state_model.as_deref(), entry.state.as_deref()).map(Role::State)
        } else if has_text(at) {
            Some(Role::Reply)
        } else {
            None
        }
    };
    let roles: Vec<Option<Role>> = (0..entries.len()).map(role).collect();
    // Ids in `/Annots` order, before any kind is built: a child may come
    // before the parent it names.
    let ids: Vec<Option<AnnotationId>> = roles
        .iter()
        .map(|role| {
            role.as_ref().map(|_| {
                let id = AnnotationId(*next);
                *next += 1;
                id
            })
        })
        .collect();
    // A reply's parent is the nearest lifted entry up its `/IRT` chain —
    // the textless child between it and its root is not lifted.
    let lifted_parent = |at: usize| -> Option<AnnotationId> {
        let mut seen = HashSet::from([at]);
        let mut up = parent(at);
        while let Some(entry) = up {
            if !seen.insert(entry) {
                break;
            }
            if let Some(id) = ids[entry] {
                return Some(id);
            }
            up = parent(entry);
        }
        None
    };
    let mut lifted = Vec::new();
    for (at, role) in roles.iter().enumerate() {
        let (Some(role), Some(id), Some(object)) = (role, ids[at], entries[at].object) else {
            continue;
        };
        let entry = &entries[at];
        let meta = file_meta(entry);
        let root_id = roots[at].and_then(|root| ids[root]);
        let kind = match role {
            Role::Root => AnnotationKind::FileComment {
                subtype: entry.subtype.clone(),
                rect: entry.rect,
                contents: entry.contents.clone(),
                meta,
            },
            Role::Reply => {
                let Some(parent) = lifted_parent(at).or(root_id) else {
                    continue;
                };
                AnnotationKind::Reply {
                    parent,
                    contents: entry.contents.clone(),
                    meta,
                }
            }
            Role::State(status) => {
                let Some(parent) = root_id else {
                    continue;
                };
                AnnotationKind::ReviewState {
                    parent,
                    status: *status,
                    meta,
                }
            }
        };
        lifted.push(FileAnnotation {
            object: file_object(object),
            subtype: entry.subtype.clone(),
            lifted: Annotation { id, page, kind },
            date: entry.date.clone(),
        });
    }
    lifted
}

fn file_object((number, generation): ObjectId) -> FileObjectId {
    FileObjectId { number, generation }
}

fn object_id(object: FileObjectId) -> ObjectId {
    (object.number, object.generation)
}

/// Where the lifted annotations live in the document a save is writing, and
/// which `/Annots` entries leave with the ones the session removed.
#[derive(Debug, Default)]
pub(crate) struct LiftedObjects {
    /// Each lifted annotation the model still holds, by its object in the
    /// written document.
    objects: HashMap<AnnotationId, ObjectId>,
    /// The `/Annots` entries to drop, on every page that lists one.
    removed: HashSet<ObjectId>,
    /// The pages whose `/Annots` list an entry of `removed`.
    pages: Vec<PageId>,
}

impl LiftedObjects {
    /// Resolves `document`'s lifted annotations in `written`: the document a
    /// save writes, built from `base` — `base` itself for an incremental
    /// save, its replay for a rewrite. `page_objects` maps each page of
    /// `document` to its object in `written`.
    ///
    /// A rewrite that removes a page renumbers every object
    /// (`pdf_manip::delete_pages`), so a lifted annotation is found by
    /// position: a base page's `/Annots` and its replay's list the same
    /// annotations in the same order.
    pub(crate) fn resolve(
        document: &Document,
        base: &LopdfDocument,
        written: &lopdf::Document,
        page_objects: &HashMap<PageId, ObjectId>,
    ) -> Result<Self, SaveError> {
        let mut resolved = Self::default();
        if document.file_annotations.is_empty() {
            return Ok(resolved);
        }
        let base_pages = base.as_lopdf().get_pages();
        let mut renumbered: HashMap<ObjectId, ObjectId> = HashMap::new();
        for page in &document.pages {
            let PageOrigin::Base { page_index } = page.origin else {
                continue;
            };
            let (Some(&from), Some(&to)) = (
                base_pages.get(&(page_index + 1)),
                page_objects.get(&page.id),
            ) else {
                continue;
            };
            let before = annots(base.as_lopdf(), from);
            let after = annots(written, to);
            for (before, after) in before.iter().zip(&after) {
                let (Ok(before), Ok(after)) = (before.as_reference(), after.as_reference()) else {
                    continue;
                };
                renumbered.insert(before, after);
            }
        }

        for entry in document.file_annotations.iter() {
            let id = entry.lifted.id;
            let Some(&object) = renumbered.get(&object_id(entry.object)) else {
                if document.annotations.get(id).is_some()
                    && page_objects.contains_key(&entry.lifted.page)
                {
                    return Err(SaveError::InvalidSaveRequest(
                        "a comment the file carried is no longer listed on its page",
                    ));
                }
                continue;
            };
            if document.annotations.get(id).is_some() {
                resolved.objects.insert(id, object);
            } else {
                resolved.removed.insert(object);
            }
        }
        if resolved.removed.is_empty() {
            return Ok(resolved);
        }

        let kept: HashSet<ObjectId> = resolved.objects.values().copied().collect();
        let mut listed: Vec<(PageId, Vec<ObjectId>)> = page_objects
            .iter()
            .map(|(&page, &object)| (page, listed_objects(written, object)))
            .collect();
        listed.sort_by_key(|(page, _)| *page);
        take_along(written, &listed, &mut resolved.removed, &kept);
        let removed = &resolved.removed;
        resolved.pages = listed
            .into_iter()
            .filter(|(_, entries)| entries.iter().any(|entry| removed.contains(entry)))
            .map(|(page, _)| page)
            .collect();
        Ok(resolved)
    }

    /// The object lifted annotation `id` is written as, when it is one.
    pub(crate) fn object(&self, id: AnnotationId) -> Option<ObjectId> {
        self.objects.get(&id).copied()
    }

    /// Whether `/Annots` entry `entry` leaves its page.
    pub(crate) fn is_removed(&self, entry: ObjectId) -> bool {
        self.removed.contains(&entry)
    }

    /// The pages whose `/Annots` lose an entry.
    pub(crate) fn pages_with_removals(&self) -> impl Iterator<Item = PageId> + '_ {
        self.pages.iter().copied()
    }
}

/// The objects the `/Annots` of `page` list.
fn listed_objects(doc: &lopdf::Document, page: ObjectId) -> Vec<ObjectId> {
    annots(doc, page)
        .iter()
        .filter_map(|entry| entry.as_reference().ok())
        .collect()
}

/// Adds to `removed` what leaves with it, on whichever page lists it:
/// whatever names one of them as `/IRT` or `/Parent` (children the model did
/// not lift, such as a `/Marked` state or a `/RT /Group` member, and its
/// pop-up), and the pop-up its `/Popup` names, to a fixed point. `kept`, the
/// lifted annotations the model still holds, stay, whatever they name or
/// whatever names them.
fn take_along(
    doc: &lopdf::Document,
    listed: &[(PageId, Vec<ObjectId>)],
    removed: &mut HashSet<ObjectId>,
    kept: &HashSet<ObjectId>,
) {
    loop {
        let before = removed.len();
        for entry in listed.iter().flat_map(|(_, entries)| entries) {
            if removed.contains(entry) || kept.contains(entry) {
                continue;
            }
            let Ok(dict) = doc.get_dictionary(*entry) else {
                continue;
            };
            let names_removed = [b"IRT".as_slice(), b"Parent"].iter().any(|key| {
                dict.get(key)
                    .and_then(Object::as_reference)
                    .is_ok_and(|named| removed.contains(&named))
            });
            if names_removed {
                removed.insert(*entry);
            }
        }
        let popups: Vec<ObjectId> = removed
            .iter()
            .filter_map(|&id| owned_popup(doc, id))
            .filter(|popup| !kept.contains(popup))
            .collect();
        removed.extend(popups);
        if removed.len() == before {
            break;
        }
    }
}

/// The objects of `base` a save of `document` leaves out: the comments the
/// session removed and what goes with them ([`take_along`]).
pub(crate) fn leaving(document: &Document, base: &LopdfDocument) -> HashSet<ObjectId> {
    let pages = base.as_lopdf().get_pages();
    let listed: Vec<(PageId, Vec<ObjectId>)> = document
        .pages
        .iter()
        .filter_map(|page| match page.origin {
            PageOrigin::Base { page_index } => Some((
                page.id,
                listed_objects(base.as_lopdf(), *pages.get(&(page_index + 1))?),
            )),
            _ => None,
        })
        .collect();
    let present: HashSet<ObjectId> = listed.iter().flat_map(|(_, ids)| ids).copied().collect();
    let (mut kept, mut removed) = (HashSet::new(), HashSet::new());
    for entry in document.file_annotations.iter() {
        let object = object_id(entry.object);
        if !present.contains(&object) {
            continue;
        }
        let held = document.annotations.get(entry.lifted.id).is_some();
        if held { &mut kept } else { &mut removed }.insert(object);
    }
    if removed.is_empty() {
        return removed;
    }
    take_along(base.as_lopdf(), &listed, &mut removed, &kept);
    removed
}

/// The pop-up annotation `id`'s `/Popup` names, when it really is its own:
/// a `/Popup` whose `/Parent` is `id`. Anything else a malformed `/Popup`
/// may name — another comment, an annotation of another subtype, someone
/// else's pop-up — is not taken with it.
fn owned_popup(doc: &lopdf::Document, id: ObjectId) -> Option<ObjectId> {
    let popup = doc
        .get_dictionary(id)
        .ok()?
        .get(b"Popup")
        .ok()?
        .as_reference()
        .ok()?;
    let dict = doc.get_dictionary(popup).ok()?;
    let is_popup = dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|subtype| subtype == b"Popup");
    let parent = dict.get(b"Parent").and_then(Object::as_reference).ok();
    (is_popup && parent == Some(id)).then_some(popup)
}

/// Whether a save has anything of the lifted annotations to write: one the
/// session removed or changed. `false` keeps a save from touching them.
pub(crate) fn has_changes(document: &Document) -> bool {
    document
        .file_annotations
        .iter()
        .any(|entry| document.annotations.get(entry.lifted.id) != Some(&entry.lifted))
}

/// Only the lifted annotations of `document`'s set, in paint order.
pub(crate) fn lifted_only(document: &Document) -> pdf_document::AnnotationSet {
    let mut set = pdf_document::AnnotationSet::new();
    for annotation in document.annotations.iter() {
        if document.file_annotations.contains(annotation.id) {
            set.insert(annotation.clone());
        }
    }
    set
}

fn annots(doc: &lopdf::Document, page: ObjectId) -> Vec<Object> {
    let Some(mut value) = doc
        .get_dictionary(page)
        .ok()
        .and_then(|page| page.get(b"Annots").ok())
    else {
        return Vec::new();
    };
    for _ in 0..32 {
        match value {
            Object::Reference(id) => match doc.get_object(*id) {
                Ok(object) => value = object,
                Err(_) => return Vec::new(),
            },
            Object::Array(entries) => return entries.clone(),
            _ => return Vec::new(),
        }
    }
    Vec::new()
}

/// `/F` bits 8 (`Locked`) and 10 (`LockedContents`).
const FLAGS_LOCKED: i64 = (1 << 7) | (1 << 9);

/// `dict`, the file's own dictionary for an annotation lifted as `lifted`,
/// with only what `current` changed written over it.
///
/// A new text drops `/RC`: that is the rich-text form of `/Contents`, which
/// viewers such as Acrobat show in its place, so keeping it would keep
/// showing the old words.
pub(crate) fn edited(
    mut dict: Dictionary,
    lifted: &Annotation,
    current: &Annotation,
) -> Dictionary {
    match (&lifted.kind, &current.kind) {
        (
            AnnotationKind::FileComment { contents: was, .. },
            AnnotationKind::FileComment { contents: now, .. },
        )
        | (
            AnnotationKind::Reply { contents: was, .. },
            AnnotationKind::Reply { contents: now, .. },
        ) if was != now => {
            dict.set("Contents", pdf_manip::pdf_text_string_object(now));
            dict.remove(b"RC");
        }
        (
            AnnotationKind::ReviewState { status: was, .. },
            AnnotationKind::ReviewState { status: now, .. },
        ) if was != now => {
            dict.set("State", crate::annotations::review_state_name(*now));
        }
        _ => {}
    }
    if let (Some(was), Some(now)) = (lifted.kind.comment_meta(), current.kind.comment_meta()) {
        edit_meta(&mut dict, was, now);
    }
    dict
}

fn edit_meta(dict: &mut Dictionary, was: &CommentMeta, now: &CommentMeta) {
    let text = |dict: &mut Dictionary, key: &str, value: &Option<String>| match value {
        Some(value) => dict.set(key, pdf_manip::pdf_text_string_object(value)),
        None => {
            dict.remove(key.as_bytes());
        }
    };
    let date = |dict: &mut Dictionary, key: &str, value: &Option<pdf_document::PdfDate>| match value
    {
        Some(value) => dict.set(key, Object::string_literal(value.to_pdf_string())),
        None => {
            dict.remove(key.as_bytes());
        }
    };
    if was.author != now.author {
        text(dict, "T", &now.author);
    }
    if was.name != now.name {
        text(dict, "NM", &now.name);
    }
    if was.created != now.created {
        date(dict, "CreationDate", &now.created);
    }
    if was.modified != now.modified {
        date(dict, "M", &now.modified);
    }
    if was.locked != now.locked {
        let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
        let flags = if now.locked {
            flags | FLAGS_LOCKED
        } else {
            flags & !FLAGS_LOCKED
        };
        dict.set("F", flags);
    }
}

/// The date a comment list shows for lifted annotation `annotation`: the
/// file's own string while its dates are the ones it was lifted with.
pub(crate) fn shown_date(file: &FileAnnotations, annotation: &Annotation) -> Option<String> {
    let entry = file.get(annotation.id)?;
    let meta = annotation.kind.comment_meta();
    if meta == entry.lifted.kind.comment_meta() {
        return entry.date.clone();
    }
    let meta = meta?;
    meta.modified
        .or(meta.created)
        .map(|date| date.to_pdf_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;
    use pdf_document::Rect;

    fn rect() -> Rect {
        Rect {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        }
    }

    fn comment(object: u32, contents: &str, in_reply_to: Option<u32>) -> PdfComment {
        PdfComment {
            subtype: "Text".to_string(),
            rect: rect(),
            contents: contents.to_string(),
            author: None,
            date: None,
            object: Some((object, 0)),
            popup: None,
            in_reply_to: in_reply_to.map(|parent| (parent, 0)),
            grouped: false,
            name: None,
            created: None,
            modified: None,
            state_model: None,
            state: None,
            locked: false,
            color: None,
        }
    }

    /// Every entry with an object of its own marked liftable, as `lift`
    /// marks a page whose entries are each listed once.
    fn all(entries: &[PdfComment]) -> Vec<bool> {
        entries.iter().map(|entry| entry.object.is_some()).collect()
    }

    fn kinds(lifted: &[FileAnnotation]) -> Vec<(u64, &str, Option<u64>)> {
        lifted
            .iter()
            .map(|entry| {
                let annotation = &entry.lifted;
                let name = match &annotation.kind {
                    AnnotationKind::FileComment { .. } => "root",
                    AnnotationKind::Reply { .. } => "reply",
                    AnnotationKind::ReviewState { .. } => "state",
                    _ => "other",
                };
                (
                    annotation.id.0,
                    name,
                    annotation.kind.comment_parent().map(|parent| parent.0),
                )
            })
            .collect()
    }

    #[test]
    fn a_reply_listed_before_its_root_still_names_it() {
        let entries = [comment(2, "Reply", Some(1)), comment(1, "Root", None)];

        let lifted = lift_page(PageId(0), &entries, &all(&entries), &mut 10);

        assert_eq!(
            kinds(&lifted),
            vec![(10, "reply", Some(11)), (11, "root", None)]
        );
    }

    /// The open point of spec §5.2: a reply to a highlight without text is
    /// a root of its own (spec §4), and the textless highlight stays an
    /// ordinary annotation of the file.
    #[test]
    fn a_reply_to_a_textless_annotation_is_lifted_as_a_root_and_its_parent_is_not() {
        let mut plain = comment(1, "", None);
        plain.subtype = "Highlight".to_string();
        let entries = [plain, comment(2, "Orphan", Some(1))];

        let lifted = lift_page(PageId(0), &entries, &all(&entries), &mut 0);

        assert_eq!(kinds(&lifted), vec![(0, "root", None)]);
        assert_eq!(lifted[0].object.number, 2);
    }

    #[test]
    fn grouped_marked_and_inline_entries_are_not_lifted() {
        let mut grouped = comment(2, "Grouped", Some(1));
        grouped.grouped = true;
        let mut marked = comment(3, "", Some(1));
        marked.state_model = Some("Marked".to_string());
        marked.state = Some("Marked".to_string());
        let mut inline = comment(0, "Inline", None);
        inline.object = None;
        let entries = [comment(1, "Root", None), grouped, marked, inline];

        let lifted = lift_page(PageId(0), &entries, &all(&entries), &mut 0);

        assert_eq!(kinds(&lifted), vec![(0, "root", None)]);
    }

    #[test]
    fn a_reply_to_a_reply_names_the_reply_and_a_state_names_the_root() {
        let mut state = comment(4, "", Some(2));
        state.state_model = Some("Review".to_string());
        state.state = Some("Accepted".to_string());
        let entries = [
            comment(1, "Root", None),
            comment(2, "Reply", Some(1)),
            comment(3, "Reply to reply", Some(2)),
            state,
        ];

        let lifted = lift_page(PageId(0), &entries, &all(&entries), &mut 0);

        assert_eq!(
            kinds(&lifted),
            vec![
                (0, "root", None),
                (1, "reply", Some(0)),
                (2, "reply", Some(1)),
                (3, "state", Some(0)),
            ]
        );
    }

    #[test]
    fn an_unchanged_annotation_edits_nothing_and_a_change_touches_only_its_key() {
        let lifted = Annotation {
            id: AnnotationId(0),
            page: PageId(0),
            kind: AnnotationKind::FileComment {
                subtype: "Text".to_string(),
                rect: rect(),
                contents: "Before".to_string(),
                meta: CommentMeta {
                    author: Some("Ana".to_string()),
                    locked: true,
                    ..CommentMeta::default()
                },
            },
        };
        let original = dictionary! {
            "Subtype" => "Text",
            "Contents" => Object::string_literal("Before"),
            "T" => Object::string_literal("Ana"),
            "F" => 4 | 128,
            "Custom" => 1,
        };

        assert_eq!(edited(original.clone(), &lifted, &lifted), original);

        let mut current = lifted.clone();
        if let AnnotationKind::FileComment { meta, .. } = &mut current.kind {
            meta.locked = false;
            meta.author = None;
        }
        let after = edited(original.clone(), &lifted, &current);
        assert_eq!(
            after.get(b"F").unwrap().as_i64().unwrap(),
            4,
            "both lock bits clear"
        );
        assert!(after.get(b"T").is_err());
        assert_eq!(
            after.get(b"Custom").unwrap(),
            original.get(b"Custom").unwrap()
        );
        assert_eq!(
            after.get(b"Contents").unwrap(),
            original.get(b"Contents").unwrap()
        );
    }
}
