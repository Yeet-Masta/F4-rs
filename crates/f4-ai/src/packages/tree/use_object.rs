//! Procedures with which people do something with an object: they lock [doors], [find](search) things and
//! [take](taking) them, [use](activation) them, [look](attention) at somebody, play [idles], cast [magic] or use a
//! [weapon].
//!
//! Each has a type for what is remembered of it, and a function `go_on` for a frame. What all of them have to know, and
//! what they want done, goes through [`User`]. Each adds a small trait for the rest.

pub mod activation;
pub mod aiming;
pub mod attention;
pub mod doors;
pub mod idles;
pub mod magic;
pub mod search;
pub mod taking;
pub mod weapon;

use std::f32::consts::{PI, TAU};

use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{Any, Link, package::PackageTarget};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use self::activation::Rest;
use super::{Outcome, behavior::Person};
use crate::packages::{
    choose::Closeness,
    inputs::Inputs,
    places::{Area, Space, Surroundings},
    rules::objects::ObjectKind,
    targets::found::Access,
};

/// Somebody who does something with an object.
///
/// Inputs are named by their place in the procedure, as in [`Given`].
pub trait User: Person + Surroundings {
    /// The person themselves.
    fn me(&self) -> ReferenceKey;
    /// How closely the game looks at the person. Nothing if it does not think for them at all.
    fn closeness(&self) -> Option<Closeness>;
    /// Where they look, as an angle from north in radians.
    fn heading(&self) -> f32;
    /// Whether they are on a way.
    fn is_walking(&self) -> bool;
    /// How far they are in sitting or lying down.
    fn rest(&self) -> Rest;
    /// Whether they are in furniture. Those who ride do not count, nor those who are just getting in or out.
    fn is_resting(&self) -> bool;
    /// They get up, or stop getting into something.
    fn stand_up(&mut self);
    /// Whether they sneak now. Nobody does who rides, or who swims without power armor.
    fn is_sneaking(&self) -> bool;
    /// Lets them always sneak, or not any more.
    fn sneak(&mut self, sneaks: bool);
    /// Whether they would attack somebody.
    fn would_attack(&self, who: ReferenceKey) -> bool;
    /// Decides what comes by chance.
    fn random(&mut self) -> &mut Random;

    /// Whether an object is of a kind, as [`ObjectKind::has`] has it.
    fn is_of_kind(&self, object: Link<Any>, kind: ObjectKind) -> bool;
    /// The kind that describes an object best, as [`ObjectKind::of`] has it.
    fn kind_of(&self, object: Link<Any>) -> Option<ObjectKind>;

    /// The reference that a target stands for, as [`Finder::target`](crate::packages::places::Finder::target) finds it.
    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey>;
    /// The area that an input stands for.
    fn area(&self, input: usize) -> Option<Area>;
    /// Who or what an input stands for now: the first of several objects. Nothing if that is gone.
    fn target(&self, input: usize) -> Option<Target>;
    /// How many there are of what an input stands for. That is known also if the reference is gone, as after it was taken.
    fn count(&self, input: usize) -> i32;
    /// Whether an input stands for this reference. Any one of several objects counts.
    fn is_target(&self, input: usize, reference: ReferenceKey) -> bool;
    /// Whether an input is a list of objects that is not used up yet. What it stands for now counts, so that it can stand
    /// for nothing after [`next_target`](Self::next_target).
    fn has_next_target(&self, input: usize) -> bool;
    /// Lets an input stand for the next object that was found for it.
    fn next_target(&mut self, input: usize);

    /// Turns their mind to something, or to nothing. Others see it as what the package is about.
    fn set_target(&mut self, target: Option<ReferenceKey>);
}

/// Who or what an input stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The object, or who or what has it.
    pub reference: ReferenceKey,
    /// What they want: an item inside of the reference, or what the reference is one of.
    pub object: Option<Link<Any>>,
    /// How many there are.
    pub count: i32,
    /// What somebody has to do to get it.
    pub access: Access,
}

/// The inputs that a step gives its procedure, by their place in it.
#[derive(Clone, Copy, Debug)]
pub struct Given<'a> {
    /// The number of each input, or nothing if the step leaves it out.
    pub places: &'a [Option<u8>],
    /// All inputs of the package.
    pub inputs: &'a Inputs,
}

impl<'a> Given<'a> {
    fn number(self, place: usize) -> Option<u8> {
        self.places.get(place).copied().flatten()
    }

    /// The value of a switch.
    pub fn bool(self, place: usize) -> Option<bool> {
        self.inputs.bool(self.number(place)?)
    }

    /// The value of a whole number.
    pub fn int(self, place: usize) -> Option<i32> {
        self.inputs.int(self.number(place)?)
    }

    /// The value of a fraction.
    pub fn float(self, place: usize) -> Option<f32> {
        self.inputs.float(self.number(place)?)
    }

    /// Whether a switch is on. It is off if the step leaves it out.
    fn is_on(self, place: usize) -> bool {
        self.bool(place).unwrap_or(false)
    }
}

/// Keeps an area if it is still there, and otherwise asks for the one of the first input.
fn keep_area(area: &mut Option<Area>, person: &impl User) -> bool {
    let is_there = |area: &Option<Area>| area.as_ref().is_some_and(|area| area.is_valid(person));
    if !is_there(area) {
        *area = person.area(0);
    }
    is_there(area)
}

/// The room or the world that an area is in.
fn space_of(area: &Area, world: &impl Surroundings) -> Option<Space> {
    match area {
        Area::Fixed(fixed) => fixed.space,
        Area::Cell { cell, .. } => Some(Space::Room(*cell)),
        Area::Around(_) | Area::Trigger(_) => world.presence(area.reference()?)?.space,
    }
}

/// Whether a reference is in the room or the world that an area is in.
fn is_in_space_of(area: &Area, reference: ReferenceKey, world: &impl Surroundings) -> bool {
    world.presence(reference).is_some_and(|presence| space_of(area, world) == presence.space)
}

/// What comes of a frame in which two things went on. Whoever has succeeded is done, whatever became of the other.
fn together(first: Outcome, second: Outcome) -> Outcome {
    match (first, second) {
        (Outcome::Succeeded, _) | (_, Outcome::Succeeded) => Outcome::Succeeded,
        (Outcome::Failed, _) | (_, Outcome::Failed) => Outcome::Failed,
        _ => Outcome::Continues,
    }
}

/// How far two headings are apart, in radians, from the difference between them. It is at most half a turn if both are
/// at most a full one.
fn apart(difference: f32) -> f32 {
    match difference {
        _ if difference > PI => TAU - difference,
        _ if difference >= 0.0 => difference,
        _ if difference > -PI => -difference,
        _ => difference + TAU,
    }
}

/// Writes a time on the clock of the AI as how far away it is from now, but for those that stand for never and always.
fn save_time(time: f32, now: f32, writer: &mut Writer<'_>) {
    writer.bytes(if is_moment(time) { time - now } else { time }.to_le_bytes());
}

fn load_time(now: f32, reader: &mut Reader<'_>) -> Result<f32> {
    let time = reader.read()?;
    Ok(if is_moment(time) { time + now } else { time })
}

fn is_moment(time: f32) -> bool {
    time > f32::MIN && time < f32::MAX
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use f4_forms::package::{Input, InputValue, Package};

    use super::{Given, apart};
    use crate::packages::inputs::Inputs;

    #[test]
    fn inputs_are_found_by_their_place() {
        let mut package = Package::default();
        package.inputs =
            vec![Input { number: 7, value: InputValue::Int(3) }, Input { number: 2, value: InputValue::Bool(true) }];
        let inputs = Inputs::from(&package);
        let given = Given { places: &[Some(2), None, Some(7)], inputs: &inputs };
        assert_eq!((given.bool(0), given.int(1), given.int(2), given.int(3)), (Some(true), None, Some(3), None));
        // An input of another type counts as none.
        assert_eq!((given.int(0), given.is_on(2)), (None, false));
    }

    #[test]
    fn headings_are_apart_the_short_way_round() {
        for (difference, distance) in [(0.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (1.5 * PI, 0.5 * PI), (-1.5 * PI, 0.5 * PI)]
        {
            assert!((apart(difference) - distance).abs() < 1e-6, "{difference}");
        }
    }
}
