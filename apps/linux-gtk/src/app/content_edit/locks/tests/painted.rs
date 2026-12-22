//! The padlock on a locked selection's frame.

use gtk::cairo;

use super::super::badge;
use super::*;

/// How many pixels of the page's layer are inked in a square round `at`
/// (PDF page space), `reach` pixels each way.
fn ink(fixture: &Fixture, at: (f64, f64), reach: usize) -> usize {
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, 700, 1000).expect("surface");
    {
        let context = cairo::Context::new(&surface).expect("context");
        crate::app::selection::draw_highlights(fixture.viewer(), 0, &context);
    }
    let (x, y) = fixture.on_screen(at);
    let (x, y) = (x.round() as usize, y.round() as usize);
    let stride = surface.stride() as usize;
    let data = surface.data().expect("surface data");
    let mut inked = 0;
    for row in y.saturating_sub(reach)..y + reach {
        for column in x.saturating_sub(reach)..x + reach {
            inked += usize::from(data[row * stride + column * 4 + 3] > 0);
        }
    }
    inked
}

/// Each kind of selection: the padlock at the top right corner while it is
/// locked, and no handles.
#[gtk::test]
fn gtk_ui_a_locked_selection_wears_a_padlock_and_no_handles() {
    for (points, corner, opposite) in [
        (&[RED][..], (150.0, 350.0), (100.0, 300.0)),
        (&[RED, BLUE][..], (310.0, 350.0), (100.0, 300.0)),
    ] {
        let fixture = page();
        let viewer = fixture.viewer();
        pick(&fixture, points);
        let (loose, handle) = (ink(&fixture, corner, 9), ink(&fixture, opposite, 9));
        press_lock(viewer);
        let (locked, bare) = (ink(&fixture, corner, 9), ink(&fixture, opposite, 9));
        assert!(locked > loose + 40, "{locked} against {loose}");
        if points.len() == 1 {
            assert!(bare < handle, "no handle there: {bare}, {handle}");
        } else {
            assert_eq!(bare, handle, "the frame is the same");
        }
        press_lock(viewer);
        assert_eq!(ink(&fixture, corner, 9), loose);
    }
}

#[gtk::test]
fn gtk_ui_a_locked_text_block_wears_a_padlock() {
    let fixture = page();
    let viewer = fixture.viewer();
    click(&fixture, ALPHA);
    let bbox = line(viewer, "Alpha").bbox;
    let corner = (bbox.x + bbox.width, bbox.y + bbox.height);
    let loose = ink(&fixture, corner, 9);
    press_lock(viewer);
    assert!(ink(&fixture, corner, 9) > loose + 40);
}

/// Dark lines on a white plate: it reads on any page content, whichever
/// theme the window is in.
#[test]
fn the_padlock_is_dark_on_a_light_plate_and_stays_on_the_page() {
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 40, 40).expect("surface");
    {
        let context = cairo::Context::new(&surface).expect("context");
        // A corner off the page: the badge is pulled back onto it.
        badge::draw(&context, (60.0, -20.0), (40.0, 40.0));
        assert_eq!(context.line_width(), 2.0, "the context is given back");
    }
    let data = surface.data().expect("surface data");
    let opaque = data
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] == 255);
    let light = |pixel: &&[u8; 4]| pixel[..3].iter().all(|part| *part > 240);
    let dark = |pixel: &&[u8; 4]| pixel[1] < 110 && pixel[2] < 110;
    assert!(opaque.clone().filter(light).count() > 40);
    assert!(opaque.filter(dark).count() > 30);
}
