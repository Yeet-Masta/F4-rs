//! The folder with the saves.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use f4_formats::reader::Reader;

use super::{Character, CharacterId, Kind, Moment, NameWords, name};

/// What the names of saves end with.
const ENDING: &str = ".fos";

/// What a file ends with while it is written.
const UNFINISHED: &str = ".tmp";

/// What an older version of a file ends with. Still older ones have it more than once.
const BACKUP: &str = ".bak";

/// What every save begins with.
const MAGIC: [u8; 12] = *b"FO4_SAVEGAME";

/// The oldest version of the header that the game can load.
const OLDEST: u32 = 11;

/// The version of the header that the game writes.
const NEWEST: u32 = 15;

/// A save that is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    /// The name of the file, without the end that all saves have.
    pub name: String,
    /// When the file was changed. This gives the order of the saves, and not what is in them.
    pub changed: SystemTime,
}

/// What menus show about a save.
///
/// Text is in the bytes of the file. [`reader::text`](f4_formats::reader::text) decodes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Version of the header.
    pub version: u32,
    /// The number of the save.
    pub number: u32,
    /// The name of the character.
    pub player: Vec<u8>,
    /// The level of the character.
    pub level: u32,
    /// Where the character is, or the name of the save if the player made it up.
    pub place: Vec<u8>,
    /// The [time played](super::PlayTime::text).
    pub play_time: Vec<u8>,
    /// The editor's name for the character's race.
    pub race: Vec<u8>,
    /// 0 for a man and 1 for a woman.
    pub sex: u16,
    /// The experience since the last level.
    pub experience: f32,
    /// The experience between the last level and the next.
    pub needed_experience: f32,
    /// When it was saved.
    pub moment: Moment,
    /// Width and height of the picture, in pixels.
    pub picture_size: [u32; 2],
    /// Where the picture begins in the file.
    picture_start: u64,
}

/// Why a save cannot be shown or loaded.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// The file system refused.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// It is damaged, or no save.
    #[error("the save is broken: {0}")]
    Broken(#[from] f4_formats::Error),
    /// It is older than all that the game can load.
    #[error("the save has version {0}, which is too old")]
    TooOld(u32),
    /// A later version of the game wrote it.
    #[error("the save has version {0}, which is too new")]
    TooNew(u32),
}

impl Summary {
    /// Checks that this version of the game can load the save. Menus show it in any case.
    ///
    /// # Errors
    ///
    /// If a later version of the game wrote it.
    pub fn check_version(&self) -> Result<(), Problem> {
        if self.version > NEWEST { Err(Problem::TooNew(self.version)) } else { Ok(()) }
    }

    /// Reads the beginning of a save.
    fn read(mut file: impl Read) -> Result<Self, Problem> {
        let mut magic = [0; MAGIC.len()];
        file.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err(Reader::new(&magic).invalid("this is not a save").into());
        }
        let mut size = [0; 4];
        file.read_exact(&mut size)?;
        let size = u32::from_le_bytes(size);
        // A broken size must not reserve more memory than the file can fill.
        let mut block = Vec::new();
        file.take(size.into()).read_to_end(&mut block)?;
        if block.len() != size as usize {
            return Err(Reader::new(&block).invalid("the header is cut off").into());
        }

        let mut block = Reader::new(&block);
        let version = block.read()?;
        if version < OLDEST {
            return Err(Problem::TooOld(version));
        }
        let summary = Self {
            version,
            number: block.read()?,
            player: text(&mut block)?,
            level: block.read()?,
            place: text(&mut block)?,
            play_time: text(&mut block)?,
            race: text(&mut block)?,
            sex: block.read()?,
            experience: block.read()?,
            needed_experience: block.read()?,
            moment: Moment(block.read()?),
            picture_size: block.read()?,
            picture_start: (MAGIC.len() + size_of_val(&size)) as u64 + u64::from(size),
        };
        Ok(summary)
    }
}

/// Reads text with its length in front.
fn text(reader: &mut Reader<'_>) -> f4_formats::Result<Vec<u8>> {
    let length: u16 = reader.read()?;
    Ok(reader.bytes(length.into())?.to_vec())
}

/// A folder with saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    path: PathBuf,
}

impl Folder {
    /// The folder at a path, which is made when something is saved.
    ///
    /// The game's own is what `sLocalSavePath` in the section `General` of `Fallout4.ini` names, in the folder with the
    /// settings of the player.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// All saves, the newest first. What was saved at the same moment is in the order of names.
    ///
    /// Empty files are none, and neither are those whose name is no Unicode.
    ///
    /// # Errors
    ///
    /// If the folder is there and cannot be read.
    pub fn saves(&self) -> io::Result<Vec<SaveFile>> {
        let entries = match fs::read_dir(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut saves = Vec::new();
        for entry in entries {
            let entry = entry?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str().and_then(without_ending) else { continue };
            // Not that of the entry, which would be about a link and not about its file.
            let Ok(metadata) = fs::metadata(entry.path()) else { continue };
            if !name.is_empty() && metadata.is_file() && metadata.len() > 0 {
                saves.push(SaveFile { name: name.to_owned(), changed: metadata.modified()? });
            }
        }
        saves.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.name.cmp(&b.name)));
        Ok(saves)
    }

    /// The saves of one character, the newest first.
    ///
    /// # Errors
    ///
    /// As for [`saves`](Self::saves).
    pub fn saves_of(&self, character: CharacterId) -> io::Result<Vec<SaveFile>> {
        let mut saves = self.saves()?;
        saves.retain(|save| name::character(&save.name).unwrap_or_default() == character);
        Ok(saves)
    }

    /// Who has saves here. Who was played last comes first.
    ///
    /// Saves that do not say whose they are, or that cannot be read, are left out.
    ///
    /// # Errors
    ///
    /// As for [`saves`](Self::saves).
    pub fn characters(&self, words: &NameWords) -> io::Result<Vec<Character>> {
        let mut characters: Vec<Character> = Vec::new();
        for save in self.saves()? {
            let Some(id) = name::character(&save.name) else { continue };
            if characters.iter().any(|known| known.id == id) {
                continue;
            }
            if let Ok(summary) = self.summary(&save) {
                characters.extend(Character::new(id, &summary.player, words));
            }
        }
        Ok(characters)
    }

    /// What menus show about a save. Reads only the beginning of the file.
    ///
    /// # Errors
    ///
    /// If the file cannot be read, or is no save that the game could show.
    pub fn summary(&self, save: &SaveFile) -> Result<Summary, Problem> {
        let mut summary = Summary::read(File::open(self.path_of(&save.name))?)?;
        if Kind::of(&save.name).is_none() {
            summary.place = save.name.clone().into_bytes();
        }
        Ok(summary)
    }

    /// The picture of a save: red, green, blue and alpha of each pixel, row by row from the top.
    ///
    /// # Errors
    ///
    /// If the file cannot be read, or is shorter than its picture.
    pub fn picture(&self, save: &SaveFile, summary: &Summary) -> io::Result<Vec<u8>> {
        const BYTES_PER_PIXEL: u64 = 4;
        let [width, height] = summary.picture_size.map(u64::from);
        // Both are below 2^32, so only the last factor can be too much.
        let size = (width * height).saturating_mul(BYTES_PER_PIXEL);

        let mut file = File::open(self.path_of(&save.name))?;
        file.seek(SeekFrom::Start(summary.picture_start))?;
        let mut pixels = Vec::new();
        file.take(size).read_to_end(&mut pixels)?;
        if pixels.len() as u64 == size { Ok(pixels) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
    }

    /// Reads a whole save.
    ///
    /// # Errors
    ///
    /// If the file cannot be read.
    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        fs::read(self.path_of(name))
    }

    /// Writes a save.
    ///
    /// It is written beside the older file of that name, if there is one, and then takes its place. So whatever
    /// happens, one of them is complete. The older one becomes the first of `backups`, and each of these the next.
    ///
    /// # Errors
    ///
    /// If a file cannot be written or renamed.
    pub fn write(&self, name: &str, data: &[u8], backups: u32) -> io::Result<()> {
        let path = self.path_of(name);
        fs::create_dir_all(&self.path)?;
        let unfinished = with_ending(&path, UNFINISHED);
        let mut file = File::create(&unfinished)?;
        file.write_all(data)?;
        // Without this, the new name could reach the disk before the data.
        file.sync_all()?;
        drop(file);

        let versions: Vec<PathBuf> = (0..=backups)
            .scan(path.clone(), |path, _| {
                let next = with_ending(path, BACKUP);
                Some(std::mem::replace(path, next))
            })
            .collect();
        for pair in versions.windows(2).rev() {
            if let [newer, older] = pair
                && newer.try_exists()?
            {
                fs::rename(newer, older)?;
            }
        }
        fs::rename(unfinished, path)
    }

    /// Deletes a save. Its backups stay.
    ///
    /// # Errors
    ///
    /// If it is not there, or the system refuses.
    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path_of(name))
    }

    /// Where a save is. The name may have the end of all saves already.
    fn path_of(&self, name: &str) -> PathBuf {
        let name = without_ending(name).unwrap_or(name);
        self.path.join(format!("{name}{ENDING}"))
    }
}

/// The name of a save without the end that all have, or nothing if it has another.
fn without_ending(name: &str) -> Option<&str> {
    let (name, ending) = name.split_at_checked(name.len().checked_sub(ENDING.len())?)?;
    ending.eq_ignore_ascii_case(ENDING).then_some(name)
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(ending);
    path.into()
}
