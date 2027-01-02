//! What casting and using a weapon have in common.

use std::ffi::c_void;

use f4_ai::{
    detection::BodyPart,
    life::Weapon,
    packages::{
        places::{Area, Kind, Surroundings},
        rules::objects::ObjectKind,
        tree::{
            Outcome,
            use_object::aiming::{Aimer, Step, TravelKeeper},
        },
    },
};
use f4_formats::Result;
use f4_forms::{Any, Link};
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::stage::{
    Did, ME, Ours, Stage, form, key, link, number, number_of, object, part, position_at, read, room, theirs, write,
};

/// The facts that these tests share.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The area that the first input stands for, if it is not one of the stage's.
    pub area: Option<Area>,
    /// Whether an input for somebody who is gone stands for nobody. The original gives up at them, and does not ask for
    /// the next one.
    pub forgets_gone: bool,
    /// What they have with them, each with the kind that it is found as.
    pub carried: Vec<(u32, ObjectKind)>,
    pub weapon: u8,
    pub gun: u8,
    /// Whether they turned to the target.
    pub can_aim: bool,
    /// How many ways to an area were begun, and what comes of one.
    pub travels: u32,
    pub arrives: bool,
    pub loses_way: bool,
    /// Actions that can be done now.
    pub possible: Vec<u32>,
}

impl Stage {
    fn travel(&mut self, number: u32) -> Outcome {
        self.did.push(Did::Travel(number));
        match (self.hands.arrives, self.hands.loses_way) {
            (true, _) => Outcome::Succeeded,
            (false, true) => Outcome::Failed,
            (false, false) => Outcome::Continues,
        }
    }

    /// Does an action, by its place among the default objects of the game.
    pub fn act_at(&mut self, action: u32, target: u32, slot: u32, blow: Option<usize>) -> bool {
        self.did.push(Did::ActAt { action, target, slot, blow });
        self.hands.possible.contains(&action)
    }

    fn aim_at(&mut self, target: u32, part: Option<BodyPart>, tolerance: f32) -> bool {
        self.did.push(Did::AimAt { target, part, tolerance });
        self.hands.can_aim
    }
}

impl Aimer for Ours {
    type Travel = u32;

    fn travel(&mut self, _: &Area, travel: &mut Option<u32>) -> Outcome {
        let number = *travel.get_or_insert_with(|| {
            self.stage.hands.travels += 1;
            self.stage.hands.travels
        });
        self.stage.travel(number)
    }
    fn people_around(&self) -> Vec<ReferenceKey> {
        let is_person = |&who: &ReferenceKey| {
            let presence = self.presence(who);
            presence.is_some_and(|presence| presence.kind == Kind::Actor)
                && !self.stage.activation.is_disabled(number(who))
                && !self.stage.things[&number(who)].is_dead
        };
        self.stage.things.keys().copied().map(key).filter(is_person).collect()
    }
    fn carried(&self, kind: ObjectKind) -> Option<Link<Any>> {
        self.stage.hands.carried.iter().find(|(_, other)| *other == kind).and_then(|&(object, _)| link(object))
    }
    fn weapon(&self) -> Weapon {
        Weapon::from_number(self.stage.hands.weapon)
    }
    fn aim_at(&mut self, target: ReferenceKey, part: Option<BodyPart>, tolerance: f32) -> bool {
        self.stage.aim_at(number(target), part, tolerance)
    }
    fn prepare(&mut self, step: Step) {
        self.did(Did::Prepare(step));
    }
}

/// Ways to an area are only their numbers here.
impl TravelKeeper for Ours {
    type Travel = u32;

    fn save_travel(&self, travel: &u32, writer: &mut Writer<'_>) {
        writer.bytes(travel.to_le_bytes());
    }
    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<u32> {
        reader.read()
    }
}

fn prepare(step: Step) {
    theirs(|stage| stage.did.push(Did::Prepare(step)));
}

/// Where the way to an area has its number here. The original has something else there.
const TRAVEL_NUMBER: usize = 0x20;

unsafe extern "win64" fn begin_travel(travel: usize, area: usize) {
    assert_ne!(area, 0);
    let number = theirs(|stage| {
        stage.hands.travels += 1;
        stage.hands.travels
    });
    // SAFETY: the game passes one that it has just made, with so much room.
    unsafe { write(travel, TRAVEL_NUMBER, number) };
}

unsafe extern "win64" fn travel(travel: usize, context: usize, other: bool) {
    assert!(!other);
    const IS_FINISHED: usize = 0x10;
    // SAFETY: the game passes one that it has made, and its context.
    unsafe {
        match theirs(|stage| stage.travel(read(travel, TRAVEL_NUMBER))) {
            Outcome::Succeeded => write(context, IS_FINISHED, [true, true]),
            Outcome::Failed => write(context, IS_FINISHED, true),
            Outcome::Continues | Outcome::Left => {}
        }
    }
}

pub fn travel_number(travel: usize) -> Option<u32> {
    // SAFETY: the callers have one that the game has made, or none.
    (travel != 0).then(|| unsafe { read(travel, TRAVEL_NUMBER) })
}

unsafe extern "win64" fn save_travel(travel: usize, buffer: usize, _: usize) {
    // SAFETY: the buffer has its bytes and the position there.
    unsafe {
        let position: u32 = read(buffer, 0x14);
        write(read(buffer, 8), position as usize, read::<u32>(travel, TRAVEL_NUMBER));
        write(buffer, 0x14, position + 4);
    }
}

unsafe extern "win64" fn load_travel(travel: usize, buffer: usize, _: usize) {
    // SAFETY: as above, for a buffer to read from.
    unsafe {
        let position: u32 = read(buffer, 0x24);
        write(travel, TRAVEL_NUMBER, read::<u32>(read(buffer, 8), position as usize));
        write(buffer, 0x24, position + 4);
    }
}

unsafe extern "win64" fn keep_idle(_: usize, picks: bool) {
    assert!(!picks);
    prepare(Step::KeepIdle);
}

unsafe extern "win64" fn be_alert(_: usize, is_alert: bool) {
    prepare(Step::BeAlert(is_alert));
}

unsafe extern "win64" fn choose_equipment(_: usize, chooses: bool) {
    prepare(Step::ChooseEquipment(chooses));
}

pub unsafe extern "win64" fn draw_weapon(_: usize, draws: bool) {
    prepare(Step::DrawWeapon(draws));
}

unsafe extern "win64" fn face(_: usize, position: usize, tolerance: f32, one: f32, other: f32) {
    assert_eq!((one, other), (1.0, 1.0));
    prepare(Step::Face { position: position_at(position), tolerance });
}

unsafe extern "win64" fn face_nothing(_: usize) {
    prepare(Step::FaceNothing);
}

unsafe extern "win64" fn watch(_: usize, _: usize, who: usize) {
    prepare(Step::Watch((who != 0).then(|| key(number_of(who)))));
}

/// Lets the head turn back at once, or only as soon as it has.
unsafe extern "win64" fn watch_nobody(_: usize, _: usize, at_once: bool) {
    theirs(|stage| stage.did.push(if at_once { Did::Prepare(Step::Watch(None)) } else { Did::LookAway }));
}

unsafe extern "win64" fn look_level(_: usize, pitch: f32) {
    assert_eq!(pitch, 0.0);
    prepare(Step::LookLevel);
}

unsafe extern "win64" fn always_hit(_: usize, hits: bool) {
    prepare(Step::AlwaysHit(hits));
}

unsafe extern "win64" fn do_no_damage(_: usize, spares: bool) {
    prepare(Step::DoNoDamage(spares));
}

unsafe extern "win64" fn aim_at(_: usize, _: usize, target: usize, other: bool, tolerance: f32, part: i32) -> bool {
    assert!(!other);
    let part = match part {
        0 => None,
        1 => Some(BodyPart::Eyes),
        2 => Some(BodyPart::Head),
        3 => Some(BodyPart::Torso),
        4 => Some(BodyPart::Feet),
        _ => panic!("{part}"),
    };
    theirs(|stage| stage.aim_at(number_of(target), part, tolerance))
}

unsafe extern "win64" fn is_in_same_space(one: usize, other: usize, _: bool) -> bool {
    let [one, other] = [one, other].map(number_of);
    theirs(|stage| stage.activation.space(one) == stage.activation.space(other))
}

/// Looks at one of the things that they have with them, and says whether the next one is asked for.
unsafe extern "win64" fn is_of_kind(search: usize, item: *const usize) -> u32 {
    // SAFETY: the game passes what it looks for, which begins with the kind, and an item, which begins with its object.
    unsafe {
        let object = *item;
        let kind = ObjectKind::from_number(read(search, 0)).unwrap();
        let is_it = theirs(|stage| stage.hands.carried.contains(&(number_of(object), kind)));
        if is_it {
            write(search, 8, object);
        }
        u32::from(!is_it)
    }
}

/// Calls a visitor for each person who is loaded, until it has enough. The order is by their numbers.
pub fn visit_people(mut visitor: impl FnMut(usize) -> bool) {
    let all = theirs(|stage| stage.things.keys().copied().collect::<Vec<_>>());
    for number in all {
        if !visitor(object(number)) {
            break;
        }
    }
}

/// Stands for `TESActionData::DoIt`.
unsafe extern "win64" fn act(action: usize) -> bool {
    // SAFETY: the game passes an action, which has all this there, and a text for the event if there is one.
    let (action, target, slot, event) =
        unsafe { (read::<usize>(action, 0x18), read(action, 0x10), read(action, 0x24), read::<usize>(action, 0x28)) };
    let blow = theirs(|stage| stage.weapon.blow_of(event));
    theirs(|stage| stage.act_at(number_of(action) - ACTIONS, number_of(target), slot, blow))
}

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4070_2750, begin_travel as _),
        (0x1_4070_2790, travel as _),
        (0x1_4070_2830, save_travel as _),
        (0x1_4070_2a00, load_travel as _),
        (0x1_40e3_5d50, keep_idle as _),
        (0x1_40e3_78f0, be_alert as _),
        (0x1_40e4_7490, choose_equipment as _),
        (0x1_40da_fad0, face as _),
        (0x1_40da_fed0, face_nothing as _),
        (0x1_40e4_53e0, watch as _),
        (0x1_40e4_5650, watch_nobody as _),
        (0x1_40d9_82c0, look_level as _),
        (0x1_40e7_9380, always_hit as _),
        (0x1_40e7_93c0, do_no_damage as _),
        (0x1_40e4_6aa0, aim_at as _),
        (0x1_403e_b220, is_in_same_space as _),
        (0x1_4071_eb10, is_of_kind as _),
        (0x1_40f1_e880, act as _),
    ]
}

/// Actions have these numbers, each with its place among the default objects of the game added to it.
const ACTIONS: u32 = 0x1000;
const LAST_ACTION: u32 = 120;

/// Puts the default objects into the game, with the animations for the hands, and a list of who is loaded.
pub fn prepare_actions(game: &Game) {
    const DEFAULT_OBJECTS: usize = 0x1_4006_b2a0;
    /// Where the game has the list of everybody who is loaded.
    const LOADED: usize = 0x1_459d_64c8;
    /// A number that the game calculates when it starts.
    const QUARTER_TURN: usize = 0x1_45a0_5a54;
    // SAFETY: the signature is that of the original, which has its objects there, and a pointer to the list.
    unsafe {
        *game.global::<usize>(LOADED) = room(0x200);
        *game.global::<f32>(QUARTER_TURN) = std::f32::consts::FRAC_PI_2;
        let objects = game.function::<unsafe extern "win64" fn() -> usize>(DEFAULT_OBJECTS)();
        for action in 0..=LAST_ACTION {
            write(objects, 0x20 + 8 * action as usize, form(ACTIONS + action));
        }
    }
}

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(facts: &Facts) {
    const INVENTORY: usize = 0xf8;
    thread_local!(static ROOM: [usize; 2] = [room(0x100), room(0x100)]);
    let [inventory, items] = ROOM.with(|&room| room);
    // SAFETY: the person has all this at these places, and the list has room for 16.
    unsafe {
        let state: u32 = read(object(ME), part::WEAPON);
        write(object(ME), part::WEAPON, state | u32::from(facts.weapon) << 1 | u32::from(facts.gun) << 14);
        write(inventory, 0x58, items);
        write(inventory, 0x68, facts.carried.len() as u32);
        for (place, &(carried, _)) in facts.carried.iter().enumerate() {
            write(items, place * 0x10, [form(carried), 0]);
        }
        // Searches have an inventory of their own.
        if !facts.carried.is_empty() {
            write(object(ME), INVENTORY, inventory);
        } else if read::<usize>(object(ME), INVENTORY) == inventory {
            write(object(ME), INVENTORY, 0_usize);
        }
    }
}
