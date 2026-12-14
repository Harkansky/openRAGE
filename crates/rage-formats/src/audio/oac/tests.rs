use super::*;

/// An `.oac` like OpenIV writes (CRLF line ends, tabs), with tracks made up for the test.
const SAMPLE: &str = "Version 1 11\r\n{\r\n\tIsStream False\r\n\tDescriptorsInOrder True\r\n\tEntries\r\n\t{\r\n\
\t\tWaveTrack 0x005164F6\r\n\t\t{\r\n\t\t\tCompression PCM\r\n\t\t\tHeadroom -101\r\n\t\t\tLoopPoint -1\r\n\
\t\t\tLoopBegin 0\r\n\t\t\tLoopEnd 0\r\n\t\t\tPlayBegin 0\r\n\t\t\tPlayEnd 0\r\n\t\t\tWave sounds\\0x005164F6.wav\r\n\
\t\t\tAnimClip null\r\n\t\t\tEvents null\r\n\t\t\tUNKNOWN_23097A2B null\r\n\t\t}\r\n\
\t\tWaveTrack MY_LINE_01\r\n\t\t{\r\n\t\t\tCompression ADPCM\r\n\t\t\tHeadroom 154\r\n\t\t\tLoopPoint 100\r\n\
\t\t\tWave sounds\\MY_LINE_01.wav\r\n\t\t\tAnimClip sounds\\MY_LINE_01.yclip\r\n\t\t\tEvents something\r\n\t\t}\r\n\
\t}\r\n}\r\n";

#[test]
fn reads_tracks_with_ids_names_and_fields() {
    let oac = read_oac(SAMPLE).unwrap();
    assert_eq!(oac.version, "1 11");
    assert!(oac.in_order);
    let [a, b] = oac.tracks.as_slice() else { panic!("two tracks") };
    assert_eq!((a.id, a.codec, a.playback.headroom, a.playback.loop_point), (0x005164F6, Codec::Pcm16, -101, -1));
    assert_eq!(a.wave.as_deref(), Some("sounds/0x005164F6.wav"));
    assert_eq!((a.anim_clip.as_deref(), a.ignored.len()), (None, 0), "null fields are none");
    assert_eq!(b.id, joaat("my_line_01") & 0x1FFF_FFFF);
    assert_eq!((b.codec, b.playback.headroom, b.playback.loop_point), (Codec::Adpcm, 154, 100));
    assert_eq!(b.playback.play_end, 0, "missing fields are zero");
    assert_eq!(b.anim_clip.as_deref(), Some("sounds/MY_LINE_01.yclip"));
    assert_eq!(b.ignored, [("Events".to_owned(), 28)]);
}

#[test]
fn a_name_with_0x_is_an_id_and_others_are_hashed() {
    assert_eq!(track_id("0x1AAA0EE3"), Some(0x1AAA_0EE3));
    assert_eq!(track_id("0xFFFFFFFF"), Some(0x1FFF_FFFF));
    assert_eq!(track_id("STRIP_DANCING_MP_01"), Some(joaat("strip_dancing_mp_01") & 0x1FFF_FFFF));
    assert_eq!(track_id("0xZZ"), None);
}

#[test]
fn refuses_what_it_cannot_read() {
    assert_eq!(read_oac("hello").unwrap_err(), OacError::NotOac);
    assert_eq!(read_oac("Version 1 11\n{\n\tIsStream True\n}\n").unwrap_err(), OacError::Stream);
    let unclosed = "Version 1 11\n{\n\tEntries\n\t{\n";
    assert!(matches!(read_oac(unclosed), Err(OacError::Syntax { line: 4, .. })));
    let extra = "Version 1 11\n{\n}\n}\n";
    assert_eq!(read_oac(extra).unwrap_err().to_string(), "line 4: too many }");
    let bad = "Version 1 11\n{\n\tEntries\n\t{\n\t\tWaveTrack a\n\t\t{\n\t\t\tHeadroom loud\n\t\t}\n\t}\n}\n";
    assert_eq!(read_oac(bad).unwrap_err().to_string(), "line 7: Headroom: \"loud\" is not a number");
    let codec = "Version 1 11\n{\n\tEntries\n\t{\n\t\tWaveTrack a\n\t\t{\n\t\t\tCompression XMA\n\t\t}\n\t}\n}\n";
    assert_eq!(
        read_oac(codec).unwrap_err().to_string(),
        "line 7: compression XMA cannot be written (only PCM and ADPCM)"
    );
    let twice =
        "Version 1 11\n{\n\tEntries\n\t{\n\t\tWaveTrack a\n\t\t{\n\t\t}\n\t\tWaveTrack A\n\t\t{\n\t\t}\n\t}\n}\n";
    assert_eq!(read_oac(twice).unwrap_err().to_string(), "line 8: A has the same id as a (line 5)");
}

#[test]
fn deep_nesting_is_refused() {
    let text = format!("Version 1\n{}", "x\n{\n".repeat(20));
    assert!(matches!(read_oac(&text), Err(OacError::Syntax { .. })));
}
