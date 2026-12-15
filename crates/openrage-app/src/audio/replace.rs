//! New audio for the sounds of a GTA V audio container (`.awc`), the way
//! OpenIV does it: from `.wav` files (each goes to the sound it is named
//! after), or from an openFormats `.oac` with its folder of WAVs and clips.
//! The container is written again with the new sounds.

use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use rage_formats::awc::{Anim, Awc, Codec, NewSound, Order, Pcm, codec_for};
use rage_formats::oac::{self, Oac, WaveTrack};

/// Whether a file can give a sound new audio.
pub fn is_wav(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".wav")
}

/// Whether a file is an openFormats audio container.
pub fn is_oac(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".oac")
}

/// What happens to one sound, for the preview.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundChange {
    pub id: u32,
    /// The WAV file's name.
    pub source: String,
    /// Length and sample rate before; `None` for a sound the container did not have.
    pub old: Option<(f32, u32)>,
    pub new_secs: f32,
    pub new_rate: u32,
    /// How the new audio is stored.
    pub codec: Codec,
}

impl SoundChange {
    /// `0a1b2c3d ← siren.wav: 2.4 s → 3.1 s, 44100 Hz, IMA ADPCM` (`new, 3.1 s, …` for an added sound).
    pub fn describe(&self) -> String {
        let (length, rate) = match self.old {
            None => (format!("new, {:.1} s", self.new_secs), format!("{} Hz", self.new_rate)),
            Some((secs, rate)) => (
                format!("{secs:.1} s → {:.1} s", self.new_secs),
                if rate == self.new_rate {
                    format!("{rate} Hz")
                } else {
                    format!("{rate} Hz → {} Hz", self.new_rate)
                },
            ),
        };
        format!("{:08x} ← {}: {length}, {rate}, {}", self.id, self.source, self.codec.name())
    }
}

/// A container with new sounds, and what changed.
#[derive(Debug, Clone)]
pub struct Replaced {
    pub data: Vec<u8>,
    pub changes: Vec<SoundChange>,
    /// What else to know: sounds that stay, fields that were not read.
    pub notes: Vec<String>,
}

fn change(awc: &Awc, n: &NewSound, source: &str, codec: Codec) -> SoundChange {
    let old = awc.sounds.iter().find(|s| s.id == n.id);
    SoundChange {
        id: n.id,
        source: source.to_owned(),
        old: old.map(|s| (s.duration_secs(), s.sample_rate)),
        new_secs: n.pcm.duration_secs(),
        new_rate: n.pcm.sample_rate,
        codec,
    }
}

/// A WAV as a sound's audio: mono, or an error naming `name`.
fn read_mono(name: &str, data: &[u8]) -> Result<Pcm> {
    let pcm = rage_formats::wav::read_wav(data).with_context(|| format!("cannot read {name}"))?;
    if pcm.channels != 1 {
        bail!("{name} has {} channels; GTA V's sounds are mono: save it as mono (1 channel)", pcm.channels);
    }
    Ok(pcm)
}

fn refuse_streams(awc: &Awc, awc_name: &str) -> Result<()> {
    if awc.stream_format.is_some() {
        bail!(
            "{awc_name} is streamed audio (music, radio, cutscenes); only containers of single sounds can be changed so far"
        );
    }
    Ok(())
}

/// The sound id a file name stands for: `0a1b2c3d.wav`, `name_0a1b2c3d.wav` (as sounds are listed and
/// exported) and `0x0A1B2C3D.wav` (as OpenIV exports them), or the sound's name (`siren_loop.wav`, hashed).
fn named_id(awc: &Awc, file: &str) -> Option<u32> {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let hex = stem.rsplit('_').next().unwrap_or(stem);
    let hex = hex.strip_prefix("0x").or_else(|| hex.strip_prefix("0X")).unwrap_or(hex);
    let by_hex = (hex.len() == 8).then(|| u32::from_str_radix(hex, 16).ok()).flatten();
    let has = |id: u32| awc.sounds.iter().any(|s| s.id == id & 0x1FFF_FFFF);
    by_hex
        .filter(|id| has(*id))
        .or_else(|| Some(rage_core::hash::joaat(stem)).filter(|id| has(*id)))
        .map(|id| id & 0x1FFF_FFFF)
}

/// Which sound each WAV replaces: by name; a single WAV that names no sound goes to `selected`, or to the
/// container's only sound.
fn assign(awc: &Awc, awc_name: &str, files: &[String], selected: Option<u32>) -> Result<Vec<u32>> {
    let only = (awc.sounds.len() == 1).then(|| awc.sounds[0].id);
    let fallback = if files.len() == 1 { selected.or(only) } else { None };
    let mut ids: Vec<u32> = Vec::with_capacity(files.len());
    for file in files {
        let Some(id) = named_id(awc, file).or(fallback) else {
            bail!(
                "{file} is not named after a sound of {awc_name}: name it like the sound in the list \
                 (for example {:08x}.wav), or select the sound first",
                awc.sounds.first().map_or(0, |s| s.id)
            )
        };
        if let Some(i) = ids.iter().position(|&other| other == id) {
            bail!("{} and {file} would both replace sound {id:08x}", files[i]);
        }
        ids.push(id);
    }
    Ok(ids)
}

/// Gives sounds of `awc` (called `awc_name` in messages) the audio of WAV files (name, content). `selected` is the
/// sound selected in the list, if any.
pub fn replace_with_wavs(
    awc: &Awc,
    awc_name: &str,
    wavs: &[(String, Vec<u8>)],
    selected: Option<u32>,
) -> Result<Replaced> {
    if wavs.is_empty() {
        bail!("no WAV files");
    }
    refuse_streams(awc, awc_name)?;
    let names: Vec<String> = wavs.iter().map(|(n, _)| n.clone()).collect();
    let ids = assign(awc, awc_name, &names, selected)?;
    let pcms = wavs.iter().map(|(name, data)| read_mono(name, data)).collect::<Result<Vec<Pcm>>>()?;
    let new: Vec<NewSound> = ids.iter().zip(&pcms).map(|(&id, pcm)| NewSound::new(id, pcm)).collect();
    let data = awc.with_sounds_replaced(&new).with_context(|| format!("cannot write {awc_name}"))?;
    let changes = new
        .iter()
        .zip(&names)
        .map(|(n, source)| {
            let old = awc.sounds.iter().find(|s| s.id == n.id).map_or(Codec::Pcm16, |s| s.codec);
            change(awc, n, source, codec_for(old))
        })
        .collect();
    Ok(Replaced { data, changes, notes: Vec::new() })
}

/// A path of the `.oac` (relative, slashes) inside `dir`; paths that leave it are refused.
fn inside(dir: &Path, rel: &str) -> Result<std::path::PathBuf> {
    let rel = Path::new(rel);
    if !rel.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        bail!("{} is not a path next to the .oac", rel.display());
    }
    Ok(dir.join(rel))
}

/// A file of a track, read: its name for messages and its bytes.
fn track_file(dir: &Path, track: &WaveTrack, rel: &str, what: &str) -> Result<Vec<u8>> {
    let path = inside(dir, rel)?;
    std::fs::read(&path)
        .with_context(|| format!("{what} {rel} of track {} (line {}) is missing", track.name, track.line))
}

/// Each track's audio and clip, and notes on the fields that are not read.
type Tracks = (Vec<Pcm>, Vec<Option<Vec<u8>>>, Vec<String>);

/// The files of the tracks, read from `dir`.
fn read_tracks(dir: &Path, parsed: &Oac) -> Result<Tracks> {
    let mut pcms = Vec::with_capacity(parsed.tracks.len());
    let mut clips = Vec::with_capacity(parsed.tracks.len());
    let mut notes = Vec::new();
    for t in &parsed.tracks {
        let Some(wave) = &t.wave else { bail!("track {} (line {}) has no Wave", t.name, t.line) };
        pcms.push(read_mono(wave, &track_file(dir, t, wave, "the WAV")?)?);
        clips.push(t.anim_clip.as_deref().map(|c| track_file(dir, t, c, "the clip")).transpose()?);
        for (field, line) in &t.ignored {
            notes.push(format!("{field} of {} (line {line}) is not read; the container's own stay", t.name));
        }
    }
    Ok((pcms, clips, notes))
}

/// Gives `awc` the sounds of an `.oac` file (`oac_path`, its WAVs and clips next to it): every track replaces
/// the sound with its id, or is added. Sounds of the container the `.oac` does not name stay.
pub fn replace_with_oac(awc: &Awc, awc_name: &str, oac_path: &Path) -> Result<Replaced> {
    refuse_streams(awc, awc_name)?;
    let file = oac_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let text = std::fs::read(oac_path).with_context(|| format!("cannot read {file}"))?;
    let parsed: Oac = oac::read_oac(&String::from_utf8_lossy(&text)).with_context(|| format!("cannot read {file}"))?;
    if parsed.tracks.is_empty() {
        bail!("{file} has no tracks");
    }
    let dir = oac_path.parent().unwrap_or(Path::new("."));
    let (pcms, clips, mut notes) = read_tracks(dir, &parsed)?;
    let new: Vec<NewSound> = parsed
        .tracks
        .iter()
        .zip(&pcms)
        .zip(&clips)
        .map(|((t, pcm), clip)| NewSound {
            codec: Some(t.codec),
            playback: Some(t.playback),
            anim: clip.as_deref().map_or(Anim::Remove, Anim::Set),
            ..NewSound::new(t.id, pcm)
        })
        .collect();
    let order = if parsed.in_order { Order::Given } else { Order::ById };
    let data = awc.with_sounds(&new, order).with_context(|| format!("cannot write {awc_name}"))?;
    let kept = awc.sounds.iter().filter(|s| !parsed.tracks.iter().any(|t| t.id == s.id)).count();
    if kept > 0 {
        notes.push(format!("{kept} sounds of {awc_name} are not in {file} and stay as they are"));
    }
    let changes = new
        .iter()
        .zip(&parsed.tracks)
        .map(|(n, t)| change(awc, n, t.wave.as_deref().unwrap_or_default(), t.codec))
        .collect();
    Ok(Replaced { data, changes, notes })
}

#[cfg(test)]
mod tests;
