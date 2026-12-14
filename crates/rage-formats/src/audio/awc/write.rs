//! Writing GTA V audio containers: a container rebuilt with new audio for
//! some of its sounds.
//!
//! Only containers of single sounds (no multi-channel stream) are written.
//! Every stream keeps its id and its chunks; a replaced sound gets a new
//! format chunk (sample count, rate, codec; loop point kept when it still
//! lies inside the sound), new data, and new peak values. Its seek table,
//! which would point into the old data, is left out. The result is not
//! encrypted, which the game reads as well.
//!
//! The layout follows CodeWalker's writer: header, stream words, chunk words,
//! then format and peak chunks, seek tables, other chunks (4-byte aligned)
//! and the data (16-byte aligned).

use super::*;

/// IMA ADPCM samples in one 2048-byte block: four header bytes, then two
/// samples per byte.
pub const ADPCM_BLOCK_SAMPLES: usize = 4088;

/// Samples per peak value.
const PEAK_WINDOW: usize = 4096;

/// Offsets and sizes of chunks have 28 bits.
const MAX_CHUNK_END: usize = 1 << 28;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteError {
    #[error("streamed audio (music, radio, cutscenes) cannot be replaced yet, only containers of single sounds")]
    Stream,
    #[error("only GTA V audio containers can be written")]
    NotGtaV,
    #[error("the container has no sound {0:08x}")]
    NoSound(u32),
    #[error("sound {id:08x} is mono; the new audio has {channels} channels (save it as mono)")]
    Channels { id: u32, channels: u16 },
    #[error("sound {id:08x}: a sample rate of {rate} Hz cannot be stored (at most 65535 Hz)")]
    Rate { id: u32, rate: u32 },
    #[error("sound {0:08x}: the new audio is empty")]
    Empty(u32),
    #[error("the container would be too large (at most 256 MiB)")]
    TooLarge,
}

/// The codec a replaced sound is stored with: the one it had, PCM or ADPCM; ADPCM for any other.
pub fn codec_for(old: Codec) -> Codec {
    if old == Codec::Pcm16 { Codec::Pcm16 } else { Codec::Adpcm }
}

/// Encodes 16-bit samples as IMA ADPCM in 2048-byte blocks (the layout
/// [`decode_adpcm`] reads): step index (byte 0), predictor (i16 at 2), then
/// 4-bit samples, low nibble first. The encoder's state runs on from block to
/// block; the last block is only as long as its samples need.
pub fn encode_adpcm(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len().div_ceil(ADPCM_BLOCK_SAMPLES) * 4 + samples.len().div_ceil(2));
    let (mut predictor, mut index) = (0i32, 0i32);
    for block in samples.chunks(ADPCM_BLOCK_SAMPLES) {
        out.push(index as u8);
        out.push(0);
        out.extend_from_slice(&(predictor as i16).to_le_bytes());
        for pair in block.chunks(2) {
            let mut byte = 0u8;
            for (i, &s) in pair.iter().enumerate() {
                let nibble = adpcm_nibble(i32::from(s), &mut predictor, &mut index);
                byte |= nibble << (4 * i);
            }
            out.push(byte);
        }
    }
    out
}

/// The nibble that brings the decoder closest to `sample`; moves its state on.
fn adpcm_nibble(sample: i32, predictor: &mut i32, index: &mut i32) -> u8 {
    let step = IMA_STEP[*index as usize];
    let mut diff = sample - *predictor;
    let mut nibble = 0u8;
    if diff < 0 {
        nibble = 8;
        diff = -diff;
    }
    // The decoder adds step/8 and, per bit, step, step/2 and step/4.
    let mut delta = step >> 3;
    for (bit, part) in [(4, step), (2, step >> 1), (1, step >> 2)] {
        if diff >= part {
            nibble |= bit;
            diff -= part;
            delta += part;
        }
    }
    *predictor = if nibble & 8 != 0 { *predictor - delta } else { *predictor + delta }.clamp(-32768, 32767);
    *index = (*index + IMA_INDEX[usize::from(nibble)]).clamp(0, 88);
    nibble
}

/// The peak of a window of samples as the game stores it: twice the largest magnitude.
fn peak(samples: &[i16]) -> u16 {
    samples.iter().map(|&s| (i32::from(s).unsigned_abs() * 2).min(65535) as u16).max().unwrap_or(0)
}

/// Peak values of the windows after the first (whose peak is in the format chunk).
fn peak_chunk(samples: &[i16]) -> Vec<u8> {
    let count = samples.len().saturating_sub(PEAK_WINDOW) / PEAK_WINDOW;
    (1..=count).flat_map(|n| peak(&samples[n * PEAK_WINDOW..(n + 1) * PEAK_WINDOW]).to_le_bytes()).collect()
}

/// A sound's format chunk for new audio: `old` with sample count, rate, codec
/// and peak written over. The loop point stays if it is still inside the
/// sound; headroom and the play and loop ranges (of the old audio) are cleared.
fn format_chunk(old: &[u8], samples: &[i16], rate: u16, codec: Codec) -> Vec<u8> {
    let mut f = old.to_vec();
    f.resize(f.len().max(20), 0);
    let count = samples.len() as u32;
    f[0..4].copy_from_slice(&count.to_le_bytes());
    let loop_point = i32::from_le_bytes([f[4], f[5], f[6], f[7]]);
    if loop_point < 0 || loop_point as u32 >= count {
        f[4..8].copy_from_slice(&(-1i32).to_le_bytes());
    }
    f[8..10].copy_from_slice(&rate.to_le_bytes());
    // Headroom, loop begin and end, play end, play begin.
    f[10..19].fill(0);
    f[19] = match codec {
        Codec::Pcm16 => 0,
        _ => 4,
    };
    if f.len() >= 24 {
        // The peak of the first window; the upper half is kept.
        let first = peak(&samples[..samples.len().min(PEAK_WINDOW)]);
        f[20..22].copy_from_slice(&first.to_le_bytes());
    }
    f
}

/// Where a chunk goes in the file: format and peak chunks first, the data last.
fn chunk_rank(kind: u8) -> u8 {
    match kind {
        CHUNK_FORMAT | CHUNK_PEAK | CHUNK_STREAM_FORMAT => 0,
        CHUNK_SEEK_TABLE => 1,
        CHUNK_DATA => 3,
        _ => 2,
    }
}

fn chunk_align(kind: u8) -> usize {
    if kind == CHUNK_DATA { 16 } else { 4 }
}

/// A stream to write: its id and its chunks (kind, content).
type StreamOut = (u32, Vec<(u8, Vec<u8>)>);

/// New audio for one sound: mono samples at a sample rate.
#[derive(Debug, Clone, Copy)]
pub struct NewSound<'a> {
    pub id: u32,
    pub pcm: &'a Pcm,
}

impl Awc {
    /// The container with new audio for the given sounds (by id), as a file.
    pub fn with_sounds_replaced(&self, new: &[NewSound]) -> Result<Vec<u8>, WriteError> {
        if self.stream_format.is_some() {
            return Err(WriteError::Stream);
        }
        if has_rdr2_chunks(&self.streams) || self.sounds.iter().any(|s| s.codec == Codec::Opus) {
            return Err(WriteError::NotGtaV);
        }
        for n in new {
            check_new_sound(self, n)?;
        }
        let streams: Vec<StreamOut> = self
            .streams
            .iter()
            .map(|(id, chunks)| {
                let replaced = new.iter().find(|n| n.id == *id);
                let old = self.sounds.iter().find(|s| s.id == *id).map_or(Codec::Pcm16, |s| s.codec);
                let chunks = chunks
                    .iter()
                    .filter_map(|c| {
                        let bytes = &self.data[c.offset..c.offset + c.size];
                        match replaced {
                            Some(n) => new_chunk(c.kind, bytes, n.pcm, codec_for(old)),
                            None => Some((c.kind, bytes.to_vec())),
                        }
                    })
                    .collect();
                (*id, chunks)
            })
            .collect();
        // Flags: no chunk index table (bit 0) and nothing encrypted (bits 1 and 3).
        assemble(self.flags & !0b1011, &streams)
    }
}

fn check_new_sound(awc: &Awc, n: &NewSound) -> Result<(), WriteError> {
    if !awc.sounds.iter().any(|s| s.id == n.id) {
        return Err(WriteError::NoSound(n.id));
    }
    if n.pcm.channels != 1 {
        return Err(WriteError::Channels { id: n.id, channels: n.pcm.channels });
    }
    if n.pcm.sample_rate == 0 || n.pcm.sample_rate > u32::from(u16::MAX) {
        return Err(WriteError::Rate { id: n.id, rate: n.pcm.sample_rate });
    }
    if n.pcm.samples.is_empty() {
        return Err(WriteError::Empty(n.id));
    }
    Ok(())
}

/// A chunk of a replaced sound: rebuilt, kept, or left out (`None`).
fn new_chunk(kind: u8, old: &[u8], pcm: &Pcm, codec: Codec) -> Option<(u8, Vec<u8>)> {
    let samples = &pcm.samples;
    let bytes = match kind {
        CHUNK_FORMAT => format_chunk(old, samples, pcm.sample_rate as u16, codec),
        CHUNK_PEAK => peak_chunk(samples),
        CHUNK_DATA if codec == Codec::Pcm16 => samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
        CHUNK_DATA => encode_adpcm(samples),
        CHUNK_SEEK_TABLE => return None,
        _ => old.to_vec(),
    };
    Some((kind, bytes))
}

/// Lays out a container: header, stream and chunk words, then the chunks.
fn assemble(flags: u16, streams: &[StreamOut]) -> Result<Vec<u8>, WriteError> {
    let chunk_count: usize = streams.iter().map(|(_, c)| c.len()).sum();
    let table_end = 16 + streams.len() * 4 + chunk_count * 8;
    // Chunks in file order: by rank, then stream, then their order in the stream.
    let mut order: Vec<(u8, usize, usize)> = Vec::with_capacity(chunk_count);
    for (s, (_, chunks)) in streams.iter().enumerate() {
        for (c, (kind, _)) in chunks.iter().enumerate() {
            order.push((chunk_rank(*kind), s, c));
        }
    }
    order.sort();
    let mut offsets = vec![Vec::new(); streams.len()];
    for (s, (_, chunks)) in streams.iter().enumerate() {
        offsets[s] = vec![0usize; chunks.len()];
    }
    let mut body = Vec::new();
    for &(_, s, c) in &order {
        let (kind, bytes) = &streams[s].1[c];
        let align = chunk_align(*kind);
        body.resize((table_end + body.len()).div_ceil(align) * align - table_end, 0);
        offsets[s][c] = table_end + body.len();
        body.extend_from_slice(bytes);
        if table_end + body.len() > MAX_CHUNK_END {
            return Err(WriteError::TooLarge);
        }
    }
    let mut out = Vec::with_capacity(table_end + body.len());
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(streams.len() as u32).to_le_bytes());
    out.extend_from_slice(&(table_end as u32).to_le_bytes());
    for (id, chunks) in streams {
        out.extend_from_slice(&((id & 0x1FFF_FFFF) | ((chunks.len() as u32) << 29)).to_le_bytes());
    }
    for (s, (_, chunks)) in streams.iter().enumerate() {
        for (c, (kind, bytes)) in chunks.iter().enumerate() {
            let word = (u64::from(*kind) << 56) | ((bytes.len() as u64) << 28) | offsets[s][c] as u64;
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
    out.extend_from_slice(&body);
    Ok(out)
}
