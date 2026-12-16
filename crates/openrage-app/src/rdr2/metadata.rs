//! Writing edited XML back into Red Dead Redemption 2's metadata files.
//!
//! Only `PSO` files (most `.ymt` and `.ymf`) so far: their schema is taken
//! from the file itself. Maps, map types and other resource metadata are
//! read-only.

use std::path::Path;

use anyhow::{Context, Result, bail};
use rage_formats::pso;
use rage_rpf::vfs::Node;

use crate::install::{Applied, Op, apply_at};

/// Longest XML taken (the game's largest files are far below).
const MAX_XML: usize = 1 << 30;

/// Writes `xml`, an edited copy of what [`crate::metadata::load`] gives for
/// the file at `vpath`, back into that file in `lml/replace`.
pub fn set_xml(game_dir: &Path, vpath: &str, xml: &str) -> Result<Applied> {
    let (node, _) = rage_mods::resolve(game_dir, vpath, None)?;
    let original = match node {
        Node::Rpf8File(rpf, i) => {
            let entry = rpf.entries().and_then(|e| e.get(i)).with_context(|| format!("{vpath} not found"))?;
            if entry.is_resource {
                bail!(resource_metadata(vpath));
            }
            rpf.read(entry)?
        }
        Node::PlainFile(path) => std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?,
        _ => bail!("{vpath} is not a file"),
    };
    let file = from_xml(&original, xml).with_context(|| vpath.to_owned())?;
    let name = vpath.rsplit('/').next().unwrap_or(vpath);
    apply_at(game_dir, None, vpath, Op::Set(file), &format!("Changed the metadata of {name}"))
}

fn resource_metadata(vpath: &str) -> String {
    format!(
        "{vpath} is resource metadata (maps, map types and the like), which cannot be written yet; only PSO files can"
    )
}

/// The file `original` with the content `xml` says instead of its own.
/// Reading the result gives that content again, or it is an error.
pub fn from_xml(original: &[u8], xml: &str) -> Result<Vec<u8>> {
    if rage_rpf::rpf8::parse_resource_file(original).is_some() {
        bail!(resource_metadata("The file"));
    }
    if !pso::is_pso(original) {
        bail!("only PSO metadata can be written from XML");
    }
    let old = pso::parse_rdr2(original)?;
    if let Some(problem) = old.to_xml_with_limit(MAX_XML).1.first() {
        bail!("parts of the file cannot be read ({problem}), so it cannot be written back safely");
    }
    let file = old.from_xml(xml).context("the XML does not fit the file")?;
    // Hashes and numbers may be spelled in several ways; a second pass
    // through the writer must not change the file any more.
    let written = pso::parse_rdr2(&file)?;
    let (again, problems) = written.to_xml_with_limit(MAX_XML);
    if let Some(problem) = problems.first() {
        bail!("the written file does not read back ({problem})");
    }
    if written.from_xml(&again)? != file {
        bail!("the written file does not read back as written");
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use rage_core::hash::joaat;

    use super::*;

    /// A PSO file as RDR2 has them: a structure with a number `radius`.
    fn file(radius: f32) -> Vec<u8> {
        let be = |values: &[u32]| values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
        let word = |text: &[u8; 4]| u32::from_be_bytes(*text);
        let root = joaat("CSomething");
        let data = be(&[word(b"PSIN"), 32, word(b"pppp"), word(b"pppp"), radius.to_bits(), 0, 0, 0]);
        // The root is block 1; one block.
        let map = be(&[word(b"PMAP"), 40, 1, 0, 0x0001_7070, word(b"pppp"), root, 16, 0, 16]);
        // One structure with one entry: a float (kind 7) at offset 0.
        let schema = be(&[word(b"PSCH"), 44, 1, root, 20, 1, 16, 0, joaat("radius"), 0x0700_0000, 0]);
        [data, map, schema].concat()
    }

    fn xml(file: &[u8]) -> String {
        rage_formats::names::register(["CSomething", "radius"]);
        let (text, errors) = pso::parse_rdr2(file).unwrap().to_xml();
        assert!(errors.is_empty(), "{errors:?}");
        text
    }

    #[test]
    fn an_edited_copy_of_the_xml_is_written_into_the_file() {
        let old = file(1.5);
        let text = xml(&old);
        assert!(text.contains("<radius value=\"1.5\" />"), "{text}");
        assert_eq!(from_xml(&old, &text).unwrap(), old);
        let edited = text.replace("1.5", "-7.25");
        let new = from_xml(&old, &edited).unwrap();
        assert_eq!(new, file(-7.25));
        assert_eq!(xml(&new), edited);
    }

    #[test]
    fn xml_that_does_not_fit_is_refused() {
        let old = file(1.5);
        let wrong = xml(&old).replace("radius", "Speed");
        assert!(format!("{:#}", from_xml(&old, &wrong).unwrap_err()).contains("no field Speed"));
        assert!(from_xml(&old, "no xml").is_err());
    }

    #[test]
    fn other_kinds_of_metadata_are_refused_by_name() {
        assert_eq!(from_xml(b"<a/>", "<a/>").unwrap_err().to_string(), "only PSO metadata can be written from XML");
        let resource = [rage_rpf::rpf8::RSC8_MAGIC, 0x1F02, 0, 2].map(u32::to_le_bytes).concat();
        let err = from_xml(&resource, "<a/>").unwrap_err().to_string();
        assert!(err.contains("resource metadata"), "{err}");
    }
}
