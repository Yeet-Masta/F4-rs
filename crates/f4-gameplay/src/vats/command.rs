//! What the player has planned to do: shots, blows, spells, and what belongs to them.

use bitflags::bitflags;
use f4_ai::values::Action;
use f4_core::settings::settings;
use f4_forms::{Any, Link};
use f4_world::ReferenceKey;

settings! {
    /// How commands begin.
    pub struct CommandSettings {
        /// How long it takes to look through the sights, in seconds.
        sighting: f32 = Ini("fVATSSightedEnterSec:VATS", 0.5),
    }
}

slotmap::new_key_type! {
    /// One [`Command`] in a [`Queue`].
    pub struct CommandKey;
}

/// What somebody does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Something that costs action points.
    Act(Action),
    /// Looks through the sights before the first shot.
    Sight,
    /// Dies. Only the camera has something to do then.
    Die,
    /// Nothing that takes any time.
    Nothing,
}

impl Deed {
    /// Loading the weapon.
    pub const RELOAD: Self = Self::Act(Action::Reload);

    /// Whether it harms somebody.
    pub fn is_attack(self) -> bool {
        matches!(self, Self::Act(action) if action.is_attack())
    }

    /// Whether it harms somebody who is within reach.
    pub fn is_blow(self) -> bool {
        matches!(self, Self::Act(action) if action.is_blow())
    }

    /// Whether it only prepares a shot.
    pub fn prepares(self) -> bool {
        matches!(self, Self::RELOAD | Self::Sight)
    }
}

/// Where one aims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aim {
    /// At whom or what.
    pub at: ReferenceKey,
    /// At which part of the body, by its [kind](f4_forms::body::BodyPartNumbers::kind). Nothing stands for the whole.
    pub part: Option<u8>,
}

bitflags! {
    /// What a hit does, as far as it matters here. The numbers are those of the game, for conditions.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Hit: u32 {
        /// It is critical.
        const CRITICAL = 1 << 3;
        /// It becomes critical if the target dies of it.
        const CRITICAL_IF_DEADLY = 1 << 4;
        /// It kills the target.
        const KILLS = 1 << 5;
    }
}

bitflags! {
    /// What is true of a command.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct State: u16 {
        /// The Mysterious Stranger does it.
        const BY_STRANGER = 1;
        /// It has not begun yet.
        const WAITS = 1 << 1;
        /// It has begun.
        const RUNS = 1 << 2;
        /// Its next shot is a critical hit.
        const CRITICAL_NEXT = 1 << 3;
        /// That one costs charge of the meter.
        const COSTS_CHARGE = 1 << 4;
        /// The dice say that it hits.
        const HITS = 1 << 5;
        /// It has hit, or a shot has left the weapon.
        const DONE_ONCE = 1 << 6;
        /// It is a critical hit.
        const CRITICAL = 1 << 7;
        /// The two play an animation together.
        const PAIRED = 1 << 8;
        /// It can go over from the blow before it without a pause.
        const MAY_CHAIN = 1 << 9;
        /// Whoever does it is moved to the target first.
        const MAY_WARP = 1 << 10;
        /// It is a blow that the target did not see coming.
        const FROM_HIDING = 1 << 11;
        /// It has an effect of its own on critical hits, by a perk.
        const HAS_EFFECT = 1 << 12;
    }
}

/// Something that the player has planned.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// What it is.
    pub deed: Deed,
    /// At whom or what.
    pub target: Option<ReferenceKey>,
    /// At which limb, by its kind.
    pub limb: Option<u8>,
    /// Where to aim. Without it, whoever does it does not turn.
    pub aim: Option<Aim>,
    /// What the hit will do.
    pub hit: Hit,
    /// The spell that the target gets with the next blow.
    pub effect: Option<Link<Any>>,
    /// How many action points it costs, all of its shots together.
    pub cost: f32,
    /// How long it takes at least, in seconds.
    pub least_seconds: f32,
    /// How long it waits until it begins, in seconds.
    pub delay: f32,
    /// Which part of its shots are only for show, from 0 to 1.
    pub fake_part: f32,
    /// Factor for the damage.
    pub damage_factor: f32,
    /// How many bullets the weapon has when it begins.
    pub loaded: u32,
    /// How many shots or blows are left.
    pub shots: u8,
    /// See there.
    pub state: State,
}

impl Command {
    /// One shot, blow or the like.
    pub fn new(deed: Deed, target: Option<ReferenceKey>) -> Self {
        Self {
            deed,
            target,
            limb: None,
            aim: None,
            hit: Hit::empty(),
            effect: None,
            cost: 0.0,
            least_seconds: 0.0,
            delay: 0.0,
            fake_part: 0.0,
            damage_factor: 1.0,
            loaded: 0,
            shots: 1,
            state: State::HITS | State::MAY_CHAIN,
        }
    }

    /// Whether all of these are true.
    pub fn is(&self, state: State) -> bool {
        self.state.contains(state)
    }

    /// Whether the player can still make a critical hit of it. `is_dead` is about its target, and nothing if that is
    /// gone.
    pub fn can_be_critical(&self, is_dead: Option<bool>) -> bool {
        is_dead == Some(false)
            && self.deed.is_attack()
            && !self.state.intersects(State::CRITICAL | State::DONE_ONCE | State::PAIRED)
    }

    /// Makes a command for loading or for the sights ready for the shot that comes after it.
    fn prepare_for(&mut self, target: Option<ReferenceKey>, aim: Option<Aim>) {
        (self.target, self.aim, self.shots) = (target, aim, 1);
        self.state.remove(State::RUNS);
        self.state.insert(State::WAITS);
    }
}

/// What the player has in their weapon and with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bullets {
    /// How many are in the weapon.
    pub loaded: u32,
    /// How many there are in all. Nothing if the weapon does not use any.
    pub total: Option<u32>,
}

/// The commands that wait, in their order, and those that were there before.
#[derive(Clone, Debug)]
pub struct Queue {
    commands: slotmap::SlotMap<CommandKey, Command>,
    order: Vec<CommandKey>,
    /// The one that loads the weapon, again and again.
    reload: CommandKey,
    /// The one that looks through the sights.
    sight: CommandKey,
}

impl Default for Queue {
    fn default() -> Self {
        let mut commands = slotmap::SlotMap::with_key();
        let reload = commands.insert(Command::new(Deed::RELOAD, None));
        let sight = commands.insert(Command::new(Deed::Sight, None));
        Self { commands, order: Vec::new(), reload, sight }
    }
}

impl std::ops::Index<CommandKey> for Queue {
    type Output = Command;

    fn index(&self, key: CommandKey) -> &Command {
        &self.commands[key]
    }
}

impl std::ops::IndexMut<CommandKey> for Queue {
    fn index_mut(&mut self, key: CommandKey) -> &mut Command {
        &mut self.commands[key]
    }
}

impl Queue {
    /// The commands that wait. The first one is done now.
    pub fn order(&self) -> &[CommandKey] {
        &self.order
    }

    /// All that wait, in their order.
    pub fn iter(&self) -> impl Iterator<Item = &Command> {
        self.order.iter().map(|&key| &self[key])
    }

    /// The one that is done now.
    pub fn first(&self) -> Option<CommandKey> {
        self.order.first().copied()
    }

    /// The one that comes next.
    pub fn second(&self) -> Option<CommandKey> {
        self.order.get(1).copied()
    }

    /// How many wait.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether none is left.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Adds one at the end.
    pub fn push(&mut self, command: Command) -> CommandKey {
        let key = self.commands.insert(command);
        self.order.push(key);
        key
    }

    /// Takes the last one back.
    pub fn pop(&mut self) {
        self.order.pop();
    }

    /// Takes all back. Nobody looks at one from before any more.
    pub(super) fn clear(&mut self) {
        self.order.clear();
        let (reload, sight) = (self.reload, self.sight);
        self[reload].aim = None;
        self[sight].aim = None;
    }

    /// Forgets all that were taken back.
    pub(super) fn forget(&mut self) {
        let Self { commands, order, reload, sight } = self;
        commands.retain(|key, _| key == *reload || key == *sight || order.contains(&key));
    }

    /// Takes back all but the first one.
    pub(super) fn keep_first(&mut self) {
        self.order.truncate(1);
    }

    /// For how many different targets there are commands.
    pub fn targets(&self) -> usize {
        let mut targets: Vec<_> = self.iter().map(|command| command.target).collect();
        targets.sort_unstable();
        targets.dedup();
        targets.len()
    }

    /// The command about which conditions ask while a camera is looked for: the first one that is not only for
    /// preparing, and has not been done yet.
    pub fn next_deed(&self) -> Option<CommandKey> {
        let counts = |command: &Command| !command.deed.prepares() && !command.is(State::DONE_ONCE);
        self.order.iter().copied().find(|&key| counts(&self[key]))
    }

    /// Lets the player raise their gun before the first shot.
    pub(super) fn sight_first(&mut self, settings: &CommandSettings) {
        // One without a target goes by the next one that has one, but aims as the last one that was looked at.
        let with_target = self.order.iter().position(|&key| self[key].target.is_some());
        let Some(last) = self.order.get(with_target.unwrap_or(usize::MAX)).or(self.order.last()) else { return };
        let Command { target, aim, .. } = self[*last];
        self.insert_sight(settings, 0, target, aim);
    }

    fn insert_sight(
        &mut self,
        settings: &CommandSettings,
        place: usize,
        target: Option<ReferenceKey>,
        aim: Option<Aim>,
    ) {
        let sight = self.sight;
        self[sight].prepare_for(target, aim);
        self[sight].least_seconds = settings.sighting;
        self.order.insert(place, sight);
    }

    /// Divides a command for shots if there are not enough bullets in the weapon for it, or lets the player load it
    /// first. Gives the command to do first then. `reload_cost` is what loading costs.
    pub(super) fn prepare(
        &mut self,
        settings: &CommandSettings,
        key: CommandKey,
        bullets: Bullets,
        reload_cost: f32,
    ) -> CommandKey {
        let command = &self[key];
        if !command.deed.is_attack() || command.deed.is_blow() || command.is(State::BY_STRANGER) {
            return key;
        }
        let Some(place) = self.order.iter().position(|&other| other == key) else { return key };
        let Command { target, aim, .. } = *command;
        if bullets.loaded == 0 {
            let needs_sight = command.deed == Deed::Act(Action::Shot);
            let reload = self.reload;
            self[reload].prepare_for(target, aim);
            self[reload].cost = reload_cost;
            self.order.insert(place, reload);
            if needs_sight {
                self.insert_sight(settings, place + 1, target, aim);
            }
            return reload;
        }
        let shots = command.shots;
        let wanted = bullets.total.map_or(1, |total| total.min(shots.into()));
        // Without a camera, a command can have no shot left before it begins.
        let cost = if shots == 0 { 0.0 } else { command.cost / f32::from(shots) };
        // The original counts bullets in a byte here, so that with 256 none counts as loaded.
        let now = (bullets.loaded as u8).min(shots);
        let command = &mut self[key];
        command.shots = now;
        command.cost = f32::from(now) * cost;
        if bullets.loaded < wanted {
            let left = (wanted - bullets.loaded) as u8;
            let rest = Command { shots: left, cost: f32::from(left) * cost, ..command.clone() };
            let rest = self.commands.insert(rest);
            self.order.insert(place + 1, rest);
        }
        key
    }

    /// Ends the first command, and takes back those that make no sense any more: attacks for which `is_useless` holds,
    /// and loading at the end.
    pub(super) fn advance(&mut self, is_useless: impl Fn(&Command) -> bool) {
        self.order.remove(0);
        let Self { commands, order, .. } = self;
        order.retain(|&key| !(commands[key].deed.is_attack() && is_useless(&commands[key])));
        while order.last().is_some_and(|&key| commands[key].deed.prepares()) {
            order.pop();
        }
        // What prepares a shot is about the same target.
        let mut target = None;
        for &key in order.iter().rev() {
            let command = &mut commands[key];
            if command.deed.prepares() {
                command.target = target;
            } else {
                target = command.target;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_ai::values::Action;
    use slotmap::KeyData;

    use super::{Bullets, Command, CommandSettings, Deed, Queue, State};

    fn shots(target: u64, shots: u8) -> Command {
        let target = Some(KeyData::from_ffi(1 << 32 | target).into());
        Command { shots, cost: f32::from(shots) * 10.0, ..Command::new(Deed::Act(Action::Shot), target) }
    }

    fn deeds(queue: &Queue) -> Vec<(Deed, u8)> {
        queue.iter().map(|command| (command.deed, command.shots)).collect()
    }

    const SHOT: Deed = Deed::Act(Action::Shot);

    #[test]
    fn a_burst_is_divided_where_the_weapon_has_to_be_loaded() {
        let mut queue = Queue::default();
        let burst = queue.push(shots(1, 10));
        let bullets = Bullets { loaded: 4, total: Some(8) };
        assert_eq!(queue.prepare(&CommandSettings::default(), burst, bullets, 0.0), burst);
        assert_eq!(deeds(&queue), [(SHOT, 4), (SHOT, 4)]);
        assert_eq!(queue.iter().map(|command| command.cost).sum::<f32>(), 80.0);
    }

    #[test]
    fn an_empty_gun_is_loaded_and_raised_again() {
        let mut queue = Queue::default();
        let shot = queue.push(shots(1, 1));
        let bullets = Bullets { loaded: 0, total: Some(8) };
        let first = queue.prepare(&CommandSettings::default(), shot, bullets, 5.0);
        assert_eq!(Some(first), queue.first());
        assert_eq!(deeds(&queue), [(Deed::RELOAD, 1), (Deed::Sight, 1), (SHOT, 1)]);
        assert!(queue.iter().take(2).all(|command| command.target == queue[shot].target && command.is(State::WAITS)));
    }

    #[test]
    fn nobody_loads_for_nothing() {
        let mut queue = Queue::default();
        queue.push(shots(1, 1));
        queue.push(Command::new(Deed::RELOAD, shots(1, 1).target));
        queue.push(shots(2, 1));
        queue.push(Command::new(Deed::RELOAD, None));
        assert_eq!(queue.targets(), 3);
        let mut other = queue.clone();
        queue.advance(|_| false);
        assert_eq!(deeds(&queue), [(Deed::RELOAD, 1), (SHOT, 1)]);
        assert!(queue.iter().all(|command| command.target == shots(2, 1).target));
        other.advance(|_| true);
        assert!(other.is_empty());
    }
}
