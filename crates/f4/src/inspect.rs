//! `f4 inspect`: shows what is in a file of the game.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Write,
    path::Path,
};

use anyhow::{Context, Result};
use f4_audio::stated_length;
use f4_formats::{
    archive::Archive,
    body::{self, SegmentBones},
    combined::{SharedShapes, read_cell_needs},
    face::FaceShape,
    material::{Effect, Surface},
    nif::Nif,
    plugin::{self, Item, Items, Tag},
    script::{Access, Function, Script},
    sound::{Coding, Sound},
    strings::{StringTable, TextEnds},
    terrain::DistantTerrain,
    texture::Texture,
    voice::Voice,
};

/// Shows a file on disk.
pub fn file(out: &mut impl Write, path: &Path) -> Result<()> {
    let name = path.to_string_lossy();
    if extension(&name) == "ba2" {
        return archive(out, &Archive::open(path).with_context(|| name.into_owned())?);
    }
    let data = fs::read(path).with_context(|| name.clone().into_owned())?;
    contents(out, &name, &data).with_context(|| name.into_owned())
}

/// Shows a file in an archive.
pub fn archived(out: &mut impl Write, archive: &Path, path: &str) -> Result<()> {
    let archive = Archive::open(archive).with_context(|| archive.display().to_string())?;
    let entry = archive.find(path).with_context(|| format!("the archive has no {path}"))?;
    let data = archive.read(entry)?;
    match &entry.texture {
        Some(about) => texture(out, &Texture::from_archive(about, data)?),
        None => contents(out, path, &data).with_context(|| path.to_owned()),
    }
}

fn extension(path: &str) -> String {
    path.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default()
}

fn contents(out: &mut impl Write, path: &str, data: &[u8]) -> Result<()> {
    match extension(path).as_str() {
        "esm" | "esp" | "esl" => records(out, data),
        "nif" | "btr" | "bto" => mesh(out, &Nif::read(data)?),
        "csg" => shared_shapes(out, path),
        "cdx" => cell_needs(out, data),
        "fuz" => voice(out, &Voice::read(data)?),
        "wav" | "xwm" => sound(out, &Sound::read(data)?),
        "tri" => face(out, &FaceShape::read(data)?),
        "ssf" => Ok(writeln!(out, "{:#?}", SegmentBones::read(data)?)?),
        "sclp" => Ok(writeln!(out, "{:#?}", body::read_bone_scales(data)?)?),
        "lod" => Ok(writeln!(out, "{:#?}", DistantTerrain::read(data)?)?),
        "pex" => script(out, &Script::read(data)?),
        "bgsm" => Ok(writeln!(out, "{:#?}", Surface::read(data)?)?),
        "bgem" => Ok(writeln!(out, "{:#?}", Effect::read(data)?)?),
        "dds" => texture(out, &Texture::read(data)?),
        "strings" => strings(out, &StringTable::read(data, TextEnds::Zero)?),
        "dlstrings" | "ilstrings" => strings(out, &StringTable::read(data, TextEnds::Size)?),
        _ => Ok(writeln!(out, "{} bytes of a kind that is not known yet", data.len())?),
    }
}

fn archive(out: &mut impl Write, archive: &Archive) -> Result<()> {
    let mut kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for entry in archive.entries() {
        let kind = kinds.entry(entry.path.as_deref().map(extension).unwrap_or_default()).or_default();
        *kind = (kind.0 + 1, kind.1 + entry.size());
        writeln!(out, "{:>12}  {}", entry.size(), entry.path.as_deref().unwrap_or("(without a name)"))?;
    }
    writeln!(out)?;
    for (kind, (count, size)) in kinds {
        writeln!(out, "{count:>9} files .{kind} with {size} bytes")?;
    }
    Ok(())
}

fn records(out: &mut impl Write, data: &[u8]) -> Result<()> {
    let (header, items) = plugin::read(data)?;
    writeln!(out, "{header:#?}\n")?;
    let mut counts = BTreeMap::new();
    count_records(items, &mut counts)?;
    for (tag, count) in counts {
        writeln!(out, "{count:>9} {}", String::from_utf8_lossy(&tag.0))?;
    }
    Ok(())
}

fn count_records(items: Items, counts: &mut BTreeMap<Tag, usize>) -> Result<()> {
    for item in items {
        match item? {
            Item::Record(record) => *counts.entry(record.tag).or_default() += 1,
            Item::Group(group) => count_records(group.items, counts)?,
        }
    }
    Ok(())
}

fn mesh(out: &mut impl Write, nif: &Nif) -> Result<()> {
    let mut shown = HashSet::new();
    for root in &nif.roots {
        if let Some(root) = root.0 {
            node(out, nif, root, 0, &mut shown)?;
        }
    }
    for (index, block) in nif.blocks.iter().enumerate().filter(|(index, _)| !shown.contains(index)) {
        writeln!(out, "{index:>5} {}", block.kind())?;
    }
    Ok(())
}

/// Shows a scene object and its children. A broken file could have an object inside itself.
fn node(out: &mut impl Write, nif: &Nif, index: usize, depth: usize, shown: &mut HashSet<usize>) -> Result<()> {
    let Some(block) = nif.blocks.get(index).filter(|_| shown.insert(index)) else { return Ok(()) };
    let name = block.placed().map_or("", |placed| &*placed.object.name);
    write!(out, "{index:>5} {:indent$}{} {name:?}", "", block.kind(), indent = depth * 2)?;
    if let Some(shape) = block.shape() {
        write!(out, ", {} vertices, {} triangles", shape.vertex_count, shape.triangles.len())?;
    }
    writeln!(out)?;
    for child in block.node().iter().flat_map(|node| &node.children).filter_map(|child| child.0) {
        node(out, nif, child, depth + 1, shown)?;
    }
    Ok(())
}

fn script(out: &mut impl Write, script: &Script) -> Result<()> {
    for object in &script.objects {
        writeln!(out, "{} extends {}", object.name, object.parent)?;
        for item in &object.structs {
            writeln!(out, "  struct {} with {} members", item.name, item.members.len())?;
        }
        for variable in &object.variables {
            writeln!(out, "  {} {} = {:?}", variable.kind, variable.name, variable.value)?;
        }
        for property in &object.properties {
            let how = match &property.access {
                Access::Variable { write: false, .. } => "read only",
                Access::Variable { .. } => "in a variable",
                Access::Functions { .. } => "with functions",
            };
            writeln!(out, "  {} property {}, {how}", property.kind, property.name)?;
        }
        for state in &object.states {
            writeln!(out, "  state {:?}", &*state.name)?;
            for (name, function) in &state.functions {
                self::function(out, name, function)?;
            }
        }
    }
    Ok(())
}

fn function(out: &mut impl Write, name: &str, function: &Function) -> Result<()> {
    let parameters: Vec<_> = function.parameters.iter().map(|local| format!("{} {}", local.kind, local.name)).collect();
    writeln!(out, "    {} {name}({})", function.returns, parameters.join(", "))?;
    for instruction in &function.code {
        writeln!(out, "      {:?} {:?}", instruction.operation, instruction.arguments)?;
    }
    Ok(())
}

fn texture(out: &mut impl Write, texture: &Texture) -> Result<()> {
    let Texture { width, height, levels, sides, format, data } = texture;
    writeln!(out, "{width} by {height} {format:?}, {levels} levels, {sides} sides, {} bytes", data.len())?;
    Ok(())
}

fn strings(out: &mut impl Write, table: &StringTable) -> Result<()> {
    writeln!(out, "{} texts, {} bytes that no text uses", table.len(), table.unused())?;
    Ok(())
}

fn shared_shapes(out: &mut impl Write, path: &str) -> Result<()> {
    for shape in SharedShapes::open(path)?.shapes() {
        writeln!(out, "{:>10} {} vertices, {} triangles", shape.offset, shape.vertices, shape.indices / 3)?;
    }
    Ok(())
}

fn cell_needs(out: &mut impl Write, data: &[u8]) -> Result<()> {
    for (cell, need) in read_cell_needs(data)? {
        writeln!(out, "{cell:x?} {need:x?}")?;
    }
    Ok(())
}

fn voice(out: &mut impl Write, voice: &Voice) -> Result<()> {
    match &voice.lips {
        Some(lips) => {
            let gestures = if lips.gestures { "with gestures" } else { "without gestures" };
            let frames = lips.frames().len();
            writeln!(out, "{frames} frames from {} of {} mouth shapes, {gestures}", lips.start, lips.mouth_shapes)?;
        }
        None => writeln!(out, "no lip movement")?,
    }
    sound(out, &Sound::read(voice.sound)?)
}

fn sound(out: &mut impl Write, sound: &Sound) -> Result<()> {
    let coding = match &sound.coding {
        Coding::Plain(bits) => format!("{bits} bits"),
        Coding::Packed(packets) => format!("{} packets", packets.len()),
    };
    let Sound { channels, rate, repeat, marks, data, .. } = sound;
    let length = stated_length(sound);
    let seconds = length as f64 / f64::from(*rate);
    writeln!(
        out,
        "{channels} channels, {rate} Hz, {length} samples ({seconds:.2} s), {coding}, {} bytes, repeats {repeat:?}, marks {marks:?}",
        data.len()
    )?;
    Ok(())
}

fn face(out: &mut impl Write, face: &FaceShape) -> Result<()> {
    writeln!(out, "{} vertices, {} triangles", face.vertices.len(), face.triangles.len())?;
    for morph in &face.morphs {
        writeln!(out, "  {}", morph.name)?;
    }
    Ok(())
}
