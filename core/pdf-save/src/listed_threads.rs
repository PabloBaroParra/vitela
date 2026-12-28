//! Which thread each row of the flat comment list belongs to.
//!
//! [`crate::comments`] lists every annotation with text on its own row;
//! [`crate::comment_threads`] keeps only what a thread shows, so a review
//! state's text and a `/Marked` state have a row but no place in a thread.
//! Nor has a `/RT /Group` member; one with text is a thread of its own here,
//! as what it is grouped with may say nothing and not be listed. A shell that shows the rows and then acts on whole
//! threads (exporting the ones its search left on screen) needs the link
//! back. Reads only; neither of the two lists changes.

use std::collections::HashMap;

use pdf_document::{Annotation, AnnotationId, Document, PageOrigin};
use pdf_manip::{LopdfDocument, PdfComment};

use crate::bridge::ImportedSources;
use crate::comments::{
    comment_threads_of, comments_of, file_roots, lifted_by_object, parent_indices, session_roots,
    thread_roots, Comment, CommentThread, FileComments, GroupMembers,
};
use crate::imported_sources::ImportedSourceRegistry;

/// A thread and the rows of the flat list that are part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedThread {
    pub thread: CommentThread,
    /// In the flat list's order. Empty for a thread with no row there, such
    /// as a highlight the session commented.
    pub listed: Vec<Comment>,
}

/// Every thread of [`crate::comment_threads`], in its order, and one for each
/// `/RT /Group` member with text among those read from its page's file; each
/// with the rows of [`crate::comments`] it accounts for: its root, its replies, and every other
/// annotation with text whose `/IRT` chain leads to one of them. A row
/// belongs to the nearest thread up its chain. A state whose
/// chain leads nowhere (its target is gone) is in no thread at all; a reply
/// left so is a thread of its own. What a save takes off with a comment the
/// session removed, such as the members grouped with it, is not listed: unlike
/// in [`crate::comments`], where it stays until the file is opened again.
pub fn listed_threads(
    document: &Document,
    base: &LopdfDocument,
    imported: &ImportedSourceRegistry,
) -> Vec<ListedThread> {
    let pairs = imported.pairs();
    let files = FileComments::read(base, ImportedSources::new(&pairs)).kept_in(document, base);
    let mut threads: Vec<ListedThread> =
        comment_threads_of(document, &files, GroupMembers::Threads)
            .into_iter()
            .map(|thread| ListedThread {
                thread,
                listed: Vec::new(),
            })
            .collect();
    let opened = Source {
        lifted: lifted_by_object(document),
    };
    let added = Source {
        lifted: HashMap::new(),
    };

    // Everywhere the model's own annotations lead, then page by page the
    // file's, which may lead to one of those.
    let mut by_annotation = model_threads(document, &threads);
    let mut by_place: HashMap<usize, Vec<Option<usize>>> = HashMap::new();
    let mut file_threads: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, entry) in threads.iter().enumerate() {
        let root = &entry.thread.root;
        if root.annotation.is_none() {
            file_threads.entry(root.page).or_default().push(index);
        }
    }
    for (position, page) in document.pages.iter().enumerate() {
        let Some(entries) = files.page(&page.origin) else {
            continue;
        };
        let source = match page.origin {
            PageOrigin::Base { .. } => &opened,
            _ => &added,
        };
        let own = file_threads.remove(&position).unwrap_or_default();
        let threads_of = source.threads_of(entries, &own, &by_annotation);
        let mut rows = Vec::new();
        for (entry, thread) in entries.iter().zip(threads_of) {
            match source.annotation(entry) {
                // A state of a comment that was not lifted, say.
                Some(id) => {
                    if let Some(thread) = thread {
                        by_annotation.entry(id).or_insert(thread);
                    }
                }
                None if !entry.contents.trim().is_empty() => rows.push(thread),
                None => {}
            }
        }
        by_place.insert(position, rows);
    }

    // The rows without an id are a page's own entries that were not lifted
    // and have text, in the file's order: what `rows` holds.
    let mut unnamed: HashMap<usize, usize> = HashMap::new();
    for row in comments_of(document, &files) {
        let thread = match row.annotation {
            Some(id) => by_annotation.get(&id).copied(),
            None => {
                let at = unnamed.entry(row.page).or_default();
                *at += 1;
                by_place
                    .get(&row.page)
                    .and_then(|rows| rows.get(*at - 1).copied().flatten())
            }
        };
        if let Some(thread) = thread {
            threads[thread].listed.push(row);
        }
    }
    threads
}

/// The thread each of the model's annotations belongs to, a review state's
/// included, whichever state its thread shows.
fn model_threads(document: &Document, threads: &[ListedThread]) -> HashMap<AnnotationId, usize> {
    let by_root: HashMap<AnnotationId, usize> = threads
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| Some((entry.thread.root.annotation?, index)))
        .collect();
    let annotations: Vec<&Annotation> = document.annotations.iter().collect();
    let roots = session_roots(&annotations, &parent_indices(&annotations));
    annotations
        .iter()
        .zip(roots)
        .filter_map(|(annotation, root)| {
            Some((annotation.id, *by_root.get(&annotations[root?].id)?))
        })
        .collect()
}

/// What is known of the PDF a page came from.
struct Source {
    /// Its comments the model holds, by object: the opened file's.
    lifted: HashMap<lopdf::ObjectId, AnnotationId>,
}

impl Source {
    fn annotation(&self, entry: &PdfComment) -> Option<AnnotationId> {
        self.lifted.get(&entry.object?).copied()
    }

    /// The thread each of a page's `entries` belongs to. `own`: the page's
    /// threads read from the file rather than the model, in its order.
    fn threads_of(
        &self,
        entries: &[PdfComment],
        own: &[usize],
        by_annotation: &HashMap<AnnotationId, usize>,
    ) -> Vec<Option<usize>> {
        let thread_of = |id: AnnotationId| by_annotation.get(&id).copied();
        let mut direct: Vec<Option<usize>> = entries
            .iter()
            .map(|entry| self.annotation(entry).and_then(thread_of))
            .collect();
        // `comment_threads_of` threads the entries that were not lifted among
        // themselves: its nth such thread is the nth root found here.
        let unlifted: Vec<usize> = (0..entries.len())
            .filter(|&at| self.annotation(&entries[at]).is_none())
            .collect();
        let list: Vec<&PdfComment> = unlifted.iter().map(|&at| &entries[at]).collect();
        let roots = file_roots(&list, GroupMembers::Threads);
        let by_root: HashMap<usize, usize> = (0..list.len())
            .filter(|&at| roots[at] == Some(at))
            .zip(own.iter().copied())
            .collect();
        for (&at, root) in unlifted.iter().zip(&roots) {
            direct[at] = root.and_then(|root| by_root.get(&root).copied());
        }

        // What no thread took: up its chain to the nearest entry one did. An
        // `/IRT` may also name a lifted comment of another page.
        let by_object: HashMap<_, _> = entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| Some((entry.object?, at)))
            .collect();
        for (at, entry) in entries.iter().enumerate() {
            let Some(target) = entry.in_reply_to else {
                continue;
            };
            if direct[at].is_none() && !by_object.contains_key(&target) {
                direct[at] = self.lifted.get(&target).copied().and_then(thread_of);
            }
        }
        thread_roots(
            entries.len(),
            |at| match direct[at] {
                Some(_) => None,
                None => by_object.get(&entries[at].in_reply_to?).copied(),
            },
            |at| direct[at].is_some(),
            |_| true,
        )
        .into_iter()
        .map(|root| direct[root?])
        .collect()
    }
}
