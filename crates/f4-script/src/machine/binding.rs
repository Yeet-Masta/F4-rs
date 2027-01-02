//! The life of objects: how things get their scripts, what the properties of those begin with, `OnInit`, and how all of
//! it begins anew.
//!
//! An object is not ready at first. Its properties are set, and functions of it can have to run for that. Then `OnInit`
//! runs. Everything else that wants to call a function of it has to wait until that is over.

mod fill;
mod merge;
mod problem;

use f4_core::name::Name;

use self::merge::Start;
pub use self::{
    merge::{Given, add_scripts},
    problem::{BindProblem, Place, Refusal, Skip},
};
use super::{
    Machine,
    calls::{Arguments, Called},
    schedule::does_nothing,
    stack::Purpose,
};
use crate::{
    Handle, Surroundings, Time,
    class::ClassId,
    heap::{Object, ObjectId, Variable},
    report::Report,
};

/// Objects that wait for something before they can be used.
#[derive(Debug, Default)]
pub(super) struct Nursery {
    /// Whether properties are not set for now, as other objects are still missing.
    is_holding: bool,
    /// Aliases that could not get these scripts yet.
    aliases: Vec<(Handle, Vec<Start>)>,
    /// Objects without their properties, in the order in which they came.
    unfilled: Vec<(ObjectId, Start)>,
    /// Objects that begin anew as soon as nobody is in them, and with what.
    resets: Vec<(ObjectId, Option<Start>)>,
}

impl Nursery {
    /// The objects that are still needed here.
    pub fn objects(&self) -> impl Iterator<Item = ObjectId> {
        self.unfilled.iter().map(|&(object, _)| object).chain(self.resets())
    }

    /// Those that begin anew, in the order in which that is tried.
    pub fn resets(&self) -> impl Iterator<Item = ObjectId> {
        self.resets.iter().map(|&(object, _)| object)
    }
}

impl Machine {
    /// Gives a thing the scripts that its forms say, if it does not have them yet. Their properties are set, and then
    /// their `OnInit` runs in the next updates.
    ///
    /// A script that is there already, such as from a save, only gets its variables that never change.
    pub fn attach(&mut self, surroundings: &mut impl Surroundings, handle: Handle, given: Given<'_>) {
        let starts = given.merged();
        self.attach_all(surroundings, handle, starts);
    }

    /// Sets no properties until [`fill_properties`](Self::fill_properties). While a game begins or is loaded, they could
    /// name things that do not have their own scripts yet.
    pub fn hold_properties(&mut self) {
        self.nursery.is_holding = true;
    }

    /// Sets all properties that were held back, and goes on with that at once from now on.
    pub fn fill_properties(&mut self, surroundings: &mut impl Surroundings) {
        self.nursery.is_holding = false;
        for (alias, starts) in std::mem::take(&mut self.nursery.aliases) {
            self.attach_all(surroundings, alias, starts);
        }
        for (object, start) in std::mem::take(&mut self.nursery.unfilled) {
            self.fill(surroundings, object, &start);
        }
    }

    /// Lets all scripts of a thing begin anew: with the variables of the first day, the properties that its forms give,
    /// and `OnInit`. Each does so in an update in which nobody is in it, and nobody gets in before.
    ///
    /// Scripts whose variables never change stay as they are.
    pub fn reset(&mut self, handle: Handle, given: Given<'_>) {
        for id in self.objects_on(handle).to_vec() {
            let Some(object) = self.heap.objects.get_mut(id) else { continue };
            if !self.classes.class(object.class).is_const && !object.awaits_reset {
                object.awaits_reset = true;
                self.add_reset(id, given);
            }
        }
    }

    /// Notes down that an object is to begin anew, and with what.
    pub(super) fn add_reset(&mut self, id: ObjectId, given: Given<'_>) {
        let Some(object) = self.heap.objects.get(id) else { return };
        let start = take_start(&mut given.merged(), self.classes.class(object.class).name);
        self.nursery.resets.push((id, start));
    }

    /// Gives one thing all that belongs to another, such as an item that somebody drops: its scripts, and who listens to
    /// it. The scripts that were there before go away.
    ///
    /// `given` is what forms say about the new thing. Only scripts that still wait to begin anew get something of it.
    pub fn move_scripts(&mut self, from: Handle, to: Handle, given: Given<'_>) {
        if from == to {
            return;
        }
        self.unbind_all(to);
        let mut starts = given.merged();
        for object in self.attached.remove(&from).unwrap_or_default() {
            if let Some(found) = self.heap.objects.get_mut(object) {
                found.handle = Some(to);
                if let Some((_, start)) = self.nursery.resets.iter_mut().find(|(other, _)| *other == object) {
                    *start = take_start(&mut starts, self.classes.class(found.class).name);
                }
            }
            self.attached.entry(to).or_default().push(object);
        }
        self.listeners.move_source(from, to);
        if let Some(profiler) = &mut self.profiler {
            profiler.follow(from, to);
        }
    }

    fn attach_all(&mut self, surroundings: &mut impl Surroundings, handle: Handle, starts: Vec<Start>) {
        let mut missing = Vec::new();
        for start in starts {
            let class = self.find_class(surroundings, start.class);
            if let Some(object) = class.and_then(|class| self.own_script(handle, class)) {
                if !self.nursery.unfilled.iter().any(|&(other, _)| other == object) {
                    self.refresh(surroundings, object, &start);
                }
            } else if let Some(class) = class.filter(|&class| self.can_be_on(surroundings, class, handle)) {
                let object = self.make(class);
                if let Some(object) = self.heap.objects.get_mut(object) {
                    object.is_from_plugin = true;
                }
                self.bind(object, handle);
                if self.nursery.is_holding {
                    self.nursery.unfilled.push((object, start));
                } else {
                    self.fill(surroundings, object, &start);
                }
            } else if self.nursery.is_holding && surroundings.is_kind(handle, Name::new("Alias")) == Some(true) {
                missing.push(start);
            } else if expects_scripts(surroundings, handle) {
                self.log.push(Report::Bind(BindProblem::WrongKind { class: start.class, target: handle }));
            }
        }
        if !missing.is_empty() {
            self.nursery.aliases.push((handle, missing));
        }
    }

    /// The script on a thing that has exactly this class.
    pub(super) fn own_script(&self, handle: Handle, class: ClassId) -> Option<ObjectId> {
        let has_class = |&id: &ObjectId| self.heap.objects.get(id).is_some_and(|object| object.class == class);
        self.objects_on(handle).iter().copied().find(has_class)
    }

    /// Whether scripts of a class can be on a thing. The first class of the game that it extends decides.
    fn can_be_on(&self, surroundings: &impl Surroundings, class: ClassId, handle: Handle) -> bool {
        let mut family = self.classes.family(class);
        family.find_map(|(_, class)| surroundings.is_kind(handle, class.name)).unwrap_or(false)
    }

    /// Makes an object that is not ready yet.
    pub(super) fn make(&mut self, class: ClassId) -> ObjectId {
        self.heap.objects.insert(Object {
            class,
            handle: None,
            state: self.classes.start_state(class),
            variables: self.first_variables(class),
            is_valid: self.classes.family(class).all(|(id, _)| self.classes.is_linked(id)),
            inside: None,
            is_dropped: false,
            unset_properties: 0,
            is_ready: false,
            awaits_reset: false,
            is_from_plugin: false,
        })
    }

    fn first_variables(&self, class: ClassId) -> Vec<Variable> {
        let fields = self.classes.variables(class);
        fields.iter().map(|field| Variable::start(field.kind, field.start.as_ref())).collect()
    }

    /// Runs `OnInit` of an object whose properties are set. Without one, it is ready at once.
    pub(super) fn begin_init(&mut self, id: ObjectId) {
        let name = Name::new("OnInit");
        let Some(object) = self.heap.objects.get_mut(id) else { return };
        match self.classes.method(object.class, object.state, name) {
            Some((_, function)) if !does_nothing(function) => {
                self.start(Called::Method { object: Some(id), name }, Arguments::Inside(Vec::new()), Purpose::Init);
            }
            _ => object.is_ready = true,
        }
    }

    /// Goes on with the life of an object after a function of it that was a part of its beginning.
    pub(super) fn end_step(&mut self, id: ObjectId, purpose: Purpose) {
        let Some(object) = self.heap.objects.get_mut(id) else { return };
        match purpose {
            Purpose::Ordinary => {}
            Purpose::Property if object.unset_properties > 0 => {
                object.unset_properties -= 1;
                if object.unset_properties == 0 {
                    self.begin_init(id);
                }
            }
            Purpose::Property => {}
            Purpose::Init => object.is_ready = true,
        }
    }

    /// Lets those objects begin anew that nobody is in.
    pub(super) fn do_resets(&mut self, surroundings: &mut impl Surroundings, time: &mut Time<'_>) {
        /// The part of the time for this.
        const SHARE: f32 = 0.05;

        let span = time.begin(SHARE);
        let mut index = 0;
        while let Some(&(id, _)) = self.nursery.resets.get(index) {
            if !time.is_left(span) {
                break;
            }
            if self.heap.objects.get(id).is_some_and(|object| object.inside.is_some()) {
                index += 1;
                continue;
            }
            // The last one takes its place, as in the original.
            let (_, start) = self.nursery.resets.swap_remove(index);
            self.begin_anew(surroundings, id, start.as_ref());
        }
    }

    fn begin_anew(&mut self, surroundings: &mut impl Surroundings, id: ObjectId, start: Option<&Start>) {
        let Some(class) = self.heap.objects.get(id).map(|object| object.class) else { return };
        let (variables, state) = (self.first_variables(class), self.classes.start_state(class));
        let Some(object) = self.heap.objects.get_mut(id) else { return };
        (object.variables, object.state) = (variables, state);
        (object.unset_properties, object.is_ready, object.awaits_reset) = (0, false, false);
        // What is on nothing has no form that says what its properties are.
        match start.filter(|_| object.handle.is_some()) {
            Some(start) => self.fill(surroundings, id, start),
            None => self.begin_init(id),
        }
    }
}

/// What the script of a class begins with. No two scripts on a thing have the same class.
fn take_start(starts: &mut Vec<Start>, class: Name) -> Option<Start> {
    let index = starts.iter().position(|start| start.class == class)?;
    Some(starts.swap_remove(index))
}

/// Whether the log says that a script cannot be on a thing. On all others, such as the form of an item that only its
/// references have a script for, that is usual.
fn expects_scripts(surroundings: &impl Surroundings, handle: Handle) -> bool {
    const KINDS: [&str; 8] =
        ["Quest", "TopicInfo", "Scene", "Package", "Alias", "ObjectReference", "ActiveMagicEffect", "Perk"];
    KINDS.iter().any(|kind| surroundings.is_kind(handle, Name::new(kind)) == Some(true))
}
