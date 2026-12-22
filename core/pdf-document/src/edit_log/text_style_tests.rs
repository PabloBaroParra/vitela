//! `Command::SetTextStyle`: the size and the colour of texts of one page
//! (#958), as the log sees them.

use super::*;
use crate::content::{ContentItemId, FontKind, LineAnchor};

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
    Command::SetTextStyle {
        texts: vec![StyledText {
            lines: vec![(0..).zip(pages).map(|(id, page)| run(id, *page)).collect()],
            anchor: LineAnchor::Center,
        }],
        size,
        fill,
        boxes: Vec::new(),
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
