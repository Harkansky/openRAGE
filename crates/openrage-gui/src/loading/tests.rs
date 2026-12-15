use super::*;
use crate::util::test_support::headless;

#[test]
fn work_runs_until_every_load_ended() {
    let mut l = Loads::default();
    assert!(!l.working());
    let a = l.begin(Kind::Work);
    let b = l.begin(Kind::Work);
    assert!(l.working());
    assert!(l.end(a));
    assert!(l.working(), "one load still runs");
    assert!(l.end(b));
    assert!(!l.working());
}

#[test]
fn ending_twice_changes_nothing() {
    let mut l = Loads::default();
    let a = l.begin(Kind::Work);
    assert!(l.end(a));
    assert!(!l.end(a));
    assert!(!l.end(999));
}

#[test]
fn only_the_last_place_asked_for_is_opening() {
    let mut l = Loads::default();
    let old = l.begin(Kind::Place("a.rpf".into()));
    assert_eq!(l.opening(), Some("a.rpf"));
    let new = l.begin(Kind::Place("b.rpf".into()));
    assert_eq!(l.opening(), Some("b.rpf"));
    // The newer one is shown first: the older one, still running, is no longer waited for.
    assert!(l.end(new));
    assert_eq!(l.opening(), None);
    assert!(l.end(old));
    assert_eq!(l.opening(), None);
}

#[test]
fn opening_a_place_is_not_work() {
    let mut l = Loads::default();
    let p = l.begin(Kind::Place(String::new()));
    assert!(!l.working());
    assert_eq!(l.opening(), Some(""), "the game folder itself");
    let w = l.begin(Kind::Work);
    assert!(l.working());
    l.end(p);
    assert_eq!(l.opening(), None);
    assert!(l.working());
    l.end(w);
}

#[test]
fn the_window_follows_the_loads() {
    let ui = headless();
    let place = begin(&ui, Kind::Place("x64a.rpf/levels".into()));
    assert!(ui.get_opening());
    assert_eq!(ui.get_opening_place(), "x64a.rpf/levels");
    assert!(!ui.get_loading());
    let job = work(&ui);
    assert!(ui.get_loading());
    finish(&ui, place.id);
    assert!(!ui.get_opening());
    assert!(ui.get_loading());
    finish(&ui, job.id);
    assert!(!ui.get_loading());
    // Dropping them later (their end already seen) changes nothing.
    drop((place, job));
    assert!(!ui.get_loading() && !ui.get_opening());
}
