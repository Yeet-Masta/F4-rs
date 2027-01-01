//! What saves say about people, quests and everything else but objects and actors, against real saves and the game's own
//! functions that load them.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

use f4_formats::save::{Kind, Save};
use f4_forms::FormId;
use f4_save::{ChangedForm, FormNumbers, Part, PartContents, Reader, Writer};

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

fn form_numbers(save: &Save<'_>) -> FormNumbers {
    FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect())
}

#[test]
#[ignore = "needs saves of the game"]
fn forms_are_read_and_written_again() {
    let mut counts = BTreeMap::<Kind, usize>::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = form_numbers(&save);
        for form in &save.changed_forms {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let read = ChangedForm::read(form.kind, id, form.changes, reader)
                .unwrap_or_else(|error| panic!("{} {id:?} with {:#x}: {error}", form.kind, form.changes));
            let mut writer = Writer::new(&mut numbers);
            read.write(&mut writer);
            assert!(writer.finish() == *contents, "other bytes for {} {id:?} with {:#x}", form.kind, form.changes);
            *counts.entry(form.kind).or_default() += 1;
        }
    }
    println!("{counts:?}");
    for (tag, least) in [(b"QUST", 100), (b"NPC_", 100), (b"SCEN", 20), (b"CELL", 10), (b"FACT", 5), (b"FLST", 10)] {
        let kind = Kind::from_tag(f4_formats::plugin::Tag(*tag)).unwrap();
        assert!(counts[&kind] >= least, "only {} of {kind}", counts[&kind]);
    }
}

#[test]
#[ignore = "needs saves of the game"]
fn parts_are_read_and_written_again() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = form_numbers(&save);
        let mut count = 0;
        for part in save.first.iter().chain(&save.second).chain(&save.third) {
            let kind = Part::from_number(part.number).unwrap();
            let read = PartContents::read(kind, Reader::new(part.contents, &numbers, save.layout))
                .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            assert_eq!(read.part(), kind);
            let mut writer = Writer::new(&mut numbers);
            read.write(&mut writer);
            assert!(writer.finish() == part.contents, "other bytes for {kind:?}");
            count += 1;
        }
        assert_eq!(count, Part::ALL.len());
    }
}
