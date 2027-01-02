//! Tools for the files of Fallout 4.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod inspect;
mod view;

use std::{
    io::{self, BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};

use self::view::{Options, Wish};

const USAGE: &str = "\
usage: f4 inspect <file> [<path in it>]

  Shows what is in an archive, plugin, mesh, script, material, texture, string table, voice file or
  save, and in smaller files that belong to them.
  With an archive and a path, shows that file of the archive.

       f4 view [<Data folder>] <cell> <picture.bmp> [<x> <y> <z> <heading> <pitch> [<hour>]] [<options>]

  Draws a cell of the game, by its name or number. The camera stands where visitors do, or at a
  place and looks in a direction in degrees: clockwise from north, and down. Outside, it is noon
  or another hour.

       f4 walk [<Data folder>] <cell> [<x> <y> <z> <heading> <pitch> [<hour>]] [<options>]

  Opens a window in the same place. Keys, mouse and gamepad do what they do in the game, with the
  player's own controls and settings: one moves with W, A, S and D, up with Space, down with the
  left Ctrl, and faster with the left Shift. A click on the window lets the mouse turn the view,
  until Escape. T makes time go faster, and one more Escape ends the program.

  Without a Data folder, the game is the one in the current folder, beside this program, or in
  Steam. Both load what the player has chosen: settings, plugins, archives and loose files of
  mods. These options are for other places than the usual ones:

  --settings <folder>   where Fallout4.ini and the files beside it are
  --plugins <folder>    where Plugins.txt is
  --language <name>     the language of texts and voices, such as de

  And this one puts marks of some hits where the camera looks:

  --hits <impact>       the name of an impact, such as BulletConcreteImpact";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = BufWriter::new(io::stdout().lock());
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["inspect", file] => inspect::file(&mut out, file.as_ref()),
        ["inspect", archive, path] => inspect::archived(&mut out, archive.as_ref(), path),
        ["view", ref rest @ ..] => {
            let (hits, rest) = take_hits(rest);
            let (options, rest) = take_options(&rest)?;
            let [cell, picture, ref from @ ..] = rest[..] else { bail!("{USAGE}") };
            view::picture(&mut out, &Wish { hits, ..wish(options, cell, from)? }, picture.as_ref())
        }
        ["walk", ref rest @ ..] => {
            let (hits, rest) = take_hits(rest);
            let (options, rest) = take_options(&rest)?;
            let [cell, ref from @ ..] = rest[..] else { bail!("{USAGE}") };
            view::walk(&mut out, &Wish { hits, ..wish(options, cell, from)? })
        }
        _ => bail!("{USAGE}"),
    };
    match result.and_then(|()| Ok(out.flush()?)) {
        // Whoever reads the output, such as `head`, has seen enough.
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => Ok(()),
        result => result,
    }
}

/// Takes the name of the impact out of the arguments whose marks one wants to see.
fn take_hits<'a>(args: &[&'a str]) -> (Option<&'a str>, Vec<&'a str>) {
    let Some(at) = args.iter().position(|arg| *arg == "--hits") else { return (None, args.to_vec()) };
    // Without a name, it stays and is a mistake.
    let Some(name) = args.get(at + 1) else { return (None, args.to_vec()) };
    (Some(name), [&args[..at], &args[at + 2..]].concat())
}

/// Takes the options out of the arguments, and the `Data` folder if the first of the others is a folder.
fn take_options<'a>(args: &[&'a str]) -> Result<(Options, Vec<&'a str>)> {
    let mut options = Options::default();
    let mut rest = Vec::new();
    let mut args = args.iter().copied();
    while let Some(arg) = args.next() {
        // Coordinates can begin with a minus, but not with two.
        if !arg.starts_with("--") {
            rest.push(arg);
            continue;
        }
        let value = args.next().with_context(|| format!("{arg} needs a value\n\n{USAGE}"))?;
        match arg {
            "--settings" => options.settings = Some(folder(value)?),
            "--plugins" => options.plugins = Some(folder(value)?),
            "--language" => options.language = Some(value.to_owned()),
            _ => bail!("there is no option {arg}\n\n{USAGE}"),
        }
    }
    if rest.first().is_some_and(|first| Path::new(first).is_dir()) {
        options.data = Some(rest.remove(0).into());
    }
    Ok((options, rest))
}

/// A folder that somebody names, which has to be there.
fn folder(name: &str) -> Result<PathBuf> {
    ensure!(Path::new(name).is_dir(), "{name} is no folder");
    Ok(name.into())
}

/// What one wants to see from a place and at an hour, if there are numbers for these.
fn wish<'a>(options: Options, cell: &'a str, from: &[&str]) -> Result<Wish<'a>> {
    ensure!(matches!(from.len(), 0 | 5 | 6), "{USAGE}");
    let from: Vec<f32> = from
        .iter()
        .map(|number| number.parse().with_context(|| format!("{number} is no number")))
        .collect::<Result<_>>()?;
    Ok(Wish { options, cell, from: from.first_chunk().copied(), hour: from.get(5).copied(), hits: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_can_be_anywhere() {
        assert_eq!(take_hits(&["Cell", "--hits", "Name", "-1"]), (Some("Name"), vec!["Cell", "-1"]));
        let (hits, rest) = take_hits(&["Cell", "--hits"]);
        assert_eq!(hits, None);
        assert!(take_options(&rest).is_err());
    }

    #[test]
    fn options_can_be_anywhere() {
        let here = env!("CARGO_MANIFEST_DIR");
        let (options, rest) = take_options(&["--language", "de", here, "Cell", "-1", "--plugins", here, "2"]).unwrap();
        assert_eq!(rest, ["Cell", "-1", "2"]);
        let folder = Some(Path::new(here));
        assert_eq!((options.data.as_deref(), options.plugins.as_deref()), (folder, folder));
        assert_eq!((options.settings, options.language.as_deref()), (None, Some("de")));

        let (options, rest) = take_options(&["Cell", here]).unwrap();
        assert_eq!((options.data, &rest[..]), (None, &["Cell", here][..]));
        for (args, problem) in [
            (&["--plugins"][..], "--plugins needs a value"),
            (&["--mods", "x"], "there is no option --mods"),
            (&["--settings", "/gone/gone"], "/gone/gone is no folder"),
        ] {
            assert!(take_options(args).unwrap_err().to_string().starts_with(problem));
        }
    }
}
