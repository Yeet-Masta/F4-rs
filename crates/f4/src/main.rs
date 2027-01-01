//! Tools for the files of Fallout 4.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod inspect;
mod play;
mod view;

use std::io::{self, BufWriter, ErrorKind, Write};

use anyhow::{Context, Result, bail};

use self::{play::Way, view::Wish};

const USAGE: &str = "\
usage: f4 inspect <file> [<path in it>]

  Shows what is in an archive, plugin, mesh, script, material, texture, string table, voice file or
  save, and in smaller files that belong to them.
  With an archive and a path, shows that file of the archive.

       f4 play <file> [<path in it>] [around|away|echo|radio]

  Plays a sound or a spoken line, on disk or in an archive: as it is, or so that it goes around the
  listener, goes far away and comes back, is in a large hall, or comes from an old radio.

       f4 view <Data folder> <cell> <picture.bmp> [<x> <y> <z> <heading> <pitch> [<hour>]]

  Draws a cell of the game, by its name or number. The camera stands where visitors do, or at a
  place and looks in a direction in degrees: clockwise from north, and down. Outside, it is noon
  or another hour.

       f4 walk <Data folder> <cell> [<x> <y> <z> <heading> <pitch> [<hour>]]

  Opens a window in the same place. One moves with W, A, S and D, up and down with E and Q, and
  faster with Shift. A click on the window lets the mouse turn the view, until Escape. T makes
  time go faster, and one more Escape ends the program.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = BufWriter::new(io::stdout().lock());
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inspect", file] => inspect::file(&mut out, file.as_ref()),
        ["inspect", archive, path] => inspect::archived(&mut out, archive.as_ref(), path),
        ["play", file, ref way @ ..] if let Some((path, way)) = played(way) => match path {
            Some(path) => play::archived(&mut out, file.as_ref(), path, way),
            None => play::file(&mut out, file.as_ref(), way),
        },
        ["view", data, cell, picture, ref from @ ..] if matches!(from.len(), 0 | 5 | 6) => {
            view::picture(&mut out, &wish(data, cell, from)?, picture.as_ref())
        }
        ["walk", data, cell, ref from @ ..] if matches!(from.len(), 0 | 5 | 6) => {
            view::walk(&mut out, &wish(data, cell, from)?)
        }
        _ => bail!("{USAGE}"),
    };
    match result.and_then(|()| Ok(out.flush()?)) {
        // Whoever reads the output, such as `head`, has seen enough.
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => Ok(()),
        result => result,
    }
}

/// The path in an archive, if there is one, and how to play it.
fn played<'a>(words: &[&'a str]) -> Option<(Option<&'a str>, Way)> {
    match *words {
        [] => Some((None, Way::Plain)),
        [word] => Some(Way::named(word).map_or((Some(word), Way::Plain), |way| (None, way))),
        [path, way] => Some((Some(path), Way::named(way)?)),
        _ => None,
    }
}

/// What one wants to see from a place and at an hour, if there are numbers for these.
fn wish<'a>(data: &'a str, cell: &'a str, from: &[&str]) -> Result<Wish<'a>> {
    let from: Vec<f32> = from
        .iter()
        .map(|number| number.parse().with_context(|| format!("{number} is no number")))
        .collect::<Result<_>>()?;
    Ok(Wish { data: data.as_ref(), cell, from: from.first_chunk().copied(), hour: from.get(5).copied() })
}
