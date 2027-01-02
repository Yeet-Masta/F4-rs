//! Limbs that are off: where they are cut, and how the body gets to be without them.

use f4_core::settings::settings;
use f4_forms::body::BodyParts;
use f4_save::extra::{LostLimb, LostLimbs};

/// Who may lose limbs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Whole {
    /// Whether it is the player, who only loses them when dead.
    pub is_living_player: bool,
    /// Whether the setting `bDisableAllGore` is on.
    pub is_gore_off: bool,
    /// Whether nobody can kill them.
    pub is_essential: bool,
    /// Whether they are a child.
    pub is_child: bool,
    /// Whether they have a model.
    pub has_model: bool,
}

impl Whole {
    /// Whether a deadly hit can break limbs at all. Which ones is for `f4_scene::limbs::fate`.
    pub fn can_break(&self) -> bool {
        self.has_model && !self.is_living_player && !self.is_gore_off && !self.is_essential && !self.is_child
    }
}

/// Whether the perks of an attacker are asked for a spell (entry point 136), which is then cast on the body: if
/// the perk Bloody Mess lets an explosion burst its trunk.
pub fn casts_spell(is_explosion: bool, is_bloody_mess: bool, bursts_trunk: bool, has_attacker: bool) -> bool {
    is_explosion && is_bloody_mess && bursts_trunk && has_attacker
}

/// What was hit, for [`bone_to_cut`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck<B> {
    /// Physics does not say.
    Nothing,
    /// Only the body as a whole.
    Root,
    /// This bone.
    Bone(B),
}

/// The bone at which a limb comes off: the one that was hit, or else its own.
///
/// `is_forced` is for limbs that burst, that come off whole, or that are lost by Bloody Mess: they come off also if only
/// the body as a whole was hit. `own` is the bone of the limb among those that are kept for actors near the player, and
/// `named` looks it up by its name for those far away.
pub fn bone_to_cut<B>(
    struck: Struck<B>,
    is_forced: bool,
    own: Option<B>,
    named: impl FnOnce() -> Option<B>,
) -> Option<B> {
    match struck {
        Struck::Bone(bone) => Some(bone),
        Struck::Root if !is_forced => None,
        Struck::Root | Struck::Nothing => own.or_else(named),
    }
}

/// Whether the flesh at the ends of earlier cuts goes away before a limb comes off: if nothing stays of the body, or if
/// the trunk breaks for the second time.
pub fn clears_ends(kind: u8, was_cut: bool, without_body: bool) -> bool {
    const TRUNK: u8 = 0;
    was_cut && kind == TRUNK || without_body
}

/// Whether what follows this [segment](f4_forms::body::BodyPartNumbers::segment) of a mesh is on a limb that is off.
pub fn is_on_lost_limb(lost: &LostLimbs, parts: &BodyParts, segment: u8) -> bool {
    lost.lost.iter().filter_map(|limb| parts.part(limb.limb)).any(|part| part.numbers.segment == segment)
}

/// The limbs that a new model has to lose at once: those that burst or were taken away before. `is_shown` says whether
/// the model shows the end of this limb already.
pub fn to_remove<'a>(
    lost: &'a LostLimbs,
    parts: &'a BodyParts,
    is_shown: impl Fn(u8) -> bool + 'a,
) -> impl Iterator<Item = u8> + 'a {
    let has_any = lost.limbs != 0;
    lost.lost
        .iter()
        .filter(move |limb| has_any && parts.part(limb.limb).is_some() && !is_shown(limb.limb))
        .filter(|limb| limb.is_removed || limb.is_exploded)
        .map(|limb| limb.limb)
}

/// The limbs that are cut again on a model that was loaded anew, as it is whole. Nothing flies or sprays then.
///
/// `shown` has a bit for each [kind](f4_forms::body::BodyPartNumbers::kind) that the model has lost already, `has_bone`
/// says whether it has the bone of the cut, and `waits` whether a limb of this kind is about to be cut anyway.
pub fn to_cut_again<'a>(
    lost: &'a LostLimbs,
    parts: &'a BodyParts,
    shown: u16,
    has_bone: impl Fn(&LostLimb) -> bool + 'a,
    waits: impl Fn(u8) -> bool + 'a,
) -> impl Iterator<Item = &'a LostLimb> + 'a {
    let is_shown = move |limb: &LostLimb| shown.checked_shr(limb.limb.into()).unwrap_or(0) & 1 != 0;
    lost.lost
        .iter()
        .filter(move |limb| has_bone(limb) && !is_shown(limb))
        .filter(move |limb| parts.part(limb.limb).is_some() && !waits(limb.limb))
}

settings! {
    /// How long a limb that came off is still seen on the body.
    pub struct HideRules {
        /// For how many seconds.
        delay: f32 = Game("fExplodeLimbRemovalDelay", 0.25),
        /// The same while V.A.T.S. shows what was chosen.
        vats_delay: f32 = Game("fExplodeLimbRemovalDelayVATS", 0.25),
    }
}

/// A limb that is to be hidden on the body soon, so that the one that flies away is there first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden<K> {
    /// Its [kind](f4_forms::body::BodyPartNumbers::kind).
    pub limb: u8,
    /// Its model on the body, and what takes its place.
    pub models: (K, Option<K>),
    /// Whether it burst.
    pub is_burst: bool,
}

/// Limbs that are to be hidden soon.
#[derive(Clone, Debug)]
pub struct Waiting<K> {
    limbs: Vec<(f32, Hidden<K>)>,
}

impl<K> Default for Waiting<K> {
    fn default() -> Self {
        Self { limbs: Vec::new() }
    }
}

impl<K> Waiting<K> {
    /// One more limb is to be hidden.
    pub fn add(&mut self, limb: Hidden<K>) {
        self.limbs.push((0.0, limb));
    }

    /// Forgets all of them, as the body goes away.
    pub fn clear(&mut self) {
        self.limbs.clear();
    }

    /// Lets `seconds` go by. Returns what has to be hidden now, the newest first. Limbs whose models are gone, as
    /// `is_gone` says, are forgotten.
    pub fn pass(
        &mut self,
        seconds: f32,
        shows_vats: bool,
        rules: &HideRules,
        is_gone: impl Fn(&Hidden<K>) -> bool,
    ) -> Vec<Hidden<K>> {
        let delay = if shows_vats { rules.vats_delay } else { rules.delay };
        self.limbs.retain(|(_, limb)| !is_gone(limb));
        for (waited, _) in &mut self.limbs {
            *waited += seconds;
        }
        let is_due = |(waited, _): &mut (f32, Hidden<K>)| *waited > delay;
        let mut due: Vec<_> = self.limbs.extract_if(.., is_due).map(|(_, limb)| limb).collect();
        due.reverse();
        due
    }
}
