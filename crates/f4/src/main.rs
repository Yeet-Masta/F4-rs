//! Tools for the files of Fallout 4.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod inspect;
mod play;
mod view;

use std::{
    io::{self, BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};

use self::{
    play::Way,
    view::{Guest, Lost, Options, Script, Start, Wish},
};

const USAGE: &str = "\
usage: f4 inspect <file> [<path in it>]

  Shows what is in an archive, plugin, mesh, script, material, texture, string table, voice file or
  save, and in smaller files that belong to them.
  With an archive and a path, shows that file of the archive.

       f4 play <file> [<path in it>] [around|away|echo|radio]

  Plays a sound or a spoken line, on disk or in an archive: as it is, or so that it goes around the
  listener, goes far away and comes back, is in a large hall, or comes from an old radio.

       f4 view [<Data folder>] <cell> <picture.bmp> [<x> <y> <z> <heading> <pitch> [<hour>]]
               [with <who> <animation> [<seconds>] [without <bone> [<distance>]]] [<options>]

  Draws a cell of the game, by its name or number. The camera stands where visitors do, or at a
  place and looks in a direction in degrees: clockwise from north, and down. Outside, it is noon
  or another hour.
  With somebody, a person, a race or a thing that moves, by name or number, stands before the
  camera. The animation is a name without its folders, such as WalkForward, and the seconds say
  how long it has played. They can have lost a limb, which is shown beside them: it is cut at a
  bone such as LArm_ForeArm1, where the body allows it next to a distance along that bone.

       f4 walk [<Data folder>] <cell> [<x> <y> <z> <heading> <pitch> [<hour>]]
               [with <who> <animation> [without <bone> [<distance>]]] [<options>]

  Opens a window in the same place. Keys, mouse and gamepad do what they do in the game, with the
  player's own controls and settings: one walks with W, A, S and D, and faster with the left
  Shift. E goes through the door before one. G lets one fly through walls, up with Space and down
  with the left Ctrl, until it is pressed again. A click on the window lets the mouse turn the
  view, until Escape. T makes time go faster, and one more Escape ends the program.

       f4 walk ... by <list of keys> <folder for pictures>

  Does the same without a window, as a file says, and tells how long the pictures took. Its lines
  are such as `hold 2.5 W Shift`, `look 90 0`, `mouse 100 -20`, `picture street`
  and `type getcurrenttime`, which types a line into the console and says what that prints.

  Without a Data folder, the game is the one in the current folder, beside this program, or in
  Steam. Both load what the player has chosen: settings, plugins, archives and loose files of
  mods. These options are for other places than the usual ones:

  --settings <folder>   where Fallout4.ini and the files beside it are
  --plugins <folder>    where Plugins.txt is
  --language <name>     the language of texts and voices, such as de

  And these are for other beginnings:

  --save <file>         goes on from a save of the game, which takes the place of <cell>. People,
                        quests and what one carries are not as in the save yet. Nothing is written
  --hits <impact>       puts marks of some hits where the camera looks. An impact is, for example,
                        BulletConcreteImpact";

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
        ["view", ref rest @ ..] => {
            let (begin, rest) = begin(rest)?;
            let [picture, ref rest @ ..] = rest[..] else { bail!("{USAGE}") };
            view::picture(&mut out, &wish(begin, rest)?, picture.as_ref())
        }
        ["walk", ref rest @ ..] => {
            let (script, rest) = take_script(rest)?;
            let (begin, rest) = begin(&rest)?;
            let wish = wish(begin, &rest)?;
            match script {
                Some(script) => view::follow(&mut out, &wish, &script),
                None => view::walk(&mut out, &wish),
            }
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

/// Takes out of the arguments with what a game begins: the options, and then the cell, unless there is a save. The rest
/// of what one wants to see is still missing in it.
fn begin<'a>(args: &[&'a str]) -> Result<(Wish<'a>, Vec<&'a str>)> {
    let (hits, rest) = take_option(args, "--hits");
    let (save, rest) = take_option(&rest, "--save");
    let (options, mut rest) = take_options(&rest)?;
    let start = match save {
        Some(file) => Start::Save(file.as_ref()),
        None if rest.is_empty() => bail!("{USAGE}"),
        None => Start::Cell(rest.remove(0)),
    };
    Ok((Wish { options, start, from: None, hour: None, guest: None, hits }, rest))
}

/// Takes an option with its value out of the arguments, if it is there.
fn take_option<'a>(args: &[&'a str], name: &str) -> (Option<&'a str>, Vec<&'a str>) {
    let Some(at) = args.iter().position(|arg| *arg == name) else { return (None, args.to_vec()) };
    // Without a value, it stays and is a mistake.
    let Some(value) = args.get(at + 1) else { return (None, args.to_vec()) };
    (Some(value), [&args[..at], &args[at + 2..]].concat())
}

/// Takes the list of keys and the folder for pictures from the end of the arguments, if the word `by` is before them.
fn take_script<'a>(args: &[&'a str]) -> Result<(Option<Script<'a>>, Vec<&'a str>)> {
    let [ref rest @ .., "by", keys, pictures] = *args else { return Ok((None, args.to_vec())) };
    folder(pictures)?;
    Ok((Some(Script { keys: keys.as_ref(), pictures: pictures.as_ref() }), rest.to_vec()))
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

/// Adds what else one wants to see: from a place and at an hour, if there are numbers for these, and with somebody, if
/// the word `with` says so.
fn wish<'a>(begin: Wish<'a>, rest: &[&'a str]) -> Result<Wish<'a>> {
    let with = rest.iter().position(|&word| word == "with");
    let (from, guest) = rest.split_at(with.unwrap_or(rest.len()));
    let from = from.iter().map(|word| number(word)).collect::<Result<Vec<_>>>()?;
    let without = guest.iter().position(|&word| word == "without");
    let (guest, lost) = guest.split_at(without.unwrap_or(guest.len()));
    let lost = match *lost {
        [] => None,
        [_, bone] => Some(Lost { bone, offset: 0.0 }),
        [_, bone, offset] => Some(Lost { bone, offset: number(offset)? }),
        _ => bail!("{USAGE}"),
    };
    let guest = match *guest {
        [] => None,
        [_, who, animation] => Some(Guest { who, animation, seconds: 0.0, lost }),
        [_, who, animation, seconds] => Some(Guest { who, animation, seconds: number(seconds)?, lost }),
        _ => bail!("{USAGE}"),
    };
    ensure!(matches!(from.len(), 0 | 5 | 6), "{USAGE}");
    Ok(Wish { from: from.first_chunk().copied(), hour: from.get(5).copied(), guest, ..begin })
}

fn number(word: &str) -> Result<f32> {
    word.parse().with_context(|| format!("{word} is no number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_begins_in_a_cell_or_with_a_save() {
        let (wish, rest) = begin(&["Cell", "--hits", "Name", "-1"]).unwrap();
        assert_eq!((wish.start, wish.hits, rest), (Start::Cell("Cell"), Some("Name"), vec!["-1"]));
        let (wish, rest) = begin(&["picture.bmp", "--save", "1.fos", "2"]).unwrap();
        assert_eq!((wish.start, wish.hits, rest), (Start::Save("1.fos".as_ref()), None, vec!["picture.bmp", "2"]));
        for wrong in [&[][..], &["Cell", "--hits"], &["Cell", "--save"]] {
            assert!(begin(wrong).is_err(), "{wrong:?}");
        }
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

    #[test]
    fn somebody_comes_after_the_place() {
        let wish = |rest: &[&'static str]| {
            let Wish { from, hour, guest, .. } = wish(begin(&["cell"]).ok()?.0, rest).ok()?;
            Some((from, hour, guest))
        };
        let dog = |seconds| Some(Guest { who: "Dogmeat", animation: "Idle", seconds, lost: None });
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
