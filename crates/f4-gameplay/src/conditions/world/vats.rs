//! Questions about the shot in V.A.T.S. that an entry of a perk, a camera or an idle is about.

use f4_ai::conditions::{ParameterKind::Number, Question};
use f4_forms::{Any, Link, magic::Casting, projectile::Projectile};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Function,
    behavior::Behavior,
    form, number,
    objects::base,
    people::magic::Hand,
    positions::{Positions, Reach},
    truth, two,
};

/// What these questions have to know.
pub trait VatsShots: Positions + Behavior {
    /// The shot that is shown now, or the one for which something is looked for.
    fn shot_now(&self) -> Option<ShotNow>;

    /// How far the player is from somebody for a blow.
    fn distance_for_blow(&self, target: ActorKey) -> f32;

    /// What flies from the weapon of a shot, with the ammunition that the player has in it.
    fn projectile_of_shot(&self, shot: &ShotNow) -> Option<Link<Projectile>>;

    /// What flies from a spell.
    fn projectile_of_spell(&self, spell: Link<Any>, with_both_hands: bool) -> Option<Link<Projectile>>;

    /// What flies instead of a projectile in V.A.T.S.
    fn projectile_in_vats(&self, projectile: Link<Projectile>) -> Option<Link<Projectile>>;

    /// The [flags](Projectile::flags) of a projectile.
    fn flags_of_projectile(&self, projectile: Link<Projectile>) -> u32;

    /// Whether one needs both hands for a spell.
    fn needs_both_hands(&self, spell: Link<Any>) -> bool;

    /// The number of the [kind](f4_forms::equipment::WeaponKind) of a weapon.
    fn kind_of_weapon(&self, weapon: Link<Any>) -> i8;
}

/// A shot, a blow or a spell in V.A.T.S.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShotNow {
    /// What the player does, as a number of the game: 3 is a spell, and 4 is something that is thrown or shot.
    pub action: i32,
    /// At whom or what.
    pub target: Option<ReferenceKey>,
    /// The number of the limb, or -1 for none.
    pub limb: i32,
    /// The weapon.
    pub weapon: Option<Link<Any>>,
    /// The spell of a critical hit.
    pub critical_effect: Option<Link<Any>>,
    /// Bits that say what the hit does, such as [`Self::KILLS`].
    pub hit: u32,
    /// Whether the dice say that it hits.
    pub does_hit: bool,
    /// Whether it is a critical hit that the player has saved.
    pub is_critical: bool,
    /// Whether the Mysterious Stranger shoots.
    pub is_by_stranger: bool,
    /// Whether it is a blow that paralyzes.
    pub paralyzes: bool,
    /// Whether the spell comes from the left hand.
    pub is_left_handed: bool,
    /// Whether the two play an animation together.
    pub is_paired: bool,
}

impl ShotNow {
    /// It kills the target.
    pub const KILLS: u32 = 1 << 5;
    /// It cuts off a limb.
    pub const CUTS_LIMB: u32 = 1 << 6;
    /// It blows up a limb.
    pub const BLOWS_UP_LIMB: u32 = 1 << 7;
    /// It cripples a limb.
    pub const CRIPPLES_LIMB: u32 = 1 << 8;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: VatsShots>(id: u16) -> Option<Function<W>> {
    Some(match id {
        407 => Function::<W>::special("GetVATSValue", |world, question| value(world, question))
            .with(two(Number, Number))
            .without_subject(),
        _ => return None,
    })
}

/// Whether the second parameter of `GetVATSValue` is a form if the first one is this.
pub(super) fn asks_for_form(what: u32) -> bool {
    matches!(what, 0..=3 | 9 | 10)
}

/// What the first parameter asks about the shot, compared with the second one. There is no answer without a shot, or
/// to a question that does not exist.
fn value(world: &impl VatsShots, question: &Question<'_>) -> Option<f32> {
    let shot = world.shot_now()?;
    let (asked, named) = (number(question, 1), form(question, 1));
    let is = |what: Option<Link<Any>>| what.is_some() && what == named;
    let is_in = |what: Option<Link<Any>>| what.zip(named).is_some_and(|(what, list)| world.is_in_list(what, list));
    let does = |flag: u32| shot.hit & flag != 0;
    Some(truth(match number(question, 0) {
        0 => is(shot.weapon),
        1 => is_in(shot.weapon),
        2 => is(base(world, shot.target)),
        3 => is_in(base(world, shot.target)),
        4 => return Some(distance(world, &shot)),
        5 => shot.limb == asked.cast_signed(),
        6 => shot.action == asked.cast_signed(),
        7 => shot.does_hit,
        8 => shot.is_critical,
        9 => is(shot.critical_effect),
        10 => is_in(shot.critical_effect),
        11 => does(ShotNow::KILLS),
        12 => does(ShotNow::BLOWS_UP_LIMB),
        13 => does(ShotNow::CUTS_LIMB),
        14 => does(ShotNow::CRIPPLES_LIMB),
        // Without a weapon, it is the first kind: hands.
        15 => i32::from(shot.weapon.map_or(0, |weapon| world.kind_of_weapon(weapon))) == asked.cast_signed(),
        16 => shot.is_by_stranger,
        17 => shot.paralyzes,
        18 => motion(world, &shot) == 1_u32.wrapping_shl(asked.wrapping_add(16)),
        19 => cast_spell(world, &shot)
            .and_then(|spell| world.delivery(spell))
            .is_some_and(|delivery| delivery as u32 == asked),
        20 => cast_spell(world, &shot)
            .and_then(|spell| world.casting(spell))
            .is_some_and(|casting: Casting| casting as u32 == asked),
        21 => shot.is_paired,
        _ => return None,
    }))
}

fn distance(world: &impl VatsShots, shot: &ShotNow) -> f32 {
    let Some(target) = shot.target else { return f32::MAX };
    match world.actor(target) {
        Some(target) => world.distance_for_blow(target),
        None => world.distance_to(world.player().into(), target, Reach::default()),
    }
}

/// How what flies moves: one of the bits of [`Projectile::MOTION`], or 0 if nothing flies.
fn motion(world: &impl VatsShots, shot: &ShotNow) -> u32 {
    const CASTS: i32 = 3;
    const SHOOTS: i32 = 4;
    /// Bows, staffs and guns.
    const SHOOTING_WEAPONS: std::ops::RangeInclusive<i8> = 7..=9;

    let shoots = shot.action == SHOOTS
        && shot.weapon.is_some_and(|weapon| SHOOTING_WEAPONS.contains(&world.kind_of_weapon(weapon)));
    let projectile = if shoots {
        world.projectile_of_shot(shot).map(|own| world.projectile_in_vats(own).unwrap_or(own))
    } else if shot.action == CASTS {
        cast_spell(world, shot)
            .and_then(|spell| world.projectile_of_spell(spell, world.is_dual_casting(world.player())))
    } else {
        None
    };
    projectile.map_or(0, |projectile| world.flags_of_projectile(projectile) & Projectile::MOTION)
}

/// The spell that the player casts. Spells for both hands, and those that are cast with both, come from the left one.
fn cast_spell(world: &impl VatsShots, shot: &ShotNow) -> Option<Link<Any>> {
    let player = world.player();
    let uses_both = world.is_dual_casting(player);
    let hand = if shot.is_left_handed && !uses_both { Hand::Left } else { Hand::Right };
    let chosen = world.chosen_spell(player, hand)?;
    let hand = if uses_both || world.needs_both_hands(chosen) { Hand::Left } else { hand };
    world.cast_spell(player, hand)
}
