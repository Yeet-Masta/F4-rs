//! Moving somebody to their target, so that their blow reaches it.
//!
//! The player is moved for blows, and the Mysterious Stranger comes near whomever they shoot at. The way is looked for
//! meanwhile, and both stand at its end a moment later.

use f4_core::settings::settings;
use f4_forms::equipment::WeaponKind;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    chance::strikes,
    stage::{Order, Stage},
};

settings! {
    /// How near somebody is moved to their target.
    pub struct WarpSettings {
        /// Factor for the reach of bare hands.
        hands: f32 = Game("fVATSH2HWarpDistanceMult", 0.5),
        /// Factor for the reach of weapons to strike with.
        weapons: f32 = Game("fVATSMeleeWarpDistanceMult", 0.5),
        /// How far away the Stranger stands at least.
        stranger: f32 = Game("fVATSStrangerDistance", 256.0),
        /// And at most.
        stranger_most: f32 = Game("fVATSStrangerMaxDistance", 1000.0),
        /// After how many seconds nobody waits for a way any more.
        patience: f32 = Ini("fVATSPathGenTimeMax:VATS", 1.0),
        /// How far above somebody who flies the ground may be that counts as theirs.
        above: f32 = Game("fVATSTargetMaxNavmeshZOffsetAbove", 200.0),
        /// And how far below.
        below: f32 = Game("fVATSTargetMaxNavmeshZOffsetBelow", 30.0),
    }
}

/// A way that somebody needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// Who goes.
    pub who: ReferenceKey,
    /// To whom.
    pub target: ReferenceKey,
    /// How near.
    pub near: Near,
}

/// How near somebody goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Near {
    /// As near as this.
    Reach(f32),
    /// To any place between these distances. The original also looks whether they see the target from there, but takes
    /// the place whatever it finds.
    Between {
        /// The least distance.
        least: f32,
        /// The greatest distance.
        most: f32,
    },
}

/// What became of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// Nobody knows yet.
    Pending,
    /// There is none, or nobody looks for one.
    None,
    /// It is there.
    Way {
        /// How long it is.
        length: f32,
        /// The place on it that is as far before its end as [`Near::Reach`] says, if it is that long.
        before_end: Option<Vec3>,
        /// Its goal.
        goal: Option<Vec3>,
    },
}

/// What became of the wish for a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Search {
    /// Somebody looks for it.
    Begun,
    /// Nobody does, as somebody is on no mesh, for example.
    Failed,
}

/// What is known of the way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warp {
    /// How near the target it ends. Nothing for one that may end anywhere near.
    reach: Option<f32>,
    place: Option<Vec3>,
    waits: bool,
    waited: f32,
}

impl WarpSettings {
    /// How near somebody goes for a blow with a reach. Nothing stands for bare hands.
    pub(super) fn reach(&self, kind: Option<Option<WeaponKind>>, reach: f32) -> f32 {
        match kind {
            None => reach * self.hands,
            Some(kind) if strikes(kind) => reach * self.weapons,
            Some(_) => reach,
        }
    }

    /// How near the Mysterious Stranger comes.
    pub(super) fn of_stranger(&self) -> Near {
        Near::Between { least: self.stranger, most: self.stranger_most }
    }
}

impl Warp {
    /// Whether the way is still being looked for.
    pub(super) fn waits(&self) -> bool {
        self.waits
    }

    /// Begins to look for a way, if there is ground near the target.
    pub(super) fn look(&mut self, settings: &WarpSettings, stage: &mut dyn Stage, wanted: Wanted) {
        let Some((who, target)) = stage.body(wanted.who).zip(stage.body(wanted.target)) else { return };
        let height = if target.floats {
            stage.ground_near(wanted.target, [settings.above, settings.below])
        } else {
            Some(target.position.z)
        };
        let Some(height) = height else { return };
        let goal = target.position.with_z(height);
        (self.reach, self.place) = match wanted.near {
            Near::Reach(reach) => (Some(reach), Some(who.position)),
            Near::Between { .. } => (None, Some(goal)),
        };
        if stage.look_for_way(wanted, goal) == Search::Begun {
            (self.waits, self.waited) = (true, 0.0);
        }
    }

    /// Lets time pass. Says whether nothing is waited for any more.
    pub(super) fn update(&mut self, settings: &WarpSettings, stage: &mut dyn Stage, seconds: f32) -> bool {
        self.waited += seconds;
        let is_patient = settings.patience > self.waited;
        let answer = stage.found_way();
        self.waits = answer == Answer::Pending && is_patient;
        if let Answer::Way { length, before_end, goal } = answer
            && is_patient
        {
            let end = match self.reach {
                Some(reach) => before_end.filter(|_| length > reach),
                None => goal,
            };
            self.place = end.or(self.place);
        }
        !self.waits
    }

    /// Moves somebody to where the way ended, or else straight towards their target, or right to it.
    pub(super) fn go(&mut self, stage: &mut dyn Stage, who: ReferenceKey, target: Option<ReferenceKey>) {
        let place = self.place.take();
        let Some((target, body)) = target.and_then(|target| Some((target, stage.body(target)?))) else { return };
        let place = place.or_else(|| stage.straight_way(who, target, self.reach));
        stage.order(Order::Warp { who, to: place.unwrap_or(body.position), target });
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::equipment::WeaponKind;

    use super::WarpSettings;

    #[test]
    fn only_blows_bring_somebody_nearer() {
        let settings = WarpSettings::default();
        assert_eq!(settings.reach(None, 100.0), 50.0);
        assert_eq!(settings.reach(Some(Some(WeaponKind::Mace)), 100.0), 50.0);
        assert_eq!(settings.reach(Some(Some(WeaponKind::Gun)), 100.0), 100.0);
    }
}
