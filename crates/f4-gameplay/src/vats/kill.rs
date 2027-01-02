//! Showing a shot or a spell that will kill somebody in the middle of a fight, as V.A.T.S. shows its own.
//!
//! The game has all of this, and `bVATSDisable` turns it off. It is on in some mods.

use f4_core::settings::settings;
use f4_forms::equipment::WeaponKind;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Vats, VatsSettings,
    chance::strikes,
    command::{Command, Deed},
    stage::Stage,
};

settings! {
    /// Which kills are shown.
    pub struct KillSettings {
        /// None are, unless somebody asks for it.
        is_off: bool = Ini("bVATSDisable:VATS", true),
        /// Also while there are other enemies.
        among_others: bool = Ini("bVATSMultipleCombatants:VATS", false),
        /// Also if the target does not die.
        without_death: bool = Ini("bVATSAllowNoKill:VATS", false),
        /// Also if nothing says that the shot will hit.
        without_test: bool = Ini("bVATSIgnoreProjectileTest:VATS", false),
        /// Not each of them, but only some.
        is_choosy: bool = Ini("bVATSRangedSelective:VATS", true),
        /// From this distance on, each is shown.
        long_distance: f32 = Ini("fVATSRangedLongDistance:VATS", 2500.0),
        /// With less health than this, in percent, each of the player's is shown.
        low_health: f32 = Ini("fVATSRangedLowHealthPercent:VATS", 5.0),
        /// The least chance, in percent.
        least: f32 = Ini("fVATSRangedPercentMin:VATS", 50.0),
        /// How much the chance falls for a shot with a bow that nobody sees coming.
        sneak: f32 = Ini("fVATSRangedPercentSneakKill:VATS", 20.0),
        /// The same for a target that does not attack the player, or one that is much weaker.
        no_threat: f32 = Ini("fVATSRangedPercentTargetNoThreat:VATS", 10.0),
        /// Somebody below this part of the player's level is much weaker.
        weak_level: f32 = Ini("fVATSRangedTargetLowLevelMult:VATS", 0.3),
    }
}

/// How far anybody is looked for at most.
const FARTHEST: f32 = 10_000.0;

/// What such a shot or spell has to know beyond what V.A.T.S. asks of its [`Stage`].
pub trait Hunt: Stage {
    /// Whether the player stands on the ground and does not ride.
    fn is_steady(&self) -> bool;

    /// How many fight the player.
    fn enemies(&self) -> u32;

    /// Whom the game helps the player to aim at, or whom it would up to a distance. `is_wide` also counts those who are
    /// not quite in front.
    fn aimed_at(&mut self, within: Option<f32>, is_wide: bool) -> Option<ReferenceKey>;

    /// What the player looks at from near.
    fn looked_at_near(&self) -> Option<ReferenceKey>;

    /// Whom the player would strike now.
    fn struck(&self) -> Option<ReferenceKey>;

    /// How far what the player shoots goes, or what this spell throws.
    fn range(&self) -> f32;

    /// How much power the weapon has now, from 0 to 1, if it can be charged.
    fn power(&self) -> Option<f32>;

    /// Who somebody is for this.
    fn prey(&self, key: ReferenceKey) -> Prey;

    /// Whether so much damage kills somebody, and whether they can die at all: nobody can who is essential or dead.
    fn would_die(&self, key: ReferenceKey, damage: f32) -> bool;

    /// How much damage a command does to its target, on this difficulty.
    fn damage_of(&mut self, command: &Command) -> f32;

    /// Lets something fly that only shows what it hits. Slow things take a while: then the answer comes through
    /// [`Vats::hear_test`].
    fn test_flight(&mut self, target: ReferenceKey) -> Option<ReferenceKey>;

    /// Takes away what still flies for that.
    fn end_test(&mut self);

    /// Whether something flies for that.
    fn is_testing(&self) -> bool;
}

/// Somebody who may be shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Prey {
    /// Their level.
    pub level: u16,
    /// Whether they are very large.
    pub is_large: bool,
    /// Whether they rule over the place where they are.
    pub is_boss: bool,
    /// Whether others help to kill them with a shot of its own.
    pub has_own_kill: bool,
    /// Whether their death is held back.
    pub death_waits: bool,
    /// Whether they attack the player now.
    pub attacks: bool,
    /// Whether the player sneaks.
    pub is_stalked: bool,
}

/// What a spell would do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curse {
    /// How it gets to its target.
    pub reach: CurseReach,
    /// How far it goes.
    pub range: f32,
}

/// How a spell gets to its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurseReach {
    /// It hurts all who are around the caster.
    Around,
    /// It lasts as long as the caster touches or aims at somebody.
    Held,
    /// It flies there.
    Flies,
}

/// What a spell does to somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doom {
    /// Whether it kills them, and after how many seconds.
    pub kills_in: Option<f32>,
    /// How much damage it does.
    pub damage: f32,
}

impl Vats {
    /// Whether the player can begin with V.A.T.S. or a shot of this kind.
    pub fn can_start(&self, settings: &VatsSettings, hunt: &dyn Hunt) -> bool {
        !self.is_on && !settings.kill.is_off && hunt.is_steady() && !hunt.is_testing()
    }

    /// Shows a single command, if a camera fits it, or whatever happens if `is_forced`.
    pub(super) fn show(&mut self, settings: &VatsSettings, stage: &mut dyn Stage, command: Command, is_forced: bool) {
        let target = command.target.filter(|&target| stage.body(target).is_some());
        let player = stage.player();
        if is_forced || stage.choose_path(player, target).is_some() {
            self.queue.push(command);
            self.start(settings, stage);
        }
    }

    /// The player attacks. If that will kill somebody, it may be shown. With `is_forced`, it is shown in any case, for
    /// `target`.
    pub fn hunt(
        &mut self,
        settings: &VatsSettings,
        hunt: &mut dyn Hunt,
        target: Option<ReferenceKey>,
        is_forced: bool,
    ) {
        if !self.can_start(settings, hunt) {
            return;
        }
        let armed = hunt.weapon(hunt.player());
        let kind = armed.weapon.and_then(|weapon| weapon.kind);
        if strikes(kind) && !is_forced {
            return;
        }
        let found = if is_forced { None } else { self.find_prey(&settings.kill, hunt, kind) };
        if let Some(target) = found.or(target) {
            hunt.end_test();
            self.show(settings, hunt, Command::new(armed.deed(), Some(target)), false);
        }
    }

    fn find_prey(
        &self,
        settings: &KillSettings,
        hunt: &mut dyn Hunt,
        kind: Option<WeaponKind>,
    ) -> Option<ReferenceKey> {
        /// With less power, nobody is shown.
        const LEAST_POWER: f32 = 0.8;

        if hunt.enemies() > 1 && !settings.among_others {
            return None;
        }
        if !matches!(kind, Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun)) {
            return hunt.struck().filter(|&target| self.kills(hunt, target));
        }
        let (target, is_sure) = find_target(hunt, true)?;
        let dies = !hunt.prey(target).death_waits && self.kills(hunt, target);
        let is_shown = is_alive(hunt, target)
            && hunt.power().is_none_or(|power| power >= LEAST_POWER)
            && (dies || settings.without_death)
            && (settings.is_worth_showing(hunt, target, kind) || !settings.is_choosy)
            && (is_sure || hunt.test_flight(target) == Some(target) || settings.without_test);
        is_shown.then_some(target)
    }

    /// Whether the commands that wait kill somebody.
    pub fn kills(&self, hunt: &mut dyn Hunt, target: ReferenceKey) -> bool {
        let damage =
            self.queue.iter().filter(|command| command.target == Some(target)).map(|command| hunt.damage_of(command));
        let damage = damage.sum();
        hunt.would_die(target, damage)
    }

    /// The player casts a spell. If that will kill somebody, it may be shown. `dooms` says what it does to somebody, and
    /// `enemies` are all who fight the player.
    pub fn hunt_with_spell(
        &mut self,
        settings: &VatsSettings,
        hunt: &mut dyn Hunt,
        curse: &Curse,
        enemies: &[ReferenceKey],
        dooms: impl Fn(&dyn Hunt, ReferenceKey) -> Doom,
    ) {
        if !self.can_start(settings, hunt) {
            return;
        }
        let target = if curse.reach == CurseReach::Around {
            victim_of_blast(&settings.kill, hunt, enemies, dooms)
        } else {
            victim_of_spell(&settings.kill, hunt, curse, dooms)
        };
        if let Some(target) = target {
            hunt.end_test();
            self.show(settings, hunt, Command::new(Deed::Act(f4_ai::values::Action::Spell), Some(target)), false);
        }
    }

    /// Something that flew only to show what it hits has met these.
    pub fn hear_test(
        &mut self,
        settings: &VatsSettings,
        hunt: &mut dyn Hunt,
        met: impl IntoIterator<Item = ReferenceKey>,
    ) {
        let target = met.into_iter().find(|&key| hunt.body(key).is_some_and(|body| body.is_actor));
        hunt.end_test();
        if let Some(target) = target.filter(|_| !self.is_on) {
            let deed = hunt.weapon(hunt.player()).deed();
            self.show(settings, hunt, Command::new(deed, Some(target)), false);
        }
    }
}

fn is_alive(hunt: &dyn Hunt, target: ReferenceKey) -> bool {
    hunt.body(target).is_some_and(|body| !body.is_dead)
}

/// Whom the player aims at, and whether they look right at them.
fn find_target(hunt: &mut dyn Hunt, is_wide: bool) -> Option<(ReferenceKey, bool)> {
    if let Some(target) = hunt.aimed_at(None, is_wide) {
        return Some((target, false));
    }
    let near = hunt.looked_at_near().filter(|&near| hunt.body(near).is_some_and(|body| body.is_actor));
    if let Some(target) = near {
        return Some((target, true));
    }
    let range = hunt.range().clamp(0.0, FARTHEST);
    hunt.aimed_at(Some(range), is_wide).map(|target| (target, false))
}

/// Whom one sees when a spell hurts all around the player: somebody in front, if all die of it. The original also looks for
/// the nearest one if nobody is in front, but then forgets that all die. So that only counts if nobody has to.
fn victim_of_blast(
    settings: &KillSettings,
    hunt: &mut dyn Hunt,
    enemies: &[ReferenceKey],
    dooms: impl Fn(&dyn Hunt, ReferenceKey) -> Doom,
) -> Option<ReferenceKey> {
    let aimed = hunt.aimed_at(None, false);
    let (hunt, player) = (&*hunt, hunt.body(hunt.player())?.position);
    let mut places = enemies.iter().filter_map(|&enemy| Some((enemy, hunt.body(enemy)?.position)));
    if settings.without_death {
        return aimed.or_else(|| nearest(player, places));
    }
    aimed.filter(|_| places.all(|(enemy, _)| dooms(hunt, enemy).kills_in.is_some()))
}

/// Who of these is nearest, if anybody is near at all. Of two who are as near, it is the first.
fn nearest(player: Vec3, people: impl Iterator<Item = (ReferenceKey, Vec3)>) -> Option<ReferenceKey> {
    const FARTHEST: f32 = 2500.0;
    let distances = people.map(|(key, place)| (key, player.distance_squared(place)));
    let distances = distances.filter(|&(_, distance)| distance < FARTHEST * FARTHEST);
    distances.reduce(|best, next| if next.1 < best.1 { next } else { best }).map(|(key, _)| key)
}

fn victim_of_spell(
    settings: &KillSettings,
    hunt: &mut dyn Hunt,
    curse: &Curse,
    dooms: impl Fn(&dyn Hunt, ReferenceKey) -> Doom,
) -> Option<ReferenceKey> {
    /// A spell that does much more damage than the target has health looks wrong.
    const MOST_DAMAGE: f32 = 2.0;

    if hunt.enemies() > 1 && !settings.among_others {
        return None;
    }
    let range = curse.range.clamp(0.0, FARTHEST);
    let (target, is_sure) =
        if curse.reach == CurseReach::Held { (hunt.aimed_at(None, false)?, false) } else { find_target(hunt, false)? };
    // Nobody asks what it does to somebody whose death is held back.
    let doom = (!hunt.prey(target).death_waits).then(|| dooms(hunt, target));
    let dies = doom.and_then(|doom| doom.kills_in).is_some_and(|seconds| seconds <= 0.0);
    if !is_alive(hunt, target)
        || !(dies || settings.without_death)
        || !settings.is_worth_showing(hunt, target, None) && settings.is_choosy
    {
        return None;
    }
    let fits = match curse.reach {
        CurseReach::Around => true,
        CurseReach::Held => {
            let (player, target) = (hunt.body(hunt.player())?, hunt.body(target)?);
            doom.map_or(0.0, |doom| doom.damage) <= target.health * MOST_DAMAGE
                && player.position.distance(target.position) <= range
        }
        // The original has the last one the wrong way round here.
        CurseReach::Flies => is_sure || hunt.test_flight(target) == Some(target) && !settings.without_test,
    };
    fits.then_some(target)
}

impl KillSettings {
    /// Whether a kill is worth showing: always for strong enemies and from far away, and else by chance.
    fn is_worth_showing(&self, hunt: &mut dyn Hunt, target: ReferenceKey, kind: Option<WeaponKind>) -> bool {
        let player = hunt.player();
        let (Some(own), Some(other)) = (hunt.body(player), hunt.body(target)) else { return false };
        let (hunter, prey) = (hunt.prey(player), hunt.prey(target));
        let distance = own.position.distance(other.position);
        if distance >= self.long_distance
            || prey.has_own_kill
            || hunter.level < prey.level
            || own.health_part * 100.0 < self.low_health
            || prey.is_large
            || prey.is_boss
        {
            return true;
        }
        let is_sneak_kill = prey.is_stalked && kind == Some(WeaponKind::Bow) && hunt.is_unnoticed(player, target);
        let mut bonus = match (is_sneak_kill, prey.attacks) {
            (true, _) => self.sneak,
            (false, false) => self.no_threat,
            (false, true) => 0.0,
        };
        if f32::from(prey.level) < f32::from(hunter.level) * self.weak_level {
            bonus += self.no_threat;
        }
        let percent = (distance / (self.long_distance * 0.01)).max(self.least);
        hunt.random() * 100.0 <= percent - bonus
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use slotmap::KeyData;

    use super::nearest;

    #[test]
    fn the_first_of_two_is_nearest() {
        let key = |number: u64| KeyData::from_ffi(1 << 32 | number).into();
        let people = [(1, 20.0), (2, 10.0), (3, 10.0)].map(|(number, x)| (key(number), Vec3::new(x, 0.0, 0.0)));
        assert_eq!(nearest(Vec3::ZERO, people.into_iter()), Some(key(2)));
        assert_eq!(nearest(Vec3::ZERO, std::iter::empty()), None);
    }
}
