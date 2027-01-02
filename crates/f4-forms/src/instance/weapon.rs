//! What a weapon is with its parts.

use std::borrow::Cow;

use super::{
    Assembly,
    change::{Addition, Additions, Block, Change, NO_COLOR, Number, Numbers, Tuned, numbers, whole_values},
};
use crate::{
    Any, Form, Forms, Link,
    actor_value::ActorValue,
    camera::Zoom,
    combat::{DamageType, EquipSlot},
    equipment::{AimModel, Shooting, Weapon, WeaponKind, WeaponSounds, WeaponStats},
    impact::ImpactSet,
    keyword::Keyword,
    magic::Spell,
    naming::Described,
};

/// A weapon with its parts.
#[derive(Clone, Debug)]
pub struct MadeWeapon<'a> {
    /// The form, which has all that no part can change.
    pub form: &'a Form<Weapon>,
    /// Labels, magic and materials.
    pub additions: Additions<'a>,
    /// How it fights.
    pub stats: WeaponStats,
    /// Its sounds.
    pub noises: WeaponSounds,
    /// What its loudness is multiplied by.
    pub loudness_factor: f32,
    /// How it shoots, if that is not as usual.
    pub shooting: Option<Shooting>,
    /// How well one aims with it.
    pub aim: Option<Tuned<'a, AimModel>>,
    /// How it zooms.
    pub zoom: Option<Tuned<'a, Zoom>>,
    /// How much more a critical hit does.
    pub critical_factor: f32,
    /// How much faster critical hits come.
    pub critical_charge_bonus: f32,
    /// What else a critical hit does.
    pub critical_effect: Option<Link<Spell>>,
    /// What happens where it hits.
    pub impacts: Option<Link<ImpactSet>>,
    /// Which bullets people have who are not the player.
    pub ammo_for_others: Option<Link<Any>>,
    /// Where it is held.
    pub slot: Option<Link<EquipSlot>>,
    /// What happens where something hits it while it blocks.
    pub block: Block,
    /// Kinds of damage besides the usual one, and how much of each it does.
    pub damage_types: Cow<'a, [(Link<DamageType>, u32)]>,
    /// Actor values that it changes, in whole numbers.
    pub actor_values: Cow<'a, [(Link<ActorValue>, u32)]>,
}

numbers!(MadeWeapon<'_> {
    0 => (stats.speed),
    1 => (stats.reach),
    2 => (stats.range[0]),
    3 => (stats.range[1]),
    4 => (stats.attack_delay),
    6 => (stats.out_of_range_factor),
    7 => (stats.secondary_damage),
    8 => (critical_charge_bonus),
    10 => (stats.rank),
    12 => (stats.capacity),
    28 => (stats.damage),
    29 => (stats.price),
    30 => (stats.weight),
    74 => (loudness_factor),
    76 => (stats.reload_speed),
    78 => (stats.accuracy_bonus),
    79 => (stats.action_points),
    84 => (stats.full_power_seconds),
    87 => (stats.least_power),
    90 => (critical_factor),
});

numbers!(AimModel {
    33 => (least_angle),
    34 => (greatest_angle),
    35 => (angle_per_shot),
    36 => (recovery),
    37 => (recovery_delay),
    38 => (sneaking),
    39 => (recoil_spring),
    40 => (recoil_spring_aiming),
    41 => (greatest_recoil),
    42 => (least_recoil),
    43 => (recoil_from_hip),
    44 => (runaway_shots),
    45 => (recoil_arc),
    46 => (recoil_arc_turn),
    47 => (aiming),
    66 => (stability),
});

numbers!(Zoom {
    49 => (factor),
    70 => (offset[0]),
    71 => (offset[1]),
    72 => (offset[2]),
});

numbers!(Shooting {
    50 => (shot_seconds),
    51 => (projectiles),
    83 => (aim_seconds),
});

/// The flag that a property means.
fn flag_of(property: u16) -> Option<u32> {
    const ONLY_FOR_PLAYER: u32 = 1;
    const LOADS_EACH_SHOT: u32 = 1 << 3;
    const HAS_FIXED_RANGE: u32 = 1 << 5;
    /// The critical effect happens when somebody dies.
    const HAS_EFFECT_ON_DEATH: u32 = 1 << 8;
    /// An attack gets stronger with time.
    const CHARGES_ATTACK: u32 = 1 << 9;
    /// The gamepad shakes in another way.
    const HAS_OTHER_RUMBLE: u32 = 1 << 10;
    /// Single shots follow each other while the button is held.
    const REPEATS_SINGLE_SHOTS: u32 = 1 << 16;
    const HAS_NO_SHELLS: u32 = 1 << 24;

    Some(match property {
        16 => ONLY_FOR_PLAYER,
        17 => Weapon::OTHERS_USE_AMMO,
        18 => LOADS_EACH_SHOT,
        19 => Weapon::IS_MINOR_CRIME,
        20 => HAS_FIXED_RANGE,
        21 => HAS_EFFECT_ON_DEATH,
        22 => HAS_OTHER_RUMBLE,
        23 => Weapon::IS_NON_HOSTILE,
        24 => Weapon::IGNORES_RESISTANCE,
        25 => Weapon::IS_AUTOMATIC,
        26 => Weapon::CANNOT_BE_DROPPED,
        27 => Weapon::IS_NOT_PLAYABLE,
        48 => Weapon::HAS_SCOPE,
        81 => Weapon::HAS_BOLT,
        85 => Weapon::HOLD_FOR_POWER,
        86 => REPEATS_SINGLE_SHOTS,
        92 => HAS_NO_SHELLS,
        93 => CHARGES_ATTACK,
        _ => return None,
    })
}

/// All kinds of weapons, at their numbers.
const KINDS: [WeaponKind; 12] = [
    WeaponKind::HandToHand,
    WeaponKind::OneHandSword,
    WeaponKind::Dagger,
    WeaponKind::OneHandAxe,
    WeaponKind::Mace,
    WeaponKind::TwoHandSword,
    WeaponKind::TwoHandAxe,
    WeaponKind::Bow,
    WeaponKind::Staff,
    WeaponKind::Gun,
    WeaponKind::Grenade,
    WeaponKind::Mine,
];

impl<'a> MadeWeapon<'a> {
    /// Applies what the parts change.
    pub fn new(form: &'a Form<Weapon>, assembly: &Assembly, forms: &'a Forms) -> Self {
        let original = Self::without_parts(form, forms);
        let mut made = original.clone();
        for change in assembly.changes(form.into(), forms) {
            made.apply(&change, &original, forms);
        }
        made
    }

    /// The weapon as its form says.
    pub(super) fn without_parts(form: &'a Form<Weapon>, forms: &'a Forms) -> Self {
        let Weapon { equipment, stats, .. } = &form.data;
        // The game puts these right when it has read all plugins.
        let or_one = |number: f32| if number <= 0.0 { 1.0 } else { number };
        let stats = WeaponStats {
            speed: or_one(stats.speed),
            reload_speed: or_one(stats.reload_speed),
            reach: or_one(stats.reach),
            attack_delay: if stats.attack_delay < 0.0 { 0.0 } else { stats.attack_delay },
            ..*stats
        };
        Self {
            form,
            additions: Additions::new(&equipment.keywords.0),
            stats,
            noises: form.data.noises,
            loudness_factor: 1.0,
            shooting: form.data.shooting,
            aim: form.data.aim.and_then(|aim| forms.aim_models.get(aim.id)).map(Tuned::Form),
            zoom: form.data.zoom.and_then(|zoom| forms.get(zoom)).map(Tuned::Form),
            critical_factor: form.data.critical_factor,
            critical_charge_bonus: form.data.critical_charge_bonus,
            critical_effect: form.data.critical_effect,
            impacts: form.data.impacts,
            ammo_for_others: form.data.ammo_for_others,
            slot: equipment.slot,
            block: Block::new(equipment),
            damage_types: Cow::Borrowed(&equipment.damage_types),
            actor_values: whole_values(&equipment.properties),
        }
    }

    pub(super) fn apply(&mut self, change: &Change, original: &Self, forms: &'a Forms) {
        let property = change.property;
        if let Some(flag) = flag_of(property) {
            change.apply_to_flag(&mut self.stats.flags, flag);
        } else if Self::PROPERTIES.contains(&property) {
            change.apply_to_one_of(self, original);
        } else if AimModel::PROPERTIES.contains(&property) {
            let original = original.aim.as_deref().copied().unwrap_or_default();
            Tuned::change(&mut self.aim, |aim| change.apply_to_one_of(aim, &original));
        } else if Zoom::PROPERTIES.contains(&property) {
            let original = original.zoom.as_deref().copied().unwrap_or_default();
            Tuned::change(&mut self.zoom, |zoom| change.apply_to_one_of(zoom, &original));
        } else if Shooting::PROPERTIES.contains(&property) {
            let original = original.shooting.unwrap_or_default();
            change.apply_to_one_of(self.shooting.get_or_insert_default(), &original);
        } else {
            self.apply_other(change, original, forms);
        }
    }

    /// Applies a change of something that is neither a number nor a flag.
    fn apply_other(&mut self, change: &Change, original: &Self, forms: &'a Forms) {
        let WeaponSounds { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } =
            &mut self.noises;
        match change.property {
            9 => replace(&mut self.stats.hit_behavior, change.choice()),
            15 => replace(&mut self.stats.kind, change.choice().map(kind_of)),
            31 => self.additions.apply(Addition::Keyword, change, forms),
            32 => {
                if let Some(aim) = change.form(forms).and_then(|aim| forms.get(aim)) {
                    self.aim = Some(Tuned::Form(aim));
                }
            }
            52 => replace(attack, change.link(forms)),
            53 => replace(attack_of_player, change.link(forms)),
            54 => replace(attack_loop, change.link(forms)),
            55 => replace(attack_fails, change.link(forms)),
            56 => replace(idle, change.link(forms)),
            57 => replace(equip, change.link(forms)),
            58 => replace(unequip, change.link(forms)),
            59 => replace(&mut self.stats.loudness, change.choice()),
            60 => replace(&mut self.impacts, change.link(forms)),
            61 => replace(&mut self.stats.ammo, change.link(forms)),
            62 => replace(&mut self.critical_effect, change.link(forms)),
            63 => self.block.set_impacts(change.form(forms)),
            64 => self.block.set_material(change.form(forms)),
            65 => self.additions.apply(Addition::Enchantment, change, forms),
            67 => {
                if let Some(zoom) = change.form(forms).and_then(|zoom| forms.get(zoom)) {
                    self.zoom = Some(Tuned::Form(zoom));
                }
            }
            68 => Tuned::change(&mut self.zoom, |zoom| replace(&mut zoom.overlay, change.choice())),
            69 => Tuned::change(&mut self.zoom, |zoom| replace(&mut zoom.image, change.link(forms))),
            73 => replace(&mut self.slot, change.link(forms)),
            75 => replace(&mut self.ammo_for_others, change.any_link(forms)),
            77 => change.apply_to_amounts(&mut self.damage_types, &original.damage_types, forms),
            80 => replace(&mut self.shooting.get_or_insert_default().projectile, change.link(forms)),
            82 => replace(&mut self.stats.stagger, change.choice()),
            88 => self.additions.apply(Addition::Color { original: NO_COLOR }, change, forms),
            89 => self.additions.apply(Addition::MaterialSwap, change, forms),
            91 => replace(fast_equip, change.link(forms)),
            94 => change.apply_to_amounts(&mut self.actor_values, &original.actor_values, forms),
            // The editor has names for some more, and the game does nothing with them.
            _ => {}
        }
    }

    /// The value of a property that is neither a number nor a flag. That of a form is its number.
    fn choice(&self, property: u16) -> Option<u32> {
        fn id<T>(link: Option<Link<T>>) -> u32 {
            link.map_or(0, |link| link.id.0)
        }
        fn form_id<T>(tuned: Option<&Tuned<'_, T>>) -> u32 {
            match tuned {
                Some(Tuned::Form(form)) => form.id.0,
                Some(Tuned::Own(_)) | None => 0,
            }
        }

        let Self { stats, noises, .. } = self;
        Some(match property {
            9 => stats.hit_behavior,
            15 => stats.kind.map_or(u32::MAX, |kind| kind as u32),
            32 => form_id(self.aim.as_ref()),
            52 => id(noises.attack),
            53 => id(noises.attack_of_player),
            54 => id(noises.attack_loop),
            55 => id(noises.attack_fails),
            56 => id(noises.idle),
            57 => id(noises.equip),
            58 => id(noises.unequip),
            59 => stats.loudness,
            60 => id(self.impacts),
            61 => id(stats.ammo),
            62 => id(self.critical_effect),
            67 => form_id(self.zoom.as_ref()),
            68 => self.zoom.as_deref().map_or(0, |zoom| zoom.overlay),
            69 => id(self.zoom.as_deref().and_then(|zoom| zoom.image)),
            73 => id(self.slot),
            75 => id(self.ammo_for_others),
            82 => stats.stagger,
            91 => id(noises.fast_equip),
            _ => return None,
        })
    }
}

/// Replaces a value if there is a new one.
fn replace<T>(old: &mut T, new: Option<T>) {
    if let Some(new) = new {
        *old = new;
    }
}

/// The kind of weapons with a number. The original only keeps the lowest byte.
fn kind_of(number: u32) -> Option<WeaponKind> {
    KINDS.get(usize::from(number as u8)).copied()
}

impl Described for MadeWeapon<'_> {
    /// The original's number for weapons.
    const OBJECT_TYPE: u32 = 43;
    const PROPERTY_COUNT: u8 = 95;

    fn title(&self) -> &str {
        self.form.data.equipment.title.as_deref().unwrap_or_default()
    }

    fn keywords(&self) -> &[Link<Keyword>] {
        self.additions.keywords.as_slice()
    }

    fn property(&self, property: u8) -> Option<f32> {
        let property = property.into();
        if property == 88 {
            return Some(self.additions.color.unwrap_or(NO_COLOR));
        }
        let number = if let Some(flag) = flag_of(property) {
            Some(Number::Whole((self.stats.flags & flag != 0).into()))
        } else if AimModel::PROPERTIES.contains(&property) {
            self.aim.as_deref().copied().unwrap_or_default().number(property)
        } else if Zoom::PROPERTIES.contains(&property) {
            self.zoom.as_deref().copied().unwrap_or_default().number(property)
        } else if Shooting::PROPERTIES.contains(&property) {
            // Here, unlike when it is changed, nothing counts as 0.
            self.shooting.map_or(Some(Number::Whole(0)), |shooting| shooting.number(property))
        } else {
            self.number(property).or_else(|| self.choice(property).map(Number::from))
        };
        number.map(Number::float)
    }
}
