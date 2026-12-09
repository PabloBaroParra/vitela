//! Sending one rail thumbnail to pdfium and bringing its result back to the
//! main thread.

use pdf_render::DocumentHandle;

use super::{Queued, Rail};
use crate::app::state::Viewer;
use crate::app::thumbnails::ThumbnailKey;

/// One row's thumbnail to render.
pub(super) struct Ask {
    pub(super) handle: DocumentHandle,
    pub(super) row: usize,
    pub(super) key: ThumbnailKey,
    /// The page's width, for the DPI that makes it `key.width` wide. The
    /// tests' stand-in renders nothing, so it has no DPI to work out.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) width_pt: f32,
    /// The cache generation it is asked in, checked when it lands.
    pub(super) generation: u64,
}

/// Renders `ask` off the main thread at thumbnail priority — behind every
/// page the canvas asks for — and lands it through [`super::land`].
#[cfg(not(test))]
pub(super) fn send(viewer: &Viewer, rail: &Rail, ask: Ask) {
    use gtk::glib;
    use pdf_render::{PdfiumRenderer, Priority, RenderError, RenderOptions};

    let request = rail.next_request();
    let target_width = ask.key.width * ask.key.scale;
    let asked_at = crate::app::perf::now();
    let (sent, landed) = futures_channel::oneshot::channel();
    let cancellation = PdfiumRenderer::new().render_page_then(
        ask.handle,
        ask.row as u32,
        crate::app::thumbnails::thumbnail_dpi(ask.width_pt, target_width),
        None,
        RenderOptions::new(),
        Priority::Thumbnail,
        move |result| {
            let _ = sent.send(result.and_then(|bitmap| crate::app::render::rendered_page(&bitmap)));
        },
    );
    rail.queued(
        ask.row,
        Queued {
            key: ask.key,
            generation: ask.generation,
            request,
            cancellation: Some(cancellation),
        },
    );
    glib::spawn_future_local({
        let viewer = viewer.clone();
        let rail = rail.clone();
        async move {
            let result = landed.await.unwrap_or(Err(RenderError::ActorShutDown));
            let painted = result.is_ok();
            super::land(&viewer, &rail, &ask, request, result);
            crate::app::perf::finish(
                "rail.land",
                asked_at,
                &[("row", ask.row.into()), ("ok", painted.into())],
            );
        }
    });
}

/// The tests' stand-in: the render is recorded (`tests::capture`) and,
/// unless the test holds it, lands at once with a blank bitmap as wide as
/// the real one would be. Nothing reaches pdfium — a test session has no
/// document behind it.
#[cfg(test)]
pub(super) fn send(viewer: &Viewer, rail: &Rail, ask: Ask) {
    let request = rail.next_request();
    let Some(hold) = super::tests::capture(&ask) else {
        return;
    };
    rail.queued(
        ask.row,
        Queued {
            key: ask.key,
            generation: ask.generation,
            request,
            cancellation: None,
        },
    );
    let width = (ask.key.width * ask.key.scale).max(1) as u32;
    let blank = crate::app::state::RenderedPage {
        width,
        height: 1,
        stride: width * 4,
        pixels: vec![255; width as usize * 4],
    };
    if hold {
        super::tests::hold(viewer, rail, ask, request, blank);
    } else {
        super::land(viewer, rail, &ask, request, Ok(blank));
    }
}
