use i_slint_backend_testing::ElementHandle;

use crate::editor::find::{matches, replace_all, step};
use crate::editor::*;
use crate::test_env::main_window;
use crate::{AppWindow, EditorWindow};

fn open_text(ui: &AppWindow, vpath: &str, text: &str) -> EditorWindow {
    open(ui, Document::from_bytes(vpath.into(), text.as_bytes()).expect("text"));
    newest().expect("an editor window")
}

/// Presses the button of this name.
fn press(win: &EditorWindow, label: &str) {
    let button = ElementHandle::find_by_accessible_label(win, label).next().unwrap_or_else(|| panic!("no {label}"));
    button.invoke_accessible_default_action();
}

/// Types `query` into the find field.
fn look_for(win: &EditorWindow, query: &str) {
    win.set_find_text(query.into());
    win.invoke_find_edited();
}

#[test]
fn matches_are_found_in_order_and_do_not_overlap() {
    assert_eq!(matches("abcabc", "bc", true), [1..3, 4..6]);
    assert_eq!(matches("aaaa", "aa", true), [0..2, 2..4]);
    assert_eq!(matches("abc", "x", true), []);
    assert_eq!(matches("abc", "", true), []);
    assert_eq!(matches("", "a", true), []);
}

#[test]
fn letter_case_matters_only_when_asked_for() {
    let exact = matches("Value value VALUE", "value", true);
    assert_eq!((exact.len(), exact.first()), (1, Some(&(6..11))));
    assert_eq!(matches("Value value VALUE", "value", false), [0..5, 6..11, 12..17]);
    // The ranges are of the text's own letters, whatever their length in bytes.
    assert_eq!(matches("xÄy ä", "ä", false), [1..3, 5..7]);
    assert_eq!(matches("größe GRÖSSE", "Ö", false), [2..4, 10..12]);
}

#[test]
fn stepping_goes_round_at_both_ends() {
    let found = matches("a.a.a", "a", true);
    assert_eq!(found, [0..1, 2..3, 4..5]);
    assert_eq!(step(&found, 0, true), Some(0));
    assert_eq!(step(&found, 1, true), Some(1));
    assert_eq!(step(&found, 5, true), Some(0));
    assert_eq!(step(&found, 4, false), Some(1));
    assert_eq!(step(&found, 0, false), Some(2));
    assert_eq!(step(&[], 0, true), None);
}

#[test]
fn replacing_all_counts_what_it_changed() {
    assert_eq!(replace_all("one two one", "one", "1", true), ("1 two 1".into(), 2));
    assert_eq!(replace_all("One two one", "one", "", false), (" two ".into(), 2));
    // What is put in is not looked through again.
    assert_eq!(replace_all("aa", "a", "aa", true), ("aaaa".into(), 2));
    assert_eq!(replace_all("abc", "x", "y", true), ("abc".into(), 0));
}

#[test]
fn typing_in_the_find_field_names_the_first_match_and_enter_goes_on() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one two\none three\nONE");
    look_for(&win, "one");
    assert_eq!((win.get_find_status().as_str(), win.get_find_failed()), ("1 of 3", false));
    win.invoke_find_step(true);
    assert_eq!(win.get_find_status(), "2 of 3");
    win.invoke_find_step(true);
    assert_eq!(win.get_find_status(), "3 of 3");
    win.invoke_find_step(true);
    assert_eq!(win.get_find_status(), "1 of 3");
    win.invoke_find_step(false);
    assert_eq!(win.get_find_status(), "3 of 3");
}

#[test]
fn matching_the_case_narrows_the_matches() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one ONE one");
    look_for(&win, "ONE");
    assert_eq!(win.get_find_status(), "1 of 3");
    win.set_find_match_case(true);
    win.invoke_find_edited();
    assert_eq!(win.get_find_status(), "1 of 1");
}

#[test]
fn a_text_that_is_not_there_is_reported_and_an_empty_field_says_nothing() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one two");
    look_for(&win, "three");
    assert_eq!((win.get_find_status().as_str(), win.get_find_failed()), ("No results", true));
    look_for(&win, "");
    assert_eq!((win.get_find_status().as_str(), win.get_find_failed()), ("", false));
}

#[test]
fn replace_changes_the_selected_match_and_moves_to_the_next() {
    let ui = main_window();
    ui.set_edit_mode(true);
    let win = open_text(&ui, "a.txt", "one two one");
    look_for(&win, "one");
    win.set_replace_text("1".into());
    win.invoke_find_step(true);
    assert_eq!(win.get_find_status(), "2 of 2");
    win.invoke_replace_one();
    assert_eq!(win.get_text(), "one two 1");
    assert!(win.get_modified());
    assert_eq!(win.get_find_status(), "1 of 1");
    win.invoke_replace_one();
    assert_eq!(win.get_text(), "1 two 1");
    assert_eq!((win.get_find_status().as_str(), win.get_find_failed()), ("No results", true));
}

#[test]
fn replace_all_changes_every_match_and_says_how_many() {
    let ui = main_window();
    ui.set_edit_mode(true);
    let win = open_text(&ui, "a.txt", "one two One");
    look_for(&win, "one");
    win.set_replace_text("three".into());
    win.invoke_replace_all();
    assert_eq!(win.get_text(), "three two three");
    assert!(win.get_modified());
    assert_eq!((win.get_find_status().as_str(), win.get_find_failed()), ("2 replaced", false));
}

#[test]
fn replace_all_without_a_match_leaves_the_text_untouched() {
    let ui = main_window();
    ui.set_edit_mode(true);
    let win = open_text(&ui, "a.txt", "one two");
    look_for(&win, "three");
    win.invoke_replace_all();
    assert_eq!(win.get_text(), "one two");
    assert!(!win.get_modified());
    assert!(win.get_find_failed());
}

#[test]
fn the_shortcuts_show_the_bar_and_replacing_is_only_offered_for_a_text_that_can_change() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one");
    assert!(!win.get_find_shown());
    win.invoke_open_find(true);
    assert!(win.get_find_shown());
    assert!(!win.get_replace_shown(), "read-only: nothing to replace");
    set_editable(true);
    win.invoke_open_find(true);
    assert!(win.get_replace_shown());
    win.invoke_open_find(false);
    assert!(win.get_find_shown());
    assert!(!win.get_replace_shown());
}

#[test]
fn the_find_button_of_the_window_names_the_shortcut_and_shows_and_hides_the_bar() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one");
    press(&win, "Find (Ctrl+F)");
    assert!(win.get_find_shown() && !win.get_replace_shown());
    press(&win, "Find (Ctrl+F)");
    assert!(!win.get_find_shown());
}

#[test]
fn the_replace_button_of_the_bar_names_the_shortcut_and_shows_and_hides_the_field() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one");
    win.invoke_open_find(false);
    press(&win, "Replace (Ctrl+H)");
    assert!(!win.get_replace_shown(), "read-only: nothing to replace");
    set_editable(true);
    press(&win, "Replace (Ctrl+H)");
    assert!(win.get_find_shown() && win.get_replace_shown());
    press(&win, "Replace (Ctrl+H)");
    assert!(win.get_find_shown() && !win.get_replace_shown());
}

#[test]
fn the_bar_keeps_its_distance_from_the_edit_mode_strip() {
    let ui = main_window();
    let win = open_text(&ui, "a.txt", "one");
    set_editable(true);
    win.window().set_size(slint::LogicalSize::new(980.0, 760.0));
    win.invoke_open_find(true);
    slint::platform::update_timers_and_animations();
    let part = |id: &str| ElementHandle::find_by_element_id(&win, id).next().unwrap_or_else(|| panic!("no {id}"));
    let (strip, field) = (part("EditorWindow::tour-lock"), part("EditorWindow::find-field"));
    let gap = field.absolute_position().y - (strip.absolute_position().y + strip.size().height);
    assert!(gap >= 12.0, "the find field is {gap} below the strip");
}
