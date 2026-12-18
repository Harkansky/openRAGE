//! Structures and enums one file lends to another, so XML can use what the template lacks.

use super::*;

/// A structure or enum info taken from another file: the info and its entries.
pub(super) struct Borrowed {
    pub(super) info: Vec<u8>,
    pub(super) entries: Vec<u8>,
}

impl Borrowed {
    /// The name of the structure or enum, which its info starts with.
    fn name(&self) -> u32 {
        self.info.u32_at(0).unwrap_or_default()
    }
}

/// What the other files lend to the file `meta` is read from: the infos by names it lacks,
/// which are added to `meta` as well.
#[derive(Default)]
pub(super) struct Lent {
    pub(super) structs: Vec<Borrowed>,
    pub(super) enums: Vec<Borrowed>,
}

impl Lent {
    /// Sets the counts of structures and enums in `root`: those of the template and the lent ones.
    pub(super) fn set_counts(&self, root: &mut [u8], structs: usize, enums: usize) -> R<()> {
        for (at, n) in [(0x48, structs + self.structs.len()), (0x4A, enums + self.enums.len())] {
            let n = i16::try_from(n).map_err(|_| "too many structures".to_owned())?;
            root[at..at + 2].copy_from_slice(&n.to_le_bytes());
        }
        Ok(())
    }
}

/// What `others` lend to `meta` (read from `template`).
pub(super) fn borrow_schema(meta: &mut Meta, template: &Resource, others: &[Resource]) -> R<Lent> {
    let mut lent = Lent::default();
    let mut seen_structs = names_of(template, 0)?;
    let mut seen_enums = names_of(template, 1)?;
    for other in others {
        let theirs = parse(other).map_err(|e| e.to_string())?;
        lend(&mut meta.structs, &theirs.structs, &mut seen_structs, infos_of(other, 0)?, &mut lent.structs);
        lend(&mut meta.enums, &theirs.enums, &mut seen_enums, infos_of(other, 1)?, &mut lent.enums);
    }
    Ok(lent)
}

/// Takes the infos of `theirs` whose names are not `seen` yet.
fn lend<V: Clone>(
    mine: &mut HashMap<u32, V>,
    theirs: &HashMap<u32, V>,
    seen: &mut HashSet<u32>,
    raws: Vec<Borrowed>,
    out: &mut Vec<Borrowed>,
) {
    for raw in raws {
        if seen.insert(raw.name()) {
            mine.extend(theirs.get_key_value(&raw.name()).map(|(k, v)| (*k, v.clone())));
            out.push(raw);
        }
    }
}

fn names_of(res: &Resource, which: usize) -> R<HashSet<u32>> {
    Ok(infos_of(res, which)?.iter().map(Borrowed::name).collect())
}

/// The structure (0) or enum (1) infos of `res` with their entries.
fn infos_of(res: &Resource, which: usize) -> R<Vec<Borrowed>> {
    let (structs, enums, _) = list_counts(res).map_err(|e| e.to_string())?;
    let list = &info_lists(structs, enums)[which];
    if list.count == 0 {
        return Ok(Vec::new());
    }
    let text = |e: ResourceError| e.to_string();
    let from = res.u64(Resource::ROOT + list.root_at as u64).map_err(text)?;
    let infos = res.bytes(from, list.count * list.size).map_err(text)?;
    infos.chunks_exact(list.size).map(|info| read_info(res, list, info)).collect()
}

/// An info of `list` with the entries it points to.
fn read_info(res: &Resource, list: &InfoList, info: &[u8]) -> R<Borrowed> {
    let at = info.u64_at(list.entries_at).unwrap_or_default();
    let count = (list.entry_count)(info).unwrap_or_default();
    let entries = match at {
        0 => Vec::new(),
        _ => res.bytes(at, count * list.entry_size).map_err(|e| e.to_string())?.to_vec(),
    };
    Ok(Borrowed { info: info.to_vec(), entries })
}
