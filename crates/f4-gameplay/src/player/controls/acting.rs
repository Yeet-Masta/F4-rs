//! How an action of the player is carried out: by whom, at whom, and what follows from it.

use f4_world::{ActorKey, ReferenceKey};

use super::{Play, recent::PlayerAction};

/// Whom or what an action is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Who is in front of the player, within reach of their weapon.
    Opponent,
    /// What they look at.
    Picked,
}

/// Something that the player hears or sees when an action begins, or fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// They reload, which the HUD wants to know. It hears of it also if it fails.
    Reloads,
    /// The weapon clicks without ammunition.
    Clicks,
    /// They breathe heavily, as they have no action points.
    Breathes,
}

/// What matters of who carries the weapon that the player fires.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shooter {
    /// Whether it is a gun that clicks or is reloaded if nothing is in it. Those that charge while they reload do not.
    pub has_simple_gun: bool,
    /// Whether there is ammunition for it.
    pub has_ammunition: bool,
    /// How many rounds are in it.
    pub rounds: u32,
    /// Action points that are left.
    pub points: f32,
}

/// Everybody whom an action of the player can concern.
pub trait Stage {
    /// Whom or what an action of this kind is for.
    fn target(&self, aim: Aim) -> Option<ReferenceKey>;

    /// Whether new weapons of somebody are still being loaded.
    fn is_loading(&self, actor: ActorKey) -> bool;

    /// Starts the animation of an action, and says whether there was one.
    fn start(&mut self, actor: ActorKey, play: Play, target: Option<ReferenceKey>) -> bool;

    /// The player has started it: ask [`Weapon::begins`] what follows.
    fn begun(&mut self, play: Play);

    /// Who does what the player's controls say, which can be somebody else.
    fn shooter(&self) -> Option<Shooter>;

    /// Lets the player know.
    fn notice(&mut self, notice: Notice);
}

/// Carries out an action by everybody who follows the player's controls. Gives back whether the player did it.
pub fn act(play: Play, player: ActorKey, followers: &[ActorKey], stage: &mut impl Stage) -> bool {
    if play == Play::Reload {
        stage.notice(Notice::Reloads);
    }
    let is_firing = matches!(play, Play::FireSingle | Play::FireCharge | Play::FireChargeHold | Play::FireAutomatic);
    let aim = aim(play);
    let target = aim.and_then(|aim| stage.target(aim));
    let needs_weapon = aim == Some(Aim::Opponent);

    let mut has_acted = false;
    for &actor in followers {
        let is_ready = !stage.is_loading(actor);
        let can_start = is_ready || !needs_weapon;
        let acts = (can_start && stage.start(actor, play, target))
            || (is_ready && target.is_some() && stage.start(actor, play, None));
        if !acts {
            explain(is_firing && is_ready, player, followers, stage);
        } else if actor == player {
            stage.begun(play);
            has_acted = true;
        }
    }
    has_acted
}

/// An action did not work: the player reloads, or hears why.
fn explain(can_fire: bool, player: ActorKey, followers: &[ActorKey], stage: &mut impl Stage) {
    let Some(shooter) = stage.shooter() else { return };
    if can_fire && shooter.has_simple_gun {
        if !shooter.has_ammunition {
            act(Play::FireEmpty, player, followers, stage);
            stage.notice(Notice::Clicks);
        } else if shooter.rounds == 0 {
            act(Play::Reload, player, followers, stage);
        }
    } else if shooter.points <= 0.0 {
        stage.notice(Notice::Breathes);
    }
}

fn aim(play: Play) -> Option<Aim> {
    match play {
        Play::FireSingle
        | Play::FireCharge
        | Play::FireChargeHold
        | Play::FireAutomatic
        | Play::LeftAttack
        | Play::RightAttack
        | Play::DualAttack
        | Play::LeftPowerAttack
        | Play::RightPowerAttack
        | Play::DualPowerAttack
        | Play::RightSyncAttack
        | Play::Melee => Some(Aim::Opponent),
        Play::Activate | Play::BeginLongUse | Play::EndLongUse => Some(Aim::Picked),
        Play::LeftRelease
        | Play::RightRelease
        | Play::RightInterrupt
        | Play::DualRelease
        | Play::Sneak
        | Play::SprintStart
        | Play::SprintStop
        | Play::Reload
        | Play::FireEmpty
        | Play::Throw
        | Play::LeaveOtherWay => None,
    }
}

/// What the player has in the hand that an action is for, and how far their attack is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weapon {
    /// The kind of the weapon, as its record has it, if there is one.
    pub kind: Option<i8>,
    /// How far the attack is, by the number that animations have for it.
    pub attack_state: u32,
    /// Whether the player fights with somebody.
    pub is_in_combat: bool,
}

/// What the rest of the game hears of an attack of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consequence {
    /// The player shouts, as for a bash with all their strength.
    ShoutsAtBash,
    /// The player shouts, as for a blow.
    ShoutsAtBlow {
        /// Whether it is a power attack.
        is_power_attack: bool,
    },
    /// V.A.T.S. may show it.
    TellVats {
        /// Whether the other one has an animation that belongs to it.
        is_together: bool,
        /// Who is hit.
        target: Option<ReferenceKey>,
    },
    /// Others can remark on it for a while: [`Recent::add`](super::recent::Recent::add).
    Note(PlayerAction),
    /// Who listens hears which weapon was used.
    TellOfAttack,
    /// The sounds of firing are loaded.
    PrepareSounds,
}

impl Weapon {
    /// The kinds for a fight at close quarters, from bare hands on.
    const CLOSE: std::ops::RangeInclusive<i8> = -1..=6;
    /// Bows, staffs and guns.
    const FAR: std::ops::RangeInclusive<i8> = 7..=9;

    /// What follows when the player begins an action, for the weapon in the hand that it uses. `target` is whom it is
    /// for, and `is_together` whether the animation has a part for them.
    pub fn begins(&self, play: Play, target: Option<ReferenceKey>, is_together: bool) -> Vec<Consequence> {
        /// A bash.
        const BASHES: u32 = 6;
        /// From drawing back to the blow.
        const STRIKES: std::ops::RangeInclusive<u32> = 1..=2;

        let mut consequences = Vec::new();
        let is_power_attack = matches!(play, Play::LeftPowerAttack | Play::RightPowerAttack | Play::DualPowerAttack);
        if is_power_attack && self.attack_state == BASHES {
            consequences.push(Consequence::ShoutsAtBash);
        }
        match play {
            Play::LeftPowerAttack
            | Play::RightPowerAttack
            | Play::DualPowerAttack
            | Play::LeftAttack
            | Play::RightAttack => {
                let is_close = self.kind.is_some_and(|kind| Self::CLOSE.contains(&kind))
                    || (self.kind.unwrap_or(0) == 0 && play == Play::RightAttack);
                if STRIKES.contains(&self.attack_state) && is_close {
                    consequences.push(Consequence::TellVats { is_together, target });
                }
            }
            Play::RightRelease if self.kind.is_some_and(|kind| Self::FAR.contains(&kind)) => {
                if !self.is_in_combat {
                    consequences.push(Consequence::Note(PlayerAction::Shooting));
                }
                consequences.push(Consequence::TellVats { is_together, target });
                consequences.push(Consequence::TellOfAttack);
            }
            Play::FireSingle | Play::FireCharge | Play::FireAutomatic if self.kind.is_some() => {
                consequences.push(Consequence::TellVats { is_together: false, target: None });
                consequences.push(Consequence::TellOfAttack);
            }
            Play::Reload if self.kind.is_some() => consequences.push(Consequence::PrepareSounds),
            _ => {}
        }
        consequences
    }

    /// What follows when the player swings it.
    pub fn swings(&self, is_power_attack: bool) -> Vec<Consequence> {
        if self.kind.is_none() {
            return Vec::new();
        }
        let note = (!self.is_in_combat).then_some(Consequence::Note(PlayerAction::Swinging));
        note.into_iter().chain([Consequence::ShoutsAtBlow { is_power_attack }, Consequence::TellOfAttack]).collect()
    }
}
