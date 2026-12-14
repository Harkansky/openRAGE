use super::support::{build, format_chunk, pcm_bytes, xor};
use super::*;

/// A sine tone with some noise, `n` samples long.
fn tone(n: usize) -> Vec<i16> {
    (0..n).map(|i| ((i as f32 * 0.05).sin() * 12000.0) as i16 + ((i * 7919) % 401) as i16 - 200).collect()
}

fn mono(rate: u32, samples: Vec<i16>) -> Pcm {
    Pcm { sample_rate: rate, channels: 1, samples }
}

/// Two sounds: 0x10 as PCM (with markers), 0x20 as ADPCM (with peak and seek table).
fn two_sounds() -> Awc {
    let adpcm = encode_adpcm(&tone(5000));
    let mut format = format_chunk(5000, 32000, 4);
    format[4..8].copy_from_slice(&100i32.to_le_bytes()); // loop point
    format[10..12].copy_from_slice(&(-300i16).to_le_bytes()); // headroom
    format[22..24].copy_from_slice(&0xBEEFu16.to_le_bytes()); // upper half of the peak field
    let data = build(
        0xFF00,
        &[
            (
                0x10,
                vec![
                    (CHUNK_FORMAT, format_chunk(3, 22050, 0)),
                    (CHUNK_MARKERS, vec![1, 2, 3, 4]),
                    (CHUNK_DATA, pcm_bytes(&[1, 2, 3])),
                ],
            ),
            (
                0x20,
                vec![
                    (CHUNK_FORMAT, format),
                    (CHUNK_PEAK, vec![0; 2]),
                    (CHUNK_SEEK_TABLE, vec![0; 8]),
                    (CHUNK_DATA, adpcm),
                ],
            ),
        ],
    );
    Awc::parse(data, None).unwrap()
}

fn chunk_bytes(awc: &Awc, stream: usize, kind: u8) -> Option<&[u8]> {
    awc.chunk(stream, kind).map(|c| &awc.data[c.offset..c.offset + c.size])
}

#[test]
fn adpcm_round_trips_closely_across_blocks() {
    let samples = tone(ADPCM_BLOCK_SAMPLES * 2 + 101);
    let encoded = encode_adpcm(&samples);
    assert_eq!(encoded.len(), 2048 * 2 + 4 + 51);
    let decoded = decode_adpcm(&encoded, samples.len());
    assert_eq!(decoded.len(), samples.len());
    // Past the first few samples (the encoder starts from silence), the error stays small.
    let worst = samples.iter().zip(&decoded).skip(64).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
    assert!(worst < 1200, "largest error {worst}");
}

#[test]
fn replacing_a_pcm_sound_keeps_the_other_untouched() {
    let awc = two_sounds();
    let new = mono(44100, vec![5, -5, 10, -10, 20]);
    let out = Awc::parse(awc.with_sounds_replaced(&[NewSound { id: 0x10, pcm: &new }]).unwrap(), None).unwrap();
    assert_eq!(out.streams.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [0x10, 0x20]);
    let s = &out.sounds[0];
    assert_eq!((s.samples, s.sample_rate, s.codec), (5, 44100, Codec::Pcm16));
    assert_eq!(out.decode_sound(0).unwrap().samples, new.samples);
    assert_eq!(chunk_bytes(&out, 0, CHUNK_MARKERS), Some(&[1u8, 2, 3, 4][..]));
    // The other sound is byte for byte the same.
    for kind in [CHUNK_FORMAT, CHUNK_PEAK, CHUNK_SEEK_TABLE, CHUNK_DATA] {
        assert_eq!(chunk_bytes(&out, 1, kind), chunk_bytes(&awc, 1, kind), "chunk {kind:02x}");
    }
}

#[test]
fn replacing_an_adpcm_sound_writes_adpcm_with_new_peaks_and_no_seek_table() {
    let awc = two_sounds();
    let samples = tone(10_000);
    let new = mono(24000, samples.clone());
    let out = Awc::parse(awc.with_sounds_replaced(&[NewSound { id: 0x20, pcm: &new }]).unwrap(), None).unwrap();
    let s = &out.sounds[1];
    assert_eq!((s.samples, s.sample_rate, s.codec), (10_000, 24000, Codec::Adpcm));
    assert!(out.chunk(1, CHUNK_SEEK_TABLE).is_none());
    let format = chunk_bytes(&out, 1, CHUNK_FORMAT).unwrap();
    assert_eq!(format.len(), 24);
    assert_eq!(i32::from_le_bytes(format[4..8].try_into().unwrap()), 100, "loop point kept");
    assert_eq!(&format[10..12], &[0, 0], "headroom cleared");
    let first_peak = samples[..4096].iter().map(|s| s.unsigned_abs() as u32 * 2).max().unwrap() as u16;
    assert_eq!(&format[20..24], &[first_peak.to_le_bytes()[0], first_peak.to_le_bytes()[1], 0xEF, 0xBE]);
    // 10000 samples: windows 1 (4096..8192) gets a value, the short rest does not.
    assert_eq!(chunk_bytes(&out, 1, CHUNK_PEAK).unwrap().len(), 2);
    let decoded = out.decode_sound(1).unwrap();
    assert_eq!((decoded.samples.len(), decoded.sample_rate), (10_000, 24000));
}

#[test]
fn a_loop_point_past_the_new_end_is_dropped() {
    let awc = two_sounds();
    let new = mono(32000, tone(50));
    let out = Awc::parse(awc.with_sounds_replaced(&[NewSound { id: 0x20, pcm: &new }]).unwrap(), None).unwrap();
    let format = chunk_bytes(&out, 1, CHUNK_FORMAT).unwrap();
    assert_eq!(i32::from_le_bytes(format[4..8].try_into().unwrap()), -1);
    assert_eq!(chunk_bytes(&out, 1, CHUNK_PEAK).unwrap().len(), 0);
}

#[test]
fn chunks_are_aligned_and_the_header_points_past_the_tables() {
    let awc = two_sounds();
    let new = mono(8000, vec![1; 3]);
    let data = awc.with_sounds_replaced(&[NewSound { id: 0x10, pcm: &new }]).unwrap();
    let out = Awc::parse(data.clone(), None).unwrap();
    assert_eq!(
        u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize,
        16 + 2 * 4 + 7 * 8,
        "3 chunks of the new sound, 4 of the other"
    );
    for (_, chunks) in &out.streams {
        for c in chunks {
            assert_eq!(c.offset % if c.kind == CHUNK_DATA { 16 } else { 4 }, 0, "chunk {:02x}", c.kind);
        }
    }
}

#[test]
fn an_encrypted_container_is_written_in_the_clear() {
    let mut data =
        build(0xFF02, &[(7, vec![(CHUNK_FORMAT, format_chunk(2, 8000, 0)), (CHUNK_DATA, pcm_bytes(&[3, 4]))])]);
    let at = data.len() - 4;
    xor(&mut data[at..]);
    let awc = Awc::parse(data, Some(&xor)).unwrap();
    let new = mono(8000, vec![9, 9]);
    let out = awc.with_sounds_replaced(&[NewSound { id: 7, pcm: &new }]).unwrap();
    assert_eq!(u16::from_le_bytes([out[6], out[7]]), 0xFF00);
    assert_eq!(Awc::parse(out, None).unwrap().decode_sound(0).unwrap().samples, [9, 9]);
}

#[test]
fn refuses_what_it_cannot_write() {
    let awc = two_sounds();
    let stereo = Pcm { sample_rate: 8000, channels: 2, samples: vec![0; 4] };
    let replace = |pcm: &Pcm, id| awc.with_sounds_replaced(&[NewSound { id, pcm }]).unwrap_err();
    assert_eq!(replace(&stereo, 0x10), WriteError::Channels { id: 0x10, channels: 2 });
    assert_eq!(replace(&mono(96000, vec![0]), 0x10), WriteError::Rate { id: 0x10, rate: 96000 });
    assert_eq!(replace(&mono(8000, vec![]), 0x10), WriteError::Empty(0x10));
    assert_eq!(replace(&mono(8000, vec![0]), 0x99), WriteError::NoSound(0x99));
}

#[test]
fn streams_are_refused() {
    let mut format = Vec::new();
    for v in [1u32, 0x800, 1] {
        format.extend_from_slice(&v.to_le_bytes());
    }
    format.extend_from_slice(&[0; 16]);
    let awc = Awc::parse(build(0xFF04, &[(0, vec![(CHUNK_STREAM_FORMAT, format), (CHUNK_DATA, vec![0; 64])])]), None)
        .unwrap();
    assert_eq!(awc.with_sounds_replaced(&[]).unwrap_err(), WriteError::Stream);
}

#[test]
fn codec_for_keeps_pcm_and_otherwise_writes_adpcm() {
    assert_eq!(codec_for(Codec::Pcm16), Codec::Pcm16);
    assert_eq!(codec_for(Codec::Adpcm), Codec::Adpcm);
    assert_eq!(codec_for(Codec::Other(7)), Codec::Adpcm);
}
