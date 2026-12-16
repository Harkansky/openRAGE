//! XML → RSC meta (`.ymap`, `.ytyp`, some `.ymt` of GTA V): builds the file
//! from the XML [`Meta::to_xml`] writes, with the structures and enums of the
//! file it came from.
//!
//! The XML does not describe the layout, so the original is the template: its
//! structure and enum infos are written back unchanged, and only the data
//! blocks are rebuilt, the way the game's own files have them (measured):
//!
//! * a block holds items of one type (a structure, or pointers, hashes,
//!   characters, …) and at most `0x4000` bytes; what does not fit goes on in
//!   the next block of that type, and items are never split;
//! * blocks of one type follow each other; the types keep the original's order;
//! * types the original keeps in graphics memory (the grass of a `.ymap`)
//!   stay there, and each of their arrays starts a block of its own.
//!
//! Root `0x40` points to an encrypted list the game's files carry (its length
//! in front, big-endian). Nothing here can write it: it is kept while the data
//! is unchanged and left out otherwise, as CodeWalker always does.
//!
//! Before anything is written, the original is rebuilt from its own XML and
//! compared ([`Meta::content`]): a file with parts the XML does not show is
//! refused instead of losing them.

use std::collections::{HashMap, HashSet};

use rage_resource::builder::{BlockId, Builder as Pages, Segment};
use roxmltree::{Document, Node};

use super::pso::write::{attr, element_children, float, int, parse_bool, text, tokens, value};
use super::*;

type R<T> = Result<T, String>;

const ROOT_SIZE: usize = 0x70;
/// The most bytes of a block.
const MAX_BLOCK: usize = 0x4000;
/// Pointers have 12 bits for the block.
const MAX_BLOCKS: usize = 0xFFF;
const GRAPHICS: u64 = 0x6000_0000;
/// Blocks of characters and of structure pointers are named after their data type.
const CHARS: u32 = ty::SBYTE as u32;
const POINTERS: u32 = ty::STRUCTURE_POINTER as u32;

/// A pointer to fill in once the blocks have their numbers.
struct Fix {
    block: usize,
    at: usize,
    target: (usize, usize),
}

struct Data<'a> {
    meta: &'a Meta,
    blocks: Vec<Block>,
    /// The block of each type that still takes items.
    open: HashMap<u32, usize>,
    fixes: Vec<Fix>,
    /// Types whose arrays start a block of their own.
    separate: HashSet<u32>,
}

/// The items of an array: the type of its blocks, and how many of which size.
#[derive(Clone, Copy)]
struct Items {
    block_name: u32,
    size: usize,
    count: usize,
}

/// One number as its little-endian bytes; numbers the type cannot hold are errors.
fn number(kind: u8, s: &str) -> R<Vec<u8>> {
    let ranged = |bits: u32, signed: bool| -> R<i128> {
        let v = int(s)?;
        let (low, high) =
            if signed { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
        if (low..=high).contains(&v) { Ok(v) } else { Err(format!("{s} is not between {low} and {high}")) }
    };
    Ok(match kind {
        ty::BOOLEAN => vec![parse_bool(s.trim())?],
        ty::SBYTE => vec![ranged(8, true)? as u8],
        ty::UBYTE | ty::BYTE_ENUM => vec![ranged(8, false)? as u8],
        ty::SSHORT => (ranged(16, true)? as u16).to_le_bytes().to_vec(),
        ty::USHORT => (ranged(16, false)? as u16).to_le_bytes().to_vec(),
        ty::SINT => (ranged(32, true)? as u32).to_le_bytes().to_vec(),
        ty::UINT => (ranged(32, false)? as u32).to_le_bytes().to_vec(),
        ty::FLOAT => float(s)?.to_le_bytes().to_vec(),
        other => return Err(format!("unexpected data type {other:#04x}")),
    })
}

fn floats(tokens: &[String], n: usize) -> R<Vec<u8>> {
    if tokens.len() != n {
        return Err(format!("{} numbers where {n} belong", tokens.len()));
    }
    Ok(tokens.iter().map(|t| float(t)).collect::<R<Vec<f32>>>()?.iter().flat_map(|f| f.to_le_bytes()).collect())
}

/// 16-byte vectors of three or four numbers. The fourth place of a vector of
/// three has no value (`NaN`, as the game's marker for it is read) or one the file keeps there.
fn vectors(kind: u8, tokens: &[String]) -> R<Vec<u8>> {
    let mut bytes = floats(tokens, tokens.len().next_multiple_of(4))?;
    if kind == ty::FLOAT_XYZ {
        for v in bytes.as_chunks_mut::<16>().0 {
            let padding: &mut [u8] = &mut v[12..];
            if padding.f32_at(0).is_some_and(f32::is_nan) {
                padding.copy_from_slice(&NO_VALUE.to_le_bytes());
            }
        }
    }
    Ok(bytes)
}

fn hex(s: &str) -> R<Vec<u8>> {
    let digits: String = s.split_whitespace().collect();
    if !digits.len().is_multiple_of(2) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("not bytes in hex".into());
    }
    Ok((0..digits.len()).step_by(2).filter_map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok()).collect())
}

/// The bytes of one item of a number array, as the reader writes it.
fn array_item(kind: u8, s: &str) -> R<Vec<u8>> {
    match kind {
        ty::FLOAT_XYZ | ty::FLOAT_XYZW => {
            let numbers: Vec<String> =
                s.split([',', ' ']).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect();
            if numbers.len() != 4 {
                return Err(format!("{} numbers where 4 belong", numbers.len()));
            }
            vectors(kind, &numbers)
        }
        ty::HASH => Ok(names::parse_value(s.trim()).to_le_bytes().to_vec()),
        _ => number(kind, s),
    }
}

impl<'a> Data<'a> {
    fn new(meta: &'a Meta, separate: HashSet<u32>) -> Self {
        Self { meta, blocks: Vec::new(), open: HashMap::new(), fixes: Vec::new(), separate }
    }

    fn info(&self, hash: u32) -> R<&'a StructInfo> {
        self.meta.structs.get(&hash).ok_or_else(|| {
            format!(
                "the structure {} is not described in the original file, so it cannot be written",
                names::field(hash)
            )
        })
    }

    fn named(&self, name: &str) -> R<u32> {
        Some(names::parse(name)).filter(|h| self.meta.structs.contains_key(h)).ok_or_else(|| {
            format!("the structure \"{name}\" is not described in the original file, so it cannot be written")
        })
    }

    /// A new, empty block for items of type `name`.
    fn new_block(&mut self, name: u32) -> usize {
        self.blocks.push(Block { name, data: Vec::new() });
        self.open.insert(name, self.blocks.len() - 1);
        self.blocks.len() - 1
    }

    /// Room for items that follow each other: where each one is.
    fn alloc(&mut self, items: Items) -> R<Vec<(usize, usize)>> {
        let Items { block_name, size, count } = items;
        if size == 0 || size > MAX_BLOCK {
            return Err(format!("an item of {size} bytes does not fit a block"));
        }
        let mut block = match self.open.get(&block_name) {
            Some(b) if !self.separate.contains(&block_name) => *b,
            _ => self.new_block(block_name),
        };
        let mut places = Vec::with_capacity(count);
        for _ in 0..count {
            if self.blocks[block].data.len() + size > MAX_BLOCK {
                block = self.new_block(block_name);
            }
            let data = &mut self.blocks[block].data;
            places.push((block, data.len()));
            data.resize(data.len() + size, 0);
        }
        Ok(places)
    }

    fn put(&mut self, (block, at): (usize, usize), bytes: &[u8]) -> R<()> {
        let dst = self.blocks[block].data.get_mut(at..at + bytes.len()).ok_or("a field lies beyond its structure")?;
        dst.copy_from_slice(bytes);
        Ok(())
    }

    /// A structure of type `hash` at `at`, its fields from the children of `node`.
    fn structure(&mut self, at: (usize, usize), hash: u32, node: Node<'_, '_>, depth: usize) -> R<()> {
        if depth > 64 {
            return Err("structures nested too deeply".into());
        }
        let info = self.info(hash)?;
        let mut fields: HashMap<u32, Node<'_, '_>> = HashMap::new();
        for child in element_children(node) {
            let name = child.tag_name().name();
            if name == "error" {
                return Err(format!("the XML holds an error from reading the original: {}", text(child)));
            }
            if fields.insert(names::parse(name), child).is_some() {
                return Err(format!("{} has the field {name} twice", names::field(hash)));
            }
        }
        let mut infos: Vec<Entry> = Vec::new();
        for entry in &info.entries {
            if entry.name == ARRAYINFO {
                infos.push(*entry);
                continue;
            }
            if let Some(child) = fields.remove(&entry.name) {
                self.entry((at.0, at.1 + entry.offset), entry, &infos, child, depth)
                    .map_err(|e| format!("{}: {e}", names::field(entry.name)))?;
            }
            infos.clear();
        }
        match fields.values().map(|n| n.tag_name().name()).min() {
            Some(n) => Err(format!("{} has no field {n}", names::field(hash))),
            None => Ok(()),
        }
    }

    fn entry(&mut self, at: (usize, usize), e: &Entry, infos: &[Entry], node: Node<'_, '_>, depth: usize) -> R<()> {
        match e.kind {
            ty::ARRAY => self.array(at, infos, node, depth),
            ty::ARRAY_OF_BYTES => {
                let bytes = inline_bytes(split_infos(infos).0.kind, e.key as usize, node)?;
                self.put(at, &bytes)
            }
            ty::ARRAY_OF_CHARS => {
                let s = text(node);
                if s.len() > e.key as usize {
                    return Err(format!("\"{s}\" is longer than the {} bytes the field holds", e.key));
                }
                self.put(at, s.as_bytes())
            }
            ty::CHAR_POINTER => self.string(at, &text(node)),
            ty::DATA_BLOCK_POINTER => self.data_block(at, node),
            ty::STRUCTURE => self.structure(at, e.key, node, depth + 1),
            ty::STRUCTURE_POINTER => self.pointed_structure(at, node, depth),
            ty::HASH => self.put(at, &names::parse_value(text(node).trim()).to_le_bytes()),
            ty::INT_ENUM | ty::INT_FLAGS1 | ty::INT_FLAGS2 => {
                let v = self.enum_value(e, &text(node))?;
                self.put(at, &v.to_le_bytes())
            }
            ty::SHORT_FLAGS => {
                let v = self.enum_value(e, &text(node))?;
                let v = u16::try_from(v).map_err(|_| format!("{v} does not fit the field"))?;
                self.put(at, &v.to_le_bytes())
            }
            kind => match vector_len(kind) {
                Some(n) if matches!(kind, ty::FLOAT_XYZ | ty::FLOAT_XYZW) => {
                    let v = ["x", "y", "z", "w"][..n].iter().map(|a| float(attr(node, a)?)).collect::<R<Vec<f32>>>()?;
                    let mut bytes: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
                    if kind == ty::FLOAT_XYZ {
                        let padding = match node.attribute("w") {
                            Some(w) => float(w)?.to_bits(),
                            None => NO_VALUE,
                        };
                        bytes.extend(padding.to_le_bytes());
                    }
                    self.put(at, &bytes)
                }
                _ => self.put(at, &number(kind, value(node)?)?),
            },
        }
    }

    /// The value behind the names the reader writes for an enum or flags.
    fn enum_value(&self, e: &Entry, s: &str) -> R<u32> {
        let s = s.trim();
        let values = self.meta.enums.get(&e.key).map(Vec::as_slice).unwrap_or_default();
        let named = |name: &str| values.iter().find(|(n, _)| *n == names::parse(name)).map(|(_, v)| *v);
        let plain = |s: &str| -> R<u32> {
            let v = int(s).map_err(|_| format!("\"{s}\" is not a value of {}", names::field(e.key)))?;
            i32::try_from(v).map(|v| v as u32).or_else(|_| u32::try_from(v)).map_err(|_| format!("{s} is too large"))
        };
        if s.is_empty() && e.kind != ty::INT_ENUM {
            return Ok(0);
        }
        // Flags are the names of their bits; without names, the number.
        if e.kind == ty::INT_ENUM || values.is_empty() {
            return named(s).map_or_else(|| plain(s), |v| Ok(v as u32));
        }
        s.split(',').map(str::trim).filter(|t| !t.is_empty()).try_fold(0, |all, t| match named(t) {
            Some(bit) if (0..32).contains(&bit) => Ok(all | 1 << bit),
            _ => Err(format!("\"{t}\" is not a flag of {}", names::field(e.key))),
        })
    }

    fn string(&mut self, at: (usize, usize), s: &str) -> R<()> {
        if s.is_empty() {
            return Ok(());
        }
        let len = u16::try_from(s.len()).map_err(|_| "the string is too long".to_owned())?;
        let place = self.alloc(Items { block_name: CHARS, size: s.len() + 1, count: 1 })?[0];
        self.put(place, s.as_bytes())?;
        self.fixes.push(Fix { block: at.0, at: at.1, target: place });
        self.put((at.0, at.1 + 8), &len.to_le_bytes())?;
        self.put((at.0, at.1 + 10), &(len + 1).to_le_bytes())
    }

    /// A pointer to a block of its own, given in hex.
    fn data_block(&mut self, at: (usize, usize), node: Node<'_, '_>) -> R<()> {
        let data = hex(&text(node))?;
        if data.is_empty() {
            return Ok(());
        }
        self.blocks.push(Block { name: u32::from(ty::UBYTE), data });
        self.fixes.push(Fix { block: at.0, at: at.1, target: (self.blocks.len() - 1, 0) });
        Ok(())
    }

    /// A structure in a place of its own, with the pointer to it at `at`; no `type`: no structure.
    fn pointed_structure(&mut self, at: (usize, usize), node: Node<'_, '_>, depth: usize) -> R<()> {
        let Some(type_name) = node.attribute("type") else {
            return match element_children(node).next() {
                Some(_) => Err("its type attribute is missing".into()),
                None => Ok(()),
            };
        };
        let hash = self.named(type_name)?;
        let place = self.alloc(Items { block_name: hash, size: self.info(hash)?.size, count: 1 })?[0];
        self.fixes.push(Fix { block: at.0, at: at.1, target: place });
        self.structure(place, hash, node, depth + 1)
    }

    /// An array: its items in blocks of their type, and pointer, count and capacity at `at`.
    fn array(&mut self, at: (usize, usize), infos: &[Entry], node: Node<'_, '_>, depth: usize) -> R<()> {
        let (item, inner) = split_infos(infos);
        let kind = u32::from(item.kind);
        let children: Vec<_> = element_children(node).collect();
        let place = |data: &mut Self, block_name: u32, size: usize, count: usize| {
            data.array_places(at, Items { block_name, size, count })
        };
        match item.kind {
            ty::STRUCTURE => {
                let places = if children.is_empty() {
                    Vec::new()
                } else {
                    place(self, item.key, self.info(item.key)?.size, children.len())?
                };
                for (p, child) in places.into_iter().zip(children) {
                    self.structure(p, item.key, child, depth + 1)?;
                }
            }
            ty::STRUCTURE_POINTER => {
                for (p, child) in place(self, POINTERS, 8, children.len())?.into_iter().zip(children) {
                    self.pointed_structure(p, child, depth)?;
                }
            }
            ty::ARRAY => {
                for (p, child) in place(self, kind, 16, children.len())?.into_iter().zip(children) {
                    self.array(p, inner, child, depth + 1)?;
                }
            }
            ty::INT_ENUM | ty::INT_FLAGS1 | ty::INT_FLAGS2 => {
                for (p, child) in place(self, kind, 4, children.len())?.into_iter().zip(children) {
                    let v = self.enum_value(&item, &text(child))?;
                    self.put(p, &v.to_le_bytes())?;
                }
            }
            _ => {
                let layout =
                    array_items(item.kind).ok_or_else(|| format!("unexpected item type {:#04x}", item.kind))?;
                let items =
                    if layout.columns.is_some() { tokens(node) } else { children.into_iter().map(text).collect() };
                for (p, s) in place(self, kind, layout.size, items.len())?.into_iter().zip(items) {
                    self.put(p, &array_item(item.kind, &s)?)?;
                }
            }
        }
        Ok(())
    }

    fn array_places(&mut self, at: (usize, usize), items: Items) -> R<Vec<(usize, usize)>> {
        if items.count == 0 {
            return Ok(Vec::new());
        }
        let count = u16::try_from(items.count)
            .map_err(|_| format!("{} items are more than the {} an array holds", items.count, u16::MAX))?;
        let places = self.alloc(items)?;
        self.fixes.push(Fix { block: at.0, at: at.1, target: places[0] });
        self.put((at.0, at.1 + 8), &count.to_le_bytes())?;
        self.put((at.0, at.1 + 10), &count.to_le_bytes())?;
        Ok(places)
    }

    /// Puts the blocks in order and writes the pointers between them; `root` becomes the root block.
    fn finish(mut self, root: usize, name: String) -> R<Meta> {
        let rank = |name: u32| self.meta.blocks.iter().position(|b| b.name == name).unwrap_or(usize::MAX);
        let first = |name: u32| self.blocks.iter().position(|b| b.name == name);
        let mut order: Vec<usize> = (0..self.blocks.len()).collect();
        // Blocks of one type stay together: long arrays go on in the next block.
        order.sort_by_key(|&i| (rank(self.blocks[i].name), first(self.blocks[i].name), i));
        if order.len() > MAX_BLOCKS {
            return Err(format!("{} blocks are more than the {MAX_BLOCKS} a file holds", order.len()));
        }
        let mut id = vec![0usize; order.len()];
        for (n, &i) in order.iter().enumerate() {
            id[i] = n + 1;
        }
        for f in std::mem::take(&mut self.fixes) {
            let pointer = id[f.target.0] as u64 | (f.target.1 as u64) << self.meta.offset_shift;
            self.put((f.block, f.at), &pointer.to_le_bytes())?;
        }
        let mut blocks: Vec<Option<Block>> = self.blocks.into_iter().map(Some).collect();
        Ok(Meta {
            name,
            root_block: id[root],
            structs: self.meta.structs.clone(),
            enums: self.meta.enums.clone(),
            blocks: order.iter().filter_map(|&i| blocks[i].take()).collect(),
            offset_shift: self.meta.offset_shift,
            gta6: false,
        })
    }
}

/// The bytes of an array kept in the structure, `len` items as [`inline_array`] writes them.
fn inline_bytes(kind: u8, len: usize, node: Node<'_, '_>) -> R<Vec<u8>> {
    let items = tokens(node);
    let wrong = |n: usize| format!("{n} items where the structure holds {len}");
    if matches!(kind, ty::FLOAT_XYZ | ty::FLOAT_XYZW) {
        return if items.len() == len * 4 { vectors(kind, &items) } else { Err(wrong(items.len() / 4)) };
    }
    if matches!(kind, ty::SBYTE | ty::UBYTE | ty::SSHORT | ty::USHORT | ty::SINT | ty::UINT | ty::FLOAT) {
        if items.len() != len {
            return Err(wrong(items.len()));
        }
        return Ok(items.iter().map(|t| number(kind, t)).collect::<R<Vec<_>>>()?.concat());
    }
    let bytes = hex(&text(node))?;
    if bytes.len() == len { Ok(bytes) } else { Err(wrong(bytes.len())) }
}

/// What a structure refers to.
enum Target {
    Bytes { ptr: u64, count: usize, size: usize },
    Structs { ptr: u64, count: usize, info: u32 },
    Pointers { ptr: u64, count: usize },
    Arrays { ptr: u64, count: usize, infos: Vec<Entry> },
    Block { ptr: u64 },
}

impl Meta {
    /// Everything the file holds, from the root on, without where it is
    /// stored: the bytes of each structure with its pointers cleared, then
    /// what they point to. Two files with the same content differ at most in
    /// the order and division of their blocks.
    pub fn content(&self) -> Result<Vec<u8>, MetaError> {
        let root = self.block(self.root_block).ok_or_else(|| MetaError::Invalid("no root block".into()))?;
        let mut out = root.name.to_le_bytes().to_vec();
        self.struct_content(&mut out, root.name, &root.data, 0).map_err(MetaError::Invalid)?;
        Ok(out)
    }

    /// Whether both files have the same data blocks, byte for byte.
    pub fn same_blocks(&self, other: &Meta) -> bool {
        self.root_block == other.root_block
            && self.blocks.len() == other.blocks.len()
            && self.blocks.iter().zip(&other.blocks).all(|(a, b)| a.name == b.name && a.data == b.data)
    }

    fn struct_content(&self, out: &mut Vec<u8>, name: u32, data: &[u8], depth: usize) -> R<()> {
        let info = self.structs.get(&name).ok_or_else(|| format!("structure {} not found", names::field(name)))?;
        let mut bytes = data.get(..info.size).ok_or("structure beyond its block")?.to_vec();
        let mut targets = Vec::new();
        self.targets(info, &mut bytes, 0, &mut targets, depth)?;
        out.extend_from_slice(&bytes);
        targets.into_iter().try_for_each(|t| self.target_content(out, t, depth + 1))
    }

    /// Clears the pointers of the structure at `base` of `bytes` and lists what they point to.
    fn targets(&self, info: &StructInfo, bytes: &mut [u8], base: usize, out: &mut Vec<Target>, depth: usize) -> R<()> {
        if depth > 64 {
            return Err("structures nested too deeply".into());
        }
        let mut infos: Vec<Entry> = Vec::new();
        for e in &info.entries {
            if e.name == ARRAYINFO {
                infos.push(*e);
                continue;
            }
            let at = base + e.offset;
            match e.kind {
                ty::STRUCTURE => {
                    let inner = self.structs.get(&e.key).ok_or("structure not found")?;
                    self.targets(inner, bytes, at, out, depth + 1)?;
                }
                ty::ARRAY => out.extend(self.array_target(take_pointer(bytes, at)?, u16_at(bytes, at + 8)?, &infos)?),
                ty::STRUCTURE_POINTER => {
                    out.push(Target::Pointers { ptr: take_pointer(bytes, at)?, count: 0 });
                }
                ty::CHAR_POINTER => {
                    let size = usize::from(u16_at(bytes, at + 8)?);
                    out.push(Target::Bytes { ptr: take_pointer(bytes, at)?, count: usize::from(size > 0), size });
                }
                ty::DATA_BLOCK_POINTER => out.push(Target::Block { ptr: take_pointer(bytes, at)? }),
                // The marker for "no value" and zero say the same.
                ty::FLOAT_XYZ if vector_padding(bytes, at).is_none() => {
                    bytes.get_mut(at + 12..at + 16).ok_or("vector beyond its structure")?.fill(0);
                }
                _ => {}
            }
            infos.clear();
        }
        Ok(())
    }

    fn array_target(&self, ptr: u64, count: u16, infos: &[Entry]) -> R<Option<Target>> {
        let (item, inner) = split_infos(infos);
        let count = usize::from(count);
        if count == 0 {
            return Ok(None);
        }
        Ok(Some(match item.kind {
            ty::STRUCTURE => Target::Structs { ptr, count, info: item.key },
            ty::STRUCTURE_POINTER => Target::Pointers { ptr, count },
            ty::ARRAY => Target::Arrays { ptr, count, infos: inner.to_vec() },
            ty::INT_ENUM | ty::INT_FLAGS1 | ty::INT_FLAGS2 => Target::Bytes { ptr, count, size: 4 },
            kind => {
                let items = array_items(kind).ok_or_else(|| format!("unexpected array item type {kind:#04x}"))?;
                Target::Bytes { ptr, count, size: items.size }
            }
        }))
    }

    fn target_content(&self, out: &mut Vec<u8>, target: Target, depth: usize) -> R<()> {
        match target {
            Target::Bytes { ptr, count, size } => out.extend(self.array(ptr, count, size)?),
            Target::Structs { ptr, count, info } => {
                let size = self.structs.get(&info).ok_or("array item structure not found")?.size;
                for item in self.array(ptr, count, size)?.chunks_exact(size.max(1)) {
                    self.struct_content(out, info, item, depth)?;
                }
            }
            // No count: the pointer itself, not an array of them.
            Target::Pointers { ptr, count: 0 } => self.pointed_content(out, ptr, depth)?,
            Target::Pointers { ptr, count } => {
                for p in self.array(ptr, count, 8)?.as_chunks::<8>().0 {
                    self.pointed_content(out, u64::from_le_bytes(*p), depth)?;
                }
            }
            Target::Arrays { ptr, count, infos } => {
                let mut items = self.array(ptr, count, 16)?;
                for item in items.as_chunks_mut::<16>().0 {
                    let count = u16_at(item, 8)?;
                    let target = self.array_target(take_pointer(item, 0)?, count, &infos)?;
                    out.extend_from_slice(item);
                    target.map_or(Ok(()), |t| self.target_content(out, t, depth + 1))?;
                }
            }
            Target::Block { ptr } => {
                if let Some(b) = self.block(self.unpack(ptr).0) {
                    out.extend_from_slice(&b.data);
                }
            }
        }
        Ok(())
    }

    /// The structure a pointer leads to, its type in front.
    fn pointed_content(&self, out: &mut Vec<u8>, ptr: u64, depth: usize) -> R<()> {
        let (id, off) = self.unpack(ptr);
        let Some(block) = self.block(id).filter(|_| ptr != 0) else {
            out.extend_from_slice(&[0; 4]);
            return Ok(());
        };
        out.extend_from_slice(&block.name.to_le_bytes());
        self.struct_content(out, block.name, block.data.get(off..).ok_or("pointer beyond its block")?, depth)
    }

    /// The data of the XML as a meta file with this one's structures.
    fn rebuilt(&self, xml: &str, separate: &HashSet<u32>) -> R<Meta> {
        let options = roxmltree::ParsingOptions { nodes_limit: u32::MAX, ..Default::default() };
        let doc = Document::parse_with_options(xml, options).map_err(|e| e.to_string())?;
        let root = doc.root_element();
        let hash = self.block(self.root_block).ok_or("no root block")?.name;
        let (name, expected) = (root.tag_name().name(), names::field(hash));
        if names::parse(name) != hash {
            return Err(format!("the XML holds a {name}, the original file a {expected}"));
        }
        let mut data = Data::new(self, separate.clone());
        let place = data.alloc(Items { block_name: hash, size: self.info_size(hash)?, count: 1 })?[0];
        data.structure(place, hash, root, 0)?;
        data.finish(place.0, root.attribute("name").unwrap_or_default().to_owned())
    }

    fn info_size(&self, hash: u32) -> R<usize> {
        self.structs.get(&hash).map(|s| s.size).ok_or_else(|| format!("structure {} not found", names::field(hash)))
    }
}

/// The pointer at `at`, which is set to zero.
fn take_pointer(bytes: &mut [u8], at: usize) -> R<u64> {
    let ptr = u64_at(bytes, at)?;
    bytes[at..at + 8].fill(0);
    Ok(ptr)
}

/// Where two contents differ, for messages.
fn first_difference(a: &[u8], b: &[u8]) -> Option<String> {
    let at = a.iter().zip(b).position(|(x, y)| x != y);
    match at {
        Some(at) => Some(format!("byte {at:#x} is {:#04x}, written back it would be {:#04x}", a[at], b[at])),
        None if a.len() != b.len() => Some(format!("{} bytes, written back {}", a.len(), b.len())),
        None => None,
    }
}

/// Writes the meta file `template` anew with the data of `xml`, which is the
/// file's XML ([`to_xml`]) with changes. Returns a standalone RSC7 file.
///
/// Fields the XML leaves out become zero. Refused are files of other games,
/// XML that does not fit the file's structures, and files that hold something
/// their XML does not show.
pub fn from_xml(template: &Resource, xml: &str) -> Result<Vec<u8>, MetaError> {
    if template.version != VERSION {
        return Err(MetaError::Invalid("only GTA V's meta files can be written".into()));
    }
    let meta = parse(template)?;
    let content = meta.content()?;
    let segments = block_segments(template, &meta)?;
    let separate: HashSet<u32> = segments.iter().filter(|(_, s)| **s == Segment::Graphics).map(|(n, _)| *n).collect();

    let (own, problems) = meta.to_xml_with_limit(usize::MAX);
    if let Some(p) = problems.first() {
        return Err(MetaError::Invalid(format!("parts of the original cannot be read ({p}), so it cannot be written")));
    }
    let lost = |e: String| {
        MetaError::Invalid(format!("the original holds data its XML does not show, so it cannot be written: {e}"))
    };
    let same = meta.rebuilt(&own, &separate).map_err(lost)?;
    if let Some(d) = first_difference(&content, &same.content()?) {
        return Err(lost(d));
    }
    let new = meta.rebuilt(xml, &separate).map_err(MetaError::Invalid)?;
    let unchanged = new.name == meta.name && new.content()? == content;
    assemble(template, &new, &segments, unchanged)
}

/// The memory each type of block is in.
fn block_segments(res: &Resource, meta: &Meta) -> Result<HashMap<u32, Segment>, MetaError> {
    let infos = res.u64(Resource::ROOT + 0x30)?;
    let mut out = HashMap::new();
    for (i, b) in meta.blocks.iter().enumerate() {
        let graphics = res.u64(infos + i as u64 * BLOCK_INFO_SIZE + 8)? >= GRAPHICS;
        out.entry(b.name).or_insert(if graphics { Segment::Graphics } else { Segment::System });
    }
    Ok(out)
}

/// Copies a list of infos and the entries each of them points to.
struct InfoList {
    /// Where the root points to the list.
    root_at: usize,
    size: u64,
    entries_at: u64,
    entry_size: u64,
}

impl InfoList {
    fn copy(&self, b: &mut Pages, root: BlockId, res: &Resource, count: usize) -> Result<(), MetaError> {
        if count == 0 {
            return Ok(());
        }
        let at = res.u64(Resource::ROOT + self.root_at as u64)?;
        let list = b.add(Segment::System, res.bytes(at, count * self.size as usize)?.to_vec());
        b.pointer(root, self.root_at, list, 0);
        for i in 0..count as u64 {
            let info = at + i * self.size;
            // Structure infos count their entries in 16 bits, enums in 32.
            let entries = if self.entry_size == ENTRY_SIZE {
                u64::from(res.u16(info + 0x1E)?)
            } else {
                u64::from(res.u32(info + 0x10)?)
            };
            if entries > 0 {
                let data = res.bytes(res.u64(info + self.entries_at)?, (entries * self.entry_size) as usize)?.to_vec();
                let block = b.add(Segment::System, data);
                b.pointer(list, (i * self.size + self.entries_at) as usize, block, 0);
            }
        }
        Ok(())
    }
}

/// The finished file: the original's root, infos and enums with the new blocks.
fn assemble(
    res: &Resource,
    meta: &Meta,
    segments: &HashMap<u32, Segment>,
    unchanged: bool,
) -> Result<Vec<u8>, MetaError> {
    const R: u64 = Resource::ROOT;
    let (structs, enums, _) = list_counts(res)?;
    let mut head = res.bytes(R, ROOT_SIZE)?.to_vec();
    head[0x1C..0x20].copy_from_slice(&(meta.root_block as u32).to_le_bytes());
    for pointer in [0x08, 0x20, 0x28, 0x30, 0x38, 0x40] {
        head[pointer..pointer + 8].fill(0);
    }
    head[0x4C..0x4E].copy_from_slice(&(meta.blocks.len() as u16).to_le_bytes());

    let mut b = Pages::new();
    let root = b.add(Segment::System, head);
    b.add_pages_info(root, 0x08);
    InfoList { root_at: 0x20, size: STRUCT_INFO_SIZE, entries_at: 0x10, entry_size: ENTRY_SIZE }
        .copy(&mut b, root, res, structs)?;
    InfoList { root_at: 0x28, size: ENUM_INFO_SIZE, entries_at: 0x08, entry_size: 8 }.copy(&mut b, root, res, enums)?;

    let mut infos = Vec::with_capacity(meta.blocks.len() * BLOCK_INFO_SIZE as usize);
    for block in &meta.blocks {
        infos.extend_from_slice(&block.name.to_le_bytes());
        infos.extend_from_slice(&(block.data.len() as u32).to_le_bytes());
        infos.extend_from_slice(&[0; 8]);
    }
    let infos = b.add(Segment::System, infos);
    b.pointer(root, 0x30, infos, 0);
    for (i, block) in meta.blocks.iter().enumerate() {
        let segment = segments.get(&block.name).copied().unwrap_or(Segment::System);
        let data = b.add(segment, block.data.clone());
        b.pointer(infos, i * BLOCK_INFO_SIZE as usize + 8, data, 0);
    }
    if !meta.name.is_empty() {
        let mut name = meta.name.clone().into_bytes();
        name.push(0);
        let name = b.add(Segment::System, name);
        b.pointer(root, 0x38, name, 0);
    }
    if let Some(list) = encrypted_list(res).filter(|_| unchanged) {
        let list = b.add(Segment::System, list);
        b.pointer(root, 0x40, list, 0);
    }
    Ok(b.build(res.version)?)
}

/// The encrypted list at root `0x40`: its length (big-endian), then the bytes.
fn encrypted_list(res: &Resource) -> Option<Vec<u8>> {
    let at = res.u64(Resource::ROOT + 0x40).ok().filter(|p| *p != 0)?;
    let len = u32::from_be_bytes(res.bytes(at, 4).ok()?.try_into().ok()?) as usize;
    res.bytes(at, len.checked_add(4)?).ok().map(<[u8]>::to_vec)
}

#[cfg(test)]
mod write_tests;
