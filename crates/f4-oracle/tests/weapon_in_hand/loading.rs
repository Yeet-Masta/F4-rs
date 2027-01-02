//! Rounds go into weapons and leave them.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;
use f4_forms::{FormId, equipment::WeaponKind};
use f4_gameplay::{
    armed::{
        Action, Deed, Others,
        loading::{Habits, Loader, LoadingRules, Magazine, PlayersGun, Shooter, Supply, attack_with},
    },
    inventory::{Inventory, Marks, Particulars, Stack},
};
use f4_oracle::game::{Game, game};

use super::{
    forms::{Loaded, loaded},
    scene::{self, Note, Person, STAND_INS, Scene, at, chance, did, pick, played},
    stage::{Object, replaced},
};

/// Where the game keeps the ammunition and the rounds of a weapon that is held.
const AMMO: usize = 0x10;
const ROUNDS: usize = 0x18;

/// What the stand-ins know of what somebody has.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    /// The ammunition for the game, or nothing if they have none.
    item: usize,
    count: u32,
    cell_factor: f32,
    takes_ammo: bool,
    loads_things: bool,
    is_lucky: bool,
    is_immortal: bool,
    uses_furniture: bool,
    fights_from_it: bool,
    is_spared: bool,
    is_vats_open: bool,
}

thread_local! {
    static KNOWN: Cell<Known> = const { Cell::new(Known {
        item: 0, count: 0, cell_factor: 1.0, takes_ammo: false, loads_things: false, is_lucky: false,
        is_immortal: false, uses_furniture: false, fights_from_it: false, is_spared: false, is_vats_open: false,
    }) };
    /// The numbers of the forms at the addresses that the game hands on.
    static NUMBERS: RefCell<Vec<(usize, FormId)>> = const { RefCell::new(Vec::new()) };
}

fn number_of(address: usize) -> FormId {
    let find = |numbers: &Vec<(usize, FormId)>| numbers.iter().find(|(other, _)| *other == address).map(|(_, id)| *id);
    NUMBERS.with_borrow(find).unwrap_or(FormId(0))
}

fn ammo_of(address: usize) -> Option<FormId> {
    (address != 0).then(|| number_of(address))
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

const NO_STACK: u32 = u32::MAX;

answers! {
    0x1_403f_df70 item(_actor: usize, _ammo: usize) -> usize { KNOWN.get().item }
    0x1_403f_b480 count(_actor: usize, ammo: usize) -> u32 { if ammo == 0 { 0 } else { KNOWN.get().count } }
    0x1_40df_df90 take_ammo(_actor: usize, index: u32) -> bool {
        did(Deed::TakeAmmo(f4_ai::combat::attacks::EquipIndex(index)));
        KNOWN.get().takes_ammo
    }
    // The first question is about cells, and the other one about luck.
    0x1_4056_0d00 ask_perks(question: u32, _owner: usize, _about: usize, answer: &mut f32) {
        match question {
            0x7d => *answer *= KNOWN.get().cell_factor,
            _ => *answer = if KNOWN.get().is_lucky { 1.0 } else { -1.0 },
        }
    }
    0x1_41b1_2ec0 chance_of_one() -> f32 { 0.5 }
    0x1_40e1_c0b0 lay_down(
        _: usize, _actor: usize, what: &usize, _count: u32, _slot: usize, stack: u32, _: bool, _: bool, _: bool,
        _: bool, _: usize
    ) -> bool {
        LAID_DOWN.set(stack);
        did(Deed::LayDownAmmo(ammo_of(*what)));
        true
    }
    0x1_40e1_bcd0 take_cell(
        _: usize, _actor: usize, what: &usize, stack: u32, _count: u32, _slot: usize, _: bool, _: bool, _: bool,
        _: bool, _: bool
    ) -> bool {
        // Laying down the other one comes first, and both are one deed.
        scene::forget_last();
        let from = LAID_DOWN.get();
        let from = (from != NO_STACK).then_some(from as usize);
        did(Deed::ChangeCell { ammo: number_of(*what), from, to: stack as usize });
        true
    }
    0x1_401c_1980 show_rounds(_body: usize, _part: u32, _name: usize, count: u32) { did(Deed::ShowRounds(count)); }
    0x1_40d6_e1a0 renew_hum(_actor: usize, _weapon: usize, index: u32) {
        did(Deed::RenewHum(f4_ai::combat::attacks::EquipIndex(index)));
    }
    0x1_4089_db20 disarm(_fight: usize, _: usize) { did(Deed::Disarm); }
    0x1_40e0_07c0 attack_state(_actor: usize, _index: u32) -> u32 { 0 }
    0x1_40e0_8900 stop_attack(_actor: usize, index: u32, _state: u32) {
        did(Deed::StopAttack(f4_ai::combat::attacks::EquipIndex(index)));
    }
    0x1_403f_b430 drain(_actor: usize, ammo: usize, _which: usize, change: usize, _same: usize, _: bool) {
        did(Deed::DrainCell { ammo: number_of(ammo), left: at(change + 0x10) });
    }
    0x1_409c_b2f0 is_battery(_ammo: usize) -> bool { false }
    0x1_4030_d220 loads_things(_ammo: usize) -> bool { KNOWN.get().loads_things }
    0x1_4000_ac90 furniture(_handle: &u32, to: &mut usize) -> bool {
        static FURNITURE: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| scene::leaked(0x200));
        /// Where a reference counts who holds on to it. The game lets go of it each time.
        const HOLDERS: usize = 0x28;
        // SAFETY: the object is never freed, and has a number there.
        unsafe { ((*FURNITURE + HOLDERS) as *mut u32).write(0x200) };
        *to = if KNOWN.get().uses_furniture { *FURNITURE } else { 0 };
        *to != 0
    }
    0x1_4031_5370 fights_from_it(_furniture: usize) -> bool { KNOWN.get().fights_from_it }
    0x1_4008_a430 own_data(_extra: usize) -> usize { 0 }

    // Only for the player.
    0x1_40ea_3ba0 is_immortal() -> bool { KNOWN.get().is_immortal }
    0x1_40ec_2130 begin_message(_: usize, _: bool, _: bool) {}
    0x1_40ec_2180 end_message(_: usize) {}
    0x1_401b_0bb0 tell_inventory(_list: usize, _event: usize) { did(Deed::TellInventory); }
    0x1_403f_bb00 give(_actor: usize, ammo: usize, _extra: usize, count: u32, _: usize, _: usize, _: usize) {
        did(Deed::Give { ammo: number_of(ammo), count });
    }
    0x1_4204_c870 name_of_vats() -> usize { 0 }
    0x1_4204_2160 is_menu_open(_menus: usize, _name: usize) -> bool { KNOWN.get().is_vats_open }
    0x1_4126_4f40 open_menu(_reference: usize, _mode: u32, _: u32) { did(Deed::OpenAmmoMenu); }
    0x1_40ae_20c0 tell_reloaded() { did(Deed::TellReloaded); }
}

thread_local! {
    static LAID_DOWN: Cell<u32> = const { Cell::new(0) };
}

/// Takes things out of what somebody has: a virtual function of theirs.
extern "win64" fn remove(_actor: usize, _to: usize, what: usize) -> usize {
    /// Where the order has its stacks and how many there are, the object and the count.
    const STACK: usize = 8;
    const STACKS: usize = 0x18;
    const OBJECT: usize = 0x20;
    const COUNT: usize = 0x28;
    let object = number_of(at(what + OBJECT));
    did(if at::<u32>(what + STACKS) == 0 {
        Deed::Spend { what: object, count: at(what + COUNT) }
    } else {
        Deed::RemoveCell { ammo: object, stack: at::<u32>(what + STACK) as usize }
    });
    0
}

/// Whether somebody has a label: a function of what they have of labels.
extern "win64" fn is_spared(_labels: usize, _label: usize, _data: usize) -> bool {
    KNOWN.get().is_spared
}

/// What somebody has of some ammunition, for both.
struct Things {
    inventory: Inventory,
    _objects: Vec<Object>,
}

impl Things {
    /// Some stacks with cells of different strength. `item` is that of the game.
    fn random(ammo: FormId, address: usize, game: &Game, loaded: &Loaded, random: &mut Random) -> (Self, usize) {
        const NEW_EXTRA: usize = 0x1_4008_0750;
        const SET_HEALTH: usize = 0x1_4008_6ec0;

        let stacks: Vec<(u32, Option<f32>, bool)> = (0..1 + random.below(4))
            .map(|_| {
                let health = chance(random, 2).then(|| pick(&[0.0, 0.25, 0.5, 0.75, 0.003], random));
                (1 + random.below(40), health, chance(random, 3))
            })
            .collect();
        let mut inventory = Inventory::default();
        let mut objects = Vec::new();
        let mut next = 0_usize;
        for &(count, health, is_worn) in stacks.iter().rev() {
            let mut stack = Object::new(0x30);
            let extra = Object::new(0x40);
            // SAFETY: the signatures are those of the original.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize) -> usize>(NEW_EXTRA)(extra.address());
                if let Some(health) = health {
                    game.function::<unsafe extern "win64" fn(usize, f32)>(SET_HEALTH)(extra.address(), health);
                }
            }
            stack.set(8, 1000_u32);
            stack.set(0x10, next);
            stack.set(0x18, extra.address());
            stack.set(0x20, count);
            stack.set(0x24, u16::from(is_worn));
            next = stack.address();
            objects.extend([stack, extra]);
        }
        for (place, (count, health, is_worn)) in (1..).zip(stacks) {
            // Stacks would join that are the same.
            let mut particulars = Particulars { origin: Some(FormId(place)), ..Particulars::default() };
            if let Some(health) = health {
                particulars.item.set_health(health);
            }
            let mut stack = Stack::new(count, particulars);
            stack.marks.set(Marks::of_slot(0), is_worn);
            inventory.add(ammo, stack, &loaded.forms);
        }
        let mut item = Object::new(0x10);
        item.set(0, address);
        item.set(8, next);
        let at = item.address();
        objects.push(item);
        (Self { inventory, _objects: objects }, at)
    }
}

/// One weapon, with what both know about the moment.
struct Case {
    known: Known,
    things: Option<Things>,
    shooter: Shooter,
    habits: Habits,
    magazine: Magazine,
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn weapons_are_loaded_and_emptied_the_same() {
    /// `Actor::ReloadWeapon` and `UseAmmo`, and those of `PlayerCharacter`.
    const LOAD: [usize; 2] = [0x1_40df_d310, 0x1_40e9_be00];
    const SPEND: [usize; 2] = [0x1_40df_d890, 0x1_40ef_ce90];
    const FULLNESS: usize = 0x1_40d8_ea70;
    /// The functions of what is kept of a weapon that is held.
    const HELD_FUNCTIONS: usize = 0x1_42d4_2758;
    /// Where an actor has more that is asked here.
    const LABELS: usize = 0x50;
    const FLAGS: usize = 0x2d0;
    const IS_COMPANION: u32 = 1 << 26;
    const FIGHT: usize = 0x328;
    /// Where the player has how long an empty weapon waits, habits, the rounds that are kept, and the last throw.
    const WAITED: usize = 0xba0;
    const HABITS: usize = 0xe01;
    const KEPT: usize = 0xd88;
    const THROWN: usize = 0xda0;
    const VATS: usize = 0x1_458e_2a30;
    const MENUS: usize = 0x1_458d_0898;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let rules: LoadingRules = game.settings(11);
    let ammo: Vec<_> = forms.forms.ammo.iter().collect();
    let cells: Vec<_> = ammo.iter().copied().filter(|ammo| ammo.data.health > 0).collect();
    assert!(!cells.is_empty());
    NUMBERS.with_borrow_mut(|numbers| {
        let weapons = forms.forms.weapons.iter().map(|form| form.id);
        numbers.extend(weapons.chain(ammo.iter().map(|ammo| ammo.id)).map(|id| (forms.address(id), id)));
    });
    let mut random = Random::new(5);
    let mut kinds = [0; 6];
    let answers = [STAND_INS, ANSWERS].concat();
    // SAFETY: as for drawing.
    unsafe {
        *game.global::<usize>(VATS) = scene::leaked(0x100);
        *game.global::<usize>(MENUS) = scene::leaked(0x100);
        replaced(game, &answers, || {
            let game = &*functions;
            for round in 0..super::rounds(6000) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let is_player = chance(&mut random, 2);
                if is_player {
                    person.become_player(game);
                }
                let who = usize::from(is_player);
                let form = person.held[0].form;
                let stats = person.held[0].stats;
                let is_thrown = matches!(stats.kind, Some(WeaponKind::Grenade | WeaponKind::Mine));
                let used = pick(if chance(&mut random, 2) { &cells } else { &ammo }, &mut random);
                person.held[0].set_ammo(forms.address(used.id));
                let mut case = Case::random(is_player, used.data.health > 0, &mut random);
                let holds = !chance(&mut random, 5);
                case.magazine.ammo = holds.then_some(used.id);
                if !chance(&mut random, 6) {
                    // What one throws is what one has, and not its ammunition.
                    let (things, item) = Things::random(used.id, forms.address(used.id), game, forms, &mut random);
                    case.known.item = item;
                    case.known.count = things.inventory.count(used.id);
                    case.things = Some(things);
                }
                KNOWN.set(case.known);

                let labels = [0_usize, is_spared as *const () as usize, 0, 0];
                person.body.actor.set(LABELS, labels.as_ptr());
                let is_companion = matches!(case.shooter, Shooter::Companion { .. });
                person.body.actor.set(FLAGS, if is_companion { IS_COMPANION } else { 0 });
                person.body.actor.set(FIGHT, 0x10_usize);
                person.body.functions[0x368 / 8] = remove as *const _;
                let data = &mut person.held[0].data;
                data.set(0, HELD_FUNCTIONS);
                data.set(AMMO, if holds { forms.address(used.id) } else { 0 });
                data.set(ROUNDS, case.magazine.rounds);
                let mut gun = PlayersGun::default();
                gun.kept_rounds = chance(&mut random, 3).then(|| random.below(20));
                let habits = case.habits;
                if is_player {
                    let kept = gun.kept_rounds.map_or(-1, |rounds| rounds as i32);
                    person.body.actor.set(KEPT, kept);
                    person.body.actor.set(WAITED, -1.0_f32);
                    let bits = u8::from(habits.loads_by_itself) << 1 | u8::from(habits.looks_through_scope) << 2;
                    person.body.actor.set(HABITS, bits);
                }

                let weapon = person.held[0].instance(forms);
                let (actor, index) = (person.body.address(), person.held[0].index);
                let mut scene = Scene::random(&mut random);
                let loads = chance(&mut random, 2);
                let shots = pick(&[0, 1, 1, 1, 2, 30], &mut random);
                let mut answer = 0;
                let theirs = played(&scene, || {
                    answer = if loads {
                        let load =
                            game.function::<unsafe extern "win64" fn(usize, &[usize; 2], u32) -> bool>(LOAD[who]);
                        u32::from(load(actor, &weapon, index.0))
                    } else {
                        type Spend = unsafe extern "win64" fn(usize, &[usize; 2], u32, u32) -> u32;
                        game.function::<Spend>(SPEND[who])(actor, &weapon, index.0, shots)
                    };
                });

                let Case { known, mut magazine, things, .. } = case;
                let what = if is_thrown && !loads { form.id } else { used.id };
                let held = things.as_ref().and_then(|things| things.inventory.get(used.id));
                let supply = Supply {
                    ammo: what,
                    shots_in_cell: if what == used.id { used.data.health } else { 0 },
                    cell_factor: known.cell_factor,
                    carried: held,
                };
                let mut posture = person.posture();
                let can_load = !(is_player && known.loads_things);
                if loads && !holds && can_load {
                    // Whoever loads has to hold some before.
                    scene.act(Deed::TakeAmmo(index));
                }
                let has_ammo = if loads { holds || known.takes_ammo } else { holds || is_thrown };
                let mut loader = Loader {
                    shooter: case.shooter,
                    index,
                    weapon: form.id,
                    stats: &stats,
                    magazine: &mut magazine,
                    posture: &mut posture,
                    others: &mut scene,
                };
                let supply = has_ammo.then_some(&supply);
                let is_fed = known.uses_furniture && known.fights_from_it;
                let ours = match (loads, is_player) {
                    (true, false) => u32::from(loader.load(supply)),
                    (true, true) => u32::from(gun.load(&mut loader, supply, habits)),
                    (false, false) => loader.spend(supply, shots, is_fed),
                    (false, true) => gun.spend(&mut loader, supply, shots, is_fed, habits),
                };
                let context =
                    format!("round {round}: {loads} {shots} {stats:?} {known:?} {habits:?} {:?}", case.shooter);
                assert_eq!(scene.notes, theirs, "{context}");
                assert_eq!(ours, answer, "{context}");
                let data = &person.held[0].data;
                assert_eq!(magazine.rounds, data.get::<u32>(ROUNDS), "{context}");
                assert_eq!(magazine.ammo, ammo_of(data.get(AMMO)), "{context}");
                if is_player {
                    let player = &person.body.actor;
                    let kept: i32 = player.get(KEPT);
                    assert_eq!(gun.kept_rounds, u32::try_from(kept).ok(), "{context}");
                    assert_eq!(gun.last_thrown, ammo_of(player.get(THROWN)), "{context}");
                    assert_eq!(gun.wait(&rules, rules.scope_delay), player.get::<f32>(WAITED) >= 0.0, "{context}");
                }
                let fullness = game.function::<unsafe extern "win64" fn(usize, u32) -> f32>(FULLNESS)(actor, index.0);
                assert_eq!(magazine.fullness(Some(&stats)).to_bits(), fullness.to_bits(), "{context}");
                for note in theirs {
                    let kind = match note {
                        Note::Did(Deed::ChangeCell { .. }) => 0,
                        Note::Did(Deed::DrainCell { .. }) => 1,
                        Note::Did(Deed::RemoveCell { .. }) => 2,
                        Note::Did(Deed::Spend { .. }) => 3,
                        Note::Began(Action::PullBolt) => 4,
                        Note::Did(Deed::Give { .. }) => 5,
                        _ => continue,
                    };
                    kinds[kind] += 1;
                }
            }
        });
    }
    assert!(kinds.iter().all(|&count| count > 30), "{kinds:?}");
}

impl Case {
    fn random(is_player: bool, uses_cells: bool, random: &mut Random) -> Self {
        let mut flag = |one_in| chance(random, one_in);
        let known = Known {
            takes_ammo: flag(2),
            loads_things: flag(5),
            is_lucky: flag(2),
            is_immortal: flag(20),
            uses_furniture: flag(3),
            fights_from_it: flag(2),
            is_spared: flag(3),
            is_vats_open: flag(2),
            ..Known::default()
        };
        let habits = Habits {
            is_immortal: known.is_immortal,
            loads_by_itself: flag(2),
            looks_through_scope: flag(3),
            is_lucky: known.is_lucky,
            chooses_in_vats: known.is_vats_open,
            uses_cells,
        };
        let shooter = if is_player {
            Shooter::Player { loads_things: known.loads_things }
        } else if flag(2) {
            Shooter::Companion { is_spared: known.is_spared }
        } else {
            Shooter::Other
        };
        let known = Known { cell_factor: pick(&[1.0, 1.25, 1.1, 2.0, -1.0, 1e9], random), ..known };
        let magazine = Magazine { ammo: None, rounds: pick(&[0, 1, 2, 5, 12, 400], random) };
        Self { known, things: None, shooter, habits, magazine }
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn attacks_begin_with_the_same_action() {
    /// `ActorUtils::GetAttackAction`.
    const ATTACK: usize = 0x1_40ca_5c10;

    let mut game = game();
    let forms = loaded(&mut game);
    let mut random = Random::new(2);
    // SAFETY: the signature is that of the original, and a weapon has no more than these two addresses.
    let attack = unsafe { game.function::<unsafe extern "win64" fn(&[usize; 2]) -> u32>(ATTACK) };
    for _ in 0..3000 {
        let held = scene::Held::random(forms, 0, &mut random);
        // SAFETY: as above.
        let theirs = unsafe { attack(&held.instance(forms)) };
        assert_eq!(attack_with(Some(&held.stats)), scene::action(theirs), "{:?}", held.stats);
    }
    // SAFETY: as above.
    assert_eq!(attack_with(None), scene::action(unsafe { attack(&[0, 0]) }));
}
