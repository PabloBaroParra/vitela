//! The CSV summary: one row per comment, replies included, under a header
//! row in the UI language — thread number, page, type, entry (comment or
//! reply), author, date, colour, status and text. A reply repeats its
//! thread's number, page, type, colour and status, so a spreadsheet can
//! sort and filter rows without losing which thread each belongs to.
//!
//! RFC 4180: comma-separated, CRLF line ends, a field quoted when it holds
//! a comma, a quote or a line break. UTF-8 with a byte order mark, which
//! spreadsheet apps need to read accented text as such. A text that starts
//! like a formula (`=`, `+`, `-`, `@`, a tab or a carriage return) is
//! prefixed with `'`: comments come from whoever wrote the PDF, and opening
//! their summary must never run one (OWASP "CSV injection"). So is a formula
//! inside a text after a `;`, a tab or a line break: a spreadsheet whose
//! list separator is `;`, as in Spanish, starts a cell there.

use super::{author, color, date, kind, page_number, status, Summary};
use crate::app::comments::model::CardModel;
use crate::app::i18n::tr;

/// The byte order mark the file opens with.
const BOM: char = '\u{FEFF}';

const HEADER: [&str; 9] = [
    "comments-export-thread",
    "comments-export-page",
    "comments-export-type",
    "comments-export-entry",
    "comments-export-author",
    "comments-export-date",
    "comments-export-color-column",
    "comments-export-status",
    "comments-export-text",
];

/// The CSV text of `summary`.
pub(crate) fn csv(summary: &Summary) -> String {
    let mut out = String::from(BOM);
    let header: Vec<String> = HEADER.iter().map(|key| tr(key)).collect();
    push_row(&mut out, &header);
    for (index, thread) in summary.threads.iter().enumerate() {
        let number = index + 1;
        push_row(
            &mut out,
            &row(
                number,
                thread,
                "comments-export-entry-comment",
                thread.author.as_deref(),
                thread.date.as_ref().map(date),
                &thread.text,
            ),
        );
        for reply in &thread.replies {
            push_row(
                &mut out,
                &row(
                    number,
                    thread,
                    "comments-export-entry-reply",
                    reply.author.as_deref(),
                    reply.date.as_ref().map(date),
                    &reply.text,
                ),
            );
        }
    }
    out
}

fn row(
    number: usize,
    thread: &CardModel,
    entry: &str,
    who: Option<&str>,
    when: Option<String>,
    text: &str,
) -> Vec<String> {
    vec![
        number.to_string(),
        page_number(thread).to_string(),
        kind(thread),
        tr(entry),
        author(who),
        when.unwrap_or_default(),
        thread.color.map(color).unwrap_or_default(),
        status(thread),
        text.trim().to_string(),
    ]
}

fn push_row(out: &mut String, fields: &[String]) {
    let fields: Vec<String> = fields.iter().map(|field| field_text(field)).collect();
    out.push_str(&fields.join(","));
    out.push_str("\r\n");
}

/// One field: defused where a cell could start like a formula, quoted when
/// it must be.
pub(super) fn field_text(field: &str) -> String {
    let defused = defused(field);
    if defused.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", defused.replace('"', "\"\""))
    } else {
        defused
    }
}

/// `field` with a `'` before each formula mark a cell could start with,
/// spaces and quotes before it aside.
fn defused(field: &str) -> String {
    let mut out = String::with_capacity(field.len() + 1);
    if field.starts_with(['\t', '\r']) {
        out.push('\'');
    }
    let mut starts = true;
    for character in field.chars() {
        if starts && matches!(character, '=' | '+' | '-' | '@') {
            out.push('\'');
        }
        starts = match character {
            ';' | '\t' | '\n' | '\r' => true,
            ' ' | '"' => starts,
            _ => false,
        };
        out.push(character);
    }
    out
}
