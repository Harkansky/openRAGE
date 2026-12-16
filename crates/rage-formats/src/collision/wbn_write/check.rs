//! Checking the writer against the game's files.

use std::collections::HashMap;

use rage_resource::{Resource, ResourceError};

use super::surface::{Triangle, polygons};
use super::*;
use crate::ybn_write::{LEAF_ITEMS, SUBTREE_NODES};

/// What [`check_bound`] compared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Checked {
    /// Bounds with a hierarchy in the original.
    pub bounds: usize,
    pub triangles: usize,
    /// Triangles of the original without a surface, which are not written.
    pub empty: usize,
    /// Triangles whose material came out with other flags.
    pub flags: usize,
}

impl std::ops::AddAssign for Checked {
    fn add_assign(&mut self, o: Self) {
        self.bounds += o.bounds;
        self.triangles += o.triangles;
        self.empty += o.empty;
        self.flags += o.flags;
    }
}

/// Writes one collision of the template anew with its own triangles and
/// compares what is read back: every triangle must be there once, its corners
/// in the same order and as exact as the file can store them, with the same
/// material type. The structure of the original and of the written bounds is
/// checked as well (neighbours, boxes, hierarchy).
pub fn check_bound(template: &Resource, flags: u32, which: Which) -> Result<Checked, ResourceError> {
    let before = read(template, which)?;
    let mut mesh = CollisionMesh::default();
    for t in &before.triangles {
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(t.corners);
        mesh.indices.extend([first, first + 1, first + 2]);
        mesh.materials.push(Some(t.entry as u8));
    }
    let file = replace_collision(template, flags, which, &mesh)?;
    let after = read(&Resource::from_rsc5(&file)?, which).map_err(|e| bad(format!("after writing: {e}")))?;
    let kept: Vec<&Triangle> =
        before.triangles.iter().filter(|t| normal_and_area(t.corners).is_some_and(|n| n.1 > 0.0)).collect();
    let mut checked =
        Checked { bounds: before.bounds, triangles: kept.len(), empty: before.triangles.len() - kept.len(), flags: 0 };
    if kept.len() != after.triangles.len() {
        return Err(bad(format!("{} triangles became {}", kept.len(), after.triangles.len())));
    }
    let slack = (before.step + after.step) * 0.75 + 1e-4;
    checked.flags = compare(&kept, &after.triangles, slack)?;
    Ok(checked)
}

/// Reads a written collision back and checks its structure.
pub fn check_written(res: &Resource, which: Which) -> Result<Checked, ResourceError> {
    let back = read(res, which)?;
    Ok(Checked { bounds: back.bounds, triangles: back.triangles.len(), ..Default::default() })
}

/// Finds every triangle of `a` in `b`; gives how many have other material flags.
fn compare(a: &[&Triangle], b: &[Triangle], slack: f32) -> Result<usize, ResourceError> {
    // Cells much larger than the slack: a partner is in the same cell or in one next to it.
    let size = (slack * 4.0).max(0.05);
    let cell = |p: [f32; 3]| p.map(|v| (v / size).floor() as i32);
    let mut cells: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (i, t) in b.iter().enumerate() {
        cells.entry(cell(t.corners[0])).or_default().push(i);
    }
    let mut flags = 0;
    for t in a {
        let home = cell(t.corners[0]);
        let around = (0..27).map(|n| [home[0] + n % 3 - 1, home[1] + n / 3 % 3 - 1, home[2] + n / 9 - 1]);
        let same = |i: &usize| {
            let o = &b[*i];
            o.entry as u8 == t.entry as u8
                && o.corners.iter().flatten().zip(t.corners.iter().flatten()).all(|(x, y)| (x - y).abs() <= slack)
        };
        let found = around.filter_map(|c| {
            let list = cells.get(&c)?;
            // Of several at the same place the one with the same flags.
            let exact = list.iter().position(|i| same(i) && b[*i].entry == t.entry);
            exact.or_else(|| list.iter().position(same)).map(|k| (c, k))
        });
        let Some((c, k)) = found.min_by_key(|(c, k)| b[cells[c][*k]].entry != t.entry) else {
            return Err(bad(format!("the triangle at {:?} is gone", t.corners[0])));
        };
        let partner = cells.get_mut(&c).map(|l| l.swap_remove(k)).unwrap_or_default();
        flags += usize::from(b[partner].entry != t.entry);
    }
    Ok(flags)
}

struct ReadBack {
    bounds: usize,
    triangles: Vec<Triangle>,
    /// The largest step of the vertices' grids.
    step: f32,
}

/// Reads a collision and checks its structure.
fn read(res: &Resource, which: Which) -> Result<ReadBack, ResourceError> {
    let pieces = pieces_of(res, bound_at(res, which)?)?;
    let mut out = ReadBack { bounds: pieces.len(), triangles: Vec::new(), step: 0.0 };
    for at in pieces {
        check_structure(res, at)?;
        out.triangles.extend(polygons(res, at)?);
        out.step = vec3(res, at + 0x90)?.into_iter().fold(out.step, f32::max);
    }
    Ok(out)
}

/// A node: its box, its item (first polygon or size of its subtree), polygon count.
fn node(res: &Resource, nodes: u64, i: usize) -> Result<([u16; 6], usize, usize), ResourceError> {
    let b = res.bytes(nodes + i as u64 * 16, 16)?;
    let s = |k: usize| u16::from_le_bytes([b[k], b[k + 1]]);
    Ok(([s(0), s(2), s(4), s(6), s(8), s(10)], s(12) as usize, b[14] as usize))
}

/// Checks the hierarchy of a bound as the game builds them: leaves of at most
/// four polygons that cover all of them in order, boxes around them, sizes
/// that add up, subtree headers, and neighbours that share the edge.
fn check_structure(res: &Resource, at: u64) -> Result<(), ResourceError> {
    let polys = res.u32(at + 0xCC)? as usize;
    let first = ptr(res, at + 0x8C)?;
    let corners = |p: usize| -> Result<Vec<u16>, ResourceError> {
        let b = res.bytes(first + p as u64 * 32, 32)?;
        let c = [16, 18, 20, 22].map(|o| u16::from_le_bytes([b[o], b[o + 1]]));
        Ok(if c[3] == 0 { c[..3].to_vec() } else { c.to_vec() })
    };
    for p in 0..polys {
        let c = corners(p)?;
        for k in 0..c.len() {
            let other = res.u16(first + p as u64 * 32 + 24 + k as u64 * 2)?;
            if other == NO_NEIGHBOUR {
                continue;
            }
            let edge = [c[k], c[(k + 1) % c.len()]];
            if other as usize >= polys || !edge.iter().all(|v| corners(other as usize).is_ok_and(|o| o.contains(v))) {
                return Err(bad(format!("polygon {p} has a wrong neighbour")));
            }
        }
    }

    let bvh = ptr(res, at + 0xE0)?;
    let (nodes, count) = (ptr(res, bvh)?, res.u32(bvh + 0x04)? as usize);
    let (low, step) = (vec3(res, bvh + 0x10)?, vec3(res, bvh + 0x40)?);
    let places = crate::ybn::quantized_vertices(
        res,
        (ptr(res, at + 0xB0)?, u64::from(res.u32(at + 0xC8)?)),
        vec3(res, at + 0x90)?,
        vec3(res, at + 0xA0)?,
    )?;
    let mut want = Vec::new();
    let mut next = 0;
    let mut stack = vec![(0, count)];
    while let Some((i, end)) = stack.pop() {
        if i >= end {
            return Err(bad(format!("node {i} lies outside its parent")));
        }
        let (around, item, n) = node(res, nodes, i)?;
        if n > 0 {
            if n > LEAF_ITEMS || item != next || end != i + 1 {
                return Err(bad(format!("leaf {i} is out of order")));
            }
            next += n;
            for p in item..item + n {
                for v in corners(p)? {
                    let v = places.get(v as usize).ok_or_else(|| bad("a polygon points at a missing vertex"))?;
                    let inside = (0..3).all(|k| {
                        let slack = step[k] * 2.0 + 2e-3;
                        let side = |q: u16| f32::from(q) * step[k] + low[k];
                        v[k] >= side(around[k]) - slack && v[k] <= side(around[k + 3]) + slack
                    });
                    if !inside {
                        return Err(bad(format!("polygon {p} lies outside leaf {i}")));
                    }
                }
            }
            continue;
        }
        if i + item != end || item < 3 {
            return Err(bad(format!("node {i}: wrong subtree size")));
        }
        let (_, size, leaf) = node(res, nodes, i + 1)?;
        let left = if leaf > 0 { 1 } else { size };
        if item > SUBTREE_NODES {
            let halves = [(i + 1, i + 1 + left), (i + 1 + left, end)];
            want.extend(halves.into_iter().filter(|(a, b)| b.saturating_sub(*a) <= SUBTREE_NODES));
        }
        stack.push((i + 1 + left, end));
        stack.push((i + 1, i + 1 + left));
    }
    if next != polys {
        return Err(bad(format!("the hierarchy has {next} of {polys} polygons")));
    }
    if count <= SUBTREE_NODES {
        want = vec![(0, count)];
    }
    let trees = ptr(res, bvh + 0x50)?;
    let mut got: Vec<(usize, usize)> = (0..u64::from(res.u16(bvh + 0x54)?))
        .map(|t| Ok((res.u16(trees + t * 16 + 12)? as usize, res.u16(trees + t * 16 + 14)? as usize)))
        .collect::<Result<_, ResourceError>>()?;
    // The order they are finished in is the writer's business; here only which there are.
    got.sort_unstable();
    want.sort_unstable();
    if got != want {
        return Err(bad(format!("{} subtree headers instead of {}", got.len(), want.len())));
    }
    Ok(())
}
