//! `openrage verify` and the game folder: which game it checks is not guessed.
//!
//! The `dirs` crate ignores the environment on Windows, so these run on Unix only.
#![cfg(unix)]

mod common;

use common::Sandbox;

#[test]
fn a_folder_with_the_programs_of_two_games_is_an_error_not_a_guess() {
    let s = Sandbox::with_game();
    std::fs::write(s.game.join("GTAIV.exe"), b"MZ").unwrap();
    std::fs::write(s.game.join("GTA5.exe"), b"MZ").unwrap();
    let out = s.run(&["verify"]).failure();
    assert!(out.stderr.contains("holds the programs of GTA IV and GTA V"), "{}", out.stderr);
    assert!(out.stderr.contains("--game"), "{}", out.stderr);
}

#[test]
fn a_folder_of_one_game_or_none_is_checked() {
    let s = Sandbox::with_game();
    s.run(&["verify"]).success();
    std::fs::write(s.game.join("GTA5_Enhanced.exe"), b"MZ").unwrap();
    s.run(&["verify"]).success();
}

#[test]
fn gta6_takes_no_format_flag() {
    let s = Sandbox::with_game();
    std::fs::write(s.game.join("game_scarlett_master.exe"), b"MZ").unwrap();
    let out = s.run(&["verify", "--textures"]).failure();
    assert!(out.stderr.contains("GTA VI verification checks archive data"), "{}", out.stderr);
}

#[test]
fn cutscenes_belong_to_gta4_only() {
    let s = Sandbox::with_game();
    let out = s.run(&["verify", "--cutscenes"]).failure();
    assert!(out.stderr.contains("--cutscenes checks GTA IV cutscenes; this is not GTA IV"), "{}", out.stderr);
}
