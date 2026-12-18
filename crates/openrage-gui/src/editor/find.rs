//! Find and replace in the text editor (Ctrl+F, Ctrl+H): where a text occurs, which occurrence is next, and
//! the text with occurrences replaced.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::EditorWindow;

/// How many bytes at the start of `text` are `query`, if it starts with it. Without `match_case`, letters are
/// compared in lower case one by one, so the length is that of the text's own letters (it can differ from the
/// query's: "İ" and "i̇").
fn match_len(text: &str, query: &str, match_case: bool) -> Option<usize> {
    if match_case {
        return text.starts_with(query).then_some(query.len());
    }
    let mut letters = text.chars();
    let mut len = 0;
    for wanted in query.chars() {
        let letter = letters.next()?;
        if letter != wanted && !letter.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        len += letter.len_utf8();
    }
    Some(len)
}

/// Every place `query` occurs in `text`, as byte ranges in order; they do not overlap. None for an empty query.
pub fn matches(text: &str, query: &str, match_case: bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        match match_len(rest, query, match_case) {
            Some(len) if len > 0 => {
                found.push(at..at + len);
                at += len;
            }
            _ => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// The match to go to from byte `from`: forwards the first that starts there or later, backwards the last that
/// starts before it; past the last or the first one it goes round. `None` without matches.
pub fn step(found: &[Range<usize>], from: usize, forwards: bool) -> Option<usize> {
    if found.is_empty() {
        return None;
    }
    let later = found.partition_point(|m| m.start < from);
    Some(if forwards { later % found.len() } else { later.checked_sub(1).unwrap_or(found.len() - 1) })
}

/// `text` with every match replaced by `with`, and how many there were.
pub fn replace_all(text: &str, query: &str, with: &str, match_case: bool) -> (String, usize) {
    let found = matches(text, query, match_case);
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for m in &found {
        out.push_str(&text[copied..m.start]);
        out.push_str(with);
        copied = m.end;
    }
    out.push_str(&text[copied..]);
    (out, found.len())
}

/// Selects the match to go to from `from` and names it in the bar ("3 of 12"); says so when there is none.
/// Returns where the selected match starts.
fn select(win: &EditorWindow, from: usize, forwards: bool) -> Option<usize> {
    let text = win.get_text();
    let query = win.get_find_text();
    let found = matches(&text, &query, win.get_find_match_case());
    let Some(i) = step(&found, from, forwards) else {
        win.set_find_failed(!query.is_empty());
        win.set_find_status(if query.is_empty() { "" } else { "No results" }.into());
        if !query.is_empty() {
            win.invoke_select_range(0, 0);
        }
        return None;
    };
    let m = &found[i];
    win.set_find_failed(false);
    win.set_find_status(format!("{} of {}", i + 1, found.len()).into());
    win.invoke_select_range(offset(m.start), offset(m.end));
    Some(m.start)
}

/// A byte offset as the text field takes it.
fn offset(at: usize) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

/// Wires the find and replace bar of an editor window.
pub(super) fn wire(win: &EditorWindow) {
    // Where the selected match starts: the search goes on from there. The text field does not tell where its
    // cursor is, so a search starts at the top and then walks from match to match.
    let at = Rc::new(Cell::new(0usize));

    let (w, pos) = (win.as_weak(), Rc::clone(&at));
    win.on_find_edited(move || {
        let Some(win) = w.upgrade() else { return };
        // The match the search stands on stays selected while more of it is typed.
        pos.set(select(&win, pos.get(), true).unwrap_or(0));
    });

    let (w, pos) = (win.as_weak(), Rc::clone(&at));
    win.on_find_step(move |forwards| {
        let Some(win) = w.upgrade() else { return };
        let from = if forwards { pos.get() + 1 } else { pos.get() };
        pos.set(select(&win, from, forwards).unwrap_or(0));
    });

    let (w, pos) = (win.as_weak(), Rc::clone(&at));
    win.on_replace_one(move || {
        let Some(win) = w.upgrade() else { return };
        let text = win.get_text();
        let query = win.get_find_text();
        let with = win.get_replace_text();
        let found = matches(&text, &query, win.get_find_match_case());
        // The match the search stands on; if the text changed under it, the next one is only selected.
        let Some(m) = found.iter().find(|m| m.start == pos.get()) else {
            pos.set(select(&win, pos.get(), true).unwrap_or(0));
            return;
        };
        let mut changed = String::with_capacity(text.len() + with.len());
        changed.push_str(&text[..m.start]);
        changed.push_str(&with);
        changed.push_str(&text[m.end..]);
        let after = m.start + with.len();
        win.set_text(changed.into());
        win.set_modified(true);
        pos.set(select(&win, after, true).unwrap_or(0));
    });

    let (w, pos) = (win.as_weak(), at);
    win.on_replace_all(move || {
        let Some(win) = w.upgrade() else { return };
        let (changed, count) =
            replace_all(&win.get_text(), &win.get_find_text(), &win.get_replace_text(), win.get_find_match_case());
        if count == 0 {
            pos.set(select(&win, 0, true).unwrap_or(0));
            return;
        }
        win.set_text(changed.into());
        win.set_modified(true);
        pos.set(0);
        win.invoke_select_range(0, 0);
        win.set_find_failed(false);
        win.set_find_status(format!("{count} replaced").into());
    });
}
