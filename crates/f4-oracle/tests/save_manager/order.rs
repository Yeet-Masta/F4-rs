//! The order in which the game loads and saves. Each step is replaced by one that writes down its name.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_game::load::{LoadStep, SaveStep};
use f4_oracle::shading::Memory;
use f4_save::Group;

use crate::world::{Loader, world};

/// What stands for a function of the game.
struct StandIn<T: 'static> {
    address: usize,
    /// Which step each call of it belongs to. The last counts for all further ones.
    steps: &'static [T],
    /// What each call gives, in the same way.
    answers: &'static [usize],
}

/// A function that belongs to a step and gives nothing.
const fn of<T>(address: usize, steps: &'static [T]) -> StandIn<T> {
    StandIn { address, steps, answers: &[0] }
}

/// A function that must not run, or must give something, and that says nothing about the order.
const fn quiet<T>(address: usize, answers: &'static [usize]) -> StandIn<T> {
    StandIn { address, steps: &[], answers }
}

/// What the stand-ins know and learn.
#[derive(Default)]
struct Log {
    answers: Vec<&'static [usize]>,
    /// The stand-ins that were called, by their places in the list.
    calls: Vec<usize>,
    /// Counters that a stand-in sets to 0 when it is called, as what they count is done then.
    counters: HashMap<usize, usize>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn log() -> MutexGuard<'static, Option<Log>> {
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What every stand-in calls, with its own place in the list.
unsafe extern "win64" fn write_down(index: usize) -> usize {
    let mut log = log();
    let log = log.as_mut().expect("the test has set it");
    let earlier = log.calls.iter().filter(|call| **call == index).count();
    log.calls.push(index);
    if let Some(counter) = log.counters.get(&index) {
        // SAFETY: the test gives the addresses of numbers that the game reads.
        unsafe { (*counter as *mut u32).write_volatile(0) };
    }
    let answers = log.answers[index];
    answers[earlier.min(answers.len() - 1)]
}

/// Memory for code.
struct Code(*mut u8);

impl Code {
    const SIZE: usize = 0x1_0000;
    /// How much room each stand-in has.
    const STEP: usize = 32;

    fn new() -> Self {
        // SAFETY: a new mapping.
        let memory = unsafe {
            libc::mmap(
                ptr::null_mut(),
                Self::SIZE,
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        assert_ne!(memory, libc::MAP_FAILED);
        Self(memory.cast())
    }

    /// A function that calls [`write_down`] with a number.
    fn stand_in(&self, index: usize) -> *const c_void {
        let mut code = vec![0xb9]; // mov ecx, index
        code.extend((index as u32).to_le_bytes());
        code.extend([0x48, 0xb8]); // mov rax, write_down
        code.extend((write_down as *const () as usize).to_le_bytes());
        code.extend([0xff, 0xe0]); // jmp rax
        assert!((index + 1) * Self::STEP <= Self::SIZE);
        // SAFETY: there is room for it, as just checked.
        unsafe {
            let place = self.0.add(index * Self::STEP);
            ptr::copy_nonoverlapping(code.as_ptr(), place, code.len());
            place.cast_const().cast()
        }
    }
}

impl Drop for Code {
    fn drop(&mut self) {
        // SAFETY: the mapping from above, whose functions nobody calls any more.
        unsafe { libc::munmap(self.0.cast(), Self::SIZE) };
    }
}

/// Replaces functions of the game, runs it, and gives the steps in the order of their calls.
fn steps<T: Copy + PartialEq>(
    loader: &mut Loader,
    stand_ins: &[StandIn<T>],
    counters: &[(usize, usize)],
    run: impl FnOnce(&Loader),
) -> Vec<T> {
    let code = Code::new();
    for (index, stand_in) in stand_ins.iter().enumerate() {
        loader.replace(stand_in.address, code.stand_in(index));
    }
    let place = |address| stand_ins.iter().position(|stand_in| stand_in.address == address).unwrap();
    *log() = Some(Log {
        answers: stand_ins.iter().map(|stand_in| stand_in.answers).collect(),
        calls: Vec::new(),
        counters: counters.iter().map(|&(address, counter)| (place(address), counter)).collect(),
    });
    run(loader);
    for stand_in in stand_ins {
        loader.restore(stand_in.address);
    }

    let calls = log().take().unwrap().calls;
    let mut counts = vec![0; stand_ins.len()];
    let mut steps = Vec::new();
    for call in calls {
        let of_call = stand_ins[call].steps;
        if let Some(step) = of_call.get(counts[call]).or(of_call.last()) {
            steps.push(*step);
        }
        counts[call] += 1;
    }
    steps.dedup();
    steps
}

/// Gives an address of a global of the game to an object of ours.
fn put(loader: &Loader, global: usize, object: usize) {
    // SAFETY: globals of the game that hold a pointer. The objects stay for good, as nothing takes them back.
    unsafe { loader.game.global::<usize>(global).write(object) };
}

/// An object that stays for good, with pointers at some places.
fn object(pointers: &[(usize, usize)]) -> usize {
    let mut memory = Memory::new();
    for &(place, pointer) in pointers {
        memory.set(place, pointer);
    }
    Box::leak(memory).address()
}

/// `BGSSaveLoadGame`, `TES` and others, by the globals that point to them.
const SAVE: usize = 0x1_45a7_3360;
const WORLD: usize = 0x1_45aa_4288;
const VATS: usize = 0x1_458e_2a30;

/// Makes the object that loads and saves, with the game's own constructor.
fn make_save(loader: &Loader) -> usize {
    let save = object(&[]);
    // SAFETY: the constructor needs less room than the object has.
    unsafe { loader.game.function::<unsafe extern "win64" fn(usize)>(0x1_40cd_b990)(save) };
    put(loader, SAVE, save);
    save
}

/// Stands for `BGSSaveLoadFile::Read`, and gives the table with the places of lists: one changed form, and nothing else.
unsafe extern "win64" fn read_places(_: usize, to: *mut u8, size: u64) -> u64 {
    const CHANGED_FORMS: usize = 36;
    // SAFETY: the game gives room for as much as it asks for.
    unsafe {
        to.write_bytes(0, size as usize);
        if size as usize > CHANGED_FORMS {
            to.add(CHANGED_FORMS).write(1);
        }
    }
    size
}

/// Stands for `BGSLoadFormData::LoadHeader`: changes of a form that is not there.
unsafe extern "win64" fn read_form_header(data: *mut u32, _: usize) {
    // SAFETY: the game gives an object that begins with the number of the form.
    unsafe { data.write(0x0100_0800) };
}

fn load_stand_ins() -> Vec<StandIn<LoadStep>> {
    use LoadStep::{
        BeginLoading, CalmWater, CancelFiles, CloseMenus, Connect, CutLimbs, DeleteLeftovers, DeleteUnused,
        DropPassedCells, EnterLocations, FindActorsNearby, FinishFiles, FinishWork, ForgetPipBoy, ForgetTraps, HideHud,
        HideLoadingScreen, LandFlyers, LeaveVats, LoadForms, LoadParts, PrepareCells, PrepareLand, PreparePlayer,
        ReadNumbers, ReleaseActors, ResetPipBoy, ResumeCombat, ResumePaths, ResumeQuests, ResumeScripts, RevertForms,
        RevertParts, SettlePhysics, ShowHud, StartQuests, StopPaths, StopScripts, StopSounds, Tell, TellScripts,
    };
    let something = Box::leak(Box::new([object(&[])]));
    let passed_cell = object(&[]);
    let passed = Box::leak(Box::new([object(&[(0, Box::leak(Box::new([passed_cell])).as_ptr() as usize), (0x10, 1)])]));
    vec![
        // What is thrown away before.
        of(0x1_40ae_1f80, &[HideHud]),
        of(0x1_40c0_63e0, &[ForgetPipBoy]),
        of(0x1_40d5_8160, &[FinishWork, RevertForms]),
        of(0x1_4137_32a0, &[StopScripts]),
        of(0x1_400f_9310, &[CancelFiles]),
        of(0x1_400e_51e0, &[CancelFiles]),
        quiet(0x1_404e_5190, &[0]),
        quiet(0x1_404e_1630, &[0]),
        quiet(0x1_41ac_9a70, &[0]),
        of(0x1_41ac_a9c0, &[StopSounds]),
        of(0x1_407d_e530, &[CalmWater]),
        of(0x1_4064_11d0, &[ForgetTraps]),
        of(0x1_4204_3f30, &[CloseMenus]),
        of(0x1_400f_b180, &[CloseMenus]),
        of(0x1_40fe_20e0, &[LeaveVats]),
        of(0x1_40fe_0780, &[LeaveVats]),
        of(0x1_41b1_39a0, &[LeaveVats]),
        quiet(0x1_424a_4830, &[0]),
        // Paths are not done when it asks first.
        quiet(0x1_424a_51a0, &[0, 1]),
        of(0x1_424a_5040, &[StopPaths]),
        of(0x1_4075_7d30, &[StopPaths]),
        of(0x1_424d_7cf0, &[StopPaths]),
        of(0x1_424a_51c0, &[StopPaths]),
        of(0x1_424d_7c40, &[StopPaths]),
        of(0x1_424d_7f40, &[StopPaths, ResumePaths]),
        of(0x1_4253_0c50, &[StopPaths]),
        of(0x1_4018_c340, &[ReleaseActors]),
        of(0x1_4137_39c0, &[BeginLoading]),
        of(0x1_41b2_0f60, &[BeginLoading]),
        quiet(0x1_407e_5200, &[0]),
        // The save.
        quiet(0x1_400f_f560, &[0]),
        quiet(0x1_40ce_ea70, &[0]),
        quiet(0x1_40cd_9e10, &[0]),
        quiet(0x1_40cd_a100, &[0]),
        quiet(0x1_40cd_f6d0, &[1]),
        quiet(0x1_41ca_40a0, &[0]),
        quiet(0x1_40cd_a4c0, &[0]),
        quiet(0x1_40cd_a530, &[0]),
        quiet(0x1_40cd_a570, &[0]),
        of(0x1_40cd_b4d0, &[ReadNumbers]),
        of(0x1_40ce_9e10, &[ReadNumbers]),
        of(0x1_40ce_5810, &[RevertParts]),
        of(0x1_40ce_4b20, &[LoadParts(Group::First), LoadParts(Group::Second), LoadParts(Group::Third)]),
        quiet(0x1_40cf_f550, &[0x40]),
        quiet(0x1_4015_2c90, &[0]),
        of(0x1_40cd_fab0, &[RevertForms]),
        quiet(0x1_40d0_6410, &[0]),
        of(0x1_40cd_bd30, &[RevertForms]),
        quiet(0x1_4281_03c0, &[0]),
        quiet(0x1_40ce_0370, &[0]),
        of(0x1_40d0_aa30, &[LoadForms]),
        quiet(0x1_40d0_aef0, &[0]),
        of(0x1_40ce_5130, &[Connect]),
        of(0x1_40cd_c280, &[Connect]),
        of(0x1_40ce_53e0, &[Connect, Connect, LoadParts(Group::Third)]),
        quiet(0x1_427a_f6c0, &[0]),
        // What goes on afterwards.
        of(0x1_40eb_0800, &[PreparePlayer]),
        quiet(0x1_40cb_cfe0, &[0]),
        of(0x1_40ae_1f10, &[ShowHud]),
        of(0x1_405d_9420, &[ResumeQuests]),
        of(0x1_400f_9340, &[PrepareCells]),
        of(0x1_400e_5580, &[PrepareCells]),
        of(0x1_4019_1c10, &[PrepareCells]),
        of(0x1_403e_1150, &[PrepareCells]),
        of(0x1_400f_d050, &[PrepareCells]),
        of(0x1_40d6_9c40, &[PrepareCells]),
        of(0x1_401d_3320, &[PrepareCells]),
        quiet(0x1_40fe_3de0, &[0]),
        // The location of a cell.
        quiet(0x1_403a_f4d0, something),
        of(0x1_4037_f800, &[EnterLocations]),
        quiet(0x1_4040_f290, something),
        of(0x1_403b_e790, &[PrepareLand]),
        quiet(0x1_4049_3070, &[0]),
        of(0x1_407c_1800, &[PrepareLand]),
        of(0x1_400f_57c0, &[PrepareLand]),
        of(0x1_41ca_3a10, &[FinishFiles]),
        quiet(0x1_4040_eff0, &[0]),
        of(0x1_400f_b360, &[HideLoadingScreen]),
        of(0x1_40f0_6120, &[FindActorsNearby]),
        // The world of physics of the cell. There is none, so that nothing more happens with it.
        of(0x1_403b_49a0, &[SettlePhysics]),
        of(0x1_4075_7fe0, &[ResumePaths]),
        of(0x1_424a_5150, &[ResumePaths]),
        of(0x1_4108_6d90, &[ResumeCombat]),
        of(0x1_40d2_45d0, &[DeleteLeftovers]),
        quiet(0x1_4281_01e0, &[0]),
        of(0x1_41ba_5b50, &[DeleteLeftovers]),
        of(0x1_40f0_d120, &[LandFlyers]),
        quiet(0x1_4064_1000, &[0]),
        of(0x1_407f_a810, &[StartQuests]),
        of(0x1_4137_3a00, &[ResumeScripts]),
        of(0x1_41b2_0fc0, &[ResumeScripts]),
        of(0x1_40cf_3b20, &[DeleteUnused]),
        of(0x1_4043_6800, &[TellScripts]),
        quiet(0x1_407d_7cb0, &[0]),
        quiet(0x1_400f_cf20, passed),
        quiet(0x1_4008_a130, &[0]),
        of(0x1_400f_bd00, &[DropPassedCells]),
        of(0x1_40b9_6960, &[ResetPipBoy]),
        quiet(0x1_41d0_b390, &[0]),
        quiet(0x1_41d0_e6d0, &[0]),
        quiet(0x1_41d0_b3b0, &[0]),
        of(0x1_402a_dde0, &[CutLimbs]),
        of(0x1_402a_dc00, &[CutLimbs]),
        quiet(0x1_40a0_ba50, &[0]),
        of(0x1_40cf_ace0, &[Tell]),
        of(0x1_40cf_afe0, &[Tell]),
    ]
}

/// Loads a made-up save, whose only changed form is not there. `request` is what was asked for.
fn load(request: u32) -> Vec<LoadStep> {
    /// Where the lists of cells are that were passed, and of limbs that wait to be cut. The latter are in a large
    /// object, which says by two numbers whether there are any.
    const PASSED: usize = 0x1_400f_cf20;
    const LIMBS: [usize; 2] = [0x82c0, 0x8340];

    let mut loader = Loader::new();
    // `BGSSaveLoadGame::LoadGame` and `BGSSaveLoadManager::EndLoadGame`.
    const LOAD: usize = 0x1_40cd_e9f0;
    const END: usize = 0x1_40cf_2330;
    for address in [LOAD, END] {
        loader.restore(address);
    }
    loader.replace(0x1_40cd_a3e0, read_places as *const c_void);
    loader.replace(0x1_40d0_6370, read_form_header as *const c_void);

    let save = make_save(&loader);
    // An inner cell, and a player in it.
    let cell = object(&[(0x40, 1)]);
    let grid = object(&[]);
    put(&loader, WORLD, object(&[(0x58, cell), (0x18, grid)]));
    put(&loader, 0x1_45aa_4388, object(&[(0xb8, cell)]));
    put(&loader, VATS, object(&[(0x40, 1)]));
    // The camera, the effects of the picture, and the quests that the story teller knows.
    put(&loader, 0x1_45aa_4358, object(&[(0x140, object(&[]))]));
    put(&loader, 0x1_4672_20e8, object(&[(0x18, object(&[]))]));
    put(&loader, 0x1_458d_0778, object(&[]));
    // `TESDataHandler`.
    put(&loader, 0x1_458c_f080, object(&[]));
    let limbs = Box::leak(vec![0usize; 0x2000].into_boxed_slice());
    limbs[LIMBS[1] / 8] = 1;
    put(&loader, 0x1_458d_4bd0, limbs.as_ptr() as usize);

    let stand_ins = load_stand_ins();
    let passed = stand_ins.iter().find(|stand_in| stand_in.address == PASSED).unwrap().answers[0];
    let counters = [(0x1_400f_bd00, passed + 0x10), (0x1_402a_dc00, limbs.as_ptr() as usize + LIMBS[1])];
    steps(&mut loader, &stand_ins, &counters, |loader| {
        type Load = unsafe extern "win64" fn(usize, usize, bool, usize) -> bool;
        loader.ask_for(request);
        // SAFETY: the signatures of the two functions, which get objects of theirs, and a file that nothing reads.
        unsafe {
            assert!(loader.game.function::<Load>(LOAD)(save, object(&[]), false, object(&[])));
            loader.game.function::<crate::WithManager>(END)(&raw const *loader.manager);
        }
    })
}

#[test]
#[ignore = "needs the game's executable"]
fn a_save_is_loaded_in_the_same_order() {
    // From the main menu, and the last quicksave while playing. Only the loading screen differs.
    for request in [0, 0x100] {
        assert_eq!(load(request), LoadStep::ORDER);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn a_game_is_saved_in_the_same_order() {
    use SaveStep::{
        BeginSaving, CloseQuickContainer, FinishCells, FinishWork, ForgetExpired, PauseFiles, PausePaths,
        ReleaseActors, ResumeScripts, ResumeWork, SaveForms, SaveParts, ShowPlayer, StopScripts, WriteHeader,
        WriteNumbers,
    };
    /// `BGSSaveLoadManager::SaveGameOnMemory`, and the parts of it that run too.
    const SAVE_GAME: usize = 0x1_40ce_d400;
    const PARTS: [usize; 3] = [0x1_40cf_1e50, 0x1_40cf_1fa0, 0x1_40cd_e4f0];

    let mut loader = Loader::new();
    for address in PARTS {
        loader.restore(address);
    }
    make_save(&loader);
    put(&loader, WORLD, object(&[]));
    let stand_ins = [
        of(0x1_40d9_6fc0, &[ShowPlayer]),
        of(0x1_401d_38e0, &[FinishCells]),
        quiet(0x1_424a_4830, &[0]),
        of(0x1_424a_50e0, &[PausePaths]),
        of(0x1_41ca_40a0, &[PauseFiles]),
        of(0x1_4137_32a0, &[StopScripts]),
        quiet(0x1_412b_83f0, &[0]),
        of(0x1_4018_c340, &[ReleaseActors]),
        of(0x1_40d5_8160, &[FinishWork]),
        of(0x1_4137_39c0, &[BeginSaving]),
        of(0x1_41b2_0f60, &[BeginSaving]),
        quiet(0x1_4034_1d20, &[0]),
        of(0x1_4034_3220, &[CloseQuickContainer]),
        of(0x1_40cd_d220, &[ForgetExpired]),
        of(0x1_40cf_2b00, &[WriteHeader]),
        quiet(0x1_40ce_ea70, &[0]),
        quiet(0x1_40cd_9e00, &[0]),
        quiet(0x1_40cd_a090, &[0]),
        quiet(0x1_40cd_f570, &[0]),
        quiet(0x1_40cd_a4c0, &[0]),
        quiet(0x1_40cd_a530, &[0]),
        quiet(0x1_40cd_a410, &[0]),
        of(0x1_40ce_4510, &[SaveParts(Group::First), SaveParts(Group::Second), SaveParts(Group::Third)]),
        // This finds the forms that have changed. There are none.
        of(0x1_40ce_1200, &[SaveForms]),
        of(0x1_40cd_b3e0, &[WriteNumbers]),
        of(0x1_40ce_9d60, &[WriteNumbers]),
        of(0x1_41ca_4100, &[ResumeWork]),
        of(0x1_424a_5150, &[ResumeWork]),
        quiet(0x1_412b_8400, &[0]),
        of(0x1_4137_3a00, &[ResumeScripts]),
        of(0x1_41b2_0fc0, &[ResumeScripts]),
    ];
    let found = steps(&mut loader, &stand_ins, &[], |loader| {
        type Save = unsafe extern "win64" fn(*const Memory, usize, i32, u32, bool) -> bool;
        // SAFETY: the signature of the function. The file is an object that begins with its name.
        let is_saved =
            unsafe { loader.game.function::<Save>(SAVE_GAME)(&raw const *loader.manager, object(&[]), -1, 0, false) };
        assert!(is_saved);
    });
    assert_eq!(found, SaveStep::ORDER);
    assert!(world().files.is_empty());
}
