//! `openrage replace-model` for GTA IV.

use super::*;
use openrage_app::obj::{ImportOptions, gta4};
use rage_formats::texture::Texture;
use rage_formats::ytd_write::Edit;

/// Replaces the meshes of the GTA IV model at `vpath` (its file is `raw`) with an OBJ's.
/// A collision file (`.wbn`, `.wbd`) gets the OBJ as its collision.
pub(super) fn replace(game_dir: &Path, vpath: &str, raw: &[u8], obj: &Path, o: &ReplaceOptions) -> Result<()> {
    if gta4::is_collision(vpath) {
        return replace_collision(game_dir, vpath, raw, obj, o);
    }
    if !gta4::is_model(vpath) {
        bail!(
            "{vpath} is not a drawable (.wdr), fragment (.wft), drawable dictionary (.wdd) or collision (.wbn, .wbd)"
        );
    }
    if o.collision.is_some() {
        bail!("--collision is for GTA V's drawables (.ydr); GTA IV models keep theirs");
    }
    let (_, flags) = rage_resource::rsc5_header(raw).with_context(|| format!("{vpath} is not a resource"))?;
    let template = rage_resource::Resource::from_rsc5(raw)?;
    let (levels, textures) = read_levels(obj, o)?;
    let options = ImportOptions { shader: o.shader, drawable: o.drawable };
    let imported = gta4::import((&template, flags), vpath, levels, &textures, options)?;
    report(&imported)?;
    // Found before anything is written: without it the model would show no texture.
    let dictionary = if imported.outside.is_empty() {
        None
    } else {
        let drawables = match is_dictionary(vpath) {
            true => gta4::changed_drawables(&template, &imported.targets),
            false => Vec::new(),
        };
        Some(gta4::texture_dictionary(game_dir, vpath, &drawables).with_context(|| {
            format!("{vpath}: found no single texture dictionary (.wtd) for the new textures; --no-textures keeps the old ones")
        })?)
    };
    if let Some(dictionary) = dictionary {
        save_textures(game_dir, &dictionary, &imported.outside, o)?;
    }
    save_model(game_dir, vpath, obj, imported.file, o, None)
}

fn replace_collision(game_dir: &Path, vpath: &str, raw: &[u8], obj: &Path, o: &ReplaceOptions) -> Result<()> {
    if !o.lods.is_empty() || o.collision.is_some() || o.shader.is_some() {
        bail!("a collision has no detail levels, shaders or collision of its own");
    }
    let (_, flags) = rage_resource::rsc5_header(raw).with_context(|| format!("{vpath} is not a resource"))?;
    let template = rage_resource::Resource::from_rsc5(raw)?;
    let text = fs::read_to_string(obj).with_context(|| format!("reading {}", obj.display()))?;
    let meshes = openrage_app::obj::read(&text).with_context(|| format!("reading {}", obj.display()))?;
    let names = openrage_app::models::gta4_collision_material_names(game_dir);
    let done = gta4::import_collision((&template, flags), vpath, &meshes, &names, o.drawable)?;
    for (material, name) in &done.materials {
        match name {
            Some(n) => outln!("collision material {material:<20} → {n}"),
            None => outln!("collision material {material:<20} → that of the original's nearest surface"),
        }
    }
    outln!("collision: {} triangles in {} bounds, {}", done.triangles, done.bounds, human(done.file.len() as u64));
    save_model(game_dir, vpath, obj, done.file, o, None)
}

fn is_dictionary(vpath: &str) -> bool {
    vpath.to_ascii_lowercase().ends_with(".wdd")
}

fn report(imported: &gta4::Imported) -> Result<()> {
    use rage_formats::wdr_write;
    let several = imported.targets.len() > 1;
    print_imported(&imported.targets, &imported.unplaced, several);
    if !imported.fewer_levels.is_empty() {
        outln!("fewer detail levels than given (the original has no more): {}", imported.fewer_levels.join(", "));
    }
    let back = rage_resource::Resource::from_rsc5(&imported.file)?;
    for t in imported.targets.iter().filter(|t| !t.materials.is_empty()) {
        let d = wdr_write::read_at(&back, t.place)?;
        let name = t.names.first().map_or("body", String::as_str);
        let what = if several { format!("{name}: ") } else { String::new() };
        outln!(
            "{what}closest level: {} meshes, {} vertices, {} triangles",
            d.meshes.len(),
            d.vertex_count(),
            d.triangle_count()
        );
    }
    outln!("{} detail level(s) given, {}", imported.levels, human(imported.file.len() as u64));
    Ok(())
}

/// Puts the new textures into the model's dictionary: in the update folder,
/// or written next to `--out`.
fn save_textures(game_dir: &Path, dictionary: &str, textures: &[Texture], o: &ReplaceOptions) -> Result<()> {
    let edits: Vec<Edit> = textures.iter().cloned().map(Edit::Set).collect();
    let names = textures.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
    if o.mods {
        let (_, written) = openrage_app::textures::edit_textures(game_dir, None, dictionary, &edits)?;
        outln!("Textures {names} put into {dictionary} ({})", written.display());
    }
    if let Some(out) = o.out {
        let file = openrage_app::textures::edited(game_dir, None, dictionary, &edits)?.file;
        let name = dictionary.rsplit('/').next().unwrap_or(dictionary);
        let path = out.with_file_name(name);
        fs::write(&path, &file).with_context(|| format!("writing {}", path.display()))?;
        outln!("Saved {}: {dictionary} with the textures {names}, which the model needs", path.display());
    }
    Ok(())
}
