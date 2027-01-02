//! What the program loads when it starts, against the game.
//!
//! The game's own code lists plugins, puts them in order, and looks files up in archives and folders. It gets a made-up
//! disk through the functions of Windows.

use std::{
    collections::BTreeSet,
    ffi::{CString, c_char, c_void},
    ptr,
    sync::Once,
};

use f4_core::random::Random;
use f4_formats::archive::PathHash;
use f4_forms::load_order::{ADD_ONS, MAIN};
use f4_oracle::game::{Game, game, text};
use f4_platform::settings::ini::IniFile;
use proptest::prelude::*;

use self::{
    disk::{Entry, Folder},
    load::{Installed, Options},
};

mod console;
mod disk;
#[expect(dead_code, reason = "the program uses the rest")]
#[path = "../../../f4/src/view/load.rs"]
mod load;

/// A text that is never freed, as the game may keep it.
fn leak(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// What the settings say, in the order of [`SETTINGS`].
type Chosen = [String; 11];

/// The settings that decide which files there are: where the game has the value, the section, the name.
const SETTINGS: [(usize, &str, &str); 11] = [
    (0x1_4378_e6d8, "Archive", "sResourceStartUpArchiveList"),
    (0x1_4378_e6f0, "Archive", "sResourceArchiveList"),
    (0x1_4378_e738, "Archive", "sResourceArchiveList2"),
    (0x1_4378_e6c0, "Archive", "sResourceIndexFileList"),
    (0x1_4378_e708, "Archive", "sResourceArchive2List"),
    (0x1_436d_51c0, "Archive", "sResourcePrefixList"),
    (0x1_4378_e750, "Archive", "sResourceDataDirsFinal"),
    (0x1_436d_4b40, "General", "sLanguage"),
    (0x1_436d_51d8, "Archive", "sDLCDefaultVoiceSuffix"),
    (0x1_4378_ee58, "Archive", "bInvalidateOlderFiles"),
    (0x1_4378_e4b0, "General", "bAutoloadDLC"),
];

/// Everything that is there when the game starts.
#[derive(Debug)]
struct Case {
    /// In the folder of the game, and `Plugins.txt`, which is elsewhere.
    files: Vec<Entry>,
    chosen: Chosen,
    /// Whether a master builds on a plugin that is none. The Creation Kit does not make such.
    ///
    /// The game puts its plugins in order twice, and the second time begins with the result of the first. This matters
    /// only here, and `LoadOrder` does it once.
    has_odd_master: bool,
}

/// The files that archives and folders have. The last ones are in no folder that the settings name.
const PATHS: [&str; 8] = [
    r"strings\a.txt",
    r"strings\deep\b.txt",
    r"meshes\c.nif",
    r"meshes\deep\er\d.nif",
    r"sound\voice\e.fuz",
    r"misc\f.txt",
    r"other\g.txt",
    "h.txt",
];

fn pick<T: Copy>(random: &mut Random, items: &[T]) -> T {
    items[random.below(items.len() as u32) as usize]
}

/// An archive with some of [`PATHS`]. Each file contains the name of the archive.
fn archive(random: &mut Random, name: &str) -> Vec<u8> {
    const ENTRY: usize = 36;
    /// One part, which is not packed.
    const PARTS: u32 = 0x10_0100;
    const END: u32 = 0xbaad_f00d;

    let paths: Vec<_> = PATHS.into_iter().filter(|_| random.below(4) == 0).collect();
    let mut data = [&b"BTDX\x01\0\0\0GNRL"[..], &(paths.len() as u32).to_le_bytes(), &[0; 8]].concat();
    let start = (data.len() + paths.len() * ENTRY) as u32;
    for (index, path) in paths.iter().enumerate() {
        let PathHash { file, extension, folder } = PathHash::new(path);
        let place = start + (index * name.len()) as u32;
        let entry = [file, extension, folder, PARTS, place, 0, 0, name.len() as u32, END];
        data.extend(entry.iter().flat_map(|number| number.to_le_bytes()));
    }
    data.extend(name.repeat(paths.len()).into_bytes());
    data
}

/// A plugin without forms.
fn plugin(version: f32, flags: u32, masters: &[String]) -> Vec<u8> {
    let mut fields = [&b"HEDR\x0c\0"[..], &version.to_le_bytes(), &[0; 8]].concat();
    for master in masters {
        fields.extend([b"MAST", &(master.len() as u16 + 1).to_le_bytes()[..], master.as_bytes(), b"\0"].concat());
        fields.extend(b"DATA\x08\0\0\0\0\0\0\0\0\0");
    }
    [&b"TES4"[..], &(fields.len() as u32).to_le_bytes(), &flags.to_le_bytes(), &[0; 12], &fields].concat()
}

/// A name as somebody else might write it.
fn respelled(random: &mut Random, name: &str) -> String {
    match random.below(4) {
        0 => name.to_ascii_lowercase(),
        1 => name.to_ascii_uppercase(),
        _ => name.to_owned(),
    }
}

impl Case {
    fn new(random: &mut Random) -> Self {
        let mut files = Vec::new();
        let mut add = |path: String, data, second| files.push(Entry { path, data, second });

        let (names, has_odd_master) = Self::plugins(random, &mut add);
        let line_end = pick(random, &["\n", "\r\n"]);
        let mut creations: Vec<_> = names.iter().filter(|name| name.starts_with("cc")).cloned().collect();
        creations.push("ccGone.esl".into());
        let list: Vec<_> = creations.iter().map(|name| respelled(random, name)).collect();
        let list = list.join(line_end);
        for place in ["Fallout4.ccc", r"Data\Fallout4.ccc"] {
            if random.below(3) > 0 {
                // The one that does not count says something else.
                let list = if random.below(4) == 0 { "ccGone.esl\r\n" } else { &list };
                add(place.into(), list.into(), 0);
            }
        }
        let mut chosen = format!("# *Mod0.esp{line_end}");
        for _ in 0..random.below(12) {
            let name =
                pick(random, &names.iter().map(|name| &**name).chain(["Orphan.esp", "Gone.esm"]).collect::<Vec<_>>());
            let star = if random.below(4) > 0 { "*" } else { "" };
            chosen += &format!("{star}{}{line_end}", respelled(random, name));
        }
        add("Plugins.txt".into(), chosen.into(), 0);

        let stems = names.iter().map(|name| name.rsplit_once('.').unwrap().0.to_owned());
        let stems: Vec<_> = stems.chain(["Orphan".to_owned(), "ccGone".to_owned()]).collect();
        let mut archives: Vec<_> = ["One", "Two", "Three"].map(|name| format!("{name}.ba2")).into();
        for stem in &stems {
            let kinds = ["Main", "Textures", "Textures2", "Voices_en", "Voices_de", "Voices_fr", "Other"];
            archives.extend(kinds.iter().filter(|_| random.below(3) == 0).map(|kind| format!("{stem} - {kind}.ba2")));
        }
        for name in &archives {
            add(format!(r"Data\{}", respelled(random, name)), archive(random, name), 0);
        }
        for path in PATHS {
            if random.below(3) == 0 {
                add(format!(r"Data\{}", respelled(random, path)), b"loose".into(), 0);
            }
        }
        Self { files, chosen: Self::settings(random, &archives), has_odd_master }
    }

    /// Adds plugins and gives their names, and whether one of them is an odd master.
    fn plugins(random: &mut Random, add: &mut impl FnMut(String, Vec<u8>, u32)) -> (Vec<String>, bool) {
        /// Flags of a plugin: others may build on it, and it is a small one.
        const FLAGS: [u32; 4] = [0, 0, 1, 0x201];

        let mut names = vec![MAIN.to_owned()];
        let mut others_build_on = vec![MAIN.to_ascii_lowercase()];
        let mut has_odd_master = false;
        add(format!(r"Data\{MAIN}"), plugin(1.0, 1, &[]), random.below(5));
        let others = ADD_ONS.into_iter().filter(|_| random.below(3) == 0).map(String::from).collect::<Vec<_>>();
        let made_up = (0..random.below(8)).map(|index| {
            let extension = pick(random, &["esm", "esp", "ESP", "esl"]);
            let start = pick(random, &["cc", "Mod", "mod", "a."]);
            format!("{start}{index}.{extension}")
        });
        let made_up: Vec<_> = made_up.collect();
        for name in others.into_iter().chain(made_up) {
            let mut masters = vec![MAIN.to_owned()];
            for _ in 0..random.below(3) {
                let master = pick(random, &names.iter().collect::<Vec<_>>()).clone();
                masters.push(respelled(random, &master));
            }
            if random.below(12) == 0 {
                masters.push("Gone.esm".into());
            }
            let version = if random.below(15) == 0 { 1.5 } else { 0.95 };
            // The game takes an empty file for a plugin only if it is that of an add-on.
            let is_empty = !name.starts_with("DLC") && random.below(20) == 0;
            let flags = pick(random, &FLAGS);
            if flags & 1 != 0 || !name.to_ascii_lowercase().ends_with(".esp") {
                let is_odd = |master: &String| !others_build_on.contains(&master.to_ascii_lowercase());
                has_odd_master |= masters.iter().any(is_odd);
                others_build_on.push(name.to_ascii_lowercase());
            }
            let data = if is_empty { Vec::new() } else { plugin(version, flags, &masters) };
            add(format!(r"Data\{name}"), data, random.below(3));
            names.push(name);
        }
        (names, has_odd_master)
    }

    fn settings(random: &mut Random, archives: &[String]) -> Chosen {
        let mut list = |most| {
            let names: Vec<_> = (0..random.below(most))
                .map(|_| {
                    let name = pick(random, &archives.iter().collect::<Vec<_>>()).clone();
                    if random.below(6) == 0 { "Gone.ba2".to_owned() } else { respelled(random, &name) }
                })
                .collect();
            names.join(pick(random, &[",", ", ", ",\t "]))
        };
        let lists = [list(3), list(4), list(3), list(3), list(2)];
        let folders = [
            r"STRINGS\",
            "",
            r"MESHES\, strings/, MISC\ , GONE\",
            r"meshes\deep\",
            "MESHES",
            r"Sound\Voice\, h.txt",
            r"STRINGS\,,",
            r" TEXTURES\,MESHES\, SOUND\,",
        ];
        let [start, first, second, textures, last] = lists;
        let [language, other] = [(); 2].map(|()| pick(random, &["en", "de", "DE", "xx"]).to_owned());
        let [all, final_ones] = [(); 2].map(|()| pick(random, &folders).to_owned());
        let loose = u8::from(random.below(2) == 0).to_string();
        let add_ons = u8::from(random.below(4) > 0).to_string();
        [start, first, second, textures, last, all, final_ones, language, other, loose, add_ons]
    }
}

/// What starting with a [`Case`] leads to.
#[derive(Debug, PartialEq)]
struct Outcome {
    /// The plugins in the order in which they are loaded, or nothing if the original gives up.
    plugins: Option<Vec<String>>,
    /// For each of [`PATHS`] whether it exists, and what it contains.
    contents: Vec<(bool, Option<String>)>,
}

/// Does what the game does from `Main::StartUp` to the moment before it loads forms.
fn start_original(game: &mut Game, case: &Case) -> Outcome {
    prepare_once(game);
    disk::insert(&case.files);
    let [texts @ .., loose, add_ons] = &case.chosen;
    for (text, (place, ..)) in texts.iter().zip(SETTINGS) {
        // SAFETY: the value of a setting with a text.
        unsafe { *game.global(place) = leak(text) };
    }
    for (number, (place, ..)) in [loose, add_ons].into_iter().zip(SETTINGS.into_iter().skip(texts.len())) {
        // SAFETY: the value of a setting that is on or off.
        unsafe { *game.global(place) = number == "1" };
    }

    const HANDLER: usize = 0x1_458c_f080;
    // `TESDataHandler`, with empty lists.
    let handler = Box::leak(Box::new([0_u64; 0x1020 / 8])).as_mut_ptr();
    // SAFETY: the signatures of the functions that the comments name, which the game calls in this order.
    unsafe {
        *game.global(HANDLER) = handler;
        // `BSResource::NotifyClearArchiveRegistry`, as if the game started again.
        let event = [0_u64; 2];
        game.function::<unsafe extern "win64" fn(*const u64)>(0x1_41b7_1590)(event.as_ptr());
        // `BSResource::SetAllowRuntimeStreamCreation`: on, until the settings are read.
        let find_all_loose = game.function::<unsafe extern "win64" fn(bool)>(0x1_41b7_d100);
        find_all_loose(true);
        // `ReadInCCList`
        game.function::<unsafe extern "win64" fn()>(0x1_4292_be40)();
        // `BSGameDataSystemUtility::QInstance`, whose lists of add-ons are still those of the last try.
        let add_on_files = game.function::<unsafe extern "win64" fn() -> *mut u8>(0x1_4292_ca40)();
        for list in [0x6b0, 0x6c8] {
            add_on_files.add(list + 0x10).cast::<u32>().write(0);
        }
        // `BSWin32GameDataSystemUtility::FindAndRegisterDLC`
        game.function::<unsafe extern "win64" fn(*mut u8, bool)>(0x1_4292_caf0)(add_on_files, add_ons == "1");
        find_all_loose(loose == "1");
        // `Main_InitStartUpArchive` and `Main_RegisterResourceArchives`
        game.function::<unsafe extern "win64" fn()>(0x1_40d3_ef60)();
        game.function::<unsafe extern "win64" fn()>(0x1_40d3_f290)();
        // `TESDataHandler::BuildFileList`, `SortAndLoadPluginsFromPluginsFile` and `CompileFiles`
        game.function::<unsafe extern "win64" fn(*mut u64, *const c_char) -> bool>(0x1_4011_5990)(
            handler,
            leak(r"Data\"),
        );
        if !game.function::<unsafe extern "win64" fn(*mut u64, bool) -> bool>(0x1_4011_7d80)(handler, false) {
            // `Main::InitTES` then asks for the main plugin: `TESDataHandler::GetListFile`, `TESFile::SetChecked`.
            let get = game.function::<unsafe extern "win64" fn(*mut u64, *const c_char) -> *mut u8>(0x1_4011_5390);
            game.function::<unsafe extern "win64" fn(*mut u8, bool)>(0x1_4013_2020)(get(handler, leak(MAIN)), true);
        }
        let is_loaded = game.function::<unsafe extern "win64" fn(*mut u64, bool) -> bool>(0x1_4011_6c20)(handler, true);
        let plugins = is_loaded.then(|| loaded(handler));
        Outcome { plugins, contents: PATHS.map(|path| look_up(game, path)).into() }
    }
}

/// The plugins with the sign that they are to be loaded.
///
/// # Safety
///
/// `handler` has to be a `TESDataHandler` with its list of files.
unsafe fn loaded(handler: *const u64) -> Vec<String> {
    const LIST: usize = 0xfb0;
    const NAME: usize = 0x70;
    const FLAGS: usize = 0x334;
    const ON: u32 = 4;

    let mut names = Vec::new();
    // SAFETY: a node of the list has a file and the place of the next node. Names end with a zero byte.
    unsafe {
        let mut node = handler.byte_add(LIST).cast::<*const u8>();
        while !node.is_null() && !(*node).is_null() {
            let file = *node;
            if file.add(FLAGS).cast::<u32>().read() & ON != 0 {
                names.push(text(file.add(NAME)));
            }
            node = node.add(1).read().cast();
        }
    }
    names
}

/// Whether the game has a file, and what is in it.
fn look_up(game: &Game, path: &str) -> (bool, Option<String>) {
    /// `BSResource::Stream`, which begins with its table of functions.
    type Stream = *const [usize; 7];
    type Create = unsafe extern "win64" fn(*const c_char, *mut *mut Stream, bool, usize) -> u32;

    let path = leak(path);
    // SAFETY: the signatures of `BSResource::Exists`, `BSResource::GetOrCreateStream`, and of a stream's second and
    // seventh function, which open and read it. The result of the last three is 0 if they worked.
    unsafe {
        let exists = game.function::<unsafe extern "win64" fn(*const c_char, usize) -> bool>(0x1_41b7_d650)(path, 0);
        let mut stream = ptr::null_mut();
        if game.function::<Create>(0x1_41b7_d440)(path, &raw mut stream, false, 0) != 0 {
            return (exists, None);
        }
        let [_, open, _, _, _, _, read] = **stream;
        assert_eq!(game.function::<unsafe extern "win64" fn(*mut Stream) -> u32>(open)(stream), 0);
        let mut buffer = [0; 100];
        let mut count = 0;
        let read = game.function::<unsafe extern "win64" fn(*mut Stream, *mut u8, u64, *mut u64) -> u32>(read);
        // The stream knows how long it is.
        let size = stream.cast::<u32>().add(2).read().min(100);
        assert_eq!(read(stream, buffer.as_mut_ptr(), size.into(), &raw mut count), 0);
        (exists, Some(String::from_utf8_lossy(&buffer[..count as usize]).into_owned()))
    }
}

/// Starts the parts of the game that find files, and cuts off those that need more of it.
fn prepare_once(game: &mut Game) {
    extern "win64" fn nothing() -> usize {
        0
    }
    const CUT_OFF: [usize; 14] = [
        // `BSTextureStreamer::RefreshFromSources`, `BSStaticTriShapeDB::RegisterList` and the two functions around it,
        // `BGSCombinedCellGeometryDB::RegisterResourceIndexList`, `BGSGrassManager::CreateCellGrassDirectory`
        0x1_41ca_ee50,
        0x1_41c8_1930,
        0x1_41c8_2450,
        0x1_41c8_2470,
        0x1_4035_dc10,
        0x1_4019_1dc0,
        // `MemoryManager::CleanCompactingStore`, and `BSSystemUtility::QInstance`, which starts Steam
        0x1_41b0_e360,
        0x1_4148_13f0,
        // What `CompileFiles` does with the world before and after it has the list: `TES::ClearAllCells`, `InitVars`,
        // `GenerateDefaultObjects`, `SetMasterFileLargeBuffer`, `ForEachCompiledFileInLoadOrder`, `InitAllForms`
        0x1_400f_68f0,
        0x1_400f_52e0,
        0x1_4010_f010,
        0x1_4011_9e80,
        0x1_4012_0c80,
        0x1_4011_b070,
    ];
    static DONE: Once = Once::new();

    DONE.call_once(|| {
        disk::link(game);
        for function in CUT_OFF {
            // SAFETY: their results are not used, and arguments that a function does not look at do no harm.
            unsafe { game.replace(function, nothing as *const c_void) };
        }
        // SAFETY: the variables have these types, and the functions these signatures: `BSResource::InitSDM`,
        // `RegisterGlobalPath` and `RegisterClearArchiveRegistryEventSink`.
        unsafe {
            // `TES`, `NVFlex::IsEnabled`, and whether this is the first start, when the game also starts a thread.
            *game.global(0x1_45aa_4288) = Box::leak(Box::new([0_u64; 0x1000])).as_mut_ptr();
            *game.global(0x1_436d_e368) = false;
            *game.global(0x1_4378_f310) = false;
            game.function::<unsafe extern "win64" fn(bool)>(0x1_41b7_cf20)(false);
            game.function::<unsafe extern "win64" fn(*const c_char)>(0x1_41b7_d230)(leak("DATA"));
            game.function::<unsafe extern "win64" fn(usize)>(0x1_41b7_1550)(0x1_436d_5380);
        }
    });
}

/// Starts as `f4 view` does.
fn start_ours(case: &Case) -> (Outcome, Vec<String>) {
    let mut files = case.files.clone();
    let mut ini = IniFile::default();
    for (value, (_, section, name)) in case.chosen.iter().zip(SETTINGS) {
        ini.set(section, name, value);
    }
    files.push(Entry { path: "Fallout4.ini".into(), data: ini.to_bytes(), second: 0 });
    let folder = Folder::new(&files);
    let player = Some(folder.0.clone());
    let options = Options { data: player.clone(), settings: player.clone(), plugins: player, language: None };
    let Installed { files, order, problems, .. } = Installed::find(&options).unwrap();
    let plugins = order.plugins().iter().map(|plugin| plugin.name.clone()).collect();
    let contents = PATHS.map(|path| {
        (files.exists(path), files.read(path).ok().map(|data| String::from_utf8_lossy(&data).into_owned()))
    });
    (Outcome { plugins: Some(plugins), contents: contents.into() }, problems)
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_plugins_and_files_are_found(seed: u32) {
        let case = Case::new(&mut Random::new(seed));
        let theirs = start_original(&mut game(), &case);
        let (ours, problems) = start_ours(&case);
        let about = || {
            let text = |file: &Entry| String::from_utf8_lossy(&file.data).replace(|letter: char| !(' '..='~').contains(&letter), "|");
            let names: Vec<_> = case.files.iter().map(|file| format!("{} {} {}", file.path, file.second, text(file))).collect();
            format!("{:#?}\n{names:#?}\n{problems:#?}", case.chosen)
        };
        let Some(plugins) = theirs.plugins.as_ref().filter(|plugins| !plugins.is_empty()) else {
            // The original loads nothing, and we leave out what cannot be loaded.
            let is_reason = |problem: &String| problem.contains(": it needs ") || problem.contains(": it is for a newer");
            prop_assert!(problems.iter().any(is_reason), "{}", about());
            return Ok(());
        };
        if case.has_odd_master {
            let [ours, theirs] = [ours.plugins.as_ref(), Some(plugins)].map(|names| names.map(BTreeSet::from_iter));
            prop_assert_eq!(ours, theirs, "{}", about());
            return Ok(());
        }
        prop_assert_eq!(ours.plugins.as_ref(), Some(plugins), "{}", about());
        for (path, (ours, theirs)) in PATHS.iter().zip(ours.contents.iter().zip(&theirs.contents)) {
            prop_assert_eq!(ours, theirs, "{}\n{}", path, about());
        }
    }
}

/// Plugins that were changed at the same time, and are only loaded because another one builds on them. Made-up cases
/// rarely have two of these.
#[test]
#[ignore = "needs the game's executable"]
fn plugins_with_the_same_time_are_in_the_same_order() {
    let mut files: Vec<_> = ["one.esm", "Two.esm", "three.esl", "Four.esm"]
        .map(|name| Entry { path: format!(r"Data\{name}"), data: plugin(1.0, 1, &[MAIN.to_owned()]), second: 5 })
        .into();
    files.push(Entry { path: format!(r"Data\{MAIN}"), data: plugin(1.0, 1, &[]), second: 5 });
    let masters = ["one.esm", "two.esm", "three.esl", "four.esm"].map(String::from);
    files.push(Entry { path: r"Data\mod.esp".into(), data: plugin(1.0, 0, &masters), second: 5 });
    files.push(Entry { path: "Plugins.txt".into(), data: b"*mod.esp\n".into(), second: 0 });
    let case = Case { files, chosen: Default::default(), has_odd_master: false };
    let theirs = start_original(&mut game(), &case).plugins;
    assert_eq!(theirs.as_ref().unwrap().len(), 6);
    assert_eq!(start_ours(&case).0.plugins, theirs);
}
