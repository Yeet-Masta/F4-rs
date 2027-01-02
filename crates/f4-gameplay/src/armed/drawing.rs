//! Taking a weapon out and putting it away.
//!
//! Who wants their weapon out asks for the animation. If that cannot begin, they go on wanting it, and ask again in
//! each frame ([`Armament::update`]). The animation says when the weapon is in the hand ([`Armament::drawn`]) or away
//! ([`Armament::put_away`]).

use f4_ai::{
    combat::attacks::EquipIndex,
    life::{Posture, Weapon},
};
use f4_core::settings::settings;
use f4_forms::{Link, sound::Sound};

use super::{Action, Deed, Hidden, Others, Reason};

settings! {
    /// How long drawing may take.
    pub struct DrawingRules {
        /// How many seconds the player waits for the animation that they asked for, before their weapon is out or away
        /// without it.
        player_waits: f32 = Ini("fPlayerCharacterDrawSheatheTimeout:Animation", 3.0),
    }
}

/// How the player waits for a weapon that does not come out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patience {
    /// How many seconds are left. Negative if they do not wait.
    left: f32,
}

impl Default for Patience {
    fn default() -> Self {
        Self { left: f32::MIN }
    }
}

impl Patience {
    /// How many seconds are left. Negative if the player does not wait.
    pub fn left(self) -> f32 {
        self.left
    }
}

/// A weapon in somebody's hands, as far as drawing it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    /// Where it is held.
    pub index: EquipIndex,
    /// The sound that it makes while it is out and nothing happens.
    pub hum: Option<Link<Sound>>,
    /// How strong the next shot is, if it can be charged.
    pub power: Option<f32>,
}

/// What one has to know about somebody who draws.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Bearer<'a> {
    /// Whether it is the player.
    pub is_player: bool,
    /// Whether they think, which also those far away do.
    pub thinks: bool,
    /// Whether they are so near that what they hold is known.
    pub is_near: bool,
    /// Whether a command of the player has them put on or take off something now.
    pub obeys_command: bool,
    /// Whether the camera looks at them, or they ride something.
    pub is_followed_by_camera: bool,
    /// The weapons in their hands, in the order in which they were taken.
    pub weapons: &'a [Carried],
    /// Whether there is a spell in the left and in the right hand.
    pub spells: [bool; 2],
}

/// What somebody does with their weapon, and everybody who has to do something about it.
#[derive(Debug)]
pub struct Armament<'a, O> {
    /// What one has to know about them.
    pub bearer: Bearer<'a>,
    /// What they do with their body.
    pub posture: &'a mut Posture,
    /// Whether one sees their weapons.
    pub hidden: &'a mut Hidden,
    /// How long the player waits.
    pub patience: &'a mut Patience,
    /// Those who act on it.
    pub others: &'a mut O,
}

/// Whether somebody can have a weapon out. Who swims cannot unless their race fights in water, and nobody can who sits
/// or sleeps.
pub fn can_draw(swims: bool, race_fights_in_water: bool, uses_furniture: bool) -> bool {
    (!swims || race_fights_in_water) && !uses_furniture
}

impl<O: Others> Armament<'_, O> {
    /// Begins to draw or to put away, or keeps the wish for it if the animation cannot begin now.
    pub fn want(&mut self, rules: &DrawingRules, is_out: bool) {
        if self.bearer.is_player { self.let_player(rules, is_out) } else { self.let_somebody(is_out) }
    }

    fn let_somebody(&mut self, is_out: bool) {
        let weapon = self.posture.weapon;
        let (taken_back, done, action, wish) = if is_out {
            (Weapon::WantsToPutAway, [Weapon::Drawing, Weapon::Out], Action::Draw, Weapon::WantsToDraw)
        } else {
            (Weapon::WantsToDraw, [Weapon::PuttingAway, Weapon::Away], Action::PutAway, Weapon::WantsToPutAway)
        };
        if weapon == taken_back {
            self.set(done[1]);
            return;
        }
        if done.contains(&weapon) {
            return;
        }
        if self.others.animate(action, self.posture) {
            self.go_on(done);
            self.others.act(Deed::UpdateMovementType);
        } else {
            self.set(wish);
        }
    }

    fn let_player(&mut self, rules: &DrawingRules, is_out: bool) {
        let (done, action) = if is_out {
            ([Weapon::Drawing, Weapon::Out], Action::Draw)
        } else {
            ([Weapon::PuttingAway, Weapon::Away], Action::PutAway)
        };
        if done.contains(&self.posture.weapon) || !self.others.animate(action, self.posture) {
            return;
        }
        // Plugins can have a race do something else instead of putting a weapon away.
        if is_out || self.others.is_unequipping() {
            self.go_on(done);
            if self.posture.weapon == done[0] {
                self.patience.left = rules.player_waits;
            }
            self.others.act(Deed::Yield(!is_out));
        }
        self.others.act(Deed::UpdateMovementType);
    }

    /// The animation has begun. It may have been so short that the weapon is there already.
    fn go_on(&mut self, [on_the_way, there]: [Weapon; 2]) {
        self.set(if self.posture.weapon == there { there } else { on_the_way });
    }

    fn set(&mut self, weapon: Weapon) {
        self.posture.weapon = weapon;
        if self.bearer.is_player {
            self.others.act(Deed::TellWeaponState);
        }
    }

    /// Lets the seconds of a frame pass for a player who waits. If an animation never says that it is done, the weapon is
    /// out all the same, or away if not even that can be shown.
    pub fn wait(&mut self, seconds: f32) {
        if self.patience.left <= 0.0 {
            return;
        }
        self.patience.left -= seconds;
        if self.patience.left <= 0.0 {
            self.set(Weapon::Out);
            if !self.others.animate(Action::HoldAtOnce, self.posture) {
                self.finish(false);
            }
            self.patience.left = f32::MIN;
        }
    }

    /// Asks again for what could not begin before, and shows how far weapons are charged. Once in each frame.
    pub fn update(&mut self, rules: &DrawingRules) {
        match self.posture.weapon {
            Weapon::WantsToDraw => self.want(rules, true),
            Weapon::WantsToPutAway => self.want(rules, false),
            Weapon::Away | Weapon::Drawing | Weapon::Out | Weapon::PuttingAway => {}
        }
        for weapon in self.bearer.weapons {
            if let Some(power) = weapon.power {
                self.others.act(Deed::ShowPower { index: weapon.index, power });
            }
        }
    }

    /// The animation has the weapon in the hand.
    pub fn drawn(&mut self) {
        let Bearer { thinks, is_near, obeys_command, .. } = self.bearer;
        if thinks {
            self.show(is_near, Reason::Animation);
            if obeys_command
                || !matches!(self.posture.weapon, Weapon::Out | Weapon::WantsToPutAway | Weapon::PuttingAway)
            {
                self.show(is_near, Reason::PutAway);
                if obeys_command {
                    self.others.act(Deed::EndCommand);
                }
            }
        }
        self.finish(true);
        if thinks {
            for &Carried { index, hum, .. } in self.bearer.weapons {
                self.others.act(Deed::HangWeapon { index, is_out: true });
                self.others.act(Deed::TellDrawn { index, is_out: true });
                if let Some(sound) = hum {
                    self.others.act(Deed::StartHum { index, sound });
                }
            }
            if self.bearer.is_player {
                self.others.act(Deed::ShowShield);
                self.others.act(Deed::LightTorch);
            }
            if self.bearer.is_followed_by_camera {
                self.others.act(Deed::TellCamera { is_out: true });
            }
        }
    }

    /// The animation has put the weapon away.
    pub fn put_away(&mut self) {
        let Bearer { thinks, is_near, .. } = self.bearer;
        if thinks
            && is_near
            && matches!(self.posture.weapon, Weapon::Out | Weapon::WantsToPutAway | Weapon::PuttingAway)
            && self.hidden.hide(Reason::PutAway)
        {
            self.others.act(Deed::ShowWeapons(false));
        }
        self.finish(false);
        if thinks {
            for &Carried { index, .. } in self.bearer.weapons {
                self.others.act(Deed::HangWeapon { index, is_out: false });
                self.others.act(Deed::TellDrawn { index, is_out: false });
                self.others.act(Deed::EndHum(index));
            }
            if self.bearer.is_player {
                self.others.act(Deed::LightTorch);
            }
        }
        if self.bearer.is_followed_by_camera {
            self.others.act(Deed::TellCamera { is_out: false });
        }
    }

    fn show(&mut self, is_near: bool, reason: Reason) {
        if is_near && self.hidden.show(reason) {
            self.others.act(Deed::ShowWeapons(true));
        }
    }

    /// The weapon and the magic in both hands are out or away now, with or without an animation.
    pub fn finish(&mut self, is_out: bool) {
        let Bearer { is_player, thinks, weapons, spells, .. } = self.bearer;
        if is_player {
            self.patience.left = f32::MIN;
        }
        for (hand, _) in (0..).zip(spells).filter(|(_, has_spell)| *has_spell) {
            self.others.act(Deed::ShowMagic { hand, is_out });
            if !is_out {
                self.others.act(Deed::InterruptSpell { hand });
            }
        }
        self.others.act(Deed::SetMagicReady(is_out && spells.contains(&true)));
        if !is_player && is_out && thinks {
            // Nobody else waits for a weapon that was empty when they put it away.
            for weapon in weapons {
                self.others.act(Deed::Load(weapon.index));
            }
        }
        self.others.act(Deed::ForgetWeight);
        self.posture.weapon.finish(is_out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An animation that never says that it is done.
    struct Stuck {
        can_hold_at_once: bool,
        deeds: Vec<Deed>,
    }

    impl Others for Stuck {
        fn act(&mut self, deed: Deed) {
            self.deeds.push(deed);
        }

        fn animate(&mut self, action: Action, _posture: &mut Posture) -> bool {
            action == Action::Draw || self.can_hold_at_once
        }

        fn is_unequipping(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_player_does_not_wait_forever() {
        for can_hold_at_once in [false, true] {
            let mut others = Stuck { can_hold_at_once, deeds: Vec::new() };
            let mut posture = Posture::default();
            let (mut hidden, mut patience) = (Hidden::default(), Patience::default());
            let mut player = Armament {
                bearer: Bearer { is_player: true, ..Bearer::default() },
                posture: &mut posture,
                hidden: &mut hidden,
                patience: &mut patience,
                others: &mut others,
            };
            player.want(&DrawingRules { player_waits: 1.0 }, true);
            player.wait(0.75);
            assert_eq!(player.posture.weapon, Weapon::Drawing);
            assert!(player.patience.left() > 0.0);

            player.wait(0.25);
            assert_eq!(player.posture.weapon, if can_hold_at_once { Weapon::Out } else { Weapon::Away });
            assert!(player.patience.left() < 0.0);

            player.others.deeds.clear();
            player.wait(9.0);
            assert!(player.others.deeds.is_empty(), "the player waits for nothing");
        }
    }
}
