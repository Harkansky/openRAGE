//! When the user chose to write into the game itself, an OpenIV package's new DLC pack goes there.

mod common;

use std::io::{Cursor, Write};

use common::Scratch;
use openrage_app::install::{WriteTarget, set_write_target};
use openrage_app::oiv::Package;
use openrage_app::oiv::install::{install, preview, uninstall};
use rage_rpf::ArchiveWriter;

fn package(content: &str, files: &[(&str, &[u8])]) -> Package {
    let assembly = format!(
        "<?xml version=\"1.0\"?><package version=\"2.2\" id=\"{{1}}\" target=\"Five\"><metadata><name>Car</name>\
         <version><major>1</major><minor>0</minor></version></metadata><content>{content}</content></package>"
    );
    let mut buf = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut buf);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("assembly.xml", options).unwrap();
    zip.write_all(assembly.as_bytes()).unwrap();
    for (name, data) in files {
        zip.start_file(format!("content/{name}"), options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    buf.set_position(0);
    Package::read(buf).unwrap()
}

/// Set in the child process that runs the test with its own config folder.
const CHILD: &str = "OPENRAGE_OIV_IN_GAME_ROOT";

/// The choice is saved in the user's settings: the test runs again as a child process whose
/// config folder is a scratch folder, so the real settings stay untouched.
#[test]
fn a_new_dlc_pack_goes_into_the_game_when_that_is_chosen() {
    match std::env::var_os(CHILD) {
        Some(root) => in_game(std::path::Path::new(&root)),
        None => {
            let root = Scratch::new("oiv-in-game");
            // The test binary as cargo started it.
            let this_test = std::env::args_os().next().unwrap();
            let status = std::process::Command::new(this_test)
                .args(["--exact", "a_new_dlc_pack_goes_into_the_game_when_that_is_chosen", "--nocapture"])
                .env(CHILD, root.path())
                .env("XDG_CONFIG_HOME", root.join("config"))
                .status()
                .unwrap();
            assert!(status.success());
        }
    }
}

fn in_game(root: &std::path::Path) {
    let game = root.join("GTAV");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("GTA5.exe"), b"").unwrap();
    set_write_target(&game, WriteTarget::Game).unwrap();

    let rpf = ArchiveWriter::new().build().unwrap();
    let pkg = package(r#"<add source="dlc.rpf">update\x64\dlcpacks\newcar\dlc.rpf</add>"#, &[("dlc.rpf", &rpf)]);
    let plan = preview(&game, None, &pkg).unwrap();
    assert_eq!(plan.steps[0].detail, "in the game folder (writing into the game is chosen)");
    install(&game, None, &pkg).unwrap();
    assert_eq!(std::fs::read(game.join("update/x64/dlcpacks/newcar/dlc.rpf")).unwrap(), rpf);
    assert!(!game.join("mods/update").exists());
    uninstall(&game, "Car 1.0").unwrap();
    assert!(!game.join("update/x64/dlcpacks/newcar/dlc.rpf").exists());
}
