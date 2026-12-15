use super::*;
use crate::util::test_support::*;

fn disk() -> Listing {
    listing("x64", Location::Disk(PathBuf::from("/game/x64")), Vec::new())
}

fn exports(name: &str, kind: ItemKind) -> Vec<Export> {
    of(&disk(), &item(name, kind))
}

#[test]
fn texture_dictionaries_export_to_pictures_and_gta_v_ones_to_openformats() {
    assert_eq!(exports("props.ytd", ItemKind::Resource), [Export::Png, Export::Dds, Export::OpenFormats]);
    assert_eq!(exports("props.wtd", ItemKind::Resource), [Export::Png, Export::Dds]);
}

#[test]
fn models_export_to_gltf_and_gta_v_ones_to_openformats() {
    for name in ["adder.ydr", "adder.yft", "peds.ydd"] {
        assert_eq!(exports(name, ItemKind::Resource), [Export::Gltf, Export::OpenFormats], "{name}");
    }
    assert_eq!(exports("car.wdr", ItemKind::Resource), [Export::Gltf]);
    assert_eq!(exports("player_zero", ItemKind::Ped), [Export::Gltf]);
}

#[test]
fn metadata_text_tables_and_movies_have_their_format() {
    assert_eq!(exports("map.ymap", ItemKind::Resource), [Export::Xml]);
    assert_eq!(exports("global.gxt2", ItemKind::File), [Export::Text]);
    assert_eq!(exports("hud.gfx", ItemKind::File), [Export::Swf]);
    assert_eq!(exports("readme.txt", ItemKind::File), []);
}

#[test]
fn audio_containers_export_to_openformats_and_wav() {
    assert_eq!(exports("boar_near.awc", ItemKind::File), [Export::OpenFormats, Export::Wav]);
    assert_eq!(Export::Wav.batch(), Some("wav"));
}

#[test]
fn folders_removed_files_and_container_entries_have_none() {
    assert_eq!(exports("levels", ItemKind::Dir), []);
    assert_eq!(exports("dlc.rpf", ItemKind::Archive), []);
    let removed = Item { mark: Some(Mark::Removed), ..item("adder.ydr", ItemKind::Resource) };
    assert_eq!(of(&disk(), &removed), []);
    let history = listing("", Location::History, Vec::new());
    assert_eq!(of(&history, &item("map.ymap", ItemKind::Resource)), []);
}

#[test]
fn every_export_has_its_own_action() {
    for e in ALL {
        assert_eq!(Export::of_action(e.action()), Some(e));
    }
    assert_eq!(Export::of_action("extract"), None);
}
