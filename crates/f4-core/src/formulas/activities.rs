//! What people do all day.

use crate::{random::Random, settings::settings};

/// What people in a sandbox do at certain times of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Routine {
    /// Sleeping.
    Sleep,
    /// The first meal.
    Breakfast,
    /// The second meal.
    Lunch,
    /// The third meal.
    Dinner,
}

/// When somebody does something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appointment {
    /// Hour of the day.
    pub start: f32,
    /// How many hours it takes.
    pub duration: f32,
}

settings! {
    /// When people sleep and eat, in hours.
    pub struct DailyRoutine {
        /// Earliest start of sleep.
        sleep_start_min: f32 = Game("fSandboxSleepStartMin", 19.0),
        /// Latest start of sleep, which may be after midnight.
        sleep_start_max: f32 = Game("fSandboxSleepStartMax", 1.0),
        /// Shortest sleep.
        sleep_duration_min: f32 = Game("fSandboxSleepDurationMin", 6.0),
        /// Longest sleep.
        sleep_duration_max: f32 = Game("fSandboxSleepDurationMax", 10.0),
        /// Earliest breakfast.
        breakfast_min: f32 = Game("fSandboxBreakfastMin", 6.0),
        /// Latest breakfast.
        breakfast_max: f32 = Game("fSandboxBreakfastMax", 9.0),
        /// Earliest lunch.
        lunch_min: f32 = Game("fSandboxLunchMin", 11.5),
        /// Latest lunch.
        lunch_max: f32 = Game("fSandboxLunchMax", 12.5),
        /// Earliest dinner.
        dinner_min: f32 = Game("fSandboxDinnerMin", 18.0),
        /// Latest dinner.
        dinner_max: f32 = Game("fSandboxDinnerMax", 19.0),
        /// Shortest meal.
        meal_duration_min: f32 = Game("fSandboxMealDurationMin", 0.1),
        /// Longest meal.
        meal_duration_max: f32 = Game("fSandboxMealDurationMax", 0.25),
    }
}

impl DailyRoutine {
    /// Picks a time for `routine`.
    pub fn plan(&self, routine: Routine, random: &mut Random) -> Appointment {
        let meal = [self.meal_duration_min, self.meal_duration_max];
        let ([earliest, latest], [shortest, longest]) = match routine {
            Routine::Sleep => {
                ([self.sleep_start_min, self.sleep_start_max], [self.sleep_duration_min, self.sleep_duration_max])
            }
            Routine::Breakfast => ([self.breakfast_min, self.breakfast_max], meal),
            Routine::Lunch => ([self.lunch_min, self.lunch_max], meal),
            Routine::Dinner => ([self.dinner_min, self.dinner_max], meal),
        };
        let latest = if earliest > latest { latest + 24.0 } else { latest };
        let start = random.between(earliest, latest);
        let start = if start - 24.0 >= 0.0 { start - 24.0 } else { start };
        Appointment { start, duration: random.between(shortest, longest) }
    }
}

/// What people in a sandbox pass the time with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pastime {
    /// Sitting.
    Sitting,
    /// Sleeping.
    Sleeping,
    /// Eating while standing.
    EatStanding,
    /// Eating while sitting.
    EatSitting,
    /// Walking around.
    Wandering,
    /// Something at a marked place.
    IdleMarker,
    /// Using furniture.
    Furniture,
}

settings! {
    /// How long people keep doing something, in hours.
    pub struct Pastimes {
        /// Factor for all of them.
        base: f32 = Game("fSandboxDurationBase", 0.02),
        /// By how much the time may differ, as part of it.
        range: f32 = Game("fSandboxDurationRangeMult", 0.25),
        /// Factor for the influence of energy.
        energy: f32 = Game("fSandboxEnergyMult", 0.05),
        /// Factor for sitting.
        sitting: f32 = Game("fSandboxDurationMultSitting", 2.0),
        /// Factor for sleeping.
        sleeping: f32 = Game("fSandboxDurationMultSleeping", 2.0),
        /// Factor for eating while standing.
        eat_standing: f32 = Game("fSandboxDurationMultEatStanding", 0.75),
        /// Factor for eating while sitting.
        eat_sitting: f32 = Game("fSandboxDurationMultEatSitting", 0.75),
        /// Factor for walking around.
        wandering: f32 = Game("fSandboxDurationMultWandering", 0.5),
        /// Factor for marked places.
        idle_marker: f32 = Game("fSandboxDurationMultIdleMarker", 1.0),
        /// Factor for furniture.
        furniture: f32 = Game("fSandboxDurationMultFurniture", 2.0),
        /// Influence of energy on sitting.
        sitting_energy: f32 = Game("fSandboxEnergyMultSitting", -0.1),
        /// Influence of energy on sleeping.
        sleeping_energy: f32 = Game("fSandboxEnergyMultSleeping", -0.1),
        /// Influence of energy on eating while standing.
        eat_standing_energy: f32 = Game("fSandboxEnergyMultEatStanding", -0.05),
        /// Influence of energy on eating while sitting.
        eat_sitting_energy: f32 = Game("fSandboxEnergyMultEatSitting", -0.05),
        /// Influence of energy on walking around.
        wandering_energy: f32 = Game("fSandboxEnergyMultWandering", 0.2),
        /// Influence of energy on marked places.
        idle_marker_energy: f32 = Game("fSandboxEnergyMultIdleMarker", 0.05),
        /// Influence of energy on furniture.
        furniture_energy: f32 = Game("fSandboxEnergyMultFurniture", -0.1),
    }
}

impl Pastimes {
    /// Picks how long somebody with `energy` keeps doing `what`.
    pub fn duration(&self, what: Pastime, energy: f32, random: &mut Random) -> f32 {
        let (factor, influence) = match what {
            Pastime::Sitting => (self.sitting, self.sitting_energy),
            Pastime::Sleeping => (self.sleeping, self.sleeping_energy),
            Pastime::EatStanding => (self.eat_standing, self.eat_standing_energy),
            Pastime::EatSitting => (self.eat_sitting, self.eat_sitting_energy),
            Pastime::Wandering => (self.wandering, self.wandering_energy),
            Pastime::IdleMarker => (self.idle_marker, self.idle_marker_energy),
            Pastime::Furniture => (self.furniture, self.furniture_energy),
        };
        let duration = (self.energy * influence * energy + 1.0) * (self.base * factor);
        random.between((1.0 - self.range) * duration, (self.range + 1.0) * duration)
    }
}

settings! {
    /// Pauses of people who walk around.
    pub struct Wandering {
        /// Twice the longest pause in seconds, for somebody without energy.
        max_time: f32 = Game("fAIMaxWanderTime", 100.0),
        /// What each point of energy takes off it.
        energy_factor: f32 = Game("fAIEngergyLevelMult", 1.0),
        /// What any energy takes off it.
        energy_base: f32 = Game("fAIEnergyLevelBase", 0.0),
    }
}

impl Wandering {
    /// Picks the seconds until somebody with `energy` walks on.
    pub fn pause(&self, energy: i32, random: &mut Random) -> f32 {
        random.between(0.0, (self.max_time - (energy as f32 * self.energy_factor + self.energy_base)) * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::{DailyRoutine, Routine};
    use crate::random::Random;

    #[test]
    fn sleep_starts_around_midnight() {
        let mut random = Random::new(1);
        for _ in 0..100 {
            let sleep = DailyRoutine::default().plan(Routine::Sleep, &mut random);
            assert!((19.0..24.0).contains(&sleep.start) || (0.0..1.0).contains(&sleep.start), "{sleep:?}");
            assert!((6.0..10.0).contains(&sleep.duration), "{sleep:?}");
        }
    }
}
