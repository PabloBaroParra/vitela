//! A review summary of comment threads as a plain file (issue #911):
//! Markdown to read, CSV for a spreadsheet. Pure — no widget, no file —
//! so what the export writes is pinned by unit tests.
//!
//! Headings, labels and values follow the UI language. Dates are written
//! as `YYYY-MM-DD HH:MM` with their UTC offset, the same in every language,
//! so a summary sorts and reads the same wherever it is opened.

mod csv;
mod markdown;

use pdf_document::{Color, PdfDate, PdfDateOffset};

use super::model::CardModel;
use crate::app::i18n::{tr, tr_args};

pub(crate) use csv::csv;
pub(crate) use markdown::markdown;

/// The two formats the export offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Markdown,
    Csv,
}

impl Format {
    /// The extension a file of this format is given.
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Csv => "csv",
        }
    }

    /// The format a file name's extension asks for, when it names one.
    pub(crate) fn of_extension(extension: &str) -> Option<Self> {
        let extension = extension.to_ascii_lowercase();
        match extension.as_str() {
            "md" | "markdown" => Some(Self::Markdown),
            "csv" => Some(Self::Csv),
            _ => None,
        }
    }

    /// The text of `summary` in this format.
    pub(crate) fn write(self, summary: &Summary) -> String {
        match self {
            Self::Markdown => markdown(summary),
            Self::Csv => csv(summary),
        }
    }
}

/// What a summary lists.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Summary {
    /// The document's file name, for the Markdown heading.
    pub(crate) document: String,
    /// The threads, in column order.
    pub(crate) threads: Vec<CardModel>,
    /// How many threads the document holds: more than `threads.len()` when
    /// only the shown ones are exported.
    pub(crate) total: usize,
}

impl Summary {
    /// Whether this lists only part of the document's threads.
    fn partial(&self) -> bool {
        self.threads.len() < self.total
    }

    /// "12 comments." or "5 of 12 comments: the ones … show."
    fn count_line(&self) -> String {
        let shown = self.threads.len() as i64;
        let count = self.total as i64;
        if self.partial() {
            tr_args(
                "comments-export-count-shown",
                &[("shown", shown.into()), ("count", count.into())],
            )
        } else {
            tr_args("comments-export-count-all", &[("count", count.into())])
        }
    }
}

/// The 1-based page number a thread's page index is shown as.
fn page_number(thread: &CardModel) -> usize {
    thread.page + 1
}

fn kind(thread: &CardModel) -> String {
    tr(thread.kind.label_key())
}

/// On one line: a name with a line break would start a heading of its own.
fn author(author: Option<&str>) -> String {
    let words: Vec<&str> = author.unwrap_or_default().split_whitespace().collect();
    if words.is_empty() {
        tr("comments-filter-no-author")
    } else {
        words.join(" ")
    }
}

fn status(thread: &CardModel) -> String {
    tr(if thread.resolved {
        "comments-resolved"
    } else {
        "comments-export-open"
    })
}

/// `#RRGGBB`.
fn color(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

/// `2026-12-10 09:05 UTC`, `2026-12-10 09:05 +01:00`.
fn date(date: &PdfDate) -> String {
    let offset = match date.offset {
        PdfDateOffset::Utc => "UTC".to_string(),
        PdfDateOffset::Plus { hours, minutes } => format!("+{hours:02}:{minutes:02}"),
        PdfDateOffset::Minus { hours, minutes } => format!("-{hours:02}:{minutes:02}"),
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} {offset}",
        date.year, date.month, date.day, date.hour, date.minute
    )
}

#[cfg(test)]
mod tests;
