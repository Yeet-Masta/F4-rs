//! Controllers out of real saves.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

use f4_formats::{plugin::Tag, save::Save};
use f4_forms::FormId;
use f4_save::{ChangedActor, FormNumbers, Reader, ReferenceChanges, actor::OnlyActor};

pub fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

#[test]
#[ignore = "needs saves of the game"]
fn survey() {
    let mut kinds = BTreeMap::<Vec<u32>, usize>::new();
    let mut shown = BTreeMap::<Vec<u32>, usize>::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        for form in &save.changed_forms {
            if form.kind.tag() != Tag(*b"ACHR") {
                continue;
            }
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let changes = ReferenceChanges::from_bits_retain(form.changes);
            let actor = ChangedActor::read(id, changes, Reader::new(&contents, &numbers, form.layout)).unwrap();
            if let Some(OnlyActor::Moving { unread, .. }) = actor.actor {
                let word = |at: usize| u32::from_le_bytes(unread[at..at + 4].try_into().unwrap());
                let mut key = vec![word(0)];
                if word(0) == 0 {
                    key.push(word(4));
                    if word(4) == 0 {
                        key.push(word(8));
                        key.extend(unread[12..19].iter().map(|&b| b as u32));
                        key.push(word(19));
                    }
                }
                *kinds.entry(key.clone()).or_default() += 1;
                let n = shown.entry(key.clone()).or_default();
                *n += 1;
                if *n <= 3 {
                    println!("{key:?} {} {:02x?}", unread.len(), &unread[..unread.len().min(220)]);
                }
            }
        }
    }
    println!("{kinds:#?}");
}

/// Notes what would be saved.
#[derive(Clone, Debug, Default)]
pub struct Tape {
    flags: Vec<u8>,
}

impl Tape {
    /// All flags, in their order.
    pub fn flags(&self) -> &[u8] {
        &self.flags
    }
}

impl f4_navigation::walk::saved::Archive for Tape {
    fn version(&self) -> u32 {
        68
    }

    fn number(&mut self, _: &mut f32) {}

    fn whole(&mut self, _: &mut u32) {}

    fn flag(&mut self, value: &mut bool) {
        self.flags.push((*value).into());
    }
}
