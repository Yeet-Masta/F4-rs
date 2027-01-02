//! How far the attacks of somebody have come with each weapon in their hands, and what they can begin now.
//!
//! Blows belong to the body: whatever somebody strikes with, there is one [strike](Hands::strike) at a time. Each
//! weapon also keeps how far it is, and only weapons know of shots and throws.

use f4_forms::person::Attack;

use crate::combat::{
    aim::motion::Act,
    attacks::{AttackState, EquipIndex, GunState},
};

/// What somebody holds, and what they do with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    /// How far a blow has come, whatever it is made with. It never has the state of a shot.
    strike: AttackState,
    /// The weapons in their hands, in the order in which they were taken.
    weapons: Vec<Held>,
}

/// A weapon in somebody's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// Where it is held.
    pub index: EquipIndex,
    /// What is done with it.
    pub use_of: Use,
    /// Whether it goes on by itself, as a gun that keeps shooting or a saw.
    pub is_automatic: bool,
    /// How far an attack with it has come.
    pub state: AttackState,
}

/// What one does with a weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// One strikes with it.
    Strike,
    /// One shoots with it: a bow, a staff or a gun.
    Shoot,
    /// One throws it.
    Throw,
}

/// What ends an attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// An action with what is held there.
    Act(Act, EquipIndex),
    /// The same action as at the end of a blow that goes on by itself.
    Release,
    /// Nothing in particular: the movements stop.
    Halt,
}

/// An attack that was broken off, and what comes of that, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interruption {
    /// Where the weapon is held.
    pub index: EquipIndex,
    /// What ends the attack.
    pub ending: Ending,
    /// Whether the sound of a gun that keeps shooting has to end.
    pub has_sound: bool,
    /// Whether an arrow has to be taken from the string.
    pub has_arrow: bool,
}

/// Whether somebody can attack at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Freedom {
    /// Whether a script or the package forbids attacks.
    pub is_forbidden: bool,
    /// Whether the movements allow an attack now.
    pub is_ready: bool,
    /// Whether something knocked them down, and their race does not attack then.
    pub is_helpless: bool,
    /// Whether they stagger.
    pub is_staggered: bool,
    /// How they hold a gun.
    pub gun: GunState,
}

impl Held {
    /// Whether one strikes or aims with it, and does not throw it.
    fn is_shooter(self) -> bool {
        self.use_of == Use::Shoot
    }
}

impl AttackState {
    /// Whether it is a blow.
    fn is_blow(self) -> bool {
        (1..=6).contains(&(self as u8))
    }

    /// Whether an attack has just begun, and has not hit anything.
    pub fn is_beginning(self) -> bool {
        match self {
            Self::Draw | Self::Swing | Self::Bash => true,
            Self::BowDraw | Self::BowAttached | Self::BowDrawn | Self::BowReleasing | Self::Fire => true,
            Self::None | Self::Hit | Self::NextAttack | Self::FollowThrough => false,
            Self::BowReleased | Self::BowNextAttack | Self::BowFollowThrough | Self::Firing | Self::Fired => false,
        }
    }

    /// Whether a shot or a throw is under way, or so new that the next one has to wait.
    pub fn is_shot(self) -> bool {
        match self {
            Self::BowDraw | Self::BowAttached | Self::BowDrawn | Self::BowReleasing | Self::BowReleased => true,
            Self::Fire | Self::Firing => true,
            Self::None | Self::Draw | Self::Swing | Self::Hit | Self::NextAttack | Self::FollowThrough => false,
            Self::Bash | Self::BowNextAttack | Self::BowFollowThrough | Self::Fired => false,
        }
    }

    /// Whether an attack is in its middle, where nothing should break it off.
    pub fn is_under_way(self) -> bool {
        self.is_shot() || matches!(self, Self::Draw | Self::Swing | Self::Hit | Self::Bash)
    }

    /// Whether somebody shoots or throws, from the beginning until they have put the weapon right again.
    pub fn is_ranged(self) -> bool {
        self != Self::None && !self.is_blow()
    }
}

impl Hands {
    /// Hands with these weapons, and with nothing in them if there are none.
    pub fn new(weapons: Vec<Held>) -> Self {
        Self { strike: AttackState::None, weapons }
    }

    /// How far a blow has come, whatever it is made with.
    pub fn strike(&self) -> AttackState {
        self.strike
    }

    /// The weapons, in the order in which they were taken.
    pub fn weapons(&self) -> &[Held] {
        &self.weapons
    }

    /// Takes a weapon into the hands.
    pub fn take(&mut self, weapon: Held) {
        self.weapons.push(weapon);
    }

    /// Lays down what is held somewhere.
    pub fn lay_down(&mut self, index: EquipIndex) {
        self.weapons.retain(|held| held.index != index);
    }

    fn held(&self, index: EquipIndex) -> Option<&Held> {
        self.weapons.iter().find(|held| held.index == index)
    }

    /// How far an attack has come with what is held somewhere. Without a weapon there, it is how far the blow is.
    pub fn state(&self, index: EquipIndex) -> AttackState {
        self.held(index).map_or(self.strike, |held| held.state)
    }

    /// Changes how far an attack has come. Says whether the sound of a gun that keeps shooting has to end.
    ///
    /// A blow with one weapon ends that with any other.
    pub fn set_state(&mut self, index: EquipIndex, state: AttackState) -> bool {
        let before = self.state(index);
        let held = self.weapons.iter_mut().find(|held| held.index == index);
        let has_weapon = held.is_some();
        if let Some(held) = held {
            held.state = state;
        }
        if state.is_blow() {
            let is_other = self.strike != AttackState::None && before != self.strike;
            if let Some(other) =
                self.weapons.iter_mut().find(|held| has_weapon && is_other && held.state == self.strike)
            {
                other.state = AttackState::None;
            }
            self.strike = state;
        } else if before.is_blow() {
            self.strike = AttackState::None;
        }
        has_weapon && before == AttackState::Firing && !matches!(state, AttackState::Fire | AttackState::Firing)
    }

    /// Ends all attacks at once, without any movement.
    pub fn clear(&mut self) {
        self.strike = AttackState::None;
        for held in &mut self.weapons {
            held.state = AttackState::None;
        }
    }

    /// Every attack that goes on, with the weapon for it. A blow without a weapon comes last, if no weapon strikes.
    fn attacks(&self) -> impl Iterator<Item = (Option<&Held>, AttackState)> {
        let has_blow = self.weapons.iter().any(|held| held.state.is_blow());
        let bare = (!has_blow).then_some((None, self.strike));
        let attacks = self.weapons.iter().map(|held| (Some(held), held.state));
        attacks.chain(bare).filter(|(_, state)| *state != AttackState::None)
    }

    /// Whether any attack is so far, with what is held somewhere or with anything.
    fn has(&self, index: Option<EquipIndex>, is_so: fn(AttackState) -> bool) -> bool {
        match index {
            Some(index) => is_so(self.state(index)),
            None => self.attacks().any(|(_, state)| is_so(state)),
        }
    }

    /// Whether somebody attacks, with what is held somewhere or with anything.
    pub fn is_attacking(&self, index: Option<EquipIndex>) -> bool {
        self.has(index, |state| state != AttackState::None)
    }

    /// Whether an attack [has just begun](AttackState::is_beginning).
    pub fn is_starting(&self, index: Option<EquipIndex>) -> bool {
        self.has(index, AttackState::is_beginning)
    }

    /// Whether an attack [is under way](AttackState::is_under_way).
    pub fn is_under_way(&self, index: Option<EquipIndex>) -> bool {
        self.has(index, AttackState::is_under_way)
    }

    /// Whether somebody [shoots or throws](AttackState::is_ranged).
    pub fn is_ranged(&self, index: Option<EquipIndex>) -> bool {
        self.has(index, AttackState::is_ranged)
    }

    /// Whether [a shot or throw](AttackState::is_shot) is under way.
    pub fn is_shooting(&self, index: Option<EquipIndex>) -> bool {
        self.has(index, AttackState::is_shot)
    }

    /// Whether somebody attacks from behind cover without a look over their sights.
    pub fn fires_blindly(&self, is_in_cover: bool, gun: GunState) -> bool {
        is_in_cover && self.is_attacking(None) && !gun.is_sighted()
    }

    /// Whether somebody strikes with full force. `attack` is what they strike with, if it is known.
    pub fn is_power_attack(&self, attack: Option<&Attack>) -> bool {
        /// The flag of such an attack.
        const POWER: u32 = 1 << 2;
        self.strike != AttackState::None && attack.is_some_and(|attack| attack.flags & POWER != 0)
    }

    /// Where somebody holds the first thing to shoot with.
    pub fn shooter(&self) -> Option<EquipIndex> {
        self.weapons.iter().find(|held| held.is_shooter()).map(|held| held.index)
    }

    /// Where somebody holds the first weapon whose attack is so far.
    pub fn index_of(&self, state: AttackState) -> Option<EquipIndex> {
        self.weapons.iter().find(|held| held.state == state).map(|held| held.index)
    }

    /// What ends the attacks with what is held somewhere, or all of them, at the next moment that suits. Blows cannot
    /// be ended like this. `bare` is where somebody has their fists.
    pub fn stop(&self, index: Option<EquipIndex>, bare: EquipIndex) -> Vec<Ending> {
        let end = |index, state| {
            let act = match state {
                AttackState::BowDraw | AttackState::BowAttached | AttackState::BowDrawn => Act::LowerBow,
                AttackState::Fire | AttackState::Firing | AttackState::Fired => Act::StopFiring,
                _ => return None,
            };
            Some(Ending::Act(act, index))
        };
        match index {
            Some(index) => end(index, self.state(index)).into_iter().collect(),
            None => {
                let attacks = self.attacks().map(|(held, state)| (held.map_or(bare, |held| held.index), state));
                attacks.filter_map(|(index, state)| end(index, state)).collect()
            }
        }
    }

    /// Breaks off all attacks at once, as when somebody staggers.
    pub fn interrupt(&mut self, bare: EquipIndex) -> Vec<Interruption> {
        let attacks = self.attacks().map(|(held, state)| (held.copied(), state)).collect::<Vec<_>>();
        let interrupt = |(held, state): (Option<Held>, AttackState)| {
            let index = held.map_or(bare, |held| held.index);
            let ending = match state {
                AttackState::BowAttached | AttackState::BowDrawn | AttackState::Fire | AttackState::Firing => {
                    Ending::Act(Act::LowerBow, index)
                }
                _ if held.is_some_and(|held| held.is_automatic && held.use_of == Use::Strike) => Ending::Release,
                _ => Ending::Halt,
            };
            let has_arrow = matches!(
                state,
                AttackState::BowDraw | AttackState::BowAttached | AttackState::BowDrawn | AttackState::BowReleasing
            );
            let has_sound = self.set_state(index, AttackState::None);
            Interruption { index, ending, has_sound, has_arrow }
        };
        attacks.into_iter().map(interrupt).collect()
    }

    /// Whether somebody can strike now.
    pub fn can_strike(&self, freedom: Freedom) -> bool {
        let is_free = matches!(self.strike, AttackState::None | AttackState::NextAttack);
        freedom.may_attack() && !freedom.is_helpless && is_free && !self.is_starting(None)
    }

    /// Whether somebody can shoot with what is held somewhere now.
    pub fn can_shoot(&self, index: EquipIndex, freedom: Freedom) -> bool {
        let state = self.state(index);
        let is_free = matches!(state, AttackState::None | AttackState::BowNextAttack | AttackState::Fired);
        freedom.may_attack() && is_free
    }

    /// Whether somebody can throw what is held somewhere now.
    pub fn can_throw(&self, index: EquipIndex, freedom: Freedom) -> bool {
        freedom.may_attack() && freedom.gun != GunState::Reloading && !self.is_starting(Some(index))
    }

    /// Whether somebody can strike with a shield or a gun now.
    pub fn can_bash(&self, freedom: Freedom) -> bool {
        freedom.may_attack() && self.strike == AttackState::None
    }

    /// Whether somebody can parry now.
    pub fn can_parry(&self, freedom: Freedom) -> bool {
        !freedom.is_staggered && !matches!(self.strike, AttackState::Draw | AttackState::Swing)
    }
}

impl Freedom {
    fn may_attack(self) -> bool {
        self.is_ready && !self.is_forbidden
    }
}

/// What moves a gun from one way to hold it to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunMove {
    /// Takes it before the eyes.
    Sight,
    /// Takes it from the eyes.
    LeaveSight,
    /// Turns the muzzle down.
    LowerMuzzle,
    /// Holds it without any care.
    Relax,
    /// Holds it ready to raise it.
    Alert,
    /// Raises it.
    Ready,
}

/// What the movements of somebody say about their gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GunPose {
    /// How they hold it, as the rest of the game has it.
    pub state: GunState,
    /// Whether the movements have the muzzle down.
    pub is_down: bool,
    /// How they hold it otherwise: 2 without care, 1 on guard, and anything else ready.
    pub care: i32,
}

/// The body of somebody who changes how they hold a gun.
pub trait Gunman {
    /// Ends all attacks at the next moment that suits, as [`Hands::stop`] says.
    fn stop_attacks(&mut self);
    /// Moves the gun. Says whether there is an animation for it.
    fn move_gun(&mut self, movement: GunMove) -> bool;
    /// Lets the movements keep the muzzle down, or no longer.
    fn keep_down(&mut self, is_down: bool);
}

impl GunPose {
    /// How somebody holds the gun, as others see it.
    fn seen(self) -> GunState {
        match self {
            Self { state, .. } if state.is_sighted() => GunState::Sighted,
            Self { is_down: true, .. } => GunState::Down,
            Self { care: 2, .. } => GunState::Relaxed,
            Self { care: 1, .. } => GunState::Alert,
            _ => GunState::Ready,
        }
    }

    /// Lets somebody hold their gun in another way. Says whether they can, which they also do if they hold it so
    /// already.
    pub fn change(self, wanted: GunState, is_player: bool, gunman: &mut impl Gunman) -> bool {
        let seen = self.seen();
        if wanted == seen {
            return true;
        }
        let movement = match wanted {
            GunState::Sighted => Some(GunMove::Sight),
            GunState::Down => {
                if !is_player {
                    gunman.stop_attacks();
                }
                Some(GunMove::LowerMuzzle)
            }
            GunState::Relaxed => Some(GunMove::Relax),
            GunState::Alert => Some(GunMove::Alert),
            GunState::Ready => Some(GunMove::Ready),
            GunState::None | GunState::Reloading | GunState::Firing | GunState::FiringSighted => None,
        };
        let mut can_move = movement.is_none_or(|movement| gunman.move_gun(movement));
        // Whoever aims or has the muzzle down ends that as well, even if they have raised the gun already. The
        // original does both, and only the second animation says whether it worked.
        if matches!(wanted, GunState::None | GunState::Relaxed | GunState::Alert | GunState::Ready)
            && let Some(movement) = self.ending()
        {
            can_move = gunman.move_gun(movement);
        }
        if seen == GunState::Down || wanted == GunState::Down {
            gunman.keep_down(wanted == GunState::Down);
        }
        can_move
    }

    /// What ends aiming, or having the muzzle down.
    fn ending(self) -> Option<GunMove> {
        match self.state {
            GunState::Sighted | GunState::FiringSighted => Some(GunMove::LeaveSight),
            GunState::Down => Some(GunMove::LowerMuzzle),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Hands, Held, Use};
    use crate::combat::attacks::{AttackState, EquipIndex, GunState};

    #[test]
    fn a_shot_belongs_to_a_gun_and_a_blow_to_the_body() {
        let gun = EquipIndex(0);
        let held = Held { index: gun, use_of: Use::Shoot, is_automatic: false, state: AttackState::None };
        let mut hands = Hands::new(vec![held]);
        hands.set_state(gun, AttackState::Firing);
        assert_eq!((hands.state(gun), hands.strike()), (AttackState::Firing, AttackState::None));
        assert!(hands.is_shooting(None) && hands.fires_blindly(true, GunState::Ready));
        assert!(!hands.fires_blindly(true, GunState::Sighted) && !hands.fires_blindly(false, GunState::Ready));

        hands.clear();
        assert!(!hands.is_attacking(None));
        hands.set_state(EquipIndex(1), AttackState::Bash);
        assert_eq!(hands.strike(), AttackState::Bash);
    }
}
