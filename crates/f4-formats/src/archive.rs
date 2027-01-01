//! Archives (`.ba2`), which hold nearly all files of the game.

mod path;

use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
};

use flate2::read::ZlibDecoder;

pub use self::path::PathHash;
use crate::{
    Error, Result,
    reader::{Reader, text},
};

/// Size of the header at the start of an archive.
const HEADER: usize = 24;

/// Behind the place of each chunk.
const END_OF_CHUNK: u32 = 0xbaad_f00d;

/// An open archive: the list of its files in memory, their contents on the disk.
#[derive(Debug)]
pub struct Archive {
    file: File,
    entries: Vec<Entry>,
    by_hash: HashMap<PathHash, usize>,
    /// Where the header and lists are, for [`Self::unused`].
    lists: [Range<u64>; 2],
}

/// A file in an archive.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Its path in the `Data` folder, with backslashes. Archives may leave out all names.
    pub path: Option<Box<str>>,
    /// What the game looks for instead of the path.
    pub hash: PathHash,
    /// What a texture looks like, because its parts in the archive do not say it.
    pub texture: Option<Texture>,
    chunks: Vec<Chunk>,
}

/// The size and format of a texture in an archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    /// Height in pixels.
    pub height: u16,
    /// Width in pixels.
    pub width: u16,
    /// How many times it is there, each half as large as the one before.
    pub mip_levels: u8,
    /// Number of the format in Direct3D's `DXGI_FORMAT`.
    pub format: u8,
    /// Whether it is the six sides of a cube.
    pub cube: bool,
}

/// A part of a file. Only textures have more than one, so that the game can load small versions first.
#[derive(Clone, Copy, Debug)]
struct Chunk {
    offset: u64,
    /// Size in the archive if it is compressed, else 0.
    packed_size: u32,
    size: u32,
    /// First and last of the mip levels in it.
    mip_levels: [u16; 2],
}

impl Archive {
    /// Reads the list of files of an archive.
    ///
    /// # Errors
    ///
    /// If the file cannot be read, or is no archive of a kind that the game has.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(path)?;
        let header = read_at(&file, 0, HEADER)?;
        let mut header = Reader::new(&header);
        if header.bytes(4)? != b"BTDX" {
            return Err(header.invalid("this is not an archive"));
        }
        // The original game takes version 1. Later updates made the others, which are the same for it.
        let version: u32 = header.read()?;
        if ![1, 7, 8].contains(&version) {
            return Err(header.invalid(format!("version {version} of archives is not known")));
        }
        let read_entry = match header.bytes(4)? {
            b"GNRL" => read_file_entry,
            b"DX10" => read_texture_entry,
            kind => return Err(header.invalid(format!("no such kind of archive: {}", text(kind)))),
        };
        let count: u32 = header.read()?;
        let names_offset: u64 = header.read()?;
        header.finish()?;

        let mut input = BufReader::new(&file);
        input.seek(SeekFrom::Start(HEADER as u64))?;
        let mut entries = (0..count).map(|_| read_entry(&mut input)).collect::<Result<Vec<_>>>()?;
        let lists = [0..input.stream_position()?, names_offset..file.metadata()?.len()];

        if names_offset != 0 {
            let names = read_at(&file, names_offset, lists[1].clone().count())?;
            let mut names = Reader::new(&names);
            for entry in &mut entries {
                let length: u16 = names.read()?;
                let path = text(names.bytes(length.into())?);
                if !path.is_ascii() {
                    // The program that made the archive hashed such names wrongly.
                    entry.hash = PathHash::new(&path);
                }
                entry.path = Some(path.into());
            }
            names.finish()?;
        }
        let by_hash = entries.iter().enumerate().map(|(index, entry)| (entry.hash, index)).collect();
        Ok(Self { file, entries, by_hash, lists })
    }

    /// The files of the archive.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Looks for a file. Case and the kind of slash do not matter.
    pub fn find(&self, path: &str) -> Option<&Entry> {
        self.find_hash(PathHash::new(path))
    }

    /// Looks for a file by the hash of its path.
    pub fn find_hash(&self, hash: PathHash) -> Option<&Entry> {
        self.by_hash.get(&hash).map(|&index| &self.entries[index])
    }

    /// The contents of a file. For a texture, those are its mip levels, the largest first.
    ///
    /// # Errors
    ///
    /// If the archive cannot be read, or what it has for the file is broken.
    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>> {
        let mut contents = Vec::with_capacity(entry.size());
        for chunk in &entry.chunks {
            if chunk.packed_size == 0 {
                contents.append(&mut read_at(&self.file, chunk.offset, chunk.size as usize)?);
                continue;
            }
            let packed = read_at(&self.file, chunk.offset, chunk.packed_size as usize)?;
            let mut packed = packed.as_slice();
            let before = contents.len();
            ZlibDecoder::new(&mut packed).take(u64::from(chunk.size) + 1).read_to_end(&mut contents)?;
            if contents.len() - before != chunk.size as usize {
                let problem = format!("a file has {} bytes instead of {}", contents.len() - before, chunk.size);
                return Err(Error::Invalid { position: chunk.offset as usize, problem });
            }
        }
        Ok(contents)
    }

    /// The parts of the archive that belong to nothing. The game's own archives have none.
    pub fn unused(&self) -> Vec<Range<u64>> {
        let chunks = self.entries.iter().flat_map(|entry| &entry.chunks).map(|chunk| {
            let size = if chunk.packed_size == 0 { chunk.size } else { chunk.packed_size };
            chunk.offset..chunk.offset + u64::from(size)
        });
        let mut used: Vec<_> = chunks.chain(self.lists.clone()).collect();
        used.sort_by_key(|part| part.start);
        let mut end = 0;
        let mut unused = Vec::new();
        for part in used {
            if part.start > end {
                unused.push(end..part.start);
            }
            end = end.max(part.end);
        }
        unused
    }
}

impl Entry {
    /// Size of the contents in bytes.
    pub fn size(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.size as usize).sum()
    }
}

/// Reads the entry of an ordinary file.
fn read_file_entry(input: &mut impl Read) -> Result<Entry> {
    const SIZE: usize = 16;
    let head: [u8; SIZE] = read_array(input)?;
    let mut head = Reader::new(&head);
    let (hash, chunks) = read_entry_start(&mut head, SIZE)?;
    head.finish()?;
    let chunks = (0..chunks).map(|_| read_chunk::<20>(input)).collect::<Result<_>>()?;
    Ok(Entry { path: None, hash, texture: None, chunks })
}

/// Reads the entry of a texture.
fn read_texture_entry(input: &mut impl Read) -> Result<Entry> {
    const SIZE: usize = 24;
    /// The only arrangement of pixels that is not for a console.
    const LINEAR: u8 = 8;
    let head: [u8; SIZE] = read_array(input)?;
    let mut head = Reader::new(&head);
    let (hash, chunks) = read_entry_start(&mut head, SIZE)?;
    let [height, width] = head.read()?;
    let [mip_levels, format, flags, tiling] = head.read()?;
    if flags > 1 || tiling != LINEAR {
        return Err(head.invalid(format!("a texture has flags {flags:#x} and tiling {tiling}")));
    }
    head.finish()?;
    let chunks = (0..chunks).map(|_| read_chunk::<24>(input)).collect::<Result<Vec<_>>>()?;
    let mut next = 0;
    for Chunk { mip_levels: [first, last], .. } in &chunks {
        if *first != next || last < first {
            return Err(Error::Invalid { position: 0, problem: format!("mip level {first} follows {next}") });
        }
        next = last + 1;
    }
    if next != u16::from(mip_levels) {
        return Err(Error::Invalid {
            position: 0,
            problem: format!("a texture has {next} mip levels, not {mip_levels}"),
        });
    }
    let texture = Texture { height, width, mip_levels, format, cube: flags == 1 };
    Ok(Entry { path: None, hash, texture: Some(texture), chunks })
}

/// Reads what the entries of both kinds of archive start with: the hash and the number of chunks.
fn read_entry_start(head: &mut Reader, size: usize) -> Result<(PathHash, u8)> {
    let hash = PathHash { file: head.read()?, extension: head.read()?, folder: head.read()? };
    let [data_file, chunks]: [u8; 2] = head.read()?;
    let stated_size: u16 = head.read()?;
    if data_file != 0 || usize::from(stated_size) != size {
        return Err(head.invalid(format!("an entry has {stated_size} bytes and data file {data_file}")));
    }
    Ok((hash, chunks))
}

/// Reads where a chunk is. In an archive of textures, it also says which mip levels are in it.
fn read_chunk<const SIZE: usize>(input: &mut impl Read) -> Result<Chunk> {
    let bytes: [u8; SIZE] = read_array(input)?;
    let mut bytes = Reader::new(&bytes);
    let offset = bytes.read()?;
    let [packed_size, size] = bytes.read()?;
    let mip_levels = if bytes.left() > 4 { bytes.read()? } else { [0, 0] };
    if bytes.read::<u32>()? != END_OF_CHUNK {
        return Err(bytes.invalid("the entry of a chunk does not end where it should"));
    }
    bytes.finish()?;
    Ok(Chunk { offset, packed_size, size, mip_levels })
}

fn read_array<const N: usize>(input: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Reads a part of a file without moving its position, so that threads can share the file.
pub(crate) fn read_at(file: &File, offset: u64, size: usize) -> Result<Vec<u8>> {
    // A broken size must not reserve more memory than the file can fill.
    let left = file.metadata()?.len().saturating_sub(offset);
    if size as u64 > left {
        return Err(Error::EndOfData { position: offset as usize, wanted: size, left: left as usize });
    }
    let mut bytes = vec![0; size];
    #[cfg(unix)]
    std::os::unix::fs::FileExt::read_exact_at(file, &mut bytes, offset)?;
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < size {
            match std::os::windows::fs::FileExt::seek_read(file, &mut bytes[done..], offset + done as u64)? {
                0 => return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into()),
                count => done += count,
            }
        }
    }
    Ok(bytes)
}
