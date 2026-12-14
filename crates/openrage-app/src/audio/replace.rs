//! New audio for the sounds of a GTA V audio container (`.awc`) from `.wav`
//! files, the way OpenIV replaces sounds: each WAV goes to the sound it is
//! named after, and the container is written again with the new sounds.

use anyhow::{Context, Result, bail};
use rage_formats::awc::{Awc, Codec, NewSound, Pcm, codec_for};

/// Whether a file can give a sound new audio.
pub fn is_wav(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".wav")
}

/// What happens to one sound, for the preview.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundChange {
    pub id: u32,
    /// The WAV file's name.
    pub source: String,
    pub old_secs: f32,
    pub new_secs: f32,
    pub old_rate: u32,
    pub new_rate: u32,
    /// How the new audio is stored.
    pub codec: Codec,
}

impl SoundChange {
    /// `0a1b2c3d ← siren.wav: 2.4 s → 3.1 s, 44100 Hz, IMA ADPCM`.
    pub fn describe(&self) -> String {
        let rate = if self.old_rate == self.new_rate {
            format!("{} Hz", self.new_rate)
        } else {
            format!("{} Hz → {} Hz", self.old_rate, self.new_rate)
        };
        format!(
            "{:08x} ← {}: {:.1} s → {:.1} s, {rate}, {}",
            self.id,
            self.source,
            self.old_secs,
            self.new_secs,
            self.codec.name()
        )
    }
}

/// A container with new sounds, and what changed.
#[derive(Debug, Clone)]
pub struct Replaced {
    pub data: Vec<u8>,
    pub changes: Vec<SoundChange>,
}

/// The sound id a file name stands for: `0a1b2c3d.wav` and `name_0a1b2c3d.wav` (as sounds are listed and
/// exported), or the sound's name (`siren_loop.wav`, hashed).
fn named_id(awc: &Awc, file: &str) -> Option<u32> {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let hex = stem.rsplit('_').next().unwrap_or(stem);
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
    if awc.stream_format.is_some() {
        bail!(
            "{awc_name} is streamed audio (music, radio, cutscenes); only containers of single sounds can be changed so far"
        );
    }
    let names: Vec<String> = wavs.iter().map(|(n, _)| n.clone()).collect();
    let ids = assign(awc, awc_name, &names, selected)?;
    let mut pcms: Vec<Pcm> = Vec::with_capacity(wavs.len());
    for (name, data) in wavs {
        let pcm = rage_formats::wav::read_wav(data).with_context(|| format!("cannot read {name}"))?;
        if pcm.channels != 1 {
            bail!("{name} has {} channels; GTA V's sounds are mono: save it as mono (1 channel)", pcm.channels);
        }
        pcms.push(pcm);
    }
    let new: Vec<NewSound> = ids.iter().zip(&pcms).map(|(&id, pcm)| NewSound { id, pcm }).collect();
    let data = awc.with_sounds_replaced(&new).with_context(|| format!("cannot write {awc_name}"))?;
    let changes = new
        .iter()
        .zip(&names)
        .map(|(n, source)| {
            let old = awc.sounds.iter().find(|s| s.id == n.id).expect("checked by the writer");
            SoundChange {
                id: n.id,
                source: source.clone(),
                old_secs: old.duration_secs(),
                new_secs: n.pcm.duration_secs(),
                old_rate: old.sample_rate,
                new_rate: n.pcm.sample_rate,
                codec: codec_for(old.codec),
            }
        })
        .collect();
    Ok(Replaced { data, changes })
}

#[cfg(test)]
mod tests;
