//! Asking for the values of an actor, and changing them.

use f4_core::formulas::body::{Bleedout, Derived, Fatigue, Radiation};
use f4_forms::{
    Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
};
use f4_world::ActorKey;

use super::{ActionCosts, Consequence, Known, Layer, Recovery, Traits, Values};
use crate::perks::Place;

/// The settings that the rules for values use.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tuning {
    /// How attributes make other values.
    pub derived: Derived,
    /// What radiation does to health.
    pub radiation: Radiation,
    /// What fatigue does to action points.
    pub fatigue: Fatigue,
    /// When somebody bleeds out.
    pub bleedout: Bleedout,
    /// How fast values come back.
    pub recovery: Recovery,
    /// Where damage ends.
    pub limits: Limits,
    /// What actions cost.
    pub costs: ActionCosts,
}

f4_core::settings::settings! {
    /// Where damage ends.
    pub struct Limits {
        /// Health at which people who cannot die fall down.
        least_essential_health: f32 = Game("fEssentialNPCMinimumHealth", -30.0),
        /// Seconds that a companion who has fallen down stays there after recovering.
        companion_down: f32 = Game("fEssentialCompanionDeathTime", 10.0),
        /// Condition of a limb at or below which it looks damaged.
        damaged_limb: i32 = Game("iPartialCrippleAV", 30),
    }
}

/// Whether somebody has fallen down for lack of health.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fall {
    /// No.
    #[default]
    Stands,
    /// Yes, and gets up again, as they cannot die.
    Essential,
    /// Yes, and bleeds out.
    BleedingOut,
}

/// How an actor is doing, as far as it matters for their values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// Whether this is the player.
    pub is_player: bool,
    /// The level.
    pub level: u16,
    /// Whether nobody, or only the player, can kill them.
    pub is_essential: bool,
    /// Whether they follow the player.
    pub is_companion: bool,
    /// Whether they have fallen down.
    pub fall: Fall,
    /// Whether they stay down until somebody helps them.
    pub needs_help: bool,
    /// Whether they lie down for a fixed time already.
    pub is_down_for_now: bool,
    /// Whether their kind never moves, so that they cannot fall down.
    pub is_immobile: bool,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether they fight against the player.
    pub fights_player: bool,
    /// Whether their race recovers health in a fight as fast as otherwise.
    pub recovers_in_combat: bool,
    /// Whether they get no bonus for recovering as somebody who cannot die. What sets this is not known.
    pub has_no_essential_bonus: bool,
    /// Whether they sprint on their own feet, or are the player and aim with a bow. Action points do not recover then.
    pub is_straining: bool,
    /// The health that somebody who bleeds out recovers in each second, or 0 if that is not known yet.
    pub bleedout_rate: f32,
    /// The health at which they fall down, if their record says so.
    pub bleedout_health: Option<i16>,
    /// The part of the health at which their class falls down, or 0 if it does not say.
    pub bleedout_part: f32,
    /// The part of the health below which their race is injured, or 0 if it never is.
    pub injured_part: f32,
    /// The weight of what they carry.
    pub carried: f32,
    /// How aggressive their record says they are.
    pub aggression: u8,
    /// The player cannot die. Only for the player, and not in the hardest difficulty.
    pub is_immortal: bool,
    /// Nothing harms the player. Only for the player, and not in the hardest difficulty.
    pub is_invulnerable: bool,
}

/// What other parts of the game know about the actor whose values are asked for.
pub trait Owner {
    /// How the actor is doing.
    fn state(&self) -> State;

    /// What their records say about a value. See [`Records::value`](super::Records::value).
    fn recorded(&self, value: Link<ActorValue>, traits: Traits) -> f32;

    /// What their race says about a value.
    fn of_race(&self, value: Link<ActorValue>) -> f32;

    /// How much what they wear protects them.
    fn armor_rating(&self) -> f32;

    /// What their perks make of a number at a place where the game asks them.
    fn ask_perks(&self, place: Place, number: f32) -> f32;

    /// Whether a value can change at all. The condition of a limb that is gone cannot.
    fn can_change(&self, value: Link<ActorValue>) -> bool;
}

/// What is the same for the values of all actors.
#[derive(Clone, Debug)]
pub struct Rules<'f> {
    forms: &'f Forms,
    /// The settings.
    pub tuning: Tuning,
    /// The conditions of limbs, which recover together.
    pub(super) conditions: Vec<Link<ActorValue>>,
}

impl<'f> Rules<'f> {
    /// The rules for the actor values of `forms`.
    pub fn new(forms: &'f Forms, tuning: Tuning) -> Self {
        let conditions = forms.actor_values.iter().filter(|value| value.data.kind == ActorValueKind::Condition);
        Self { forms, tuning, conditions: conditions.map(|value| Link::new(value.id)).collect() }
    }

    /// The values of one actor, to ask and to change. What follows from changes goes to the end of `consequences`.
    pub fn values<'a, O: Owner>(
        &'a self,
        values: &'a mut Values,
        owner: &'a O,
        consequences: &'a mut Vec<Consequence>,
    ) -> ActorValues<'a, O> {
        ActorValues { rules: self, values, owner, consequences }
    }

    /// How a value behaves. One that is in no plugin has no traits.
    pub fn traits(&self, value: Link<ActorValue>) -> Traits {
        Traits::from_bits_retain(self.forms.get(value).map_or(0, |form| form.data.flags))
    }

    /// What sort of value it is.
    pub(super) fn kind(&self, value: Link<ActorValue>) -> ActorValueKind {
        self.forms.get(value).map_or_else(ActorValueKind::default, |form| form.data.kind)
    }
}

/// The values of one actor, with all that is needed to ask and change them.
///
/// Asking needs `&mut`, because a base is worked out when somebody first asks for it and then stays the same, even if
/// what it came from changes, until something makes the game [forget](Self::forget_derived) it. Saves have those
/// bases, so it can be noticed.
#[derive(Debug)]
pub struct ActorValues<'a, O> {
    pub(super) rules: &'a Rules<'a>,
    pub(super) values: &'a mut Values,
    pub(super) owner: &'a O,
    pub(super) consequences: &'a mut Vec<Consequence>,
}

impl<O: Owner> ActorValues<'_, O> {
    /// What one uses up and gets back.
    const POOLS: [Known; 3] = [Known::Health, Known::ActionPoints, Known::Stamina];

    /// The value as it is now.
    pub fn now(&mut self, value: Link<ActorValue>) -> f32 {
        let base = self.base(value);
        let changes = self.values.changes(value).unwrap_or_default();
        self.limit_always(value, changes.sum() + base)
    }

    /// The value as it is now, within its limits, which many formulas want.
    pub fn limited(&mut self, value: Link<ActorValue>) -> f32 {
        let now = self.now(value);
        self.rules.traits(value).limit(now)
    }

    /// The value without effects and damage.
    pub fn permanent(&mut self, value: Link<ActorValue>) -> f32 {
        let permanent = self.unlimited_permanent(value);
        self.limit_always(value, permanent)
    }

    /// The value without anything that changed it.
    pub fn base(&mut self, value: Link<ActorValue>) -> f32 {
        let base = self.values.stored.base(value).unwrap_or_else(|| {
            let base = self.work_out_base(value);
            self.values.stored.set_base(value, base);
            base
        });
        self.limit_always(value, base)
    }

    /// What one layer adds to the value.
    pub fn change_of(&self, layer: Layer, value: Link<ActorValue>) -> f32 {
        self.values.change(layer, value)
    }

    /// The part of a value that is left after damage, or 1 if there is none to begin with.
    pub fn part_left(&mut self, value: Link<ActorValue>) -> f32 {
        let whole = self.permanent(value);
        if whole != 0.0 { self.now(value) / whole } else { 1.0 }
    }

    /// How large `amount` is, compared to the whole health.
    pub fn part_of_health(&mut self, amount: f32) -> f32 {
        let health = self.permanent(Known::Health.link());
        if health != 0.0 { amount / health } else { 1.0 }
    }

    /// Whether something took from a value, and it has not recovered yet.
    pub fn is_damaged(&mut self, value: Link<ActorValue>) -> bool {
        match self.values.is_damaged(value) {
            Some(is_damaged) => is_damaged,
            None => self.now(value) < self.permanent(value),
        }
    }

    /// Whether the limb with this condition is crippled, and that matters.
    pub fn is_crippled(&mut self, condition: Link<ActorValue>) -> bool {
        self.now(condition) <= 0.0 && self.now(Known::IgnoreCrippledLimbs.link()) == 0.0
    }

    /// Whether any of these limbs is crippled, and that matters.
    pub fn is_any_crippled(&mut self, conditions: impl IntoIterator<Item = Link<ActorValue>>) -> bool {
        self.now(Known::IgnoreCrippledLimbs.link()) <= 0.0
            && conditions.into_iter().any(|condition| self.now(condition) <= 0.0)
    }

    /// How many legs are crippled, for somebody without power armor.
    pub fn crippled_legs(&mut self) -> usize {
        let legs = [Known::LeftMobilityCondition, Known::RightMobilityCondition];
        legs.into_iter().filter(|leg| self.now(leg.link()) <= 0.0).count()
    }

    /// Adds to a layer of a value, and lets happen what follows from it.
    ///
    /// Damage is negative, unless harm makes the value larger. It never becomes more than what was taken: damage
    /// cannot be a bonus. `by` is who did it, if anybody.
    pub fn change(&mut self, layer: Layer, value: Link<ActorValue>, by_how_much: f32, by: Option<ActorKey>) {
        /// Less than this counts as nothing.
        const LEAST: f32 = 0.0001;

        if by_how_much == 0.0 && self.values.changes(value).is_none() {
            return;
        }
        let is_damage = layer == Layer::Damage;
        let added = if is_damage { self.allowed_damage(value, by_how_much) } else { by_how_much };
        let mut total = added + self.values.change(layer, value);
        let grows = self.rules.traits(value).contains(Traits::GROWS_WITH_HARM);
        let is_bonus = if grows { total < 0.0 } else { total > 0.0 };
        if is_damage && is_bonus || total.abs() <= LEAST {
            total = 0.0;
        }

        self.alter(value, by, |values| {
            let mut changes = values.changes(value).unwrap_or_default();
            let change = total - changes[layer];
            changes[layer] = total;
            values.set_changes(value, changes);
            change
        });
        if value == Known::Health.link() && added < 0.0 {
            self.consequences.push(Consequence::LostHealth { by, change: added });
        }
        if Values::place_apart(value).is_none() && self.values.changes(value).is_some_and(|now| now.is_nothing()) {
            self.values.stored.forget_changes(value);
        }
    }

    /// Gives back some of what damage took.
    pub fn restore(&mut self, value: Link<ActorValue>, amount: f32) {
        if amount > 0.0 && self.values.change(Layer::Damage, value) < 0.0 {
            self.change(Layer::Damage, value, amount, None);
        } else if self.rules.traits(value).contains(Traits::GROWS_WITH_HARM) {
            self.change(Layer::Damage, value, -amount.abs(), None);
        }
    }

    /// Gives the value another base.
    pub fn set_base(&mut self, value: Link<ActorValue>, base: f32) {
        self.alter(value, None, |values| {
            let old = values.stored.base(value).unwrap_or(0.0);
            values.stored.set_base(value, base);
            base - old
        });
    }

    /// Adds to the base of the value.
    pub fn change_base(&mut self, value: Link<ActorValue>, by_how_much: f32) {
        self.alter(value, None, |values| {
            let old = values.stored.base(value).unwrap_or(0.0);
            let base = old + by_how_much;
            values.stored.set_base(value, base);
            base - old
        });
    }

    /// Forgets all bases, as when somebody is made anew from their records.
    pub fn forget_bases(&mut self) {
        self.values.stored.forget_bases();
    }

    /// Forgets the bases that are worked out from other values, as when somebody gets another race.
    pub fn forget_derived(&mut self) {
        self.forget_bases_of(|value| Traits::from_bits_retain(value.flags).contains(Traits::DERIVED));
        self.check_pools();
    }

    /// Forgets what follows from the level, as when the level of somebody depends on that of the player.
    pub fn forget_skills(&mut self) {
        self.forget_bases_of(|value| value.kind == ActorValueKind::Skill);
        for value in Self::POOLS {
            self.values.stored.forget_base(value.link());
        }
        self.check_pools();
    }

    /// Notes whether health, action points and stamina have to recover, after they may have become more or less.
    fn check_pools(&mut self) {
        for value in Self::POOLS {
            self.check_damage(value.link());
        }
    }

    /// Forgets what perks change without being asked each time, after they have changed.
    pub fn forget_for_perks(&mut self) {
        self.values.stored.forget_base(Known::DamageResistance.link());
        self.consequences.extend([Consequence::Armor, Consequence::Speeds]);
    }

    fn forget_bases_of(&mut self, is_meant: impl Fn(&ActorValue) -> bool) {
        for form in &self.rules.forms.actor_values {
            if form.data.flags & ActorValue::DISABLED == 0 && is_meant(&form.data) {
                self.values.stored.forget_base(Link::new(form.id));
            }
        }
    }

    /// The value without effects and damage, and without limits for the sum.
    pub(super) fn unlimited_permanent(&mut self, value: Link<ActorValue>) -> f32 {
        let base = self.base(value);
        self.values.change(Layer::Permanent, value) + base
    }

    fn limit_always(&self, value: Link<ActorValue>, number: f32) -> f32 {
        let traits = self.rules.traits(value);
        if traits.contains(Traits::ALWAYS_LIMITED) { traits.limit(number) } else { number }
    }

    fn work_out_base(&mut self, value: Link<ActorValue>) -> f32 {
        let traits = self.rules.traits(value);
        let recorded = self.owner.recorded(value, traits);
        let start = if traits.contains(Traits::STARTS_AT_0) {
            0.0
        } else if traits.contains(Traits::STARTS_AT_1) {
            1.0
        } else if traits.contains(Traits::STARTS_AT_100) {
            100.0
        } else if traits.contains(Traits::STARTS_AT_DEFAULT) {
            self.rules.forms.get(value).map_or(0.0, |form| form.data.default)
        } else if traits.contains(Traits::DERIVED) || self.owner.state().is_player {
            self.derive(value)
        } else {
            0.0
        };
        start + recorded
    }

    /// What follows from other values, before what the records add.
    fn derive(&mut self, value: Link<ActorValue>) -> f32 {
        let Tuning { derived, radiation, fatigue, .. } = self.rules.tuning;
        match Known::of(value) {
            Some(Known::Health) => {
                let State { is_player, level, .. } = self.owner.state();
                if !is_player {
                    return 0.0;
                }
                let endurance = Known::Endurance.link();
                let permanent = self.permanent(endurance);
                derived.player_health(self.rules.traits(endurance).limit(permanent), level)
            }
            Some(Known::ActionPoints) => derived.action_points(self.limited(Known::Agility.link())),
            Some(Known::CarryWeight) => derived.carry_weight(self.limited(Known::Strength.link())),
            Some(Known::MeleeDamage) => self.now(Known::Strength.link()) * derived.melee_damage,
            Some(Known::UnarmedDamage) => self.now(Known::Strength.link()) * derived.unarmed_damage,
            Some(Known::VoiceRate) => derived.voice_rate,
            Some(Known::BowSpeedBonus) => derived.bow_speed_bonus,
            Some(Known::DamageResistance) => self.owner.armor_rating(),
            Some(Known::RadHealthMax) => {
                let health = self.permanent(Known::Health.link());
                let rads = self.now(Known::Rads.link());
                radiation.health(health, self.owner.ask_perks(Place::RADS_FOR_HEALTH, rads))
            }
            Some(Known::FatigueActionPointsMax) => {
                let action_points = Known::ActionPoints.link();
                let permanent = self.permanent(action_points);
                let full = self.values.change(Layer::Temporary, action_points) + permanent;
                let tired = self.now(Known::Fatigue.link());
                fatigue.action_points(full, self.owner.ask_perks(Place::FATIGUE_FOR_ACTION_POINTS, tired))
            }
            _ => 0.0,
        }
    }

    /// Makes a change, and lets happen what follows from it. `make` gives how much it changed the value by.
    fn alter(&mut self, value: Link<ActorValue>, by: Option<ActorKey>, make: impl FnOnce(&mut Values) -> f32) {
        if !self.owner.can_change(value) {
            return;
        }
        let before = self.now(value);
        let change = make(self.values);
        for dependent in Known::of(value).map_or(&[][..], Known::dependents) {
            self.values.stored.forget_base(dependent.link());
        }
        // Also false for what is not a number, which strange settings can give.
        if change.abs() > 0.0 {
            self.react(value, before, change, by);
        }
    }

    /// How much of a change of the damage may happen.
    fn allowed_damage(&mut self, value: Link<ActorValue>, change: f32) -> f32 {
        let state = self.owner.state();
        let health = Known::Health.link();
        let traits = self.rules.traits(value);
        let mut change = change;
        if state.is_immortal && value == health && change < 0.0 && self.now(health) + change <= 0.0 {
            change = 0.0;
        }
        if state.is_invulnerable && traits.contains(Traits::SAFE_WITH_CHEAT) && change < 0.0 {
            change = 0.0;
        }

        let mut allowed = change;
        if change < 0.0 && traits.contains(Traits::DAMAGE_ENDS_AT_0) {
            allowed = self.at_most_all(value, change);
        }
        if change < 0.0 && value == health && state.is_essential {
            allowed = self.not_deadly(allowed, change);
        }
        if change > 0.0 {
            let most = match Known::of(value) {
                Some(Known::Health) => Some(Known::RadHealthMax),
                Some(Known::ActionPoints) => Some(Known::FatigueActionPointsMax),
                _ => None,
            };
            if let Some(most) = most {
                let now = self.now(value);
                let most = self.now(most.link());
                if now + allowed > most {
                    allowed = most - now;
                }
            }
        }
        allowed
    }

    /// Damage that does not take more than there is.
    fn at_most_all(&mut self, value: Link<ActorValue>, change: f32) -> f32 {
        let undamaged = self.values.change(Layer::Temporary, value) + self.permanent(value);
        let available = self.values.change(Layer::Damage, value) + undamaged;
        let keeps_1 = self.rules.traits(value).contains(Traits::AT_LEAST_1);
        if available < -change {
            if keeps_1 { -available + 1.0 } else { -available }
        } else if keeps_1 && available + change < 1.0 {
            // The original adds what would be left, where taking 1 less than that is meant. So the damage is too small
            // or too large by up to 1.
            change + (available + change)
        } else {
            change
        }
    }

    /// Damage to the health of somebody who cannot die. They fall down instead. `allowed` is what other limits left
    /// of `change`.
    fn not_deadly(&mut self, allowed: f32, change: f32) -> f32 {
        /// Damage that one does not see, but that still counts as a hit.
        const ALMOST_NOTHING: f32 = -0.001;

        let least = self.rules.tuning.limits.least_essential_health;
        let health = self.now(Known::Health.link());
        if health + change >= least {
            return allowed;
        }
        if health > least {
            return -(health - least);
        }
        let State { is_in_combat, is_player, is_immobile, needs_help, is_down_for_now, .. } = self.owner.state();
        if is_in_combat || is_player || is_immobile || needs_help || is_down_for_now {
            return ALMOST_NOTHING;
        }
        self.consequences.push(Consequence::FallsDown);
        0.0
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Forms, Link, actor_value::ActorValue};

    use super::{Owner, Rules, State, Tuning};
    use crate::{
        perks::Place,
        values::{Consequence, Delays, Known, Layer, Traits, Values},
    };

    /// Somebody whose records say the same about some values, and nothing about all others.
    struct Somebody {
        state: State,
        recorded: &'static [(Known, f32)],
    }

    impl Owner for Somebody {
        fn state(&self) -> State {
            self.state
        }

        fn recorded(&self, value: Link<ActorValue>, _: Traits) -> f32 {
            self.recorded.iter().find(|(known, _)| known.link() == value).map_or(0.0, |&(_, number)| number)
        }

        fn of_race(&self, _: Link<ActorValue>) -> f32 {
            0.0
        }

        fn armor_rating(&self) -> f32 {
            0.0
        }

        fn ask_perks(&self, _: Place, number: f32) -> f32 {
            number
        }

        fn can_change(&self, _: Link<ActorValue>) -> bool {
            true
        }
    }

    #[test]
    fn health_follows_endurance_and_comes_back() {
        let forms = Forms::default();
        let rules = Rules::new(&forms, Tuning::default());
        let state = State { is_player: true, level: 1, ..State::default() };
        let player = Somebody { state, recorded: &[(Known::Endurance, 5.0)] };
        let (mut values, mut consequences) = (Values::default(), Vec::new());
        let mut asked = rules.values(&mut values, &player, &mut consequences);
        let health = Known::Health.link();
        assert_eq!((asked.now(Known::Endurance.link()), asked.now(health)), (5.0, 50.0));

        asked.change(Layer::Damage, health, -20.0, None);
        assert_eq!((asked.now(health), asked.permanent(health), asked.part_left(health)), (30.0, 50.0, 0.6));
        assert!(asked.is_damaged(health));
        // More endurance gives more health, and the damage stays.
        asked.change(Layer::Temporary, Known::Endurance.link(), 1.0, None);
        assert_eq!(asked.now(health), 30.0);
        asked.change(Layer::Permanent, Known::Endurance.link(), 1.0, None);
        assert_eq!(asked.now(health), 40.0);
        asked.restore(health, 100.0);
        assert_eq!((asked.now(health), asked.is_damaged(health)), (60.0, false));
        assert!(consequences.contains(&Consequence::LostHealth { by: None, change: -20.0 }));
        assert!(consequences.contains(&Consequence::PlayerHealth(0.6)));
    }

    #[test]
    fn new_perks_change_what_armor_protects_from() {
        let forms = Forms::default();
        let rules = Rules::new(&forms, Tuning::default());
        let somebody = Somebody { state: State::default(), recorded: &[] };
        let resistance = Known::DamageResistance.link();
        let (mut values, mut consequences) = (Values::default(), Vec::new());
        // What an armor gave before.
        values.stored.set_base(resistance, 40.0);
        let mut asked = rules.values(&mut values, &somebody, &mut consequences);
        assert_eq!(asked.now(resistance), 40.0);
        asked.forget_for_perks();
        assert_eq!(asked.now(resistance), 0.0);
        assert_eq!(consequences, [Consequence::Armor, Consequence::Speeds]);
    }

    #[test]
    fn who_cannot_die_falls_down_and_recovers() {
        let forms = Forms::default();
        let rules = Rules::new(&forms, Tuning::default());
        let state = State { is_essential: true, ..State::default() };
        let companion = Somebody { state, recorded: &[(Known::Health, 100.0)] };
        let health = Known::Health.link();
        let (mut values, mut consequences) =
            (Values { delays: Some(Delays::default()), ..Values::default() }, Vec::new());
        let mut asked = rules.values(&mut values, &companion, &mut consequences);
        asked.change(Layer::Damage, health, -50.0, None);
        // Health waits for a second, and then 5 points come back in each.
        asked.recover(0.5);
        assert_eq!(asked.now(health), 50.0);
        asked.recover(0.5);
        assert_eq!(asked.now(health), 52.5);

        asked.change(Layer::Damage, health, -1000.0, None);
        assert_eq!(asked.now(health), -30.0);
        assert!(!asked.consequences.contains(&Consequence::FallsDown));
        asked.change(Layer::Damage, health, -1000.0, None);
        assert_eq!(asked.now(health), -30.0);
        assert!(consequences.contains(&Consequence::FallsDown));
    }
}
