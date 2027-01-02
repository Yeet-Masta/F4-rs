//! Which camera path is played: the game's own `BGSCameraPathManager`, with those of the owner's plugins and made-up
//! ones, and conditions that are true or not at random.

use std::{cell::RefCell, collections::HashMap, fs, time::SystemTime};

use f4_formats::plugin;
use f4_forms::{
    FormId,
    load_order::{Found, LoadOrder},
    store::Forms,
};
use f4_gameplay::camera::path::CameraPaths;
use f4_oracle::data;

use super::*;

/// The conditions of a path and of a shot, in the game's objects.
pub const PATH_CONDITIONS: usize = 0x20;
pub const SHOT_CONDITIONS: usize = 0xa0;

thread_local! {
    /// The game's objects with their forms.
    pub static OBJECTS: RefCell<HashMap<u32, usize>> = RefCell::default();
    /// The places of conditions that are true now, and all that the game has asked for.
    pub static TRUE: RefCell<HashMap<usize, bool>> = RefCell::default();
}

pub extern "win64" fn is_true(conditions: usize) -> bool {
    TRUE.with_borrow(|places| places[&conditions])
}

pub extern "win64" fn find_form(id: u32) -> usize {
    OBJECTS.with_borrow(|objects| objects.get(&id).copied().unwrap_or(0))
}

pub const MANAGER: usize = 0x1_459d_9850;

/// The functions of forms that paths call.
pub const FOR_PATHS: [(usize, *const c_void); 4] = [
    (0x1_4072_af80, is_true as *const c_void),
    (0x1_4015_2c90, find_form as *const c_void),
    (0x1_4015_3690, nothing as *const c_void),
    (0x1_4015_49f0, nothing as *const c_void),
];

pub fn load(file: &[u8]) -> Forms {
    let (header, _) = plugin::read(file).unwrap();
    let found = Found { name: "Fallout4.esm".into(), written: SystemTime::UNIX_EPOCH, header };
    let order = LoadOrder::new(vec![found], &[], "").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], file, None).unwrap();
    forms
}

/// The paths and shots of a file, without all else.
fn only_cameras(file: &[u8]) -> Vec<u8> {
    let number = |place: usize| u32::from_le_bytes(file[place..place + 4].try_into().unwrap()) as usize;
    let mut place = 24 + number(4);
    let mut result = file[..place].to_vec();
    while place < file.len() {
        let end = place + number(place + 4);
        if [&b"CAMS"[..], b"CPTH"].contains(&&file[place + 8..place + 12]) {
            result.extend(&file[place..end]);
        }
        place = end;
    }
    result
}

pub fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let data: Vec<u8> = fields
        .iter()
        .flat_map(|(tag, contents)| [&tag[..], &(contents.len() as u16).to_le_bytes(), contents].concat())
        .collect();
    let head = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [tag, head.as_flattened(), &data].concat()
}

/// Paths and shots that are tied together at random.
fn made_up(walk: &mut Walk) -> Vec<u8> {
    const SHOTS: u32 = 0x800;
    const PATHS: u32 = 0x900;
    let mut file = record(b"TES4", 0, 1, &[(b"HEDR", &[0; 12])]);
    for shot in 0..5 {
        file.extend(record(b"CAMS", SHOTS + shot, 0, &[(b"DATA", &[0; 64])]));
    }
    // A circle of paths of which each names the next as the one before it would never end.
    let count = 14;
    let mut order: Vec<u32> = (0..count).collect();
    for last in (1..order.len()).rev() {
        order.swap(last, walk.random.below(last as u32 + 1) as usize);
    }
    for path in 0..count {
        // A path that does not exist, now and then.
        let parent = walk.random.below(4) * u32::from(walk.chance(75) && path > 4);
        let parent = if parent == 0 { 0 } else { PATHS + parent + 100 * u32::from(walk.chance(5)) };
        let place = order.iter().position(|&other| other == path).unwrap();
        let earlier = order[..place].iter().rev().take(4).copied().collect::<Vec<_>>();
        let previous = match walk.random.below(5) {
            0 => 0,
            index => earlier.get(index as usize - 1).map_or(0, |previous| PATHS + previous),
        };
        let shots: Vec<[u8; 4]> =
            (0..walk.random.below(4)).map(|_| (SHOTS + walk.random.below(5)).to_le_bytes()).collect();
        let flags = (walk.random.below(4) as u8) << 6;
        let links = [parent, previous].map(u32::to_le_bytes);
        let mut fields: Vec<(&[u8; 4], &[u8])> = vec![(b"ANAM", links.as_flattened())];
        let flags = [flags];
        fields.push((b"DATA", &flags));
        fields.extend(shots.iter().map(|shot| (b"SNAM", &shot[..])));
        let is_deleted = walk.chance(5);
        file.extend(record(b"CPTH", PATHS + path, if is_deleted { 0x20 } else { 0 }, &fields));
    }
    file
}

/// The game's paths and shots, as if it had just read these forms.
pub fn show(game: &Game, forms: &Forms) -> &'static mut Memory {
    let manager = kept(Memory::new());
    let object = |id: FormId| find_form(id.0);
    OBJECTS.with_borrow_mut(HashMap::clear);
    // SAFETY: the signatures of the constructors of the manager and of a path, and the address of the pointer to the
    // manager. Shots are only asked for their conditions.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_404a_1d80)(manager);
        *game.global(MANAGER) = manager.address();
        for shot in &forms.camera_shots {
            OBJECTS.with_borrow_mut(|objects| objects.insert(shot.id.0, kept(Memory::new()).address()));
        }
        let mut paths = Vec::new();
        for path in &forms.camera_paths {
            let memory = kept(Memory::new());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4049_f320)(memory);
            memory.set(0x10, if path.is_deleted() { 0x20u32 } else { 0 });
            memory.set(0x38, path.data.flags);
            let id = |link: Option<_>| link.map_or(0, |link: f4_forms::Link<_>| u64::from(link.id.0));
            memory.set(0x48, [id(path.data.parent), id(path.data.previous)]);
            let mut next = 0usize;
            for (index, shot) in path.data.shots.iter().enumerate().rev() {
                let node = if index == 0 { memory.address() + 0x28 } else { kept(Memory::new()).address() };
                *(node as *mut [usize; 2]) = [object(shot.id), next];
                next = node;
            }
            OBJECTS.with_borrow_mut(|objects| objects.insert(path.id.0, memory.address()));
            paths.push(memory);
        }
        for path in &mut paths {
            game.function::<unsafe extern "win64" fn(*mut Memory, bool) -> bool>(0x1_4049_fd10)(&mut **path, false);
        }
        // The lists can have gaps, for which the game also takes random numbers. They change no probability.
        let lists = paths.iter().map(|path| path.get::<usize>(0x40)).chain([manager.address()]);
        for list in lists.filter(|&list| list != 0) {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_401e_2210)(list);
        }
    }
    manager
}

/// Compares many choices, and gives how many different paths were chosen.
fn compare_choices(game: &Game, forms: &Forms, walk: &mut Walk, count: u32) -> usize {
    let manager = show(game, forms);
    let ours = CameraPaths::new(forms);
    // Each list of conditions of ours with that of the game.
    let mut places = HashMap::new();
    for shot in &forms.camera_shots {
        places.insert(ptr::from_ref(&shot.data.conditions), find_form(shot.id.0) + SHOT_CONDITIONS);
    }
    for path in &forms.camera_paths {
        places.insert(ptr::from_ref(&path.data.conditions), find_form(path.id.0) + PATH_CONDITIONS);
    }
    let mut chosen = Vec::new();
    for number in 0..count {
        let percent = 20 + walk.random.below(80);
        TRUE.with_borrow_mut(|places_now| {
            *places_now = places.values().map(|&place| (place, walk.chance(percent))).collect();
        });
        let seed = walk.random.number();
        let mut random = game.random(seed);
        let path = ours.choose(forms, &mut random, |conditions| is_true(places[&ptr::from_ref(conditions)]));
        let person = Memory::new();
        let mut time = 0f32;
        // SAFETY: the signature of `BGSCameraPathManager::GetCameraPathToPlay`. People are only passed on.
        let theirs = unsafe {
            let choose: unsafe extern "win64" fn(*mut Memory, *const Memory, *const Memory, &mut f32) -> usize =
                game.function(0x1_404a_21f0);
            choose(manager, &*person, &*person, &mut time)
        };
        let path = path.map_or(0, |path| path.id.0);
        assert_eq!(find_form(path), theirs, "choice {number}: path {path:x} here");
        chosen.push(path);
    }
    chosen.sort_unstable();
    chosen.dedup();
    chosen.len()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_paths_are_chosen() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_PATHS, |game| {
        let mut walk = Walk::new(1);
        let files = data::files("esm");
        let file = files.iter().find(|path| path.ends_with("Fallout4.esm")).unwrap();
        let forms = load(&only_cameras(&fs::read(file).unwrap()));
        let count = compare_choices(game, &forms, &mut walk, 300);
        assert!(count > 1, "only {count} different paths of {}", forms.camera_paths.len());
        for seed in 0..300 {
            let mut walk = Walk::new(seed);
            let forms = load(&made_up(&mut walk));
            compare_choices(game, &forms, &mut walk, 40);
        }
    });
}
