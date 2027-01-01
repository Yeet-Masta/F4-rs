//! Tools for the files of Fallout 4.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod inspect;
mod view;

use std::io::{self, BufWriter, ErrorKind, Write};

use anyhow::{Context, Result, bail};

use self::view::{Guest, Wish};

const USAGE: &str = "\
usage: f4 inspect <file> [<path in it>]

  Shows what is in an archive, plugin, mesh, script, material, texture, string table, voice file or
  save, and in smaller files that belong to them.
  With an archive and a path, shows that file of the archive.

       f4 view <Data folder> <cell> <picture.bmp> [<x> <y> <z> <heading> <pitch> [<hour>]]
               [with <who> <animation> [<seconds>]]

  Draws a cell of the game, by its name or number. The camera stands where visitors do, or at a
  place and looks in a direction in degrees: clockwise from north, and down. Outside, it is noon
  or another hour.
  With somebody, a person, a race or a thing that moves, by name or number, stands before the
  camera. The animation is a name without its folders, such as WalkForward, and the seconds say
  how long it has played.

       f4 walk <Data folder> <cell> [<x> <y> <z> <heading> <pitch> [<hour>]]
               [with <who> <animation>]

  Opens a window in the same place. One moves with W, A, S and D, up and down with E and Q, and
  faster with Shift. A click on the window lets the mouse turn the view, until Escape. T makes
  time go faster, and one more Escape ends the program.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = BufWriter::new(io::stdout().lock());
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inspect", file] => inspect::file(&mut out, file.as_ref()),
        ["inspect", archive, path] => inspect::archived(&mut out, archive.as_ref(), path),
        ["view", data, cell, picture, ref rest @ ..] => {
            view::picture(&mut out, &wish(data, cell, rest)?, picture.as_ref())
        }
        ["walk", data, cell, ref rest @ ..] => view::walk(&mut out, &wish(data, cell, rest)?),
        _ => bail!("{USAGE}"),
    };
    match result.and_then(|()| Ok(out.flush()?)) {
        // Whoever reads the output, such as `head`, has seen enough.
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => Ok(()),
        result => result,
    }
}

/// What one wants to see: from a place and at an hour, if there are numbers for these, and with somebody, if the word
/// `with` says so.
fn wish<'a>(data: &'a str, cell: &'a str, rest: &[&'a str]) -> Result<Wish<'a>> {
    let with = rest.iter().position(|&word| word == "with");
    let (from, guest) = rest.split_at(with.unwrap_or(rest.len()));
    let from = from.iter().map(|word| number(word)).collect::<Result<Vec<_>>>()?;
    let guest = match *guest {
        [] => None,
        [_, who, animation] => Some(Guest { who, animation, seconds: 0.0 }),
        [_, who, animation, seconds] => Some(Guest { who, animation, seconds: number(seconds)? }),
        _ => bail!("{USAGE}"),
    };
    if !matches!(from.len(), 0 | 5 | 6) {
        bail!("{USAGE}");
    }
    Ok(Wish { data: data.as_ref(), cell, from: from.first_chunk().copied(), hour: from.get(5).copied(), guest })
}

fn number(word: &str) -> Result<f32> {
    word.parse().with_context(|| format!("{word} is no number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_comes_after_the_place() {
        let wish = |rest: &[&'static str]| {
            let Wish { from, hour, guest, .. } = wish("Data", "cell", rest).ok()?;
            Some((from, hour, guest))
        };
        let dog = |seconds| Some(Guest { who: "Dogmeat", animation: "Idle", seconds });
        let place = Some([1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(wish(&[]), Some((None, None, None)));
        assert_eq!(wish(&["with", "Dogmeat", "Idle"]), Some((None, None, dog(0.0))));
        assert_eq!(wish(&["1", "2", "3", "4", "5", "with", "Dogmeat", "Idle", "0.5"]), Some((place, None, dog(0.5))));
        assert_eq!(wish(&["1", "2", "3", "4", "5", "6"]), Some((place, Some(6.0), None)));
        for wrong in [&["1"][..], &["with", "Dogmeat"], &["with", "Dogmeat", "Idle", "soon"], &["with"]] {
            assert_eq!(wish(wrong), None, "{wrong:?}");
        }
    }
}
