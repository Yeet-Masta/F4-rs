//! Lines that look for forms and change settings or controls do the same as in the game.

use std::{cell::RefCell, ffi::c_void, sync::Arc};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Forms, Link};
use f4_gameplay::{
    Engine,
    commands::{
        Files, Running,
        state::controls::{Controls, Groups, Others},
    },
};
use f4_oracle::{
    game::{Game, game, text},
    records::GameForm,
};
use f4_script::console::{Answer, Argument, World as _};
use f4_world::places::LocationLinks;

use super::{
    asking::{Asked, COMMANDS, Typed, replace_reader},
    made_up::{forms, record, words},
    printed::{replace_console, take_lines},
};

/// Settings that were changed, by their names.
#[derive(Default)]
struct NotedFiles(Vec<(String, f32)>);

impl Files for NotedFiles {
    fn ini_setting(&self, _: &str) -> Answer {
        0.0.into()
    }

    fn set_ini_setting(&mut self, name: &str, value: &str) -> Vec<String> {
        self.0.push((name.to_owned(), value.parse().unwrap()));
        vec![format!("INISetting {name} >> {value}")]
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }
}

/// What happened to the controls of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deed {
    Force(u32),
    ForceOthers(u32),
    EndForce,
    Reset(u32),
}

/// The only layer that somebody holds.
const HELD: u32 = 3;

#[derive(Default)]
struct NotedControls(Vec<Deed>);

impl Controls for NotedControls {
    fn force(&mut self, groups: Groups, others: Others) {
        // The original does not call its functions for nothing.
        self.0.extend((!groups.is_empty()).then_some(Deed::Force(groups.bits())));
        self.0.extend((!others.is_empty()).then_some(Deed::ForceOthers(others.bits())));
    }

    fn end_force(&mut self) {
        self.0.push(Deed::EndForce);
    }

    fn reset_layer(&mut self, layer: u32) -> bool {
        if layer == HELD {
            self.0.push(Deed::Reset(layer));
        }
        layer == HELD
    }
}

thread_local! {
    static DEEDS: RefCell<Vec<Deed>> = RefCell::default();
    static SETTINGS: RefCell<Vec<(String, f32)>> = RefCell::default();
}

fn note(deed: Deed) {
    DEEDS.with_borrow_mut(|deeds| deeds.push(deed));
}

/// Stands in for `BSInputEnableManager::ForceUserEventEnabled`.
extern "win64" fn force(_: usize, groups: u32, is_forced: bool) {
    assert!(is_forced);
    note(Deed::Force(groups));
}

/// Stands in for `BSInputEnableManager::ForceOtherEventEnabled`.
extern "win64" fn force_others(_: usize, others: u32, is_forced: bool) {
    assert!(is_forced);
    note(Deed::ForceOthers(others));
}

/// Stands in for `BSInputEnableManager::ClearForcedState`.
extern "win64" fn end_force(_: usize) {
    note(Deed::EndForce);
}

/// Stands in for `BSInputEnableManager::GetLayer`.
extern "win64" fn layer(_: usize, number: u32, found: &mut usize) -> bool {
    *found = if number == HELD { leak(&[number, number, number, number]) } else { 0 };
    *found != 0
}

/// Stands in for `BSInputEnableManager::ResetLayer`.
extern "win64" fn reset_layer(_: usize, number: u32) {
    note(Deed::Reset(number));
}

/// Stands in for `BSInputEnableLayer::DecRef`. Others still have the layer.
extern "win64" fn release(_: usize) -> u32 {
    1
}

/// Stands in for `SettingHandlerMap::SettingUpdated`.
extern "win64" fn setting_updated(setting: usize) {
    // SAFETY: a setting has its value behind its class, and then its name.
    let (value, name) = unsafe { (*((setting + 8) as *const f32), text(*((setting + 16) as *const *const u8))) };
    SETTINGS.with_borrow_mut(|settings| settings.push((name, value)));
}

extern "win64" fn nothing() -> usize {
    0
}

fn prepare(game: &mut Game) {
    replace_reader(game);
    replace_console(game);
    // SAFETY: the stand-ins have the signatures of the originals. The last one goes through the names of cells in files.
    unsafe {
        game.replace(0x1_41b2_0e00, force as *const c_void);
        game.replace(0x1_41b2_0e80, force_others as *const c_void);
        game.replace(0x1_41b2_0f00, end_force as *const c_void);
        game.replace(0x1_41b2_0b70, layer as *const c_void);
        game.replace(0x1_41b2_2040, reset_layer as *const c_void);
        game.replace(0x1_41b2_2460, release as *const c_void);
        game.replace(0x1_41c9_1e10, setting_updated as *const c_void);
        game.replace(0x1_4011_3520, nothing as *const c_void);
    }
}

/// Memory of the game with these numbers, which is never freed.
fn leak<T: Copy + 'static>(numbers: &[T]) -> usize {
    Box::leak(numbers.to_vec().into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Carries out a command with both, and gives back the lines of the port and of the game.
fn carry_out(game: &Game, name: &str, typed: &[Typed], engine: &mut Engine) -> [Vec<String>; 2] {
    let asked = Asked::named(game, name);
    let theirs = asked.carry_out(game, 0, typed);
    let arguments: Vec<Argument> = typed.iter().map(|typed| typed.ours.clone()).collect();
    let (mut files, mut controls) = (NotedFiles::default(), NotedControls::default());
    let mut running = Running::new(engine, &mut files);
    running.lent.commands = Some(&COMMANDS);
    running.lent.controls = Some(&mut controls);
    let ours = running.change_state(&asked.call(0, &arguments));
    let lines = running.lines;
    let what = format!("{name} {arguments:?}");
    assert_eq!(ours.is_some(), theirs.is_some(), "{what}");
    assert_eq!(files.0, SETTINGS.take(), "{what}");
    assert_eq!(controls.0, DEEDS.take(), "{what}");
    [lines, take_lines()]
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_the_same_controls_and_settings() {
    let mut game = game();
    prepare(&mut game);
    let random = &mut Random::new(50);
    let engine = &mut Engine::default();
    for _ in 0..500 {
        let typed: Vec<_> = (0..random.below(12)).map(|_| Typed::whole(random.below(4) as i32 - 1)).collect();
        for (name, typed) in [
            ("ForceEnablePlayerControls", typed),
            ("ResetForceEnabledPlayerControls", vec![]),
            ("ResetInputEnableLayer", vec![Typed::whole(random.below(6) as i32 - 1)]),
            ("SetSSRBlendingPower", vec![Typed::number(random.between(-3.0, 90.0))]),
            ("SetSSRVerticalBlurPower", vec![Typed::number(random.between(-3.0, 90.0))]),
            ("SetSSRVerticalAlignmentPower", vec![Typed::number(random.between(-3.0, 90.0))]),
            ("SetSSRVerticalStretchingPower", vec![Typed::number(random.between(0.0, 1.0))]),
            ("SetConsoleOuputFile", vec![Typed::text(["", "0", "lines.txt", "0.txt"][random.below(4) as usize])]),
            ("ToggleCombatStats", vec![]),
            ("SetTargetDOF", vec![]),
            ("SetTargetFalloff", vec![]),
        ] {
            let [ours, theirs] = carry_out(&game, name, &typed, engine);
            assert_eq!(ours, theirs, "{name}");
        }
    }
}

/// Forms that both have: their types, names for the editor, and names for players. The released game keeps the former
/// only of some types.
const MADE: [(&[u8; 4], &str, &str); 12] = [
    (b"GLOB", "SpoonCount", ""),
    (b"GLOB", "GameSpoons", ""),
    (b"GLOB", "Ladles", ""),
    (b"KYWD", "IsSpoon", ""),
    (b"KYWD", "aSpoonRest", ""),
    (b"KYWD", "Kettle", ""),
    (b"MISC", "", "Silver spoon"),
    (b"MISC", "", "Ladle"),
    (b"QUST", "SpoonHunt", "The great spoon hunt"),
    (b"QUST", "KettleHunt", ""),
    (b"FACT", "", "Friends of spoons"),
    (b"RACE", "SpoonRace", "Spoons"),
];

/// A table of the game with these entries.
fn table(entries: &[(usize, usize)]) -> usize {
    /// An entry that is used has the address of another one, or of this end.
    const END: usize = 8;
    let room = (entries.len() + 3).next_power_of_two();
    let mut all = vec![[0_usize; 3]; room];
    // Not one after the other, as the game has them by their hashes.
    for (place, &(key, form)) in entries.iter().enumerate() {
        all[(place * 5 + 1) % room] = [key, form, END];
    }
    assert_eq!(all.iter().filter(|entry| entry[2] != 0).count(), entries.len());
    leak(&[0, room << 32, 0, 0, 0, leak(&all)])
}

/// Lets the game have only these forms, until the returned guard is gone.
struct Forest {
    before: Vec<(usize, usize)>,
}

impl Forest {
    fn new(game: &Game) -> Self {
        const DATA: usize = 0x1_458c_f080;
        const ALL_BY_NAME: usize = 0x1_458d_36d0;
        const ALL_BY_NUMBER: usize = 0x1_458d_36c8;
        const MAKE_TEXT: usize = 0x1_41b4_1d40;
        /// The list of all forms of a type, of which each has 0x18 bytes, and the type of global variables.
        const LISTS: usize = 0x68;
        const GLOBAL: usize = 11;

        let made: Vec<(GameForm, &str, &[u8; 4])> = (0x800..)
            .zip(MADE)
            .map(|(id, (tag, name, title))| {
                let form = game.load_form(Tag(*tag), 131, &fields(tag, id, name, title).concat());
                // SAFETY: the number of a form.
                unsafe { *((form.address + 0x14) as *mut u32) = id };
                (form, name, tag)
            })
            .collect();
        let by_number: Vec<_> = (0x800..).zip(&made).map(|(id, (form, ..))| (id, form.address)).collect();
        let named = made.iter().filter(|(_, name, _)| !name.is_empty());
        let by_name: Vec<_> = named
            .map(|(form, name, _)| {
                let (name, mut made) = (format!("{name}\0"), 0_usize);
                // SAFETY: makes a `BSFixedString` of a text that ends with a zero.
                unsafe {
                    game.function::<unsafe extern "win64" fn(&mut usize, *const u8) -> usize>(MAKE_TEXT)(
                        &mut made,
                        name.as_ptr(),
                    );
                }
                (made, form.address)
            })
            .collect();
        let globals: Vec<_> = made.iter().filter(|(.., tag)| *tag == b"GLOB").map(|(form, ..)| form.address).collect();
        let mut data = vec![0_usize; 0x200];
        data[(LISTS + GLOBAL * 0x18) / 8] = leak(&globals);
        data[(LISTS + GLOBAL * 0x18) / 8 + 2] = globals.len();
        let places = [(DATA, leak(&data)), (ALL_BY_NAME, table(&by_name)), (ALL_BY_NUMBER, table(&by_number))];
        let exchange = |(place, new)| {
            // SAFETY: each place has the address of an object.
            let old = unsafe { std::mem::replace(&mut *game.global::<usize>(place), new) };
            (place, old)
        };
        Self { before: places.map(exchange).to_vec() }
    }
}

impl Drop for Forest {
    fn drop(&mut self) {
        for &(place, old) in &self.before {
            // SAFETY: as when it was made. The test still has the game.
            unsafe { *(place as *mut usize) = old };
        }
    }
}

fn fields(tag: &[u8; 4], id: u32, name: &str, title: &str) -> Vec<Vec<u8>> {
    let mut fields = Vec::new();
    fields.extend((!name.is_empty()).then(|| words(b"EDID", name)));
    fields.extend((!title.is_empty()).then(|| words(b"FULL", title)));
    if tag == b"GLOB" {
        fields.push(super::made_up::field(b"FLTV", &(id as f32 / 7.0).to_le_bytes()));
    }
    fields
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_find_the_same() {
    const WORDS: [&str; 9] = ["spoon", "SPOON", "ladle", "kettle", "hunt", "nothing of it", "toggle", "e", ""];
    const KINDS: [&str; 6] = ["KYWD", "misc", "QUST", "glob", "NONE", "LadleType"];
    let mut game = game();
    prepare(&mut game);
    let forest = Forest::new(&game);
    let records: Vec<_> =
        (0x800..).zip(MADE).map(|(id, (tag, name, title))| record(tag, id, 0, &fields(tag, id, name, title))).collect();
    // The port has actor values of its own among its forms, and a number for the credits.
    let all: Forms = forms(&records);
    let engine = &mut Engine { forms: Arc::new(all), ..Engine::default() };
    let own = |line: &String| line.contains("AVIF");

    let sorted = |mut lines: Vec<String>| {
        lines.sort();
        lines
    };
    let [ours, theirs] = carry_out(&game, "ShowGlobalVars", &[], engine);
    assert_eq!(ours, theirs);
    assert_eq!(ours.len(), 4);
    let mut shown = 0;
    for word in WORDS {
        for filter in [0, 1, 2, 3, 4, 5] {
            for kind in KINDS.iter().map(Some).chain([None]) {
                let mut typed = vec![Typed::text(word), Typed::whole(filter)];
                typed.extend(kind.map(|kind| Typed::text(kind)));
                let [ours, mut theirs] = carry_out(&game, "Help", &typed, engine);
                // There are no texts for it here either, so the port does not mention them.
                theirs.retain(|line| !line.contains("VIEWER STRINGS"));
                let ours: Vec<_> = ours.into_iter().filter(|line| !own(line)).collect();
                assert_eq!(ours, theirs, "{word} {filter} {kind:?}");
                shown += ours.len();
            }
        }
        // The game goes through a table of hashes.
        let [ours, theirs] = carry_out(&game, "FindForm", &[Typed::text(word)], engine);
        assert_eq!(sorted(ours.into_iter().filter(|line| !own(line)).collect()), sorted(theirs), "{word}");
        for kind in KINDS {
            let [ours, theirs] = carry_out(&game, "FindForm", &[kind, word].map(Typed::text), engine);
            assert_eq!(sorted(ours), sorted(theirs), "{kind} {word}");
        }
    }
    println!("{shown} lines");
    drop(forest);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_show_lists_and_links() {
    const LIST: u32 = 0x900;
    const PLACES: [u32; 4] = [0x901, 0x902, 0x903, 0x904];
    const ROAD: u32 = 0x905;
    let link = |id: u32| super::made_up::field(b"LNAM", &id.to_le_bytes());
    let mut records = vec![
        record(b"KYWD", ROAD, 0, &[words(b"EDID", "Road")]),
        record(b"FLST", LIST, 0, &[words(b"EDID", "Stops"), link(PLACES[1]), link(ROAD)]),
    ];
    records.extend(PLACES.map(|id| record(b"LCTN", id, 0, &[words(b"EDID", &format!("Town{id:x}"))])));
    let mut engine = Engine { forms: Arc::new(forms(&records)), ..Engine::default() };
    let mut links = LocationLinks::default();
    let town = |place: usize| Link::new(FormId(PLACES[place]));
    links.add(town(0), town(1), Link::new(FormId(ROAD)));
    links.add(town(2), town(1), Link::new(FormId(ROAD)));
    let mut files = NotedFiles::default();
    let mut scope = None;
    let mut type_line = |name: &str, ids: &[u32]| {
        let arguments: Vec<_> = ids.iter().map(|&id| Typed::form(0, id).ours).collect();
        let mut running = Running::new(&mut engine, &mut files);
        running.lent.location_links = Some(&links);
        running.lent.scope_quest = Some(&mut scope);
        let command = COMMANDS.named(name).unwrap();
        let call = f4_script::console::Call { command, about: None, arguments: &arguments };
        assert_eq!(running.change_state(&call), Some(0.0), "{name}");
        running.lines
    };
    assert_eq!(
        type_line("DumpFormList", &[LIST]),
        [
            "FormList 'Stops' (00000900) contains 2 forms and 0 temp forms:",
            "-(00000902) : LCTN 'Town902'",
            "-(00000905) : KYWD 'Road'",
        ]
    );
    let linked = ["Town901 (00000901) under Road:", "-Town902 (00000902)", "-Town903 (00000903)"];
    assert_eq!(type_line("ShowLinkedLocations", &[PLACES[0], ROAD]), linked);
    assert_eq!(type_line("ShowLinkedLocations", &[PLACES[3], ROAD]), ["Town904 (00000904) under Road:", "NONE"]);
    assert_eq!(type_line("SetConsoleScopeQuest", &[ROAD]), ["Console Scope Quest >> Road (00000905)"]);
    assert_eq!(type_line("SetConsoleScopeQuest", &[]), ["Console Scope Quest >> EMPTY"]);
    assert_eq!(scope, None);
}

#[test]
#[ignore = "needs the game's executable"]
fn forms_of_all_types_are_found() {
    /// Where the game has the letters of all types, and how many there are.
    const LETTERS: usize = 0x1_436d_67d8;
    const SIZE: usize = 0x18;
    const COUNT: usize = 0x9f;
    let tags: Vec<[u8; 4]> = {
        let game = game();
        // SAFETY: each entry has the address of four letters.
        (0..COUNT).map(|kind| unsafe { **game.global::<*const [u8; 4]>(LETTERS + kind * SIZE) }).collect()
    };
    let known = |tag: &&[u8; 4]| Forms::has_type(Tag(**tag)) && *tag != b"GMST";
    let tags: Vec<_> = tags.iter().filter(known).collect();
    let mut stage = super::running::Stage::new(forms(
        &(0x800..)
            .zip(&tags)
            .map(|(id, tag)| record(tag, id, 0, &[words(b"EDID", &format!("Wanted{id:x}"))]))
            .collect::<Vec<_>>(),
    ));
    let call = f4_script::console::Call {
        command: COMMANDS.named("FindForm").unwrap(),
        about: None,
        arguments: &[Argument::Text("wanted".to_owned())],
    };
    let mut running = stage.running();
    running.change_state(&call).unwrap();
    let expected = (0x800..).zip(&tags).map(|(id, tag)| format!("{} Wanted{id:x}({id:08X})", Tag(**tag)));
    let missing: Vec<_> = expected.filter(|line| !running.lines.contains(line)).collect();
    assert!(missing.is_empty() && tags.len() > 120, "{} types, without {missing:?}", tags.len());
}

/// Files with settings that cannot be written.
#[derive(Default)]
struct ReadOnly {
    refreshed: u32,
}

impl Files for ReadOnly {
    fn ini_setting(&self, _: &str) -> Answer {
        0.0.into()
    }

    fn set_ini_setting(&mut self, _: &str, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }

    fn refresh_settings(&mut self) -> Option<Result<(), String>> {
        self.refreshed += 1;
        Some(Ok(()))
    }

    fn save_settings(&mut self) -> Option<Result<(), String>> {
        Some(Err("it is full".to_owned()))
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_read_and_write_the_files_of_settings() {
    fn type_line(name: &str, files: &mut dyn Files) -> (Option<f32>, Vec<String>) {
        let call = f4_script::console::Call { command: COMMANDS.named(name).unwrap(), about: None, arguments: &[] };
        let mut engine = Engine::default();
        let mut running = Running::new(&mut engine, files);
        (running.change_state(&call), running.lines)
    }
    let mut files = ReadOnly::default();
    let refreshed = "The in-game settings have been refreshed from the Fallout4.ini file.".to_owned();
    assert_eq!(type_line("RefreshINI", &mut files), (Some(0.0), vec![refreshed]));
    assert_eq!(files.refreshed, 1);
    let problem = "The settings could not be saved: it is full".to_owned();
    assert_eq!(type_line("SaveIniFiles", &mut files), (Some(0.0), vec![problem]));
    for name in ["RefreshINI", "SaveIniFiles"] {
        let (worked, lines) = type_line(name, &mut NotedFiles::default());
        assert!(worked.is_none() && lines.len() == 1, "{lines:?}");
    }
}
