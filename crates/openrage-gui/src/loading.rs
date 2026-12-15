//! What the window waits for while it loads in the background: a folder or
//! archive being opened (the file list shows a spinner over itself) and other
//! slow work such as loading a model, exporting or searching (the status bar
//! shows a spinner). The spinners wait a moment before they show, so quick
//! work does not make them flash.
//!
//! [`begin`] hands out a [`Loading`] that is moved into the worker thread;
//! when it is dropped (done, failed, dropped as stale, even a panic) the
//! spinner goes away again.

use crate::AppWindow;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

/// Load ids, unique across threads (a worker may start a load, see [`begin_in`]).
static NEXT: AtomicU64 = AtomicU64::new(1);

/// What a load is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A folder or archive opened in the file list (its path, "" for the game folder).
    Place(String),
    /// Anything else the window waits for.
    Work,
}

/// The loads still running (UI thread only).
#[derive(Default)]
pub(crate) struct Loads {
    active: Vec<(u64, Kind)>,
    /// The last place asked for: only it is shown as opening, an older one
    /// still running is about to be dropped.
    last_place: Option<u64>,
}

impl Loads {
    pub(crate) fn begin(&mut self, kind: Kind) -> u64 {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.start(id, kind);
        id
    }

    fn start(&mut self, id: u64, kind: Kind) {
        if matches!(kind, Kind::Place(_)) {
            self.last_place = Some(id);
        }
        self.active.push((id, kind));
    }

    /// Ends a load; false when it had ended already.
    pub(crate) fn end(&mut self, id: u64) -> bool {
        let before = self.active.len();
        self.active.retain(|(i, _)| *i != id);
        self.active.len() != before
    }

    /// Whether other work than opening a place is running.
    pub(crate) fn working(&self) -> bool {
        self.active.iter().any(|(_, k)| *k == Kind::Work)
    }

    /// The place being opened, if the last one asked for is still loading.
    pub(crate) fn opening(&self) -> Option<&str> {
        let last = self.last_place?;
        self.active.iter().find(|(i, _)| *i == last).and_then(|(_, k)| match k {
            Kind::Place(p) => Some(p.as_str()),
            Kind::Work => None,
        })
    }
}

thread_local! {
    static LOADS: RefCell<Loads> = RefCell::new(Loads::default());
}

/// A running load; dropping it (on any thread) ends it.
#[must_use = "the load ends when this is dropped"]
pub(crate) struct Loading {
    id: u64,
    ui: slint::Weak<AppWindow>,
}

impl Drop for Loading {
    fn drop(&mut self) {
        let id = self.id;
        let _ = self.ui.upgrade_in_event_loop(move |ui| finish(&ui, id));
    }
}

/// Starts a load (on the UI thread); keep the returned [`Loading`] until it is done.
pub(crate) fn begin(ui: &AppWindow, kind: Kind) -> Loading {
    let id = LOADS.with(|l| l.borrow_mut().begin(kind));
    show(ui);
    Loading { id, ui: ui.as_weak() }
}

/// Starts other work the window waits for: [`begin`] with [`Kind::Work`].
pub(crate) fn work(ui: &AppWindow) -> Loading {
    begin(ui, Kind::Work)
}

/// [`begin`] from any thread, e.g. once a worker knows it has work to do (after a file dialog). The load starts
/// when the UI thread gets to it; ending it is queued after that, so it never ends before it began.
pub(crate) fn begin_in(ui: &slint::Weak<AppWindow>, kind: Kind) -> Loading {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let _ = ui.upgrade_in_event_loop(move |ui| {
        LOADS.with(|l| l.borrow_mut().start(id, kind));
        show(&ui);
    });
    Loading { id, ui: ui.clone() }
}

fn finish(ui: &AppWindow, id: u64) {
    if LOADS.with(|l| l.borrow_mut().end(id)) {
        show(ui);
    }
}

fn show(ui: &AppWindow) {
    LOADS.with(|l| {
        let l = l.borrow();
        ui.set_loading(l.working());
        ui.set_opening(l.opening().is_some());
        ui.set_opening_place(l.opening().unwrap_or_default().into());
    });
}

#[cfg(test)]
mod tests;
