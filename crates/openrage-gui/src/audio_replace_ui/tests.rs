//! WAV files dropped on an audio container: which container they go to, the dialog, and the written result.

use super::*;
use crate::util::test_support::*;
use rage_formats::awc::Pcm;

fn wav_file(name: &str) -> LooseFile {
    LooseFile { rel: name.into(), source: PathBuf::from(name) }
}

fn place() -> Place {
    Place::Archive { vpath: "common.rpf".into(), in_overlay: false }
}

fn to(name: &str) -> Option<AwcTarget> {
    Some(AwcTarget { vpath: format!("common.rpf/{name}"), name: name.into(), place: place(), sound: None })
}

/// The target for `files` dropped on the open listing with the row `selected` selected.
fn target(selected: Option<&str>, files: &[LooseFile]) -> Option<AwcTarget> {
    let selected = selected.map(index_of);
    with_app(|a| {
        let l = a.listing.as_ref().unwrap();
        target_of(l, selected.and_then(|i| l.items.get(i)), files, "mods").expect("not refused").map(|(t, _)| t)
    })
}

/// Why `files` are refused on the open listing.
fn refused(selected: Option<&str>, files: &[LooseFile]) -> String {
    let selected = selected.map(index_of);
    with_app(|a| {
        let l = a.listing.as_ref().unwrap();
        target_of(l, selected.and_then(|i| l.items.get(i)), files, "mods").expect_err("refused")
    })
}

#[test]
fn a_wav_goes_to_the_selected_container_or_the_one_named_like_it() {
    let s = game_folder();
    install_app(Some(&game_path(&s)));
    open_listing(&game_path(&s), "common.rpf");
    assert_eq!(target(Some("sounds.awc"), &[wav_file("x.wav")]), to("sounds.awc"));
    assert_eq!(target(None, &[wav_file("SOUNDS.wav")]), to("sounds.awc"));
    // The selected archive is no container; the name decides.
    assert_eq!(target(Some("inner.rpf"), &[wav_file("sounds.wav")]), to("sounds.awc"));
    assert_eq!(target(None, &[wav_file("other.wav")]), None, "copied as usual");
    assert_eq!(target(Some("sounds.awc"), &[wav_file("x.wav"), wav_file("y.txt")]), None);
}

#[test]
fn a_wav_dropped_in_an_opened_container_goes_to_it_and_its_selected_sound() {
    let awc = Arc::new(rage_formats::awc::Awc::parse(awc_bytes(), None).expect("awc"));
    let mut l =
        listing("mods/common.rpf/sfx/sounds.awc", Location::Audio { awc }, vec![item("0000abcd", ItemKind::Sound)]);
    l.origin = Origin::Mods;
    let (target, _) = target_of(&l, Some(&l.items[0]), &[wav_file("new.wav")], "mods").unwrap().expect("target");
    assert_eq!(target.name, "sounds.awc");
    assert_eq!(target.place, Place::Archive { vpath: "common.rpf/sfx".into(), in_overlay: true });
    assert_eq!(target.sound, Some(0xabcd));
}

fn tone() -> Pcm {
    Pcm { sample_rate: 22050, channels: 1, samples: (0..22050).map(|i| ((i % 100) * 300 - 15000) as i16).collect() }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_dropped_wav_replaces_the_sound_in_the_mods_folder() {
    let s = game_folder();
    let game = game_path(&s);
    install_app(Some(&game));
    let ui = headless();
    crate::callbacks::wire_archive(&ui);
    navigate_now(&ui, "common.rpf", true);
    ui.set_edit_mode(true);
    let wav = s.write("drop/sounds.wav", &tone().to_wav());
    let target = target(None, &[LooseFile { rel: "sounds.wav".into(), source: wav.clone() }]).expect("target");
    // What `dropped` does in the background, then on the UI thread.
    let replaced = convert(&game, None, &target, &Source::Wavs(vec![wav])).expect("converts");
    show(&ui, &game, target, replaced);
    assert!(ui.get_drop_visible());
    assert_eq!(ui.get_drop_title(), "Replace a sound of sounds.awc with sounds.wav");
    assert_eq!(ui.get_drop_names(), "00000007 ← sounds.wav: 2.0 s → 1.0 s, 8000 Hz → 22050 Hz, PCM");
    assert_eq!(ui.get_drop_mods_path(), "mods/common.rpf");
    assert_eq!(ui.get_drop_mods_note(), "sounds.awc is replaced.");
    let original = std::fs::read(game.join("common.rpf")).unwrap();
    ui.invoke_drop_copy(true);
    let rate = || openrage_app::audio::load(&game, None, "common.rpf/sounds.awc").ok().map(|a| a.sounds[0].sample_rate);
    wait_until("the container in the archive copy", || rate() == Some(22050));
    let awc = openrage_app::audio::load(&game, None, "common.rpf/sounds.awc").expect("as the game sees it");
    assert_eq!(awc.decode_sound(0).expect("decodes").samples, tone().samples);
    assert!(game.join("mods/common.rpf").is_file());
    assert_eq!(std::fs::read(game.join("common.rpf")).unwrap(), original, "the game's archive is untouched");
}

#[test]
fn a_stereo_wav_is_refused_with_its_name() {
    let s = game_folder();
    let game = game_path(&s);
    install_app(Some(&game));
    let stereo = Pcm { sample_rate: 8000, channels: 2, samples: vec![0; 8] };
    let wav = s.write("drop/sounds.wav", &stereo.to_wav());
    let err = convert(&game, None, &to("sounds.awc").unwrap(), &Source::Wavs(vec![wav])).unwrap_err();
    assert_eq!(err.to_string(), "sounds.wav has 2 channels; GTA V's sounds are mono: save it as mono (1 channel)");
}

#[test]
fn an_oac_goes_to_the_container_named_like_it_whatever_else_is_dropped() {
    let s = game_folder();
    install_app(Some(&game_path(&s)));
    open_listing(&game_path(&s), "common.rpf");
    let oac = LooseFile { rel: "sounds.oac".into(), source: PathBuf::from("/x/sounds.oac") };
    let folder = wav_file("sounds/00000007.wav");
    let found = with_app(|a| {
        target_of(
            a.listing.as_ref().unwrap(),
            None,
            &[oac.clone(), LooseFile { rel: folder.rel.clone(), source: folder.source.clone() }],
            "mods",
        )
    });
    assert_eq!(found, Ok(Some((to("sounds.awc").unwrap(), Source::Oac(PathBuf::from("/x/sounds.oac"))))));
    let two = refused(None, &[oac.clone(), wav_file("b.oac")]);
    assert_eq!(two, "2 .oac files: import one at a time, each is converted.");
    let mixed = refused(None, &[oac, wav_file("notes.txt")]);
    assert_eq!(mixed, "sounds.oac is converted, not copied: import it without other files (notes.txt).");
    assert!(replaces_sounds("sounds.awc", Path::new("/x/sounds.oac")));
    assert!(!replaces_sounds("sounds.ytd", Path::new("/x/sounds.oac")));
}

#[test]
fn an_oac_converts_with_its_fields_and_the_preview_lists_its_notes() {
    let s = game_folder();
    let game = game_path(&s);
    install_app(Some(&game));
    s.write("drop/sounds/00000007.wav", &tone().to_wav());
    s.write("drop/sounds/new.wav", &Pcm { sample_rate: 8000, channels: 1, samples: vec![1; 80] }.to_wav());
    let track = |name: &str, wave: &str| {
        format!(
            "\t\tWaveTrack {name}\r\n\t\t{{\r\n\t\t\tCompression ADPCM\r\n\t\t\tHeadroom 12\r\n\t\t\tWave {wave}\r\n\t\t\tEvents x\r\n\t\t}}\r\n"
        )
    };
    let text = format!(
        "Version 1 11\r\n{{\r\n\tIsStream False\r\n\tDescriptorsInOrder False\r\n\tEntries\r\n\t{{\r\n{}{}\t}}\r\n}}\r\n",
        track("0x00000007", "sounds\\00000007.wav"),
        track("NEW_ONE", "sounds\\new.wav")
    );
    let oac = s.write("drop/sounds.oac", text.as_bytes());
    let replaced = convert(&game, None, &to("sounds.awc").unwrap(), &Source::Oac(oac)).expect("converts");
    let (title, lines) = describe(&to("sounds.awc").unwrap(), &replaced);
    assert_eq!(title, "Replace 2 sounds of sounds.awc");
    let lines: Vec<&str> = lines.lines().collect();
    assert_eq!(lines[0], "00000007 ← sounds/00000007.wav: 2.0 s → 1.0 s, 8000 Hz → 22050 Hz, IMA ADPCM");
    assert!(lines[1].ends_with("← sounds/new.wav: new, 0.0 s, 8000 Hz, IMA ADPCM"), "{}", lines[1]);
    assert_eq!(lines[2], "Events of 0x00000007 (line 12) is not read; the container's own stay");
    let awc = rage_formats::awc::Awc::parse(replaced.data, None).expect("parses");
    assert_eq!(awc.sounds.len(), 2);
    assert!(awc.sounds.iter().all(|s| s.codec == rage_formats::awc::Codec::Adpcm));
}

/// An `.oac` of one sound (id 7) with its folder, as OpenIV exports `sounds.awc`; the `.oac`'s path.
fn export(s: &Scratch, name: &str) -> PathBuf {
    s.write(&format!("drop/{name}/00000007.wav"), &tone().to_wav());
    let text = format!(
        "Version 1 11\r\n{{\r\n\tIsStream False\r\n\tDescriptorsInOrder False\r\n\tEntries\r\n\t{{\r\n\
         \t\tWaveTrack 0x00000007\r\n\t\t{{\r\n\t\t\tCompression PCM\r\n\t\t\tWave {name}\\00000007.wav\r\n\t\t}}\r\n\
         \t}}\r\n}}\r\n"
    );
    s.write(&format!("drop/{name}.oac"), text.as_bytes())
}

const NO_OTHER: &str = "other.oac was not imported: there is no other.awc in this archive folder to convert it into. \
                        Open the folder that has other.awc, or select another .awc and use Replace…";

/// A window on `vpath` with editing unlocked.
fn window(s: &Scratch, vpath: &str) -> AppWindow {
    install_app(Some(&game_path(s)));
    let ui = headless();
    crate::callbacks::wire_archive(&ui);
    navigate_now(&ui, vpath, true);
    ui.set_edit_mode(true);
    ui.set_status("".into());
    ui
}

#[test]
fn importing_an_oac_converts_it_into_the_container_of_its_name() {
    let s = game_folder();
    let ui = window(&s, "common.rpf");
    let oac = export(&s, "sounds");
    archive_ops::archive_import(&ui, Some(vec![oac.clone()]));
    assert_eq!(ui.get_status(), "Converting audio for sounds.awc…");
    assert!(!ui.get_busy(), "nothing is written before the dialog is answered");
    // Picked together with its WAVs: the same.
    ui.set_status("".into());
    archive_ops::archive_import(&ui, Some(vec![oac, s.path().join("drop/sounds/00000007.wav")]));
    assert_eq!(ui.get_status(), "Converting audio for sounds.awc…");
}

#[test]
fn an_oac_its_folder_or_both_dropped_on_the_archive_are_converted() {
    let s = game_folder();
    let ui = window(&s, "common.rpf");
    let oac = export(&s, "sounds");
    let folder = s.path().join("drop/sounds");
    for paths in [vec![oac.clone()], vec![oac.clone(), folder.clone()], vec![folder]] {
        let files = drop_ui::collect(&paths).files;
        let found = with_app(|a| target_of(a.listing.as_ref().unwrap(), None, &files, "mods"));
        assert_eq!(found, Ok(Some((to("sounds.awc").unwrap(), Source::Oac(oac.clone())))), "{paths:?}");
        ui.set_status("".into());
        drop_ui::files_dropped(&ui, paths);
        assert_eq!(ui.get_status(), "Converting audio for sounds.awc…");
        assert!(!ui.get_drop_visible(), "no copy dialog");
    }
    let replaced = convert(&game_path(&s), None, &to("sounds.awc").unwrap(), &Source::Oac(oac)).expect("converts");
    let awc = rage_formats::awc::Awc::parse(replaced.data, None).expect("parses");
    assert_eq!(awc.decode_sound(0).expect("decodes").samples, tone().samples);
}

#[test]
fn an_oac_without_its_container_is_refused_and_never_copied() {
    let s = game_folder();
    let ui = window(&s, "common.rpf");
    let before = std::fs::read(game_path(&s).join("common.rpf")).unwrap();
    let oac = export(&s, "other");
    let folder = s.path().join("drop/other");
    archive_ops::archive_import(&ui, Some(vec![oac.clone()]));
    assert_eq!(ui.get_status_error(), NO_OTHER);
    for paths in [vec![oac.clone()], vec![oac.clone(), folder.clone()], vec![folder.clone()]] {
        ui.set_status_error("".into());
        drop_ui::files_dropped(&ui, paths);
        assert_eq!(ui.get_status_error(), NO_OTHER);
        assert!(!ui.get_drop_visible(), "no copy dialog");
    }
    // Another container that happens to be selected is not meant.
    assert_eq!(refused(Some("sounds.awc"), &drop_ui::collect(std::slice::from_ref(&oac)).files), NO_OTHER);
    // The folder without its .oac.
    std::fs::remove_file(&oac).unwrap();
    let wavs = refused(None, &drop_ui::collect(&[folder]).files);
    assert!(wavs.starts_with("The WAV files of other were not imported: there is no other.awc"), "{wavs}");
    assert!(!ui.get_busy());
    assert_eq!(std::fs::read(game_path(&s).join("common.rpf")).unwrap(), before);
    assert!(!game_path(&s).join("mods/common.rpf").exists());
}

#[test]
fn an_oac_dropped_on_a_folder_outside_archives_is_refused() {
    let s = game_folder();
    let ui = window(&s, "");
    let oac = export(&s, "other");
    drop_ui::files_dropped(&ui, vec![oac]);
    assert_eq!(ui.get_status_error(), NO_OTHER);
    assert!(!ui.get_drop_visible());
    // A folder of WAVs is an ordinary folder there.
    std::fs::remove_file(s.path().join("drop/other.oac")).unwrap();
    assert_eq!(target(None, &drop_ui::collect(&[s.path().join("drop/other")]).files), None);
}

#[test]
fn sounds_dropped_in_an_opened_container_are_converted() {
    let s = game_folder();
    let ui = window(&s, "common.rpf/sounds.awc");
    assert!(with_app(|a| matches!(a.listing.as_ref().unwrap().location, Location::Audio { .. })));
    drop_ui::files_dropped(&ui, vec![export(&s, "other")]);
    assert_eq!(ui.get_status(), "Converting audio for sounds.awc…");
}
