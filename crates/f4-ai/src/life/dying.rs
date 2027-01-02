//! From the fall to the dead body, and what becomes of it.

use f4_core::settings::settings;
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{ActorLife, Deed, LifeState, News, Others, Push, Saved};

/// How many hours of the day passed from `since` to `now`, when it may have become another day.
///
/// Over midnight the original subtracts the wrong way around, and with a day of 23 hours: from 23 to 1 o'clock it
/// counts 45 hours. So a [death that is ended](ActorLife::end_dying) then never goes on for a moment.
pub fn hours_between(since: f32, now: f32) -> f32 {
    const DAY: f32 = 23.0;
    if now >= since { now - since } else { since + DAY - now }
}

impl<O: Others> ActorLife<'_, O> {
    /// Lets time pass for somebody who is dying, and lets them be dead once it is over. Only for those at whom the
    /// game looks most closely.
    pub fn wait_to_die(&mut self, seconds: f32) {
        if self.life.state != LifeState::Dying {
            return;
        }
        let mut left = 0.0;
        if let Some(close) = &mut self.life.close {
            if self.who.has_model {
                close.dying_seconds -= seconds;
            }
            left = close.dying_seconds;
        }
        let waits = left > 0.0 && left != f32::MAX;
        if !waits {
            self.finish_death();
        }
    }

    /// Makes somebody who is dying dead. All that follows from a death happens only once.
    ///
    /// Those whom nobody can kill are left as they are.
    pub fn finish_death(&mut self) {
        if self.rules.mortality.spares_essential && self.life.protection.is_essential {
            return;
        }
        if self.life.is_settled {
            self.set_state(LifeState::Dead);
            return;
        }
        self.life.is_settled = true;
        self.let_body_fall();
        let killer = self.life.killer;
        if self.life.is_murder {
            if let Some(murderer) = killer {
                self.act(Deed::CallMurder { murderer });
            }
            if killer == Some(self.who.player) {
                self.act(Deed::MarkFactions);
            }
        }
        self.tell(News::Dead { killer });
        self.set_state(LifeState::Dead);
        if self.who.is_fighting {
            self.act(Deed::StopFighting);
        }
        if self.who.thinks() {
            if let Some(close) = &mut self.life.close {
                close.dead_seconds = 0.0;
            }
            if !self.who.stays_in_furniture {
                self.act(Deed::CountAsStanding);
            }
            self.act(Deed::EndInterruption);
            self.act(Deed::DropPackages);
            self.act(Deed::ForgetGreetings);
        }
        self.act(Deed::LeavePlayer);
    }

    /// Lets physics move the body of somebody dying, and pushes it forward.
    fn let_body_fall(&mut self) {
        let who = self.who;
        let stays = who.is_immobile || who.is_using_furniture && who.stays_in_furniture;
        if !who.thinks() || self.life.state != LifeState::Dying || stays || !who.has_model {
            return;
        }
        if !who.has_ragdoll {
            self.act(Deed::NoteMotion);
        }
        self.act(Deed::MoveByPhysics);
        self.act(Deed::Push(Push::Forward { speed: self.rules.mortality.push }));
        self.act(Deed::Save(Saved::Body));
    }

    /// Ends the death of somebody at once, because the game looks at them less closely now: the body is taken out of
    /// physics, and keeps its place.
    ///
    /// It goes on for a body that still moves, if the game looked at it a moment ago: `hours` of the calendar are
    /// fewer than 1.8 seconds of play. `time_scale` is how much faster the calendar goes than play.
    pub fn end_dying(&mut self, is_moving: bool, hours: f32, time_scale: f32) {
        /// As part of an hour.
        const MOMENT: f32 = 0.0005;
        if self.life.close.is_none() || is_moving && time_scale * MOMENT > hours {
            return;
        }
        self.finish_death();
        self.act(Deed::RemoveFromPhysics);
        self.act(Deed::MarkBodyPlaced);
        self.act(Deed::KeepRagdoll);
    }

    /// Lets time pass for a dead body at which the game looks most closely.
    pub fn age_body(&mut self, seconds: f32) {
        if let Some(close) = &mut self.life.close {
            close.dead_seconds += seconds;
        }
    }
}

settings! {
    /// How many dead bodies may lie around.
    pub struct BodyLimits {
        /// Seconds from one look at all bodies to the next.
        pause: f32 = Game("fRemoveExcessDeadTime", 10.0),
        /// The number of bodies from which on one is removed.
        bodies: i32 = Game("iRemoveExcessDeadCount", 15),
        /// Nothing is removed if fewer people than this are near, dead ones included.
        people: i32 = Game("iRemoveExcessDeadTotalActorCount", 20),
        /// [`pause`](Self::pause) when much goes on.
        busy_pause: f32 = Game("fRemoveExcessComplexDeadTime", 2.5),
        /// [`bodies`](Self::bodies) when much goes on.
        busy_bodies: i32 = Game("iRemoveExcessDeadComplexCount", 3),
        /// [`people`](Self::people) when much goes on.
        busy_people: i32 = Game("iRemoveExcessDeadComplexTotalActorCount", 20),
    }
}

/// Somebody near the player, as [`BodyRemover`] sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Who it is.
    pub actor: ActorKey,
    /// How long they have been dead, if this is a body that may be removed. See [`BodyTraits::may_be_removed`].
    pub dead_seconds: Option<f32>,
}

/// What decides whether a dead body may be removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyTraits {
    /// How much they live.
    pub state: LifeState,
    /// How closely the game looks at them.
    pub attention: Option<Attention>,
    /// Whether they appear or vanish already.
    pub is_fading: bool,
    /// Whether a quest needs them, or something that they carry.
    pub is_for_quest: bool,
    /// Whether there is only one of their kind.
    pub is_unique: bool,
    /// Whether a place in a quest stands for them.
    pub has_alias: bool,
    /// Whether the plugin placed them as a dead body.
    pub is_placed_dead: bool,
    /// Whether they are robots with a terminal.
    pub has_terminal: bool,
    /// Whether other things are only there while they are.
    pub enables_others: bool,
}

impl BodyTraits {
    /// Whether nobody would miss this body.
    pub fn may_be_removed(self) -> bool {
        let is_wanted = self.is_for_quest
            || self.is_unique
            || self.has_alias
            || self.is_placed_dead
            || self.has_terminal
            || self.enables_others;
        self.state == LifeState::Dead && self.attention == Some(Attention::High) && !self.is_fading && !is_wanted
    }
}

/// Removes dead bodies when there are too many.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyRemover {
    /// Seconds until it looks again.
    seconds: f32,
}

impl BodyRemover {
    /// Lets time pass. Returns who has to [vanish](super::Visibility::vanish_and_disable) now. `people` are all at
    /// whom the game looks most closely, and who are not disabled because they faded out.
    ///
    /// Usually that is the one who has been dead longest. When much goes on and there are many people, so many go
    /// that fewer are left than the limit: those who came near first.
    #[must_use]
    pub fn update(&mut self, seconds: f32, is_busy: bool, people: &[Body], limits: &BodyLimits) -> Vec<ActorKey> {
        /// Fewer people than these are never many.
        const MANY: usize = 25;

        self.seconds -= seconds;
        if self.seconds > 0.0 {
            return Vec::new();
        }
        let is_busy = is_busy && people.len() >= MANY;
        let (pause, most_bodies, least_people) = if is_busy {
            (limits.busy_pause, limits.busy_bodies, limits.busy_people)
        } else {
            (limits.pause, limits.bodies, limits.people)
        };
        self.seconds = pause;
        // A limit below 0 counts as a very large one.
        let [most_bodies, least_people] =
            [most_bodies, least_people].map(|limit| usize::try_from(limit).unwrap_or(usize::MAX));
        let bodies: Vec<(ActorKey, f32)> = people
            .iter()
            .filter_map(|body| Some((body.actor, body.dead_seconds.filter(|seconds| *seconds > 0.0)?)))
            .collect();
        if bodies.len() < most_bodies || people.len() < least_people {
            return Vec::new();
        }
        if is_busy {
            let excess = bodies.len() - most_bodies + 1;
            return bodies.iter().take(excess).map(|(actor, _)| *actor).collect();
        }
        // The first one of several who died together.
        let oldest = bodies.iter().copied().reduce(|oldest, body| if body.1 > oldest.1 { body } else { oldest });
        oldest.map(|(actor, _)| actor).into_iter().collect()
    }
}

/// Everybody near who lives, the last one who came first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Living {
    actors: Vec<ActorKey>,
}

impl Living {
    /// Makes the list from everybody at whom the game looks most closely, in the order in which they came.
    pub fn new(people: impl IntoIterator<Item = (ActorKey, LifeState)>) -> Self {
        let living = people.into_iter().filter(|(_, state)| !state.is_dead());
        let mut actors: Vec<_> = living.map(|(actor, _)| actor).collect();
        actors.reverse();
        Self { actors }
    }

    /// All of them.
    pub fn actors(&self) -> &[ActorKey] {
        &self.actors
    }

    /// Adds somebody who came near or to life, if they are not there yet.
    pub fn add(&mut self, actor: ActorKey) {
        if !self.actors.contains(&actor) {
            self.actors.insert(0, actor);
        }
    }

    /// Takes somebody out.
    pub fn remove(&mut self, actor: ActorKey) {
        if let Some(place) = self.actors.iter().position(|living| *living == actor) {
            self.actors.remove(place);
        }
    }
}
