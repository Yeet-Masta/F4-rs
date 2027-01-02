//! Doors, containers, lamps and switches that are open or closed, and on the way between the two.
//!
//! A lamp that is "open" is off.

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType, Forms, Link,
    activator::{Activator, Furniture, Terminal},
    furnishing::{Container, Door},
    light::Light,
    sound::Sound,
};
use f4_save::{ObjectChanges, ReferenceChanges};
use f4_world::{ActorKey, Reference, ReferenceKey, References, events::Event};

use crate::activate::Uses;

/// Whether something is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opening {
    /// It is open.
    Open,
    /// It opens now.
    Opening,
    /// It is closed.
    Closed,
    /// It closes now.
    Closing,
}

/// What the model of something does at the moment that has an animation for opening and one for closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Movement {
    /// Neither.
    Still,
    /// It opens.
    Opening,
    /// It closes.
    Closing,
}

/// The action of something that is open.
const IS_OPEN: u8 = 1 << 2;
/// The action of something that is open at first.
const IS_OPEN_AT_FIRST: u8 = 1 << 3;

impl Opening {
    /// Whether things of a kind open and close.
    pub fn is_for(kind: Tag) -> bool {
        const KINDS: [Tag; 6] = [Activator::TAG, Container::TAG, Door::TAG, Light::TAG, Furniture::TAG, Terminal::TAG];
        KINDS.contains(&kind)
    }

    /// Whether something of a kind is open, from its [actions](Reference::actions) and what its model does.
    pub fn of(kind: Tag, actions: u8, movement: Option<Movement>) -> Option<Self> {
        Self::is_for(kind).then_some(match movement {
            Some(Movement::Opening) => Self::Opening,
            Some(Movement::Closing) => Self::Closing,
            Some(Movement::Still) | None if actions & IS_OPEN != 0 => Self::Open,
            Some(Movement::Still) | None => Self::Closed,
        })
    }
}

/// How something can be seen to open and close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    /// With two animations in its mesh.
    Animated(Movement),
    /// With a behavior graph, which can have animations for it. Only things of settlements use those.
    Graph {
        /// Whether it has the one that is needed now.
        can_move: bool,
    },
    /// Not at all.
    Plain,
}

/// What has to be known about something that opens or closes.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// The player.
    pub player: ActorKey,
    /// Whether the player sleeps or rests, and hears nothing.
    pub is_player_asleep: bool,
    /// How it is seen.
    pub model: Model,
    /// Whether its cell is one in which things move. Elsewhere, things open and close at once.
    pub is_cell_active: bool,
    /// Whether it is in a settlement that the player built.
    pub is_in_workshop: bool,
}

/// What follows when something opens or closes, in this order.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A sound comes from it.
    Sound(Link<Sound>),
    /// A lamp goes on or off, if it has a model.
    Light {
        /// Whether it is on then.
        is_on: bool,
    },
    /// What is behind a door can be seen from now on, if it has a model.
    OpenView,
    /// The same, but nothing can be seen any more.
    CloseView,
    /// The animation of its mesh plays, or is at its end already.
    Play {
        /// Whether it is the one for opening.
        opens: bool,
        /// Whether it does not take any time.
        at_once: bool,
    },
    /// It is closed again after some time.
    CloseLater,
    /// The player is taken through a door.
    Enter {
        /// Whether the screen gets dark before. Otherwise one notices nothing.
        fades: bool,
    },
    /// Fighters near a door, whom somebody flees from, hear that it opened.
    Alert,
    /// Others are told.
    Tell(Event),
}

/// Something that opens or closes.
pub struct Opener<'a> {
    /// What is known about it.
    pub scene: Scene<'a>,
    /// What is in the world.
    pub references: &'a mut References,
    /// Who opens what at the moment.
    pub uses: &'a mut Uses,
}

impl Opener<'_> {
    /// Opens something that is closed, and closes what is open.
    pub fn swing(&mut self, thing: ReferenceKey, by: Option<ReferenceKey>) -> Vec<Step> {
        let mut steps = Vec::new();
        let Some(reference) = self.references.get(thing) else { return steps };
        let kind = reference.base.and_then(|base| self.scene.forms.type_of(base.id));
        let movement = match self.scene.model {
            Model::Animated(movement) => Some(movement),
            Model::Graph { .. } | Model::Plain => None,
        };
        let opening = kind.and_then(|kind| Opening::of(kind, reference.actions, movement));
        let opens = matches!(opening, Some(Opening::Closed | Opening::Closing));
        match self.scene.model {
            Model::Animated(Movement::Opening | Movement::Closing) => {}
            Model::Animated(Movement::Still) => {
                let at_once = !self.scene.is_cell_active;
                self.note(thing, opens);
                self.begin(thing, opens, at_once, &mut steps);
                steps.push(Step::Play { opens, at_once });
                if at_once {
                    self.finish(thing, by, opens, &mut steps);
                } else {
                    self.remember(thing, by);
                }
            }
            Model::Graph { can_move: true } => {
                self.remember(thing, by);
                self.note(thing, opens);
                self.begin(thing, opens, false, &mut steps);
            }
            Model::Graph { can_move: false } | Model::Plain => {
                if self.scene.model != Model::Plain {
                    self.uses.openers.remove(thing);
                }
                self.note(thing, opens);
                if self.scene.is_in_workshop {
                    self.tell(thing, opens, &mut steps);
                }
                self.finish(thing, by, opens, &mut steps);
            }
        }
        steps
    }

    /// Opens or closes something, whatever it was before. Whoever opens it stays who it was.
    pub fn set(&mut self, thing: ReferenceKey, is_open: bool, at_once: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        let Some(base) = self.references.get(thing).and_then(|reference| reference.base) else { return steps };
        if !self.scene.forms.type_of(base.id).is_some_and(Opening::is_for) {
            return steps;
        }
        self.note(thing, is_open);
        if let Model::Animated(_) = self.scene.model {
            self.begin(thing, is_open, at_once, &mut steps);
            steps.push(Step::Play { opens: is_open, at_once });
        }
        if at_once && !matches!(self.scene.model, Model::Graph { .. }) {
            self.finish(thing, self.uses.openers.get(thing).copied(), is_open, &mut steps);
            self.uses.openers.remove(thing);
        }
        steps
    }

    /// Does what has to be done when the animation of something is over.
    pub fn end(&mut self, thing: ReferenceKey, is_open: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        self.note(thing, is_open);
        let opener = self.uses.openers.get(thing).copied();
        if let Some(opener) = opener {
            self.finish(thing, Some(opener), is_open, &mut steps);
            self.uses.openers.remove(thing);
        }
        let id = |key| self.references.get(key).map(Reference::id);
        if let Some(thing) = id(thing) {
            steps.push(Step::Tell(Event::OpenedOrClosed { thing, by: opener.and_then(id), is_open }));
        }
        steps
    }

    fn tell(&self, thing: ReferenceKey, is_open: bool, steps: &mut Vec<Step>) {
        let id = |key| self.references.get(key).map(Reference::id);
        if let Some(number) = id(thing) {
            let by = self.uses.openers.get(thing).copied().and_then(id);
            steps.push(Step::Tell(Event::OpenedOrClosed { thing: number, by, is_open }));
        }
    }

    fn remember(&mut self, thing: ReferenceKey, by: Option<ReferenceKey>) {
        if let Some(by) = by {
            self.uses.openers.insert(thing, by);
        }
    }

    /// Notes whether something is open. It only has to be saved if it was not so at first.
    fn note(&mut self, thing: ReferenceKey, is_open: bool) {
        if let Some(reference) = self.references.get_mut(thing) {
            set_open(reference, is_open);
        }
    }

    /// What can be heard and seen as something begins to move.
    fn begin(&self, thing: ReferenceKey, opens: bool, at_once: bool, steps: &mut Vec<Step>) {
        let forms = self.scene.forms;
        let Some(base) = self.references.get(thing).and_then(|reference| reference.base) else { return };
        if let Some(door) = forms.doors.get(base.id) {
            // Doors to other places are heard by those who go through.
            if self.references.extra.doors.contains_key(thing) {
                return;
            }
            let sound = if opens { door.data.open_sound } else { door.data.close_sound };
            steps.extend(sound.filter(|_| !at_once && !self.scene.is_player_asleep).map(Step::Sound));
            if opens && !is_see_through(door) {
                steps.push(Step::OpenView);
            }
        } else if let Some(container) = forms.containers.get(base.id) {
            let sound = if opens { container.data.open_sound } else { container.data.close_sound };
            steps.extend(sound.filter(|_| !at_once).map(Step::Sound));
        } else if forms.lights.get(base.id).is_some() {
            steps.push(Step::Light { is_on: !opens });
        }
    }

    /// What happens when something is open or closed.
    fn finish(&mut self, thing: ReferenceKey, by: Option<ReferenceKey>, is_open: bool, steps: &mut Vec<Step>) {
        let forms = self.scene.forms;
        let Some(base) = self.references.get(thing).and_then(|reference| reference.base) else { return };
        let is_player = by == Some(self.scene.player.into());
        if let Some(door) = forms.doors.get(base.id) {
            let exit = self.references.extra.doors.get(thing).cloned();
            if !is_open {
                if exit.is_none() && !is_see_through(door) {
                    steps.push(Step::CloseView);
                }
                return;
            }
            if let Some(exit) = exit.filter(|exit| exit.cell.is_none()) {
                // It closes behind whoever goes through.
                steps.extend(self.swing(thing, by));
                let is_noticed =
                    door.data.flags & OPENS_BY_ITSELF == 0 && exit.flags & f4_world::door::Door::IS_INSTANT == 0;
                steps.push(if is_player { Step::Enter { fades: is_noticed } } else { Step::Alert });
            }
            if !is_see_through(door) {
                steps.push(Step::OpenView);
            }
        } else if forms.containers.get(base.id).is_some() && is_open && !is_player && by == Some(thing) {
            // Somebody else than the player opened it, for whom it stands here itself.
            steps.push(Step::CloseLater);
        }
    }
}

/// The flag of a door that opens as soon as somebody comes near.
pub(crate) const OPENS_BY_ITSELF: u8 = 1 << 1;

/// Whether a door hides nothing when it is closed.
pub fn is_see_through(door: &Form<Door>) -> bool {
    const IS_SEE_THROUGH: u32 = 1 << 4;
    door.flags & IS_SEE_THROUGH != 0
}

/// Whether something is open when it gets into the world, and nothing has opened or closed it since.
pub fn is_open(reference: &Reference, forms: &Forms) -> bool {
    let can_open = reference.base.and_then(|base| forms.type_of(base.id)).is_some_and(Opening::is_for);
    can_open && is_open_at_first(reference) != has_changed(reference, ObjectChanges::OPEN)
}

/// Whether something is open as long as nobody has used it.
fn is_open_at_first(reference: &Reference) -> bool {
    (reference.actions & IS_OPEN_AT_FIRST != 0) != has_changed(reference, ObjectChanges::DEFAULT_OPEN)
}

fn has_changed(reference: &Reference, what: ObjectChanges) -> bool {
    reference.changes.contains(ReferenceChanges::from_bits_retain(what.bits()))
}

/// Notes in a reference whether it is open, and whether that has to be saved.
pub fn set_open(reference: &mut Reference, is_open: bool) {
    if is_open {
        reference.actions |= IS_OPEN;
    } else {
        reference.actions &= !IS_OPEN;
    }
    let change = ReferenceChanges::from_bits_retain(ObjectChanges::OPEN.bits());
    reference.changes.set(change, is_open != is_open_at_first(reference));
}
