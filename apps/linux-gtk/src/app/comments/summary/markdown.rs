//! The Markdown summary: a heading with the document's name and count,
//! one section per page, and per thread a numbered heading (type, author,
//! date, status), its colour, its text quoted and its replies as a list.
//!
//! Everything the file carried is escaped, so a comment reading `# Done`
//! or `*see below*` shows those characters instead of turning into a
//! heading or emphasis.

use std::fmt::Write as _;

use super::{author, color, date, kind, page_number, status, Summary};
use crate::app::comments::model::{CardModel, ReplyModel};
use crate::app::i18n::{tr, tr_args};

/// The Markdown text of `summary`.
pub(crate) fn markdown(summary: &Summary) -> String {
    let mut out = String::new();
    let heading = tr_args(
        "comments-export-heading",
        &[("document", summary.document.clone().into())],
    );
    let _ = writeln!(out, "# {}\n", escape_line(&heading));
    let _ = writeln!(out, "{}", escape_line(&summary.count_line()));
    let mut page = None;
    for (index, thread) in summary.threads.iter().enumerate() {
        if page != Some(thread.page) {
            page = Some(thread.page);
            let title = tr_args(
                "comments-filter-page-number",
                &[("page", (page_number(thread) as i64).into())],
            );
            let _ = writeln!(out, "\n## {}", escape_line(&title));
        }
        write_thread(&mut out, index + 1, thread);
    }
    out
}

fn write_thread(out: &mut String, number: usize, thread: &CardModel) {
    let mut facts = vec![kind(thread), author(thread.author.as_deref())];
    facts.extend(thread.date.as_ref().map(date));
    facts.push(status(thread));
    let facts: Vec<String> = facts.iter().map(|fact| escape_line(fact)).collect();
    let _ = writeln!(out, "\n### {number}. {}\n", facts.join(" · "));
    if let Some(value) = thread.color {
        let line = tr_args("comments-export-color", &[("color", color(value).into())]);
        let _ = writeln!(out, "{}\n", escape_line(&line));
    }
    for line in body(&thread.text) {
        if line.is_empty() {
            let _ = writeln!(out, ">");
        } else {
            let _ = writeln!(out, "> {line}");
        }
    }
    if !thread.replies.is_empty() {
        let _ = writeln!(out);
    }
    for reply in &thread.replies {
        write_reply(out, reply);
    }
}

/// `- **Ben** · 2026-12-11 09:00 UTC: Done`, further lines indented
/// under it.
fn write_reply(out: &mut String, reply: &ReplyModel) {
    let mut who = format!("**{}**", escape_line(&author(reply.author.as_deref())));
    if let Some(when) = reply.date.as_ref() {
        let _ = write!(who, " · {}", date(when));
    }
    let mut lines = body(&reply.text).into_iter();
    let first = lines.next().unwrap_or_default();
    let _ = writeln!(out, "- {who}: {first}");
    for line in lines {
        let _ = writeln!(out, "  {line}");
    }
}

/// A comment's text as escaped lines; "(no text)" in italics when it has
/// none.
fn body(text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() {
        return vec![format!("*{}*", escape_line(&tr("comments-export-no-text")))];
    }
    // A PDF may end a line with a lone carriage return, which `lines` keeps.
    text.replace("\r\n", "\n")
        .split(['\n', '\r'])
        .map(|line| escape_line(line.trim_end()))
        .collect()
}

/// `line` with every character Markdown would read as markup escaped:
/// inline markup and entities anywhere, block markers (`#`, `>`, list bullets and
/// numbers) at its start.
pub(super) fn escape_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let leading = line.len() - line.trim_start().len();
    let (indent, rest) = line.split_at(leading);
    // Leading spaces would make an indented code block.
    out.push_str(&indent.replace(' ', "&#32;").replace('\t', "&#9;"));
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    for (at, character) in rest.chars().enumerate() {
        let block_marker = at == 0 && matches!(character, '#' | '-' | '+' | '=')
            || (digits > 0 && at == digits && matches!(character, '.' | ')'));
        if block_marker
            || matches!(
                character,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '&'
            )
        {
            out.push('\\');
        }
        out.push(character);
    }
    out
}
