//! A made-up room in which things explode. What the game asks about it is answered here, and ours gets the same answers.
//! What an explosion does is written down in its order.

use std::{cell::RefCell, collections::HashMap};

use f4_core::random::Random;
use f4_forms::{Any, FormId, Link, equipment::Weapon, projectile::Projectile};
use f4_gameplay::{
    explosion::{
        Candidate, Event, Explosion, Fade, Model, Movable, Origin, Owner, Person, Seen, Surroundings, Thing, Touched,
        TouchedLimb, layer,
    },
    hit,
};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Address, mixed, one_of,
    people::{body_key, key},
    read, write, zeros,
};

/// The numbers of what is in the room, as forms and for references that hold on to them.
pub const PLAYER: u32 = 1;
pub const PEOPLE: std::ops::RangeInclusive<u32> = 1..=6;
pub const OBJECTS: std::ops::RangeInclusive<u32> = 7..=12;
/// Another explosion, a projectile and a hazard.
pub const PASSING: std::ops::RangeInclusive<u32> = 13..=15;
/// The projectile that an explosion can come from.
pub const SHOT: u32 = 16;
/// Something that explosions leave behind, and that fades.
pub const LEFT: std::ops::RangeInclusive<u32> = 20..=39;
/// Explosions themselves.
pub const FIRST_EXPLOSION: u32 = 100;

/// Numbers of forms that nobody looks up.
pub mod form {
    pub const FILLED_IMAGE: u32 = 0x7001;
    pub const SOUNDS_UNDER_WATER: [u32; 2] = [0x7002, 0x7003];
    pub const STANDS_FIRM: u32 = 0x7004;
    pub const SKILL: u32 = 0x7005;
    pub const WEAPON: u32 = 0x7006;
    pub const SPELL: u32 = 0x7007;
    pub const CONDITION: u32 = 0x7100;
}

/// How long the longest sound is, in milliseconds.
const LONGEST: u32 = 9_000;

/// A body in the room.
#[derive(Clone, Debug)]
pub struct Body {
    pub ours: Touched,
    /// Its nearest place, in the units of physics. So is `middle`.
    pub place: Vec3,
    pub material: Option<FormId>,
    pub middle: Vec3,
    pub mass: f32,
}

/// How the game has an explosion, and what the room says about its model.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub address: Address,
    pub number: u32,
    pub place: Vec3,
    /// From which frame on it has a model. Nothing if it never gets one.
    pub loads_at: Option<u32>,
    pub blast_radius: Option<f32>,
    pub seconds: Option<f32>,
    pub reaches_at: f32,
    /// From which frame on all of its sounds are known.
    pub sounds_at: u32,
}

/// The room.
#[derive(Default)]
pub struct Room {
    pub seed: u32,
    pub frame: u32,
    pub bodies: Vec<Body>,
    /// Where the things are.
    pub places: HashMap<u32, Vec3>,
    pub addresses: HashMap<u32, Address>,
    pub explosions: Vec<Shown>,
    /// Which of them has its turn.
    pub current: Option<usize>,
    pub vats_camera: Option<Vec3>,
    /// How many lines were looked along in this frame.
    pub looks: u32,
    /// What the explosions of ours or of the game did.
    pub log: Vec<(u32, Event)>,
    /// What they did while they asked.
    pub asked: Vec<Done>,
    /// The sounds that each of ours plays.
    pub sounds: HashMap<u32, Vec<u32>>,
    /// How many things were left behind.
    pub left: u32,
    /// To whom the game looked from where, for chains.
    pub lines: Vec<(u32, Vec3)>,
    /// The projectiles that are beams.
    pub beams: Vec<u32>,
}

/// Something that one of both did for which the port has no event.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// Somebody was hit, with this damage and power.
    Hurt { who: u32, damage: f32, power: f32 },
    /// A sound began.
    Played(u32),
    /// Walls were looked for along this line.
    Looked([Vec3; 2]),
    /// Somebody was looked for from a place.
    Aimed([Vec3; 2]),
    /// Something flew out of it.
    Threw { projectile: u32, origin: Vec3, angles: [f32; 2] },
}

thread_local! {
    pub static ROOM: RefCell<Room> = RefCell::default();
}

pub fn room<R>(action: impl FnOnce(&mut Room) -> R) -> R {
    ROOM.with_borrow_mut(action)
}

/// The number behind a key of ours.
pub fn number_of(key: ReferenceKey) -> u32 {
    use slotmap::Key;

    key.data().as_ffi() as u32
}

pub fn index_of(body: BodyKey) -> usize {
    use slotmap::Key;

    body.data().as_ffi() as u32 as usize - 1
}

impl Room {
    fn roll(&self, about: &[u32]) -> u32 {
        mixed(&[&[self.seed][..], about].concat())
    }

    pub fn is(&self, question: u32, who: u32, one_in: u32) -> bool {
        self.roll(&[question, who]).is_multiple_of(one_in)
    }

    fn number(&self, about: &[u32], most: f32) -> f32 {
        (self.roll(about) % 10_007) as f32 / 10_007.0 * most
    }

    fn vector(&self, about: u32, who: u32, most: f32) -> Vec3 {
        Vec3::from_array([0, 1, 2].map(|axis| self.number(&[about, who, axis], most * 2.0) - most))
    }

    pub fn ask(&mut self, done: Done) {
        self.asked.push(done);
    }

    pub fn event(&mut self, event: Event) {
        let who = self.current.map_or(0, |index| self.explosions[index].number);
        self.log.push((who, event));
    }

    pub fn model(&self, shown: &Shown) -> Model {
        match shown.loads_at {
            None => Model::None,
            Some(frame) if self.frame < frame => Model::Loading,
            Some(_) => {
                let Shown { blast_radius, seconds, reaches_at, .. } = *shown;
                Model::Ready { blast_radius, seconds, reaches_at }
            }
        }
    }

    pub fn perks(&self, place: u32, number: f32) -> f32 {
        number * one_of(self.roll(&[1, place, self.frame]), &[1.0, 1.25, 0.5, 2.0])
    }

    /// Whether a sound can be played. Each has a length.
    pub fn play(&mut self, sound: u32) -> bool {
        self.ask(Done::Played(sound));
        !self.is(2, sound, 4)
    }

    pub fn milliseconds(&self, sound: u32) -> u32 {
        self.roll(&[3, sound]) % LONGEST
    }

    pub fn knows_sounds(&self, shown: &Shown) -> bool {
        self.frame >= shown.sounds_at
    }

    pub fn water_level(&self, place: Vec3) -> Option<f32> {
        (!self.is(4, 0, 3)).then(|| place.z + self.number(&[5, place.x.to_bits()], 600.0) - 300.0)
    }

    /// Bodies that touch a small box around a place.
    pub fn bodies_at(&self, place: Vec3) -> Vec<usize> {
        let count = self.roll(&[6, place.y.to_bits()]) % 3;
        (0..count).map(|index| self.roll(&[7, index, place.x.to_bits()]) as usize % self.bodies.len()).collect()
    }

    pub fn is_water(&self, what: u32) -> bool {
        self.is(8, what, 3)
    }

    /// Which bodies an explosion reaches, the nearest first, with the distance in units of physics.
    pub fn touched(&self, middle: Vec3, radius: f32, to_game: f32) -> Vec<(usize, f32)> {
        let distance = |body: &Body| (body.place * to_game).distance(middle) / to_game;
        let bodies = self.bodies.iter().enumerate().map(|(index, body)| (index, distance(body)));
        let mut bodies: Vec<_> = bodies.filter(|&(_, distance)| distance * to_game < radius).collect();
        bodies.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        bodies
    }

    /// The parts of somebody's body, with the distance in units of physics. Some are not near.
    pub fn limbs(&self, who: u32) -> Vec<TouchedLimb> {
        const PARTS: u32 = 9;
        let near = (0..PARTS).filter(|&part| !self.is(20, who * 100 + part, 5));
        near.map(|part| self.limb(who, part)).collect()
    }

    pub fn limb(&self, who: u32, part: u32) -> TouchedLimb {
        let roll = |question| self.roll(&[question, who, part]);
        let limb = (!roll(21).is_multiple_of(7)).then(|| (roll(22) % 12) as u8);
        let has_condition = limb.is_some_and(|limb| !self.is(23, limb.into(), 6));
        TouchedLimb {
            layer: one_of(
                roll(24),
                &[layer::LIMBS, layer::LIMBS, layer::DEAD_LIMBS, layer::LOOSE_LIMBS, layer::WALKER],
            ),
            is_off: roll(25).is_multiple_of(6),
            limb,
            // Several limbs have the same condition.
            condition: limb
                .filter(|_| has_condition)
                .map(|limb| Link::new(FormId(form::CONDITION + u32::from(limb) / 2))),
            distance: self.number(&[26, who, part], 3.0) - 1.5,
        }
    }

    pub fn is_ghost(&self, who: u32) -> bool {
        self.is(30, who, 8)
    }

    pub fn can_be_hurt_by(&self, who: u32, owner: u32) -> bool {
        !self.is(31, who * 100 + owner, 6)
    }

    /// The flags of a reference.
    pub fn flags(&self, who: u32) -> u32 {
        const DELETED: u32 = 1 << 23;
        const OFF: u32 = 1 << 11;
        const BREAKABLE: u32 = 1 << 24;
        let gone = one_of(self.roll(&[32, who]), &[0, 0, 0, 0, 0, 0, 0, DELETED, OFF]);
        gone | if self.is(33, who, 2) { BREAKABLE } else { 0 }
    }

    pub fn has_pieces(&self, what: u32) -> bool {
        self.is(34, what, 2)
    }

    /// The middle and radius of a model, and of the pose of somebody in units of physics.
    pub fn bound(&self, who: u32) -> Option<(Vec3, f32)> {
        let radius = if self.is(35, who, 8) { 0.0 } else { 40.0 };
        (!self.is(36, who, 9)).then(|| (self.place(who) + self.vector(37, who, 60.0), radius))
    }

    pub fn pose(&self, who: u32) -> Option<[Vec3; 2]> {
        let least = self.vector(38, who, 20.0);
        let most = least + self.vector(39, who, 2.0) + 2.0;
        (PEOPLE.contains(&who) && self.is(40, who, 2)).then_some([least, most])
    }

    pub fn place(&self, who: u32) -> Vec3 {
        self.places[&who]
    }

    /// What is on the way to somebody: which part of the way is before it, and which body. Not sorted.
    pub fn on_way(&self, to: u32) -> Vec<(f32, usize)> {
        let count = self.roll(&[41, to]) % 4;
        // Some things are so near that they do not always count.
        let most = if self.is(68, to, 3) { 0.01 } else { 1.0 };
        let any = |index| {
            let body = self.roll(&[43, to, index]) as usize % self.bodies.len();
            (self.number(&[42, to, index], most), body)
        };
        (0..count).map(any).collect()
    }

    /// What a line meets, the nearest first: bodies with the normal there, and whether it is met from inside.
    pub fn look(&mut self, middle: Vec3) -> Vec<(usize, Vec3, bool)> {
        self.looks += 1;
        let (turn, seed) = (self.looks, self.frame);
        let count = self.roll(&[44, turn, seed]) % 4;
        let mut seen: Vec<_> =
            (0..count).map(|index| self.roll(&[45, turn, seed, index]) as usize % self.bodies.len()).collect();
        // The body that one looks for is mostly there.
        let distance = |index: &usize| self.bodies[*index].ours.place.distance_squared(middle);
        if !self.is(46, turn * 1000 + seed, 4) {
            seen.extend((0..self.bodies.len()).min_by(|a, b| distance(a).total_cmp(&distance(b))));
        }
        let hit = |(nth, index): (usize, usize)| {
            let about = turn * 1000 + seed * 100 + nth as u32;
            let normal = match self.roll(&[47, about]) % 8 {
                0 => Vec3::ZERO,
                1 => Vec3::NAN,
                // A ceiling, below which what is near does not count.
                2 | 3 => Vec3::NEG_Z,
                _ => self.vector(48, about, 1.0),
            };
            (index, normal, self.is(49, about, 3))
        };
        seen.into_iter().enumerate().map(hit).collect()
    }

    pub fn is_dead(&self, who: u32) -> bool {
        self.is(50, who, 6)
    }

    pub fn value(&self, who: u32, value: u32) -> f32 {
        let roll = self.roll(&[51, who, value]);
        match value {
            form::STANDS_FIRM => one_of(roll, &[0.0, 0.0, 0.0, 1.0]),
            _ => one_of(roll, &[0.0, 15.0, 50.0, 100.0, 400.0]),
        }
    }

    pub fn full_value(&self, who: u32, value: u32) -> f32 {
        self.value(who, value) + 20.0
    }

    pub fn is_melting(&self, who: u32) -> bool {
        self.is(52, who, 3)
    }

    /// How much health a hit takes.
    pub fn hurt(&mut self, who: u32, damage: f32, power: f32) -> f32 {
        self.ask(Done::Hurt { who, damage, power });
        damage * power * one_of(self.roll(&[53, who]), &[0.0, 0.5, 1.0])
    }

    /// The skill that the weapon of the explosions needs.
    pub fn skill(&self, who: u32) -> Option<f32> {
        (self.skill_kind() == 2).then(|| self.value(who, form::SKILL))
    }

    /// The kind of the actor value of the weapon. Only 2 is a skill, and 0 stands for none.
    pub fn skill_kind(&self) -> u32 {
        self.roll(&[54]) % 4
    }

    pub fn shown(&self, explosion: &Explosion) -> Shown {
        *self.explosions.iter().find(|shown| shown.place == explosion.place).expect("each is at its own place")
    }

    /// Everybody near a place, whether they are ghosts or not.
    pub fn people_near(&self, place: Vec3, distance: f32) -> Vec<u32> {
        PEOPLE.filter(|&who| self.is_there(who) && self.place(who).distance(place) < distance).collect()
    }

    pub fn height(&self, who: u32) -> f32 {
        self.number(&[61, who], 130.0)
    }

    pub fn is_with_player(&self, who: u32) -> bool {
        self.is(62, who, 4)
    }

    pub fn is_enemy(&self, who: u32, of: u32) -> bool {
        !self.is(63, who * 100 + of, 4)
    }

    /// Whether nothing is between a place and somebody.
    pub fn is_open(&self, who: u32) -> bool {
        !self.is(64, who, 5)
    }

    /// Whether somebody is there at all. Some go after a while.
    pub fn is_there(&self, who: u32) -> bool {
        !self.is(65, who, 6) || self.frame < 150
    }

    /// The heading and pitch of something that is thrown at somebody.
    pub fn aim(&mut self, from: Vec3, to: u32) -> [f32; 2] {
        self.ask(Done::Aimed([from, self.place(to)]));
        [66, 67].map(|question| self.number(&[question, to], 3.0))
    }

    /// How far something is that fades.
    pub fn fade(&self, what: u32) -> Fade {
        let change = self.frame / 8;
        one_of(
            self.roll(&[60, what, change]),
            &[Fade::Shown, Fade::Shown, Fade::Shown, Fade::Invisible, Fade::Invisible, Fade::Loading, Fade::Gone],
        )
    }
}

/// Ours asks here.
pub struct Ours {
    /// Game units in one of physics.
    pub to_game: f32,
}

impl Ours {
    fn touched(&self, index: usize) -> Touched {
        room(|room| room.bodies[index].ours)
    }
}

impl Surroundings for Ours {
    fn ask_player_perks(&mut self, place: f4_ai::perks::Place, number: f32) -> f32 {
        room(|room| room.perks(place.0.into(), number))
    }

    fn vats_camera(&self) -> Option<Vec3> {
        room(|room| room.vats_camera)
    }

    fn player(&self) -> (ReferenceKey, Vec3) {
        (key(PLAYER), room(|room| room.place(PLAYER)))
    }

    fn model(&mut self, explosion: &Explosion) -> Model {
        room(|room| room.model(&room.shown(explosion)))
    }

    fn play(&mut self, explosion: &Explosion, sound: Link<Any>) -> bool {
        room(|room| {
            let number = room.shown(explosion).number;
            let works = room.play(sound.id.0);
            if works {
                room.sounds.entry(number).or_default().push(sound.id.0);
            }
            works
        })
    }

    fn seconds_of_sounds(&self, explosion: &Explosion) -> Option<f32> {
        room(|room| {
            let shown = room.shown(explosion);
            let sounds = room.sounds.get(&shown.number).map_or(&[][..], |sounds| sounds);
            let longest = sounds.iter().map(|&sound| room.milliseconds(sound)).max().unwrap_or(0);
            room.knows_sounds(&shown).then_some(longest as f32 * 0.001)
        })
    }

    fn sounds_under_water(&self) -> [Option<Link<Any>>; 2] {
        form::SOUNDS_UNDER_WATER.map(|id| Some(Link::new(FormId(id))))
    }

    fn water_level(&self, place: Vec3) -> Option<f32> {
        room(|room| room.water_level(place))
    }

    fn water_objects(&self, place: Vec3) -> Vec<Vec3> {
        room(|room| {
            let keys = room.bodies_at(place).into_iter().filter_map(|index| room.bodies[index].ours.thing.key());
            keys.map(number_of).filter(|&what| room.is_water(what)).map(|what| room.place(what)).collect()
        })
    }

    fn touch(&mut self, middle: Vec3, radius: f32) -> Vec<Touched> {
        let touched = room(|room| room.touched(middle, radius, self.to_game));
        touched.into_iter().map(|(index, _)| self.touched(index)).collect()
    }

    fn touch_limbs(&mut self, who: ReferenceKey, _: Vec3, radius: f32) -> Vec<TouchedLimb> {
        let limbs = room(|room| room.limbs(number_of(who)));
        let in_game = |limb: TouchedLimb| TouchedLimb { distance: limb.distance * self.to_game + radius, ..limb };
        limbs.into_iter().map(in_game).collect()
    }

    fn is_spared(&self, who: ReferenceKey, owner: Option<ReferenceKey>) -> bool {
        let who = number_of(who);
        room(|room| room.is_ghost(who) || owner.is_some_and(|owner| !room.can_be_hurt_by(who, number_of(owner))))
    }

    fn is_gone(&self, who: ReferenceKey) -> bool {
        room(|room| room.flags(number_of(who)) & (1 << 23 | 1 << 11) != 0)
    }

    fn place(&self, who: ReferenceKey) -> Vec3 {
        room(|room| room.place(number_of(who)))
    }

    fn middle(&self, who: ReferenceKey) -> Option<Vec3> {
        let who = number_of(who);
        room(|room| {
            let (middle, _) = room.bound(who).filter(|&(_, radius)| radius != 0.0)?;
            Some(room.pose(who).map_or(middle, |[least, most]| (least + most) * 0.5 * self.to_game))
        })
    }

    fn on_way(&self, way: [Vec3; 2], to: ReferenceKey) -> Vec<(f32, Option<ReferenceKey>)> {
        room(|room| {
            room.ask(Done::Looked(way));
            let mut met = room.on_way(number_of(to));
            met.sort_by(|a, b| a.0.total_cmp(&b.0));
            met.into_iter().map(|(part, index)| (part, room.bodies[index].ours.thing.key())).collect()
        })
    }

    fn person(&self, who: ReferenceKey) -> Person {
        const HEALTH: u32 = 724;
        let who = number_of(who);
        room(|room| Person {
            is_dead: room.is_dead(who),
            stands_firm: room.value(who, form::STANDS_FIRM) != 0.0,
            health: room.value(who, HEALTH),
            full_health: room.full_value(who, HEALTH),
            is_melting: room.is_melting(who),
        })
    }

    fn is_breakable(&self, what: ReferenceKey) -> bool {
        room(|room| room.flags(number_of(what)) & 1 << 24 != 0)
    }

    fn hurt(&mut self, _: &Explosion, who: ReferenceKey, blast: &hit::Blast<'static>) -> f32 {
        room(|room| room.hurt(number_of(who), blast.damage, blast.power))
    }

    fn movable(&self, body: BodyKey) -> Option<Movable> {
        room(|room| {
            let body = &room.bodies[index_of(body)];
            Some(Movable { middle: body.middle * self.to_game, mass: body.mass })
        })
    }

    fn look(&self, from: Vec3, direction: Vec3, length: f32) -> Vec<Seen> {
        room(|room| {
            room.ask(Done::Looked([from, direction * length]));
            let seen = room.look(from + direction * length * 0.5);
            let of_body = |(index, normal, is_inside): (usize, Vec3, bool)| {
                let Body { ours, material, .. } = &room.bodies[index];
                let is_person = matches!(ours.thing, Thing::Person(_));
                Seen {
                    body: body_key(index as u32 + 1),
                    normal,
                    is_inside,
                    is_person,
                    material: material.map(Link::new),
                }
            };
            seen.into_iter().map(of_body).collect()
        })
    }

    fn skill(&self, owner: Owner, _: Origin) -> Option<f32> {
        room(|room| room.skill(number_of(owner.key)))
    }

    fn people_near(&self, place: Vec3, distance: f32, owner: Owner) -> Vec<Candidate> {
        room(|room| {
            let candidate = |who: u32| Candidate {
                key: key(who),
                place: room.place(who),
                height: room.height(who),
                is_out: room.bound(who).is_none() || room.is_ghost(who) || room.is_dead(who),
                is_with_player: room.is_with_player(who),
                is_enemy: room.is_enemy(who, number_of(owner.key)),
            };
            room.people_near(place, distance).into_iter().map(candidate).collect()
        })
    }

    fn is_open(&self, place: Vec3, who: ReferenceKey) -> bool {
        // The game looks along more lines than ours.
        let who = number_of(who);
        room(|room| {
            let is_known = room.lines.iter().any(|&(to, from)| to == who && from.distance(place) < 0.01);
            assert!(is_known, "no line from {place} to {who} in {:?}", room.lines);
            room.is_open(who)
        })
    }

    fn stands(&self, who: ReferenceKey) -> Option<(Vec3, f32)> {
        let who = number_of(who);
        room(|room| room.is_there(who).then(|| (room.place(who), room.height(who))))
    }

    fn aim(&self, _: Link<Projectile>, from: Vec3, to: ReferenceKey) -> [f32; 2] {
        room(|room| room.aim(from, number_of(to)))
    }
}

/// The weapon of all explosions that have one.
pub fn origin() -> Origin {
    Origin { weapon: Link::<Weapon>::new(FormId(form::WEAPON)), stack: None }
}

impl Room {
    /// Another room with other things in it.
    pub fn new(seed: u32, materials: &[FormId], to_game: f32, addresses: HashMap<u32, Address>) -> Self {
        /// How far from its middle there is something, in game units.
        const SIZE: f32 = 700.0;

        let mut room = Self { seed, addresses, ..Self::default() };
        let all = PEOPLE.chain(OBJECTS).chain(PASSING).chain([SHOT]).chain(LEFT);
        room.places = all.map(|who| (who, room.vector(70, who, SIZE))).collect();
        let mut random = Random::new(seed);
        let count = 10 + random.below(30);
        room.bodies = (0..count).map(|index| room.body(index, &mut random, materials, SIZE, to_game)).collect();
        room
    }

    fn body(&self, index: u32, random: &mut Random, materials: &[FormId], size: f32, to_game: f32) -> Body {
        const LAYERS: [u32; 11] = [1, 4, 5, 8, 10, 14, 20, 29, 30, 32, 33];
        let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
        let (place, normal, middle) = (vector(size) / to_game, vector(1.0), vector(size) / to_game);
        let of =
            |range: std::ops::RangeInclusive<u32>, roll: u32| range.start() + roll % (range.end() - range.start() + 1);
        let roll = random.number();
        let thing = match random.below(8) {
            0 | 1 => Thing::World,
            2..=4 => Thing::Person(key(of(PEOPLE, roll))),
            5 | 6 => Thing::Object(key(of(OBJECTS, roll))),
            _ => Thing::Passing(key(of(PASSING, roll))),
        };
        // What a thing is decides its size, or else the body does.
        let about = thing.key().map_or(1_000 + index, number_of);
        let size = one_of(self.roll(&[71, about]), &[0.0, 10.0, 64.0, 65.0, 300.0]);
        Body {
            ours: Touched {
                place: place * to_game,
                normal,
                body: body_key(index + 1),
                layer: LAYERS[random.below(LAYERS.len() as u32) as usize],
                is_trigger: random.below(8) == 0,
                is_movable: random.below(2) == 0,
                is_ground: thing == Thing::World && random.below(2) == 0,
                size,
                thing,
            },
            place,
            material: (random.below(8) != 0).then(|| materials[random.below(materials.len() as u32) as usize]),
            middle,
            mass: [0.5, 4.0, 5.0, 60.0, 900.0][random.below(5) as usize],
        }
    }
}

/// The address of something with a number, or 0.
pub fn address_of(number: u32) -> Address {
    room(|room| room.addresses.get(&number).copied().unwrap_or(0))
}

/// Something with functions that do nothing, apart from these.
pub fn object(size: usize, functions: &[(usize, *const std::ffi::c_void)]) -> Address {
    const FUNCTIONS: usize = 0xa00;
    extern "win64" fn nothing() -> usize {
        0
    }
    let (object, table) = (zeros(size), zeros(FUNCTIONS));
    (0..FUNCTIONS).step_by(8).for_each(|place| write(table, place, nothing as *const std::ffi::c_void));
    functions.iter().for_each(|&(place, function)| write(table, place, function));
    write(object, 0, table);
    object
}

/// The number of a form.
pub fn id(form: Address) -> u32 {
    if form == 0 { 0 } else { read(form, 0x14) }
}
