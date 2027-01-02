//! What the player plans in the menu: shots at parts of targets, what they cost, and taking them back.

use f4_ai::{perks::Place, values::Action};
use f4_core::{random::Random, settings::settings};
use f4_forms::equipment::{Weapon, WeaponKind};
use f4_world::ReferenceKey;

use super::{
    chance::strikes,
    command::{Aim, Command, Deed, State},
};

settings! {
    /// How many shots one action has.
    pub struct PlanSettings {
        /// Of weapons that fire on and on.
        burst: u32 = Ini("uVATSNumAutoShots:VATS", 3),
        /// Of those with the keyword for long bursts.
        long_burst: u32 = Ini("uVATSNumLongBurstShots:VATS", 10),
        /// Of weapons that strike on and on.
        blows: u32 = Ini("uVATSNumAutoMeleeHits:VATS", 7),
        /// Which part of a long burst is only for show, from 0 to 1.
        fake_part: f32 = Ini("fVATSLongBurstFakeShotFreq:VATS", 0.5),
        /// How far one can strike.
        reach: f32 = Game("fVATSMeleeMaxDistance", 400.0),
        /// How much farther a target may be until what was planned for it is taken back.
        reach_margin: f32 = Game("fVATSMeleeValidDistExtension", 200.0),
        /// How much longer than the reach the way to a target may be.
        way_factor: f32 = Game("fVATSMeleeMaxDistancePathMult", 1.5),
    }
}

/// Places where perks change what is planned.
pub mod places {
    use super::Place;

    /// What an attack costs in action points.
    pub const COST: Place = Place(0x4f);
    /// What each attack at the same limb adds to the chance of the next one, in percent.
    pub const CHANCE_FOR_SAME_LIMB: Place = Place(0x6d);
    /// What a dog that holds the target adds to the chance, in percent.
    pub const CHANCE_FOR_HELD: Place = Place(0x6f);
    /// Factor for the damage of further attacks at the same limb.
    pub const DAMAGE_FOR_SAME_LIMB: Place = Place(0x87);
    /// Factor for the damage to the second, the third, and all further targets.
    pub const DAMAGE_FOR_TARGETS: [Place; 3] = [Place(0x94), Place(0x95), Place(0x96)];
    /// From which target on all hits are critical.
    pub const CRITICAL_FROM_TARGET: Place = Place(0x72);
    /// How far one can strike.
    pub const REACH: Place = Place(0x97);
    /// Factor for the damage of a blow from as far as one can strike.
    pub const DAMAGE_FROM_AFAR: Place = Place(0x98);
    /// From which distance on that begins to count.
    pub const AFAR: Place = Place(0x99);
}

/// At most so many actions can wait.
pub const MOST_ACTIONS: usize = 16;

/// What the player has to attack with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arsenal {
    /// The weapon. Nothing stands for bare hands.
    pub weapon: Option<Arm>,
    /// How many bullets the player has. Nothing if nothing is loaded into the weapon.
    pub bullets: Option<u32>,
    /// How many of them are in the weapon.
    pub loaded: u32,
    /// What one action costs, after [perks](places::COST).
    pub cost: f32,
    /// What loading costs.
    pub reload_cost: f32,
    /// How many action points the player has.
    pub action_points: f32,
}

/// A weapon, as far as it matters for planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm {
    /// Its [flags](f4_forms::equipment::WeaponStats::flags).
    pub flags: u32,
    /// Its kind.
    pub kind: Option<WeaponKind>,
    /// How many bullets it holds.
    pub capacity: u16,
    /// Whether it has the keyword for long bursts.
    pub has_long_bursts: bool,
}

impl Arm {
    /// The flag of a weapon for which each shot is loaded by itself.
    const LOADS_EACH_SHOT: u32 = 1 << 3;

    fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// How many bullets fit into it at once.
    fn room(&self) -> u32 {
        if self.is(Self::LOADS_EACH_SHOT) { 1 } else { self.capacity.into() }
    }
}

/// What the player aims at now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// At whom or what.
    pub target: ReferenceKey,
    /// At which part, by its kind. Nothing stands for the whole of a thing.
    pub part: Option<u8>,
    /// The chance to hit, from 0 to 1.
    pub chance: f32,
}

/// Why nothing was planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// There are as many actions as fit.
    Full,
    /// The player has no bullets left.
    NoBullets,
    /// They cannot hit it at all.
    NoChance,
    /// They do not have enough action points.
    TooExpensive,
}

/// Something that is planned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// What the player does.
    pub action: Action,
    /// At whom or what.
    pub target: ReferenceKey,
    /// At which part.
    pub part: Option<u8>,
    /// How many shots or blows.
    pub shots: u32,
    /// How many bullets are in the weapon before.
    pub loaded: u32,
    /// What it costs.
    pub cost: f32,
    /// The chance to hit.
    pub chance: f32,
    /// Whether it will hit: the dice are thrown at once.
    pub hits: bool,
    /// Factor for the damage.
    pub damage_factor: f32,
    /// Whether it is a critical hit without any charge, by a perk.
    pub is_critical: bool,
}

/// One press of the button: an attack, with loading in the middle of it if that is needed.
pub type Group = Vec<Step>;

/// All that is planned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    groups: Vec<Group>,
}

/// How many bullets are left after what was planned.
struct Forecast {
    cost: f32,
    used: i64,
    loaded: i64,
}

impl PlanSettings {
    /// How many shots or blows one action has.
    pub fn shots_of(&self, weapon: Option<&Arm>) -> u32 {
        match weapon {
            None => 0,
            Some(arm) if !arm.is(Weapon::IS_AUTOMATIC) => 1,
            Some(arm) if strikes(arm.kind) => self.blows,
            Some(arm) if arm.has_long_bursts => self.long_burst,
            Some(_) => self.burst,
        }
    }

    /// Which part of the shots of an action is only for show.
    fn fake_part(&self, shots: u8) -> f32 {
        if u32::from(shots) == self.long_burst { self.fake_part } else { 0.0 }
    }
}

impl Plan {
    /// All groups, the first one first.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// All steps, the first one first.
    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.groups.iter().flatten()
    }

    /// What all of it costs.
    pub fn cost(&self) -> f32 {
        self.steps().map(|step| step.cost).sum()
    }

    fn forecast(&self, arsenal: &Arsenal) -> Forecast {
        let bullets = arsenal.bullets();
        let room = arsenal.weapon.map_or(0, |weapon| weapon.room().into());
        let is_emptied = arsenal.weapon.is_some_and(|weapon| weapon.is(Arm::LOADS_EACH_SHOT));
        let mut forecast = Forecast { cost: 0.0, used: 0, loaded: arsenal.loaded.into() };
        for step in self.steps() {
            forecast.cost += step.cost;
            if step.action == Action::Reload {
                forecast.loaded += (bullets - forecast.used).clamp(0, room);
            } else {
                let left = forecast.loaded - i64::from(step.shots);
                forecast.loaded = if is_emptied { 0 } else { left.max(0) };
                forecast.used += i64::from(step.shots);
            }
        }
        forecast
    }

    /// Plans an attack. If there are not enough bullets in the weapon, the player loads it in between.
    ///
    /// # Errors
    ///
    /// If the player cannot do it. Then nothing is planned.
    pub fn add(
        &mut self,
        settings: &PlanSettings,
        arsenal: &Arsenal,
        wish: &Wish,
        random: &mut Random,
    ) -> Result<(), Refusal> {
        if self.groups.len() >= MOST_ACTIONS {
            return Err(Refusal::Full);
        }
        let Forecast { cost: mut planned, mut used, mut loaded } = self.forecast(arsenal);
        let (weapon, bullets) = (arsenal.weapon, arsenal.bullets());
        let is_blow = strikes(weapon.and_then(|weapon| weapon.kind));
        let has_bullets = match (weapon, arsenal.bullets) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some(_), Some(_)) if bullets > used => true,
            (Some(_), _) => is_blow,
        };
        if !has_bullets {
            return Err(Refusal::NoBullets);
        }
        if wish.chance <= 0.0 {
            return Err(Refusal::NoChance);
        }
        let kind = weapon.and_then(|weapon| weapon.kind).unwrap_or(WeaponKind::HandToHand);
        let full = i64::from(settings.shots_of(weapon.as_ref()));
        let cost = arsenal.cost / if full > 0 { full as f32 } else { 1.0 };
        let mut shots = match weapon {
            _ if arsenal.bullets.is_some() => (bullets - used).clamp(0, full),
            Some(weapon) if is_blow && weapon.is(Weapon::IS_AUTOMATIC) => full,
            _ => 1,
        };

        let mut group = Group::new();
        let mut add = |action, shots: i64, loaded: i64, cost| {
            let attacks = action != Action::Reload;
            group.push(Step {
                action,
                target: wish.target,
                part: wish.part.filter(|_| attacks),
                shots: shots as u32,
                loaded: loaded as u32,
                cost,
                chance: if attacks { wish.chance } else { 0.0 },
                hits: attacks && random.unit() <= wish.chance,
                damage_factor: 1.0,
                is_critical: false,
            });
        };
        let attack = Action::attack(kind);
        if !is_blow && shots > loaded {
            let first = loaded as f32 * cost;
            let whole = (shots - loaded) as f32 * cost + (first + planned + arsenal.reload_cost);
            if whole > arsenal.action_points {
                return Err(Refusal::TooExpensive);
            }
            if loaded > 0 {
                add(attack, loaded, loaded, first);
                used += loaded;
                shots -= loaded;
                loaded = 0;
                planned += first;
            }
            if bullets > used {
                planned += arsenal.reload_cost;
                add(Action::Reload, 0, 0, arsenal.reload_cost);
                let room = weapon.map_or(0, |weapon| weapon.room().into());
                loaded = room.clamp(0, (bullets - used).max(0));
            }
        }
        let rest = shots as f32 * cost;
        if rest + planned > arsenal.action_points {
            return Err(Refusal::TooExpensive);
        }
        add(attack, shots, loaded, rest);
        self.groups.push(group);
        Ok(())
    }

    /// Takes the last group back.
    pub fn take_back(&mut self) -> Option<Group> {
        self.groups.pop()
    }

    /// Takes back what is about targets that are gone. `is_there` says which are not. With a `reach`, those who are
    /// farther away are out of it: `distance` says how far. Gives whether anything was taken back, and whether the player
    /// has to be told that somebody is too far away.
    pub fn check(
        &mut self,
        is_there: impl Fn(ReferenceKey) -> bool,
        reach: Option<f32>,
        distance: impl Fn(ReferenceKey) -> f32,
    ) -> [bool; 2] {
        let before = self.groups.len();
        let mut is_too_far = false;
        self.groups.retain(|group| {
            let Some(first) = group.first().filter(|first| is_there(first.target)) else { return false };
            let is_near = reach.is_none_or(|reach| distance(first.target) <= reach);
            is_too_far |= !is_near;
            is_near
        });
        [self.groups.len() != before, is_too_far]
    }

    /// How many attacks in a row wait for the same limb of a target.
    pub fn attacks_in_a_row(&self, target: ReferenceKey, part: Option<u8>) -> u32 {
        let mut count = 0;
        for group in &self.groups {
            for step in group.iter().filter(|step| step.action.is_attack() && step.target == target) {
                if step.part == part {
                    count += 1;
                    break;
                }
                count = 0;
            }
        }
        count
    }

    /// The chance for a limb with all that helps: how often the player has planned to hit it before, and a dog that
    /// holds the target. `chance` is what [`ChanceSettings::of`](super::chance::ChanceSettings::of) says, and `perks`
    /// what perks make of 0 at a place.
    pub fn whole_chance(&self, chance: f32, wish: &Wish, is_held: bool, perks: impl Fn(Place) -> f32) -> f32 {
        let bonus = |place| perks(place).max(0.0) * 0.01;
        let mut help = if is_held { bonus(places::CHANCE_FOR_HELD) } else { 0.0 };
        let count = self.attacks_in_a_row(wish.target, wish.part);
        if count > 0 {
            help += bonus(places::CHANCE_FOR_SAME_LIMB) * count as f32;
        }
        (chance + help).clamp(0.0, 1.0)
    }

    /// Works out how much damage each attack does: perks help against the same limb, and against more than one target.
    /// `distance` says how far somebody is from the player, for blows.
    pub fn strengthen(&mut self, boosts: &Boosts, distance: impl Fn(ReferenceKey) -> f32) {
        let mut limbs: Vec<(ReferenceKey, Option<u8>)> = Vec::new();
        let mut targets: Vec<ReferenceKey> = Vec::new();
        for group in &mut self.groups {
            let mut bonus = None;
            for step in group.iter_mut().filter(|step| step.action.is_attack()) {
                let limb = (step.target, step.part);
                let is_same_limb = limbs.contains(&limb);
                if !is_same_limb {
                    limbs.push(limb);
                }
                let place = targets.iter().position(|&target| target == step.target).unwrap_or_else(|| {
                    targets.push(step.target);
                    targets.len() - 1
                });
                // Loading in between does not change what a group does.
                let bonus = *bonus.get_or_insert_with(|| {
                    let same_limb = if is_same_limb { boosts.same_limb - 1.0 } else { 0.0 };
                    same_limb + (boosts.for_target(place) - 1.0)
                });
                step.is_critical = boosts.critical_from.is_some_and(|from| place >= from);
                step.damage_factor = bonus + 1.0;
                if let Some(afar) = &boosts.afar {
                    step.damage_factor += afar.factor(distance(step.target)) - 1.0;
                }
            }
        }
    }

    /// What perks would do for one more attack: the factor for its damage, and whether it would be a critical hit. The
    /// menu shows with it what is left of the target. Distance does not count here, as in the original.
    pub fn boost_of_next(&self, boosts: &Boosts, target: ReferenceKey, part: Option<u8>) -> (f32, bool) {
        let attacks = || self.steps().filter(|step| step.action.is_attack());
        let is_same_limb = attacks().any(|step| (step.target, step.part) == (target, part));
        let mut targets: Vec<ReferenceKey> = Vec::new();
        for step in attacks() {
            if !targets.contains(&step.target) {
                targets.push(step.target);
            }
        }
        let place = targets.iter().position(|&other| other == target).unwrap_or(targets.len());
        let same_limb = if is_same_limb { boosts.same_limb - 1.0 } else { 0.0 };
        let is_critical = boosts.critical_from.is_some_and(|from| place >= from);
        (boosts.for_target(place) - 1.0 + same_limb + 1.0, is_critical)
    }

    /// What is to be shown: one command for each group, with all of its shots. Loading is decided anew meanwhile.
    /// `limbs` are all limbs that blows can hit, with how easy each is to hit.
    pub fn commands(
        &self,
        settings: &PlanSettings,
        arsenal: &Arsenal,
        limbs: impl Fn(ReferenceKey) -> Vec<(u8, u8)>,
        random: &mut Random,
    ) -> Vec<Command> {
        let attacks = self.groups.iter().filter_map(|group| group.iter().find(|step| step.action.is_attack()));
        let commands = attacks.map(|step| {
            let mut command = step.command(settings);
            if step.action.is_blow() {
                command.state.insert(State::MAY_WARP);
                command.limb = Some(choose_limb(&limbs(step.target), random));
            }
            // Settings can ask for actions without a shot.
            let each = if command.shots == 0 { 0.0 } else { command.cost / f32::from(command.shots) };
            let weapon = arsenal.weapon.as_ref();
            let is_many = arsenal.bullets.is_some()
                || weapon.is_some_and(|weapon| strikes(weapon.kind) && weapon.is(Weapon::IS_AUTOMATIC));
            // The original keeps the number in a byte too.
            command.shots = if is_many { settings.shots_of(weapon) as u8 } else { 1 };
            command.fake_part = settings.fake_part(command.shots);
            command.cost = f32::from(command.shots) * each;
            command
        });
        commands.collect()
    }
}

/// Which part of somebody's health is left after all that is planned, from 0 to 1. `full` is their health without any
/// harm.
pub fn health_left(health: f32, full: f32, damage: f32) -> f32 {
    let left = (health.max(0.0) - damage).max(0.0);
    (left / full.max(health)).clamp(0.0, 1.0)
}

/// A limb that a blow hits. Large ones are more likely.
fn choose_limb(limbs: &[(u8, u8)], random: &mut Random) -> u8 {
    const TORSO: u8 = 0;
    let whole = limbs.iter().map(|&(_, ease)| u32::from(ease)).sum();
    let mut left = random.below(whole);
    for &(limb, ease) in limbs {
        if left < ease.into() {
            return limb;
        }
        left -= u32::from(ease);
    }
    TORSO
}

impl Arsenal {
    fn bullets(&self) -> i64 {
        // More do not count, as the original counts with a sign.
        self.bullets.map_or(0, |bullets| bullets.min(i32::MAX as u32).into())
    }
}

impl Step {
    /// The command for this alone.
    pub fn command(&self, settings: &PlanSettings) -> Command {
        let mut command = Command::new(Deed::Act(self.action), Some(self.target));
        command.shots = self.shots as u8;
        command.fake_part = settings.fake_part(command.shots);
        command.damage_factor = self.damage_factor;
        command.cost = self.cost;
        command.loaded = self.loaded;
        command.limb = self.part;
        command.aim = Some(Aim { at: self.target, part: self.part });
        command.state.insert(State::WAITS);
        command.state.set(State::HITS, self.hits);
        if self.is_critical {
            command.state.insert(State::CRITICAL | State::CRITICAL_NEXT | State::HITS);
        }
        command
    }
}

/// What perks add to the damage of attacks that are planned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boosts {
    /// Factor for further attacks at the same limb.
    pub same_limb: f32,
    /// Factors for the second, the third and all further targets.
    pub targets: [f32; 3],
    /// From which target on all hits are critical, counted from 0.
    pub critical_from: Option<usize>,
    /// What distance does for blows.
    pub afar: Option<Afar>,
}

/// How much more blows do from afar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afar {
    /// From which distance on.
    pub from: f32,
    /// How far one can strike.
    pub reach: f32,
    /// The factor there.
    pub factor: f32,
}

impl Afar {
    fn factor(&self, distance: f32) -> f32 {
        (distance - self.from) / (self.reach - self.from) * (self.factor - 1.0) + 1.0
    }
}

impl Boosts {
    /// For blows: what perks do for them from afar. `perks` is what they make of a number at a place.
    pub fn of_blows(settings: &PlanSettings, mut perks: impl FnMut(Place, f32) -> f32) -> Self {
        let reach = settings.reach(&mut perks);
        let from = perks(places::AFAR, reach);
        let factor = perks(places::DAMAGE_FROM_AFAR, 1.0);
        let afar = (from < reach && factor > 1.0).then_some(Afar { from, reach, factor });
        Self { same_limb: 1.0, targets: [1.0; 3], critical_from: None, afar }
    }

    /// For shots.
    pub fn of_shots(mut perks: impl FnMut(Place, f32) -> f32) -> Self {
        let same_limb = perks(places::DAMAGE_FOR_SAME_LIMB, 1.0);
        let targets = places::DAMAGE_FOR_TARGETS.map(|place| perks(place, 1.0));
        let from = Some(perks(places::CRITICAL_FROM_TARGET, f32::MAX)).filter(|&from| from != f32::MAX);
        Self { same_limb, targets, critical_from: from.map(|from| (from - 1.0).max(0.0) as usize), afar: None }
    }

    fn for_target(&self, place: usize) -> f32 {
        place.checked_sub(1).map_or(1.0, |place| self.targets[place.min(2)])
    }
}

impl PlanSettings {
    /// How far the player can strike, with their perks.
    pub fn reach(&self, mut perks: impl FnMut(Place, f32) -> f32) -> f32 {
        perks(places::REACH, self.reach).max(self.reach)
    }

    /// How far away somebody may be for whom a blow is planned.
    pub fn reach_of_plans(&self, reach: f32) -> f32 {
        reach + self.reach_margin
    }

    /// Whether the player can get to somebody for a blow: by how far away they are, and how long the way is. Nothing
    /// stands for no way.
    pub fn can_reach(&self, reach: f32, distance: f32, way: Option<f32>) -> bool {
        distance <= reach && way.is_some_and(|way| way <= self.way_factor * reach)
    }
}

#[cfg(test)]
mod tests {
    use f4_ai::values::Action;
    use f4_core::random::Random;
    use f4_forms::equipment::{Weapon, WeaponKind};
    use slotmap::KeyData;

    use super::{Arm, Arsenal, Boosts, Plan, PlanSettings, Refusal, Wish, health_left};

    const GUN: Arm = Arm { flags: 0, kind: Some(WeaponKind::Gun), capacity: 2, has_long_bursts: false };
    const ARSENAL: Arsenal =
        Arsenal { weapon: Some(GUN), bullets: Some(4), loaded: 1, cost: 20.0, reload_cost: 10.0, action_points: 100.0 };

    fn wish(target: u64, part: u8) -> Wish {
        Wish { target: KeyData::from_ffi(1 << 32 | target).into(), part: Some(part), chance: 1.0 }
    }

    fn add(plan: &mut Plan, arsenal: &Arsenal, wish: Wish) -> Result<(), Refusal> {
        plan.add(&PlanSettings::default(), arsenal, &wish, &mut Random::new(1))
    }

    fn outline(plan: &Plan) -> Vec<(Action, u32, f32)> {
        plan.steps().map(|step| (step.action, step.shots, step.cost)).collect()
    }

    #[test]
    fn loading_is_planned_and_taken_back() {
        let mut plan = Plan::default();
        assert_eq!(add(&mut plan, &ARSENAL, wish(1, 0)), Ok(()));
        assert_eq!(add(&mut plan, &ARSENAL, wish(1, 0)), Ok(()));
        let shot = (Action::Shot, 1, 20.0);
        assert_eq!(outline(&plan), [shot, (Action::Reload, 0, 10.0), shot]);
        plan.take_back();
        assert_eq!(outline(&plan), [shot]);
    }

    #[test]
    fn a_burst_goes_on_after_loading() {
        let gun = Arm { flags: Weapon::IS_AUTOMATIC, ..GUN };
        let arsenal = Arsenal { weapon: Some(gun), cost: 30.0, ..ARSENAL };
        let mut plan = Plan::default();
        assert_eq!(add(&mut plan, &arsenal, wish(1, 0)), Ok(()));
        assert_eq!(outline(&plan), [(Action::Shot, 1, 10.0), (Action::Reload, 0, 10.0), (Action::Shot, 2, 20.0)]);
        // One bullet is left.
        assert_eq!(add(&mut plan, &arsenal, wish(1, 0)), Ok(()));
        assert_eq!(add(&mut plan, &arsenal, wish(1, 0)), Err(Refusal::NoBullets));
        let commands = plan.commands(&PlanSettings::default(), &arsenal, |_| Vec::new(), &mut Random::new(1));
        assert_eq!(commands.iter().map(|command| (command.shots, command.cost)).collect::<Vec<_>>(), [(3, 30.0); 2]);
    }

    #[test]
    fn nobody_plans_what_they_cannot_do() {
        let mut plan = Plan::default();
        let poor = Arsenal { action_points: 19.0, ..ARSENAL };
        assert_eq!(add(&mut plan, &poor, wish(1, 0)), Err(Refusal::TooExpensive));
        assert_eq!(add(&mut plan, &ARSENAL, Wish { chance: 0.0, ..wish(1, 0) }), Err(Refusal::NoChance));
        assert!(plan.groups().is_empty());
    }

    #[test]
    fn perks_help_against_limbs_and_further_targets() {
        let mut plan = Plan::default();
        let arsenal = Arsenal { loaded: 9, bullets: Some(9), ..ARSENAL };
        for wish in [wish(1, 0), wish(1, 0), wish(2, 0)] {
            assert_eq!(add(&mut plan, &arsenal, wish), Ok(()));
        }
        assert_eq!(plan.attacks_in_a_row(wish(1, 0).target, Some(0)), 2);
        let boosts = Boosts { same_limb: 1.25, targets: [1.5, 2.0, 3.0], critical_from: Some(1), afar: None };
        plan.strengthen(&boosts, |_| 0.0);
        let steps: Vec<_> = plan.steps().map(|step| (step.damage_factor, step.is_critical)).collect();
        assert_eq!(steps, [(1.0, false), (1.25, false), (1.5, true)]);
    }

    #[test]
    fn the_menu_knows_what_perks_do_next() {
        let mut plan = Plan::default();
        assert_eq!(add(&mut plan, &ARSENAL, wish(1, 0)), Ok(()));
        let boosts = Boosts { same_limb: 1.25, targets: [1.5, 2.0, 3.0], critical_from: Some(1), afar: None };
        let next = |target, part| plan.boost_of_next(&boosts, wish(target, 0).target, Some(part));
        assert_eq!([next(1, 0), next(1, 1), next(2, 0)], [(1.25, false), (1.0, false), (1.5, true)]);
    }

    #[test]
    fn health_ends_at_nothing() {
        assert_eq!(health_left(50.0, 100.0, 25.0), 0.25);
        assert_eq!(health_left(50.0, 100.0, 75.0), 0.0);
        // Chems can give more than somebody has in full.
        assert_eq!(health_left(200.0, 100.0, 50.0), 0.75);
    }
}
