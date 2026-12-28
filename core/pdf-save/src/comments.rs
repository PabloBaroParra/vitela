//! The comment list a boundary shows: the comments the file already carries
//! and the notes this session added, merged in page order (T-235, from
//! `pdf-ffi`'s `comments()`).
//!
//! Lives here because it reads all three places a page's comments can come
//! from: the opened file (`base`), the PDFs imported into the session (the
//! [`ImportedSourceRegistry`]) and the session's own `AnnotationSet`.
//!
//! The opened file's comment threads were lifted into the `AnnotationSet` on
//! open (`crate::file_comments`), so they come out of the model with the ids
//! an edit names. What was not lifted — an imported PDF's comments, a
//! comment written inline in `/Annots` — is read straight from its file and
//! comes out read-only, without an id.
//!
//! [`comment_threads`] is the threaded view of the same sources (comments
//! panel spec §4, §5.5): each root with its replies and its latest review
//! state. [`comments`] stays the flat list its existing callers show, and
//! [`crate::listed_threads`] says which thread each of its rows is part of.

use std::collections::{HashMap, HashSet};

use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Color, CommentMeta, Document, ImportedDocumentId,
    PageOrigin, PdfDate, Rect, ReviewStatus,
};
use pdf_manip::{LopdfDocument, PdfComment};

use crate::bridge::ImportedSources;
use crate::imported_sources::ImportedSourceRegistry;

/// The comments of every PDF the session holds, read once for all the views
/// made of them.
pub(crate) struct FileComments {
    base: Vec<Vec<PdfComment>>,
    imported: HashMap<ImportedDocumentId, Vec<Vec<PdfComment>>>,
}

impl FileComments {
    pub(crate) fn read(base: &LopdfDocument, imported: ImportedSources<'_, '_>) -> Self {
        FileComments {
            base: base.comments(),
            imported: imported
                .pairs()
                .iter()
                .map(|(id, source)| (*id, source.comments()))
                .collect(),
        }
    }

    /// Without those of the opened file a save of `document` leaves out.
    pub(crate) fn kept_in(mut self, document: &Document, base: &LopdfDocument) -> Self {
        let leaving = crate::file_comments::leaving(document, base);
        if !leaving.is_empty() {
            for entries in &mut self.base {
                entries.retain(|entry| entry.object.is_none_or(|id| !leaving.contains(&id)));
            }
        }
        self
    }

    /// Those of the page `origin` names, in `/Annots` order; `None` for a
    /// page that came from no file.
    pub(crate) fn page(&self, origin: &PageOrigin) -> Option<&[PdfComment]> {
        let (pages, page_index) = match origin {
            PageOrigin::Base { page_index } => (&self.base, page_index),
            PageOrigin::Imported { source, page_index } => (self.imported.get(source)?, page_index),
            _ => return None,
        };
        pages.get(*page_index as usize).map(Vec::as_slice)
    }
}

/// One comment, wherever it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    /// Where the comment's page sits now.
    pub page: usize,
    pub rect: Rect,
    pub contents: String,
    /// `None` for a session note, and for a file comment without `/T`.
    pub author: Option<String>,
    /// The file's own date string, unparsed — or, for a lifted comment
    /// whose dates the session changed, its new `/M` (or `/CreationDate`).
    /// `None` for a session note.
    pub date: Option<String>,
    /// The id of the note or the lifted file comment; `None` for a comment
    /// read straight from a file, which is read-only.
    pub annotation: Option<AnnotationId>,
}

/// Every comment in page order: on each page, the ones its source file
/// carries first (in `/Annots` order), then the session's text notes in
/// paint order.
///
/// A comment the opened file carried was lifted into the model on open
/// (`crate::file_comments`) and is listed with its id and its current text;
/// one the session removed is not listed. An imported PDF's comments, and a
/// comment written inline in `/Annots`, are read from their file and listed
/// read-only, without an id.
///
/// Read-only, so it answers however restricted the document is.
pub fn comments(
    document: &Document,
    base: &LopdfDocument,
    imported: &ImportedSourceRegistry,
) -> Vec<Comment> {
    let pairs = imported.pairs();
    comments_of(
        document,
        &FileComments::read(base, ImportedSources::new(&pairs)),
    )
}

/// [`comments`], of files already read.
pub(crate) fn comments_of(document: &Document, files: &FileComments) -> Vec<Comment> {
    let lifted = lifted_by_object(document);
    let held: HashMap<_, _> = document
        .annotations
        .iter()
        .map(|one| (one.id, one))
        .collect();
    let mut listed_lifted = std::collections::HashSet::new();
    let mut result = Vec::new();
    for (position, page) in document.pages.iter().enumerate() {
        let from_file = files.page(&page.origin);
        let is_base = matches!(page.origin, PageOrigin::Base { .. });
        for comment in from_file.into_iter().flatten() {
            let lifted = comment
                .object
                .filter(|_| is_base)
                .and_then(|object| lifted.get(&object));
            let listed = match lifted {
                // Lifted where the file first lists it (`crate::file_comments`):
                // listed there, once, however often the file repeats it.
                Some(&id) => held
                    .get(&id)
                    .filter(|annotation| annotation.page == page.id && listed_lifted.insert(id))
                    .and_then(|annotation| lifted_comment(document, annotation, comment, position)),
                None => Some(Comment {
                    page: position,
                    rect: comment.rect,
                    contents: comment.contents.clone(),
                    author: comment.author.clone(),
                    date: comment.date.clone(),
                    annotation: None,
                }),
            };
            // The file reader also returns textless thread children (review
            // states) for `comment_threads`; this list never showed those.
            result.extend(listed.filter(|comment| !comment.contents.trim().is_empty()));
        }
        result.extend(document.annotations.iter().filter_map(|annotation| {
            if annotation.page != page.id {
                return None;
            }
            let AnnotationKind::TextNote { rect, contents, .. } = &annotation.kind else {
                return None;
            };
            Some(Comment {
                page: position,
                rect: *rect,
                contents: contents.clone(),
                author: None,
                date: None,
                annotation: Some(annotation.id),
            })
        }));
    }
    result
}

/// Each lifted annotation's id, by the base object it was lifted from.
pub(crate) fn lifted_by_object(document: &Document) -> HashMap<lopdf::ObjectId, AnnotationId> {
    document
        .file_annotations
        .iter()
        .map(|entry| {
            (
                (entry.object.number, entry.object.generation),
                entry.lifted.id,
            )
        })
        .collect()
}

/// How [`comments`] lists lifted annotation `annotation`, read from the file
/// as `comment`: its current text and author; a review state, which the
/// model keeps no text for, with the text the file gave it.
fn lifted_comment(
    document: &Document,
    annotation: &Annotation,
    comment: &PdfComment,
    page: usize,
) -> Option<Comment> {
    let contents = match &annotation.kind {
        AnnotationKind::FileComment { contents, .. } | AnnotationKind::Reply { contents, .. } => {
            contents.clone()
        }
        AnnotationKind::ReviewState { .. } => comment.contents.clone(),
        _ => return None,
    };
    Some(Comment {
        page,
        rect: comment.rect,
        contents,
        author: annotation
            .kind
            .comment_meta()
            .and_then(|meta| meta.author.clone()),
        date: crate::file_comments::shown_date(&document.file_annotations, annotation),
        annotation: Some(annotation.id),
    })
}

/// One comment of a thread: its root or one of its replies.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadComment {
    /// Where the comment's page sits now.
    pub page: usize,
    /// The anchor's rect. A session reply has no geometry of its own and
    /// shows its root's.
    pub rect: Rect,
    pub contents: String,
    /// Author, dates, name and lock. A file date that does not parse as a
    /// PDF date is left out rather than guessed.
    pub meta: CommentMeta,
    /// The file's own date string, unparsed, as [`Comment::date`] has it:
    /// its `/M`, or `/CreationDate` when there is none, whether or not it is
    /// a valid date. `None` for a comment the session wrote.
    pub file_date: Option<String>,
    /// The model annotation's id; `None` for a comment read straight from a
    /// file (an imported PDF's, or one written inline), which is read-only.
    pub annotation: Option<AnnotationId>,
    /// The annotation's PDF `/Subtype` (`Text`, `Highlight`, `Square`, ...):
    /// what kind of annotation carries the comment. A reply the session
    /// wrote is a `Text`.
    pub subtype: String,
    /// The annotation's own colour (`/C`), when it has one: a highlight's,
    /// or whatever the file gave a comment it carried. A note Vitela writes
    /// has none.
    pub color: Option<Color>,
}

/// A thread's current review state: its latest state change.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadState {
    pub status: ReviewStatus,
    pub meta: CommentMeta,
    pub annotation: Option<AnnotationId>,
}

/// A comment thread: the root, its replies in order and its review state
/// (`None` when no state was ever set — an open thread).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentThread {
    pub root: ThreadComment,
    pub replies: Vec<ThreadComment>,
    pub state: Option<ThreadState>,
}

/// Every comment thread in page order: on each page, the threads read from
/// the file — an imported PDF's, or comments the opened file wrote inline —
/// first (in `/Annots` order), then the model's in paint order: those lifted
/// from the opened file, then the session's.
///
/// Threading rules (spec §4): a comment with text and no `/IRT` is a root;
/// an `/IRT` child joins the thread its chain leads to — a reply, or a
/// review state when it has `/StateModel /Review`, the latest one winning.
/// A reply whose chain leads to no thread is a root of its own; a review
/// state with no thread is dropped, as are `/RT /Group` members and other
/// state models (`/Marked`). File threads are built per page: an `/IRT` to
/// another page's annotation counts as an orphan.
///
/// Read-only, so it answers however restricted the document is.
pub fn comment_threads(
    document: &Document,
    base: &LopdfDocument,
    imported: &ImportedSourceRegistry,
) -> Vec<CommentThread> {
    let pairs = imported.pairs();
    comment_threads_in(document, base, ImportedSources::new(&pairs))
}

/// [`comment_threads`] over imported PDFs a shell lends for the call — the
/// ones it keeps itself, under the ids its session gave them — instead of a
/// registry it would have to clone them into.
pub fn comment_threads_in(
    document: &Document,
    base: &LopdfDocument,
    imported: ImportedSources<'_, '_>,
) -> Vec<CommentThread> {
    comment_threads_of(
        document,
        &FileComments::read(base, imported),
        GroupMembers::LeftOut,
    )
}

/// What becomes of a `/RT /Group` member with text.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum GroupMembers {
    /// It is in no thread, whatever it says.
    LeftOut,
    /// It is a thread of its own, so its text is somewhere.
    Threads,
}

/// [`comment_threads`], of files already read.
pub(crate) fn comment_threads_of(
    document: &Document,
    files: &FileComments,
    groups: GroupMembers,
) -> Vec<CommentThread> {
    let lifted = lifted_by_object(document);
    // A lifted comment's colour is the file's: the model does not hold it.
    let lifted_colors: HashMap<AnnotationId, Color> = files
        .base
        .iter()
        .flatten()
        .filter_map(|entry| Some((*lifted.get(&entry.object?)?, entry.color?)))
        .collect();
    let session = session_threads(document, &lifted_colors);
    let mut result = Vec::new();
    for (position, page) in document.pages.iter().enumerate() {
        if let Some(entries) = files.page(&page.origin) {
            // A base page's lifted comments are the model's now, threaded
            // below with the session's; what is left of the file's own list
            // (comments written inline) is read as before.
            let unlifted: Vec<PdfComment> = match page.origin {
                PageOrigin::Base { .. } => entries
                    .iter()
                    .filter(|entry| {
                        entry
                            .object
                            .is_none_or(|object| !lifted.contains_key(&object))
                    })
                    .cloned()
                    .collect(),
                _ => entries.to_vec(),
            };
            result.extend(file_threads(position, &unlifted, groups));
        }
        result.extend(
            session
                .iter()
                .filter(|(page_id, _)| *page_id == page.id)
                .map(|(_, thread)| thread.clone()),
        );
    }
    result
}

/// Which thread each entry belongs to, by the index of its root: `Some(i)`
/// on a root itself, `None` for an entry in no thread. `parent` names an
/// entry's `/IRT` target within the same list; `can_root` says whether an
/// entry may root a thread when its chain leads to none.
///
/// An entry whose chain loops back on itself is treated as having no parent:
/// a malformed cycle then costs its threading, never its comments.
pub(crate) fn thread_roots(
    len: usize,
    parent: impl Fn(usize) -> Option<usize>,
    can_root: impl Fn(usize) -> bool,
    is_member: impl Fn(usize) -> bool,
) -> Vec<Option<usize>> {
    // Each entry's root, once known: a chain is walked only up to the first
    // entry already resolved, so the whole list costs one pass, whatever
    // shape a hostile file gives its chains.
    let mut roots: Vec<Option<Option<usize>>> = vec![None; len];
    for start in 0..len {
        if roots[start].is_some() {
            continue;
        }
        if !is_member(start) {
            roots[start] = Some(None);
            continue;
        }
        let mut path = vec![start];
        let mut on_path = HashSet::from([start]);
        let mut at = start;
        // The root the chain above `path` leads to; `None` inside a cycle.
        let above = loop {
            let Some(up) = parent(at).filter(|&up| is_member(up)) else {
                break Some(None);
            };
            if let Some(known) = roots[up] {
                break Some(known);
            }
            if !on_path.insert(up) {
                break None;
            }
            path.push(up);
            at = up;
        };
        match above {
            // Top down: the highest entry on the chain that may root wins.
            Some(mut root) => {
                for &entry in path.iter().rev() {
                    root = root.or(can_root(entry).then_some(entry));
                    roots[entry] = Some(root);
                }
            }
            None => {
                for &entry in &path {
                    roots[entry] = Some(can_root(entry).then_some(entry));
                }
            }
        }
    }
    roots.into_iter().map(Option::flatten).collect()
}

pub(crate) fn file_meta(entry: &PdfComment) -> CommentMeta {
    let date = |raw: &Option<String>| raw.as_deref().and_then(|raw| PdfDate::parse(raw).ok());
    CommentMeta {
        author: entry.author.clone(),
        created: date(&entry.created),
        modified: date(&entry.modified),
        name: entry.name.clone(),
        locked: entry.locked,
    }
}

pub(crate) fn review_status(
    state_model: Option<&str>,
    state: Option<&str>,
) -> Option<ReviewStatus> {
    if state_model != Some("Review") {
        return None;
    }
    match state? {
        "None" => Some(ReviewStatus::None),
        "Accepted" => Some(ReviewStatus::Accepted),
        "Rejected" => Some(ReviewStatus::Rejected),
        "Completed" => Some(ReviewStatus::Completed),
        _ => None,
    }
}

fn has_text(entry: &PdfComment) -> bool {
    !entry.contents.trim().is_empty()
}

/// The [`thread_roots`] of one file page's entries, in `/Annots` order.
pub(crate) fn file_roots(entries: &[&PdfComment], groups: GroupMembers) -> Vec<Option<usize>> {
    let by_object: HashMap<_, _> = entries
        .iter()
        .enumerate()
        .filter_map(|(at, entry)| Some((entry.object?, at)))
        .collect();
    thread_roots(
        entries.len(),
        |at| {
            let target = entries[at].in_reply_to.filter(|_| !entries[at].grouped)?;
            by_object.get(&target).copied()
        },
        |at| has_text(entries[at]) && entries[at].state_model.is_none(),
        |at| !entries[at].grouped || (groups == GroupMembers::Threads && has_text(entries[at])),
    )
}

/// The threads of one file page, from its entries in `/Annots` order.
fn file_threads(page: usize, entries: &[PdfComment], groups: GroupMembers) -> Vec<CommentThread> {
    let roots = file_roots(&entries.iter().collect::<Vec<_>>(), groups);
    let comment = |at: usize| ThreadComment {
        page,
        rect: entries[at].rect,
        contents: entries[at].contents.clone(),
        meta: file_meta(&entries[at]),
        file_date: entries[at].date.clone(),
        annotation: None,
        subtype: entries[at].subtype.clone(),
        color: entries[at].color,
    };
    assemble(&roots, comment, |at| {
        let entry = &entries[at];
        if entry.state_model.is_some() {
            Child::State(
                review_status(entry.state_model.as_deref(), entry.state.as_deref()).map(|status| {
                    ThreadState {
                        status,
                        meta: file_meta(entry),
                        annotation: None,
                    }
                }),
            )
        } else if has_text(entry) {
            Child::Reply
        } else {
            Child::Ignored
        }
    })
}

/// What a non-root member of a thread contributes to it.
enum Child {
    Reply,
    /// A state change; `None` for a state model or value this reads past.
    State(Option<ThreadState>),
    Ignored,
}

/// Puts entries together into threads, in root order, given each entry's
/// root ([`thread_roots`]).
fn assemble(
    roots: &[Option<usize>],
    comment: impl Fn(usize) -> ThreadComment,
    child: impl Fn(usize) -> Child,
) -> Vec<CommentThread> {
    let mut threads: Vec<CommentThread> = Vec::new();
    // Where each root's thread is among them.
    let mut thread_of: HashMap<usize, usize> = HashMap::new();
    for (at, root) in roots.iter().enumerate() {
        if *root == Some(at) {
            thread_of.insert(at, threads.len());
            threads.push(CommentThread {
                root: comment(at),
                replies: Vec::new(),
                state: None,
            });
        }
    }
    for (at, root) in roots.iter().enumerate() {
        let Some(root) = root.filter(|&root| root != at) else {
            continue;
        };
        let Some(&index) = thread_of.get(&root) else {
            continue;
        };
        let thread = &mut threads[index];
        match child(at) {
            Child::Reply => thread.replies.push(comment(at)),
            Child::State(Some(state)) => thread.state = Some(state),
            Child::State(None) | Child::Ignored => {}
        }
    }
    threads
}

/// The place among `annotations` of the one each answers.
pub(crate) fn parent_indices(annotations: &[&Annotation]) -> Vec<Option<usize>> {
    let index_of: HashMap<AnnotationId, usize> = annotations
        .iter()
        .enumerate()
        .map(|(at, annotation)| (annotation.id, at))
        .collect();
    annotations
        .iter()
        .map(|annotation| index_of.get(&annotation.kind.comment_parent()?).copied())
        .collect()
}

/// The [`thread_roots`] of the model's `annotations`.
pub(crate) fn session_roots(
    annotations: &[&Annotation],
    parents: &[Option<usize>],
) -> Vec<Option<usize>> {
    thread_roots(
        annotations.len(),
        |at| parents[at],
        |at| {
            let kind = &annotations[at].kind;
            pdf_annotate::is_thread_root(kind) || matches!(kind, AnnotationKind::Reply { .. })
        },
        |_| true,
    )
}

/// The session's threads in paint order, each with its root's page id.
fn session_threads(
    document: &Document,
    lifted_colors: &HashMap<AnnotationId, Color>,
) -> Vec<(pdf_document::PageId, CommentThread)> {
    let annotations: Vec<&Annotation> = document.annotations.iter().collect();
    let parents = parent_indices(&annotations);
    let roots = session_roots(&annotations, &parents);
    // A reply has no rect: it shows its thread root's, or — orphaned — its
    // parent's anchor when there is one.
    let anchor = |at: usize| -> Rect {
        let rect_of = |annotation: &Annotation| match &annotation.kind {
            AnnotationKind::TextNote { rect, .. }
            | AnnotationKind::Highlight { rect, .. }
            | AnnotationKind::FileComment { rect, .. } => Some(*rect),
            _ => None,
        };
        rect_of(annotations[at])
            .or_else(|| roots[at].and_then(|root| rect_of(annotations[root])))
            .or_else(|| parents[at].and_then(|parent| rect_of(annotations[parent])))
            .unwrap_or(Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            })
    };
    let comment = |at: usize| {
        let annotation = annotations[at];
        let contents = match &annotation.kind {
            AnnotationKind::TextNote { contents, .. }
            | AnnotationKind::Reply { contents, .. }
            | AnnotationKind::FileComment { contents, .. } => contents.clone(),
            AnnotationKind::Highlight {
                comment: Some(comment),
                ..
            } => comment.contents.clone(),
            _ => String::new(),
        };
        let (subtype, color) = match &annotation.kind {
            AnnotationKind::Highlight { color, .. } => ("Highlight".to_string(), Some(*color)),
            AnnotationKind::FileComment { subtype, .. } => {
                (subtype.clone(), lifted_colors.get(&annotation.id).copied())
            }
            _ => ("Text".to_string(), None),
        };
        ThreadComment {
            page: document.render_index(annotation.page).unwrap_or(0),
            rect: anchor(at),
            contents,
            meta: annotation.kind.comment_meta().cloned().unwrap_or_default(),
            file_date: crate::file_comments::shown_date(&document.file_annotations, annotation),
            annotation: Some(annotation.id),
            subtype,
            color,
        }
    };
    let threads = assemble(&roots, comment, |at| match &annotations[at].kind {
        AnnotationKind::Reply { .. } => Child::Reply,
        AnnotationKind::ReviewState { status, meta, .. } => Child::State(Some(ThreadState {
            status: *status,
            meta: meta.clone(),
            annotation: Some(annotations[at].id),
        })),
        _ => Child::Ignored,
    });
    // `assemble` keeps root order, which is the order of `roots` entries
    // that root themselves: pair each thread with its root's page.
    let root_pages = (0..annotations.len())
        .filter(|&at| roots[at] == Some(at))
        .map(|at| annotations[at].page);
    root_pages.zip(threads).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Object};
    use pdf_document::{
        Annotation, Color, CommentMeta, ImportedDocumentId, Orientation, Page, PageId, PageSize,
        ReviewStatus,
    };

    fn blank_pages(count: usize) -> LopdfDocument {
        let mut document = pdf_manip::create_blank_document(PageSize::A4, Orientation::Portrait);
        for index in 0..count {
            document =
                pdf_manip::insert_blank_page(&document, index, PageSize::A4, Orientation::Portrait)
                    .expect("blank page");
        }
        document
    }

    /// `pages` blank pages, with a `/Text` comment saying `contents` on page
    /// `on`.
    fn with_comment(pages: usize, on: usize, contents: &str) -> LopdfDocument {
        let mut base = blank_pages(pages);
        let doc = base.as_lopdf_mut();
        let page = doc.get_pages().into_values().nth(on).expect("page");
        let note = doc.add_object(dictionary! {
            "Subtype" => "Text",
            "Rect" => vec![10.into(), 20.into(), 30.into(), 40.into()],
            "Contents" => Object::string_literal(contents),
            "T" => Object::string_literal("Zoe"),
            "M" => Object::string_literal("D:20261008"),
        });
        doc.get_dictionary_mut(page)
            .expect("page dictionary")
            .set("Annots", vec![Object::Reference(note)]);
        base
    }

    fn rect() -> Rect {
        Rect {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        }
    }

    fn note(id: u64, page: PageId, contents: &str) -> Annotation {
        pdf_annotate::text_note(AnnotationId(id), page, rect(), contents)
    }

    fn model(base: &LopdfDocument) -> Document {
        crate::bridge::document_from_lopdf(base, None).expect("model")
    }

    fn summary(comments: &[Comment]) -> Vec<(usize, &str, Option<AnnotationId>)> {
        comments
            .iter()
            .map(|comment| (comment.page, comment.contents.as_str(), comment.annotation))
            .collect()
    }

    /// Lifted on open (`crate::file_comments`), so it carries an id.
    #[test]
    fn a_file_comment_keeps_its_author_and_date_and_carries_an_id() {
        let base = with_comment(1, 0, "From the file");

        let comments = comments(&model(&base), &base, &ImportedSourceRegistry::new());

        assert_eq!(
            comments,
            vec![Comment {
                page: 0,
                rect: Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 20.0,
                    height: 20.0,
                },
                contents: "From the file".to_string(),
                author: Some("Zoe".to_string()),
                date: Some("D:20261008".to_string()),
                annotation: Some(AnnotationId(0)),
            }]
        );
    }

    /// Page by page, the file's comments before the session's notes; and
    /// only notes — a highlight is not a comment.
    #[test]
    fn the_files_comments_come_before_the_sessions_notes_on_each_page() {
        let base = with_comment(2, 1, "From the file");
        let mut document = model(&base);
        let (first, second) = (document.pages[0].id, document.pages[1].id);
        document
            .annotations
            .insert(note(10, second, "Second page note"));
        document
            .annotations
            .insert(note(11, first, "First page note"));
        document.annotations.insert(pdf_annotate::highlight(
            AnnotationId(12),
            first,
            rect(),
            Color { r: 0, g: 0, b: 0 },
        ));

        let comments = comments(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(
            summary(&comments),
            vec![
                (0, "First page note", Some(AnnotationId(11))),
                (1, "From the file", Some(AnnotationId(0))),
                (1, "Second page note", Some(AnnotationId(10))),
            ]
        );
        assert_eq!(
            (comments[0].author.as_ref(), comments[0].date.as_ref()),
            (None, None)
        );
    }

    #[test]
    fn a_comment_follows_its_page_when_the_page_moves() {
        let base = with_comment(2, 1, "From the file");
        let mut document = model(&base);
        let second = document.pages[1].id;
        document
            .annotations
            .insert(note(10, second, "Session note"));
        document.pages.swap(0, 1);

        let comments = comments(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(
            summary(&comments),
            vec![
                (0, "From the file", Some(AnnotationId(0))),
                (0, "Session note", Some(AnnotationId(10))),
            ]
        );
    }

    #[test]
    fn an_imported_pages_comments_come_from_its_source() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let mut imported = ImportedSourceRegistry::new();
        imported.insert(ImportedDocumentId(0), with_comment(2, 1, "From the import"));
        let mut page = Page::blank(PageId(50), PageSize::A4, Orientation::Portrait);
        page.origin = PageOrigin::Imported {
            source: ImportedDocumentId(0),
            page_index: 1,
        };
        document.pages.insert(0, page);

        let comments = comments(&document, &base, &imported);

        assert_eq!(summary(&comments), vec![(0, "From the import", None)]);
    }

    #[test]
    fn a_blank_page_has_only_the_sessions_notes() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let blank = Page::blank(PageId(60), PageSize::A4, Orientation::Portrait);
        document
            .annotations
            .insert(note(0, blank.id, "On a blank page"));
        document.pages.push(blank);

        let comments = comments(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(
            summary(&comments),
            vec![(1, "On a blank page", Some(AnnotationId(0)))]
        );
    }

    // --- Threads ---------------------------------------------------------

    fn meta(author: &str) -> CommentMeta {
        CommentMeta {
            author: Some(author.to_string()),
            ..CommentMeta::default()
        }
    }

    fn reply(id: u64, page: PageId, parent: u64, contents: &str) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page,
            kind: AnnotationKind::Reply {
                parent: AnnotationId(parent),
                contents: contents.to_string(),
                meta: meta("Bea"),
            },
        }
    }

    fn state(id: u64, page: PageId, parent: u64, status: ReviewStatus) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page,
            kind: AnnotationKind::ReviewState {
                parent: AnnotationId(parent),
                status,
                meta: CommentMeta::default(),
            },
        }
    }

    fn texts(thread: &CommentThread) -> (&str, Vec<&str>) {
        (
            thread.root.contents.as_str(),
            thread.replies.iter().map(|r| r.contents.as_str()).collect(),
        )
    }

    #[test]
    fn a_session_thread_gathers_its_replies_in_order_and_its_latest_state() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let page = document.pages[0].id;
        let set = &mut document.annotations;
        set.insert(note(0, page, "Root"));
        set.insert(reply(1, page, 0, "First"));
        set.insert(state(2, page, 0, ReviewStatus::Completed));
        set.insert(reply(3, page, 0, "Second"));
        set.insert(state(4, page, 0, ReviewStatus::None));
        set.insert(state(5, page, 0, ReviewStatus::Completed));

        let threads = comment_threads(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        let thread = &threads[0];
        assert_eq!(texts(thread), ("Root", vec!["First", "Second"]));
        assert_eq!(thread.root.annotation, Some(AnnotationId(0)));
        assert_eq!(
            thread
                .replies
                .iter()
                .map(|r| (r.annotation, r.rect, r.meta.author.as_deref()))
                .collect::<Vec<_>>(),
            vec![
                (Some(AnnotationId(1)), rect(), Some("Bea")),
                (Some(AnnotationId(3)), rect(), Some("Bea"))
            ],
            "a reply has no rect of its own: it shows its root's"
        );
        assert_eq!(
            thread.state,
            Some(ThreadState {
                status: ReviewStatus::Completed,
                meta: CommentMeta::default(),
                annotation: Some(AnnotationId(5)),
            }),
            "the latest state wins"
        );
    }

    #[test]
    fn a_highlight_comment_is_a_thread_and_a_plain_highlight_is_not() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let page = document.pages[0].id;
        document.annotations.insert(pdf_annotate::highlight(
            AnnotationId(0),
            page,
            rect(),
            Color { r: 0, g: 0, b: 0 },
        ));
        document.annotations.insert(pdf_annotate::highlight_comment(
            AnnotationId(1),
            page,
            rect(),
            Color { r: 0, g: 0, b: 0 },
            "On the text",
            meta("Ana"),
        ));

        let threads = comment_threads(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        assert_eq!(texts(&threads[0]), ("On the text", vec![]));
        assert_eq!(threads[0].root.meta, meta("Ana"));
        assert_eq!(threads[0].state, None);
    }

    #[test]
    fn an_orphan_session_reply_becomes_a_root_and_an_orphan_state_is_dropped() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let page = document.pages[0].id;
        document.annotations.insert(reply(1, page, 40, "Lost"));
        document
            .annotations
            .insert(state(2, page, 40, ReviewStatus::Completed));

        let threads = comment_threads(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        assert_eq!(texts(&threads[0]), ("Lost", vec![]));
        assert_eq!(threads[0].root.annotation, Some(AnnotationId(1)));
    }

    #[test]
    fn the_flat_comment_list_still_shows_only_notes_and_texted_file_comments() {
        let mut file_state = file_annot("Text", None);
        file_state.set("StateModel", "Review");
        file_state.set("State", "Completed");
        let base = file_with(
            vec![file_annot("Text", Some("From the file")), file_state],
            &[(1, 0)],
        );
        let mut document = model(&base);
        let page = document.pages[0].id;
        document.annotations.insert(note(10, page, "Root"));
        document.annotations.insert(reply(11, page, 10, "A reply"));
        document
            .annotations
            .insert(state(12, page, 10, ReviewStatus::Completed));

        let comments = comments(&document, &base, &ImportedSourceRegistry::new());

        assert_eq!(
            summary(&comments),
            vec![
                (0, "From the file", Some(AnnotationId(0))),
                (0, "Root", Some(AnnotationId(10)))
            ]
        );
    }

    /// One blank page carrying `annots` as objects in that order; `irt`
    /// pairs `(child, parent)` by index are linked after the ids exist.
    fn file_with(annots: Vec<lopdf::Dictionary>, irt: &[(usize, usize)]) -> LopdfDocument {
        let mut base = blank_pages(1);
        let doc = base.as_lopdf_mut();
        let ids: Vec<_> = annots
            .into_iter()
            .map(|annot| doc.add_object(Object::Dictionary(annot)))
            .collect();
        for &(child, parent) in irt {
            doc.get_dictionary_mut(ids[child])
                .unwrap()
                .set("IRT", Object::Reference(ids[parent]));
        }
        let page = doc.get_pages().into_values().next().unwrap();
        doc.get_dictionary_mut(page).unwrap().set(
            "Annots",
            ids.iter()
                .copied()
                .map(Object::Reference)
                .collect::<Vec<_>>(),
        );
        base
    }

    fn file_annot(subtype: &str, contents: Option<&str>) -> lopdf::Dictionary {
        let mut dict = dictionary! {
            "Subtype" => subtype,
            "Rect" => vec![10.into(), 20.into(), 30.into(), 40.into()],
        };
        if let Some(contents) = contents {
            dict.set("Contents", Object::string_literal(contents));
        }
        dict
    }

    #[test]
    fn a_file_reply_listed_before_its_root_still_joins_its_thread() {
        let base = file_with(
            vec![
                file_annot("Text", Some("Reply")),
                file_annot("Text", Some("Root")),
                file_annot("Text", Some("Reply to the reply")),
            ],
            &[(0, 1), (2, 0)],
        );

        let threads = comment_threads(&model(&base), &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        assert_eq!(
            texts(&threads[0]),
            ("Root", vec!["Reply", "Reply to the reply"])
        );
        assert_eq!(
            threads[0].root.annotation,
            Some(AnnotationId(1)),
            "file comments are lifted, ids in `/Annots` order"
        );
        assert_eq!(threads[0].replies[0].annotation, Some(AnnotationId(0)));
    }

    #[test]
    fn a_file_reply_to_a_textless_annotation_is_an_orphan_root() {
        let base = file_with(
            vec![
                file_annot("Highlight", None),
                file_annot("Text", Some("Orphan")),
            ],
            &[(1, 0)],
        );

        let threads = comment_threads(&model(&base), &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        assert_eq!(texts(&threads[0]), ("Orphan", vec![]));
    }

    #[test]
    fn grouped_and_other_state_model_children_are_not_part_of_the_thread() {
        let mut grouped = file_annot("Square", Some("Grouped"));
        grouped.set("RT", "Group");
        let mut marked = file_annot("Text", None);
        marked.set("StateModel", "Marked");
        marked.set("State", "Marked");
        let mut accepted = file_annot("Text", None);
        accepted.set("StateModel", "Review");
        accepted.set("State", "Accepted");
        let base = file_with(
            vec![file_annot("Text", Some("Root")), grouped, marked, accepted],
            &[(1, 0), (2, 0), (3, 0)],
        );

        let threads = comment_threads(&model(&base), &base, &ImportedSourceRegistry::new());

        assert_eq!(threads.len(), 1);
        assert_eq!(texts(&threads[0]), ("Root", vec![]));
        let state = threads[0].state.as_ref().expect("a review state");
        assert_eq!(state.status, ReviewStatus::Accepted);
        assert!(state.status.is_resolved());
    }

    #[test]
    fn a_long_reply_chain_is_threaded_in_linear_time() {
        const LEN: usize = 5000;
        let annots = (0..LEN)
            .map(|at| file_annot("Text", Some(&format!("c{at}"))))
            .collect();
        let links: Vec<_> = (1..LEN).map(|at| (at, at - 1)).collect();
        let base = file_with(annots, &links);
        let started = std::time::Instant::now();

        let threads = comment_threads(&model(&base), &base, &ImportedSourceRegistry::new());

        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].replies.len(), LEN - 1);
    }

    #[test]
    fn a_reply_cycle_does_not_hang() {
        let base = file_with(
            vec![file_annot("Text", Some("A")), file_annot("Text", Some("B"))],
            &[(0, 1), (1, 0)],
        );

        let threads = comment_threads(&model(&base), &base, &ImportedSourceRegistry::new());

        assert_eq!(
            threads.iter().map(texts).collect::<Vec<_>>(),
            vec![("A", vec![]), ("B", vec![])]
        );
    }
    /// A shell keeps its imported PDFs itself, under the ids the session
    /// gave them, and lends them for one call rather than cloning them into
    /// a registry.
    #[test]
    fn borrowed_imported_sources_thread_like_the_registry() {
        let base = blank_pages(1);
        let mut document = model(&base);
        let source = with_comment(2, 1, "From the import");
        let mut page = Page::blank(PageId(50), PageSize::A4, Orientation::Portrait);
        page.origin = PageOrigin::Imported {
            source: ImportedDocumentId(7),
            page_index: 1,
        };
        document.pages.insert(0, page);
        let mut registry = ImportedSourceRegistry::new();
        registry.insert(ImportedDocumentId(7), source.clone());
        let lent = [(ImportedDocumentId(7), &source)];

        let borrowed = comment_threads_in(&document, &base, ImportedSources::new(&lent));

        assert_eq!(borrowed, comment_threads(&document, &base, &registry));
        assert_eq!(
            borrowed.iter().map(texts).collect::<Vec<_>>(),
            vec![("From the import", vec![])]
        );
    }
}
