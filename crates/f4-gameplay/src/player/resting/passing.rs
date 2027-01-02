//! What happens to everybody while the player sleeps or waits.

use f4_world::calendar::{Calendar, Rest, RestPace};

use super::{Kind, Resting};

/// Something that goes on by a step of a rest, in this order.
///
/// Seconds of the game are as long as those of its clock. The others are as long as they are outside of the game, so at
/// the usual `TimeScale` of 20 a step is 900 of the former and 45 of the latter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RestDeed {
    /// The player does not cast a spell any more.
    EndCast,
    /// Everybody near does what their packages say, for so many seconds of the game, and is moved as if they were far
    /// away.
    LiveNear(f32),
    /// Those at a middle distance do so.
    LiveFarther(f32),
    /// Those who are far away do so. This comes once an hour.
    LiveFar(f32),
    /// Only the effects on the player go on, as they are alone.
    Affect(f32),
    /// Health and limbs of the player get better for so many seconds.
    Heal(f32),
    /// The sky follows the clock.
    UpdateSky,
    /// Crimes are reported.
    ReportCrimes,
    /// Effects on the player go on for so many seconds, so those that are over end.
    EndEffects(f32),
    /// Explosions, hazards, projectiles and traps go on for so many seconds.
    FinishAttacks(f32),
}

/// What keeps others from going on as usual while the player rests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loneliness {
    /// Whether the player is being put somewhere else just now.
    pub is_moving: bool,
    /// Whether a script forbids to wait, as while the player is being made. Then only they go on.
    pub is_waiting_forbidden: bool,
    /// Whether nobody does anything, as with the console command `ToggleAI`.
    pub nobody_acts: bool,
}

/// How the time of a rest goes by for others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Passing {
    /// For how many seconds of the game nobody far away has gone on.
    far: u32,
}

/// What comes of a step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RestStep {
    /// What goes on.
    pub deeds: Vec<RestDeed>,
    /// Whether the time is over. Then call [`Resting::get_up`].
    pub is_over: bool,
}

impl Passing {
    /// Lets a step of the rest go by, if the player rests. The calendar goes on at once, and the clock by which others
    /// count their time has to go on by as much.
    pub fn go_on(
        &mut self,
        resting: &mut Resting,
        calendar: &mut Calendar,
        pace: &RestPace,
        around: Loneliness,
    ) -> RestStep {
        /// How often those who are far away go on, in seconds of the game.
        const HOUR: u32 = 3600;
        if resting.rest.is_none() {
            return RestStep::default();
        }
        let of_game = pace.seconds_per_step.cast_unsigned();
        let seconds = Rest::go_on(&mut resting.rest, calendar, pace);
        let mut deeds = vec![RestDeed::EndCast];
        if !around.is_moving {
            if around.is_waiting_forbidden {
                deeds.push(RestDeed::Affect(seconds));
            } else if !around.nobody_acts {
                deeds.push(RestDeed::LiveNear(of_game as f32));
                deeds.push(RestDeed::LiveFarther(of_game as f32));
                self.far = self.far.wrapping_add(of_game);
                if self.far >= HOUR {
                    deeds.push(RestDeed::LiveFar(std::mem::take(&mut self.far) as f32));
                }
            }
            deeds.push(RestDeed::Heal(seconds));
        }
        deeds.extend([
            RestDeed::UpdateSky,
            RestDeed::ReportCrimes,
            RestDeed::EndEffects(seconds),
            RestDeed::FinishAttacks(seconds),
        ]);
        RestStep { deeds, is_over: resting.rest.is_none() }
    }
}

/// Lets hours go by at once, as scripts and the console can, and gives all steps.
///
/// The player waits for that, so the game can save by itself when they [get up](Resting::get_up). The original has a
/// choice that should keep it from that, but it is over before the first step, and has no effect.
pub fn pass_hours(
    hours: i32,
    resting: &mut Resting,
    passing: &mut Passing,
    calendar: &mut Calendar,
    pace: &RestPace,
    around: Loneliness,
) -> Vec<RestStep> {
    resting.begin(Kind::Wait, hours, calendar.days_passed);
    let mut steps = Vec::new();
    while let Some(before) = resting.rest {
        steps.push(passing.go_on(resting, calendar, pace, around));
        if resting.rest == Some(before) {
            // A mod can make steps that take no time. The original never ends then.
            break;
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use f4_world::calendar::{Calendar, RestPace};

    use super::{Loneliness, Passing, RestDeed};
    use crate::player::resting::{Kind, Resting};

    #[test]
    fn people_far_away_live_once_an_hour() {
        let (mut resting, mut passing) = (Resting::default(), Passing::default());
        let mut calendar = Calendar::default();
        resting.begin(Kind::Sleep, 2, 0.0);
        let mut step = || passing.go_on(&mut resting, &mut calendar, &RestPace::default(), Loneliness::default());
        let steps: Vec<_> = (0..8).map(|_| step()).collect();
        let far = |deed: &RestDeed| *deed == RestDeed::LiveFar(3600.0);
        let hours: Vec<_> = steps.iter().map(|step| step.deeds.iter().any(far)).collect();
        assert_eq!(hours, [false, false, false, true, false, false, false, true]);
        assert!(steps[0].deeds.contains(&RestDeed::Heal(45.0)));
        assert_eq!(steps.iter().position(|step| step.is_over), Some(7));
        assert_eq!(step().deeds, []);
    }
}
