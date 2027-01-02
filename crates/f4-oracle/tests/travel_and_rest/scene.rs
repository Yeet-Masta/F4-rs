//! A made-up world around the player, which both sides ask the same questions.

use std::hash::{DefaultHasher, Hash, Hasher};

use f4_forms::{FormId, Link, cell::Cell, world::World, world_location::WorldLocation};
use f4_gameplay::player::travel::{Jail, Request, Space, Stand};
use f4_world::{ReferenceKey, cells::Place};
use glam::Vec3;
use slotmap::{Key, KeyData};

use crate::original::Choices;

/// The first numbers of forms.
const ROOMS: u32 = 0x100;
const WORLDS: u32 = 0x200;
const LOCATIONS: u32 = 0x300;
/// How many rooms and locations there are, and how many worlds. Few worlds let journeys often stay in one.
const COUNT: u32 = 6;
const WORLD_COUNT: u32 = 2;
/// How many references there are, from 1 on. The first two are mounts, and nobody travels to them.
const REFERENCES: u32 = 40;

/// The reference with a number.
pub fn key(number: u32) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

/// The number of a reference.
pub fn number(key: ReferenceKey) -> u32 {
    key.data().as_ffi() as u32
}

/// A question that is answered with yes or no, always in the same way for the same things.
#[derive(Clone, Copy, Hash)]
pub enum Question {
    IsLoaded,
    HasRecord,
    IsShown,
    IsTransition,
    IsClosedWorld,
    IsClosedCell,
    IsFurniture,
    IsGone,
    IsLinked,
    HasWay,
    HasLocation,
    HasMarker,
    HasCell,
    IsOutside,
    CanFlyTo,
    Reserves,
    IsOwn,
    HasLand,
}

/// Everything that is not about the player.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    seed: u32,
    pub has_question: bool,
    pub is_dark: bool,
    pub is_loading_save: bool,
    pub is_survival: bool,
    pub saves: bool,
    pub lands: bool,
    pub speed: f32,
    pub has_model: bool,
    pub has_body: bool,
    pub is_overloaded: bool,
    pub sits: bool,
    pub seat_comes_along: bool,
    pub commands: bool,
    pub walking_speed: f32,
    pub heading: f32,
    pub eye_height: f32,
    pub settles: bool,
    pub has_seat: bool,
    pub mount: Option<u32>,
    pub is_flying: bool,
    pub mount_has_cell: bool,
    pub last_mount: Option<u32>,
    pub jail: Option<Jail>,
    pub after_jail: Option<Request>,
    pub saves_at_door: bool,
    pub place: Option<Place>,
    pub position: Vec3,
    pub queued: Option<Request>,
    pub after_start: Option<Request>,
    /// People near, and whether they move by themselves.
    pub people: Vec<(u32, bool)>,
}

impl Scene {
    fn hash(&self, question: Question, about: impl Hash) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.seed, question, about).hash(&mut hasher);
        hasher.finish()
    }

    /// Answers with yes for one of so many.
    pub fn one_in(&self, count: u64, question: Question, about: impl Hash) -> bool {
        self.hash(question, about).is_multiple_of(count)
    }

    fn number(&self, question: Question, about: impl Hash, least: f32, most: f32) -> f32 {
        let part = (self.hash(question, about) >> 40) as f32 / (1 << 24) as f32;
        least + part * (most - least)
    }

    pub fn is_there(&self, reference: u32) -> bool {
        !self.one_in(12, Question::IsGone, reference)
    }

    pub fn is_transition(&self, place: Place) -> bool {
        matches!(place, Place::Room(_)) && self.one_in(4, Question::IsTransition, place)
    }

    pub fn has_record(&self, place: Place) -> bool {
        !self.one_in(4, Question::HasRecord, place)
    }

    pub fn is_loaded(&self, place: Place) -> bool {
        self.has_record(place) && self.one_in(2, Question::IsLoaded, place)
    }

    pub fn is_shown(&self, place: Place) -> bool {
        self.has_record(place) && self.one_in(2, Question::IsShown, place)
    }

    pub fn is_closed_cell(&self, place: Place) -> bool {
        self.one_in(4, Question::IsClosedCell, place)
    }

    pub fn is_closed_world(&self, world: u32) -> bool {
        self.one_in(4, Question::IsClosedWorld, world)
    }

    pub fn is_furniture(&self, reference: u32) -> bool {
        self.one_in(2, Question::IsFurniture, reference)
    }

    /// What something is linked to, and that in turn. This never leads back.
    pub fn linked(&self, reference: u32) -> Option<u32> {
        let next = reference + 7;
        (next <= REFERENCES && self.one_in(2, Question::IsLinked, reference)).then_some(next)
    }

    /// The length of the way to something.
    pub fn way(&self, reference: u32) -> Option<f32> {
        // Equal lengths have to come up too.
        let length = self.number(Question::HasWay, reference, 0.0, 20.0).round() * 1500.0;
        (!self.one_in(4, Question::HasWay, reference)).then_some(length)
    }

    pub fn location_of(&self, reference: u32) -> Option<u32> {
        self.any_location((0, reference))
    }

    pub fn location_at(&self, place: Place) -> Option<u32> {
        self.any_location((1, place))
    }

    fn any_location(&self, about: impl Hash + Copy) -> Option<u32> {
        let location = LOCATIONS + (self.hash(Question::HasLocation, about) % u64::from(COUNT)) as u32;
        (!self.one_in(4, Question::HasLocation, (2, about))).then_some(location)
    }

    pub fn marker_of(&self, location: u32) -> Option<u32> {
        let marker = 1 + location - LOCATIONS + 20;
        (self.one_in(2, Question::HasMarker, location) && self.is_there(marker)).then_some(marker)
    }

    pub fn stand(&self, reference: u32) -> Stand {
        let number = |axis| self.number(Question::HasCell, (reference, axis), -60_000.0, 60_000.0);
        let angle = |axis| self.number(Question::HasCell, (reference, axis), -7.0, 7.0);
        let form = |first, count| FormId(first + self.hash(Question::HasCell, reference) as u32 % count);
        let place = match self.hash(Question::HasCell, (reference, 9)) % 16 {
            0 => None,
            1..5 => Some(Place::Room(Link::new(form(ROOMS, COUNT)))),
            _ => Some(Place::Square(Link::new(form(WORLDS, WORLD_COUNT)), [0, 0])),
        };
        Stand {
            place,
            position: Vec3::new(number(0), number(1), number(2)),
            angle: Vec3::new(angle(3), angle(4), angle(5)),
        }
    }

    /// Where a door leads to: a place, or a position in a world.
    pub fn behind(&self, door: u32) -> Stand {
        self.stand(door + 100)
    }

    pub fn middle_if_outside(&self, world: u32, point: Vec3) -> Option<[i16; 2]> {
        let middle = (world - WORLDS) as i16;
        self.one_in(4, Question::IsOutside, (world, point.x.to_bits())).then_some([middle * 3 - 8, 2 - middle])
    }

    pub fn can_fly_to(&self, marker: u32) -> bool {
        !self.one_in(4, Question::CanFlyTo, marker)
    }

    pub fn reserves(&self, furniture: u32) -> bool {
        self.one_in(2, Question::Reserves, furniture)
    }

    /// Whether a mount belongs to the player, and whether it is dead.
    pub fn mount_state(&self, mount: u32) -> [bool; 2] {
        [0, 1].map(|what| self.one_in(2 + 2 * what, Question::IsOwn, (mount, what)))
    }

    pub fn land(&self, place: Place) -> Option<f32> {
        let height = self.number(Question::HasLand, place, -60_000.0, 60_000.0);
        (!self.one_in(3, Question::HasLand, place)).then_some(height)
    }

    /// Any world around the player, with anything that they may want.
    pub fn any(choices: &mut Choices) -> Self {
        let mut scene = Self { seed: choices.0.number(), ..Self::default() };
        let reference = |choices: &mut Choices| 3 + choices.0.below(REFERENCES - 2);
        let mount = |choices: &mut Choices| 1 + choices.0.below(2);
        scene.has_question = choices.one_in(40);
        scene.is_dark = choices.one_in(2);
        scene.is_loading_save = choices.one_in(4);
        scene.is_survival = choices.one_in(4);
        scene.saves = !choices.one_in(4);
        scene.lands = !choices.one_in(4);
        scene.speed = choices.one_of(&[1.0, 1.0, 0.5, 3.0]);
        scene.has_model = !choices.one_in(5);
        scene.has_body = !choices.one_in(3);
        scene.is_overloaded = choices.one_in(12);
        scene.sits = choices.one_in(3);
        scene.seat_comes_along = choices.one_in(2);
        scene.commands = choices.one_in(3);
        scene.walking_speed = choices.one_of(&[0.0, -3.0, 80.0, 123.4]);
        scene.heading = choices.between(-3.1, 3.1);
        scene.eye_height = choices.between(0.0, 130.0);
        scene.settles = choices.one_in(2);
        scene.has_seat = choices.one_in(2);
        scene.mount = choices.one_in(3).then(|| mount(choices));
        scene.is_flying = choices.one_in(2);
        scene.mount_has_cell = !choices.one_in(3);
        scene.last_mount = choices.one_in(2).then(|| mount(choices)).filter(|&mount| scene.is_there(mount));
        scene.jail = choices.one_in(8).then(|| choices.one_of(&[Jail::Inside, Jail::Outside]));
        scene.after_jail = choices.one_in(2).then(|| any_request(choices, reference));
        scene.saves_at_door = choices.one_in(3);
        scene.place = (!choices.one_in(8)).then(|| any_place(choices));
        scene.position = choices.vector(60_000.0);
        scene.queued = (!choices.one_in(8)).then(|| any_request(choices, reference));
        scene.after_start = choices.one_in(6).then(|| any_request(choices, reference));
        scene.people = (0..choices.0.below(4)).map(|number| (3 + number, choices.one_in(3))).collect();
        scene
    }
}

pub fn room(number: u32) -> Link<Cell> {
    Link::new(FormId(number))
}

pub fn world(number: u32) -> Link<World> {
    Link::new(FormId(number))
}

pub fn location(number: u32) -> Link<WorldLocation> {
    Link::new(FormId(number))
}

pub fn any_space(choices: &mut Choices) -> Space {
    if choices.one_in(2) {
        Space::Room(room(ROOMS + choices.0.below(COUNT)))
    } else {
        Space::World(world(WORLDS + choices.0.below(WORLD_COUNT)))
    }
}

fn any_place(choices: &mut Choices) -> Place {
    let position = choices.vector(60_000.0);
    any_space(choices).cell_at(position)
}

fn any_request(choices: &mut Choices, reference: impl Fn(&mut Choices) -> u32) -> Request {
    let any = |choices: &mut Choices, one_in| choices.one_in(one_in).then(|| key(reference(choices)));
    Request {
        space: (!choices.one_in(6)).then(|| any_space(choices)),
        position: choices.vector(60_000.0),
        angle: choices.vector(7.0),
        marker: any(choices, 2),
        next_door: any(choices, 4),
        walks_out_of: any(choices, 4),
        furniture: any(choices, 3),
        waiting: choices.one_in(3).then(|| 1 + u64::from(choices.0.below(1000))),
        resets_weather: choices.one_in(2),
        may_save: choices.one_in(2),
        is_seamless: choices.one_in(3),
        blends_sky: choices.one_in(4),
    }
}
