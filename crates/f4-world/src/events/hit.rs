//! What is known about a hit.

use f4_core::name::Name;
use f4_forms::{Any, FormId, Link, equipment::Weapon, projectile::Projectile};

/// Somebody or something is hit, by a weapon, an explosion, a trap or a spell.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// What is hit.
    pub target: Option<FormId>,
    /// Who or what did it.
    pub cause: Option<FormId>,
    /// The weapon, explosion, spell or other form that hit.
    pub source: Option<Link<Any>>,
    /// What flew.
    pub projectile: Option<Link<Projectile>>,
    /// The name of the material that was hit.
    pub material: Option<Name>,
    /// How it was, if somebody fought with a weapon.
    pub strike: Option<Strike>,
}

/// How somebody hit with a weapon or with their hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// The weapon, or nothing for bare hands.
    pub weapon: Option<Link<Weapon>>,
    /// The object that touched the target, such as a grenade.
    pub object: Option<FormId>,
    /// What kind of strike it was.
    pub flags: StrikeFlags,
    /// How much health it costs.
    pub health_damage: f32,
    /// How much it hurts the limb that was hit.
    pub limb_damage: f32,
    /// The number of that limb, or -1 for none.
    pub limb: i32,
    /// How many times as much damage it does because nobody had seen who did it.
    pub sneak_bonus: f32,
}

bitflags::bitflags! {
    /// What kind of [`Strike`] it was. There are more bits, which nobody who is told of a hit looks at.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StrikeFlags: u32 {
        /// The target blocked it. Which of the two bits says what is not known here.
        const BLOCKED = 0b11;
        /// It was critical.
        const CRITICAL = 1 << 3;
        /// Nobody had seen who did it.
        const SNEAK = 1 << 11;
        /// It was done with the back of a gun or with a shield. Either bit is enough.
        const BASH = 0b11 << 15;
        /// It was a power attack.
        const POWER = 1 << 17;
    }
}

impl Hit {
    /// A hit in a fight.
    ///
    /// Without a weapon, `bare_hands` is the source: the weapon that stands for the hands of whoever did it. What flew
    /// counts only if there is a weapon that it came from.
    pub fn in_fight(
        target: Option<FormId>,
        attacker: Option<FormId>,
        bare_hands: Option<Link<Weapon>>,
        projectile: Option<Link<Projectile>>,
        material: Option<Name>,
        strike: Strike,
    ) -> Self {
        Self {
            target,
            cause: attacker,
            source: strike.weapon.or(bare_hands).map(|weapon| Link::new(weapon.id)),
            projectile: projectile.filter(|_| strike.weapon.is_some()),
            material,
            strike: Some(strike),
        }
    }
}
