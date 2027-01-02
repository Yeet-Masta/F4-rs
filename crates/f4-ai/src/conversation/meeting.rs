//! Two people who go to each other to talk.
//!
//! A [`Meeting`] is a package that the game makes and both of them have. The first one goes to the second. Then a scene
//! goes on between them, and the meeting ends with it.

use f4_formats::Result;
use f4_forms::package::Package;
use f4_save::{Reader, Writer, actor::Attention};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Deed, People, Person, Rest, Stage, Talks,
    greeting::{Approach, Menu},
    partners::Chats,
};
use crate::{
    detection::Priority,
    packages::{
        places::Surroundings,
        rules::{
            flags::{Flags, Manner},
            kind::Kind,
        },
    },
};

/// Who meets whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meeting {
    /// Who goes to the other.
    pub first: ReferenceKey,
    /// Who waits.
    pub second: ReferenceKey,
    /// Whether their scene has begun, so that the second one knows of it.
    pub has_scene: bool,
}

/// A meeting that somebody takes part in now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attended {
    /// Which one.
    pub meeting: Meeting,
    /// Whether it interrupts another package.
    pub is_interruption: bool,
    /// Whether the first of the two has the same package, and not as an interruption.
    pub is_kept_by_first: bool,
}

/// The package for a new meeting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Invitation {
    /// Who meets whom.
    pub meeting: Meeting,
    /// How they behave: as in the package from before, mostly.
    pub manner: Manner,
    /// How far around the second one they may go, in game units, and how far if that is not possible.
    pub radii: [u32; 2],
    /// How near the first one comes, in game units.
    pub distance: i32,
}

/// What meetings want from packages.
pub trait Meetings {
    /// The meeting that somebody takes part in. One that interrupts another package comes first.
    fn attended(&self, who: ReferenceKey) -> Option<Attended>;

    /// Whether somebody has a package for every day, also if another one came between.
    fn has_routine(&self, who: ReferenceKey) -> bool;

    /// How somebody behaves in their package for every day.
    fn manner(&self, who: ReferenceKey) -> Option<Manner>;

    /// Gives somebody the package for a meeting, which they go on with until it ends. Their package from before is kept
    /// for later.
    fn invite(&mut self, who: ReferenceKey, invitation: &Invitation);

    /// Notes that the scene of a meeting has begun, and gives the second one the package of the first.
    fn join(&mut self, meeting: &Meeting);

    /// Never lets somebody begin their package for a target again.
    fn give_up_on(&mut self, who: ReferenceKey, target: ReferenceKey);
}

/// How somebody is on their way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    /// Whether they walk along it.
    pub is_walking: bool,
    /// Whether they are at its end, or have none.
    pub has_arrived: bool,
    /// Whether there is no way, or they could not go on.
    pub has_failed: bool,
    /// Where it leads.
    pub goal: Vec3,
}

/// Lets people walk to each other.
pub trait Walkers {
    /// How somebody is on their way.
    fn way(&self, who: ReferenceKey) -> Way;

    /// Lets somebody go to another one, until they are so near.
    fn go_to(&mut self, who: ReferenceKey, other: ReferenceKey, distance: f32);
}

impl Way {
    /// Whether it leads to another place than where somebody is now.
    pub(super) fn misses(&self, position: Vec3) -> bool {
        /// How far somebody can have moved, in game units.
        const TOLERANCE: f32 = 100.0;

        self.goal.distance_squared(position) > TOLERANCE * TOLERANCE
    }
}

/// How far somebody is with their part in a meeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// They go on with it.
    GoesOn,
    /// They go on with the next part.
    IsDone,
    /// They travel as their package says.
    Travels,
}

impl Person {
    /// Whether they sit or sleep, and not on a mount.
    pub(super) fn is_resting(&self) -> bool {
        !self.is_mounted && !self.seat.is_some_and(|seat| seat.is_changing) && self.rest != Rest::Stands
    }
}

impl Talks {
    /// Lets somebody meet another one, and gives whether that is possible. What either did before is interrupted.
    pub fn arrange_meeting<P: People + Meetings + Walkers>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        other: ReferenceKey,
    ) -> bool {
        let (Some(person), Some(second)) = (stage.people.person(who), stage.people.person(other)) else { return false };
        if second.seat.is_some_and(|seat| seat.is_changing) || (person.life.is_dead() && !person.has_head) {
            return false;
        }
        stage.act(who, Deed::DropInterruption);
        let mut manner = Manner::from(&Package::default());
        if let Some(interrupted) = stage.people.manner(who) {
            manner.inherit(&interrupted);
        }
        manner.flags |= Flags::MUST_REACH_PLACE | Flags::MUST_COMPLETE;
        manner.flags.set(Flags::WEAPON_DRAWN, person.has_weapon_out);
        let invitation = Invitation {
            meeting: Meeting { first: who, second: other, has_scene: false },
            manner,
            radii: radii(stage.settings.extra_distance),
            distance: meeting_distance(stage, who, other, &person, &second),
        };
        if let Some(near) = self.near_mut(who) {
            near.has_begun = false;
        }
        stage.act(other, Deed::ReleaseMarker);
        stage.people.invite(who, &invitation);
        if let Some(talk) = self.get_mut(who) {
            talk.with = Some(other);
        }
        stage.act(who, Deed::ForgetWay);
        true
    }

    /// Ends the meeting that somebody takes part in. Who does not take part in any no longer looks at whom they talked
    /// with, if there is anything else.
    ///
    /// The second one only leaves it when the first one has.
    pub fn end_meeting<P: People + Meetings>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let Some(person) = stage.people.person(who) else { return };
        let Some(attended) = stage.people.attended(who) else {
            stage.act(who, Deed::LookAway { slowly: true });
            stage.act(who, Deed::Glance(person.faces));
            stage.act(who, Deed::LookAroundSoon);
            return;
        };
        if who == attended.meeting.second && attended.is_kept_by_first {
            return;
        }
        stage.act(who, Deed::LookAway { slowly: true });
        if let Some(talk) = self.get_mut(who) {
            talk.chats = false;
        }
        stage.act(who, Deed::LookAroundSoon);
        stage.act(who, Deed::RestLips);
        stage.act(who, Deed::EndGesture);
        stage.act(who, if attended.is_interruption { Deed::DropInterruption } else { Deed::ResumePackage });
    }

    /// Lets somebody near the player go on with a package that leads them to a `target` for a talk, in each frame.
    ///
    /// The first one goes to the second as soon as there is a scene for both. `distance` is what the package says of how
    /// near they come.
    pub fn go_to_meeting<P: People + Meetings + Walkers>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        target: Option<ReferenceKey>,
        distance: Option<f32>,
    ) -> Step {
        let Some(target) = target else {
            self.end_meeting(stage, who);
            return Step::GoesOn;
        };
        let (Some(person), Some(other)) = (stage.people.person(who), stage.people.person(target)) else {
            return Step::GoesOn;
        };
        if other.life.is_dead() && stage.people.has_routine(who) {
            self.end_meeting(stage, who);
            stage.people.give_up_on(who, target);
            return Step::GoesOn;
        }
        if person.running() != Some(Kind::InGameDialogue) {
            self.arrange_meeting(stage, who, target);
            return Step::GoesOn;
        }
        let Some(Attended { meeting, .. }) = stage.people.attended(who).filter(|_| person.scene.is_some()) else {
            self.end_meeting(stage, who);
            return Step::GoesOn;
        };
        if !meeting.has_scene {
            stage.people.join(&meeting);
            stage.act(meeting.second, Deed::StandStill);
        }
        if who == meeting.first { approach(stage, &meeting, &person, distance) } else { Step::GoesOn }
    }

    /// Lets somebody who is not so near the player go on with such a package. `is_there` is whether they are where it
    /// leads.
    ///
    /// Nobody sees them, so that the two only have to be at the right place. Then quests are asked for a scene.
    pub fn go_to_meeting_unseen<P: People + Meetings + Walkers + Chats>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        target: Option<ReferenceKey>,
        is_there: bool,
    ) -> Step {
        let Some(running) = stage.people.person(who).and_then(|person| person.running()) else {
            self.end_meeting(stage, who);
            return Step::GoesOn;
        };
        let Some(target) = target else {
            self.end_meeting(stage, who);
            return Step::GoesOn;
        };
        if running != Kind::InGameDialogue {
            if target == stage.player() {
                return Step::Travels;
            }
            self.arrange_meeting(stage, who, target);
            return Step::GoesOn;
        }
        if stage.people.attended(who).is_none_or(|attended| attended.meeting.first != who) {
            return Step::GoesOn;
        }
        if !is_there {
            return Step::Travels;
        }
        if target != stage.player() {
            stage.people.request(who, target);
        }
        Step::IsDone
    }

    /// Lets somebody go on with the talk in a meeting, in each frame. `radius` is how near the first one has to stay to
    /// the second.
    pub fn keep_meeting<P: People + Meetings + Walkers + Menu>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        target: Option<ReferenceKey>,
        radius: f32,
    ) {
        let player = stage.player();
        let Some(person) = stage.people.person(who) else { return };
        if target == Some(player) {
            if !stage.around.is_menu_open {
                self.end_meeting(stage, who);
                self.talk_with_player(stage, who, Approach::Forced(None));
            } else if person.can_turn {
                stage.act(who, Deed::TurnTo(player));
            }
            return;
        }
        let both = stage.people.attended(who).and_then(|attended| {
            let Meeting { first, second, .. } = attended.meeting;
            Some((first, second, stage.people.person(first)?, stage.people.person(second)?))
        });
        let Some((first, second, first_person, second_person)) = both else { return self.end_meeting(stage, who) };
        let partner = if who == first { &second_person } else { &first_person };
        let waiting = person.scene.filter(|scene| scene.is_paused);
        if partner.package.is_some_and(|package| package != Kind::InGameDialogue) {
            if waiting.is_some_and(|scene| scene.is_chat) {
                stage.act(who, Deed::EndScene);
            }
            self.end_meeting(stage, who);
        } else if waiting.is_some() {
            // The second distance is not squared in the original either.
            let reach = radius * radius + stage.settings.extra_distance;
            if stage.people.distance_squared(first, second) <= reach {
                stage.act(who, Deed::HoldScene { waits: false });
            } else if stage.people.way(first).has_failed {
                stage.act(who, Deed::EndScene);
                self.end_meeting(stage, who);
            }
        }
    }
}

/// How far people may go for a meeting, and how far if that is not possible.
fn radii(extra: f32) -> [u32; 2] {
    // As wide as the area of the package, which has none yet, and then the first one again.
    // The original takes the lower half of a longer number.
    let whole = |radius: f32| radius as i64 as u32;
    let first = whole(extra);
    [first, whole(first as f32 + extra)]
}

/// How near somebody comes to another one.
fn meeting_distance<P: People + Walkers>(
    stage: &mut Stage<'_, P>,
    who: ReferenceKey,
    other: ReferenceKey,
    person: &Person,
    second: &Person,
) -> i32 {
    /// How much farther away they stay if they sit, in game units.
    const SEAT: i32 = 20;

    let is_within_earshot = !stage.people.way(who).is_walking
        && ((person.attention == Attention::High && stage.people.sees(who, other, true, Priority::High))
            || (person.is_resting() && second.is_resting()));
    let distance =
        if is_within_earshot { stage.settings.meeting_distance_in_sight } else { stage.settings.meeting_distance };
    if person.rest == Rest::Sits { distance.saturating_add(SEAT) } else { distance }
}

/// Lets the first one come to the second. When they are near each other, they turn, and the scene goes on.
fn approach<P: People + Walkers>(
    stage: &mut Stage<'_, P>,
    meeting: &Meeting,
    person: &Person,
    distance: Option<f32>,
) -> Step {
    /// If one of the two stands higher by more than this, in game units, they may be farther away by as much.
    const HEIGHT: f32 = 20.0;

    let Meeting { first, second, .. } = *meeting;
    let Some(other) = stage.people.person(second) else { return Step::GoesOn };
    let mut distance = distance.filter(|&distance| distance > 0.0).unwrap_or(stage.settings.talk_distance);
    if (person.position.z - other.position.z).abs() > HEIGHT {
        distance += HEIGHT;
    }
    let way = stage.people.way(first);
    let apart = stage.people.distance_squared(first, second);
    let is_far =
        if way.is_walking && !way.has_failed { way.misses(other.position) } else { apart > distance * distance };
    if is_far {
        if person.rest == Rest::Stands {
            stage.people.go_to(first, second, distance);
        } else {
            stage.act(first, Deed::GetUp);
        }
        return Step::GoesOn;
    }
    if apart >= distance * distance {
        return Step::GoesOn;
    }
    if other.rest == Rest::Stands && first != second {
        stage.act(second, Deed::TurnTo(first));
    }
    if person.rest == Rest::Stands && first != second {
        stage.act(first, Deed::TurnTo(second));
    }
    stage.act(first, Deed::HoldScene { waits: false });
    Step::IsDone
}

impl Meeting {
    /// Writes it behind what a save has of every package.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        /// A place that the game never sets, whether the two look at each other, and whether the game made the package.
        /// The last two are always true.
        const ALWAYS: [u8; 2] = [1, 1];

        for who in [Some(self.first), Some(self.second), None] {
            writer.form(who.and_then(|who| world.id(who)).unwrap_or_default());
        }
        writer.bytes(ALWAYS);
    }

    /// Reads it. Nothing if one of the two is not there any more. Whether their scene has begun is not in saves.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        let first = world.reference(reader.form()?);
        let second = world.reference(reader.form()?);
        reader.form()?;
        reader.read::<[u8; 2]>()?;
        Ok(first.zip(second).map(|(first, second)| Self { first, second, has_scene: false }))
    }
}
