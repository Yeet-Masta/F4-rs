//! What saves say about scripts, against real saves and the game's own machine.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use f4_formats::save::Save;
use f4_forms::FormId;
use f4_save::{FormNumbers, Part, Reader, Writer, scripts::Scripts};

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// The part of a save about scripts, and the numbers of its forms.
fn script_part<'a>(save: &Save<'a>) -> (&'a [u8], FormNumbers) {
    let part = save.third.iter().find(|part| part.number == Part::Scripts as u32).unwrap();
    (part.contents, FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect()))
}

#[test]
#[ignore = "needs saves of the game"]
fn scripts_are_read_and_written_again() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let (contents, mut numbers) = script_part(&save);
        let scripts = Scripts::read(Reader::new(contents, &numbers, save.layout)).unwrap();
        let mut writer = Writer::new(&mut numbers);
        scripts.write(&mut writer);
        assert!(writer.finish() == contents, "other bytes than in the file");

        let (machine, waiting) = (&scripts.machine, &scripts.waiting);
        println!(
            "{} bytes: {} texts, {} classes, {} types of structs, {} objects, {} structs, {} arrays, {} stacks, {} \
             relays, {} timers, {} registrations for hits",
            contents.len(),
            machine.texts.0.len(),
            machine.classes.len(),
            machine.struct_types.len(),
            machine.objects.len(),
            machine.structs.len(),
            machine.arrays.len(),
            machine.stacks.len(),
            machine.relays.0.len(),
            waiting.timers.0.len() + waiting.game_timers.0.len(),
            waiting.hits.0.len(),
        );
    }
}
