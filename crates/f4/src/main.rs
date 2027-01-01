//! Tools for the files of Fallout 4.

#![forbid(unsafe_code)]

mod inspect;
mod view;

use std::io::{self, BufWriter, ErrorKind, Write};

use anyhow::{Result, bail};

const USAGE: &str = "\
usage: f4 inspect <file> [<path in it>]

  Shows what is in an archive, plugin, mesh, script, material, texture, string table or voice file,
  and in smaller files that belong to them.
  With an archive and a path, shows that file of the archive.

       f4 view <Data folder> <cell> <picture.bmp> [<x> <y> <z> <heading> <pitch> [<hour>]]

  Draws a cell of the game, by its name or number. The camera stands where visitors do, or at a
  place and looks in a direction in degrees: clockwise from north, and down. Outside, it is noon
  or another hour.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = BufWriter::new(io::stdout().lock());
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inspect", file] => inspect::file(&mut out, file.as_ref()),
        ["inspect", archive, path] => inspect::archived(&mut out, archive.as_ref(), path),
        ["view", data, cell, picture, ref from @ ..] if matches!(from.len(), 0 | 5 | 6) => {
            let from: Vec<f32> = from.iter().map(|number| number.parse()).collect::<Result<_, _>>()?;
            let hour = from.get(5).copied();
            view::cell(&mut out, data.as_ref(), cell, picture.as_ref(), from.first_chunk().copied(), hour)
        }
        _ => bail!("{USAGE}"),
    };
    match result.and_then(|()| Ok(out.flush()?)) {
        // Whoever reads the output, such as `head`, has seen enough.
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => Ok(()),
        result => result,
    }
}
