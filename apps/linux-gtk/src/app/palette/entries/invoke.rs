//! What each [`Target`] runs and whether it can run now.
//!
//! Every arm calls the function the matching button or accelerator already
//! calls, after at most a screen switch to where that button lives (the
//! tools page for annotation, form and signing entries, Organize for Add
//! PDFs, the editor for Find, Go to page and the side panels); nothing here decides a permission. Refusal
//! text comes from the `*_refusal` gates, the "no document" text from the
//! message the feature itself shows when invoked without one, and undo/redo
//! from their action's `is_enabled()`. [`run`] assumes the caller already
//! asked [`availability`]: `PaletteEntry::run` does, for every target.

use gtk::prelude::*;
use gtk::ApplicationWindow;

use super::{Availability, ClickTool, Target, WindowAction};
use crate::app::comments::SummaryFormat;
use crate::app::home::{self, tools::open_tool, EDITOR_PAGE};
use crate::app::i18n::tr;
use crate::app::mode_bar::Mode;
use crate::app::organize::ORGANIZE_PAGE;
use crate::app::state::{FieldKind, HomeTool, Tool, Viewer};
use crate::app::tools_panel::{ANNOTATE_PAGE, FILL_SIGN_PAGE};

/// A quarter-turn clockwise, the delta the Organize rotate buttons record;
/// its negation is their anticlockwise turn.
const QUARTER_TURN_DEGREES: i32 = 90;

pub(super) fn availability(target: Target, viewer: &Viewer) -> Availability {
    let has_document = viewer.state.borrow().session.is_some();
    let refusal = match target {
        Target::Mode(mode) => mode_refusal(mode, viewer, has_document),
        Target::Action(action) => action_refusal(action, viewer, has_document),
        Target::Annotation(_) => document_then(has_document, "annotate-no-document", || {
            viewer.annotation_editing_refusal()
        }),
        Target::FormField(_) => document_then(has_document, "forms-no-document", || {
            crate::app::forms::structural_edit_refusal(viewer)
        }),
        Target::Click(tool) => click_refusal(tool, viewer, has_document),
    };
    match refusal {
        Some(reason) => Availability::Refused(reason),
        None => Availability::Available,
    }
}

/// `Err` with the status line's text when the door ran and reported a
/// failure; only the whole-document turns can, since they are the only doors
/// here that answer whether they did anything.
pub(super) fn run(
    target: Target,
    window: &ApplicationWindow,
    viewer: &Viewer,
) -> Result<(), String> {
    match target {
        Target::Mode(mode) => mode.open(window, viewer),
        Target::Action(action) => {
            // `win.find`, `win.go-to-page` and the panel toggles act only
            // while the editor is up; with a document open (the entries are
            // refused without one), running one from Home or Organize takes
            // the user to the editor first.
            let editor_only = matches!(
                action,
                WindowAction::Find
                    | WindowAction::GoToPage
                    | WindowAction::TogglePages
                    | WindowAction::ToggleTools
                    | WindowAction::ShowAnnotations
            );
            if editor_only && viewer.view_stack.visible_child_name().as_deref() != Some(EDITOR_PAGE)
            {
                home::show_editor(viewer);
            }
            ActionGroupExt::activate_action(window, action.shortcut().action, None);
        }
        Target::Annotation(tool) => arm_annotation(viewer, tool),
        Target::FormField(kind) => arm_form_field(viewer, kind),
        Target::Click(tool) => return run_click(tool, window, viewer),
    }
    Ok(())
}

/// With no document, `no_document`'s message; otherwise whatever `gate` says.
fn document_then(
    has_document: bool,
    no_document: &str,
    gate: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if has_document {
        gate()
    } else {
        Some(tr(no_document))
    }
}

/// Modes are never refused for a missing document: `open_tool` picks one
/// first (decision 3's exception). With a document, the two modes whose
/// door refuses report that refusal; the others are navigation, and the
/// page they land on states its own.
fn mode_refusal(mode: Mode, viewer: &Viewer, has_document: bool) -> Option<String> {
    if !has_document {
        return None;
    }
    match mode {
        Mode::Organize => crate::app::organize::open_refusal(viewer),
        Mode::Protect => crate::app::protect::protection_refusal(viewer),
        Mode::Home | Mode::Edit | Mode::Annotate | Mode::Sign => None,
    }
}

fn action_refusal(action: WindowAction, viewer: &Viewer, has_document: bool) -> Option<String> {
    match action {
        WindowAction::Open | WindowAction::New => None,
        WindowAction::Save | WindowAction::SaveAs => {
            document_then(has_document, "save-no-document", || None)
        }
        WindowAction::Print => {
            document_then(has_document, "print-open-first", || viewer.print_refusal())
        }
        WindowAction::CloseTab => document_then(has_document, "tabs-no-document", || None),
        // A step needs a neighbour to go to; with one document, or none,
        // the key does nothing and the entry says why.
        WindowAction::NextTab | WindowAction::PreviousTab => {
            (!crate::app::tabs::has_other_tab(viewer)).then(|| tr("tabs-no-other-document"))
        }
        WindowAction::Quit | WindowAction::FullScreen | WindowAction::Shortcuts => None,
        WindowAction::Find | WindowAction::FindNext | WindowAction::FindPrevious => {
            document_then(has_document, "search-open-first", || {
                viewer.text_extraction_refusal()
            })
        }
        WindowAction::ZoomIn
        | WindowAction::ZoomOut
        | WindowAction::ActualSize
        | WindowAction::FitWidth
        | WindowAction::FitPage
        | WindowAction::GoToPage
        | WindowAction::TogglePages
        | WindowAction::ToggleTools
        | WindowAction::ShowAnnotations => document_then(has_document, "tabs-no-document", || None),
        WindowAction::Undo => {
            (!viewer.undo_action.is_enabled()).then(|| tr("palette-nothing-to-undo"))
        }
        WindowAction::Redo => {
            (!viewer.redo_action.is_enabled()).then(|| tr("palette-nothing-to-redo"))
        }
    }
}

fn click_refusal(tool: ClickTool, viewer: &Viewer, has_document: bool) -> Option<String> {
    match tool {
        ClickTool::ExportImages => document_then(has_document, "export-no-document", || {
            viewer.text_extraction_refusal()
        }),
        // The header menu's own gate: extraction, then comments to export.
        ClickTool::ExportCommentsMarkdown | ClickTool::ExportCommentsCsv => {
            crate::app::comments::export_refusal(viewer)
        }
        // `begin_flatten`'s gate: the core's permissions and rewrite check.
        ClickTool::FlattenAnnotations => document_then(has_document, "flatten-no-document", || {
            crate::app::write::flatten_refusal(viewer)
        }),
        ClickTool::Watermark => document_then(has_document, "watermark-no-document", || {
            viewer.content_edit_refusal()
        }),
        // A Home tool: from a cold start the door picks a file first, and
        // `begin_compress` reports its own refusals — it needs the whole
        // save snapshot to know them, which is too much to build per search.
        ClickTool::Compress => None,
        ClickTool::AddPdfs => document_then(has_document, "organize-no-document", || {
            crate::app::organize::import_refusal(viewer)
        }),
        ClickTool::Extract => document_then(has_document, "extract-no-document", || {
            extraction_refusal(viewer)
        }),
        ClickTool::Split => document_then(has_document, "split-no-document", || {
            extraction_refusal(viewer)
        }),
        // What opening Organize asks, then the rotate buttons' own gate —
        // the order `organize::rotate_all_pages` asks them in (parity with
        // Organize, user decision 2026-11-13).
        ClickTool::RotateAllRight | ClickTool::RotateAllLeft => {
            document_then(has_document, "organize-no-document", || {
                crate::app::organize::open_refusal(viewer)
                    .or_else(|| crate::app::organize::rotation_refusal(viewer))
            })
        }
        ClickTool::SignWithFile
        | ClickTool::SignWithToken
        | ClickTool::SignWithSystemCertificate => {
            document_then(has_document, "sign-no-document", || {
                crate::app::sign::signing_refusal(viewer)
            })
        }
        ClickTool::DrawSignature => document_then(has_document, "signature-no-document", || {
            viewer.annotation_editing_refusal()
        }),
    }
}

/// The two gates `begin_extract` and `begin_split` check, in their order.
fn extraction_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .text_extraction_refusal()
        .or_else(|| viewer.full_rewrite_refusal())
}

/// Shows the editor with `page` up on the tools panel.
fn show_tools_page(viewer: &Viewer, page: &str) {
    home::show_editor(viewer);
    viewer.tools_stack.set_visible_child_name(page);
}

/// Switches the tool's toggle on, which runs the toggle's own handler —
/// exactly what a click on it does. Already on stays on.
fn arm_annotation(viewer: &Viewer, tool: Tool) {
    show_tools_page(viewer, ANNOTATE_PAGE);
    if let Some((_, button)) = viewer
        .annotation_buttons
        .create
        .iter()
        .find(|(candidate, _)| *candidate == tool)
    {
        button.set_active(true);
    }
}

/// The form-field twin of [`arm_annotation`], on the Fill & Sign page.
fn arm_form_field(viewer: &Viewer, kind: FieldKind) {
    show_tools_page(viewer, FILL_SIGN_PAGE);
    if let Some((_, button)) = viewer
        .forms
        .place
        .iter()
        .find(|(candidate, _)| *candidate == kind)
    {
        button.set_active(true);
    }
}

fn run_click(tool: ClickTool, window: &ApplicationWindow, viewer: &Viewer) -> Result<(), String> {
    match tool {
        ClickTool::ExportImages => crate::app::export::begin_export(viewer),
        ClickTool::ExportCommentsMarkdown => {
            crate::app::comments::export_summary(viewer, SummaryFormat::Markdown)
        }
        ClickTool::ExportCommentsCsv => {
            crate::app::comments::export_summary(viewer, SummaryFormat::Csv)
        }
        ClickTool::FlattenAnnotations => crate::app::write::begin_flatten(window, viewer),
        ClickTool::Watermark => crate::app::content_edit::watermark::begin_watermark(viewer),
        ClickTool::Compress => open_tool(window, viewer, HomeTool::Compress),
        // Add PDFs reports its progress, and offers its cancel, in the
        // Organize header — so the import starts from Organize, as the
        // button's does. `organize::show` refuses on its own terms, and then
        // there is no import to start.
        ClickTool::AddPdfs => {
            if viewer.view_stack.visible_child_name().as_deref() != Some(ORGANIZE_PAGE) {
                crate::app::organize::show(viewer);
            }
            if viewer.view_stack.visible_child_name().as_deref() == Some(ORGANIZE_PAGE) {
                crate::app::organize::show_import_chooser(window, viewer);
            }
        }
        ClickTool::Extract => crate::app::write::begin_extract(window, viewer),
        ClickTool::Split => crate::app::write::begin_split(window, viewer),
        // No screen switch: the turn runs where the user is, and the preview
        // refresh behind it puts the visible screen back after its reopen.
        ClickTool::RotateAllRight => return rotate_all(viewer, QUARTER_TURN_DEGREES),
        ClickTool::RotateAllLeft => return rotate_all(viewer, -QUARTER_TURN_DEGREES),
        // The signing buttons live on Fill & Sign, and a drawn signature is
        // released as soon as that page is left (`signature::connect_signature`),
        // so all four start from there.
        ClickTool::SignWithFile => {
            show_tools_page(viewer, FILL_SIGN_PAGE);
            crate::app::sign::show_pfx_chooser(window, viewer);
        }
        ClickTool::SignWithToken => {
            show_tools_page(viewer, FILL_SIGN_PAGE);
            crate::app::sign::begin_pkcs11_flow(window, viewer);
        }
        ClickTool::SignWithSystemCertificate => {
            show_tools_page(viewer, FILL_SIGN_PAGE);
            crate::app::sign::begin_nss_flow(window, viewer);
        }
        ClickTool::DrawSignature => {
            show_tools_page(viewer, FILL_SIGN_PAGE);
            crate::app::signature::draw_signature(viewer);
        }
    }
    Ok(())
}

/// Turns every page, and reports a refusal or failure as `Err` with the
/// sentence `rotate_all_pages` said on its toast, so the palette does not
/// count a turn that recorded nothing as a recent command.
fn rotate_all(viewer: &Viewer, delta_degrees: i32) -> Result<(), String> {
    if crate::app::organize::rotate_all_pages(viewer, delta_degrees) {
        Ok(())
    } else {
        Err(viewer.last_said().into())
    }
}
