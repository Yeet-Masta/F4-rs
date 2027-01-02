//! Who thinks in which frame.

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{Deed, Levels, Mind, Now, People, Person};
use crate::packages::rules::kind::Kind;

settings! {
    /// How much time of a frame goes to those at whom the game does not look most closely.
    pub struct FrameTimes {
        /// Milliseconds if there are many frames in a second.
        most: f32 = Ini("fProcessListsUpdateTimeMax:General", 2.0),
        /// Milliseconds if there are few.
        least: f32 = Ini("fProcessListsUpdateTimeMin:General", 0.5),
        /// Below so many frames in a second there are few.
        few_frames: f32 = Ini("fProcessListsUpdateLowFrameRate:General", 20.0),
        /// From so many frames in a second on there are many.
        many_frames: f32 = Ini("fProcessListsUpdateHighFrameRate:General", 30.0),
    }
}

impl FrameTimes {
    /// How many milliseconds there are, by how many seconds the last frame took.
    ///
    /// Between few and many frames it is more than with many: with the settings of the game, 1 to 1.5 milliseconds
    /// and then suddenly 2. With others it can be the other way around.
    pub fn milliseconds(&self, seconds: f32) -> f32 {
        let frames = if seconds > 0.0 { 1.0 / seconds } else { 0.0 };
        if frames >= self.many_frames {
            self.most
        } else if frames >= self.few_frames {
            frames / (self.few_frames + self.many_frames) * (self.least + self.most)
        } else {
            self.least
        }
    }
}

bitflags! {
    /// Who thinks while the player sleeps, waits or travels.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Resting: u8 {
        /// [`Attention::Low`].
        const LOW = 1;
        /// [`Attention::MiddleLow`].
        const MIDDLE_LOW = 1 << 1;
        /// [`Attention::MiddleHigh`].
        const MIDDLE_HIGH = 1 << 2;
    }
}

/// Who is next in the lists that one frame does not get through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Places {
    middle_high: usize,
    middle_low: usize,
    /// Who was first in the last frame.
    low: usize,
    /// How many of them had their turn then, if the time was over before all had, with how many there were.
    unfinished: Option<(usize, usize)>,
}

/// How a round through the lists goes.
#[derive(Clone, Copy, Debug)]
struct Round {
    /// What everybody thinks about, or 0 for the time that has passed.
    seconds: f32,
    /// Whether it begins with the first in each list.
    starts_over: bool,
}

/// What it means for somebody close if nobody would see them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LookAway {
    /// Whether a quest needs them.
    pub is_for_quest: bool,
    /// Their package, and whether they are past its first step.
    pub package: Option<(Kind, bool)>,
    /// Whether somebody asked for them to think in any case. Asking takes that back, if it comes to that.
    pub has_to_think: bool,
    /// Whether they are too far away to be drawn.
    pub is_out_of_sight: bool,
}

impl LookAway {
    /// Whether they do not think. That is only so for those who walk or wander about, or have nothing to do.
    pub fn skips_turn(&self) -> bool {
        let can_be_left =
            self.package.is_none_or(|(kind, is_under_way)| matches!(kind, Kind::Wander | Kind::Travel) && is_under_way);
        !self.is_for_quest && can_be_left && !self.has_to_think && self.is_out_of_sight
    }
}

/// What somebody close does in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// What they think about, in seconds. 0 stands for the time that has passed.
    pub seconds: f32,
    /// Whether they only think, and nothing else happens to them.
    pub only_thinks: bool,
    /// Whether the player sleeps or waits.
    pub is_resting: bool,
}

impl Levels {
    /// Lets those think at whom the game does not look most closely, as far as their turn has come and there is time.
    ///
    /// It goes on with who was next in the last frame: one look at the [middle high](Attention::MiddleHigh) ones, then
    /// at the [middle low](Attention::MiddleLow) and the [low](Attention::Low) ones. `is_time_over` is asked before or
    /// after each of them, and once it is, nobody else gets a turn.
    pub fn take_turns(&mut self, now: &Now, people: &mut impl People, mut is_time_over: impl FnMut() -> bool) {
        let round = Round { seconds: 0.0, starts_over: false };
        self.find_place_in_low();
        let mut is_over = false;
        self.middle_high_round(round, now, people, &mut is_over, &mut is_time_over);
        // These only look whether the others took too long. So one of them always gets a turn.
        self.middle_low_round(round, now, people, is_over);
        self.low_round(round, now, people, &mut is_over, &mut is_time_over);
    }

    /// Lets everybody think about `seconds` that pass at once, while the player sleeps, waits or travels.
    pub fn rest(&mut self, who: Resting, seconds: f32, is_asleep: bool, now: &Now, people: &mut impl People) {
        let round = Round { seconds, starts_over: is_asleep };
        self.find_place_in_low();
        let (mut is_over, mut never) = (false, || false);
        if who.contains(Resting::MIDDLE_HIGH) {
            self.middle_high_round(round, now, people, &mut is_over, &mut never);
        }
        if who.contains(Resting::MIDDLE_LOW) {
            self.middle_low_round(round, now, people, is_over);
        }
        if who.contains(Resting::LOW) {
            self.low_round(round, now, people, &mut is_over, &mut never);
        }
    }

    /// Finds who is next of those with [`Attention::Low`]: behind those who had their turn in the last round, or the
    /// same one as then if all had it.
    fn find_place_in_low(&mut self) {
        if let Some((done, count)) = self.places.unfinished.take() {
            self.places.low = (self.places.low + done).checked_rem(count).unwrap_or(0);
        }
        if self.places.low >= self.lists.members(Attention::Low).len() {
            self.places.low = 0;
        }
    }

    fn middle_high_round(
        &mut self,
        round: Round,
        now: &Now,
        people: &mut impl People,
        is_over: &mut bool,
        is_time_over: &mut impl FnMut() -> bool,
    ) {
        let count = self.lists.members(Attention::MiddleHigh).len();
        let mut place = self.places.middle_high;
        if place >= count || round.starts_over {
            place = 0;
        }
        for _ in 0..count {
            *is_over = is_time_over();
            if *is_over {
                break;
            }
            let actor = self.lists.members(Attention::MiddleHigh)[place];
            self.take_turn(actor, Attention::MiddleHigh, round, now, people);
            place = (place + 1) % count;
        }
        self.places.middle_high = place;
    }

    fn middle_low_round(&mut self, round: Round, now: &Now, people: &mut impl People, is_over: bool) {
        let count = self.lists.members(Attention::MiddleLow).len();
        let mut place = self.places.middle_low;
        if place >= count || round.starts_over {
            place = 0;
        }
        for _ in 0..count {
            let actor = self.lists.members(Attention::MiddleLow)[place];
            self.take_turn(actor, Attention::MiddleLow, round, now, people);
            place = (place + 1) % count;
            if is_over {
                break;
            }
        }
        self.places.middle_low = place;
    }

    fn low_round(
        &mut self,
        round: Round,
        now: &Now,
        people: &mut impl People,
        is_over: &mut bool,
        is_time_over: &mut impl FnMut() -> bool,
    ) {
        let count = self.lists.members(Attention::Low).len();
        let mut done = 0;
        while !*is_over && done < count {
            let actor = self.lists.members(Attention::Low)[(self.places.low + done) % count];
            done += 1;
            self.take_turn(actor, Attention::Low, round, now, people);
            *is_over = is_time_over();
        }
        self.places.unfinished = is_over.then_some((done, count));
    }

    /// Lets somebody in a list think, if it is time for it. Who is in the wrong list gets no turn.
    fn take_turn(&mut self, actor: ActorKey, list: Attention, round: Round, now: &Now, people: &mut impl People) {
        let Some(person) = people.person(actor) else { return };
        if !self.can_think(actor, &person) {
            return;
        }
        let Some(mind) = self.minds.get_mut(actor) else { return };
        if person.is_disabled || person.is_deleted || mind.attention != list {
            self.misplaced.insert(actor, ());
            self.lists.wait(actor);
            return;
        }
        if list != Attention::Low && mind.last.hour == Mind::NEVER {
            mind.note_thought(now);
            return;
        }
        if (round.seconds != 0.0 || is_due(mind.last.hour, list, now)) && !person.is_held_back {
            self.think(actor, round.seconds, now, people);
        }
    }

    /// Whether somebody may think at all: not while it is being found out how closely the game looks at them.
    pub fn can_think(&self, actor: ActorKey, person: &Person) -> bool {
        !self.lists.is_waiting(actor) && !person.is_being_read && person.has_ai && self.minds.contains_key(actor)
    }

    fn think(&mut self, actor: ActorKey, seconds: f32, now: &Now, people: &mut impl People) {
        if people.think(actor, seconds)
            && let Some(mind) = self.minds.get_mut(actor)
        {
            mind.note_thought(now);
        }
    }

    /// Lets everybody close look at their target anew, and then, if any time has passed, [do](Self::take_close_turn)
    /// all that they do in a frame.
    pub fn take_close_turns(&mut self, turn: Turn, now: &Now, people: &mut impl People) {
        let close = self.lists.members(Attention::High).to_vec();
        for &actor in &close {
            if people.person(actor).is_some_and(|person| self.can_think(actor, &person)) {
                people.act(actor, Deed::FindTargetAnew);
            }
        }
        if turn.seconds > 0.0 {
            for actor in close {
                self.take_close_turn(actor, turn, now, people);
            }
        }
    }

    /// Lets somebody close do all that they do in a frame.
    ///
    /// Whoever follows them from farther away thinks very soon.
    pub fn take_close_turn(&mut self, actor: ActorKey, turn: Turn, now: &Now, people: &mut impl People) {
        /// Of each value while the player sleeps.
        const RECOVERY: f32 = 2.0;

        let Some(person) = people.person(actor) else { return };
        if !self.can_think(actor, &person) {
            if !turn.only_thinks {
                people.act(actor, Deed::LiveWithoutAi);
            }
            return;
        }
        if self.attention(actor) == Some(Attention::High) {
            let skips = people.look_away(actor).skips_turn();
            if skips {
                people.act(actor, Deed::CheckPackage);
            } else {
                self.think(actor, turn.seconds, now, people);
            }
            if turn.is_resting {
                people.act(actor, Deed::Recover(RECOVERY));
            }
            if !skips {
                for follower in people.followers(actor) {
                    self.hurry_follower(follower, now);
                }
            }
        }
        if !turn.only_thinks {
            people.act(actor, Deed::Live);
        }
    }

    /// Lets somebody think very soon who is farther away than the one whom they follow.
    pub fn hurry_follower(&mut self, follower: ActorKey, now: &Now) {
        if let Some(mind) = self.minds.get_mut(follower)
            && mind.attention != Attention::High
        {
            mind.hurry_anew(now);
        }
    }

    /// Lets those close think about the hours that the player has travelled at once.
    ///
    /// `has_no_time` says who has nothing to make up for: who came along with the player, who fights, and who is
    /// nowhere.
    pub fn arrive(&mut self, now: &Now, people: &mut impl People, has_no_time: impl Fn(ActorKey) -> bool) {
        /// Less than this is as good as nothing.
        const MOMENT: f64 = 0.05;
        const DAY: f32 = 24.0;

        for place in 0..self.lists.members(Attention::High).len() {
            let actor = self.lists.members(Attention::High)[place];
            let (Some(person), Some(mind)) = (people.person(actor), self.mind(actor)) else { continue };
            if person.is_being_read || person.is_deleted || person.is_disabled || has_no_time(actor) {
                continue;
            }
            let last = mind.last.hour;
            let hours = if now.hour >= last { now.hour - last } else { now.hour + DAY - last };
            let hours = if f64::from(hours) >= MOMENT { hours } else { 0.0 };
            self.think(actor, hours, now, people);
        }
    }
}

/// Whether it is somebody's turn, by the hour at which they thought last.
///
/// The pause is a part of an hour of the calendar, and shorter the faster the calendar goes. As it goes, a pause of
/// 0.15 hours at the usual speed of 20 is 1.35 seconds of play.
fn is_due(last: f32, list: Attention, now: &Now) -> bool {
    let pause = match list {
        Attention::High => 0.0,
        Attention::MiddleHigh => 0.05,
        Attention::MiddleLow => 0.15,
        Attention::Low => 0.3,
    };
    now.hour - last >= pause / now.time_scale || last > now.hour || list == Attention::Low && last < 0.0
}
