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
        target_of(l, selected.and_then(|i| l.items.get(i)), files, "mods")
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
    let target = target_of(&l, Some(&l.items[0]), &[wav_file("new.wav")], "mods").expect("target");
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
    let replaced = convert(&game, None, &target, &[wav]).expect("converts");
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
    let err = convert(&game, None, &to("sounds.awc").unwrap(), &[wav]).unwrap_err();
    assert_eq!(err.to_string(), "sounds.wav has 2 channels; GTA V's sounds are mono: save it as mono (1 channel)");
}
