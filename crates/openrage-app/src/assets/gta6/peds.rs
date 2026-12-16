//! Peds of GTA VI, from `metapeds.#mt`. Each names the skeleton it is built
//! on. An animal has one of its own, and the model loading puts its body
//! together from it. People share a few, and what a person looks like is
//! worked out from their kits: for them only the shared body is named, and
//! no model is given, as it would show somebody else.

use std::collections::HashMap;
use std::path::Path;

use rage_rpf::rpf9::names::hash64;
use roxmltree::Document;

use super::super::vehicles::Fields;
use super::super::{Asset, Category};
use super::{Folder, Names, Texts, bare_hash64, field, label, model_name};

const METAPEDS: &str = "packs.rpf/packs/base/data/metapeds.#mt";
const SKELETONS: &str = "packs.rpf/packs/base/models/metaped_fragments.rpf";
/// One kit per ped, with its name.
const KITS: &str = "packs.rpf/packs/base/data/character_kits_streamed.rpf";

/// The list of peds; a ped's skeleton, the label of its name for the player,
/// and what kind of ped it is.
const PEDS: &str = "hash_5A24736F";
const SKELETON: &str = "hash_93124EBD";
const LABEL: &str = "hash_72595C32";
const KIND: &str = "hash_588BE64B";
/// How the names of the skeletons start that people share.
const SHARED: &str = "ambient_";

pub(super) fn catalogue(game_dir: &Path) -> Vec<Asset> {
    let Ok(xml) = crate::metadata::load(game_dir, None, METAPEDS) else { return Vec::new() };
    let files = |path| Folder::open(game_dir, path).map(|f| f.files()).unwrap_or_default();
    let mut names = Names::new();
    for kit in files(KITS) {
        if let Some(name) = kit.name().strip_suffix(".#kit") {
            names.add(name);
        }
    }
    let mut skeletons = HashMap::new();
    for file in files(SKELETONS) {
        if let Some((stem, true)) = model_name(file.name()) {
            names.add(stem);
            skeletons.insert(hash64(stem.as_bytes()), file.path.clone());
        }
    }
    let texts = Texts::read(game_dir);
    parse(&xml.text, &names).into_iter().filter_map(|f| ped(f, &skeletons, &texts)).collect()
}

/// The peds' simple fields.
fn parse(xml: &str, names: &Names) -> Vec<Fields> {
    let Ok(doc) = Document::parse(xml) else { return Vec::new() };
    super::list(doc.root_element(), PEDS).into_iter().map(|item| names.fields(item)).collect()
}

fn ped(fields: Fields, skeletons: &HashMap<u64, String>, texts: &Texts) -> Option<Asset> {
    let name = field(&fields, "Name")?.to_owned();
    let skeleton = field(&fields, SKELETON).and_then(bare_hash64).and_then(|s| skeletons.get(&s));
    let shared =
        |path: &&String| path.rsplit('/').next().is_some_and(|file| file.to_ascii_lowercase().starts_with(SHARED));
    let body = skeleton.filter(shared);
    // Without its kits every person would show the same body: none is shown.
    // To show the shared one instead, take `skeleton` as it is.
    let model_path = skeleton.filter(|s| !shared(s)).cloned();
    let mut ids = super::super::file_rows(model_path.as_ref(), METAPEDS);
    if let Some(body) = body {
        ids.insert(0, ("body".to_owned(), body.clone()));
    }
    Some(Asset {
        category: Category::Peds,
        title: texts.of(field(&fields, LABEL)).unwrap_or_default().to_owned(),
        class: field(&fields, "RelationshipGroup").and_then(|g| label(g, "REL_")).unwrap_or_else(|| "other".to_owned()),
        info: field(&fields, KIND).and_then(|k| label(k, "")).filter(|k| k != "none").unwrap_or_default(),
        ids,
        model_path,
        meta_path: METAPEDS.to_owned(),
        fields,
        name,
        ..Asset::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rage_core::hash::joaat;

    fn peds(skeleton: &str, name: &str) -> Asset {
        let xml = format!(
            r#"<R><hash_5A24736F><Item><Name value="{name}" /><hash_93124EBD value="0x{:016X}" />
             <hash_72595C32 value="0x{:08X}" /><RelationshipGroup value="REL_WILD_ANIMAL" />
             <hash_588BE64B value="Bird" /></Item></hash_5A24736F></R>"#,
            hash64(skeleton.as_bytes()),
            joaat("toad"),
        );
        let path = |stem: &str| (hash64(stem.as_bytes()), format!("f.rpf/{stem}.#ft"));
        let skeletons = HashMap::from([path("cra_toad"), path("Ambient_MaleBody")]);
        let texts = Texts(HashMap::from([(joaat("toad"), "Toad".to_owned())]));
        ped(parse(&xml, &Names::new()).remove(0), &skeletons, &texts).unwrap()
    }

    #[test]
    fn an_animal_has_its_own_skeleton_as_model() {
        let asset = peds("cra_toad", "cra_toad");
        assert_eq!(asset.model_path.as_deref(), Some("f.rpf/cra_toad.#ft"));
        assert_eq!((asset.title.as_str(), asset.class.as_str(), asset.info.as_str()), ("Toad", "wild animal", "bird"));
        assert!(asset.ids.iter().all(|(k, _)| k != "body"));
    }

    #[test]
    fn a_person_names_the_shared_body_but_has_no_model() {
        let asset = peds("ambient_malebody", "0x00C0FFE1");
        assert_eq!(asset.name, "hash_00C0FFE1");
        assert_eq!(asset.model_path, None);
        assert_eq!(asset.ids[0], ("body".to_owned(), "f.rpf/Ambient_MaleBody.#ft".to_owned()));
    }
}
