//! Writing every GTA IV collision with its own triangles and comparing.

use super::*;
use rage_formats::wbn_write::{self as w, Checked, Which};

check_stats! {
    CollisionRebuildStats {
        files: usize,
        collisions: usize,
        refused: usize,
        checked: Checked,
    }
}

fn check(a: &Gta4Archive, id: Gta4EntryId, p: &str, s: &mut CollisionRebuildStats) {
    let lower = a.entry(id).name.to_ascii_lowercase();
    let dictionary = lower.ends_with(".wbd");
    if !(dictionary || lower.ends_with(".wbn")) || a.entry(id).resource_type().is_none() {
        return;
    }
    s.files += 1;
    let read = || -> Result<_> {
        let raw = a.read(id)?;
        let (_, flags) = rage_resource::rsc5_header(&raw).context("not a resource")?;
        let r = rage_resource::Resource::from_rsc5(&raw)?;
        let count = if dictionary { w::entry_hashes(&r)?.len() } else { 1 };
        Ok((r, flags, count))
    };
    let (r, flags, count) = match read() {
        Ok(x) => x,
        Err(err) => return s.errors.push(format!("{p}: {err:#}")),
    };
    for i in 0..count {
        let which = if dictionary { Which::Entry(i) } else { Which::File };
        if !w::can_replace(&r, which) {
            s.refused += 1;
            continue;
        }
        match w::check_bound(&r, flags, which) {
            Ok(c) => {
                s.collisions += 1;
                s.checked += c;
            }
            Err(err) => s.errors.push(format!("{p}: {which:?}: {err}")),
        }
    }
}

/// Writes every collision of the GTA IV files `.wbn` and `.wbd` anew in
/// memory and checks that it reads back the same.
pub(crate) fn cmd_verify_gta4_collisions_rebuild(game_dir: &Path, within: &str) -> Result<()> {
    let (starts, open_errors) = gta4_starts(game_dir, within)?;
    let started = Instant::now();
    let (t, errors) = check_gta4_entries(&starts, open_errors, not_dir, check);
    print_failures(&errors, 50);
    outln!(
        "{} collision files: {} collisions ({} bounds, {} triangles) written and read back the same, {} refused \
         (objects that can move, simple shapes), {} errors ({:.1}s)",
        t.files,
        t.collisions,
        t.checked.bounds,
        t.checked.triangles,
        t.refused,
        errors.len(),
        started.elapsed().as_secs_f32()
    );
    outln!(
        "{} triangles got other material flags than the original's, {} without a surface were left out",
        t.checked.flags,
        t.checked.empty
    );
    fail_on_errors(&errors)
}
