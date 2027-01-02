//! Functions that the game calls instead of its own. Each asks the scene, or tells it what is done.

use std::{
    f32::consts::{FRAC_PI_2, FRAC_PI_4, PI},
    ffi::c_void,
    sync::OnceLock,
};

use f4_ai::combat::{
    attacks::EquipIndex,
    formulas::{
        Range,
        guns::Purpose,
        melee::{Attacker, choice_chance},
    },
    weapons::Object,
};
use f4_forms::{FormId, person::Attack};
use glam::{Mat3, Vec3};

use crate::{
    original::{MadeAim, Shared, aim, get, keep, memory, object_at, put, read_text, shared, vector},
    scene::{FIGHTER, FIRST_LIMB, FIRST_SLOT, Scene},
    stage::Actor,
};

/// Defines functions with the calling convention of the game, and [`all`], which has each with the address of what it
/// stands for.
macro_rules! stand_ins {
    ($($(#[$doc:meta])* $address:literal $name:ident($($argument:ident: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $($(#[$doc])* extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        /// All stand-ins with the addresses of the functions of the game.
        pub fn all() -> Vec<(usize, *const c_void)> {
            vec![$(($address, $name as *const c_void)),*]
        }
    };
}

/// Runs something with the scene.
fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    shared(|shared| action(&mut shared.scene))
}

/// Who somebody is.
fn who(address: usize) -> u64 {
    shared(|shared| shared.who(address)) as u64
}

/// Who the owner of some actor values is.
fn whose_values(address: usize) -> u64 {
    who(address - VALUES)
}

/// The number of a form, or 0.
fn id(form: usize) -> u64 {
    if form == 0 { 0 } else { get::<u32>(form, 0x14).into() }
}

fn ask(what: &'static str, about: impl IntoIterator<Item = f32>) {
    scene(|scene| scene.ask(what, about));
}

/// The number of a slot, from 0.
fn place_of_slot(slot: usize) -> usize {
    id(slot) as usize - FIRST_SLOT as usize
}

/// Writes a `BGSObjectInstance` for something that the fighter has.
fn write_object(to: usize, object: Option<Object>) {
    let parts = shared(|shared| {
        let item = object.and_then(|object| {
            let same = |made: &crate::scene::MadeItem| made.item.object == Some(object);
            shared.scene.items.iter().position(same)
        });
        item.map_or([0; 2], |item| get::<[usize; 2]>(shared.items[item], 0x10))
    });
    if parts[1] != 0 {
        put(parts[1], 8, get::<u32>(parts[1], 8) + 1);
    }
    put(to, 0, parts);
}

/// What the game has as an attack.
fn attack_at(data: usize) -> Attack {
    Attack { chance: get(data, 0x1c), flags: get(data, 0x28), recovery_seconds: get(data, 0x44), ..Attack::default() }
}

/// A number that only one attack has.
fn bits_of(attack: usize) -> u64 {
    if attack == 0 { 0 } else { u64::from(attack_at(attack).recovery_seconds.to_bits()) }
}

fn bits(number: f32) -> u64 {
    number.to_bits().into()
}

/// How boldly the fighter shoots.
fn shooting_boldness(scene: &Scene) -> f32 {
    scene.rules.close_shooting.boldness(&scene.temper, Some(scene.ranges().target.min))
}

/// Keeps a new aim in mind.
fn add_aim(address: usize, is_shot: bool) -> usize {
    shared(|shared| shared.aims.push(MadeAim { address, is_shot, is_there: true }));
    address
}

fn add_path(is_animated: bool) -> usize {
    let path = memory(0x50);
    shared(|shared| {
        let number = shared.path_count + 2;
        shared.path_count = number;
        let number = number + usize::from(is_animated);
        put(path, 0, path_functions());
        put(path, 0x14, shared.scene.path_state(number) as u32);
        shared.paths.push((path, number));
    });
    path
}

/// Where the parts of an animation are that is made for a moment.
mod animation {
    pub const EVENT: usize = 0x28;
    pub const ACT: usize = 0x70;
    pub const INDEX: usize = 0x74;
    /// The way that a step to the side should be.
    pub const WAY: usize = 0x88;
    pub const GOAL: usize = 0x94;
}

stand_ins! {
    0x1_41b1_2e50 random_between(min: f32, max: f32) -> f32 {
        scene(|scene| scene.random.between(min, max))
    }
    0x1_41b1_2ec0 random_unit() -> f32 {
        scene(|scene| scene.random.unit())
    }

    // Animations.

    0x1_40ff_a0d0 act(actor: usize, act: u32, index: u32) -> bool {
        assert_eq!(who(actor), FIGHTER as u64);
        scene(|scene| scene.act(act, index))
    }
    0x1_40ff_a210 act_at_target(actor: usize, target: usize, act: u32, index: u32) -> bool {
        assert_eq!((who(actor), act), (FIGHTER as u64, 3));
        let target = who(target) as usize;
        scene(|scene| {
            assert_eq!(target, scene.target);
            scene.did(format!("strikes specially with {index}"));
            scene.yes(80, "strikes specially", &[])
        })
    }
    0x1_40ff_a350 can_act(actor: usize, act: u32) -> bool {
        assert_eq!(who(actor), FIGHTER as u64);
        scene(|scene| scene.yes(85, "can act", &[act.into()]))
    }
    0x1_40ff_a4a0 seconds_until_struck(actor: usize, event: usize) -> f32 {
        assert_eq!(read_text(event), "HitFrame");
        let by = who(actor);
        scene(|scene| scene.number([0.1, 1.2], "until struck", &[by]))
    }
    0x1_40ff_9600 make_animation(animation: usize, _actor: usize, act: u32, index: u32) -> usize {
        for offset in (0..0x88).step_by(8) {
            put(animation, offset, 0_u64);
        }
        put(animation, animation::ACT, act);
        put(animation, animation::INDEX, index);
        animation
    }
    0x1_40ff_98b0 has_animation(animation: usize) -> bool {
        let act: u32 = get(animation, animation::ACT);
        scene(|scene| scene.yes(85, "has animation", &[act.into()]))
    }
    0x1_40ff_9b40 find_event(animation: usize, event: usize, seconds: usize) -> bool {
        let act: u32 = get(animation, animation::ACT);
        let name = if act == 14 { "WeaponFire" } else { "arrowRelease" };
        assert!(read_text(event).eq_ignore_ascii_case(name), "{act} waits for another event");
        scene(|scene| {
            let found = scene.yes(80, "has event", &[act.into()]);
            if found {
                put(seconds, 0, scene.event_seconds(act));
            }
            found
        })
    }
    0x1_40ff_98d0 strike(animation: usize) -> bool {
        let event = read_text(animation + animation::EVENT);
        let [act, index]: [u32; 2] = get(animation, animation::ACT);
        assert!(act <= 1, "{act} is no blow");
        scene(|scene| scene.strike(&event, index))
    }
    0x1_4086_3280 drop_animation(_animation: usize) {}
    0x1_407f_f8b0 drop_clip(_clip: usize) {}
    0x1_40ff_a940 find_shuffle(animation: usize, min: f32, max: f32, direction: f32, threshold: f32) -> bool {
        assert_eq!((direction, threshold), (0.0, PI));
        // The game has the direction apart from the distance.
        let way = vector(animation + animation::WAY) * max;
        ask("shuffle", way.to_array().into_iter().chain([min, max]));
        scene(|scene| {
            // An idle is chosen.
            scene.random.unit();
            put(animation, animation::GOAL, scene.vector(300.0, "shuffle", &[]).to_array());
            scene.yes(80, "finds shuffle", &[])
        })
    }
    0x1_40ff_9f20 shuffle_seconds(_animation: usize) -> f32 {
        scene(|scene| scene.number([0.1, 2.0], "shuffle seconds", &[]))
    }
    0x1_40ff_aa50 shuffle(_animation: usize) -> bool {
        scene(|scene| {
            scene.did("shuffles");
            scene.yes(85, "shuffles", &[])
        })
    }

    // Aims.

    0x1_40ff_1a00 make_shot_aim(
        made: usize, controller: usize, projectile: usize, weapon: usize, node: usize, range: f32, rank: u32
    ) -> usize {
        let weapon = object_at(weapon).expect("a weapon");
        put(made, 0, aim_functions(true));
        for offset in (8..0xd0).step_by(8) {
            put(made, offset, 0_u64);
        }
        put(made, 0x10, controller);
        put(made, 0x40, projectile);
        put(made, aim::TIMER, [f32::MIN; 2]);
        put(made, aim::RANK, [rank; 2]);
        put(made, aim::BLOCKED_AT, f32::MIN);
        put(made, aim::RANGE + 4, range);
        scene(|scene| {
            let flight = scene.made(weapon.form).and_then(|made| made.flight).expect("a weapon that shoots");
            put(made, aim::SPEED, flight.speed);
            if node != 0 && flight.node.is_some() {
                put(made, aim::NODE, node);
            }
            let is_far = range > scene.rules.aims.long_range;
            put(made, aim::FLAGS, 0x884_u32 | u32::from(is_far) << 3);
        });
        add_aim(made, true)
    }
    0x1_40ff_13d0 make_strike_aim(made: usize, controller: usize, rank: u32, near: f32, far: f32) -> usize {
        put(made, 0, aim_functions(false));
        for offset in (8..0x50).step_by(8) {
            put(made, offset, 0_u64);
        }
        put(made, 0x10, controller);
        put(made, aim::TIMER, [f32::MIN; 2]);
        put(made, aim::RANK, [rank; 2]);
        put(made, aim::NEAR, near);
        put(made, aim::MAX_DISTANCE, far);
        put(made, aim::FLAGS, 0x804_u32);
        add_aim(made, false)
    }
    0x1_40ff_2030 is_in_range(aim: usize) -> bool {
        let number = shared(|shared| shared.aim_number(aim)) as u64;
        scene(|scene| scene.yes(90, "in range", &[number]))
    }
    0x1_40ff_20e0 is_in_arc(aim: usize, degrees: f32) -> bool {
        let number = shared(|shared| shared.aim_number(aim)) as u64;
        scene(|scene| scene.yes(80, "in arc", &[number, bits(degrees)]))
    }

    // What somebody has.

    0x1_4034_c870 projectile(form: usize, _ammo: usize, _data: usize) -> usize {
        shared(|shared| {
            let item = shared.forms.iter().position(|other| *other == form).expect("a weapon of the scene");
            shared.projectiles[item]
        })
    }
    0x1_4103_d950 item_for(equipment: usize, slots: u16) -> usize {
        shared(|shared| {
            assert_eq!(equipment, shared.inventory + 0x160);
            let item = shared.scene.item_for(slots.trailing_zeros() as usize);
            item.map_or(0, |item| shared.items[item])
        })
    }
    0x1_4103_e860 can_equip(_inventory: usize, place: u32, item: usize) -> bool {
        shared(|shared| shared.scene.can_equip(shared.item_number(item), place as usize))
    }
    0x1_4103_ea30 note_equipped(_inventory: usize, place: u32, item: usize) {
        shared(|shared| {
            let item = shared.item_number(item).map_or(0, |item| item + 1);
            shared.scene.did(format!("has {item} in {place}"));
        });
    }
    0x1_4103_eb80 is_noted(_inventory: usize, item: usize) -> bool {
        shared(|shared| shared.scene.is_noted(shared.item_number(item).expect("an item")))
    }
    0x1_4103_ebe0 notes_object(_inventory: usize, object: usize) -> bool {
        scene(|scene| scene.yes(50, "notes", &[id(get(object, 0))]))
    }
    0x1_4104_b960 count(_map: usize, object: usize) -> u32 {
        1 + u32::from(scene(|scene| scene.yes(50, "count", &[id(get(object, 0))])))
    }
    0x1_4103_e730 slot_of_place(_inventory: usize, place: u32) -> usize {
        shared(|shared| shared.slots[place as usize])
    }
    0x1_410d_f330 place_count(_inventory: usize) -> u32 {
        scene(|scene| scene.place_count())
    }
    0x1_40e2_bf70 held_in(_process: usize, to: usize, slot: usize) -> usize {
        write_object(to, scene(|scene| scene.held_in(place_of_slot(slot))));
        to
    }
    0x1_40df_fd80 bare_hands(_actor: usize, to: usize) -> usize {
        write_object(to, scene(|scene| scene.items[0].item.object));
        to
    }
    0x1_40e1_bcd0 take(
        _manager: usize, _actor: usize, object: usize, _stack: u32, count: u32, slot: usize, waits: bool, is_forced: bool,
        is_heard: bool
    ) -> bool {
        assert_eq!((count, waits, is_forced, is_heard), (1, true, false, true));
        let object = id(get(object, 0));
        scene(|scene| {
            scene.did(format!("takes {object:#x} into {:#x}", id(slot)));
            scene.yes(90, "takes", &[object])
        })
    }
    0x1_403f_dfc0 stack(_actor: usize, _object: usize) -> u32 { 0 }
    0x1_40e1_c390 lay_down(_manager: usize, _actor: usize, slot: usize, waits: bool, is_forced: bool) -> bool {
        assert!(waits && !is_forced);
        scene(|scene| {
            scene.did(format!("lays down {:#x}", id(slot)));
            scene.yes(90, "lays down", &[])
        })
    }
    0x1_40e1_1730 casting_source(_actor: usize, slot: usize) -> u32 {
        id(slot) as u32
    }
    0x1_40e1_c040 ready_spell(_manager: usize, _actor: usize, spell: usize, source: u32) -> bool {
        scene(|scene| scene.did(format!("readies {:#x} in {source:#x}", id(spell))));
        true
    }
    0x1_40e3_8f20 is_equipping(_process: usize) -> bool {
        scene(|scene| scene.yes(20, "is equipping", &[]))
    }
    0x1_40e7_0ba0 is_loading(_process: usize) -> bool {
        scene(|scene| scene.yes(20, "is loading weapons", &[]))
    }
    0x1_403f_e540 index_of_slot(_actor: usize, to: usize, slot: usize) -> usize {
        put(to, 0, place_of_slot(slot) as u32);
        to
    }

    // What somebody does.

    0x1_40e0_0a20 is_attacking(_actor: usize, index: u32) -> bool {
        scene(|scene| match index {
            u32::MAX => scene.yes(20, "is attacking", &[]),
            index => scene.yes(92, "is attacking with", &[index.into()]),
        })
    }
    0x1_40e0_0b50 is_starting(_actor: usize, index: u32) -> bool {
        assert_eq!(index, u32::MAX);
        scene(|scene| scene.yes(8, "is starting", &[]))
    }
    0x1_40e0_0d10 is_bashing(_actor: usize) -> bool {
        scene(|scene| scene.yes_for_long(20, "is bashing", &[]))
    }
    0x1_40e0_0d30 is_blind(_actor: usize) -> bool {
        scene(|scene| scene.yes(15, "is blind", &[]))
    }
    0x1_40e0_0ee0 can_strike(_actor: usize) -> bool {
        scene(|scene| scene.yes(92, "can strike", &[]))
    }
    0x1_40e0_0f60 can_shoot(_actor: usize, index: u32) -> bool {
        scene(|scene| scene.yes(92, "can shoot", &[index.into()]))
    }
    0x1_40e0_0fb0 can_throw(_actor: usize, index: u32) -> bool {
        scene(|scene| scene.yes(92, "can throw", &[index.into()]))
    }
    0x1_40e0_1000 can_bash(_actor: usize) -> bool {
        scene(|scene| scene.yes(92, "can bash", &[]))
    }
    0x1_40e0_1060 can_parry(_actor: usize) -> bool {
        scene(|scene| scene.yes(92, "can parry", &[]))
    }
    0x1_40e0_07c0 attack_state(_actor: usize, index: u32) -> u32 {
        scene(|scene| scene.attack_state(EquipIndex(index)) as u32)
    }
    0x1_40e0_0870 set_attack_state(_actor: usize, index: u32, state: u32) {
        scene(|scene| scene.did(format!("attack state {state} of {index}")));
    }
    0x1_40e0_5070 can_hold(_actor: usize, state: u32) -> bool {
        scene(|scene| scene.yes(60, "can hold", &[state.into()]))
    }
    0x1_40e0_5100 hold(_actor: usize, state: u32) -> bool {
        scene(|scene| scene.did(format!("holds the gun as {state}")));
        true
    }
    0x1_40e0_1600 spread_model(_actor: usize, index: u32) -> usize {
        scene(|scene| scene.spread_per_shot(EquipIndex(index))).map_or(0, |spread| {
            let model = memory(0x40);
            put(model, 0x28, spread);
            model
        })
    }
    0x1_40d8_ea40 bullets(_actor: usize, index: u32) -> u32 {
        scene(|scene| scene.bullets(EquipIndex(index)))
    }
    0x1_40d8_ea70 loaded_part(_actor: usize, index: u32) -> f32 {
        scene(|scene| scene.loaded_part(EquipIndex(index)))
    }
    0x1_40d7_a670 intelligence(_actor: usize) -> u32 {
        /// From this one on, somebody is at least of average intelligence.
        const AVERAGE: u32 = 2;
        if scene(|scene| scene.yes(80, "is clever", &[])) { AVERAGE } else { AVERAGE - 1 }
    }
    0x1_40d8_6590 width(_actor: usize) -> f32 {
        scene(|scene| scene.number([20.0, 80.0], "width", &[]))
    }
    0x1_40d9_79b0 fire_node(_actor: usize, _index: u32) -> usize {
        static NODE: OnceLock<usize> = OnceLock::new();
        *NODE.get_or_init(|| memory(0x200))
    }
    0x1_40d9_7220 is_fleeing(actor: usize) -> bool {
        assert_ne!(who(actor), FIGHTER as u64);
        scene(|scene| scene.yes(50, "target flees", &[]))
    }
    0x1_40d8_9f00 is_animated(actor: usize) -> bool {
        let who = who(actor);
        scene(|scene| scene.yes(25, "is animated", &[who]))
    }
    0x1_40da_b700 aims_toward(_actor: usize, place: usize, cone: f32) -> bool {
        shared(|shared| match shared.dangers.iter().position(|danger| danger + 0x18 == place) {
            Some(danger) => {
                assert_eq!(cone, FRAC_PI_2);
                shared.scene.dangers()[danger]
            }
            None => {
                assert_eq!(cone, FRAC_PI_4);
                shared.scene.yes(92, "aims toward", &[bits(cone)])
            }
        })
    }
    0x1_40da_b9c0 faces(_actor: usize, _place: usize, cone: f32) -> bool {
        scene(|scene| scene.yes(40, "faces", &[bits(cone)]))
    }
    0x1_40da_ef10 renew_path(_actor: usize) {
        scene(|scene| scene.did("looks for a new path"));
    }
    0x1_40da_f800 is_pathing(_actor: usize) -> bool {
        scene(|scene| scene.yes(50, "is pathing", &[]))
    }
    0x1_40da_fdc0 look_heading(_actor: usize) -> f32 {
        scene(|scene| scene.look_heading()).unwrap_or(f32::MAX)
    }
    0x1_40db_6ec0 aim_heading(_actor: usize) -> f32 {
        scene(|scene| scene.number([0.0, 1.5], "aim heading", &[]))
    }
    0x1_40db_7530 muzzle_heading(_actor: usize) -> f32 {
        scene(|scene| scene.number([0.0, 1.5], "muzzle heading", &[]))
    }
    0x1_40db_86a0 is_blocking(actor: usize) -> bool {
        let who = who(actor);
        scene(|scene| scene.yes(60, "is blocking", &[who]))
    }
    0x1_40db_8e40 whole_stance(_actor: usize, to: usize) -> usize {
        put(to, 0, 0_u64);
        to
    }
    0x1_40df_76c0 is_lame(_actor: usize) -> bool {
        scene(|scene| scene.yes(8, "is lame", &[]))
    }
    0x1_40df_7870 is_crippled(_actor: usize, limb: usize) -> bool {
        shared(|shared| {
            let slot = shared.limbs.iter().position(|other| *other == limb).expect("the limb of a slot");
            shared.scene.yes(50, "is hurt", &[u64::from(FIRST_LIMB) + slot as u64])
        })
    }
    0x1_40df_de80 spends(_actor: usize, weapon: usize) -> bool {
        scene(|scene| scene.yes(50, "spends", &[id(get(weapon, 0))]))
    }
    0x1_40df_e680 damage_per_second(_actor: usize, _target: usize) -> f32 {
        scene(|scene| scene.number([1.0, 50.0], "damage", &[]))
    }
    0x1_424c_ba60 can_strafe(_state: usize) -> bool {
        scene(|scene| scene.yes(92, "can strafe", &[]))
    }
    0x1_403f_8540 scale(_actor: usize) -> f32 {
        scene(|scene| scene.number([0.5, 2.0], "scale", &[]))
    }
    0x1_4040_8790 orientation(_actor: usize, to: usize) -> usize {
        write_matrix(to, scene(|scene| scene.orientation()));
        to
    }
    0x1_4040_f1d0 space(_actor: usize) -> usize { 0 }

    // Blows.

    0x1_40df_f920 attacks(_actor: usize) -> usize {
        shared(|shared| shared.attacks)
    }
    0x1_40e0_0290 current_attack(_actor: usize) -> usize {
        shared(|shared| {
            let map: usize = get(shared.attacks, 0);
            let entries: usize = get(map, 0x38);
            let attack = shared.scene.attack.map_or(0, |attack| get::<usize>(entries, 24 * attack + 8));
            put(shared.current_attack, 0, attack);
            shared.current_attack
        })
    }
    0x1_40e0_02b0 animations(_actor: usize, to: usize) -> usize {
        put(to, 0, scene(|scene| scene.animations()));
        to
    }
    0x1_40e0_0340 find_clips(_actor: usize, to: usize) -> bool {
        let Some(clips) = scene(|scene| scene.strike_clips()) else { return false };
        reserve(to, clips.len() as u32, CLIP_SIZE as u32);
        let buffer: usize = get(to, 8);
        for (number, clip) in clips.iter().enumerate() {
            let data = memory(0x40);
            put(data, 0x30, clip.seconds);
            // Two keys, of which the last one has the whole way. The lowest bit says that they stand elsewhere.
            put(data, 8, keep([Vec3::splat(7.0).to_array(), clip.way.to_array()]) | 1);
            put(data, 0x10, 2_u32);
            let place = buffer + CLIP_SIZE * number;
            put(place, 0, [number, data, 0, new_text(&clip.event), 0]);
            put(place, 0x20, clip.moves_body);
        }
        put(to, 0x18, clips.len() as u32);
        true
    }
    0x1_406a_3cd0 find_hit(clip: usize, seconds: usize, way: usize, whole_way: usize) -> bool {
        let number: usize = get(clip, 0);
        let hit = scene(|scene| scene.strike_clips().expect("clips that are there")[number].hit);
        if let Some(hit) = hit {
            put(seconds, 0, hit.seconds);
            put(way, 0, hit.way.to_array());
            put(whole_way, 0, hit.whole_way.to_array());
        }
        hit.is_some()
    }
    0x1_4065_fa90 strike_speed(_actor: usize, weapon: usize, _index: u32) -> f32 {
        scene(|scene| scene.number([-0.2, 2.0], "strike speed", &[id(get(weapon, 0))]))
    }
    0x1_410a_eac0 reach_with(_actor: usize, weapon: usize) -> f32 {
        scene(|scene| scene.number([50.0, 300.0], "reach with", &[id(get(weapon, 0))]))
    }
    0x1_4066_0010 stagger(one: usize, other: usize, _weapon: usize) -> i32 {
        let by = [one, other].map(whose_values).into_iter().find(|who| *who != FIGHTER as u64);
        scene(|scene| scene.yes(50, "will stagger", &[by.expect("somebody else")])).into()
    }
    0x1_40df_fd20 weapon_of_blow(_actor: usize, to: usize) -> usize {
        write_object(to, None);
        to
    }
    0x1_40df_fd00 weapon_at(_actor: usize, to: usize, _index: u32) -> usize {
        write_object(to, None);
        to
    }
    0x1_4006_b1f0 actor_values() -> usize {
        static VALUES: OnceLock<usize> = OnceLock::new();
        *VALUES.get_or_init(|| memory(0x1000))
    }
    0x1_4066_0370 action_points(_values: usize, attack: usize, _weapon: usize) -> f32 {
        if scene(|scene| scene.yes(50, "costs points", &[bits_of(attack)])) { 5.0 } else { 0.0 }
    }
    0x1_4123_e160 choice(_actor: usize, target: usize, attack: usize) -> f32 {
        let (target, attack) = (who(target) as usize, attack_at(attack));
        let is_strong = attack.flags & 1 << 2 != 0;
        scene(|scene| choice_chance(&scene.style.melee, attack.chance, is_strong, scene.guard(target)))
    }
    0x1_410a_e6b0 will_be_struck(by: usize, _target: usize) -> bool {
        let by = who(by);
        scene(|scene| scene.yes_for_long(50, "will be struck", &[by]))
    }
    0x1_410a_ea20 extents(_actor: usize, target: usize) -> f32 {
        let target = who(target);
        scene(|scene| scene.number([20.0, 90.0], "extents", &[target]))
    }
    0x1_410a_ed20 torso(to: usize, actor: usize, part: u32) -> usize {
        assert_eq!(part, TORSO);
        let who = who(actor);
        put(to, 0, scene(|scene| scene.vector(50.0, "torso", &[who])).to_array());
        to
    }
    0x1_410a_fde0 farthest_shot(projectile: usize, speed: f32) -> f32 {
        assert_eq!(speed, 0.0);
        scene(|scene| scene.number([2000.0, 5000.0], "farthest shot", &[id(projectile)]))
    }
    0x1_410b_04d0 strikes_toward(by: usize, target: usize, attack: usize, factor: f32) -> bool {
        let about = [who(by), who(target), bits_of(attack), bits(factor)];
        scene(|scene| scene.yes(85, "strikes toward", &about))
    }
    0x1_410b_0570 would_strike_toward(
        by: usize, target: usize, place: usize, rotation: usize, target_place: usize, attack: usize, factor: f32
    ) -> bool {
        assert_eq!(who(by), FIGHTER as u64);
        let places = [place, rotation, target_place].map(|at| vector(at).to_array());
        ask("would strike", places.concat());
        let about = [who(target), bits_of(attack), bits(factor)];
        scene(|scene| scene.yes(85, "would strike", &about))
    }
    0x1_410b_16f0 can_strike_across(_actor: usize, _target: usize, from: usize, to: usize) -> bool {
        ask("across", [from, to].map(|at| vector(at).to_array()).concat());
        scene(|scene| scene.yes(85, "across", &[]))
    }
    0x1_410b_1e70 does_strike(actor: usize) -> bool {
        assert_ne!(who(actor), FIGHTER as u64);
        scene(|scene| scene.yes(85, "target strikes", &[]))
    }
    0x1_410b_2710 expected_place(actor: usize, seconds: f32, to: usize) {
        ask("expected place", [seconds]);
        let who = who(actor);
        put(to, 0, scene(|scene| scene.vector(200.0, "expected place", &[who])).to_array());
    }
    0x1_410b_27a0 expected_stand(actor: usize, seconds: f32, to: usize) -> f32 {
        assert_eq!(who(actor), FIGHTER as u64);
        ask("stand", [seconds]);
        scene(|scene| {
            put(to, 0, (scene.place_of(FIGHTER) + scene.vector(90.0, "stand", &[])).to_array());
            scene.number([0.0, 6.0], "stand heading", &[])
        })
    }
    0x1_410b_4950 can_go(_actor: usize, _from: usize, to: usize, speed: f32, min_distance: f32) -> bool {
        ask("go straight", vector(to).to_array().into_iter().chain([speed, min_distance]));
        scene(|scene| scene.yes(85, "can go", &[]))
    }
    0x1_410b_67f0 expected_distance_squared(_actor: usize, _target: usize, seconds: f32) -> f32 {
        scene(|scene| scene.number([0.0, 500.0], "expected distance", &[bits(seconds)])).powi(2)
    }
    0x1_410b_6a90 distance_squared(_actor: usize, target: usize) -> f32 {
        let target = who(target) as usize;
        scene(|scene| scene.distance_squared(target))
    }
    0x1_410b_6b70 blow_distance_squared(_actor: usize, target: usize) -> f32 {
        let target = who(target) as usize;
        scene(|scene| scene.blow_distance_squared(target))
    }
    0x1_410b_6b90 blow_distance_from(_actor: usize, place: usize, target: usize, target_place: usize) -> f32 {
        ask("blow distance", [place, target_place].map(|at| vector(at).to_array()).concat());
        let target = who(target);
        scene(|scene| scene.number([0.0, 250.0], "expected blow distance", &[target])).powi(2)
    }
    0x1_410b_72a0 goes_away(actor: usize, _from: usize) -> bool {
        let who = who(actor);
        scene(|scene| scene.yes(50, "goes away", &[who]))
    }
    0x1_410b_74a0 is_helpless(actor: usize) -> bool {
        assert_ne!(who(actor), FIGHTER as u64);
        scene(|scene| scene.yes(20, "target helpless", &[]))
    }
    0x1_410b_7500 approach_speed(actor: usize, _place: usize) -> f32 {
        assert_ne!(who(actor), FIGHTER as u64);
        scene(|scene| scene.number([-300.0, 300.0], "approach", &[]))
    }
    0x1_410b_84e0 wanted_distance(actor: usize, _target: usize) -> f32 {
        assert_ne!(who(actor), FIGHTER as u64);
        scene(|scene| scene.number([0.0, 1500.0], "wanted", &[]))
    }

    // Formulas, which are compared elsewhere.

    0x1_4123_e4e0 block_start(_actor: usize, _target: usize) -> f32 {
        scene(|scene| scene.rules.blocking.start_distance(&scene.temper, scene.striker()))
    }
    0x1_4123_e550 block_stop(_actor: usize, _target: usize) -> f32 {
        scene(|scene| scene.rules.blocking.stop_distance(&scene.temper, scene.striker()))
    }
    0x1_4123_e5c0 block_time(_actor: usize) -> f32 {
        scene(|scene| scene.rules.blocking.time(&scene.temper))
    }
    0x1_4123_f6b0 hold_time(_actor: usize, target: usize) -> f32 {
        let target = who(target);
        scene(|scene| {
            let extents = scene.number([20.0, 90.0], "extents", &[target]);
            let (boldness, distance) = (shooting_boldness(scene), scene.distance_squared(target as usize));
            scene.rules.bow_attack.hold_time(boldness, extents, distance, &mut scene.random)
        })
    }
    0x1_4123_f790 wait_to_hit(_actor: usize, weapon: usize) -> f32 { wait(weapon, Purpose::Hit) }
    0x1_4123_f980 wait_to_cover(_actor: usize, weapon: usize) -> f32 { wait(weapon, Purpose::Suppress) }
    0x1_4123_fb70 burst_to_hit(_actor: usize, _target: usize, weapon: usize) -> f32 { burst(weapon, Purpose::Hit) }
    0x1_4123_fdf0 burst_to_cover(_actor: usize, _target: usize, weapon: usize) -> f32 {
        burst(weapon, Purpose::Suppress)
    }
    0x1_4124_0070 pause(_actor: usize, weapon: usize) -> f32 {
        let weapon = object_at(weapon).expect("a gun");
        scene(|scene| {
            let (gun, shooter) = (scene.gun(weapon.form), scene.shooter());
            scene.rules.gunfire.pause(&gun, &shooter, &mut scene.random)
        })
    }
    0x1_4124_09d0 throw_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.throwing.chance(&scene.temper))
    }
    0x1_4124_0a00 grenade_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.throwing.grenade_chance(&scene.temper))
    }
    0x1_4123_f760 gun_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.gunfire.chance(shooting_boldness(scene)))
    }
    0x1_4124_0610 hidden_reload_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.reloading.cover_chance(&scene.temper))
    }
    0x1_4123_f610 bow_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.bow_attack.chance(shooting_boldness(scene), scene.attacker().since_attack))
    }
    0x1_4123_dfc0 strike_chance(_actor: usize, _target: usize) -> f32 {
        scene(|scene| {
            scene.rules.melee.chance(&scene.temper, &scene.style.melee, scene.attacker(), scene.melee_target())
        })
    }
    0x1_4123_e230 other_target_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.melee.retarget_chance(&scene.temper, &scene.style, scene.attacker()))
    }
    0x1_4123_e340 special_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.melee.special_chance(&scene.style.melee))
    }
    0x1_4123_e370 block_blow_chance(_actor: usize) -> f32 {
        scene(|scene| {
            let Attacker { since_helpless, .. } = scene.attacker();
            scene.rules.blocking.attack_chance(&scene.temper, &scene.style.melee, since_helpless)
        })
    }
    0x1_4123_e3f0 block_danger_chance(_actor: usize) -> f32 {
        scene(|scene| scene.rules.blocking.threat_chance(&scene.temper))
    }
    0x1_4123_e420 block_chance(_actor: usize) -> f32 {
        scene(|scene| {
            let Attacker { since_helpless, .. } = scene.attacker();
            let has_shield = scene.yes(50, "has shield", &[]);
            scene.rules.blocking.chance(&scene.temper, &scene.style.melee, has_shield, since_helpless)
        })
    }
    0x1_4123_e600 bash_chance(_actor: usize, _target: usize) -> f32 {
        scene(|scene| scene.rules.bashing.chance(&scene.temper, &scene.style.melee, scene.bash_target()))
    }
    0x1_4123_e660 offensive_bash_chance(_actor: usize, _target: usize) -> f32 {
        scene(|scene| scene.rules.bashing.offensive_chance(&scene.temper, &scene.style.melee, scene.bash_target()))
    }
    0x1_4123_e780 parry_chance(_actor: usize) -> f32 {
        scene(|scene| {
            let Attacker { since_helpless, .. } = scene.attacker();
            scene.rules.blocking.parry_chance(&scene.temper, &scene.style.melee, since_helpless)
        })
    }

    // The fight.

    0x1_4089_e440 set_target(_controller: usize, target: usize) {
        shared(|shared| {
            let target = shared.who(target);
            shared.set_target(target);
            shared.scene.did(format!("fights {target}"));
        });
    }
    0x1_408a_06f0 sees_target_from(_controller: usize, _stance: usize, place: usize) -> bool {
        ask("sees from", vector(place).to_array());
        scene(|scene| scene.yes(30, "sees from", &[scene.asked.len() as u64]))
    }
    0x1_408a_1120 may_be_at(_controller: usize, place: usize, seconds: f32) -> bool {
        assert_eq!(seconds, 0.0);
        ask("may be at", vector(place).to_array());
        scene(|scene| scene.yes(92, "may be at", &[]))
    }
    0x1_408a_1210 is_good_place(_controller: usize, place: usize, seconds: f32, checks: u32) -> bool {
        ask("good place", vector(place).to_array().into_iter().chain([seconds, checks as f32]));
        scene(|scene| scene.yes(80, "is good", &[]))
    }
    0x1_408a_1450 straight_goal(
        _controller: usize, place: usize, speed: f32, min_distance: f32, checks: u32
    ) -> bool {
        let end = vector(place);
        ask("straight", end.to_array().into_iter().chain([speed, min_distance, checks as f32]));
        let goal = scene(|scene| scene.straight_goal(end));
        if let Some(goal) = goal {
            put(place, 0, goal.to_array());
        }
        goal.is_some()
    }
    0x1_408a_2120 takes_second_side(_controller: usize, first: usize, second: usize, probability: f32) -> bool {
        ask("sides", [first, second].map(|at| vector(at).to_array()).concat());
        scene(|scene| scene.random.unit() <= probability)
    }
    0x1_408a_0b00 is_in_area(_controller: usize, _actor: usize) -> bool { other("CombatController::CheckCombatArea") }
    0x1_4108_e3a0 should_flee(_state: usize) -> bool { other("CombatState::CheckShouldFlee") }
    0x1_408a_9290 is_searching(_group: usize) -> bool { other("CombatGroup::IsSearching") }
    0x1_4108_cd30 note_shot(_state: usize) {
        scene(|scene| scene.did("shoots"));
    }
    0x1_4108_d7a0 believed_place(_state: usize) -> usize {
        shared(|shared| shared.believed_place)
    }
    0x1_4108_e920 unreachable_distance(_state: usize, _target: usize) -> f32 {
        scene(|scene| scene.unreachable_distance())
    }
    0x1_4102_83f0 knows(_group: usize, target: usize) -> bool {
        let target = who(target);
        scene(|scene| scene.yes(80, "knows", &[target]))
    }
    0x1_4102_8580 since_target_attacked(_group: usize, _target: usize) -> f32 {
        scene(|scene| scene.number([0.0, 8.0], "target attacked", &[]))
    }
    0x1_409b_5d90 find_other(_actor: usize, _target: usize, range: usize) -> usize {
        shared(|shared| {
            let other = shared.scene.alternative().filter(|_| shared.scene.yes(80, "range", &range_bits(range)));
            other.map_or(0, |other| shared.address_of(other))
        })
    }
    0x1_409b_5e20 is_other(_actor: usize, _target: usize, other: usize, range: usize) -> bool {
        let ([min, max], other) = (range_bits(range), who(other));
        scene(|scene| scene.yes(80, "is alternative", &[other, min, max]))
    }
    0x1_409b_5b20 is_covering(_actor: usize) -> bool {
        scene(|scene| scene.yes(30, "is covering", &[]))
    }
    0x1_409b_5830 cover_score(_request: usize, _actor: usize, place: usize) -> f32 {
        ask("score", vector(place).to_array());
        scene(|scene| scene.number([-1.0, 3.0], "score", &[]))
    }
    0x1_409b_5a70 make_cover(_request: usize, _actor: usize) -> usize {
        keep([memory(0x40)])
    }
    0x1_409b_50a0 begin_cover(_cover: usize) {
        scene(|scene| scene.did("begins to cover"));
    }
    0x1_4088_94f0 offer_cover(_offers: usize, score: f32, _controller: usize) -> u32 {
        scene(|scene| scene.did(format!("offers {score}")));
        0
    }
    0x1_4088_a390 recall(_board: usize, to: usize, key: usize) -> usize {
        put(to, 0, scene(|scene| *moment(scene, key)));
        to
    }
    0x1_4088_a670 keep_in_mind(_board: usize, key: usize, value: usize) {
        scene(|scene| *moment(scene, key) = get(value, 0));
    }
    0x1_4102_2d00 say(
        _manager: usize, _controller: usize, kind: u32, line: u32, interrupts: bool, seconds: f32
    ) -> bool {
        assert_eq!((kind, interrupts, seconds), (3, false, -1.0));
        scene(|scene| scene.did(format!("says {line}")));
        true
    }
    0x1_40fa_f550 blast_reaches(_explosion: usize, from: usize, target: usize, place: usize) -> bool {
        ask("blast", [from, place].map(|at| vector(at).to_array()).concat());
        let target = who(target);
        scene(|scene| scene.yes(85, "blast", &[target]))
    }
    0x1_40fb_de20 make_hit(hit: usize) -> usize { hit }
    0x1_40fb_def0 drop_hit(_hit: usize) {}
    0x1_40fb_ed90 begin_hit(_hit: usize, by: usize, _target: usize, damage: f32) {
        assert_eq!(who(by), FIGHTER as u64);
        shared(|shared| shared.damage = damage);
    }
    0x1_40e0_06c0 hurt(_target: usize, _hit: usize) {
        shared(|shared| shared.scene.did(format!("hurts for {}", shared.damage)));
    }

    // Ways.

    0x1_411d_ac30 side_speed(_actor: usize, speed: u32, side: u32) -> f32 {
        assert_eq!(speed, 3);
        scene(|scene| scene.number([50.0, 200.0], "side speed", &[side.into()]))
    }
    0x1_411f_7b60 path_to_target(_actor: usize, _target: usize, _radius: f32, _flags: u64) -> usize {
        add_path(false)
    }
    0x1_411f_84a0 straight_path(_actor: usize, goal: usize, _radius: f32, _flags: u64) -> usize {
        ask("straight path", vector(goal).to_array());
        add_path(false)
    }
    0x1_411f_85f0 animated_path(_actor: usize, goal: usize, _flags: u64) -> usize {
        ask("animated path", vector(goal).to_array());
        add_path(true)
    }
    0x1_411f_8f90 wanted_speed(_actor: usize) -> u32 {
        scene(|scene| scene.number([0.0, 7.99], "wanted speed", &[])) as u32
    }

    // Saves.

    0x1_4108_bbf0 save_thing(buffer: usize, thing: usize) {
        let number = shared(|shared| match shared.aims.iter().position(|aim| aim.address == thing) {
            _ if thing == 0 => 0,
            Some(aim) => 1001 + aim,
            None => 3000 + shared.path_number(thing),
        });
        write(buffer, number);
    }
    0x1_4108_bad0 save_item(buffer: usize, item: usize) {
        write(buffer, shared(|shared| shared.item_number(item).map_or(0, |item| 2001 + item)));
    }
    0x1_4108_b190 load_thing(buffer: usize) -> usize {
        let number = read(buffer);
        shared(|shared| match number {
            0 => 0,
            1000..2000 => shared.aims[number - 1001].address,
            _ => shared.paths.iter().find(|path| path.1 == number - 3000).expect("a way of the case").0,
        })
    }
    0x1_4108_b010 load_item(buffer: usize) -> usize {
        let number = read(buffer);
        if number == 0 { 0 } else { shared(|shared| shared.items[number - 2001]) }
    }
    0x1_402f_80c0 save_object(object: usize, buffer: usize) {
        let object = object_at(object);
        write(buffer, object.map_or(0, |object| object.form.id.0 as usize));
        write(buffer, object.and_then(|object| object.parts).unwrap_or(0) as usize);
    }
    0x1_402f_8100 load_object(object: usize, buffer: usize) {
        let (form, parts) = (read(buffer), read(buffer));
        let made = |form| Object {
            form: f4_forms::Link::new(FormId(form as u32)),
            parts: Some(parts as u64).filter(|parts| *parts != 0),
        };
        write_object(object, (form != 0).then(|| made(form)));
    }
}

/// The number of the middle of the body as an `ACTOR_LOS_LOCATION`.
const TORSO: u32 = 3;
/// The size of `InteractionUtils::InteractionCombatData`.
const CLIP_SIZE: usize = 0x28;

/// Answers a question of another slice, as [`ours`](crate::ours) does.
fn other(name: &str) -> bool {
    scene(|scene| scene.yes(20, name, &[]))
}

fn wait(weapon: usize, purpose: Purpose) -> f32 {
    let weapon = object_at(weapon).expect("a gun");
    scene(|scene| {
        let (gun, shooter) = (scene.gun(weapon.form), scene.shooter());
        scene.rules.gunfire.wait(&gun, &shooter, purpose, &mut scene.random)
    })
}

fn burst(weapon: usize, purpose: Purpose) -> f32 {
    let weapon = object_at(weapon).expect("a gun");
    scene(|scene| {
        let (gun, shooter) = (scene.gun(weapon.form), scene.shooter());
        let distance = scene.distance_squared(scene.target);
        scene.rules.gunfire.burst(&gun, &shooter, purpose, distance, &mut scene.random)
    })
}

fn range_bits(range: usize) -> [u64; 2] {
    let [min, max]: [f32; 2] = get(range, 0);
    [bits(min), bits(max)]
}

/// Where the game has the key for when a group threw a grenade last, and for when an attack moved somebody.
pub const GRENADE_THROWN: usize = 0x1_45a5_c920;
pub const ANIMATED_ATTACK: usize = 0x1_45ad_99f0;

/// Where the scene has a moment that somebody keeps in mind.
fn moment(scene: &mut Scene, key: usize) -> &mut f32 {
    match key {
        GRENADE_THROWN => &mut scene.group_threw_at,
        ANIMATED_ATTACK => &mut scene.moved_at,
        _ => panic!("nobody keeps {key:#x} in mind"),
    }
}

/// Writes a `NiMatrix3`: what our columns are, each with four numbers.
fn write_matrix(to: usize, matrix: Mat3) {
    for row in 0..3 {
        put(to, 16 * row, matrix.col(row).extend(0.0).to_array());
    }
}

/// Makes room in a `BSScrapArray`.
fn reserve(array: usize, count: u32, size: u32) {
    /// `BSTArrayAllocatorFunctor<BSScrapArrayAllocator>`.
    const FUNCTOR: usize = 0x1_42c4_9db8;
    let functor = [FUNCTOR, array];
    // SAFETY: the signature of `BSTArrayBase::InitialReserve`, which only looks at the functor.
    let is_done = unsafe {
        let reserve: unsafe extern "win64" fn(usize, *const [usize; 2], u32, u32) -> bool =
            std::mem::transmute(0x1_41b1_0d50_usize);
        reserve(0, &functor, count, size)
    };
    assert!(is_done);
}

/// Makes a `BSFixedString`, which the game drops again with what has it.
fn new_text(text: &str) -> usize {
    let (mut made, text) = (0, std::ffi::CString::new(text).unwrap());
    // SAFETY: the signature of its constructor from a text, which the game copies.
    unsafe {
        let construct: unsafe extern "win64" fn(*mut usize, *const i8) = std::mem::transmute(0x1_41b4_1d40_usize);
        construct(&mut made, text.as_ptr());
    }
    made
}

/// Writes a number where the game writes a save.
fn write(buffer: usize, number: usize) {
    let (data, position): (usize, u32) = (get(buffer, 8), get(buffer, 0x14));
    put(data, position as usize, number as u64);
    put(buffer, 0x14, position + 8);
}

/// Reads it again.
fn read(buffer: usize) -> usize {
    let (data, position): (usize, u32) = (get(buffer, 8), get(buffer, 0x24));
    put(buffer, 0x24, position + 8);
    get::<u64>(data, position as usize) as usize
}

/// Says whether a projectile explodes after a while.
pub fn set_explodes(projectile: usize, explodes: bool) {
    put(projectile, 0xc0, u32::from(explodes) << 2);
    put(projectile, 0xe4, if explodes { 3.0_f32 } else { 0.0 });
}

// Tables of virtual functions.

/// Where an actor has the actor values, and the state of its movement.
const VALUES: usize = 0x58;
const MOVEMENT: usize = 0x128;

extern "win64" fn heading(_: usize) -> f32 {
    scene(|scene| scene.number([0.0, 6.0], "heading", &[]))
}

extern "win64" fn draw(_: usize, draws: bool) {
    assert!(draws);
    scene(|scene| scene.did("draws"));
}

extern "win64" fn speed(movement: usize) -> f32 {
    let who = who(movement - MOVEMENT);
    scene(|scene| scene.number([0.0, 200.0], "speed", &[who]))
}

extern "win64" fn actor_value(_: usize, _: usize) -> f32 {
    if scene(|scene| scene.yes(70, "has points", &[])) { 5.0 } else { 0.0 }
}

/// Gives an actor the virtual functions that attacks use.
pub fn give_functions(person: &mut Actor) {
    person.functions[0x638 / 8] = heading as *const c_void;
    person.functions[0x648 / 8] = draw as *const c_void;
    person.actor.set(VALUES, keep([0, (actor_value as *const c_void).expose_provenance()]));
    let mut movement = [0; 16];
    movement[0x38 / 8] = (speed as *const c_void).expose_provenance();
    person.actor.set(MOVEMENT, keep(movement));
}

extern "win64" fn nothing(_: usize) -> usize {
    0
}

/// Virtual functions of forms: none of them gives anything.
pub fn form_functions() -> usize {
    static FUNCTIONS: OnceLock<usize> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| keep([(nothing as *const c_void).expose_provenance(); 0x100]))
}

extern "win64" fn min_range(item: usize) -> f32 {
    shared(|shared| item_range(shared, item).min)
}

extern "win64" fn max_range(item: usize) -> f32 {
    shared(|shared| item_range(shared, item).max)
}

fn item_range(shared: &Shared, item: usize) -> Range {
    let made = &shared.scene.items[shared.item_number(item).expect("an item")];
    made.item_range()
}

/// Virtual functions of an item.
pub fn item_functions() -> usize {
    static FUNCTIONS: OnceLock<usize> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| {
        let mut functions = [0; 16];
        functions[0x28 / 8] = (min_range as *const c_void).expose_provenance();
        functions[0x30 / 8] = (max_range as *const c_void).expose_provenance();
        keep(functions)
    })
}

extern "win64" fn drop_aim(made: usize) {
    shared(|shared| {
        let number = shared.aim_number(made);
        shared.aims[number - 1].is_there = false;
        shared.scene.did(format!("aim {number} ends"));
    });
}

extern "win64" fn can_hit(made: usize, degrees: f32) -> bool {
    shared(|shared| shared.scene.can_hit(shared.aim_number(made), degrees))
}

extern "win64" fn can_hit_other(made: usize, _stance: usize, _place: usize, target: usize) -> bool {
    shared(|shared| {
        let about = [shared.aim_number(made), shared.who(target)].map(|number| number as u64);
        shared.scene.yes(80, "can hit other", &about)
    })
}

extern "win64" fn update_aim(made: usize) {
    shared(|shared| {
        let number = shared.aim_number(made);
        let (about, scene) = ([number as u64], &mut shared.scene);
        scene.did(format!("aim {number} is updated"));
        put(made, aim::PLACE, scene.vector(900.0, "aim", &about).to_array());
        put(made, aim::FLAGS, get::<u32>(made, aim::FLAGS) | 1);
        if shared.aims[number - 1].is_shot {
            put(made, aim::TARGET_PLACE, scene.vector(900.0, "goal", &about).to_array());
            put(made, aim::FLIGHT_TIME, scene.number([0.0, 2.0], "flight", &about));
        }
    });
}

extern "win64" fn clone_aim(made: usize) -> usize {
    let clone = memory(0xd0);
    for offset in (0..0xd0).step_by(8) {
        put(clone, offset, get::<u64>(made, offset));
    }
    put(clone, 8, 0_u32);
    add_aim(clone, true)
}

/// Virtual functions of an aim: for a shot, or for a blow.
fn aim_functions(is_shot: bool) -> usize {
    static FUNCTIONS: OnceLock<[usize; 2]> = OnceLock::new();
    FUNCTIONS.get_or_init(|| {
        let mut functions = [0; 17];
        for (place, function) in [
            (0x8, drop_aim as *const c_void),
            (0x28, can_hit_other as *const c_void),
            (0x50, can_hit as *const c_void),
            (0x68, update_aim as *const c_void),
        ] {
            functions[place / 8] = function.expose_provenance();
        }
        let of_blow = keep(functions);
        functions[0x78 / 8] = (clone_aim as *const c_void).expose_provenance();
        [of_blow, keep(functions)]
    })[usize::from(is_shot)]
}

extern "win64" fn drop_path(path: usize) {
    shared(|shared| {
        let number = shared.path_number(path);
        shared.paths.retain(|other| other.0 != path);
        shared.scene.did(format!("path {number} ends"));
    });
}

extern "win64" fn class_of_path(path: usize) -> u32 {
    /// The function that gives the number of a class.
    const CLASS: usize = 0x1_4108_a550;
    let is_animated = shared(|shared| shared.path_number(path)) % 2 == 1;
    let name = if is_animated { c"CombatAnimatedPath" } else { c"CombatPath" };
    // SAFETY: the signature of `CombatObjectBase::GenerateClassType`.
    unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(*const i8) -> u32>(CLASS)(name.as_ptr()) }
}

extern "win64" fn update_path(path: usize) {
    shared(|shared| shared.scene.did(format!("path {} goes on", shared.path_number(path))));
}

extern "win64" fn start_path(path: usize) {
    shared(|shared| shared.scene.did(format!("path {} starts", shared.path_number(path))));
}

fn path_functions() -> usize {
    static FUNCTIONS: OnceLock<usize> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| {
        let mut functions = [0; 16];
        for (place, function) in [
            (0x8, drop_path as *const c_void),
            (0x10, class_of_path as *const c_void),
            (0x28, update_path as *const c_void),
            (0x38, start_path as *const c_void),
        ] {
            functions[place / 8] = function.expose_provenance();
        }
        keep(functions)
    })
}
