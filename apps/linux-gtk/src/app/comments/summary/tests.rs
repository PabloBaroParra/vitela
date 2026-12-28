use pdf_document::{AnnotationId, Color, PdfDate, PdfDateOffset, Rect};

use super::csv::field_text;
use super::markdown::escape_line;
use super::*;
use crate::app::comments::filter::CommentKind;
use crate::app::comments::model::{CardKey, ReplyModel};
use crate::app::i18n::{speak, Language};

fn when(day: u8, offset: PdfDateOffset) -> PdfDate {
    PdfDate {
        year: 2026,
        month: 12,
        day,
        hour: 9,
        minute: 5,
        second: 0,
        offset,
    }
}

fn thread(id: u64, page: usize, author: Option<&str>, text: &str) -> CardModel {
    CardModel {
        key: CardKey::Annotation(AnnotationId(id)),
        annotation: Some(AnnotationId(id)),
        page,
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        author: author.map(str::to_string),
        date: None,
        text: text.to_string(),
        replies: Vec::new(),
        resolved: false,
        locked: false,
        text_editable: true,
        kind: CommentKind::Note,
        color: None,
    }
}

fn reply(author: Option<&str>, date: Option<PdfDate>, text: &str) -> ReplyModel {
    ReplyModel {
        annotation: None,
        author: author.map(str::to_string),
        date,
        text: text.to_string(),
    }
}

/// Two threads on page 1 (a resolved yellow highlight with two replies,
/// an anonymous note) and one on page 3.
fn review() -> Summary {
    let mut highlight = thread(1, 0, Some("Ana"), "Check the totals");
    highlight.kind = CommentKind::Highlight;
    highlight.color = Some(Color {
        r: 255,
        g: 230,
        b: 0,
    });
    highlight.resolved = true;
    highlight.date = Some(when(10, PdfDateOffset::Utc));
    highlight.replies = vec![
        reply(
            Some("Ben"),
            Some(when(
                11,
                PdfDateOffset::Plus {
                    hours: 1,
                    minutes: 0,
                },
            )),
            "Fixed",
        ),
        reply(None, None, "Thanks\nsee page 4"),
    ];
    let anonymous = thread(2, 0, None, "Typo");
    let mut later = thread(3, 2, Some("Ana"), "Missing figure");
    later.date = Some(when(
        12,
        PdfDateOffset::Minus {
            hours: 5,
            minutes: 30,
        },
    ));
    Summary {
        document: "report.pdf".into(),
        threads: vec![highlight, anonymous, later],
        total: 3,
    }
}

#[test]
fn markdown_lists_threads_per_page_with_their_replies() {
    assert_eq!(
        markdown(&review()),
        "# Comments on report.pdf\n\
         \n\
         3 comments.\n\
         \n\
         ## Page 1\n\
         \n\
         ### 1. Highlight · Ana · 2026-12-10 09:05 UTC · Resolved\n\
         \n\
         Color: #FFE600\n\
         \n\
         > Check the totals\n\
         \n\
         - **Ben** · 2026-12-11 09:05 +01:00: Fixed\n\
         - **No author**: Thanks\n\
         \x20 see page 4\n\
         \n\
         ### 2. Note · No author · Open\n\
         \n\
         > Typo\n\
         \n\
         ## Page 3\n\
         \n\
         ### 3. Note · Ana · 2026-12-12 09:05 -05:30 · Open\n\
         \n\
         > Missing figure\n"
    );
}

#[test]
fn markdown_says_when_only_the_shown_comments_are_listed() {
    let mut summary = review();
    summary.total = 12;
    let text = markdown(&summary);
    assert!(
        text.contains("\n3 of 12 comments: the ones the search and filters show.\n"),
        "{text}"
    );
}

#[test]
fn markdown_keeps_a_quoted_blank_line_and_marks_a_missing_text() {
    let summary = Summary {
        document: "a.pdf".into(),
        threads: vec![
            thread(1, 0, None, "First\n\nThird"),
            thread(2, 0, None, "  "),
        ],
        total: 2,
    };
    let text = markdown(&summary);
    assert!(text.contains("> First\n>\n> Third\n"), "{text}");
    assert!(text.contains("> *(no text)*\n"), "{text}");
}

#[test]
fn markdown_escapes_what_the_file_carried() {
    assert_eq!(escape_line("# Done"), "\\# Done");
    assert_eq!(escape_line("- item"), "\\- item");
    assert_eq!(escape_line("1. first"), "1\\. first");
    assert_eq!(escape_line("> quoted"), "\\> quoted");
    assert_eq!(
        escape_line("*see* [link](x) <b>"),
        "\\*see\\* \\[link\\](x) \\<b\\>"
    );
    assert_eq!(escape_line("a_b | c"), "a\\_b \\| c");
    assert_eq!(escape_line("    code"), "&#32;&#32;&#32;&#32;code");
    assert_eq!(escape_line("2024 total. Done!"), "2024 total. Done!");
    assert_eq!(escape_line("&lt;b&gt; & co"), "\\&lt;b\\&gt; \\& co");
    let mut summary = review();
    summary.threads[1].author = Some("*Eve*".into());
    assert!(markdown(&summary).contains("### 2. Note · \\*Eve\\* · Open"));
}

/// Neither an author's name nor a lone carriage return, which Markdown
/// reads as a line end, starts a heading of its own.
#[test]
fn markdown_text_cannot_forge_a_heading() {
    let mut forged = thread(1, 0, Some("Ana\r\n\n# Approved"), "ok\r# Signed");
    forged.replies = vec![reply(Some("Ben\r## Page 9"), None, "y\r## Page 8")];
    let summary = Summary {
        document: "a.pdf".into(),
        threads: vec![forged, thread(2, 0, Some(" \n"), "z")],
        total: 2,
    };
    let text = markdown(&summary);
    for line in [
        "### 1. Note · Ana # Approved · Open\n",
        "> ok\n> \\# Signed\n",
        "- **Ben ## Page 9**: y\n  \\## Page 8\n",
        "### 2. Note · No author · Open\n",
    ] {
        assert!(text.contains(line), "{line:?} is not in {text}");
    }
}

#[test]
fn csv_has_one_row_per_comment_replies_included() {
    assert_eq!(
        csv(&review()),
        "\u{FEFF}Thread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n\
         1,1,Highlight,Comment,Ana,2026-12-10 09:05 UTC,#FFE600,Resolved,Check the totals\r\n\
         1,1,Highlight,Reply,Ben,2026-12-11 09:05 +01:00,#FFE600,Resolved,Fixed\r\n\
         1,1,Highlight,Reply,No author,,#FFE600,Resolved,\"Thanks\nsee page 4\"\r\n\
         2,1,Note,Comment,No author,,,Open,Typo\r\n\
         3,3,Note,Comment,Ana,2026-12-12 09:05 -05:30,,Open,Missing figure\r\n"
    );
}

#[test]
fn csv_quotes_and_defuses_fields() {
    assert_eq!(field_text("plain"), "plain");
    assert_eq!(field_text("a, b"), "\"a, b\"");
    assert_eq!(field_text("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(
        field_text("=HYPERLINK(\"x\")"),
        "\"'=HYPERLINK(\"\"x\"\")\""
    );
    assert_eq!(field_text("+1"), "'+1");
    assert_eq!(field_text("-1"), "'-1");
    assert_eq!(field_text("@SUM(A1)"), "'@SUM(A1)");
    assert_eq!(field_text("\tx"), "'\tx");
}

/// Where the list separator is `;`, as in Spanish, a spreadsheet starts a
/// cell after each one, whatever the quotes say.
#[test]
fn csv_defuses_a_formula_in_the_middle_of_a_field() {
    assert_eq!(field_text("ok;=1+1"), "ok;'=1+1");
    assert_eq!(field_text("ok; \"=1"), "\"ok; \"\"'=1\"");
    assert_eq!(field_text("a\n\t@x"), "\"a\n\t'@x\"");
    assert_eq!(field_text("a\r-1"), "\"a\r'-1\"");
    assert_eq!(field_text(" =1"), " '=1");
    assert_eq!(field_text("a-b; c = d"), "a-b; c = d");
}

#[test]
fn an_empty_summary_is_its_heading_alone() {
    let summary = Summary {
        document: "a.pdf".into(),
        threads: Vec::new(),
        total: 0,
    };
    assert_eq!(markdown(&summary), "# Comments on a.pdf\n\n0 comments.\n");
    assert_eq!(
        csv(&summary),
        "\u{FEFF}Thread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n"
    );
}

#[test]
fn the_summary_follows_the_ui_language() {
    let _spanish = speak(Language::Spanish);
    let mut summary = review();
    summary.total = 5;
    let text = markdown(&summary);
    assert!(
        text.starts_with("# Comentarios de report.pdf\n\n"),
        "{text}"
    );
    assert!(
        text.contains("3 de 5 comentarios: los que muestran la búsqueda y los filtros."),
        "{text}"
    );
    assert!(text.contains("## Página 1"), "{text}");
    assert!(
        text.contains("### 1. Resaltado · Ana · 2026-12-10 09:05 UTC · Resuelto"),
        "{text}"
    );
    assert!(text.contains("### 2. Nota · Sin autor · Abierto"), "{text}");
    let table = csv(&summary);
    assert!(
        table.starts_with("\u{FEFF}Hilo,Página,Tipo,Entrada,Autor,Fecha,Color,Estado,Texto\r\n"),
        "{table}"
    );
    assert!(table.contains(",Respuesta,Ben,"), "{table}");
}

#[test]
fn a_file_name_extension_picks_the_format() {
    assert_eq!(Format::of_extension("md"), Some(Format::Markdown));
    assert_eq!(Format::of_extension("Markdown"), Some(Format::Markdown));
    assert_eq!(Format::of_extension("CSV"), Some(Format::Csv));
    assert_eq!(Format::of_extension("txt"), None);
    assert_eq!(Format::Csv.extension(), "csv");
}
