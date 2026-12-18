//! Which check `openrage verify` runs for a game folder and a set of flags.
//!
//! This is the order of the arms `main` used to hold inline, moved here so a
//! table can pin it down (`verify_route.snap`): the first line that matches wins, and
//! each game-specific line is placed where it must not hide a line below it.

/// What the game folder holds, as the checks need it. A folder with the
/// programs of several games can be more than one (GTA IV with GTA VI's
/// program is GTA IV only, as `detect::is_gta6_dir` says).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Which {
    pub(crate) gta4: bool,
    pub(crate) rdr2: bool,
    pub(crate) gta6: bool,
}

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

/// The check for `f` in a folder that is `w`; the first line that matches wins.
pub(crate) fn route(w: Which, f: Flags) -> Route {
    use Route::*;
    let Flags {
        textures,
        models,
        audio,
        animations,
        meta,
        text,
        particles,
        collisions,
        paths,
        scripts,
        media,
        cutscenes,
        rebuild,
        openformats,
    } = f;
    let Which { gta4, rdr2, gta6 } = w;
    if gta6 {
        let other = textures
            || models
            || audio
            || meta
            || text
            || particles
            || collisions
            || paths
            || scripts
            || media
            || cutscenes
            || rebuild
            || openformats;
        return if other {
            Gta6Rejected
        } else if animations {
            Gta6Animations
        } else {
            Gta6Archives
        };
    }
    match () {
        _ if models && rebuild && gta4 => Gta4ModelsRebuild,
        _ if models && gta4 => Gta4Models,
        _ if models && openformats => OpenFormats,
        _ if models && rebuild => ModelWriter,
        _ if models => Models,
        _ if audio && gta4 => Gta4Sounds,
        _ if audio => Audio,
        _ if media => Media,
        _ if scripts && gta4 => Gta4Scripts,
        _ if scripts => Scripts,
        _ if paths => Paths,
        _ if collisions && rebuild && gta4 => Gta4CollisionsRebuild,
        _ if collisions && gta4 => Gta4Collisions,
        _ if collisions && rebuild => CollisionWriter,
        _ if collisions => Collisions,
        _ if particles => Particles,
        _ if text && gta4 => Gta4Text,
        _ if text => Text,
        _ if meta && rebuild => MetaRebuild,
        _ if meta => Meta,
        _ if cutscenes && gta4 => Gta4Cutscenes,
        _ if cutscenes => CutscenesNotGta4,
        _ if animations && rebuild && gta4 => Gta4AnimationsRebuild,
        _ if animations && gta4 => Gta4Animations,
        _ if animations => Animations,
        _ if !textures && !models && rebuild && rdr2 => Rdr2Rebuild,
        _ if !textures && rebuild && gta4 => Gta4Tables,
        _ if !textures && rebuild => RebuildNeedsTexturesOrModels,
        _ if !textures && gta4 => Gta4Archives,
        _ if !textures => Archives,
        _ if gta4 => Gta4Textures,
        _ => Textures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Every game folder kind with no flag, one flag and two flags: the check each runs.
    fn table() -> String {
        let mut out = String::new();
        for kind in 0u8..8 {
            let w = Which { gta4: kind & 1 != 0, rdr2: kind & 2 != 0, gta6: kind & 4 != 0 };
            let mut game = String::new();
            for (on, name) in [(w.gta4, "gta4"), (w.rdr2, "rdr2"), (w.gta6, "gta6")] {
                if on {
                    game.push_str(name);
                    game.push('+');
                }
            }
            let game = if game.is_empty() { "other".to_owned() } else { game.trim_end_matches('+').to_owned() };
            for bits in 0u32..(1 << 14) {
                if bits.count_ones() > 2 {
                    continue;
                }
                let set: Vec<&str> = (0..14).filter(|i| bits & (1 << i) != 0).map(|i| NAMES[i as usize]).collect();
                out.push_str(&format!("{game:<10} {:<22} {:?}\n", set.join(","), route(w, flags(bits))));
            }
        }
        out
    }

    /// The route of every combination is the one in `verify_route.snap`. A change to
    /// the order of the lines in `route` shows as a change of this file: review it
    /// line by line (a checkout with CRLF line ends reads the same). `UPDATE_SNAPSHOT=1 cargo test -p openrage-cli verify_route` rewrites it.
    #[test]
    fn the_routes_are_the_ones_in_the_snapshot() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/cmd/verify_route.snap");
        if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
            std::fs::write(path, table()).unwrap();
        }
        assert!(
            include_str!("verify_route.snap").replace("\r\n", "\n") == table(),
            "the routes changed: see verify_route.snap"
        );
    }

    #[test]
    fn gta6_never_reaches_a_game_specific_check() {
        for bits in 0u32..(1 << 14) {
            let r = route(Which { gta4: false, rdr2: false, gta6: true }, flags(bits));
            assert!(matches!(r, Route::Gta6Rejected | Route::Gta6Animations | Route::Gta6Archives), "{bits:#b}");
        }
    }

    #[test]
    fn a_game_line_never_hides_the_line_of_another_game() {
        // The game-specific routes need their game; the others need none.
        for bits in 0u32..(1 << 14) {
            let f = flags(bits);
            for kind in 0u8..4 {
                let w = Which { gta4: kind & 1 != 0, rdr2: kind & 2 != 0, gta6: false };
                let name = format!("{:?}", route(w, f));
                if name.starts_with("Gta4") {
                    assert!(w.gta4, "{name} without GTA IV: {f:?}");
                }
                if name.starts_with("Rdr2") {
                    assert!(w.rdr2, "{name} without RDR2: {f:?}");
                }
            }
        }
    }
}
