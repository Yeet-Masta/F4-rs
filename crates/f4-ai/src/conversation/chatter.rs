//! Greetings in passing, and what people say to nobody in particular.

use f4_world::ReferenceKey;

use super::{Deed, Near, People, Person, Rest, Stage, Talks, occasions};
use crate::{
    detection::Priority,
    life::LifeState,
    packages::rules::{flags::Behavior, kind::Kind},
};

/// Whose turn it is to find a greeting. In each frame, one person has it.
///
/// The original uses this only to keep track: whoever has no turn looks for a greeting all the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tickets {
    /// Whether somebody has had their turn in this frame.
    is_taken: bool,
    /// Whether somebody was refused in this frame.
    has_refused: bool,
    /// Whether those can have a turn who have not waited for it, as nobody was refused in the last frame.
    is_open: bool,
}

impl Tickets {
    /// Begins a frame.
    pub fn renew(&mut self) {
        *self = Self { is_taken: false, has_refused: false, is_open: !self.has_refused };
    }

    /// Gives a turn to somebody, if nobody has had it. Who was refused once comes before the others.
    pub fn take(&mut self, near: &mut Near) -> bool {
        if !near.has_ticket && !self.is_open {
            return false;
        }
        near.has_ticket = self.is_taken;
        self.has_refused |= self.is_taken;
        !std::mem::replace(&mut self.is_taken, true)
    }
}

impl Person {
    /// How long they wait between lines to nobody in particular. What they have themselves counts more than what their
    /// race has.
    fn chatter_times(&self) -> [f32; 2] {
        std::array::from_fn(|which| {
            let (own, race) = (self.own_chatter[which], self.race_chatter[which]);
            if own == self.usual_chatter[which] && race != 0.0 { race } else { own }
        })
    }

    /// Whether their race never talks to nobody in particular.
    fn has_no_chatter(&self) -> bool {
        self.race_chatter == [0.0; 2]
    }
}

impl Talks {
    /// Who waits to say something to nobody in particular, in this order.
    pub fn chatterers(&self) -> impl Iterator<Item = ReferenceKey> {
        self.chatterers.iter().copied()
    }

    /// Whether somebody has said something to nobody in particular, so that the others keep quiet.
    pub fn has_chatter(&self) -> bool {
        self.chatter.is_some()
    }

    /// Begins a frame, before anybody thinks.
    pub fn begin_frame(&mut self) {
        self.tickets.renew();
    }

    /// Lets somebody near greet the player if they have come near enough, or look for something to say to nobody in
    /// particular.
    pub fn look_for_words<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let (Some(person), Some(player)) = (stage.people.person(who), stage.people.person(stage.player())) else {
            return;
        };
        let waits = self.chatterers.contains(&who);
        if !person.has_model || (!person.race_speaks && person.has_no_chatter()) {
            return;
        }
        let may_wait = self.chatter.is_none() || !(person.is_talking || person.has_subtitle);
        let Some(near) = self.near_mut(who) else { return };
        if near.until_chatter.is_none() && !waits && may_wait {
            let [least, most] = person.chatter_times();
            near.until_chatter = Some(stage.people.random().between(least, most));
        }
        if self.keeps_quiet(stage, who, &person, &player) {
            return;
        }

        let has_noticed = stage.people.has_noticed(who, stage.player(), Priority::High);
        let Some(near) = self.talks.get_mut(who).and_then(|talk| talk.near.as_mut()) else { return };
        if person.race_speaks && near.next_greeting.is_none() {
            self.tickets.take(near);
        }
        if self.can_greet(stage, who, &person, &player, has_noticed) {
            self.greet_in_passing(stage, who, &person);
            return;
        }
        if !waits && self.can_chatter(stage, who, &person) {
            self.chatterers.push_back(who);
            if let Some(near) = self.near_mut(who) {
                near.until_chatter = None;
            }
        }
        if let Some(seconds) = self.near_mut(who).and_then(|near| near.until_chatter.as_mut()) {
            *seconds -= stage.around.seconds;
        }
    }

    /// Whether something keeps somebody from speaking at all.
    fn keeps_quiet<P: People>(
        &self,
        stage: &Stage<'_, P>,
        who: ReferenceKey,
        person: &Person,
        player: &Person,
    ) -> bool {
        let around = &stage.around;
        let is_after_attacker = matches!(person.package, Some(Kind::StealWarning | Kind::PickpocketWarning));
        let is_in_danger =
            !person.speaks_in_combat && (player.is_in_combat || person.is_in_combat || person.is_fleeing);
        let is_busy = person.is_in_command_mode
            || person.has_sound
            || person.has_line
            || self.near(who).is_some_and(|near| near.is_with_player);
        let is_player_busy = around.is_targeting
            || around.is_building
            || around.is_menu_open
            || around.has_player_begun
            || self.is_greeting_player()
            || self.has_important_talk();
        let is_unable =
            person.life.is_dead() || person.swims || person.is_knocked_out || person.life == LifeState::Unconscious;
        is_after_attacker
            || is_in_danger
            || is_busy
            || is_player_busy
            || is_unable
            || person.is_taciturn
            || person.is_alarmed()
    }

    /// Whether the player is so near, and somebody has noticed them so well, that they can speak to each other.
    fn can_greet<P: People>(
        &self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        person: &Person,
        player: &Person,
        has_noticed: bool,
    ) -> bool {
        let next = self.near(who).and_then(|near| near.next_greeting);
        let of_line = next.and_then(|answer| stage.forms.get(answer)).map_or(0, |answer| answer.data.greet_distance);
        let distance = if of_line > 0 { of_line as f32 } else { stage.settings.greeting_distance };
        person.race_speaks
            && stage.is_near(stage.player(), who, distance)
            && !player.is_invisible
            && has_noticed
            && stage.people.sees(who, stage.player(), true, Priority::High)
            && person.rest != Rest::Sleeps
            && !player.is_trespassing
            && (!person.is_after_player || person.interruption.is_some())
            && !person.is_attentive
    }

    /// Lets somebody greet the player who can, unless they have just done so.
    fn greet_in_passing<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, person: &Person) {
        let has_just_greeted = self.near(who).is_some_and(|near| near.until_greeting > 0.0);
        if person.leaves_out.contains(Behavior::GREETS_PLAYER) || person.is_after_player || has_just_greeted {
            return;
        }
        let greeting = stage.greeting_of(who, false);
        if let Some(near) = self.near_mut(who) {
            near.next_greeting = greeting;
        }
        if !self.speak_to_player(stage, who, None, false) {
            self.rest_from_greeting(who, stage.settings);
        }
    }

    /// Whether somebody can wait for their turn to say something to nobody in particular.
    fn can_chatter<P: People>(&self, stage: &Stage<'_, P>, who: ReferenceKey, person: &Person) -> bool {
        let is_time = self.near(who).and_then(|near| near.until_chatter).is_some_and(|seconds| seconds <= 0.0);
        !person.has_no_chatter()
            && !self.has_chatter()
            && stage.is_near(stage.player(), who, stage.settings.chatter_distance)
            && !stage.around.is_crowded
            && !person.leaves_out.contains(Behavior::IDLE_CHATTER)
            && is_time
            && person.interruption.is_none()
            && matches!(person.package, None | Some(Kind::Custom))
    }

    /// Lets the next one who waits say something to nobody in particular, once in each frame. The others have to keep
    /// quiet for some seconds then.
    pub fn let_one_chatter<P: People>(&mut self, stage: &mut Stage<'_, P>) {
        if let Some(who) = self.chatterers.pop_front()
            && self.chatter.is_none()
            && stage.people.person(who).is_some()
            && stage.people.say_on(who, occasions::IDLE, None)
        {
            self.chatter = Some(0.0);
        }
        if let Some(seconds) = &mut self.chatter {
            *seconds += stage.around.seconds;
            if *seconds > stage.settings.between_chatter {
                self.chatter = None;
            }
        }
    }

    /// Lets somebody cry out who dies. They do so once.
    pub fn cry_out<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let player = stage.player();
        if let Some(near) = self.near_mut(who)
            && !std::mem::replace(&mut near.has_cried_out, true)
        {
            stage.act(who, Deed::SaySoon { occasion: occasions::DEATH, listener: player });
        }
    }

    /// Lets somebody say something about a dead body that they went to, and gives whether they are done with it.
    ///
    /// Who has killed them says nothing. `has_begun` is whether this was called for the same body before.
    pub fn mourn<P: People>(
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        corpse: ReferenceKey,
        is_killer: bool,
        has_begun: bool,
    ) -> Mourning {
        if stage.people.distance_squared(who, corpse) > stage.settings.corpse_distance.powi(2) {
            return Mourning::Over { ends_gesture: false };
        }
        if is_killer {
            return Mourning::Over { ends_gesture: true };
        }
        if !has_begun {
            stage.people.say_on(who, occasions::CORPSE, Some(corpse));
            return Mourning::GoesOn;
        }
        if stage.people.person(who).is_some_and(|person| person.has_line) {
            return Mourning::GoesOn;
        }
        Mourning::Over { ends_gesture: true }
    }
}

/// How far somebody is with a dead body. See [`Talks::mourn`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mourning {
    /// They say something about it.
    GoesOn,
    /// They are done.
    Over {
        /// Whether they end the gesture that they make.
        ends_gesture: bool,
    },
}
