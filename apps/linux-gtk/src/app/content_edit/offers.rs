//! Why the selection cannot be put elsewhere in the paint order, mirrored or
//! turned, for the menu and the inspector to grey what would refuse, and what
//! its text looks like.
//!
//! All are asked of the page as the reader sees it, which means the pending
//! edits written on a copy. That copy is the cost, so it is made once for
//! them (`pdf_save::selection_offer_of`).

use pdf_document::Document;
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;
use pdf_save::ImportedSources;

use crate::app::state::{DocumentSession, Viewer};

use super::text_look::Look;
use super::transform::{self, Kind};
use super::{locks, restack};

/// Why each is greyed, if it is.
#[derive(Clone, Default)]
pub(crate) struct Refusals {
    /// One for each of `Restack::ALL`.
    pub(crate) order: [Option<String>; 4],
    pub(crate) mirror: Option<String>,
    pub(crate) rotate: Option<String>,
    /// How the text in it looks and what of that can be changed. `None` where
    /// there is none, or the page cannot say.
    pub(crate) text: Option<Look>,
}

impl Refusals {
    /// Everything refused for `reason`.
    pub(crate) fn all(reason: String) -> Self {
        Self {
            order: [(); 4].map(|_| Some(reason.clone())),
            mirror: Some(reason.clone()),
            rotate: Some(reason),
            text: None,
        }
    }
}

/// The refusals for `members`; what the core cannot tell without recording
/// is offered.
pub(crate) fn of(session: &DocumentSession, members: &Selection) -> Refusals {
    if let Some(locked) = locks::refusal(session, members) {
        return Refusals::all(locked);
    }
    of_page(session, members)
}

/// [`of`] as if nothing were locked: what stays true while locks come and go.
pub(super) fn of_page(session: &DocumentSession, members: &Selection) -> Refusals {
    let page = with_page_sources(session, |document, base, sources| {
        pdf_save::selection_offer_of(document, base, sources, members)
    })
    .unwrap_or_default();
    let change = |kind| {
        transform::kind_refusal(members, kind).or_else(|| transform::reason(page.transform, kind))
    };
    Refusals {
        order: restack::reasons(members, page.restack).unwrap_or_default(),
        mirror: change(Kind::Mirror),
        rotate: change(Kind::Rotate),
        text: page
            .text
            .and_then(|offers| Look::of(&offers, page.paragraph)),
    }
}

#[cfg(test)]
thread_local! {
    /// How often the core was asked: each time copies the document.
    static QUERIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How often `act` asks the core about a page.
#[cfg(test)]
pub(crate) fn queries_of(act: impl FnOnce()) -> usize {
    let before = QUERIES.get();
    act();
    QUERIES.get() - before
}

/// `ask`s the core about `session`'s document with everything its pages may
/// come from. `None` where there is no document to ask about.
pub(super) fn with_page_sources<T>(
    session: &DocumentSession,
    ask: impl FnOnce(&Document, &LopdfDocument, ImportedSources<'_, '_>) -> T,
) -> Option<T> {
    #[cfg(test)]
    QUERIES.set(QUERIES.get() + 1);
    let document = session.document_model.as_ref()?;
    let backing = session.save_backing.as_ref()?;
    let sources: Vec<_> = session
        .imported_sources
        .iter()
        .map(|source| (source.id, &source.document))
        .collect();
    Some(ask(document, &backing.base, ImportedSources::new(&sources)))
}

/// [`of`] the current selection, with the document's own refusal of content
/// edits first. `None` without a selection.
pub(crate) fn refusals(viewer: &Viewer) -> Option<Refusals> {
    let refusal = viewer.content_edit_refusal();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let members = restack::held(session)?;
    Some(refusal.map_or_else(|| of(session, &members), Refusals::all))
}
