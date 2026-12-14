//! OpenIV's audio containers in openFormats (`.oac`): a text file that
//! describes the sounds of an `.awc`, next to a folder with one `.wav` per
//! sound (and, for speech, a `.yclip` with its facial animation).
//!
//! ```text
//! Version 1 11
//! {
//!     IsStream False
//!     DescriptorsInOrder False
//!     Entries
//!     {
//!         WaveTrack 0x005164F6
//!         {
//!             Compression PCM
//!             Headroom 69
//!             LoopPoint -1
//!             LoopBegin 0
//!             LoopEnd 0
//!             PlayBegin 0
//!             PlayEnd 0
//!             Wave boar_near\0x005164F6.wav
//!             AnimClip null
//!             Events null
//!         }
//!     }
//! }
//! ```
//!
//! A track is named by its id (`0x…`) or by its name, whose hash is the id.
//! Paths are relative to the `.oac`, with backslashes; `null` means none.

use rage_core::hash::joaat;

use crate::awc::{Codec, Playback};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum OacError {
    #[error("not an openFormats audio container (no \"Version\" line)")]
    NotOac,
    #[error("line {line}: {message}")]
    Syntax { line: usize, message: String },
    #[error("streamed audio (IsStream True) cannot be imported yet")]
    Stream,
}

/// One sound of an `.oac`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveTrack {
    /// As written after `WaveTrack`: `0x…` or a name.
    pub name: String,
    /// The stream id (29 bits).
    pub id: u32,
    pub codec: Codec,
    pub playback: Playback,
    /// The `.wav`, relative to the `.oac` (forward slashes).
    pub wave: Option<String>,
    /// The `.yclip` with the facial animation, relative to the `.oac`.
    pub anim_clip: Option<String>,
    /// Fields with a value other than `null` that are not read (`Events`, …), with their line.
    pub ignored: Vec<(String, usize)>,
    /// The line of `WaveTrack`.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oac {
    pub version: String,
    /// The sounds are stored in the order given (else by id).
    pub in_order: bool,
    pub tracks: Vec<WaveTrack>,
}

/// A line of the file: its key, the rest, and whether a block follows.
#[derive(Debug)]
struct Node {
    key: String,
    value: String,
    line: usize,
    children: Vec<Node>,
}

fn syntax(line: usize, message: impl Into<String>) -> OacError {
    OacError::Syntax { line, message: message.into() }
}

/// The lines as a tree: a `{` line opens the block of the line before it.
fn parse_tree(text: &str) -> Result<Vec<Node>, OacError> {
    let mut stack: Vec<Vec<Node>> = vec![Vec::new()];
    let mut last_line = 0;
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        last_line = line;
        let t = raw.trim();
        match t {
            "" => {}
            "{" => {
                if stack.last().is_none_or(Vec::is_empty) {
                    return Err(syntax(line, "a block without a name"));
                }
                stack.push(Vec::new());
            }
            "}" => {
                let children = stack.pop().filter(|_| !stack.is_empty()).ok_or_else(|| syntax(line, "too many }"))?;
                let parent = stack.last_mut().and_then(|s| s.last_mut()).ok_or_else(|| syntax(line, "too many }"))?;
                parent.children = children;
            }
            _ => {
                let (key, value) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
                let node = Node { key: key.to_owned(), value: value.trim().to_owned(), line, children: Vec::new() };
                stack.last_mut().expect("never empty").push(node);
            }
        }
        if stack.len() > 16 {
            return Err(syntax(line, "blocks nested too deep"));
        }
    }
    if stack.len() != 1 {
        return Err(syntax(last_line, "a block is not closed"));
    }
    Ok(stack.pop().expect("one level"))
}

fn child<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    node.children.iter().find(|c| c.key.eq_ignore_ascii_case(key))
}

fn number<T: std::str::FromStr>(node: &Node, key: &str, default: T) -> Result<T, OacError> {
    match child(node, key) {
        None => Ok(default),
        Some(c) => c.value.parse().map_err(|_| syntax(c.line, format!("{key}: \"{}\" is not a number", c.value))),
    }
}

fn flag(node: &Node, key: &str) -> Result<bool, OacError> {
    match child(node, key) {
        None => Ok(false),
        Some(c) if c.value.eq_ignore_ascii_case("true") => Ok(true),
        Some(c) if c.value.eq_ignore_ascii_case("false") => Ok(false),
        Some(c) => Err(syntax(c.line, format!("{key}: \"{}\" is neither True nor False", c.value))),
    }
}

/// A path field: `None` for `null` or no field; backslashes become slashes.
fn path(node: &Node, key: &str) -> Option<String> {
    child(node, key)
        .map(|c| c.value.as_str())
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("null"))
        .map(|v| v.replace('\\', "/"))
}

/// The id a track name stands for: `0x…` as written, any other name hashed.
pub fn track_id(name: &str) -> Option<u32> {
    let id = match name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => joaat(name),
    };
    Some(id & 0x1FFF_FFFF)
}

fn codec(node: &Node) -> Result<Codec, OacError> {
    let Some(c) = child(node, "Compression") else { return Ok(Codec::Pcm16) };
    match c.value.to_ascii_uppercase().as_str() {
        "PCM" => Ok(Codec::Pcm16),
        "ADPCM" => Ok(Codec::Adpcm),
        other => Err(syntax(c.line, format!("compression {other} cannot be written (only PCM and ADPCM)"))),
    }
}

/// Fields this reader knows; any other with a value is reported as ignored.
const KNOWN: [&str; 10] = [
    "Compression",
    "Headroom",
    "LoopPoint",
    "LoopBegin",
    "LoopEnd",
    "PlayBegin",
    "PlayEnd",
    "Wave",
    "AnimClip",
    "SampleRate",
];

fn wave_track(node: &Node) -> Result<WaveTrack, OacError> {
    let id = track_id(&node.value).ok_or_else(|| syntax(node.line, format!("\"{}\" is not a track id", node.value)))?;
    let playback = Playback {
        headroom: number(node, "Headroom", 0)?,
        loop_point: number(node, "LoopPoint", -1)?,
        loop_begin: number(node, "LoopBegin", 0)?,
        loop_end: number(node, "LoopEnd", 0)?,
        play_begin: number(node, "PlayBegin", 0)?,
        play_end: number(node, "PlayEnd", 0)?,
    };
    let ignored = node
        .children
        .iter()
        .filter(|c| !KNOWN.iter().any(|k| k.eq_ignore_ascii_case(&c.key)))
        .filter(|c| !c.value.eq_ignore_ascii_case("null") || !c.children.is_empty())
        .map(|c| (c.key.clone(), c.line))
        .collect();
    Ok(WaveTrack {
        name: node.value.clone(),
        id,
        codec: codec(node)?,
        playback,
        wave: path(node, "Wave"),
        anim_clip: path(node, "AnimClip"),
        ignored,
        line: node.line,
    })
}

/// Reads an `.oac`.
pub fn read_oac(text: &str) -> Result<Oac, OacError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let tree = parse_tree(text)?;
    let root = tree.iter().find(|n| n.key.eq_ignore_ascii_case("Version")).ok_or(OacError::NotOac)?;
    if flag(root, "IsStream")? {
        return Err(OacError::Stream);
    }
    let entries = child(root, "Entries").ok_or_else(|| syntax(root.line, "no Entries"))?;
    let tracks = tracks_of(entries)?;
    Ok(Oac { version: root.value.clone(), in_order: flag(root, "DescriptorsInOrder")?, tracks })
}

/// The tracks of the `Entries` block; ids must differ.
fn tracks_of(entries: &Node) -> Result<Vec<WaveTrack>, OacError> {
    let mut tracks = Vec::new();
    for node in &entries.children {
        if !node.key.eq_ignore_ascii_case("WaveTrack") {
            return Err(syntax(node.line, format!("{} cannot be imported yet (only WaveTrack)", node.key)));
        }
        let track = wave_track(node)?;
        if let Some(first) = tracks.iter().find(|t: &&WaveTrack| t.id == track.id) {
            return Err(syntax(
                track.line,
                format!("{} has the same id as {} (line {})", track.name, first.name, first.line),
            ));
        }
        tracks.push(track);
    }
    Ok(tracks)
}

#[cfg(test)]
mod tests;
