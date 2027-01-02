//! The player aims, and looks out from behind corners, as in the game.

use std::cell::{Cell, RefCell};

use f4_ai::life::{Gun, Posture, Stance};
use f4_core::random::Random;
use f4_forms::equipment::{WeaponKind, WeaponStats};
use f4_gameplay::armed::{
    Action, Deed, Others,
    sights::{
        Aiming, AimingPlace, BlurRules, Cover, CoverRules, Obstacle, Peek, Site, SteadyRules, Surroundings,
        after_loading, can_use_cover, free_part,
    },
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    forms::loaded,
    scene::{self, Note, Person, STAND_INS, Scene, at, chance, did, pick, played},
    stage::{Object, offset, replaced},
};

/// One thing that happened, in either.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// Somebody looked along a way: from where, how far, and whether for a shot.
    Reached([u32; 6], bool),
    Changed(u32),
}

/// What the stand-ins answer.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    seed: u32,
    eyes: [f32; 3],
    look: [f32; 3],
    eye_level: f32,
    upright: f32,
    low: f32,
    heading: f32,
    sees_themselves: bool,
    fights_from_furniture: bool,
    faces_talker: bool,
    graph_lowers: Option<bool>,
    holds_trigger: bool,
    holds_aim: bool,
    is_vats_open: bool,
    is_at_workbench: bool,
}

thread_local! {
    static KNOWN: Cell<Known> = Cell::new(Known::default());
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

fn bits([x, y, z]: [f32; 3], [a, b, c]: [f32; 3]) -> [u32; 6] {
    [x, y, z, a, b, c].map(f32::to_bits)
}

/// How far one gets on a way. It only depends on the way, so that both sides get the same.
fn reach(from: [f32; 3], way: [f32; 3], is_shot: bool) -> f32 {
    let numbers = bits(from, way);
    EVENTS.with_borrow_mut(|events| events.push(Event::Reached(numbers, is_shot)));
    let mix = |sum: u32, number: &u32| (sum ^ number).wrapping_mul(0x0100_0193).rotate_left(7);
    let number = numbers.iter().fold(KNOWN.get().seed ^ u32::from(is_shot), mix);
    [1.0, 1.0, 0.25, 0.75][number as usize % 4]
}

fn note_change(state: u32) {
    EVENTS.with_borrow_mut(|events| events.push(Event::Changed(state)));
}

/// Our side.
struct Ours(Scene);

impl Others for Ours {
    fn act(&mut self, deed: Deed) {
        self.0.act(deed);
    }

    fn animate(&mut self, action: Action, posture: &mut Posture) -> bool {
        self.0.animate(action, posture)
    }

    fn is_unequipping(&self) -> bool {
        false
    }
}

impl Surroundings for Ours {
    fn reach(&mut self, from: Vec3, way: Vec3, is_shot: bool) -> f32 {
        reach(from.to_array(), way.to_array(), is_shot)
    }

    fn change(&mut self, gun: Gun, _: &mut Posture) {
        note_change(gun as u32);
    }
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

/// `iSyncSightedState`.
const SIGHTED: usize = 0x1_458d_5228;
/// The names of menus that the game asks for here.
const SCOPE_MENU: usize = 0x10;

answers! {
    0x1_41ba_cca0 view(_camera: usize, _: f32, _: f32, place: &mut [f32; 3], along: &mut [f32; 3]) -> bool {
        (*place, *along) = (KNOWN.get().eyes, KNOWN.get().look);
        true
    }
    0x1_40ef_fe20 reach_in_game(from: &[f32; 3], way: &[f32; 3], is_shot: bool) -> f32 { reach(*from, *way, is_shot) }
    0x1_40e0_5100 change(_player: usize, state: u32) -> bool { note_change(state); true }
    0x1_40f0_0090 cover_sound(raises: bool) { did(Deed::PlayCoverSound { raises }); }
    0x1_412b_e3f0 menu_sound(_sound: usize, _: bool) { did(Deed::PlayCoverSound { raises: true }); }
    0x1_40f4_2fe0 do_action(_controls: usize, number: u32, _: u32) -> bool {
        const SNEAK: u32 = 0x30;
        const AIM: u32 = 0x6e;
        let action = match number {
            SNEAK => Action::ToggleSneaking,
            AIM => Action::Aim,
            other => scene::action(other),
        };
        scene::begins(action)
    }
    0x1_40e0_4f60 perform(_player: usize, number: u32, _: usize) -> bool { scene::begins(scene::action(number)) }
    0x1_40d8_6da0 eyes_in_stance(_player: usize, stance: &[u8; 3]) -> f32 {
        match stance {
            [0, 1, 0] => KNOWN.get().upright,
            [1, 0, 0] => KNOWN.get().low,
            other => panic!("a stance {other:?}"),
        }
    }
    0x1_40d8_cd80 move_by(_player: usize, seconds: f32, step: &[f32; 3], _: bool) {
        did(Deed::Step { step: Vec3::from_array(*step), seconds });
    }
    0x1_4000_ac90 resolve(_handle: usize, to: &mut usize) -> bool {
        static TALKER: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| scene::leaked(0x200));
        // SAFETY: the object is never freed, and counts who holds on to it there.
        unsafe { ((*TALKER + 0x28) as *mut u32).write(0x200) };
        *to = *TALKER;
        true
    }
    0x1_40da_b700 is_in_cone(_player: usize, _place: usize, _angle: f32) -> bool { KNOWN.get().faces_talker }
    0x1_4040_f6f0 distance(_player: usize, _other: usize, _: bool, _: bool, _: bool) -> f32 { 1.0 }
    0x1_40e7_5ff0 is_in_furniture(_process: usize) -> bool { KNOWN.get().fights_from_furniture }
    0x1_4081_d3f0 set_graph_number(_graph: usize, name: usize, value: i32) -> bool {
        assert_eq!(name, SIGHTED);
        did(Deed::SetSighted(value != 0));
        true
    }
    0x1_40d7_2540 stop_sprinting(_player: usize) { did(Deed::StopSprinting); }
    0x1_4204_c870 name_of_vats() -> usize { 0 }
    0x1_4204_2160 is_menu_open(_menus: usize, _name: usize) -> bool { KNOWN.get().is_vats_open }
    0x1_4124_e7f0 camera_is(_camera: usize, _state: u32) -> bool { KNOWN.get().is_at_workbench }
    0x1_4204_c1b0 name_of_scope() -> usize { SCOPE_MENU }
    0x1_4204_f590 send(menu: usize, kind: u32, reason: u32) {
        assert_eq!(menu, SCOPE_MENU);
        did(if kind == 1 { Deed::OpenScope } else { Deed::TellScope { is_sighted: reason == 0 } });
    }
    0x1_40f4_3c70 holds_trigger(_controls: usize) -> bool { KNOWN.get().holds_trigger }
    0x1_40f4_3c90 holds_aim(_controls: usize) -> bool { KNOWN.get().holds_aim }
    0x1_40bb_7aa0 sight_sound(_weapon: usize, reason: u32) { did(Deed::PlaySightSound { is_sighted: reason == 0 }); }
    0x1_40ef_f8c0 end_blur(_player: usize) { did(Deed::EndBlur); }
    0x1_40a5_01a0 name_of_sights() -> usize { 0 }
    0x1_40ae_1ff0 show_sights(_name: usize) { did(Deed::ShowSights(true)); }
    0x1_40ae_2030 hide_sights(_name: usize) { did(Deed::ShowSights(false)); }
}

extern "win64" fn eye_level(_player: usize) -> f32 {
    KNOWN.get().eye_level
}

extern "win64" fn heading(_player: usize) -> f32 {
    KNOWN.get().heading
}

extern "win64" fn sees_themselves(_player: usize) -> bool {
    KNOWN.get().sees_themselves
}

/// What the graph has as `iSyncGunDown`.
extern "win64" fn graph_lowers(_graph: usize, _name: u32, to: &mut bool) -> bool {
    if let Some(is_down) = KNOWN.get().graph_lowers {
        *to = is_down;
    }
    KNOWN.get().graph_lowers.is_some()
}

/// Where the player has what is kept about corners.
mod place {
    pub const HOME: usize = 0x698;
    pub const OUTSIDE: usize = 0x6a4;
    pub const MOVING: usize = 0x6b0;
    pub const BLOCKED_FOR: usize = 0x6b8;
    pub const PEEK: usize = 0x6bc;
    pub const IS_BLOCKED: usize = 0x6c0;
}

fn any_place(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([0; 3].map(|_| random.between(-size, size)))
}

fn any_known(feet: Vec3, random: &mut Random) -> Known {
    let heading = random.between(-3.0, 3.0);
    Known {
        seed: random.number(),
        eyes: (feet + any_place(random, 50.0)).to_array(),
        look: any_place(random, 1.0).normalize().to_array(),
        eye_level: random.between(50.0, 120.0),
        upright: random.between(100.0, 120.0),
        low: random.between(50.0, 80.0),
        heading,
        sees_themselves: chance(random, 6),
        fights_from_furniture: chance(random, 3),
        faces_talker: chance(random, 6),
        graph_lowers: (!chance(random, 6)).then(|| chance(random, 2)),
        holds_trigger: chance(random, 2),
        holds_aim: chance(random, 2),
        is_vats_open: chance(random, 4),
        is_at_workbench: chance(random, 4),
    }
}

fn site(known: &Known, feet: Vec3) -> Site {
    let eyes = Vec3::from_array(known.eyes).with_z(known.eye_level + feet.z);
    Site {
        feet,
        heading: known.heading,
        eyes,
        look: Vec3::from_array(known.look),
        upright_eyes: known.upright,
        faces_talker: known.faces_talker,
        graph_lowers: known.graph_lowers,
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn the_player_looks_out_the_same() {
    /// `PlayerCharacter::UpdateCover`, `CanEnterIronSights`, `SetInIronSightsImpl` and `SetReloadingImpl`.
    const UPDATE: usize = 0x1_40ef_c080;
    const CAN_AIM: usize = 0x1_40ef_c560;
    const SET: usize = 0x1_40ec_1110;
    const LOADED: usize = 0x1_40ec_13a0;
    const TALK: usize = 0x1_458c_eb30;
    const IS_TALKING: usize = 0x4c;
    const CONTROLS: usize = 0x1_459d_a218;
    const VATS: usize = 0x1_458e_2a30;
    const MENUS: usize = 0x1_458d_0898;
    const SCREEN: usize = 0x1_45aa_4358;
    /// The label of weapons with sounds of their own for corners.
    const LABEL: usize = 0x1_459d_bd18;
    const SPRINTS: usize = 0xe00;
    const STATE: usize = 0x128;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let rules: CoverRules = game.settings(0);
    // How many steps there are is a whole number, which the game does not check.
    let rules =
        CoverRules { steps: rules.steps.rem_euclid(12), steps_if_over: rules.steps_if_over.rem_euclid(4), ..rules };
    let mut random = Random::new(77);
    let mut peeks = [0; 4];
    let mut talk = Object::new(0x100);
    let answers = [STAND_INS, ANSWERS].concat();
    // SAFETY: as for drawing. The numbers are the values of two settings.
    unsafe {
        *game.global::<i32>(0x1_4372_90f0) = rules.steps;
        *game.global::<i32>(0x1_4372_9108) = rules.steps_if_over;
        *game.global::<usize>(TALK) = talk.address();
        *game.global::<usize>(CONTROLS) = scene::leaked(0x400);
        *game.global::<usize>(VATS) = scene::leaked(0x100);
        *game.global::<usize>(MENUS) = scene::leaked(0x100);
        *game.global::<usize>(LABEL) = scene::leaked(0x200);
        *game.global::<usize>(SCREEN) = scene::leaked(0x200);
        replaced(game, &answers, || {
            let game = &*functions;
            for round in 0..super::rounds(1500) {
                let mut person = Person::new(forms, game, 1, &mut random);
                person.become_player(game);
                let functions = &mut person.body.functions;
                functions[0x6e8 / 8] = eye_level as *const _;
                functions[0x638 / 8] = heading as *const _;
                functions[0x470 / 8] = sees_themselves as *const _;
                let graph = [graph_lowers as *const () as usize; 0x20];
                person.body.actor.set(0x48, graph.as_ptr());
                let stats: WeaponStats = person.held[0].stats;
                let mut posture = scene::posture(&mut random);
                let mut cover = Cover::default();
                person.body.actor.set(place::MOVING, f32::MIN);
                person.set_posture(&posture);
                let mut feet = any_place(&mut random, 3000.0);
                for step in 0..20 {
                    let known = any_known(feet, &mut random);
                    KNOWN.set(known);
                    feet += any_place(&mut random, 8.0);
                    person.body.actor.set(offset::LOCATION, feet.to_array());
                    posture.stance = Stance::from_number(random.below(2) as u8);
                    if chance(&mut random, 5) {
                        posture.weapon = scene::posture(&mut random).weapon;
                        posture.gun = scene::posture(&mut random).gun;
                    }
                    person.set_posture(&posture);
                    talk.set(IS_TALKING, known.faces_talker);
                    let sprints = chance(&mut random, 4);
                    person.body.actor.set(SPRINTS, u8::from(sprints) << 3);
                    let mut scene = Scene::random(&mut random);
                    scene.beginnings.iter_mut().for_each(|beginning| beginning.weapon = None);
                    let site = site(&known, feet);
                    let seconds = pick(&[0.016, 0.05, 0.2], &mut random);
                    let (what, flag) = (random.below(5), chance(&mut random, 2));
                    let player = person.body.address();
                    let mut answer = false;
                    EVENTS.take();
                    let theirs = played(&scene, || match what {
                        0 | 1 => game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(player, seconds),
                        2 => answer = game.function::<unsafe extern "win64" fn(usize) -> bool>(CAN_AIM)(player),
                        3 => {
                            let set = game.function::<unsafe extern "win64" fn(usize, bool) -> bool>(SET);
                            answer = set(player + STATE, flag);
                        }
                        _ => game.function::<unsafe extern "win64" fn(usize, bool)>(LOADED)(player + STATE, false),
                    });
                    let their_events = EVENTS.take();

                    let can_use = can_use_cover(Some(&stats), posture.weapon, known.sees_themselves);
                    let mut ours = Ours(scene);
                    let is_here = match what {
                        0 | 1 => {
                            cover.update(&rules, can_use, &site, &mut posture, seconds, &mut ours);
                            false
                        }
                        2 => {
                            let place = if can_use {
                                AimingPlace::Ground
                            } else if known.fights_from_furniture {
                                AimingPlace::Furniture { sees_themselves: known.sees_themselves }
                            } else {
                                AimingPlace::Other
                            };
                            cover.can_aim(&rules, place, &site, &mut posture, &mut ours)
                        }
                        3 => {
                            let aiming = Aiming {
                                weapon: Some(&stats),
                                is_sprinting: sprints,
                                is_vats_open: known.is_vats_open,
                                is_in_vats: false,
                                is_at_workbench: known.is_at_workbench,
                                holds_trigger: known.holds_trigger,
                            };
                            let changes = aiming.set(flag, &mut posture, &mut ours);
                            if changes {
                                if can_use && flag {
                                    cover.enter(&rules, &site, &mut posture, &mut ours);
                                } else if can_use {
                                    cover.leave(&rules, &site, known.low, &mut posture, &mut ours);
                                }
                                aiming.finish(flag, &mut ours);
                            }
                            changes
                        }
                        _ => {
                            if let Some(action) = after_loading(Some(&stats), known.holds_aim, known.holds_trigger) {
                                ours.animate(action, &mut posture);
                            }
                            false
                        }
                    };
                    let context = format!("round {round}, step {step}: {what} {flag} {known:?} {cover:?}");
                    assert_eq!(EVENTS.take(), their_events, "{context}");
                    assert_same(&ours.0.notes, &theirs, &context);
                    assert_eq!(is_here, answer, "{context}");
                    assert_eq!(posture.gun, person.posture().gun, "{context}");
                    let kept = &person.body.actor;
                    let peek = [None, Some(Peek::Over), Some(Peek::Left), Some(Peek::Right)];
                    let number: u32 = kept.get(place::PEEK);
                    assert_eq!(cover.peek(), peek[number as usize], "{context}");
                    assert_eq!(cover.is_blocked(), kept.get::<bool>(place::IS_BLOCKED), "{context}");
                    peeks[number as usize] += 1;
                }
            }
        });
    }
    assert!(peeks.iter().all(|&count| count > 100), "{peeks:?}");
    let _ = (place::HOME, place::OUTSIDE, place::BLOCKED_FOR);
}

/// Steps to the side are turned with another way to calculate, so that they only are nearly the same.
fn assert_same(ours: &[Note], theirs: &[Note], context: &str) {
    assert_eq!(ours.len(), theirs.len(), "{ours:?} {theirs:?} {context}");
    for (ours, theirs) in ours.iter().zip(theirs) {
        if let (Note::Did(Deed::Step { step, seconds }), Note::Did(Deed::Step { step: other, seconds: time })) =
            (ours, theirs)
        {
            assert!(step.distance(*other) < 1e-3 && seconds == time, "{ours:?} {theirs:?} {context}");
        } else {
            assert_eq!(ours, theirs, "{context}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn what_is_in_the_way_counts_the_same() {
    /// `CalculatePickHitFraction`, and what it asks.
    const REACH: usize = 0x1_40ef_fe20;
    thread_local! {
        static HIT: Cell<(bool, f32, usize)> = const { Cell::new((true, 1.0, 0)) };
        static PERSON: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    }
    extern "win64" fn way_of_body(_: usize, _: usize, _: usize, _: usize, whom: &mut usize, part: &mut f32) -> bool {
        let (is_free, at, hit) = HIT.get();
        (*whom, *part) = (hit, at);
        is_free
    }
    extern "win64" fn is_dead(_: usize, _: bool) -> bool {
        PERSON.get().0
    }
    extern "win64" fn is_hostile(_: usize, _: usize) -> bool {
        PERSON.get().1
    }

    let mut game = game();
    let forms = loaded(&mut game);
    let functions: *const Game = &raw const *game;
    let mut random = Random::new(4);
    let person = Person::new(forms, &game, 0, &mut random);
    let mut other = Object::new(0x1000);
    let table = vec![0_usize; 0x200].leak();
    table[0x600 / 8] = is_dead as *const () as usize;
    other.set(0, table.as_ptr());
    let answers = [
        (0x1_410b_16a0, way_of_body as *const std::ffi::c_void),
        (0x1_40d9_1080, is_hostile as *const std::ffi::c_void),
    ];
    let _ = (person, at::<u8> as fn(usize) -> u8);
    // SAFETY: as above.
    unsafe {
        replaced(&mut game, &answers, || {
            let reach = (*functions).function::<unsafe extern "win64" fn(&[f32; 3], &[f32; 3], bool) -> f32>(REACH);
            for case in 0..32 {
                let [is_free, is_somebody, is_dead, is_hostile, is_person] =
                    [0, 1, 2, 3, 4].map(|bit| case >> bit & 1 != 0);
                other.set(0x1a, if is_person { 0x41_u8 } else { 0x40 });
                HIT.set((is_free, 0.5, if is_somebody { other.address() } else { 0 }));
                PERSON.set((is_dead, is_hostile));
                let theirs = reach(&[0.0; 3], &[1.0; 3], false);
                let is_target = !is_free && is_somebody && is_person && (is_dead || is_hostile);
                assert_eq!(free_part(Some(Obstacle { at: 0.5, is_target })), theirs, "{case:#b}");
            }
        });
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_focus_follows_the_same() {
    /// `PlayerCharacter::UpdateImageSpaceIronsights`.
    const UPDATE: usize = 0x1_40ef_f740;
    const SECONDS: usize = 0x1_45b5_b6d0;
    const FOCUS: usize = 0xa20;
    const STRENGTH: usize = 0x68;
    const STATE: usize = 0x134;

    let game = game();
    let rules: BlurRules = game.settings(0);
    let mut random = Random::new(8);
    let mut player = Object::new(0xe10);
    let mut effect = Object::new(0x80);
    player.set(FOCUS, effect.address());
    player.set(STATE, (Gun::Aiming as u32) << 14);
    for _ in 0..20_000 {
        let now = pick(&[0.0, random.between(0.0, 4000.0), random.between(0.0, 200.0)], &mut random);
        let wanted = pick(&[now, random.between(0.0, 6000.0), random.between(0.0, 100.0)], &mut random);
        let seconds = random.between(0.0, 0.1);
        effect.set(STRENGTH, now);
        // SAFETY: a number in the image, and the signature of the original.
        unsafe {
            *game.global::<f32>(SECONDS) = seconds;
            game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(player.address(), wanted);
        }
        let theirs: f32 = effect.get(STRENGTH);
        assert_eq!(rules.focus(now, wanted, seconds).to_bits(), theirs.to_bits(), "{now} {wanted} {seconds}");
    }
}

#[test]
fn a_breath_steadies_the_weapon() {
    let rules = SteadyRules { change_per_second: 2.0 };
    assert_eq!(rules.sway(1.0, true, 0.25), 0.5);
    assert_eq!(rules.sway(0.25, true, 0.25), 0.0);
    assert_eq!(rules.sway(0.25, false, 0.25), 0.75);
    assert_eq!(rules.sway(0.75, false, 0.25), 1.0);
}

#[test]
fn only_guns_go_on_after_loading() {
    let gun = WeaponStats { kind: Some(WeaponKind::Gun), ..WeaponStats::default() };
    let bow = WeaponStats { kind: Some(WeaponKind::Bow), ..gun };
    assert_eq!(after_loading(Some(&gun), true, true), Some(Action::Aim));
    assert_eq!(after_loading(Some(&gun), false, true), Some(Action::FireOnce));
    assert_eq!(after_loading(Some(&gun), false, false), None);
    assert_eq!(after_loading(Some(&bow), true, true), None);
}
