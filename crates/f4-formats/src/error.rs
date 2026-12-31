use std::io;

/// Why a file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file system refused, or compressed data was broken.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The data ended too early.
    #[error("{wanted} bytes wanted at {position:#x}, but only {left} are left")]
    EndOfData {
        /// Where the reader was.
        position: usize,
        /// How much it wanted.
        wanted: usize,
        /// How much there was.
        left: usize,
    },
    /// A reader finished before the end of its data.
    #[error("{left} bytes from {position:#x} on were not read")]
    Unread {
        /// Where the reader stopped.
        position: usize,
        /// How much was left.
        left: usize,
    },
    /// The data is not what the format allows.
    #[error("at {position:#x}: {problem}")]
    Invalid {
        /// Where the reader was.
        position: usize,
        /// What is wrong.
        problem: String,
    },
    /// A block of a mesh could not be read.
    #[error("block {index}, {kind}: {error}")]
    Block {
        /// Which block.
        index: usize,
        /// Its type.
        kind: Box<str>,
        /// What went wrong in it.
        error: Box<Self>,
    },
}

/// The result of reading a file.
pub type Result<T, E = Error> = std::result::Result<T, E>;
