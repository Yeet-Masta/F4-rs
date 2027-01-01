//! Writes saves.

use super::{ChangedForm, FormData, GlobalData, Header, MAGIC, Picture, Places, SMALL_PLUGINS, Save};
use crate::{Error, Result};

impl Save<'_> {
    /// Writes a whole save, with the table of places that fits it.
    ///
    /// Sizes of changed forms take as few bytes as they can, as in saves of the game.
    ///
    /// # Errors
    ///
    /// If something does not fit: a text is longer than 65,535 bytes, there are more than 255 plugins or 65,535 small
    /// ones, the pixels are not as many as the picture should have, a layout that has no small plugins gets some, or
    /// the file would be larger than 4 GB.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut file = Vec::new();
        write_header(&mut file, &self.header, &self.picture)?;
        file.push(self.layout);
        write_text(&mut file, self.game_version)?;
        write_block(&mut file, |block| self.write_plugins(block))?;

        // The places are only known when all else is written.
        let table = file.len();
        file.resize(table + Places::SIZE, 0);
        let first = place(&file)?;
        write_global_data(&mut file, &self.first)?;
        let second = place(&file)?;
        write_global_data(&mut file, &self.second)?;
        let changed_forms = place(&file)?;
        for form in &self.changed_forms {
            write_changed_form(&mut file, form)?;
        }
        let third = place(&file)?;
        write_global_data(&mut file, &self.third)?;
        let form_numbers = place(&file)?;
        write_numbers(&mut file, &self.form_numbers)?;
        write_numbers(&mut file, &self.world_numbers)?;
        let history = place(&file)?;
        write_block(&mut file, |block| {
            write_count(block, self.history.len())?;
            self.history.iter().try_for_each(|note| write_text(block, note))
        })?;

        let places = Places {
            form_numbers,
            history,
            first,
            second,
            changed_forms,
            third,
            first_count: count(&file, self.first.len())?,
            second_count: count(&file, self.second.len())?,
            third_count: count(&file, self.third.len())?,
            changed_form_count: count(&file, self.changed_forms.len())?,
        };
        file[table..table + Places::SIZE].copy_from_slice(&places.to_bytes());
        Ok(file)
    }

    fn write_plugins(&self, block: &mut Vec<u8>) -> Result<()> {
        let count = u8::try_from(self.plugins.len()).map_err(|_| too_much(block, "plugins"))?;
        block.push(count);
        self.plugins.iter().try_for_each(|name| write_text(block, name))?;
        if self.layout >= SMALL_PLUGINS {
            let count = u16::try_from(self.small_plugins.len()).map_err(|_| too_much(block, "small plugins"))?;
            block.extend(count.to_le_bytes());
            self.small_plugins.iter().try_for_each(|name| write_text(block, name))
        } else if self.small_plugins.is_empty() {
            Ok(())
        } else {
            Err(invalid(block, format!("layout {} has no small plugins", self.layout)))
        }
    }
}

impl Places {
    /// How many bytes the table takes.
    const SIZE: usize = (10 + Self::UNUSED) * size_of::<u32>();

    fn to_bytes(self) -> [u8; Self::SIZE] {
        let numbers = [
            self.form_numbers,
            self.history,
            self.first,
            self.second,
            self.changed_forms,
            self.third,
            self.first_count,
            self.second_count,
            self.third_count,
            self.changed_form_count,
        ];
        let mut bytes = [0; Self::SIZE];
        for (bytes, number) in bytes.as_chunks_mut().0.iter_mut().zip(numbers) {
            *bytes = number.to_le_bytes();
        }
        bytes
    }
}

fn write_header(file: &mut Vec<u8>, header: &Header<'_>, picture: &Picture<'_>) -> Result<()> {
    file.extend(MAGIC);
    write_block(file, |block| {
        block.extend(header.version.to_le_bytes());
        block.extend(header.number.to_le_bytes());
        write_text(block, header.name)?;
        block.extend(header.level.to_le_bytes());
        write_text(block, header.place)?;
        write_text(block, header.play_time)?;
        write_text(block, header.race)?;
        block.extend(header.sex.to_le_bytes());
        block.extend(header.experience.to_le_bytes());
        block.extend(header.needed_experience.to_le_bytes());
        block.extend(header.time.to_le_bytes());
        block.extend(picture.width.to_le_bytes());
        block.extend(picture.height.to_le_bytes());
        Ok(())
    })?;
    if Picture::size(picture.width, picture.height) != Some(picture.pixels.len()) {
        return Err(invalid(file, "the picture has another number of pixels than it should"));
    }
    file.extend(picture.pixels);
    Ok(())
}

fn write_global_data(file: &mut Vec<u8>, list: &[GlobalData<'_>]) -> Result<()> {
    for part in list {
        file.extend(part.kind.to_le_bytes());
        write_count(file, part.data.len())?;
        file.extend(part.data);
    }
    Ok(())
}

fn write_changed_form(file: &mut Vec<u8>, form: &ChangedForm<'_>) -> Result<()> {
    let (bytes, unpacked) = match form.data {
        FormData::Plain(bytes) => (bytes, 0),
        FormData::Packed { bytes, size } => (bytes, size.get()),
    };
    let sizes = [count(file, bytes.len())?, unpacked];
    let largest = sizes[0].max(sizes[1]);
    let width = if u8::try_from(largest).is_ok() {
        0
    } else if u16::try_from(largest).is_ok() {
        1
    } else {
        2
    };

    file.extend(form.form);
    file.extend(form.changes.to_le_bytes());
    file.push(form.kind.number() | width << super::Kind::BITS.count_ones());
    file.push(form.layout);
    for size in sizes {
        file.extend(&size.to_le_bytes()[..1 << width]);
    }
    file.extend(bytes);
    Ok(())
}

fn write_numbers(file: &mut Vec<u8>, numbers: &[u32]) -> Result<()> {
    write_count(file, numbers.len())?;
    file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
    Ok(())
}

/// Writes text with its length in front.
fn write_text(file: &mut Vec<u8>, text: &[u8]) -> Result<()> {
    let length = u16::try_from(text.len()).map_err(|_| too_much(file, "bytes of a text"))?;
    file.extend(length.to_le_bytes());
    file.extend(text);
    Ok(())
}

/// Writes a piece with its size in front.
fn write_block(file: &mut Vec<u8>, write: impl FnOnce(&mut Vec<u8>) -> Result<()>) -> Result<()> {
    let mut block = Vec::new();
    write(&mut block)?;
    write_count(file, block.len())?;
    file.extend(block);
    Ok(())
}

fn write_count(file: &mut Vec<u8>, length: usize) -> Result<()> {
    let count = count(file, length)?;
    file.extend(count.to_le_bytes());
    Ok(())
}

/// How many there are of something, as files have it.
fn count(file: &[u8], length: usize) -> Result<u32> {
    u32::try_from(length).map_err(|_| too_much(file, "bytes or items"))
}

/// Where the next byte comes.
fn place(file: &[u8]) -> Result<u32> {
    count(file, file.len())
}

fn too_much(file: &[u8], what: &str) -> Error {
    invalid(file, format!("more {what} than a save can have"))
}

/// An error at the end of what was written so far.
fn invalid(file: &[u8], problem: impl Into<String>) -> Error {
    Error::Invalid { position: file.len(), problem: problem.into() }
}
