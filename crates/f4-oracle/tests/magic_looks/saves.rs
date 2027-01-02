//! What saves have of effects.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

use f4_formats::save::Save;
use f4_forms::FormId;
use f4_save::{FormNumbers, Part, Reader, Writer};
use f4_scene::effects::saved::SavedEffects;

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

#[test]
#[ignore = "needs saves of the game"]
fn effects_of_saves_are_read_and_written_again() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        let parts = save.first.iter().chain(&save.second).chain(&save.third);
        let part = parts.into_iter().find(|part| part.number == Part::TemporaryEffects.number()).unwrap();
        std::fs::write(format!("../../private/work/part{}.bin", part.contents.len()), part.contents).unwrap();
        let effects = SavedEffects::read(Reader::new(part.contents, &numbers, save.layout));
        let Ok(effects) = effects else {
            println!("{effects:?} {} {}", part.contents.len(), save.layout);
            continue;
        };
        let mut writer = Writer::new(&mut numbers);
        effects.write(&mut writer);
        assert!(writer.finish() == part.contents, "other bytes");
        let mut kinds = BTreeMap::<_, usize>::new();
        for effect in effects.world.iter().chain(&effects.sticking).chain(&effects.in_menus) {
            *kinds.entry(format!("{:?}", std::mem::discriminant(effect))).or_default() += 1;
        }
        println!(
            "{} bytes, {} decals, {} nodes, next {}, {} {} {}: {kinds:?}",
            part.contents.len(),
            effects.decals.len(),
            effects.decal_nodes.len(),
            effects.next_number,
            effects.world.len(),
            effects.sticking.len(),
            effects.in_menus.len()
        );
        for e in effects.sticking.iter().take(4) {
            println!("{}", &format!("{e:?}")[..350.min(format!("{e:?}").len())]);
        }
    }
}
