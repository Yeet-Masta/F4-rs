//! How somebody holds a gun while they do not shoot: lowered where a wall is in the way, and at ease after a while.
//!
//! The player looks for walls in another way, which is in [`sights`](super::sights).

use f4_ai::life::{Gun, Posture, Stance};
use f4_core::settings::settings;
use f4_world::time::{Clock, TimeStamp, Timer};
use glam::Vec3;

use super::muzzle::Barrel;

settings! {
    /// How people hold their guns.
    pub struct HoldingRules {
        /// Seconds until the next look for a wall, for a raised gun outside of a fight.
        pause_raised: f32 = Game("fGunDownUpdateTimeUp", 0.1),
        /// The same for a lowered gun.
        pause_lowered: f32 = Game("fGunDownUpdateTimeDown", 1.5),
        /// The same for a raised gun in a fight.
        pause_raised_in_fight: f32 = Game("fGunDownCombatUpdateTimeUp", 0.05),
        /// The same for a lowered gun in a fight.
        pause_lowered_in_fight: f32 = Game("fGunDownCombatUpdateTimeDown", 0.25),
        /// Seconds until the next try if one could not look at all.
        pause_without_look: f32 = Game("fGunDownRetryTime", 1.0),
        /// How thick the line along the gun is, if it is raised.
        thickness_raised: f32 = Game("fGunDownCollisionRadiusUp", 2.0),
        /// The same if it is lowered. It is thicker, so that one does not raise the gun too early.
        thickness_lowered: f32 = Game("fGunDownCollisionRadiusDown", 10.0),
        /// How far above the gun the line is.
        height_above_gun: f32 = Game("fGunDownCollisionVerticalOffset", 4.0),
        /// Seconds until somebody is at ease.
        eases_after: f32 = Game("fGunRelaxedWaitTime", 2.5),
        /// The same for the player.
        player_eases_after: f32 = Game("fGunPlayerRelaxedWaitTime", 6.0),
        /// The same for everybody while the player talks with somebody.
        eases_in_talk_after: f32 = Game("fAIDialogueGunDownTimer", 0.5),
    }
}

/// What is kept about how somebody holds their gun. Only those who are very near have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    /// When to look for a wall again.
    next_look: Timer,
    /// The look that physics has not answered yet.
    look: Option<Look>,
    /// When they did anything else with their gun for the last time.
    changed: TimeStamp,
}

/// The number of a question to physics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look(pub u64);

/// What physics says to a [`Look`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Nothing yet.
    Pending,
    /// Whether something is in the way.
    Known {
        /// Whether something is.
        is_blocked: bool,
    },
    /// There is no such question.
    Lost,
}

/// A thick line along a gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// Where the muzzle is.
    pub muzzle: Vec3,
    /// Where the hand or the body is.
    pub hand: Vec3,
    /// How thick it is.
    pub radius: f32,
    /// Whether they fight. Then other people are not in the way.
    pub is_in_fight: bool,
}

/// What others do for how somebody holds their gun.
pub trait Handling {
    /// Where the gun is, or nothing if they have none or cannot be seen.
    fn barrel(&mut self) -> Option<Barrel>;

    /// Asks physics what is in the way, from the muzzle back to the hand.
    fn look(&mut self, line: Line) -> Option<Look>;

    /// What came out of it.
    fn answer(&mut self, look: Look) -> Answer;

    /// Lets them hold the gun in another way. [`Gun::None`] is for raising it. Returns whether the animation begins.
    fn change(&mut self, gun: Gun, posture: &mut Posture) -> bool;
}

/// What one has to know about somebody with a gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Bearer {
    /// Whether it is the player.
    pub is_player: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they use furniture, or ride something.
    pub uses_something: bool,
    /// Whether they fight anybody.
    pub is_in_combat: bool,
    /// Whether they fight, and do not only look for somebody.
    pub is_in_active_combat: bool,
    /// Whether the player talks with anybody.
    pub player_talks: bool,
}

impl Hold {
    /// They do something else with their gun now, so that the time until they are at ease begins anew.
    pub fn note_change(&mut self, clock: Clock) {
        self.changed = TimeStamp::now(clock);
    }

    /// Lowers, raises or eases the gun if it is time. Once in each frame.
    pub fn update(
        &mut self,
        rules: &HoldingRules,
        bearer: &Bearer,
        posture: &mut Posture,
        clock: Clock,
        others: &mut impl Handling,
    ) {
        if bearer.is_dead {
            return;
        }
        let is_in_cover = match posture.stance {
            Stance::VeryLowCover | Stance::LowCover | Stance::MiddleCover | Stance::HighCover => true,
            Stance::Normal | Stance::Sneaking => false,
        };
        if self.next_look.is_over(clock) && !is_in_cover && !bearer.is_player && !bearer.uses_something {
            self.avoid_walls(rules, bearer.is_in_combat, posture, clock, others);
        }
        self.ease(rules, bearer, posture, clock, others);
    }

    fn avoid_walls(
        &mut self,
        rules: &HoldingRules,
        is_in_fight: bool,
        posture: &mut Posture,
        clock: Clock,
        others: &mut impl Handling,
    ) {
        let mut is_lowered = posture.gun == Gun::Down;
        if let Some(look) = self.look {
            let answer = others.answer(look);
            if answer == Answer::Pending {
                return;
            }
            if answer == (Answer::Known { is_blocked: !is_lowered }) {
                // The original asks for the way in which the gun is held already. So people other than the player never
                // lower it for a wall, and only the next pause is another one.
                let wanted = if is_lowered { Gun::Down } else { Gun::None };
                if others.change(wanted, posture) {
                    is_lowered = !is_lowered;
                }
            }
            self.look = None;
            let pause = match (is_in_fight, is_lowered) {
                (false, false) => rules.pause_raised,
                (false, true) => rules.pause_lowered,
                (true, false) => rules.pause_raised_in_fight,
                (true, true) => rules.pause_lowered_in_fight,
            };
            self.next_look = Timer::start(pause, clock);
            return;
        }

        self.look = others.barrel().and_then(|barrel| {
            let [muzzle, hand] = barrel.line(is_lowered, rules.height_above_gun)?;
            let radius = if is_lowered { rules.thickness_lowered } else { rules.thickness_raised };
            others.look(Line { muzzle, hand, radius, is_in_fight })
        });
        if self.look.is_none() {
            self.next_look = Timer::start(rules.pause_without_look, clock);
        }
    }

    fn ease(
        &mut self,
        rules: &HoldingRules,
        bearer: &Bearer,
        posture: &mut Posture,
        clock: Clock,
        others: &mut impl Handling,
    ) {
        let pause = if bearer.player_talks {
            rules.eases_in_talk_after
        } else if bearer.is_player {
            rules.player_eases_after
        } else {
            rules.eases_after
        };
        if (bearer.is_player || !bearer.is_in_active_combat)
            && matches!(posture.gun, Gun::Alert | Gun::Ready)
            && self.changed.elapsed(clock) > pause
            && !others.change(Gun::Relaxed, posture)
        {
            self.note_change(clock);
        }
    }
}
