//! WAV files or an openFormats `.oac` (OpenIV's export of a container, with its folder of WAVs) dropped on a
//! GTA V audio container (`.awc`), or picked with Replace… on one: the container is written again with the new
//! sounds, after the drop dialog has shown what changes (which sounds, their length and format). As in OpenIV,
//! the files are not copied in themselves.

use openrage_app::audio::replace::{self, Replaced};
use openrage_app::install::LooseFile;

use crate::drop_ui::{Pending, Place};
use crate::*;

/// The container dropped files go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AwcTarget {
    /// The container's virtual path and name.
    pub(crate) vpath: String,
    pub(crate) name: String,
    /// The archive folder it is in, as the drop dialog sees it.
    pub(crate) place: Place,
    /// The sound selected in the opened container: a single WAV not named after a sound goes there.
    pub(crate) sound: Option<u32>,
}

/// Where the new sounds come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    Wavs(Vec<PathBuf>),
    /// An `.oac`; its WAVs and clips are next to it.
    Oac(PathBuf),
}

fn is_awc(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".awc")
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// What a drop gives sounds from, and the name a container would have to match: one `.oac` (with anything else,
/// such as its folder), or WAV files only. `None`: an ordinary drop.
fn source_of(files: &[LooseFile]) -> Option<(Source, Option<String>)> {
    let top = |f: &&LooseFile| !f.rel.contains('/');
    let oacs: Vec<&LooseFile> = files.iter().filter(top).filter(|f| replace::is_oac(&f.rel)).collect();
    match oacs.as_slice() {
        [one] => return Some((Source::Oac(one.source.clone()), Some(stem(&one.rel).to_owned()))),
        [] => {}
        _ => return None,
    }
    if files.is_empty() || !files.iter().all(|f| top(&f) && replace::is_wav(&f.rel)) {
        return None;
    }
    let name = match files {
        [one] => Some(stem(&one.rel).to_owned()),
        _ => None,
    };
    Some((Source::Wavs(files.iter().map(|f| f.source.clone()).collect()), name))
}

/// The container files dropped on `listing` give new sounds to, and from what: the opened container itself, the
/// selected `.awc` of an archive folder, or the `.awc` named like the dropped `.oac` (or the one WAV). `None`: the
/// files are copied as usual.
pub(crate) fn target_of(
    listing: &Listing,
    selected: Option<&Item>,
    files: &[LooseFile],
    overlay: &str,
) -> Option<(AwcTarget, Source)> {
    let (source, name) = source_of(files)?;
    if let Location::Audio { .. } = listing.location {
        return Some((opened(listing, selected, overlay)?, source));
    }
    let place = drop_ui::place_of(listing, overlay).ok().filter(|p| matches!(p, Place::Archive { .. }))?;
    let listed = |i: &&Item| i.kind != ItemKind::Dir && i.mark != Some(Mark::Removed) && is_awc(&i.name);
    let item = selected.filter(listed).or_else(|| {
        let name = name.as_deref()?;
        listing.items.iter().filter(listed).find(|i| stem(&i.name).eq_ignore_ascii_case(name))
    })?;
    let vpath = browser::join(&listing.vpath, &item.name);
    Some((AwcTarget { vpath, name: item.name.clone(), place, sound: None }, source))
}

/// The opened container: its folder is the place, its selected sound the fallback.
fn opened(listing: &Listing, selected: Option<&Item>, overlay: &str) -> Option<AwcTarget> {
    let stripped = drop_ui::strip_overlay(&listing.vpath, overlay);
    let in_overlay = stripped.is_some() || listing.origin != Origin::Base;
    let rel = stripped.unwrap_or_else(|| listing.vpath.clone());
    let (folder, awc) = rel.rsplit_once('/')?;
    let sound = selected.and_then(|i| u32::from_str_radix(&i.name, 16).ok());
    let place = Place::Archive { vpath: folder.to_owned(), in_overlay };
    Some(AwcTarget { vpath: listing.vpath.clone(), name: awc.to_owned(), place, sound })
}

/// Lines of the preview at most; the rest are counted.
const PREVIEW_LINES: usize = 12;

/// The dialog's title and the lines under it for a replacement.
pub(crate) fn describe(target: &AwcTarget, replaced: &Replaced) -> (String, String) {
    let title = match replaced.changes.as_slice() {
        [one] => format!("Replace a sound of {} with {}", target.name, one.source),
        many => format!("Replace {} sounds of {}", many.len(), target.name),
    };
    let mut lines: Vec<String> = replaced.changes.iter().take(PREVIEW_LINES).map(|c| c.describe()).collect();
    if replaced.changes.len() > PREVIEW_LINES {
        lines.push(format!("… and {} more", replaced.changes.len() - PREVIEW_LINES));
    }
    lines.extend(replaced.notes.iter().cloned());
    (title, lines.join("\n"))
}

/// Files dropped on the file list: when they give an audio container new sounds, converts them in the background
/// and asks where to write the container (true); false when the drop is an ordinary copy.
pub(crate) fn dropped(ui: &AppWindow, files: &[LooseFile]) -> bool {
    let overlay = overlay_name();
    let found = with_app(|a| {
        let l = a.listing.as_ref()?;
        target_of(l, a.selected.and_then(|i| l.items.get(i)), files, overlay)
    });
    let Some((target, source)) = found else { return false };
    offer(ui, target, source);
    true
}

/// Whether Replace… with `file` on the entry `name` gives an audio container new sounds.
pub(crate) fn replaces_sounds(name: &str, file: &Path) -> bool {
    let file = file.to_string_lossy();
    is_awc(name) && (replace::is_wav(&file) || replace::is_oac(&file))
}

/// Replace… with a WAV or `.oac` file on an `.awc` entry (`vpath`, `name`) of the archive folder shown.
pub(crate) fn replace_entry(ui: &AppWindow, vpath: &str, name: &str, file: PathBuf) {
    let place = with_app(|a| a.listing.as_ref().map(|l| drop_ui::place_of(l, overlay_name())));
    match place {
        Some(Ok(place)) => {
            let target = AwcTarget { vpath: vpath.to_owned(), name: name.to_owned(), place, sound: None };
            let source =
                if replace::is_oac(&file.to_string_lossy()) { Source::Oac(file) } else { Source::Wavs(vec![file]) };
            offer(ui, target, source);
        }
        Some(Err(reason)) => ui.set_status(reason.into()),
        None => {}
    }
}

/// Reads the new sounds and the container, writes the new container, then opens the drop dialog for it.
fn offer(ui: &AppWindow, target: AwcTarget, source: Source) {
    let (Some(game_dir), keys) = with_app(|a| (a.game_dir.clone(), a.keys.clone())) else { return };
    ui.set_status(format!("Converting audio for {}…", target.name).into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = convert(&game_dir, keys, &target, &source);
        let _ = weak.upgrade_in_event_loop(move |ui| match result {
            Ok(replaced) => show(&ui, &game_dir, target, replaced),
            Err(e) => show_error(&ui, format!("Cannot replace sounds of {}: {e:#}", target.name)),
        });
    });
}

/// The container as the game sees it (mods included) with the new sounds (on the calling thread).
fn convert(
    game_dir: &Path,
    keys: Option<Arc<GtaVKeys>>,
    target: &AwcTarget,
    source: &Source,
) -> anyhow::Result<Replaced> {
    let awc = openrage_app::audio::load(game_dir, keys, &target.vpath)?;
    let wavs = match source {
        Source::Oac(path) => return replace::replace_with_oac(&awc, &target.name, path),
        Source::Wavs(wavs) => wavs,
    };
    let mut files = Vec::with_capacity(wavs.len());
    for path in wavs {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let data = std::fs::read(path).map_err(|e| anyhow::anyhow!("cannot read {name}: {e}"))?;
        files.push((name, data));
    }
    replace::replace_with_wavs(&awc, &target.name, &files, target.sound)
}

/// The drop dialog for writing the new container: here (the game's archive) or in the overlay folder.
fn show(ui: &AppWindow, game_dir: &Path, target: AwcTarget, replaced: Replaced) {
    let game = drop_ui::game_kind(game_dir);
    let offer = drop_ui::offer(&game, &target.place, &drop_ui::mods_shown(game_dir, &target.place, game.overlay));
    let keep = with_app(|a| a.cfg.keep_originals.unwrap_or(true));
    let replaces = format!("{} is replaced.", target.name);
    let here_note = drop_ui::warned(&offer.here, replaces.clone(), keep);
    let mods_note = match &offer.mods.target {
        Ok(_) => replaces,
        Err(reason) => reason.clone(),
    };
    let (title, lines) = describe(&target, &replaced);
    ui.set_drop_title(title.into());
    ui.set_drop_names(lines.into());
    ui.set_drop_here_path(offer.here.shown.clone().into());
    ui.set_drop_here_note(here_note.into());
    ui.set_drop_here_ok(offer.here.target.is_ok());
    ui.set_drop_mods_path(offer.mods.shown.clone().into());
    ui.set_drop_mods_note(mods_note.into());
    ui.set_drop_mods_ok(offer.mods.target.is_ok());
    let what = match replaced.changes.as_slice() {
        [one] => format!("a sound of {} with {}", target.name, one.source),
        many => format!("{} sounds of {}", many.len(), target.name),
    };
    let pending = Pending::replacing(what, offer, target.name, replaced.data);
    with_app(|a| a.pending_drop = Some(pending));
    ui.set_drop_visible(true);
}

#[cfg(test)]
mod tests;
