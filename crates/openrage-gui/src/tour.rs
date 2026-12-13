//! Guided tours: a bubble per view that points at its main controls. A view's tour starts on its own the
//! first time the view is shown (unless tours were turned off), afterwards only from Help → Tour of this view.
//! The tours seen and the switch are kept in the settings (`tour_seen`, `tours_off`).

use std::time::Duration;

use crate::*;

/// The tour of the File Explorer.
pub(crate) const FILES: &str = "files";

/// Whether the tour `id` is to start on its own.
pub(crate) fn due(cfg: &Config, id: &str) -> bool {
    !cfg.tours_off.unwrap_or(false) && !cfg.tours_seen.iter().any(|seen| seen == id)
}

/// Notes the tour `id` as seen, once.
fn mark_seen(cfg: &mut Config, id: &str) {
    if !cfg.tours_seen.iter().any(|seen| seen == id) {
        cfg.tours_seen.push(id.to_owned());
    }
}

/// Forgets the tours seen and lets them start on their own again.
fn reset(cfg: &mut Config) {
    cfg.tours_seen.clear();
    cfg.tours_off = None;
}

pub(crate) fn wire(ui: &AppWindow) {
    ui.set_tours_auto(with_app(|a| !a.cfg.tours_off.unwrap_or(false)));
    let w = ui.as_weak();
    ui.on_tour_done(move |id| {
        with_app(|a| mark_seen(&mut a.cfg, &id));
        with_ui(&w, save_settings);
    });
    let w = ui.as_weak();
    ui.on_tour_all_off(move || {
        with_app(|a| a.cfg.tours_off = Some(true));
        with_ui(&w, |ui| {
            ui.set_tours_auto(false);
            save_settings(ui);
        });
    });
    let w = ui.as_weak();
    ui.on_tours_auto_changed(move |on| {
        with_app(|a| a.cfg.tours_off = (!on).then_some(true));
        with_ui(&w, save_settings);
    });
    let w = ui.as_weak();
    ui.on_tours_reset(move || {
        with_app(|a| reset(&mut a.cfg));
        with_ui(&w, |ui| {
            ui.set_tours_auto(true);
            save_settings(ui);
        });
    });
}

/// Starts the File Explorer's tour if it is due, once the window has been laid out (the bubble points at
/// elements by their place) and only while the File Explorer is on show and no other tour runs.
pub(crate) fn offer_files(ui: &AppWindow) {
    if !with_app(|a| due(&a.cfg, FILES)) {
        return;
    }
    let w = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(800), move || {
        with_ui(&w, |ui| {
            if ui.get_tour().is_empty() && ui.get_section() == 0 && with_app(|a| due(&a.cfg, FILES)) {
                ui.set_tour_index(0);
                ui.set_tour(FILES.into());
            }
        })
    });
}

#[cfg(test)]
mod tests;
