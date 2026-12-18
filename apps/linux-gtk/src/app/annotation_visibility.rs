//! Show annotations: a view toggle that takes every annotation off the
//! canvas, for reading a marked-up document without its markup (#903).
//!
//! Two layers paint annotations, and hiding has to reach both. The
//! session's own annotations are the overlay's (`selection::draw_highlights`;
//! a preview raster never carries them, see `pdf_save::save_preview`), so
//! the overlay stops painting them. The ones the file already carries are in
//! pdfium's page bitmap, so the pages are rendered again with pdfium's
//! annotation flag off (`pdf_render::RenderOptions::hide_annotations`). Form
//! fields are form data, not that flag, and stay on screen.
//!
//! View-only: nothing here reaches the document, its history or its unsaved
//! mark. The setting is the window's, so a tab switch keeps it, and it is
//! not remembered between runs.
//!
//! While hidden, nothing on the canvas may be selected, dragged or hovered
//! as an annotation — a press selects text instead. Whatever asks to see or
//! make one shows them again: arming an annotation tool or a drawn
//! signature, an annotation command that leaves one selected (markup on
//! selected text, paste, duplicate), or focusing a comment card.

use gtk::gio;
use gtk::prelude::*;
use pdf_render::RenderOptions;

use super::home::EDITOR_PAGE;
use super::i18n::{tr, tr_args};
use super::shortcuts::{self, accel_label};
use super::state::{PageState, Viewer, ViewerState};

/// Whether the canvas shows annotations right now.
pub(crate) fn shown(viewer: &Viewer) -> bool {
    !viewer.state.borrow().annotations_hidden
}

/// How a page of the window is rendered: without the annotations pdfium
/// would paint while they are hidden.
pub(crate) fn render_options(state: &ViewerState) -> RenderOptions {
    options_for(state.annotations_hidden)
}

fn options_for(hidden: bool) -> RenderOptions {
    RenderOptions::new().with_hide_annotations(hidden)
}

/// Installs `win.show-annotations`, a boolean-state action the zoom menu
/// shows as a check item, and binds its key. The key and the palette act
/// only while the editor is up, as the panel toggles do: the canvas is the
/// only screen it changes.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = gio::SimpleAction::new_stateful(
        shortcuts::SHOW_ANNOTATIONS.action,
        None,
        &true.to_variant(),
    );
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| {
            if viewer.view_stack.visible_child_name().as_deref() == Some(EDITOR_PAGE) {
                set_shown(&viewer, !shown(&viewer));
            }
        }
    });
    window.add_action(&action);
    shortcuts::SHOW_ANNOTATIONS.install(application);
}

/// Shows the annotations again, when they are hidden. What every door that
/// asks to see or make one calls.
pub(crate) fn show(viewer: &Viewer) {
    set_shown(viewer, true);
}

/// Shows or hides every annotation on the canvas. A no-op when the canvas
/// already says so.
pub(crate) fn set_shown(viewer: &Viewer, shown: bool) {
    {
        let mut state = viewer.state.borrow_mut();
        if state.annotations_hidden != shown {
            return;
        }
        state.annotations_hidden = !shown;
    }
    sync_action(viewer, shown);
    if !shown {
        let_go(viewer);
    }
    render_again(viewer);
    super::selection::redraw(viewer);
    super::annotations::update_annotation_controls(viewer);
    if shown {
        viewer.info(&tr("view-annotations-shown"));
    } else {
        viewer.info(&tr_args(
            "view-annotations-hidden",
            &[(
                "keys",
                accel_label(shortcuts::SHOW_ANNOTATIONS.accel)
                    .unwrap_or_default()
                    .into(),
            )],
        ));
    }
}

/// The action's state follows the window's, whoever changed it — the menu
/// check item reads it.
fn sync_action(viewer: &Viewer, shown: bool) {
    if let Some(action) = viewer
        .window()
        .and_then(|window| window.lookup_action(shortcuts::SHOW_ANNOTATIONS.action))
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        action.set_state(&shown.to_variant());
    }
}

/// Lets go of everything that would act on an annotation nobody can see: an
/// armed annotation tool or drawn signature, and in every tab the selected
/// annotation and any drag or placement in flight.
fn let_go(viewer: &Viewer) {
    let armed = {
        let state = viewer.state.borrow();
        state.active_tool.is_some() || state.signature.armed.is_some()
    };
    if armed {
        super::annotations::disarm(viewer);
    }
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.selected_annotation = None;
        session.annotation_drag = None;
        session.placement = None;
    }
    super::tabs::for_each_parked_session_mut(viewer, |session| {
        session.selected_annotation = None;
    });
}

/// Renders the pages in view again under the new setting, keeping each old
/// bitmap up until its replacement lands (as a preview refresh does), so the
/// pages do not flash blank. Renders in flight under the old setting are
/// cancelled and forgotten, so none of them can land afterwards.
fn render_again(viewer: &Viewer) {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        for (_, active) in session.active.drain().chain(session.active_tiles.drain()) {
            active.cancellation.cancel();
        }
        for page in &mut session.pages {
            if matches!(page.state, PageState::Rendered | PageState::Failed) {
                page.state = PageState::Idle;
            }
            for tile in std::mem::take(&mut page.tiles).into_values() {
                page.overlay.remove_overlay(&tile);
            }
            page.tile_dpi = 0;
            page.tile_generation += 1;
            page.tile_failed_dpi = 0;
        }
    }
    // After the borrow: the pass takes the state again.
    super::render::update_viewport(viewer);
}

#[cfg(test)]
mod tests;
