//! Health, action points and other values that people have from class, level and race.

use f4_core::{name::Name, settings::settings};

use crate::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    cast::{lowest_bytes, whole},
    class::Properties,
    person::{Behavior, Person, PersonStats},
};

settings! {
    /// How fast people become stronger.
    pub struct VitalSettings {
        /// The health that the player gets with each level.
        player_health_per_level: f32 = Game("fPCHealthLevelBonus", 5.0),
        /// The health that others get with each level.
        health_per_level: f32 = Game("fNPCHealthLevelBonus", 5.0),
        /// The points for each level that the class divides between health and action points.
        points_per_level: i32 = Game("iAVDhmsLevelUp", 10),
    }
}

/// The number of the person who is the player.
const PLAYER: FormId = FormId(7);

/// Health and action points that follow from class, level and race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vitals {
    /// The health.
    pub health: i16,
    /// The action points.
    pub action_points: i16,
}

/// The actor values that the game itself knows by name here.
#[derive(Clone, Copy, Debug)]
pub struct KnownValues {
    health: Option<Link<ActorValue>>,
    action_points: Option<Link<ActorValue>>,
    aggression: Option<Link<ActorValue>>,
    confidence: Option<Link<ActorValue>>,
    energy: Option<Link<ActorValue>>,
    morality: Option<Link<ActorValue>>,
    assistance: Option<Link<ActorValue>>,
}

impl KnownValues {
    /// Looks for them among all forms.
    pub fn new(forms: &Forms) -> Self {
        let find = |name| forms.named(Name::new(name)).map(Link::new);
        Self {
            health: find("Health"),
            action_points: find("ActionPoints"),
            aggression: find("Aggression"),
            confidence: find("Confidence"),
            energy: find("Energy"),
            morality: find("Morality"),
            assistance: find("Assistance"),
        }
    }

    /// What somebody has of a value without anything that changes it later, such as armor or perks.
    ///
    /// That is what the person, the race and the class have together. Whoever has
    /// [automatic stats](PersonStats::HAS_AUTOMATIC_STATS) has the `health` and `action_points` of [`PersonStats`].
    pub fn base_value(&self, person: &Person, value: Link<ActorValue>, forms: &Forms) -> f32 {
        let PersonStats { flags, health, action_points, .. } = person.stats;
        let is_automatic = forms.get(value).is_some_and(|value| value.data.flags & ActorValue::IS_AUTOMATIC != 0);
        let value = Some(value);
        if flags & PersonStats::HAS_AUTOMATIC_STATS != 0 && is_automatic {
            return match value {
                value if value == self.health => health.into(),
                value if value == self.action_points => action_points.into(),
                _ => 0.0,
            };
        }
        let Behavior { aggression, confidence, energy, morality, assistance, .. } = person.behavior;
        let of_behavior = [
            (self.aggression, aggression),
            (self.assistance, assistance),
            (self.confidence, confidence),
            (self.energy, energy),
            (self.morality, morality),
        ];
        let own = match of_behavior.into_iter().find(|(known, _)| *known == value) {
            Some((_, number)) => number.into(),
            None => person.properties.of(value),
        };
        let race = person.race.and_then(|race| forms.get(race));
        let class = person.class.and_then(|class| forms.get(class));
        own + race.map_or(0.0, |race| race.data.properties.of(value))
            + class.map_or(0.0, |class| class.data.properties.of(value))
    }

    /// The health and the action points that somebody has at a level.
    ///
    /// Nothing if the person [has own ones](PersonStats::HAS_AUTOMATIC_STATS), or no class or race.
    pub fn vitals(&self, person: &Form<Person>, level: u16, settings: &VitalSettings, forms: &Forms) -> Option<Vitals> {
        if person.data.stats.flags & PersonStats::HAS_AUTOMATIC_STATS == 0 {
            return None;
        }
        let race = &forms.get(person.data.race?)?.data.properties;
        let class = &forms.get(person.data.class?)?.data.properties;
        let gained_levels = i32::from(level) - 1;
        let per_level = if person.id == PLAYER { settings.player_health_per_level } else { settings.health_per_level };
        let at_start = |value| {
            let [own, of_race] = [&person.data.properties, race].map(|values| whole(values.of(value)) as i16);
            own.wrapping_add(of_race)
        };
        let mut vitals = Vitals { health: at_start(self.health), action_points: at_start(self.action_points) };
        vitals.health = vitals.health.wrapping_add(whole(gained_levels as f32 * per_level) as i16);

        let [health_weight, points_weight] =
            [self.health, self.action_points].map(|value| lowest_bytes(class.of(value)).cast_signed());
        let points = gained_levels.wrapping_mul(settings.points_per_level);
        let [health, action_points] = divide(points, [health_weight, points_weight]);
        vitals.health = vitals.health.wrapping_add(health);
        vitals.action_points = vitals.action_points.wrapping_add(action_points);
        Some(vitals)
    }
}

impl ActorValue {
    /// The flag of a value that follows from class and level for people with
    /// [automatic stats](PersonStats::HAS_AUTOMATIC_STATS).
    const IS_AUTOMATIC: u32 = 1 << 16;
}

impl Properties {
    /// How much there is of a value.
    fn of(&self, value: Option<Link<ActorValue>>) -> f32 {
        self.0.iter().find(|(other, _)| Some(*other) == value).map_or(0.0, |(_, number)| *number)
    }
}

/// Divides points between health and action points by what a class gives to each.
///
/// What is left after the division goes to both in turns, as often as the class has points for each.
fn divide(points: i32, weights: [i32; 2]) -> [i16; 2] {
    let sum = weights[0].wrapping_add(weights[1]);
    if points <= 0 || sum <= 0 {
        return [0; 2];
    }
    let per_weight = whole((points as f32 / sum as f32).floor());
    // The original only keeps the lowest bytes.
    let mut shares = weights.map(|weight| weight.wrapping_mul(per_weight).max(0) as i16);
    let mut left = points.wrapping_sub(per_weight.wrapping_mul(sum));
    let mut weights = weights;
    // The greater one is first, and action points are if both are the same.
    let order = if weights[1] >= weights[0] { [1, 0] } else { [0, 1] };
    while left > 0 && weights.iter().any(|weight| *weight > 0) {
        for place in order {
            if left > 0 && weights[place] > 0 {
                shares[place] = shares[place].wrapping_add(1);
                weights[place] -= 1;
                left -= 1;
            }
        }
    }
    shares
}
