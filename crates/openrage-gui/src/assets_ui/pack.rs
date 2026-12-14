//! The game's picture pack (see `openrage_app::assets::packs`): offered once
//! in the asset explorer, downloaded when the user agrees and then kept up to
//! date by itself, at most one check per run. Nothing is asked of GitHub
//! before the user said yes.

use std::cell::Cell;

use openrage_app::assets::packs;

use super::*;

/// `asset-pack-state` in main.slint.
const PACK_NONE: i32 = 0;
const PACK_OFFERED: i32 = 1;
const PACK_LOADING: i32 = 2;
const PACK_FAILED: i32 = 3;

thread_local! {
    /// Whether this run already looked for a newer pack, and whether the user
    /// closed the banner for this run.
    static CHECKED: Cell<bool> = const { Cell::new(false) };
    static DISMISSED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn wire_pack(ui: &AppWindow) {
    ui.set_asset_pack_source(packs::REPOSITORY.into());
    let w = ui.as_weak();
    ui.on_asset_pack_download(move || with_ui(&w, |ui| answer(ui, true)));
    let w = ui.as_weak();
    ui.on_asset_pack_decline(move || with_ui(&w, |ui| answer(ui, false)));
    ui.on_asset_pack_dismiss({
        let w = ui.as_weak();
        move || {
            DISMISSED.set(true);
            with_ui(&w, |ui| ui.set_asset_pack_state(PACK_NONE));
        }
    });
}

/// The asset explorer came on screen for a game it supports.
pub(super) fn shown(ui: &AppWindow) {
    if ui.get_asset_pack_state() == PACK_LOADING {
        return;
    }
    match with_app(|a| a.cfg.thumb_pack(GAME)) {
        None if !DISMISSED.get() => ui.set_asset_pack_state(PACK_OFFERED),
        Some(true) if !CHECKED.get() => fetch(ui, false),
        _ => {}
    }
}

/// The user's answer to the offer (or "Try again" after a failed download).
fn answer(ui: &AppWindow, yes: bool) {
    if let Err(e) = with_app(|a| {
        a.cfg.set_thumb_pack(GAME, yes);
        a.cfg.save()
    }) {
        log::warn!("Saving the settings: {e:#}");
    }
    if yes {
        fetch(ui, true);
    } else {
        ui.set_asset_pack_state(PACK_NONE);
    }
}

/// Looks for the newest pack and downloads it when it is newer than the one
/// here. `asked`: the user just clicked, so a missing pack or an error is
/// shown; the check by itself at start says nothing unless there is no pack yet.
fn fetch(ui: &AppWindow, asked: bool) {
    CHECKED.set(true);
    if asked {
        ui.set_asset_pack_percent(0);
        ui.set_asset_pack_state(PACK_LOADING);
    }
    let w = ui.as_weak();
    std::thread::spawn(move || {
        let result = download(&w);
        let _ = w.upgrade_in_event_loop(move |ui| match result {
            Ok(changed) => {
                ui.set_asset_pack_state(PACK_NONE);
                if changed {
                    refresh_cards(&ui);
                }
            }
            Err(e) => {
                log::warn!("Picture pack of {GAME}: {e:#}");
                let show = asked || packs::installed_tag(GAME).is_none();
                ui.set_asset_pack_error(format!("{e:#}").into());
                ui.set_asset_pack_state(if show { PACK_FAILED } else { PACK_NONE });
            }
        });
    });
}

/// Downloads the newest pack if it is new here; whether the pictures changed.
fn download(w: &slint::Weak<AppWindow>) -> anyhow::Result<bool> {
    let offer = packs::latest(GAME)?.context("no picture pack has been published for this game yet")?;
    if !packs::is_new(GAME, &offer) {
        return Ok(false);
    }
    let _ = w.upgrade_in_event_loop(|ui| {
        ui.set_asset_pack_percent(0);
        ui.set_asset_pack_state(PACK_LOADING);
    });
    let mut last = -1;
    let count = packs::install(GAME, &offer, &mut |done, total| {
        let total = total.unwrap_or(offer.size).max(1);
        let percent = (done.saturating_mul(100) / total).min(100) as i32;
        if percent != last {
            last = percent;
            let _ = w.upgrade_in_event_loop(move |ui| ui.set_asset_pack_percent(percent));
        }
    })?;
    log::info!("Picture pack {} of {GAME}: {count} pictures", offer.tag);
    Ok(true)
}
