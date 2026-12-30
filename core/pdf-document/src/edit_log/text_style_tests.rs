//! `Command::SetTextStyle`: the size and the colour of texts of one page
//! (#958), as the log sees them.

use super::*;
use crate::content::{Arrange, ContentItemId, FontKind, LineAlign, LineAnchor};

fn run(id: u64, page: u32) -> TextRun {
    TextRun {
        id: ContentItemId(id),
        page: PageId(page),
        bbox: Rect {
            x: 72.0,
            y: 700.0,
            width: 40.0,
            height: 12.0,
        },
        resource_font_name: "F1".to_string(),
        font_kind: FontKind::Standard14,
        text: "Hello".to_string(),
    }
}

fn styled(pages: &[u32], size: Option<f64>, fill: Option<[f64; 3]>) -> Command {
    arranged(pages, size, fill, None)
}

fn arranged(
    pages: &[u32],
    size: Option<f64>,
    fill: Option<[f64; 3]>,
    arrange: Option<Arrange>,
) -> Command {
    Command::SetTextStyle {
        texts: vec![StyledText {
            lines: vec![(0..).zip(pages).map(|(id, page)| run(id, *page)).collect()],
            anchor: LineAnchor::Center,
        }],
        family: None,
        size,
        fill,
        letter_spacing: None,
        arrange,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

#[test]
fn a_text_style_is_one_inert_step_that_undoes_by_popping() {
    let mut document = Document::blank();
    let untouched = document.clone();
    let mut log = EditLog::new();
    let command = styled(&[0, 0], Some(14.0), Some([1.0, 0.0, 0.0]));
    assert!(command.is_content_edit());
    assert!(!command.is_batchable());
    assert!(!command.is_page_structure_edit());
    assert_eq!(command.inverse(), command);

    assert!(log.apply(&mut document, command.clone()));
    assert_eq!(document, untouched);
    assert!(log.undo(&mut document));
    assert!(log.entries().is_empty());
    assert!(log.redo(&mut document));
    assert_eq!(log.entries(), [command]);
}

#[test]
fn a_text_style_that_could_not_be_written_is_never_logged() {
    let red = Some([1.0, 0.0, 0.0]);
    for refused in [
        styled(&[], Some(14.0), red),
        styled(&[0, 1], Some(14.0), red),
        styled(&[0], None, None),
        styled(&[0], Some(0.0), None),
        styled(&[0], Some(-3.0), red),
        styled(&[0], Some(f64::NAN), None),
        styled(&[0], None, Some([1.0, 1.5, 0.0])),
        styled(&[0], None, Some([f64::NAN, 0.0, 0.0])),
    ] {
        let mut log = EditLog::new();
        assert!(
            !log.apply(&mut Document::blank(), refused.clone()),
            "{refused:?}"
        );
        assert!(log.entries().is_empty());
    }
}

/// Where the lines go is a change of its own (#967).
#[test]
fn an_arrangement_alone_is_a_change_and_a_malformed_one_is_none() {
    let of = |align, leading| arranged(&[0, 0], None, None, Some(Arrange { align, leading }));
    let right = Some(LineAlign::To(LineAnchor::Right));
    for (command, taken) in [
        (of(right, None), true),
        (of(None, Some(14.5)), true),
        (of(right, Some(14.5)), true),
        (of(None, None), false),
        (of(None, Some(0.0)), false),
        (of(None, Some(-14.0)), false),
        (of(right, Some(f64::NAN)), false),
        (of(right, Some(f64::INFINITY)), false),
        (
            arranged(
                &[0, 1],
                None,
                None,
                Some(Arrange {
                    align: right,
                    leading: None,
                }),
            ),
            false,
        ),
        (
            arranged(
                &[0],
                Some(12.0),
                None,
                Some(Arrange {
                    align: None,
                    leading: Some(0.0),
                }),
            ),
            false,
        ),
    ] {
        let mut log = EditLog::new();
        let logged = log.apply(&mut Document::blank(), command.clone());
        assert_eq!(logged, taken, "{command:?}");
    }
}

/// The space between letters is a change of its own too, zero included: that
/// is the font's own (#970).
#[test]
fn a_letter_spacing_alone_is_a_change_unless_it_is_no_number() {
    for (spacing, taken) in [
        (Some(1.5), true),
        (Some(-0.5), true),
        (Some(0.0), true),
        (None, false),
        (Some(f64::NAN), false),
        (Some(f64::INFINITY), false),
    ] {
        let mut command = styled(&[0, 0], None, None);
        let Command::SetTextStyle { letter_spacing, .. } = &mut command else {
            unreachable!("a text style is one");
        };
        *letter_spacing = spacing;
        let mut log = EditLog::new();
        let logged = log.apply(&mut Document::blank(), command);
        assert_eq!(logged, taken, "{spacing:?}");
    }
}

#[test]
fn a_font_family_alone_is_a_change() {
    let mut command = styled(&[0, 0], None, None);
    let Command::SetTextStyle { family, .. } = &mut command else {
        unreachable!("a text style is one");
    };
    *family = Some(FontFamily::Courier);
    let mut document = Document::blank();
    let mut log = EditLog::new();
    assert!(log.apply(&mut document, command.clone()));
    assert!(log.undo(&mut document) && log.entries().is_empty());
    assert!(log.redo(&mut document));
    assert_eq!(log.entries(), [command]);
}

/// Copying a format (#972): bold and the like of the runs, then their size.
#[test]
fn restyles_and_one_style_after_them_are_one_step_and_no_other_mix_is() {
    let bold = |id: u64, page: u32| Command::RestyleTextRun {
        item: run(id, page),
        from: Default::default(),
        to: crate::TextRunLook {
            bold: true,
            ..Default::default()
        },
    };
    let size = |pages: &[u32]| styled(pages, Some(14.0), None);
    for (children, taken) in [
        (vec![bold(0, 0), size(&[0])], true),
        (
            vec![bold(1, 0), bold(0, 0), bold(1, 0), size(&[0, 0])],
            true,
        ),
        // It only says which runs are measured.
        (vec![bold(0, 0), styled(&[0], None, None)], true),
        (vec![size(&[0])], false),
        (vec![styled(&[0], None, None)], false),
        (vec![bold(0, 0), size(&[0]), bold(0, 0)], false),
        (vec![bold(0, 0), size(&[0]), size(&[0])], false),
        (vec![bold(1, 0), size(&[0])], false),
        (vec![bold(0, 1), size(&[0])], false),
        (vec![bold(0, 0), styled(&[0], Some(-1.0), None)], false),
        (vec![Command::RemoveTextRun(run(0, 0)), size(&[0])], false),
    ] {
        let command = Command::Batch(children);
        assert_eq!(command.is_text_format(), taken, "{command:?}");
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert_eq!(log.apply(&mut document, command.clone()), taken);
        if taken {
            assert!(log.undo(&mut document));
            assert!(log.entries().is_empty());
            assert!(log.redo(&mut document));
            assert_eq!(log.entries(), [command]);
        }
    }
}
