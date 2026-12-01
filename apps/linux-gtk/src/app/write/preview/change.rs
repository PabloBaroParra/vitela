//! What the edit behind a preview refresh can have done to the pages'
//! pixels, carried from the edit to the reopen that shows it — the one thing
//! the Organize screen needs to know when that reopen lands
//! (`organize::refresh_after_reopen`).
//!
//! A [`PreviewChange::Content`] edit is remembered in
//! `DocumentSession::preview_content_pending` until a refresh that includes it
//! starts: through a deferral behind a refresh in flight, and back again if
//! the refresh carrying it fails or is discarded. So a page-only refresh
//! landing later can never vouch for pixels an earlier content edit changed.
//! It lives on the session, so a tab switch parks it with its document and
//! brings it back with it, and another document never sees it.

use crate::app::state::{SessionToken, Viewer};

/// What an edit changed, as far as the pages' pixels go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewChange {
    /// Anything: a content edit, a form field, a watermark. Every cached
    /// thumbnail may now show a page that no longer looks like that.
    Content,
    /// Only which pages there are, in what order, at what angle. A page that
    /// was not turned looks exactly as it did; the caller has already
    /// invalidated the thumbnails of the pages it turned.
    PagesOnly,
}

/// Remembers a content edit whose refresh was deferred behind one in flight;
/// the replay takes it ([`take`]).
pub(super) fn defer(viewer: &Viewer, change: PreviewChange) {
    if change == PreviewChange::Content {
        if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
            session.preview_content_pending = true;
        }
    }
}

/// What the refresh starting now carries: `change`, or a content edit still
/// waiting from earlier — Content wins. Clears the wait.
pub(super) fn take(viewer: &Viewer, change: PreviewChange) -> PreviewChange {
    let waiting = viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .is_some_and(|session| std::mem::take(&mut session.preview_content_pending));
    if waiting {
        PreviewChange::Content
    } else {
        change
    }
}

/// Puts a refresh's content edit back for the next refresh to carry, when
/// the bytes it wrote never reached the screen. Only while the session it
/// started on is still the one on screen (same `generation`): a refresh of a
/// document the user has left must not mark the document now on screen. The
/// one left behind keeps its own flag on its parked session.
pub(super) fn keep(viewer: &Viewer, change: PreviewChange, token: SessionToken) {
    let mut state = viewer.state.borrow_mut();
    let current = state.generation == token.generation;
    if let Some(session) = state.session.as_mut() {
        if change == PreviewChange::Content && current {
            session.preview_content_pending = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use gtk::prelude::*;

    use super::*;
    use crate::app::ui_tests::built_ui;

    /// A window with a model session on screen.
    fn with_session() -> crate::app::BuiltUi {
        let built = built_ui();
        built.viewer.state.borrow_mut().session = Some(crate::app::test_fixtures::model_session(
            pdf_document::Document::with_pages(Vec::new()),
        ));
        built
    }

    fn waiting(viewer: &Viewer) -> bool {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| session.preview_content_pending)
    }

    #[gtk::test]
    fn gtk_ui_a_content_edit_of_a_document_left_behind_is_not_kept() {
        let built = with_session();
        let viewer = &built.viewer;
        let token = SessionToken {
            generation: viewer.state.borrow().generation,
            edit_revision: 0,
        };
        viewer.state.borrow_mut().generation += 1;

        keep(viewer, PreviewChange::Content, token);

        assert!(!waiting(viewer));
        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    #[gtk::test]
    fn gtk_ui_a_content_edit_of_the_same_document_is_kept_for_the_next_refresh() {
        let built = with_session();
        let viewer = &built.viewer;
        let token = SessionToken {
            generation: viewer.state.borrow().generation,
            edit_revision: 0,
        };

        keep(viewer, PreviewChange::Content, token);

        assert_eq!(
            take(viewer, PreviewChange::PagesOnly),
            PreviewChange::Content
        );
        assert_eq!(
            take(viewer, PreviewChange::PagesOnly),
            PreviewChange::PagesOnly
        );
        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    #[gtk::test]
    fn gtk_ui_a_deferred_content_edit_wins_over_the_page_op_it_replays_with() {
        let built = with_session();
        let viewer = &built.viewer;

        defer(viewer, PreviewChange::Content);
        defer(viewer, PreviewChange::PagesOnly);

        assert_eq!(
            take(viewer, PreviewChange::PagesOnly),
            PreviewChange::Content
        );
        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    /// A content refresh that failed leaves its change waiting. Switching to
    /// another tab and back must not lose it: the next page op on this
    /// document still has to repaint every Organize thumbnail.
    #[gtk::test]
    fn gtk_ui_a_content_change_waiting_on_a_tab_survives_a_switch_away_and_back() {
        let window = crate::app::test_support::FileDocument::new("content-pending-tabs");
        window.open_file();
        let viewer = &window.built.viewer;
        let token = SessionToken {
            generation: viewer.state.borrow().generation,
            edit_revision: 0,
        };
        keep(viewer, PreviewChange::Content, token);

        window.open(crate::app::state::DocumentSource::Embedded(
            crate::app::document::SAMPLE_PDF,
        ));
        assert_eq!(window.tab_count(), 2);
        crate::app::tabs::switch_to(viewer, 0);
        crate::app::test_support::pump();

        assert_eq!(
            take(viewer, PreviewChange::PagesOnly),
            PreviewChange::Content,
            "the change made on this document is still waiting for it"
        );
    }
}
