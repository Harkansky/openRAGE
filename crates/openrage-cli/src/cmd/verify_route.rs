//! Which check `openrage verify` runs for a game and a set of flags.
//!
//! One function per game, each a complete list of what that game does with
//! the flags in the order they are looked at: a line for one game cannot hide
//! a line of another, and a new game is a compile error until it has its own
//! function. `verify_route.snap` pins every route down.

use rage_core::game::Game;

/// The flags of `openrage verify`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub(crate) textures: bool,
    pub(crate) models: bool,
    pub(crate) audio: bool,
    pub(crate) animations: bool,
    pub(crate) meta: bool,
    pub(crate) text: bool,
    pub(crate) particles: bool,
    pub(crate) collisions: bool,
    pub(crate) paths: bool,
    pub(crate) scripts: bool,
    pub(crate) media: bool,
    pub(crate) cutscenes: bool,
    pub(crate) rebuild: bool,
    pub(crate) openformats: bool,
}

/// The check to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    /// GTA VI with a flag it does not know: an error.
    Gta6Rejected,
    Gta6Animations,
    Gta6Archives,
    Gta4ModelsRebuild,
    Gta4Models,
    OpenFormats,
    ModelWriter,
    Models,
    Gta4Sounds,
    Audio,
    Media,
    Gta4Scripts,
    Scripts,
    Paths,
    Gta4CollisionsRebuild,
    Gta4Collisions,
    CollisionWriter,
    Collisions,
    Particles,
    Gta4Text,
    Text,
    MetaRebuild,
    Meta,
    Gta4Cutscenes,
    /// `--cutscenes` outside GTA IV: an error.
    CutscenesNotGta4,
    Gta4AnimationsRebuild,
    Gta4Animations,
    Animations,
    Rdr2Rebuild,
    Gta4Tables,
    /// `--rebuild` without `--textures` outside GTA IV and RDR2: an error.
    RebuildNeedsTexturesOrModels,
    Gta4Archives,
    Archives,
    Gta4Textures,
    Textures,
}

/// The check for `f` in the game `game`.
pub(crate) fn route(game: Game, f: Flags) -> Route {
    match game {
        Game::Gta4 => gta4(f),
        Game::Gta5(_) => gta5(f),
        Game::Rdr2 => rdr2(f),
        Game::Gta6 => gta6(f),
    }
}

/// GTA VI: archive data, or clip dictionaries; every other flag is an error.
fn gta6(f: Flags) -> Route {
    let other = f.textures
        || f.models
        || f.audio
        || f.meta
        || f.text
        || f.particles
        || f.collisions
        || f.paths
        || f.scripts
        || f.media
        || f.cutscenes
        || f.rebuild
        || f.openformats;
    if other {
        Route::Gta6Rejected
    } else if f.animations {
        Route::Gta6Animations
    } else {
        Route::Gta6Archives
    }
}

/// GTA IV: its own check for most flags; `--rebuild` without `--textures` rebuilds the tables.
fn gta4(f: Flags) -> Route {
    use Route::*;
    let rebuild = f.rebuild;
    if f.models {
        if rebuild { Gta4ModelsRebuild } else { Gta4Models }
    } else if f.audio {
        Gta4Sounds
    } else if f.media {
        Media
    } else if f.scripts {
        Gta4Scripts
    } else if f.paths {
        Paths
    } else if f.collisions {
        if rebuild { Gta4CollisionsRebuild } else { Gta4Collisions }
    } else if f.particles {
        Particles
    } else if f.text {
        Gta4Text
    } else if f.meta {
        if rebuild { MetaRebuild } else { Meta }
    } else if f.cutscenes {
        Gta4Cutscenes
    } else if f.animations {
        if rebuild { Gta4AnimationsRebuild } else { Gta4Animations }
    } else if f.textures {
        Gta4Textures
    } else if rebuild {
        Gta4Tables
    } else {
        Gta4Archives
    }
}

/// GTA V (and a folder of no known game): the general checks; `--cutscenes` is GTA IV's.
fn gta5(f: Flags) -> Route {
    general(f, Route::RebuildNeedsTexturesOrModels)
}

/// RDR2: the general checks; `--rebuild` without `--textures` and without a check of its own rebuilds the archives.
fn rdr2(f: Flags) -> Route {
    general(f, Route::Rdr2Rebuild)
}

/// The checks of the games that share them. `rebuild_alone` is what `--rebuild` means
/// with no format to rebuild.
fn general(f: Flags, rebuild_alone: Route) -> Route {
    use Route::*;
    let rebuild = f.rebuild;
    if f.models {
        if f.openformats {
            OpenFormats
        } else if rebuild {
            ModelWriter
        } else {
            Models
        }
    } else if f.audio {
        Audio
    } else if f.media {
        Media
    } else if f.scripts {
        Scripts
    } else if f.paths {
        Paths
    } else if f.collisions {
        if rebuild { CollisionWriter } else { Collisions }
    } else if f.particles {
        Particles
    } else if f.text {
        Text
    } else if f.meta {
        if rebuild { MetaRebuild } else { Meta }
    } else if f.cutscenes {
        CutscenesNotGta4
    } else if f.animations {
        Animations
    } else if f.textures {
        Textures
    } else if rebuild {
        rebuild_alone
    } else {
        Archives
    }
}

#[cfg(test)]
mod tests {
    use rage_core::game::Gta5Edition;

    use super::*;

    const GAMES: [(&str, Game); 4] =
        [("gta5", Game::Gta5(Gta5Edition::Legacy)), ("gta4", Game::Gta4), ("rdr2", Game::Rdr2), ("gta6", Game::Gta6)];

    const NAMES: [&str; 14] = [
        "textures",
        "models",
        "audio",
        "animations",
        "meta",
        "text",
        "particles",
        "collisions",
        "paths",
        "scripts",
        "media",
        "cutscenes",
        "rebuild",
        "openformats",
    ];

    fn flags(bits: u32) -> Flags {
        let b = |i: u32| bits & (1 << i) != 0;
        Flags {
            textures: b(0),
            models: b(1),
            audio: b(2),
            animations: b(3),
            meta: b(4),
            text: b(5),
            particles: b(6),
            collisions: b(7),
            paths: b(8),
            scripts: b(9),
            media: b(10),
            cutscenes: b(11),
            rebuild: b(12),
            openformats: b(13),
        }
    }

    /// Every game with no flag, one flag and two flags: the check each runs.
    fn table() -> String {
        let mut out = String::new();
        for (name, game) in GAMES {
            for bits in 0u32..(1 << 14) {
                if bits.count_ones() > 2 {
                    continue;
                }
                let set: Vec<&str> = (0..14).filter(|i| bits & (1 << i) != 0).map(|i| NAMES[i as usize]).collect();
                out.push_str(&format!("{name:<10} {:<22} {:?}\n", set.join(","), route(game, flags(bits))));
            }
        }
        out
    }

    /// The route of every combination is the one in `verify_route.snap`. A change to
    /// a route shows as a change of this file: review it line by line.
    /// `UPDATE_SNAPSHOT=1 cargo test -p openrage-cli verify_route` rewrites it.
    #[test]
    fn the_routes_are_the_ones_in_the_snapshot() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/cmd/verify_route.snap");
        if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
            std::fs::write(path, table()).unwrap();
        }
        assert!(include_str!("verify_route.snap") == table(), "the routes changed: see verify_route.snap");
    }

    #[test]
    fn gta6_never_reaches_a_check_of_another_game() {
        for bits in 0u32..(1 << 14) {
            let r = route(Game::Gta6, flags(bits));
            assert!(matches!(r, Route::Gta6Rejected | Route::Gta6Animations | Route::Gta6Archives), "{bits:#b}");
        }
    }

    #[test]
    fn a_route_named_for_a_game_is_only_that_games() {
        for bits in 0u32..(1 << 14) {
            let f = flags(bits);
            for (_, game) in GAMES {
                let name = format!("{:?}", route(game, f));
                assert!(game == Game::Gta4 || !name.starts_with("Gta4"), "{name} for {game:?}: {f:?}");
                assert!(game == Game::Rdr2 || !name.starts_with("Rdr2"), "{name} for {game:?}: {f:?}");
                assert!(game == Game::Gta6 || !name.starts_with("Gta6"), "{name} for {game:?}: {f:?}");
            }
        }
    }

    #[test]
    fn the_edition_of_gta5_makes_no_difference() {
        for bits in 0u32..(1 << 14) {
            let f = flags(bits);
            assert_eq!(route(Game::Gta5(Gta5Edition::Legacy), f), route(Game::Gta5(Gta5Edition::Enhanced), f));
        }
    }
}
