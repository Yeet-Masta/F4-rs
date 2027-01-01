//! Saves that the original made, against its own functions that load them.
//!
//! The game's code gets a file in memory: only the functions between it and the file system are replaced, and those
//! at the other end, which would give what was read to the running game.

use std::{
    env,
    ffi::{CStr, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    ptr, slice,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_formats::{
    plugin::Tag,
    save::{self, ChangedForm, Contents, Kind, Save},
};
use f4_forms::FormId;
use f4_oracle::{
    game::{self, Game, game},
    shading::Memory,
};
use f4_save::{ActorChanges, FormNumbers, Group, ObjectChanges, Part, Reader, ReferenceChanges, Writer};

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

/// Reads what a changed form is a change of, as the code for the contents of saves does.
fn form_of(changed: &ChangedForm<'_>, numbers: &FormNumbers) -> FormId {
    Reader::new(&changed.form, numbers, changed.layout).form().unwrap()
}

fn form_numbers(numbers: &[u32]) -> FormNumbers {
    FormNumbers::new(numbers.iter().copied().map(FormId).collect())
}

#[test]
#[ignore = "needs saves of the game"]
fn saves_are_read_and_written_again() {
    let (mut versions, mut small_plugins, mut compressed) = (Vec::new(), 0, 0);
    for data in saves() {
        let save = Save::read(&data).unwrap();
        // Not with `assert_eq`, which would print both.
        assert!(save.write().unwrap() == data, "other bytes than in the file");

        versions.push(save.game_version.to_vec());
        small_plugins = small_plugins.max(save.small_plugins.len());
        for form in &save.changed_forms {
            form.unpack().unwrap();
            compressed += usize::from(matches!(form.contents, Contents::Packed { .. }));
        }
        println!("{} changed forms, {} numbers of forms", save.changed_forms.len(), save.form_numbers.len());
    }
    for version in [&b"1.10.163.0"[..], b"1.10.984.0"] {
        assert!(versions.iter().any(|found| found == version), "no save of {}", version.escape_ascii());
    }
    assert!(small_plugins > 255, "no save with more small plugins than a byte can count");
    assert!(compressed > 10_000, "only {compressed} compressed forms");
}

#[test]
#[ignore = "needs saves of the game"]
fn what_saves_have_is_known_to_the_crate_for_them() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let groups = [(Group::First, &save.first), (Group::Second, &save.second), (Group::Third, &save.third)];
        let parts: Vec<_> = groups
            .into_iter()
            .flat_map(|(group, list)| list.iter().map(move |part| (group, part.number)))
            .map(|(group, number)| {
                let part = Part::from_number(number).unwrap_or_else(|| panic!("part {number} is not known"));
                assert_eq!(part.group(), group, "{part:?}");
                part
            })
            .collect();
        assert_eq!(parts, Part::ALL);

        let numbers = form_numbers(&save.form_numbers);
        for form in &save.changed_forms {
            assert_ne!(form_of(form, &numbers), FormId(0), "changes of no form");
        }
    }
}

/// A file that the game reads from memory. The game's own object for a file is never made.
struct File<'a> {
    data: &'a [u8],
    position: usize,
}

/// What the game's code gave away while it read a save.
#[derive(Default)]
struct Given {
    /// The editor's names of races.
    races: Vec<Vec<u8>>,
    /// File names of plugins.
    plugins: Vec<Vec<u8>>,
    /// The numbers of parts, with the contents if they are read into memory first.
    parts: Vec<(u32, Option<Vec<u8>>)>,
}

static GIVEN: Mutex<Given> = Mutex::new(Given { races: Vec::new(), plugins: Vec::new(), parts: Vec::new() });

fn given() -> MutexGuard<'static, Given> {
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stands for `BGSSaveLoadFile::Read`.
unsafe extern "win64" fn read(file: *mut File<'_>, to: *mut u8, size: u64) -> u64 {
    // SAFETY: the test gives the game a `File`, and the game has room for as much as it asks for.
    unsafe {
        let file = &mut *file;
        let left = &file.data[file.position..];
        let size = left.len().min(size as usize);
        if size > 0 {
            to.copy_from_nonoverlapping(left.as_ptr(), size);
        }
        file.position += size;
        size as u64
    }
}

/// Stands for `BGSSaveLoadFile::GetFilePosition`.
unsafe extern "win64" fn position(file: *const File<'_>) -> u32 {
    // SAFETY: the test gives the game a `File`.
    unsafe { (*file).position as u32 }
}

/// Stands for `BGSSaveLoadFile::SeekSet`.
unsafe extern "win64" fn seek(file: *mut File<'_>, position: u32) {
    // SAFETY: the test gives the game a `File`.
    unsafe { (*file).position = position as usize };
}

/// Stands for `TESForm::GetFormByEditorID`. There are no forms.
unsafe extern "win64" fn find_race(name: *const c_char) -> *const c_void {
    // SAFETY: the game gives text that ends with a zero byte.
    given().races.push(unsafe { CStr::from_ptr(name) }.to_bytes().to_vec());
    ptr::null()
}

/// Stands for `TESDataHandler::GetListFile`, and finds every plugin. Nothing looks into it.
unsafe extern "win64" fn find_plugin(_: *const c_void, name: *const c_char) -> *const c_void {
    // SAFETY: the game gives text that ends with a zero byte.
    given().plugins.push(unsafe { CStr::from_ptr(name) }.to_bytes().to_vec());
    ptr::dangling()
}

/// Stands for `TESFile::IsCompiledFile`.
unsafe extern "win64" fn is_loaded(_: *const c_void) -> bool {
    true
}

/// Stands for `TESFile::AdjustFormIDFileIndex`, as if each plugin had the same place as in the save.
unsafe extern "win64" fn stay(_: *const c_void, _: *mut u32) {}

/// Stands for `BGSSaveLoadFile::Write`.
unsafe extern "win64" fn write(file: *mut Vec<u8>, from: *const u8, size: u64) -> u64 {
    // SAFETY: the test gives the game a vector to write into, and the game gives as much as it says.
    unsafe { (*file).extend_from_slice(slice::from_raw_parts(from, size as usize)) };
    size
}

/// Stands for `SaveGameWarning`, which writes into a log.
unsafe extern "win64" fn ignore_warning(_: *const c_char) {}

/// Stands for the overload of `BGSSaveLoadGlobalData::LoadGlobalData` that gives contents to who they are for.
unsafe extern "win64" fn take_part(kind: u32, buffer: *const Memory) -> bool {
    // SAFETY: the game gives a `BGSLoadGameBuffer`, which has a pointer to the contents, and their size.
    let contents = unsafe { contents_of(buffer.cast()) };
    given().parts.push((kind, Some(contents)));
    true
}

/// Stands for `BSInputEnableManager::LoadGame`, which reads the file itself.
unsafe extern "win64" fn take_input_layers(_: *const c_void, _: *const c_void) -> bool {
    given().parts.push((Part::InputLayers.number(), None));
    true
}

/// Stands for `GameVM::LoadGame`, which reads the file itself.
unsafe extern "win64" fn take_scripts(_: *const c_void, _: *const c_void) {
    given().parts.push((Part::Scripts.number(), None));
}

/// What a `BGSLoadGameBuffer` has.
///
/// # Safety
///
/// It must be one that the game filled.
unsafe fn contents_of(buffer: *const u8) -> Vec<u8> {
    // SAFETY: the caller vouches for the object. It may not have memory if it is empty.
    unsafe {
        let start = buffer.add(8).cast::<*const u8>().read();
        let size = buffer.add(0x20).cast::<u32>().read() as usize;
        if size == 0 { Vec::new() } else { slice::from_raw_parts(start, size).to_vec() }
    }
}

/// The game, with an object for the save that it loads.
struct Loader {
    game: MutexGuard<'static, Game>,
    /// The `BGSSaveLoadGame`.
    save: Box<Memory>,
}

impl Loader {
    /// Where a `BGSSaveLoadGame` has the numbers of worlds, and those of forms.
    const WORLDS: usize = 0x30;
    const FORMS: usize = 0x2b8;
    /// Where it has the version of the layout.
    const LAYOUT: usize = 0x364;

    fn new() -> Self {
        /// `pSaveLoadGame`.
        const SAVE: usize = 0x1_45a7_3360;

        let mut game = game();
        let save = Memory::new();
        *given() = Given::default();
        // SAFETY: each stand-in has the signature of what it stands for. The constructor fills an object that is large
        // enough, and the functions for the kinds of forms need none.
        unsafe {
            game.replace(0x1_40cd_a3e0, read as *const c_void);
            game.replace(0x1_40cd_a4c0, position as *const c_void);
            game.replace(0x1_40cd_a530, seek as *const c_void);
            game.replace(0x1_4015_2eb0, find_race as *const c_void);
            game.replace(0x1_4011_5390, find_plugin as *const c_void);
            game.replace(0x1_4013_0540, is_loaded as *const c_void);
            game.replace(0x1_4013_1fa0, stay as *const c_void);
            game.replace(0x1_40cd_a410, write as *const c_void);
            game.replace(0x1_40cd_9da0, ignore_warning as *const c_void);
            game.replace(0x1_40ce_4c90, take_part as *const c_void);
            game.replace(0x1_41b2_12f0, take_input_layers as *const c_void);
            game.replace(0x1_4137_3c50, take_scripts as *const c_void);
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40cd_b990)(&raw const *save);
            game.global::<*const Memory>(SAVE).write(&raw const *save);
            game.function::<unsafe extern "win64" fn()>(0x1_40cf_f5f0)();
        }
        Self { game, save }
    }

    /// Calls a function of the game with an object and a file.
    ///
    /// # Safety
    ///
    /// The function at `address` must take these two and nothing else.
    unsafe fn load(&self, address: usize, object: usize, file: &mut File<'_>) {
        // SAFETY: the caller vouches for the function.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, *mut File<'_>)>(address)(object, file) };
    }

    /// Says which plugins of a save are there, and which small ones. The game must not change the lists afterwards, so
    /// it is not to read a list of plugins.
    fn set_plugins(&mut self, plugins: &[bool], small_plugins: &[bool]) {
        for (offset, list) in [(0, plugins), (0x18, small_plugins)] {
            // Nothing looks into the plugins, only whether there is one.
            let list: Vec<usize> = list.iter().map(|&is_there| is_there.into()).collect();
            self.save.set(offset + 0x10, list.len() as u32);
            self.save.set(offset, list.leak().as_ptr());
        }
    }

    /// Lets the game read which forms a save has in its list, or which worlds.
    fn load_numbers(&self, offset: usize, file: &mut File<'_>) {
        // SAFETY: `BGSSaveLoadFormIDMap::Load`, for one of the two that the save has.
        unsafe { self.load(0x1_40cd_b4d0, self.save.address() + offset, file) };
    }

    /// Which form the game takes three bytes for.
    fn decode(&self, code: [u8; 3]) -> u32 {
        // SAFETY: `BGSNumericIDIndex::GetNumericID`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*const u8) -> u32>(0x1_40cf_f490)(code.as_ptr()) }
    }

    /// Which form the game reads from the contents of a save.
    fn read_form(&self, code: [u8; 3]) -> u32 {
        let mut buffer = Memory::new();
        buffer.set(8, code.as_ptr());
        let mut form = 0;
        // SAFETY: `BGSLoadGameBuffer::LoadFormID`, for a buffer with three bytes at its beginning.
        unsafe {
            type ReadForm = unsafe extern "win64" fn(*const Memory, *mut u32) -> bool;
            self.game.function::<ReadForm>(0x1_40d0_6bc0)(&raw const *buffer, &raw mut form);
        }
        form
    }

    /// The three bytes that the game writes for a form.
    fn encode(&self, form: u32) -> [u8; 3] {
        let mut code = [0; 3];
        // SAFETY: `BGSNumericIDIndex::SetNumericID`, which writes three bytes.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut u8, u32)>(0x1_40cf_f4e0)(code.as_mut_ptr(), form) };
        code
    }

    /// The name of the type of record that the game has for the lower bits of the byte with the kind.
    fn kind(&self, number: u8) -> Option<String> {
        // SAFETY: `BGSSaveLoadFormInfo::GetFormType`, which reads one byte.
        let form = unsafe { self.game.function::<unsafe extern "win64" fn(*const u8) -> u32>(0x1_40cf_f550)(&number) };
        (form != 0).then(|| self.type_name(form))
    }

    /// What the game calls a type of form, by the number that it has for it while it runs.
    fn type_name(&self, form: u32) -> String {
        /// `formEnumString`, whose entries have the name in second place.
        const NAMES: usize = 0x1_436d_67d8 - 8;

        // SAFETY: the table has an entry for each type, with text that ends with a zero byte.
        unsafe { game::text(self.game.global::<[*const u8; 3]>(NAMES).add(form as usize).read()[1]) }
    }

    /// Lets the game read `count` parts.
    fn load_parts(&self, count: usize, file: &mut File<'_>) -> Vec<(u32, Option<Vec<u8>>)> {
        // SAFETY: the overload of `BGSSaveLoadGlobalData::LoadGlobalData` that takes a file and a count.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut File<'_>, u32)>(0x1_40ce_4b20)(file, count as u32);
        }
        std::mem::take(&mut given().parts)
    }
}

/// What the game should give away for a list of parts.
fn expected_parts(list: &[save::Part<'_>]) -> Vec<(u32, Option<Vec<u8>>)> {
    let reads_the_file = [Part::InputLayers.number(), Part::Scripts.number()];
    list.iter()
        .map(|part| (part.number, (!reads_the_file.contains(&part.number)).then(|| part.contents.to_vec())))
        .collect()
}

#[test]
#[ignore = "needs the game's executable and saves"]
fn the_game_reads_the_same_header_and_plugins() {
    /// Where a `BGSSaveLoadFileEntry` has its texts.
    const TEXTS: [usize; 3] = [0x08, 0x18, 0x20];

    let mut loader = Loader::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let (header, picture) = (&save.header, &save.picture);
        let mut file = File { data: &data, position: 0 };
        let entry = Memory::new();
        // SAFETY: `BGSSaveLoadHeader::LoadHeaderData`, whose arguments are in this order.
        unsafe {
            type LoadHeader = unsafe extern "win64" fn(*mut File<'_>, *const Memory);
            loader.game.function::<LoadHeader>(0x1_40ce_9160)(&raw mut file, &raw const *entry);
        }
        assert!(!entry.get::<bool>(0x65), "the game finds the save corrupt");
        let texts = TEXTS.map(|offset| {
            let text: *const c_char = entry.get(offset);
            // SAFETY: the game puts a text there, or nothing for an empty one.
            if text.is_null() { b"" } else { unsafe { CStr::from_ptr(text) }.to_bytes() }
        });
        assert!(texts == [header.name, header.place, header.play_time], "other texts");
        assert!(given().races.drain(..).eq([header.race]), "another race");
        assert_eq!(entry.get::<[u32; 3]>(0x30), [header.version, header.number, header.level]);
        assert_eq!(entry.get::<[f32; 2]>(0x3c), [header.experience, header.needed_experience]);
        assert_eq!(entry.get::<[u32; 2]>(0x44), [picture.width, picture.height]);
        assert_eq!(entry.get::<u64>(0x58), header.time);

        // The game skips the picture, and reads the layout and the version by themselves.
        let start = entry.get::<u32>(0x4c) as usize;
        assert!(data[start..].starts_with(picture.pixels), "the picture is somewhere else");
        file.position = start + picture.pixels.len() + 1 + 2 + save.game_version.len();
        loader.save.set(Loader::LAYOUT, save.layout);
        // SAFETY: `BGSSaveLoadGame::LoadPluginList`. As all plugins are found, it does not use the list of missing ones.
        let found_all = unsafe {
            type LoadPlugins = unsafe extern "win64" fn(*const Memory, *mut File<'_>, *const c_void) -> bool;
            let load: LoadPlugins = loader.game.function(0x1_40cd_f6d0);
            load(&raw const *loader.save, &raw mut file, ptr::null())
        };
        assert!(found_all);
        assert!(given().plugins.drain(..).eq(save.plugins.iter().chain(&save.small_plugins).copied()), "other plugins");
    }
}

/// A `BGSLoadFormBuffer` of the game: the contents of a changed form, and behind them what the file says about it.
struct FormBuffer(Box<Memory>);

impl FormBuffer {
    /// Where the `BGSLoadFormData` is.
    const ABOUT: usize = 0x28;

    fn new() -> Self {
        Self(Memory::new())
    }

    /// Lets the game read a changed form, and compares all of it.
    fn check(&self, loader: &Loader, file: &mut File<'_>, form: &ChangedForm<'_>, numbers: &FormNumbers) {
        // SAFETY: `BGSLoadFormData::LoadHeader` and `BGSLoadFormBuffer::LoadDataFromFile`.
        let contents = unsafe {
            loader.load(0x1_40d0_6370, self.0.address() + Self::ABOUT, file);
            loader.load(0x1_40d0_6530, self.0.address(), file);
            contents_of(ptr::from_ref(&*self.0).cast())
        };
        let about = |offset| self.0.get::<u32>(Self::ABOUT + offset);
        let [kind, layout] = self.0.get::<[u8; 2]>(Self::ABOUT + 0x22);
        assert_eq!(about(0), form_of(form, numbers).0);
        assert_eq!(about(0x18), form.changes);
        assert_eq!(kind & 0x3f, form.kind.number());
        assert_eq!(layout, form.layout);
        assert!(contents == *form.unpack().unwrap(), "other contents of {:02x?}", form.form);
    }
}

#[test]
#[ignore = "needs the game's executable and saves"]
fn the_game_reads_the_same_contents() {
    let mut loader = Loader::new();
    let buffer = FormBuffer::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        // The game reads the lists of numbers first. Behind them is the history, which is the last thing in the file.
        let size_of_history = 8 + save.history.iter().map(|note| 2 + note.len()).sum::<usize>();
        let numbers = size_of_numbers(&save.form_numbers) + size_of_numbers(&save.world_numbers);
        let mut file = File { data: &data, position: data.len() - size_of_history - numbers };
        loader.set_plugins(&vec![true; save.plugins.len()], &vec![true; save.small_plugins.len()]);
        loader.load_numbers(Loader::FORMS, &mut file);
        loader.load_numbers(Loader::WORLDS, &mut file);
        check_history(&loader, &mut file, &save);
        assert_eq!(file.position, data.len());

        // All else is in one piece, which ends where the numbers begin.
        let parts = [&save.first, &save.second, &save.third].map(|list| list.iter().map(size_of_part).sum::<usize>());
        let changed_forms: usize = save.changed_forms.iter().map(size_of_form).sum();
        let end = data.len() - size_of_history - numbers;
        file.position = end - parts.iter().sum::<usize>() - changed_forms;
        assert!(loader.load_parts(save.first.len(), &mut file) == expected_parts(&save.first));
        assert!(loader.load_parts(save.second.len(), &mut file) == expected_parts(&save.second));
        let numbers = form_numbers(&save.form_numbers);
        for form in &save.changed_forms {
            buffer.check(&loader, &mut file, form, &numbers);
        }
        assert!(loader.load_parts(save.third.len(), &mut file) == expected_parts(&save.third));
        assert_eq!(file.position, end);
    }
}

fn size_of_numbers(numbers: &[u32]) -> usize {
    4 + 4 * numbers.len()
}

fn size_of_part(part: &save::Part<'_>) -> usize {
    8 + part.contents.len()
}

fn size_of_form(form: &ChangedForm<'_>) -> usize {
    let (bytes, size) = match form.contents {
        Contents::Plain(bytes) => (bytes, bytes.len()),
        Contents::Packed { bytes, size } => (bytes, size.get() as usize),
    };
    let width = match size {
        0..=0xff => 1,
        0x100..=0xffff => 2,
        _ => 4,
    };
    9 + 2 * width + bytes.len()
}

fn check_history(loader: &Loader, file: &mut File<'_>, save: &Save<'_>) {
    let history = Memory::new();
    // SAFETY: the constructor of `BGSSaveLoadHistory` and its `Load`. It is an array of texts.
    let notes: Vec<_> = unsafe {
        loader.game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40ce_9b70)(&raw const *history);
        loader.load(0x1_40ce_9e10, history.address(), file);
        let notes: *const *const c_char = history.get(0);
        (0..history.get::<u32>(0x10) as usize).map(|index| CStr::from_ptr(*notes.add(index)).to_bytes()).collect()
    };
    assert!(notes == save.history, "another history");
}

#[test]
#[ignore = "needs the game's executable and saves"]
fn three_bytes_stand_for_the_same_form_as_in_the_game() {
    /// Every combination of the two highest bits, with the lowest and highest numbers behind them.
    const DIRECT: [u32; 9] =
        [0, 0x40_0000, 0x40_0014, 0x7f_ffff, 0x80_0000, 0x80_0801, 0xbf_ffff, 0xc0_0000, 0xff_ffff];

    let mut loader = Loader::new();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        loader.set_plugins(&vec![true; save.plugins.len()], &vec![true; save.small_plugins.len()]);
        let mut list: Vec<u8> = (save.form_numbers.len() as u32).to_le_bytes().to_vec();
        list.extend(save.form_numbers.iter().flat_map(|number| number.to_le_bytes()));
        loader.load_numbers(Loader::FORMS, &mut File { data: &list, position: 0 });

        let mut numbers = form_numbers(&save.form_numbers);
        let places = 1..=save.form_numbers.len() as u32;
        for code in DIRECT.into_iter().chain(places) {
            let [_, code @ ..] = code.to_be_bytes();
            let form = Reader::new(&code, &numbers, save.layout).form().unwrap();
            assert_eq!([form.0; 2], [loader.decode(code), loader.read_form(code)], "{code:02x?}");

            // Numbers of the first plugin and of the game from 0x400000 on are the one thing that differs on purpose.
            let mut writer = Writer::new(&mut numbers);
            writer.form(form);
            assert_eq!(writer.finish(), loader.encode(form.0), "{form:?}");
        }
        // Two new forms come behind all others, each once.
        let new = [0xfdff_fffe, 0xfdff_ffff, 0xfdff_fffe];
        let mut writer = Writer::new(&mut numbers);
        new.iter().for_each(|&form| writer.form(FormId(form)));
        assert_eq!(writer.finish(), new.map(|form| loader.encode(form)).concat());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_mixes_up_numbers_that_do_not_fit() {
    let loader = Loader::new();
    // What the game writes for a form, and which form it finds for that.
    let expected = [(0x0040_0801, [0x40, 8, 1], 0x801), (0xff40_0801, [0xc0, 8, 1], 0x801)];
    for (form, code, found) in expected {
        assert_eq!((loader.encode(form), loader.decode(code)), (code, found));

        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        writer.form(FormId(form));
        let code = writer.finish();
        assert_eq!(Reader::new(&code, &numbers, 68).form().unwrap(), FormId(form));
    }
    // A place that the list does not have is no form for the game. Here it is an error.
    assert_eq!(loader.decode([0, 0, 1]), 0);
    assert!(Reader::new(&[0, 0, 1], &FormNumbers::default(), 68).form().is_err());
}

#[test]
#[ignore = "needs the game's executable"]
fn kinds_have_the_numbers_of_the_game() {
    let loader = Loader::new();
    for number in 0..0x40 {
        assert_eq!(Kind::from_number(number).map(|kind| kind.to_string()), loader.kind(number), "{number}");
    }

    /// How many types of forms the game has, also those that no save has.
    const TYPES: u32 = 159;
    /// What the game writes for a kind that it does not know.
    const UNKNOWN: u8 = 0xff;
    for form in 0..TYPES {
        let mut byte = 0;
        // SAFETY: `BGSSaveLoadFormInfo::SetFormType`, which changes one byte.
        unsafe { loader.game.function::<unsafe extern "win64" fn(*mut u8, u32)>(0x1_40cf_f580)(&raw mut byte, form) };
        let tag = Tag(loader.type_name(form).as_bytes().try_into().unwrap());
        assert_eq!(Kind::from_tag(tag).map_or(UNKNOWN, Kind::number), byte, "{tag}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_forgets_forms_of_plugins_that_are_gone() {
    // The second of three plugins is gone, and the first of two small ones.
    let mut loader = Loader::new();
    loader.set_plugins(&[true, false, true], &[false, true]);
    let before = [0x0100_0800, 0x0200_0800, 0xfe00_0800, 0xfe00_1800, 0x0200_0801, 0x0300_0800, 0xfe00_2800];
    let after = [0, 0x0200_0800, 0, 0xfe00_1800, 0x0200_0801, 0, 0];
    let list = |numbers: &[u32]| -> Vec<u8> {
        [numbers.len() as u32].iter().chain(numbers).flat_map(|number| number.to_le_bytes()).collect()
    };
    loader.load_numbers(Loader::FORMS, &mut File { data: &list(&before), position: 0 });

    let mut written = Vec::new();
    // SAFETY: `BGSSaveLoadFormIDMap::Save`, whose file is the vector, as `write` takes it.
    unsafe {
        type SaveNumbers = unsafe extern "win64" fn(usize, *mut Vec<u8>);
        let save: SaveNumbers = loader.game.function(0x1_40cd_b3e0);
        save(loader.save.address() + Loader::FORMS, &raw mut written);
    }
    assert_eq!(written, list(&after));
    // So the other forms keep their places, and what the save had about these names no form any more.
    assert_eq!(loader.encode(0x0200_0801), [0, 0, 5]);
    assert_eq!(loader.decode([0, 0, 1]), 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn changes_of_references_have_the_bits_of_the_game() {
    /// Types of forms, by the numbers that the game has for them while it runs.
    const REFERENCE: u32 = 0x40;
    const ACTOR: u32 = 0x41;

    let loader = Loader::new();
    // SAFETY: `BGSChangeFlags::GetFlagName`, which gives a text of its own.
    let is_known = |bit: u32, form: u32| unsafe {
        type FlagName = unsafe extern "win64" fn(u32, u32, bool) -> *const u8;
        let name = loader.game.function::<FlagName>(0x1_40cd_6a60)(bit, form, true);
        game::text(name) != "Bad Flag Name"
    };
    let bits = |form| (0..32).map(|bit| 1 << bit).filter(|&bit| is_known(bit, form)).fold(0, |all, bit| all | bit);

    let all = |names: &mut dyn Iterator<Item = u32>| names.fold(0, |all, bit| all | bit);
    let common = all(&mut ReferenceChanges::all().iter_names().map(|(_, bit)| bit.bits()));
    let object = all(&mut ObjectChanges::all().iter_names().map(|(_, bit)| bit.bits()));
    let actor = all(&mut ActorChanges::all().iter_names().map(|(_, bit)| bit.bits()));
    // The game knows this name too, but asks for it with the type of a door, which no reference has.
    assert_eq!(common | object, bits(REFERENCE) | ObjectChanges::TELEPORT.bits());
    assert_eq!(common | actor, bits(ACTOR));
}
