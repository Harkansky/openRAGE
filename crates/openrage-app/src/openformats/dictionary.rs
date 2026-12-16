//! Importing an `.odd` onto a drawable dictionary (`.ydd`: clothing, parts
//! of peds): each drawable of the files onto the one of the same name.

use super::*;

/// Imports the drawables of an `.odd` onto the game file. Drawables the
/// files leave out stay as they are; the dictionary gets no new ones.
pub(super) fn import_dictionary(template: &Resource, files: &[OfDrawable], options: ImportOptions) -> Result<Imported> {
    let game = of::read_ydd(template)?;
    let places = match_drawables(&game, files)?;
    let mut notes = Vec::new();
    let mut changes = Vec::new();
    for (d, &i) in files.iter().zip(&places) {
        let mut own = Vec::new();
        let change = drawable_change(template, Place::Entry(i), &game[i], d, options, &mut own)
            .with_context(|| format!("drawable {}", d.name))?;
        notes.extend(own.into_iter().map(|n| format!("{}: {n}", d.name)));
        if change.meshes.is_some() || !change.textures.is_empty() {
            changes.push(change);
        }
    }
    for (i, d) in game.iter().enumerate() {
        if !places.contains(&i) {
            notes.push(format!("{} is not among the files; it stays as it is", d.name));
        }
    }
    let file = write_changes(template, &changes, &mut notes)?;
    notes.push(match changes.len() {
        0 => "nothing differs from the game file".into(),
        n => format!("{n} of {} drawables changed", game.len()),
    });
    Ok(Imported { file, notes })
}

/// For each drawable of the files, the game file's of the same name.
pub(super) fn match_drawables(game: &[OfDrawable], files: &[OfDrawable]) -> Result<Vec<usize>> {
    let mut places: Vec<usize> = Vec::new();
    for d in files {
        let same = |g: &OfDrawable| g.name.eq_ignore_ascii_case(&d.name);
        let i = game.iter().position(same).with_context(|| {
            let names: Vec<&str> = game.iter().map(|g| g.name.as_str()).collect();
            format!(
                "{} is not a drawable of the game file; new ones cannot be added. It has {}",
                d.name,
                names.join(", ")
            )
        })?;
        if places.contains(&i) {
            bail!("{} is given twice", d.name);
        }
        places.push(i);
    }
    if places.is_empty() {
        bail!("the files have no drawables");
    }
    Ok(places)
}
