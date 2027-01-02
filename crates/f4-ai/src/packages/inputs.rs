//! The numbered inputs of a package, which its steps work with: how long to wait, where to sit, whom to follow.
//!
//! A package always brings all of its inputs. What it is based on only gives it the steps, which ask for inputs by
//! number. An input can still depend on the person or on a quest, if it says "what I am linked to" or names an alias:
//! a [`Finder`] finds out what that means now.
//!
//! Each person gets [`Inputs`] of their own when they begin a package, because some change while they do it. Those go
//! into saves.

pub mod made;
pub mod older;
mod saves;

use f4_forms::{
    FormId, Link,
    package::{
        InputValue, Package, PackagePlace, PackageTarget, PlaceChoice, ProcedureName, Step, TargetChoice, TopicChoice,
    },
};
use f4_world::ReferenceKey;

pub use self::saves::is_current;
use super::{
    places::{Area, Around, Finder, Fixed, Surroundings, Trigger},
    targets::found::{Access, Found, FoundObjects},
    tree::find_procedure,
};

/// The value of an input for one person.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Whether something is so.
    Bool(bool),
    /// A whole number.
    Int(i32),
    /// A number.
    Float(f32),
    /// Some place, which can be another one each time that somebody asks.
    Place(PackagePlace),
    /// A place that was found already, as [`kept`] gives it. Only packages that the game makes have one.
    Area(Area),
    /// Somebody or something in the world.
    Reference(PackageTarget),
    /// What to look for. Procedures look for it themselves, and put what they find into [`Objects`](Self::Objects).
    Target(PackageTarget),
    /// What people say.
    Topic(TopicChoice),
    /// What the person found so far.
    Objects(FoundObjects),
}

/// The inputs of one person's package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inputs {
    /// Each with its number, in the order of the record.
    values: Vec<(u8, Value)>,
    /// The number that the next one gets that is added without one.
    next: u8,
}

/// What a package is about that interrupts others.
///
/// Its places and targets only say which of these they mean. Who or what that is, is known when the package begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// Somebody dangerous whom the person watches.
    Threat,
    /// Somebody dead whom the person found.
    Dead,
    /// What the person guards.
    Guarded,
    /// Somebody who came too near to that.
    Trespasser,
    /// Whom the person fights.
    Opponent,
    /// Where the player sent the person.
    Destination,
    /// What the player told the person to use.
    Commanded,
    /// The workstation that the person leaves.
    Workstation,
}

impl Subject {
    /// Its number in [`PlaceChoice::Interrupt`] and [`TargetChoice::Interrupt`].
    pub const fn number(self) -> u32 {
        self as u32
    }
}

impl From<&InputValue> for Value {
    fn from(value: &InputValue) -> Self {
        match *value {
            InputValue::Bool(value) => Self::Bool(value),
            InputValue::Int(value) => Self::Int(value),
            InputValue::Float(value) => Self::Float(value),
            InputValue::Place(place) => Self::Place(given(&place)),
            InputValue::Reference(target) => Self::Reference(target),
            InputValue::Target(target) => Self::Target(target),
            InputValue::Topic(topic) => Self::Topic(topic),
            InputValue::Objects(radius) => Self::Objects(FoundObjects::new(radius)),
        }
    }
}

impl From<&Package> for Inputs {
    /// What somebody gets who begins a package.
    fn from(package: &Package) -> Self {
        let values = package.inputs.iter().map(|input| (input.number, Value::from(&input.value))).collect();
        Self { values, next: package.next_input }
    }
}

impl Inputs {
    /// All of them with their numbers, in the order of the record.
    pub fn iter(&self) -> impl Iterator<Item = (u8, &Value)> {
        self.values.iter().map(|(number, value)| (*number, value))
    }

    /// The input with a number. If there are several, it is the first one.
    pub fn get(&self, number: u8) -> Option<&Value> {
        self.iter().find_map(|(other, value)| (other == number).then_some(value))
    }

    fn get_mut(&mut self, number: u8) -> Option<&mut Value> {
        self.values.iter_mut().find_map(|(other, value)| (*other == number).then_some(value))
    }

    /// Replaces the input with a number, or adds it at the end.
    pub fn set(&mut self, number: u8, value: Value) {
        match self.get_mut(number) {
            Some(old) => *old = value,
            None => self.values.push((number, value)),
        }
    }

    /// Adds an input, and says which number it has. There can be 255, after which there is no number left.
    pub fn add(&mut self, value: Value) -> Option<u8> {
        /// Stands for no input in steps.
        const NONE: u8 = u8::MAX;

        for _ in 0..NONE {
            let number = self.next;
            self.next = number.checked_add(1).filter(|&next| next != NONE).unwrap_or(0);
            if self.get(number).is_none() {
                return (number != NONE).then(|| {
                    self.values.push((number, value));
                    number
                });
            }
        }
        None
    }

    /// The value of a switch, by the number of the input. For an input of another type there is none, as for all types.
    pub fn bool(&self, number: u8) -> Option<bool> {
        if let Value::Bool(value) = *self.get(number)? { Some(value) } else { None }
    }

    /// The value of a whole number, by the number of the input.
    pub fn int(&self, number: u8) -> Option<i32> {
        if let Value::Int(value) = *self.get(number)? { Some(value) } else { None }
    }

    /// The value of a fraction, by the number of the input.
    pub fn float(&self, number: u8) -> Option<f32> {
        if let Value::Float(value) = *self.get(number)? { Some(value) } else { None }
    }

    /// What people say, by the number of the input.
    pub fn topic(&self, number: u8) -> Option<TopicChoice> {
        if let Value::Topic(topic) = *self.get(number)? { Some(topic) } else { None }
    }

    /// What to look for, by the number of the input.
    pub fn wanted(&self, number: u8) -> Option<PackageTarget> {
        if let Value::Target(target) = *self.get(number)? { Some(target) } else { None }
    }

    /// What the person found, to add to it or to go on with the next object.
    pub fn objects_mut(&mut self, number: u8) -> Option<&mut FoundObjects> {
        if let Value::Objects(objects) = self.get_mut(number)? { Some(objects) } else { None }
    }

    /// Whether one of the places is where the package began. Then somebody has to note that when it begins.
    pub fn uses_start(&self) -> bool {
        self.iter().any(|(_, value)| matches!(value, Value::Place(PackagePlace { at: PlaceChoice::Here, .. })))
    }

    /// Lets everything that means the subject mean a reference from now on.
    ///
    /// Without a reference, targets mean nobody, but places stay as they are, as in the original.
    pub fn name_subject(&mut self, subject: Subject, reference: Option<FormId>) {
        let reference = reference.map(Link::new);
        for (_, value) in &mut self.values {
            match value {
                Value::Place(place) if place.at == PlaceChoice::Interrupt(subject.number()) && reference.is_some() => {
                    (place.at, place.place_in_collection) = (PlaceChoice::Reference(reference), 0);
                }
                Value::Reference(target) if target.who == TargetChoice::Interrupt(subject.number()) => {
                    target.who = TargetChoice::Reference(reference);
                }
                // What to look for stays as it is, as in the original.
                _ => {}
            }
        }
    }

    /// Whether an input is there and stands for something now. Steps whose inputs do not cannot begin.
    ///
    /// Only references, topics and lists of objects can stand for nothing. Whether a place exists is not looked at.
    pub fn stands_for_something(&self, number: u8, finder: &Finder<'_, impl Surroundings>) -> bool {
        self.get(number).is_some_and(|value| match value {
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(_)
            | Value::Place(_)
            | Value::Area(_)
            | Value::Target(_)
            | Value::Topic(TopicChoice::Occasion(_)) => true,
            Value::Topic(TopicChoice::Topic(topic)) => topic.is_some(),
            Value::Reference(target) => {
                finder.target(target).is_some_and(|reference| finder.world.id(reference).is_some())
            }
            Value::Objects(objects) => objects.is_valid(finder.world),
        })
    }

    /// What an input is about now: a reference, or the best one of several objects.
    pub fn target(&self, number: u8, finder: &Finder<'_, impl Surroundings>) -> Option<Found> {
        match self.get(number)? {
            Value::Reference(target) => finder.target(target).map(only),
            Value::Objects(objects) => objects.objects().first().copied(),
            _ => None,
        }
    }

    /// Whether a reference is what an input is about. Any one of several objects counts.
    pub fn is_target(&self, number: u8, reference: ReferenceKey, finder: &Finder<'_, impl Surroundings>) -> bool {
        match self.get(number) {
            Some(Value::Reference(target)) => finder.target(target) == Some(reference),
            Some(Value::Objects(objects)) => objects.contains(reference),
            _ => false,
        }
    }

    /// The area where somebody has to go for an input.
    ///
    /// For a target that is nobody, it is around the person. Places that are about another input ask for that here, and
    /// not as `finder` says.
    pub fn area<W: Surroundings>(&self, number: u8, finder: &Finder<'_, W>) -> Option<Area> {
        match self.get(number)? {
            Value::Place(place) => self.with_targets(finder, |finder| finder.area(place)),
            Value::Area(area) => Some(*area),
            Value::Reference(target) => {
                let mut objects = FoundObjects::default();
                // The key that no reference has stands for one that is gone.
                objects.add(only(finder.target(target).unwrap_or_default()), finder.nearness);
                finder.area_of_found(&objects)
            }
            Value::Objects(objects) => finder.area_of_found(objects),
            _ => None,
        }
    }

    /// Whether a reference is where somebody has to go for an input.
    pub fn is_at<W: Surroundings>(&self, number: u8, reference: ReferenceKey, finder: &Finder<'_, W>) -> bool {
        match self.get(number) {
            Some(Value::Place(place)) => self.with_targets(finder, |finder| finder.is_at(place, reference)),
            Some(Value::Area(area)) => area.contains(reference, finder.world),
            Some(Value::Reference(target)) => finder
                .target(target)
                .filter(|&target| finder.world.presence(target).is_some())
                .is_some_and(|target| finder.is_at_object(&only(target), reference)),
            Some(Value::Objects(objects)) => finder.is_at_found(objects, reference),
            _ => false,
        }
    }

    /// Asks a finder for whom other inputs of this package stand for what these say.
    fn with_targets<W: Surroundings, R>(&self, finder: &Finder<'_, W>, ask: impl FnOnce(&Finder<'_, W>) -> R) -> R {
        let inputs = |number| self.target(number, finder).map(|found| found.reference);
        ask(&Finder {
            person: finder.person,
            quest: finder.quest,
            inputs: &inputs,
            world: finder.world,
            nearness: finder.nearness,
        })
    }
}

/// Whether people look at the conditions of these steps again each time that they think about what to do, and not only
/// now and then. That is so if somebody is forced to greet.
pub fn always_rechecks(step: &Step) -> bool {
    find_procedure(step, &mut |procedure| procedure.name == Some(ProcedureName::ForceGreet)).is_some()
}

/// The area that somebody keeps as an input of their package, for one that was found.
///
/// The original works it out again when it copies it. That loses the direction in which somebody would have to look, and
/// that the area was too small at first.
pub fn kept(area: &Area, finder: &Finder<'_, impl Surroundings>) -> Area {
    match *area {
        Area::Around(around) => finder.world.presence(around.reference).map_or(*area, |middle| {
            let again = Around::new(around.reference, middle.kind, around.radius, finder.nearness);
            Area::Around(again.with_height(around.height, finder.nearness))
        }),
        Area::Fixed(fixed) => Area::Fixed(Fixed::new(fixed.position, fixed.space, None, fixed.radius, finder.nearness)),
        Area::Cell { .. } => *area,
        Area::Trigger(_) => match area.reference() {
            Some(reference) => Area::Trigger(Trigger::new(reference, finder.world)),
            None => *area,
        },
    }
}

/// The place that people get for one of a package.
///
/// One that is nowhere becomes where the editor put the person, as in the original.
fn given(place: &PackagePlace) -> PackagePlace {
    if place.at == PlaceChoice::Nowhere { PackagePlace::default() } else { what_counts(place) }
}

/// A place without the numbers that mean nothing for its kind.
fn what_counts(place: &PackagePlace) -> PackagePlace {
    let radius = match place.at {
        PlaceChoice::Cell(_) | PlaceChoice::StartCell | PlaceChoice::Nowhere => 0,
        _ => place.radius,
    };
    let place_in_collection = if let PlaceChoice::Aliases(_) = place.at { place.place_in_collection } else { 0 };
    PackagePlace { radius, place_in_collection, ..*place }
}

/// A single reference, as if the person had found it.
fn only(reference: ReferenceKey) -> Found {
    Found { reference, item: None, count: 1, access: Access::Free, distance: 0.0, radius: 0.0 }
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        FormId, Link,
        package::{Input, InputValue, Package, PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
    };

    use super::{Inputs, Subject, Value};

    fn of(inputs: Vec<Input>) -> Inputs {
        let mut package = Package::default();
        (package.inputs, package.next_input) = (inputs, 4);
        Inputs::from(&package)
    }

    #[test]
    fn inputs_are_found_by_number() {
        let input = |number, value| Input { number, value };
        let inputs = of(vec![
            input(3, InputValue::Int(-4)),
            input(0, InputValue::Float(2.5)),
            input(3, InputValue::Int(9)),
            input(7, InputValue::Bool(true)),
        ]);
        assert_eq!((inputs.int(3), inputs.float(0), inputs.bool(7)), (Some(-4), Some(2.5), Some(true)));
        // Another type, and none at all.
        assert_eq!((inputs.int(0), inputs.int(1)), (None, None));
        assert_eq!((inputs.topic(7), inputs.wanted(7)), (None, None));
    }

    #[test]
    fn new_inputs_get_free_numbers() {
        let mut inputs = of(vec![Input { number: 5, value: InputValue::Bool(false) }]);
        assert_eq!([(); 2].map(|()| inputs.add(Value::Int(1))), [Some(4), Some(6)]);
        while inputs.add(Value::Int(2)).is_some() {}
        assert_eq!(inputs.iter().count(), 255);
        assert_eq!(inputs.get(u8::MAX), None);
    }

    #[test]
    fn a_subject_gets_a_name() {
        let place = |at| PackagePlace { at, radius: 50, place_in_collection: 0 };
        let target = |who| PackageTarget { who, value: 7 };
        let mut inputs = Inputs::default();
        inputs.set(0, Value::Place(place(PlaceChoice::Interrupt(3))));
        inputs.set(1, Value::Place(place(PlaceChoice::Interrupt(2))));
        inputs.set(2, Value::Reference(target(TargetChoice::Interrupt(3))));
        inputs.name_subject(Subject::Trespasser, Some(FormId(0x800)));
        let link = Some(Link::new(FormId(0x800)));
        assert_eq!(inputs.get(0), Some(&Value::Place(place(PlaceChoice::Reference(link)))));
        assert_eq!(inputs.get(1), Some(&Value::Place(place(PlaceChoice::Interrupt(2)))));
        assert_eq!(inputs.get(2), Some(&Value::Reference(target(TargetChoice::Reference(link)))));
    }
}
