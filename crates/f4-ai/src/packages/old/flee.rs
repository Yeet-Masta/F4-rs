//! People flee for [`Flee`](super::steps::Step::Flee), in sight of the player or close by.

use f4_world::ReferenceKey;

use super::deeds::{Deed, Remark};
use crate::packages::{
    made::{Escape, Safety, TIME_BETWEEN_DOORS},
    tree::guard::flee::Panic,
};

/// Somebody who flees, with what they do that has an answer.
pub trait Runaway {
    /// Does something.
    fn act(&mut self, deed: Deed);

    /// Whether they arrived, or never set out. This is asked again after they set out.
    fn has_arrived(&mut self) -> bool;

    /// Sets out to somebody or something. Returns whether there is a way.
    fn sets_out(&mut self, to: ReferenceKey) -> bool;
}

/// How far somebody is with the spell that they cast next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NextSpell {
    /// There is none.
    #[default]
    None,
    /// What it needs has to be loaded.
    Unprepared,
    /// That is being loaded.
    Loading,
    /// They can cast it.
    Ready,
}

/// What matters for somebody who flees in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fright {
    /// The spell that they cast next. Until it is ready, they do nothing else.
    pub spell: NextSpell,
    /// Whether the package is about somebody who is still there.
    pub has_target: bool,
    /// The square of how far it is to the [closest danger](Escape::closest), if there is any.
    pub danger: Option<f32>,
    /// Whether they sit or sleep.
    pub is_resting: bool,
    /// Whether they are in a cell, and whether that is a room.
    pub place: Option<bool>,
    /// How near to the place of the package they have to be. If it is 0, any distance will do.
    pub radius: f32,
    /// How many seconds the frame took.
    pub seconds: f32,
}

impl Escape {
    /// Flees for a frame, if they are near the player and not seen. Who is [no danger any more](Self::forget_harmless) is
    /// forgotten before that.
    ///
    /// `door_timer` is how many seconds it takes until they look for a door again. Here they look for one whenever they
    /// set out, and the timer only runs.
    pub fn flee_near(
        &mut self,
        fright: &Fright,
        door_timer: &mut f32,
        panic: &Panic,
        safety: &Safety,
        runaway: &mut impl Runaway,
    ) {
        /// How far they run, in game units.
        const DISTANCE: f32 = 1000.0;

        match fright.spell {
            NextSpell::None => {}
            NextSpell::Unprepared => return runaway.act(Deed::PrepareSpell),
            NextSpell::Loading => return,
            NextSpell::Ready => runaway.act(Deed::CastSpell),
        }
        if !fright.has_target {
            return;
        }
        let was_safe_enough = self.safe_seconds >= safety.memory;
        let Some(danger) = fright.danger else {
            return self.stay_safe(fright.seconds, was_safe_enough, runaway);
        };
        if fright.is_resting {
            return runaway.act(Deed::GetUp);
        }
        let Some(is_in_room) = fright.place else { return };
        self.safe_seconds -= fright.seconds;
        let distance = if is_in_room { panic.danger_in_rooms } else { panic.danger_outdoors };
        if danger < distance * distance && runaway.has_arrived() {
            if *door_timer > 0.0 {
                *door_timer -= fright.seconds;
            }
            if let Some(refuge) = self.refuge {
                if !runaway.sets_out(refuge) {
                    return;
                }
            } else {
                runaway.act(Deed::FindDoor);
                let radius = if fright.radius > 0.0 { fright.radius } else { f32::MAX };
                runaway.act(Deed::RunAway { distance: DISTANCE, radius });
            }
            self.has_escaped = false;
            self.safe_seconds *= 0.0;
        }
        if runaway.has_arrived() {
            self.stay_safe(fright.seconds, was_safe_enough, runaway);
        }
    }

    /// They got away for now. After a while, they go on with the next step.
    fn stay_safe(&mut self, seconds: f32, was_safe_enough: bool, runaway: &mut impl Runaway) {
        self.has_escaped = true;
        self.safe_seconds += seconds;
        if was_safe_enough {
            runaway.act(Deed::GoOn(1));
        }
    }
}

/// Somebody who flees while the player sees them, with what they do that has an answer.
pub trait Fugitive {
    /// Does something.
    fn act(&mut self, deed: Deed);

    /// How they are on their way now. This is asked again after they set out.
    fn progress(&mut self) -> Progress;

    /// Runs away from everybody [whom they avoid](Escape::hazards), wherever that leads: so far, and until they are so
    /// near to the end of the way. Returns whether they do.
    ///
    /// With a refuge the original asks for a usual way instead, but forgets to say where to, so that nobody gets anywhere.
    /// It is `lost` then.
    fn runs_away(&mut self, distance: f32, radius: f32, lost: bool) -> bool;

    /// Goes to somebody or something, and returns whether there is a way.
    fn goes_to(&mut self, refuge: ReferenceKey) -> bool;

    /// Goes through a door, and keeps away from everybody whom they avoid. So near to where it leads is near enough.
    fn goes_through(&mut self, door: ReferenceKey, radius: f32);

    /// Looks for a [door](Escape::find_door).
    fn finds_door(&mut self) -> Option<ReferenceKey>;

    /// How many seconds it takes until they chat the next time.
    fn time_to_chat(&mut self) -> f32;
}

/// How somebody is on a way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// Whether they go it, or wait for it.
    pub is_on_way: bool,
    /// Whether they arrived, or never set out.
    pub has_arrived: bool,
    /// How far it still is, in game units, once a way was found.
    pub distance_left: Option<f32>,
}

impl Progress {
    /// Whether the end of the way is near, but not there. Then there is time to look for the next one.
    fn nears_end(&self) -> bool {
        const END: f32 = 50.0;
        const NEAR: f32 = 100.0;

        self.distance_left.is_some_and(|distance| distance > END && distance < NEAR)
    }
}

/// Somebody from whom or to whom one flees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Other {
    /// Who or what it is.
    pub reference: ReferenceKey,
    /// The square of how far they are, in game units. Who is disabled is as far away as can be.
    pub distance_squared: f32,
    /// Whether they are dead or not there.
    pub is_absent: bool,
}

/// What matters for somebody who flees in sight of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Terror {
    /// The player.
    pub player: ReferenceKey,
    /// Whether they carry too much to run.
    pub is_overloaded: bool,
    /// Whether there is [no reason to flee any more](Escape::is_pointless), and they would not attack the player either.
    pub is_over: bool,
    /// Whom the package is about.
    pub target: Option<Other>,
    /// Whether that is a thing, and it is destroyed.
    pub target_is_thing: Option<bool>,
    /// The [closest danger](Escape::closest).
    pub danger: Option<Other>,
    /// To whom they flee, and whether that one cannot help them: who fights or cannot move.
    pub refuge: Option<(Other, bool)>,
    /// Whether they are in a cell, and whether that is a room.
    pub place: Option<bool>,
    /// How far they run, if the package says it.
    pub distance: Option<f32>,
    /// How near to the place of the package is near enough. If it is 0, any distance will do.
    pub radius: f32,
    /// Whether the package is over once they are at its place.
    pub ends_at_place: bool,
    /// Whether they found no way, and wait for none.
    pub is_stuck: bool,
    /// Whether they are free to play an animation.
    pub can_gesture: bool,
    /// Whether the player is in a conversation that matters, or is being greeted.
    pub is_player_busy: bool,
    /// How many seconds the frame took.
    pub seconds: f32,
}

impl Escape {
    /// Flees for a frame, if the player sees them. Who is [no danger any more](Self::forget_harmless) is forgotten before
    /// that.
    ///
    /// `door_timer` is how many seconds it takes until they look for a door again, and `chat_timer` until they say
    /// something.
    pub fn flee_in_sight(
        &mut self,
        terror: &Terror,
        [door_timer, chat_timer]: [&mut f32; 2],
        panic: &Panic,
        fugitive: &mut impl Fugitive,
    ) {
        if terror.is_overloaded {
            return self.start_anew();
        }
        let target = terror.target.filter(|_| !self.is_from_fight);
        let thing_is_over = terror.target_is_thing.is_some_and(|is_destroyed| is_destroyed || self.has_escaped);
        if terror.is_over || target.is_some() && thing_is_over {
            return fugitive.act(Deed::GoOn(1));
        }
        let danger = terror.danger.or(target);
        let is_in_room = terror.place == Some(true);
        let (danger_distance, usual) = if is_in_room {
            (panic.danger_in_rooms, panic.run_in_rooms)
        } else {
            (panic.danger_outdoors, panic.run_outdoors)
        };
        let distance = terror.distance.filter(|distance| *distance > 0.0).unwrap_or(usual);
        let radius = if terror.radius > 0.0 { terror.radius } else { f32::MAX };

        if (terror.refuge.is_some() || danger.is_none()) && terror.ends_at_place {
            let reach = terror.radius * terror.radius;
            if !terror.refuge.is_some_and(|(refuge, _)| refuge.distance_squared >= reach) {
                return self.cower(terror, chat_timer, fugitive);
            }
            *chat_timer = 0.0;
        }
        if terror.is_stuck {
            (self.refuge, self.door) = (None, None);
            fugitive.runs_away(distance, radius, false);
            return;
        }
        let door = self.door;
        if terror.place.is_some() {
            if terror.refuge.is_some_and(|(refuge, is_helpless)| refuge.is_absent || is_helpless) {
                self.refuge = None;
            }
            let danger = danger.filter(|danger| !danger.is_absent).map_or(f32::MAX, |danger| danger.distance_squared);
            let is_close = danger < danger_distance * danger_distance && door.is_none();
            let is_first = !self.knows_danger && self.safe_seconds == 0.0 && self.finds_own_goal;
            if is_close || is_first {
                self.look_for_door(terror, door_timer, fugitive);
                let progress = fugitive.progress();
                if (!progress.is_on_way || progress.has_arrived || progress.nears_end())
                    && !fugitive.runs_away(distance, radius, self.refuge.is_some())
                {
                    return;
                }
                self.start_anew();
            }
        }
        let progress = fugitive.progress();
        if !progress.has_arrived && !(door.is_none() && progress.nears_end()) {
            return fugitive.act(Deed::Run);
        }
        self.go_on_from_end(terror, door, radius, fugitive);
    }

    /// They flee from the beginning again.
    fn start_anew(&mut self) {
        self.has_escaped = false;
        self.safe_seconds *= 0.0;
    }

    /// Looks for a door from time to time, if nobody else is their refuge. The player never is for long.
    fn look_for_door(&mut self, terror: &Terror, door_timer: &mut f32, fugitive: &mut impl Fugitive) {
        let is_time = *door_timer <= 0.0;
        if is_time {
            *door_timer = TIME_BETWEEN_DOORS;
        } else {
            *door_timer -= terror.seconds;
        }
        if !self.finds_own_goal {
            return;
        }
        if self.refuge == Some(terror.player) {
            self.refuge = None;
        } else if self.refuge.is_none() {
            self.door = if is_time { fugitive.finds_door() } else { None };
        }
    }

    /// What they do at the end of a way, or near it.
    fn go_on_from_end(
        &mut self,
        terror: &Terror,
        door: Option<ReferenceKey>,
        radius: f32,
        fugitive: &mut impl Fugitive,
    ) {
        /// Who is farther from their refuge than that, squared, goes to it.
        const FAR: f32 = 25_600.0;

        if let Some(door) = door {
            self.door = None;
            fugitive.goes_through(door, radius);
            return;
        }
        if self.refuge == Some(terror.player) {
            self.refuge = None;
            return;
        }
        let far = terror.refuge.filter(|(refuge, _)| refuge.distance_squared > FAR);
        if let Some(refuge) = self.refuge.filter(|_| far.is_some()) {
            if !fugitive.goes_to(refuge) {
                self.refuge = None;
            }
            return;
        }
        if terror.can_gesture {
            fugitive.act(Deed::Cower);
        }
        self.has_escaped = true;
        self.safe_seconds += terror.seconds;
    }

    /// They are where they feel safe. There they cower for a while, and talk to the player.
    fn cower(&mut self, terror: &Terror, chat_timer: &mut f32, fugitive: &mut impl Fugitive) {
        /// After so many seconds the package is over.
        const LONG: f32 = 5.0;

        fugitive.act(Deed::Halt);
        self.has_escaped = true;
        if terror.can_gesture {
            fugitive.act(Deed::Cower);
        }
        if *chat_timer <= 0.0 && !terror.is_player_busy {
            fugitive.act(Deed::Say(Remark::Flees, terror.player));
            *chat_timer = fugitive.time_to_chat();
        } else {
            *chat_timer -= terror.seconds;
        }
        self.safe_seconds += terror.seconds;
        if self.safe_seconds >= LONG {
            fugitive.act(Deed::GoOn(1));
        }
    }
}
