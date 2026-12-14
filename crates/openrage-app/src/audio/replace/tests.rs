use super::*;
use rage_formats::awc::{CHUNK_DATA, CHUNK_FORMAT};

/// A GTA V container of PCM sounds (id, samples, rate).
fn container(sounds: &[(u32, &[i16], u16)]) -> Awc {
    let head = 16 + sounds.len() * 4 + sounds.len() * 2 * 8;
    let mut table = Vec::new();
    let mut body = Vec::new();
    let mut words = Vec::new();
    for (id, samples, rate) in sounds {
        words.extend_from_slice(&(id | 2 << 29).to_le_bytes());
        let mut format = vec![0u8; 20];
        format[0..4].copy_from_slice(&(samples.len() as u32).to_le_bytes());
        format[8..10].copy_from_slice(&rate.to_le_bytes());
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        for (kind, bytes) in [(CHUNK_FORMAT, format), (CHUNK_DATA, data)] {
            let at = head + body.len();
            table.extend_from_slice(&(((kind as u64) << 56) | ((bytes.len() as u64) << 28) | at as u64).to_le_bytes());
            body.extend_from_slice(&bytes);
        }
    }
    let mut out = b"ADAT".to_vec();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0xFF00u16.to_le_bytes());
    out.extend_from_slice(&(sounds.len() as u32).to_le_bytes());
    out.extend_from_slice(&(head as u32).to_le_bytes());
    out.extend(words);
    out.extend(table);
    out.extend(body);
    Awc::parse(out, None).unwrap()
}

fn wav(name: &str, channels: u16, rate: u32, samples: &[i16]) -> (String, Vec<u8>) {
    (name.to_owned(), Pcm { sample_rate: rate, channels, samples: samples.to_vec() }.to_wav())
}

fn siren() -> u32 {
    rage_core::hash::joaat("siren_loop") & 0x1FFF_FFFF
}

#[test]
fn a_single_sound_takes_any_wav_and_reads_back() {
    let awc = container(&[(0x1234, &[1, 2, 3], 22050)]);
    let out = replace_with_wavs(&awc, "x.awc", &[wav("my new sound.wav", 1, 44100, &[7, 8, 9, 10])], None).unwrap();
    let back = Awc::parse(out.data, None).unwrap();
    assert_eq!(back.decode_sound(0).unwrap().samples, [7, 8, 9, 10]);
    assert_eq!(back.sounds[0].sample_rate, 44100);
    assert_eq!(out.changes[0].describe(), "00001234 ← my new sound.wav: 0.0 s → 0.0 s, 22050 Hz → 44100 Hz, PCM");
}

#[test]
fn wavs_go_to_the_sounds_they_are_named_after() {
    let awc = container(&[(0x0abc_def0, &[1], 8000), (siren(), &[2], 8000), (0x77, &[3], 8000)]);
    let wavs = [wav("SIREN_LOOP.wav", 1, 8000, &[20]), wav("vehicles_0abcdef0.wav", 1, 8000, &[10])];
    let out = replace_with_wavs(&awc, "x.awc", &wavs, None).unwrap();
    let back = Awc::parse(out.data, None).unwrap();
    let decoded: Vec<i16> = (0..3).map(|i| back.decode_sound(i).unwrap().samples[0]).collect();
    assert_eq!(decoded, [10, 20, 3]);
    assert_eq!(out.changes.iter().map(|c| c.id).collect::<Vec<_>>(), [siren(), 0x0abc_def0]);
}

#[test]
fn an_unnamed_wav_goes_to_the_selected_sound() {
    let awc = container(&[(0x10, &[1], 8000), (0x20, &[2], 8000)]);
    let out = replace_with_wavs(&awc, "x.awc", &[wav("new.wav", 1, 8000, &[5])], Some(0x20)).unwrap();
    assert_eq!(out.changes[0].id, 0x20);
    let err = replace_with_wavs(&awc, "x.awc", &[wav("new.wav", 1, 8000, &[5])], None).unwrap_err();
    assert!(err.to_string().contains("new.wav is not named after a sound of x.awc"), "{err}");
}

#[test]
fn stereo_wavs_are_refused() {
    let awc = container(&[(0x10, &[1], 8000)]);
    let err = replace_with_wavs(&awc, "x.awc", &[wav("a.wav", 2, 8000, &[1, 2])], None).unwrap_err();
    assert_eq!(err.to_string(), "a.wav has 2 channels; GTA V's sounds are mono: save it as mono (1 channel)");
}

#[test]
fn two_wavs_for_one_sound_are_refused() {
    let awc = container(&[(0x10, &[1], 8000), (0x20, &[2], 8000)]);
    let wavs = [wav("00000010.wav", 1, 8000, &[1]), wav("x_00000010.wav", 1, 8000, &[2])];
    let err = replace_with_wavs(&awc, "x.awc", &wavs, None).unwrap_err();
    assert_eq!(err.to_string(), "00000010.wav and x_00000010.wav would both replace sound 00000010");
}

#[test]
fn a_file_that_is_no_wav_is_named_in_the_error() {
    let awc = container(&[(0x10, &[1], 8000)]);
    let err = replace_with_wavs(&awc, "x.awc", &[("a.wav".into(), b"nope".to_vec())], None).unwrap_err();
    assert_eq!(format!("{err:#}"), "cannot read a.wav: not a WAV file");
}
