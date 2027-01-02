//! To play one idle out of a list.

use f4_core::maths;
use f4_formats::Result;
use f4_forms::{Any, FormId, Link, idle::Idle, keyword::Action};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{User, apart, attention::Facing};
use crate::packages::{
    places::{Surroundings, saves::save_link},
    tree::Outcome,
};

/// Somebody who can play idles.
pub trait Player: User {
    /// Whether they are paralyzed.
    fn is_paralyzed(&self) -> bool;
    /// What a script or a scene wants them to look at, if their body follows their head.
    fn turns_to(&self) -> Option<Vec3>;
    /// Where their head is, and its heading. Nothing if they have no model.
    fn head(&self) -> Option<(Vec3, f32)>;
    /// Whether they play an idle now.
    fn is_playing(&self) -> bool;
    /// Does an action. Returns the idle that was chosen for it, if it is known.
    ///
    /// # Errors
    ///
    /// If they cannot do it now.
    fn act(&mut self, action: Link<Action>) -> Result<Option<Link<Idle>>, CannotAct>;
    /// Ends the idle that they play now.
    fn stop_idle(&mut self);
}

/// Somebody cannot do an action now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CannotAct;

/// What is remembered of somebody who plays idles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Performance {
    /// Who it is, once they have begun.
    pub person: Option<ReferenceKey>,
    /// What they play.
    pub idle: Option<Link<Idle>>,
    /// How many have ended.
    pub count: u32,
}

impl Performance {
    /// Goes on for a frame. `actions` are the items of the list, and nothing for those that are no actions.
    ///
    /// It succeeds once an idle has [ended](Self::end_idle).
    pub fn go_on(&mut self, actions: &[Option<Link<Action>>], settings: &Facing, person: &mut impl Player) -> Outcome {
        self.person = Some(person.me());
        if !person.closeness().is_some_and(|closeness| closeness.is_near()) {
            return Outcome::Continues;
        }
        if self.count > 0 {
            return Outcome::Succeeded;
        }
        if person.is_paralyzed() {
            return Outcome::Failed;
        }
        if is_turning(settings, person) || self.idle.is_some() {
            return Outcome::Continues;
        }
        if person.is_playing() {
            person.stop_idle();
            return Outcome::Continues;
        }
        let mut order: Vec<_> = actions.iter().collect();
        for last in (1..order.len()).rev() {
            order.swap(last, person.random().below(last as u32 + 1) as usize);
        }
        for &action in order.into_iter().flatten() {
            if let Ok(idle) = person.act(action) {
                self.idle = idle;
                break;
            }
            person.stop_idle();
        }
        Outcome::Continues
    }

    /// Notes that it is time for another idle for somebody, as the one that they played has ended.
    pub fn end_idle(&mut self, who: ReferenceKey) {
        if self.person == Some(who) {
            self.count += 1;
            self.idle = None;
        }
    }

    /// Ends what they play, as they do something else now.
    pub fn stop(self, person: &mut impl Player) {
        if person.closeness().is_some() {
            person.stop_idle();
        }
    }

    /// Writes what is remembered. The original takes the count for the number of a form.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.form(self.person.and_then(|person| world.id(person)).unwrap_or_default());
        save_link(self.idle.map(|idle| Link::<Any>::new(idle.id)), writer);
        writer.form(FormId(self.count));
    }

    /// Reads what is remembered.
    ///
    /// # Errors
    ///
    /// If the data ends too early or names a form that the save does not know.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { person: world.reference(reader.form()?), idle: reader.form()?.link(), count: reader.form()?.0 })
    }
}

/// Whether somebody still turns to what they have to look at, so that an idle has to wait.
///
/// The original compares degrees with radians here. So they wait until they look there nearly exactly.
fn is_turning(settings: &Facing, person: &impl Player) -> bool {
    let (Some(target), Some((head, heading))) = (person.turns_to(), person.head()) else { return false };
    let wanted = maths::raw_heading(target - head).unwrap_or(f32::MAX);
    apart(wanted - heading).abs().to_degrees() > settings.tolerance.to_radians()
}
