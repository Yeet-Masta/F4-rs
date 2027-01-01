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
    hkx::{List, Object, Packfile, Value},
    material::{Effect, Surface},
    nif::{Block, Nif},
    plugin::{self, Item, Items, Tag},
    reader::text,
    save::{Header, Part, Save},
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
        "hkx" => havok(out, &Packfile::read(data)?),
        "csg" => shared_shapes(out, path),
        "cdx" => cell_needs(out, data),
        "fuz" => voice(out, &Voice::read(data)?),
        "wav" | "xwm" => sound(out, &Sound::read(data)?),
        "tri" => face(out, &FaceShape::read(data)?),
        "ssf" => Ok(writeln!(out, "{:#?}", SegmentBones::read(data)?)?),
        "sclp" => Ok(writeln!(out, "{:#?}", body::read_bone_scales(data)?)?),
        "lod" => Ok(writeln!(out, "{:#?}", DistantTerrain::read(data)?)?),
        "fos" => save(out, &Save::read(data)?),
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

fn save(out: &mut impl Write, save: &Save<'_>) -> Result<()> {
    let Header { version, number, name, level, place, play_time, race, sex, experience, needed_experience, time } =
        save.header;
    let sex = match sex {
        0 => "man",
        1 => "woman",
        _ => "neither man nor woman",
    };
    writeln!(out, "save {number} of {}, {}, {sex}, level {level}", text(name), text(race))?;
    writeln!(out, "  {experience} of {needed_experience} experience for the next level")?;
    writeln!(out, "  in {}, after {}", text(place), text(play_time))?;
    writeln!(out, "  on {} UTC, by version {} of the game", date(time), text(save.game_version))?;
    writeln!(out, "  header {version}, layout {}", save.layout)?;
    writeln!(out, "  with a picture of {} by {}", save.picture.width, save.picture.height)?;

    for (what, plugins) in [("plugins", &save.plugins), ("small plugins", &save.small_plugins)] {
        writeln!(out, "\n{} {what}", plugins.len())?;
        for (index, name) in plugins.iter().enumerate() {
            writeln!(out, "{index:>9x} {}", text(name))?;
        }
    }

    for (what, list) in [("first", &save.first), ("second", &save.second), ("third", &save.third)] {
        writeln!(out, "\n{what} group of parts")?;
        for Part { number, contents } in list {
            writeln!(out, "{number:>9} with {} bytes", contents.len())?;
        }
    }

    let mut kinds: BTreeMap<_, (usize, usize)> = BTreeMap::new();
    for form in &save.changed_forms {
        let (count, size) = kinds.entry(form.kind.tag()).or_default();
        *count += 1;
        *size += form.unpack()?.len();
    }
    writeln!(out, "\n{} changed forms", save.changed_forms.len())?;
    for (kind, (count, size)) in kinds {
        writeln!(out, "{count:>9} {kind} with {size} bytes")?;
    }

    let gone = save.form_numbers.iter().filter(|&&number| number == 0).count();
    writeln!(out, "\n{} numbers of forms, {gone} of them of plugins that were gone", save.form_numbers.len())?;
    writeln!(out, "{} numbers of worlds", save.world_numbers.len())?;
    for note in &save.history {
        writeln!(out, "{}", text(note))?;
    }
    Ok(())
}

/// The date and time of day of a time in units of 100 ns since the year 1601 began.
fn date(time: u64) -> String {
    const DAYS_IN_400_YEARS: u64 = 146_097;
    /// From March of the year 1600, which began a period of 400 years, to January of 1601.
    const DAYS_BEFORE_1601: u64 = 306;

    let seconds = time / 10_000_000;
    // Years that begin in March have the leap day at their end, so all their months begin on fixed days.
    let days = seconds / 86_400 + DAYS_BEFORE_1601;
    let (periods, day) = (days / DAYS_IN_400_YEARS, days % DAYS_IN_400_YEARS);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next_year) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    let year = 1600 + periods * 400 + year + next_year;
    let (hour, minute) = (seconds / 3_600 % 24, seconds / 60 % 60);
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}")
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
        if let Block::BhkPhysicsSystem(system) | Block::BhkRagdollSystem(system) | Block::BSClothExtraData(system) =
            block
        {
            for object in Packfile::read(&system.data)?.objects() {
                writeln!(out, "        {}", object.class_name())?;
            }
        }
    }
    Ok(())
}

/// Shows the objects of a file of Havok. Each has its place in the file, by which others refer to it.
fn havok(out: &mut impl Write, file: &Packfile) -> Result<()> {
    for object in file.objects() {
        writeln!(out, "{:>7x} {}", object.place(), object.class_name())?;
        if object.class().is_none() {
            writeln!(out, "        {} bytes of a class that is not known", object.bytes().len())?;
        }
        havok_members(out, object, 1)?;
    }
    for range in file.leftovers() {
        writeln!(out, "nothing explains the bytes from {:x} to {:x}", range.start, range.end)?;
    }
    Ok(())
}

fn havok_members(out: &mut impl Write, object: Object, depth: usize) -> Result<()> {
    for (member, value) in object.members().filter(|(_, value)| !matches!(value, Value::Unsaved)) {
        write!(out, "{:indent$}{}: ", "", member.name, indent = 4 + depth * 4)?;
        havok_value(out, &value, depth)?;
    }
    Ok(())
}

/// Shows a value and ends the line.
fn havok_value(out: &mut impl Write, value: &Value, depth: usize) -> Result<()> {
    match value {
        Value::Struct(object) => {
            writeln!(out, "{}", object.class_name())?;
            havok_members(out, *object, depth + 1)?;
        }
        Value::List(list) => havok_list(out, *list, depth)?,
        Value::Bool(value) => writeln!(out, "{value}")?,
        Value::Signed(number) => writeln!(out, "{number}")?,
        Value::Unsigned(number) => writeln!(out, "{number}")?,
        Value::Real(number) => writeln!(out, "{number}")?,
        Value::Vector(vector) => writeln!(out, "{vector}")?,
        Value::Quaternion(rotation) => writeln!(out, "{rotation}")?,
        Value::Matrix3(columns) => writeln!(out, "{columns:?}")?,
        Value::Matrix4(columns) => writeln!(out, "{columns:?}")?,
        Value::Pose { translation, rotation, scale } => writeln!(out, "{translation} {rotation} {scale}")?,
        Value::Text(Some(text)) => writeln!(out, "{text:?}")?,
        Value::Link(Some(object)) => writeln!(out, "-> {:x} {}", object.place(), object.class_name())?,
        Value::Text(None) | Value::Link(None) => writeln!(out, "none")?,
        Value::Unsaved => writeln!(out)?,
    }
    Ok(())
}

/// Shows how long a list is and how it starts.
fn havok_list(out: &mut impl Write, list: List, depth: usize) -> Result<()> {
    const SHOWN: usize = 32;
    writeln!(out, "{} values", list.len())?;
    for value in list.iter().take(SHOWN) {
        write!(out, "{:indent$}", "", indent = 8 + depth * 4)?;
        havok_value(out, &value, depth + 1)?;
    }
    if list.len() > SHOWN {
        writeln!(out, "{:indent$}...", "", indent = 8 + depth * 4)?;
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

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn dates_are_those_of_the_calendar() {
        const DAY: u64 = 86_400 * 10_000_000;
        /// The days from 1601 to 1970, by which Windows and Unix differ.
        const UNIX: u64 = 134_774;
        let expected = [
            (0, "1601-01-01"),
            (UNIX, "1970-01-01"),
            (UNIX + 11_016, "2000-02-29"),
            (UNIX + 11_017, "2000-03-01"),
            (UNIX + 11_322, "2000-12-31"),
            (UNIX + 20_819, "2027-01-01"),
            (UNIX + 47_540, "2100-02-28"),
            (UNIX + 47_541, "2100-03-01"),
        ];
        for (days, expected) in expected {
            assert_eq!(date(days * DAY), format!("{expected} 00:00"));
        }
        assert_eq!(date(DAY - 1), "1601-01-01 23:59");
    }
}
