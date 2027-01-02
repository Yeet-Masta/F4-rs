//! People flee for [`Flee`](super::steps::Step::Flee), without the player looking at them closely.

use f4_world::ReferenceKey;

use super::deeds::Deed;
use crate::packages::{
    made::{Escape, Safety},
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
