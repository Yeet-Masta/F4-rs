//! What leads an effect that sticks to somebody: what it shows, on whom, and for how long.

use f4_core::settings::settings;
use f4_forms::{Forms, Link, effect::ArtObject, magic::MagicEffect, shader::EffectShader};
use glam::Vec3;

settings! {
    /// Whether everything may be seen.
    pub struct GoreSettings {
        /// Whether nothing is shown that is marked as gory.
        is_off: bool = Ini("bDisableAllGore:General", false),
    }
}

/// What leads an effect. `K` names somebody or something in the world.
///
/// It has to be made anew if what it was made from changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead<K> {
    /// The model that is shown.
    pub art: Option<Link<ArtObject>>,
    /// The glow that is shown.
    pub shader: Option<Link<EffectShader>>,
    /// Whom it is on.
    pub target: Option<K>,
    /// Whom its model faces.
    pub facing: Option<K>,
    /// What it hangs on.
    pub hold: Hold,
    /// Where it is, if not at the place of its target.
    pub place: Option<Vec3>,
    /// For how long it has been there already, in seconds.
    pub age: f32,
    /// The size of its model.
    pub scale: f32,
    /// Whether its glow begins with its first flare. Otherwise, it is at once as it will stay.
    pub has_flare: bool,
    /// Whether its glow lasts as long as the lead. Otherwise, it goes once it has run its course.
    pub lasts: bool,
    /// Whether it is not for everybody's eyes.
    pub is_gory: bool,
    /// Whether it ends when its cell is unloaded.
    pub ends_with_cell: bool,
    /// Whether a save has it. Others come back with what made them.
    pub is_saved: bool,
}

/// What an effect hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The body of its target.
    Body,
    /// A part of it that whoever made the effect has chosen, or the body if there is none.
    Part,
    /// The weapon of its target. Without one, there is nothing. See [`weapon`](super::weapon).
    Weapon,
    /// The camera.
    Camera {
        /// Whether it turns with the camera too.
        turns: bool,
    },
}

/// Somebody is under the influence of magic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Influence<K> {
    /// Who is.
    pub target: K,
    /// Who cast it.
    pub caster: Option<K>,
    /// For how long, in seconds.
    pub age: f32,
    /// Whether its model is shown. It is not for effects that were loaded with a save.
    pub shows_art: bool,
    /// Whether its glow is shown.
    pub shows_shader: bool,
    /// See [`Lead::has_flare`]. Effects that were loaded with a save have none.
    pub has_flare: bool,
    /// What is different because it was cast with both hands, if it was.
    pub both_hands: Option<BothHands>,
    /// Where it left the hand of its caster, if that is known, somebody aimed it, and it is on its caster.
    pub origin: Option<Vec3>,
}

/// How magic looks that was cast with both hands, where its record says something else for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BothHands {
    /// Another model.
    pub art: Option<Link<ArtObject>>,
    /// Another glow.
    pub shader: Option<Link<EffectShader>>,
    /// Whether `art` gets larger too.
    pub scales_art: bool,
}

/// The flag of a magic effect whose glow lasts as long as the effect.
const LASTS: u32 = 1 << 12;
/// The flag of a magic effect that looks gory.
const IS_GORY: u32 = 1 << 14;

impl<K> Lead<K> {
    /// One that shows nothing yet.
    fn on(target: Option<K>, hold: Hold) -> Self {
        Self {
            art: None,
            shader: None,
            target,
            facing: None,
            hold,
            place: None,
            age: 0.0,
            scale: 1.0,
            has_flare: true,
            lasts: true,
            is_gory: false,
            ends_with_cell: false,
            is_saved: false,
        }
    }

    /// Magic that somebody is under the influence of.
    pub fn of_magic(effect: &MagicEffect, influence: Influence<K>, forms: &Forms) -> Self {
        let visuals = effect.hit_visuals.and_then(|link| forms.get(link)).map(|form| &form.data);
        let art = visuals.map_or(effect.hit_art, |visuals| visuals.art);
        let shader = visuals.map_or(effect.hit_shader, |visuals| visuals.shader.map(|link| Link::new(link.id)));
        let other = influence.both_hands.unwrap_or_default();
        let keeps_size = influence.both_hands.is_none() || (other.art.is_some() && !other.scales_art);
        Self {
            art: other.art.or(art).filter(|_| influence.shows_art),
            shader: other.shader.or(shader).filter(|_| influence.shows_shader),
            facing: influence.caster.filter(|_| visuals.is_some_and(|visuals| visuals.faces_target)),
            place: influence.origin,
            age: influence.age,
            scale: if keeps_size { 1.0 } else { effect.dual_cast_scale },
            has_flare: influence.has_flare,
            lasts: effect.flags & LASTS != 0,
            is_gory: effect.flags & IS_GORY != 0,
            ..Self::on(Some(influence.target), Hold::Body)
        }
    }

    /// Magic on the weapon that somebody holds.
    pub fn of_weapon(effect: &MagicEffect, wearer: K, forms: &Forms) -> Self {
        let visuals = effect.enchantment_visuals.and_then(|link| forms.get(link)).map(|form| &form.data);
        Self {
            art: visuals.map_or(effect.enchantment_art, |visuals| visuals.art),
            shader: visuals.map_or(effect.enchantment_shader, |visuals| visuals.shader.map(|link| Link::new(link.id))),
            ..Self::on(Some(wearer), Hold::Weapon)
        }
    }

    /// An effect that leads itself, such as those that scripts play. It ends with its time.
    ///
    /// `part` is whether whoever made it has chosen a part of the target.
    pub fn own(target: Option<K>, facing: Option<K>, part: bool) -> Self {
        Self { facing, is_saved: true, ..Self::on(target, if part { Hold::Part } else { Hold::Body }) }
    }

    /// A model in front of the camera.
    pub fn on_camera(player: K, art: Link<ArtObject>, turns: bool) -> Self {
        let on = Self::on(Some(player), Hold::Camera { turns });
        Self { art: Some(art), ends_with_cell: true, is_saved: true, ..on }
    }

    /// What one sees of the weather in front of the camera. The weather is saved with it.
    pub fn of_weather(player: K, art: Option<Link<ArtObject>>, turns: bool) -> Self {
        Self { art, ..Self::on(Some(player), Hold::Camera { turns }) }
    }

    /// Which part of somebody an effect has to hang on because of its [shader](EffectShader::PREFERS_LOST_LIMB):
    /// where the only limb is that they have lost.
    pub fn lost_limb<L: Copy>(shader: Option<&EffectShader>, lost: &[L]) -> Option<L> {
        let prefers = shader.is_some_and(|shader| shader.flags & EffectShader::PREFERS_LOST_LIMB != 0);
        match lost {
            &[limb] if prefers => Some(limb),
            _ => None,
        }
    }

    /// What of it begins now: its model and its glow. While a lot has to be drawn, only the player gets models.
    pub fn shown(&self, is_busy: bool, is_on_player: bool, gore: &GoreSettings) -> Shown {
        let may_be_seen = !(self.is_gory && gore.is_off);
        Shown {
            art: self.art.filter(|_| may_be_seen && (!is_busy || is_on_player)),
            shader: self.shader.filter(|_| may_be_seen),
        }
    }
}

/// What an effect begins with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// The model.
    pub art: Option<Link<ArtObject>>,
    /// The glow.
    pub shader: Option<Link<EffectShader>>,
}
