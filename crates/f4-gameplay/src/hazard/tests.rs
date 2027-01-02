//! Hazards in a room that is easy to work with by hand.

use f4_formats::plugin::Header;
use f4_forms::load_order::{Plugin, Slot};
use slotmap::KeyData;

use super::*;

const FIRE: FormId = FormId(0x10);
const SPELL: u32 = 0x20;

fn key(number: u64) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | number).into()
}

/// A hazard of 10 feet that stays for a second, and hurts in each half of one. There can be two of a player's.
fn forms(flags: u32) -> Forms {
    let number = f32::to_bits;
    let bytes = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
    let record =
        |tag: &[u8; 4], id: u32, data: &[u8]| [&tag[..], &bytes(&[data.len() as u32, 0, id, 0, 131]), data].concat();
    let limit = 2;
    let numbers =
        [limit, number(10.0), number(1.0), 0, number(0.5), flags, SPELL, 0, 0, 0, 0, number(1.0), number(1.0)];
    let data = [&b"DNAM"[..], &52_u16.to_le_bytes(), &bytes(&numbers)].concat();
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(b"TES4", 0, &[]), record(b"HAZD", FIRE.0, &data)].concat(), None).unwrap();
    forms
}

/// A room with somebody who is 100 units away, and the player, who is 5 feet away.
#[derive(Default)]
struct Room {
    stops_slowly: bool,
    ground: Option<Vec3>,
}

impl Surroundings for Room {
    fn presence(&mut self, _: HazardKey, _: &Hazard) -> Presence {
        Presence { is_loading: false, has_model: true, is_cell_loaded: true, is_cell_ready: true }
    }

    fn stops_slowly(&mut self, _: HazardKey, _: &Hazard) -> bool {
        self.stops_slowly
    }

    fn ground(&self, _: Vec3, _: Vec3) -> Option<Vec3> {
        self.ground
    }

    fn people(&self) -> Vec<(ReferenceKey, Vec3)> {
        vec![(key(2), Vec3::X * 100.0), (key(3), Vec3::X * 300.0)]
    }

    fn player(&self) -> Option<(ReferenceKey, Vec3)> {
        Some((key(1), Vec3::X * 110.0))
    }

    fn is_enemy(&self, who: ReferenceKey, _: ReferenceKey) -> bool {
        who == key(2)
    }

    fn is_affected(&self, _: ReferenceKey, _: Link<Any>) -> bool {
        false
    }
}

/// What a hazard does in some frames of a quarter of a second.
fn live(hazards: &mut Hazards, forms: &Forms, room: &mut Room, frames: u32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..frames {
        hazards.update(0.25, forms, &Rules::default(), room, |_, event| events.push(event));
    }
    events
}

fn spawn(hazards: &mut Hazards, spawn: Spawn, now: f32, forms: &Forms) -> Option<HazardKey> {
    hazards.spawn(&spawn, now, Some(key(1)), forms, &Rules::default())
}

fn whom(events: &[Event]) -> Vec<ReferenceKey> {
    let who = events.iter().filter_map(|event| match event {
        Event::Cast(cast) => Some(cast.who),
        _ => None,
    });
    who.collect()
}

#[test]
fn hazards_hurt_in_their_radius_and_end() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    spawn(&mut hazards, Spawn::new(Link::new(FIRE), Vec3::ZERO), 1.0, &forms).unwrap();
    // It appears in the first frame, and looks around in every second one after that.
    let events = live(&mut hazards, &forms, &mut Room::default(), 3);
    assert_eq!(events[0], Event::Appeared(Vec3::ZERO));
    assert_eq!(whom(&events), [key(2), key(1)]);
    let events = live(&mut hazards, &forms, &mut Room::default(), 10);
    assert_eq!(events.last(), Some(&Event::Ended));
    assert_eq!(hazards.iter().count(), 0);
}

#[test]
fn only_enemies_of_the_owner_are_hurt() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    let mine = Spawn { owner: Some(key(1)), ..Spawn::new(Link::new(FIRE), Vec3::ZERO) };
    spawn(&mut hazards, mine, 1.0, &forms).unwrap();
    assert_eq!(whom(&live(&mut hazards, &forms, &mut Room::default(), 3)), [key(2)]);
}

#[test]
fn the_effect_gets_less_with_the_distance() {
    let (forms, mut hazards) = (forms(Record::TAPERS | Record::PLAYER_ONLY), Hazards::default());
    spawn(&mut hazards, Spawn::new(Link::new(FIRE), Vec3::ZERO), 1.0, &forms).unwrap();
    let events = live(&mut hazards, &forms, &mut Room::default(), 3);
    let parts: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Cast(cast) => Some((cast.who, cast.effectiveness)),
            _ => None,
        })
        .collect();
    // The player is half of 10 feet of 22 units away.
    assert_eq!(parts, [(key(1), 0.5)]);
}

#[test]
fn there_is_none_too_soon_or_too_near() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    let at = |x: f32| Spawn { owner: Some(key(1)), ..Spawn::new(Link::new(FIRE), Vec3::X * x) };
    assert!(spawn(&mut hazards, at(0.0), 1.0, &forms).is_some());
    assert!(spawn(&mut hazards, at(1_000.0), 1.05, &forms).is_none(), "too soon");
    assert!(spawn(&mut hazards, Spawn { is_needed: true, ..at(1_000.0) }, 1.05, &forms).is_some());
    // The root of 0.8 of 220 units is 197.
    assert!(spawn(&mut hazards, at(190.0), 2.0, &forms).is_none(), "too near");
    assert!(spawn(&mut hazards, at(200.0), 2.0, &forms).is_some());
}

#[test]
fn the_oldest_of_the_player_ends() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    let at = |x: f32| Spawn { owner: Some(key(1)), is_permanent: true, ..Spawn::new(Link::new(FIRE), Vec3::X * x) };
    let first = spawn(&mut hazards, at(0.0), 1.0, &forms).unwrap();
    live(&mut hazards, &forms, &mut Room::default(), 2);
    let second = spawn(&mut hazards, at(1_000.0), 2.0, &forms).unwrap();
    let third = spawn(&mut hazards, at(2_000.0), 3.0, &forms).unwrap();
    live(&mut hazards, &forms, &mut Room::default(), 2);
    assert!(hazards.get(first).is_none() && hazards.get(second).is_some() && hazards.get(third).is_some());
}

#[test]
fn models_can_take_a_while_to_stop() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    let key = spawn(&mut hazards, Spawn::new(Link::new(FIRE), Vec3::ZERO), 1.0, &forms).unwrap();
    let mut room = Room { stops_slowly: true, ..Room::default() };
    live(&mut hazards, &forms, &mut room, 1);
    hazards.end(key);
    assert_eq!(live(&mut hazards, &forms, &mut room, 1).last(), Some(&Event::Silenced));
    // It has 3 seconds, which are 12 frames.
    assert!(whom(&live(&mut hazards, &forms, &mut room, 12)).is_empty());
    assert!(hazards.get(key).is_some());
    live(&mut hazards, &forms, &mut room, 2);
    assert!(hazards.get(key).is_none());
}

#[test]
fn animations_say_when_they_have_stopped() {
    let (forms, mut hazards) = (forms(0), Hazards::default());
    let key = spawn(&mut hazards, Spawn::new(Link::new(FIRE), Vec3::ZERO), 1.0, &forms).unwrap();
    let mut room = Room { stops_slowly: true, ..Room::default() };
    live(&mut hazards, &forms, &mut room, 1);
    hazards.end(key);
    live(&mut hazards, &forms, &mut room, 1);
    hazards.finish(key);
    assert_eq!(live(&mut hazards, &forms, &mut room, 1), [Event::Ended]);
}

#[test]
fn some_fall_to_the_ground() {
    let (forms, mut hazards) = (forms(Record::FALLS), Hazards::default());
    let ground = Vec3::Z * -50.0;
    let key = spawn(&mut hazards, Spawn::new(Link::new(FIRE), Vec3::ZERO), 1.0, &forms).unwrap();
    live(&mut hazards, &forms, &mut Room { ground: Some(ground), ..Room::default() }, 1);
    assert_eq!(hazards.get(key).unwrap().place, ground);
}

#[test]
fn hazards_lie_on_surfaces() {
    let (forms, mut hazards) = (forms(Record::LIKE_SURFACE), Hazards::default());
    let wall = Spawn { normal: Vec3::X, forward: Vec3::Y, ..Spawn::new(Link::new(FIRE), Vec3::ZERO) };
    let key = spawn(&mut hazards, wall, 1.0, &forms).unwrap();
    let rotation = hazards.get(key).unwrap().rotation;
    assert!(rotation.z_axis.distance(Vec3::X) < 1e-6 && rotation.y_axis.distance(Vec3::Y) < 1e-6, "{rotation:?}");
}

#[test]
fn spells_lend_their_time_and_area() {
    let flags = Record::DURATION_OF_SPELL | Record::RADIUS_OF_SPELL;
    let both_hands = DualCast { factor: 2.0, is_longer: true, is_stronger: false };
    let spell = FromSpell { longest_duration: 4, largest_area: 15, dual_casting: Some(both_hands) };
    let mut spawn = Spawn { magnitude: 3.0, ..Spawn::new(Link::new(FIRE), Vec3::ZERO) };
    spawn.inherit(&spell, &forms(flags));
    assert_eq!((spawn.duration, spawn.radius, spawn.magnitude), (8.0, 15.0, 3.0));
}

#[test]
fn saves_keep_all_of_it() {
    let forms = forms(0);
    let saved = Danger {
        age: 1.0,
        lifetime: 2.0,
        target_timer: 0.25,
        radius: 12.0,
        magnitude: 4.0,
        flags: 0b10100,
        hazard: FIRE,
        owner: FormId(0x14),
    };
    let mut hazard = Hazard::placed(Link::new(FIRE), Vec3::ZERO, Mat3::IDENTITY, &forms);
    assert_eq!((hazard.lifetime, hazard.radius), (-1.0, 10.0));
    hazard.restore(&saved, Some(key(1)));
    assert_eq!(hazard.to_save(|_| FormId(0x14)), saved);
}
