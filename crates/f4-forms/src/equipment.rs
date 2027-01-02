//! What people wear and fight with.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    actor_value::ActorValue,
    camera::Zoom,
    class::Properties,
    combat::{DamageType, EquipSlot},
    destructible::Destructible,
    effect::ArtObject,
    footstep::FootstepSet,
    impact::ImpactSet,
    item::{Item, ItemSounds},
    keyword::KeywordKind,
    keyword::{Keyword, Keywords},
    leveled::LeveledItem,
    list::FormList,
    magic::Casting,
    magic::Delivery,
    magic::SpellKind,
    magic::{Enchantment, Spell},
    material::TextureSet,
    model::{Model, ModelFiles, SwappedModel},
    part::{NamingRules, Part},
    physics::MaterialType,
    projectile::Projectile,
    race::Race,
    record::Field,
    sound::Sound,
};

/// What weapons and armor have in common.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipment {
    /// The name that players see.
    pub title: Option<String>,
    /// What the menu says about it.
    pub description: Option<String>,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: ItemSounds,
    /// Where it is worn or held. Without it, that is the usual place for weapons.
    pub slot: Option<Link<EquipSlot>>,
    /// The magic that is on it.
    pub enchantment: Option<Link<Enchantment>>,
    /// How much of the magic there is.
    pub enchantment_amount: u16,
    /// What happens where something hits it while it blocks.
    pub block_impacts: Option<Link<ImpactSet>>,
    /// What it is made of when it blocks, if that is something else than usual.
    pub block_material: Option<Link<MaterialType>>,
    /// How its name is made from those of its parts.
    pub naming_rules: Option<Link<NamingRules>>,
    /// Labels of the places where parts can be attached.
    pub attach_points: Vec<Option<Link<Keyword>>>,
    /// Kinds of damage besides the usual one, and how much of each it does or stops. None is there twice.
    pub damage_types: Vec<(Link<DamageType>, u32)>,
    /// Actor values that it changes.
    pub properties: Properties,
}

impl Equipment {
    /// Takes magic away that is not for such an object.
    fn keep_enchantment(&mut self, forms: &Forms, fits: impl FnOnce(&Enchantment) -> bool) {
        let magic = self.enchantment.and_then(|magic| forms.get(magic));
        self.enchantment = self.enchantment.filter(|_| magic.is_some_and(|magic| fits(&magic.data)));
    }

    /// Puts right what only shows when all plugins are read.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        self.sounds.link(forms);
        forms.link_labels(&mut self.attach_points, KeywordKind::AttachPoint);
        self.damage_types.retain(|&(kind, _)| forms.exists(kind));
    }

    /// Takes what a field says if it is about what weapons and armor have in common.
    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            b"ETYP" => self.slot = field.link(),
            b"EITM" => self.enchantment = field.link(),
            b"EAMT" => self.enchantment_amount = field.number().unwrap_or(0),
            b"BIDS" => self.block_impacts = field.link(),
            b"BAMT" => self.block_material = field.link(),
            b"INRD" => self.naming_rules = field.link(),
            b"APPR" => self.attach_points = field.links(),
            b"DAMA" => self.damage_types = field.links_with_numbers(),
            // Old versions have whole numbers. Unlike elsewhere, the original forgets to convert them here.
            b"AVMG" => {
                let values = field.links_with_numbers().into_iter();
                self.properties = Properties(values.map(|(link, bits)| (link, f32::from_bits(bits))).collect());
            }
            _ => {}
        }
    }
}

/// Bullets, cells and the like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ammo {
    /// What it has like other items.
    pub item: Item,
    /// What the menu says about it.
    pub description: Option<String>,
    /// A shorter name.
    pub short_title: Option<String>,
    /// What it shoots.
    pub projectile: Option<Link<Projectile>>,
    /// See the constants. What the other bits mean is not known yet.
    pub flags: u8,
    /// How much damage it adds.
    pub damage: f32,
    /// How much of its energy there is, if it is a cell.
    pub health: u32,
    /// What falls out of the weapon.
    pub casing: Model,
}

impl Ammo {
    /// The flag of what is not for the player.
    pub const IS_NOT_PLAYABLE: u8 = 1 << 1;
    /// The flag of what looks different the more there is of it.
    pub const SHOWS_COUNT: u8 = 1 << 2;

    /// Before this version of the editor's format, `DATA` had other numbers, which the port does not read.
    const LEAST: u16 = 62;
}

impl FormType for Ammo {
    const TAG: Tag = Tag(*b"AMMO");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" if field.version < Self::LEAST => {}
            b"DESC" => self.description = Some(field.description()),
            b"ONAM" => self.short_title = Some(field.translated()),
            b"DNAM" => {
                self.projectile = field.link();
                self.flags = field.number::<u32>().unwrap_or(0) as u8;
                self.damage = field.number().unwrap_or(0.0);
                self.health = field.number().unwrap_or(0);
            }
            b"NAM1" if field.left() != 0 => self.casing.path = Some(field.text()),
            b"NAM2" if field.left() != 0 => self.casing.files = ModelFiles::read(field),
            b"NAM1" | b"NAM2" => field.skip(),
            _ => self.item.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.item.link(forms);
    }
}

/// A weapon.
#[derive(Clone, Debug, PartialEq)]
pub struct Weapon {
    /// What it has in common with armor.
    pub equipment: Equipment,
    /// What it looks like.
    pub model: SwappedModel,
    /// What it looks like through the eyes of the person who holds it, if that is something else.
    pub first_person_model: Option<Box<SwappedModel>>,
    /// The weapon that this one is made from.
    pub base: Option<Link<Weapon>>,
    /// A part that it always has.
    pub built_in_part: Option<Link<Part>>,
    /// How it fights.
    pub stats: WeaponStats,
    /// Its sounds.
    pub noises: WeaponSounds,
    /// How it shoots, if that is not as usual.
    pub shooting: Option<Shooting>,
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
    /// How well one aims with it.
    pub aim: Option<Link<Any>>,
    /// How it zooms.
    pub zoom: Option<Link<Zoom>>,
    /// How fast it is without shooting, from 0, very slow, to 4, very fast.
    pub melee_speed: u32,
}

/// Numbers that say how a weapon fights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponStats {
    /// Its bullets.
    pub ammo: Option<Link<Ammo>>,
    /// How fast its animations are.
    pub speed: f32,
    /// How fast it is loaded.
    pub reload_speed: f32,
    /// How far one reaches with it.
    pub reach: f32,
    /// How far it shoots without a loss, and how far at most.
    pub range: [f32; 2],
    /// How long it takes until one can attack again, in seconds.
    pub attack_delay: f32,
    /// How much of the damage it takes itself.
    pub wear_factor: f32,
    /// How much of the damage is left beyond its range.
    pub out_of_range_factor: f32,
    /// What it does to bodies: 0 anything, 1 only takes parts off, 2 only blows them up, 3 nothing.
    pub hit_behavior: u32,
    /// The actor value that says how well one uses it.
    pub skill: Option<Link<ActorValue>>,
    /// The actor value that protects from it.
    pub resistance: Option<Link<ActorValue>>,
    /// See the constants of [`Weapon`]. What the other bits mean is not known yet.
    pub flags: u32,
    /// How many bullets it holds.
    pub capacity: u16,
    /// How it is used. Nothing stands for no kind.
    pub kind: Option<WeaponKind>,
    /// How much a blow with it does, if it is a gun.
    pub secondary_damage: f32,
    /// The weight.
    pub weight: f32,
    /// The price in caps.
    pub price: u32,
    /// How much damage it does.
    pub damage: u16,
    /// How loud it is for others: 0 loud, 1 normal, 2 silent, 3 very loud, 4 quiet.
    pub loudness: u32,
    /// How much better one aims with it in V.A.T.S.
    pub accuracy_bonus: u8,
    /// How long an attack takes, in seconds.
    pub attack_seconds: f32,
    /// Its rank.
    pub rank: u16,
    /// How many action points an attack costs.
    pub action_points: f32,
    /// How long it must be held until it has its full power, in seconds.
    pub full_power_seconds: f32,
    /// The least power of a shot.
    pub least_power: f32,
    /// How much it makes people stagger, from 0 to 4.
    pub stagger: u32,
}

/// How a weapon is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum WeaponKind {
    #[default]
    HandToHand,
    OneHandSword,
    Dagger,
    OneHandAxe,
    Mace,
    TwoHandSword,
    TwoHandAxe,
    Bow,
    Staff,
    Gun,
    Grenade,
    Mine,
}

/// The sounds of a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeaponSounds {
    /// For an attack.
    pub attack: Option<Link<Sound>>,
    /// For an attack, if the player attacks.
    pub attack_of_player: Option<Link<Sound>>,
    /// While attacks go on.
    pub attack_loop: Option<Link<Sound>>,
    /// If no bullet is left.
    pub attack_fails: Option<Link<Sound>>,
    /// While nothing happens.
    pub idle: Option<Link<Sound>>,
    /// For taking it out.
    pub equip: Option<Link<Sound>>,
    /// For putting it away.
    pub unequip: Option<Link<Sound>>,
    /// For taking it out fast.
    pub fast_equip: Option<Link<Sound>>,
}

/// How a weapon shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooting {
    /// How long a shot takes, in seconds.
    pub shot_seconds: f32,
    /// How strongly each side of the gamepad shakes.
    pub rumble: [f32; 2],
    /// How long the gamepad shakes, in seconds.
    pub rumble_seconds: f32,
    /// How long it takes to load it, in seconds.
    pub reload_seconds: f32,
    /// How long it takes to pull the bolt, in seconds.
    pub bolt_seconds: f32,
    /// How long it takes to aim, in seconds.
    pub aim_seconds: f32,
    /// How many projectiles a shot has.
    pub projectiles: u8,
    /// What it shoots, if that is something else than its bullets say.
    pub projectile: Option<Link<Projectile>>,
    /// How the gamepad shakes: 0 evenly, 1 to 3 in waves with the shapes of a square, a triangle and a saw.
    pub rumble_pattern: u32,
    /// How long each wave is.
    pub rumble_period: u32,
}

impl Default for Weapon {
    fn default() -> Self {
        Self {
            equipment: Equipment::default(),
            model: SwappedModel::default(),
            first_person_model: None,
            base: None,
            built_in_part: None,
            stats: WeaponStats::default(),
            noises: WeaponSounds::default(),
            shooting: None,
            critical_factor: 2.0,
            critical_charge_bonus: 0.0,
            critical_effect: None,
            impacts: None,
            ammo_for_others: None,
            aim: None,
            zoom: None,
            melee_speed: 2,
        }
    }
}

impl WeaponStats {
    /// Replaces values that cannot be.
    fn repair(&mut self) {
        for value in [&mut self.speed, &mut self.reload_speed, &mut self.reach] {
            if *value <= 0.0 {
                *value = 1.0;
            }
        }
        if self.attack_delay < 0.0 {
            self.attack_delay = 0.0;
        }
    }
}

impl WeaponSounds {
    /// Lets all lead to what is heard.
    fn link(&mut self, forms: &Forms) {
        let Self { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } = self;
        for sound in [attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip] {
            forms.link_sound(sound);
        }
    }
}

impl Default for WeaponStats {
    fn default() -> Self {
        Self {
            ammo: None,
            speed: 0.0,
            reload_speed: 0.0,
            reach: 0.0,
            range: [500.0, 2000.0],
            attack_delay: 0.0,
            wear_factor: 1.0,
            out_of_range_factor: 0.5,
            hit_behavior: 0,
            skill: None,
            resistance: None,
            flags: 1 << 8,
            capacity: 0,
            kind: Some(WeaponKind::default()),
            secondary_damage: 0.0,
            weight: 0.0,
            price: 0,
            damage: 0,
            loudness: 1,
            accuracy_bonus: 0,
            attack_seconds: 0.3,
            rank: 0,
            action_points: 20.0,
            full_power_seconds: 0.0,
            least_power: 0.0,
            stagger: 2,
        }
    }
}

impl Weapon {
    /// The flag of a weapon for which people other than the player need bullets too.
    pub const OTHERS_USE_AMMO: u32 = 1 << 1;
    /// The flag of a weapon with which an attack is only a minor crime.
    pub const IS_MINOR_CRIME: u32 = 1 << 4;
    /// The flag of a weapon that people do not use in normal fights.
    pub const NOT_IN_NORMAL_COMBAT: u32 = 1 << 6;
    /// The flag of a weapon that gets stronger while the button is held.
    pub const HOLD_FOR_POWER: u32 = 1 << 11;
    /// The flag of a weapon that makes nobody hostile.
    pub const IS_NON_HOSTILE: u32 = 1 << 12;
    /// The flag of a weapon from which nothing protects.
    pub const IGNORES_RESISTANCE: u32 = 1 << 14;
    /// The flag of a weapon that keeps shooting.
    pub const IS_AUTOMATIC: u32 = 1 << 15;
    /// The flag of a weapon that nobody can drop.
    pub const CANNOT_BE_DROPPED: u32 = 1 << 17;
    /// The flag of a weapon without a model of its own, such as one that is a part of a vehicle.
    pub const HAS_NO_MODEL: u32 = 1 << 19;
    /// The flag of a weapon that is not for the player.
    pub const IS_NOT_PLAYABLE: u32 = 1 << 20;
    /// The flag of a weapon with a scope.
    pub const HAS_SCOPE: u32 = 1 << 21;
    /// The flag of a weapon whose bolt is pulled after each shot.
    pub const HAS_BOLT: u32 = 1 << 22;

    /// Before this version of the editor's format, some fields had another order, which the port does not read.
    const LEAST: u16 = 0x4e;

    /// Reads `DNAM`.
    fn read_stats(&mut self, field: &mut Field<'_>) {
        let has = |version| field.version >= version;
        let has_no_gap = has(0x57);
        let (has_fast_equip, has_small_bonus) = (has(0x7b), has(0x6c));
        let (has_seconds, has_least_power) = (has(0x67), has(0x69));
        let Self { stats, noises, .. } = self;
        stats.ammo = field.link();
        [&mut stats.speed, &mut stats.reload_speed, &mut stats.reach].into_iter().for_each(|number| field.set(number));
        field.set(&mut stats.range);
        [&mut stats.attack_delay, &mut stats.wear_factor].into_iter().for_each(|number| field.set(number));
        if !has_no_gap {
            field.number::<u32>();
        }
        field.set(&mut stats.out_of_range_factor);
        field.set(&mut stats.hit_behavior);
        stats.skill = field.link();
        stats.resistance = field.link();
        field.set(&mut stats.flags);
        field.set(&mut stats.capacity);
        stats.kind = WeaponKind::of(field.number().unwrap_or(0));
        [&mut stats.secondary_damage, &mut stats.weight].into_iter().for_each(|number| field.set(number));
        field.set(&mut stats.price);
        field.set(&mut stats.damage);
        field.set(&mut stats.loudness);
        let WeaponSounds { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } =
            noises;
        for sound in [attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip] {
            *sound = field.link();
        }
        if has_fast_equip {
            *fast_equip = field.link();
        }
        if has_small_bonus {
            field.set(&mut stats.accuracy_bonus);
        } else {
            // The original keeps the lowest byte, which is 0 for numbers that are too large.
            let bonus = field.number().unwrap_or(0.0);
            stats.accuracy_bonus = if bonus < i64::MAX as f32 { bonus as i64 as u8 } else { 0 };
        }
        field.set(&mut stats.attack_seconds);
        field.set(&mut stats.rank);
        field.set(&mut stats.action_points);
        if has_seconds {
            field.set(&mut stats.full_power_seconds);
        }
        if has_least_power {
            field.set(&mut stats.least_power);
        }
        if has_no_gap {
            field.set(&mut stats.stagger);
        }
        // The game does not read what comes then.
        field.skip();
    }

    /// Reads `CRDT`.
    fn read_critical(&mut self, field: &mut Field<'_>) {
        if field.version < 0x75 {
            // How much damage it did.
            field.number::<u16>();
        } else {
            field.set(&mut self.critical_factor);
        }
        field.set(&mut self.critical_charge_bonus);
        self.critical_effect = field.link();
    }
}

impl WeaponKind {
    /// The kind with a number in the files. The original takes unknown ones as the first kind.
    fn of(number: i8) -> Option<Self> {
        Some(match number {
            -1 => return None,
            1 => Self::OneHandSword,
            2 => Self::Dagger,
            3 => Self::OneHandAxe,
            4 => Self::Mace,
            5 => Self::TwoHandSword,
            6 => Self::TwoHandAxe,
            7 => Self::Bow,
            8 => Self::Staff,
            9 => Self::Gun,
            10 => Self::Grenade,
            11 => Self::Mine,
            _ => Self::HandToHand,
        })
    }
}

impl Default for Shooting {
    fn default() -> Self {
        Self {
            shot_seconds: 0.0,
            rumble: [0.5, 1.0],
            rumble_seconds: 0.33,
            reload_seconds: 0.0,
            bolt_seconds: 0.0,
            aim_seconds: 0.25,
            projectiles: 1,
            projectile: None,
            rumble_pattern: 0,
            rumble_period: 0,
        }
    }
}

impl Shooting {
    fn read(field: &mut Field<'_>) -> Self {
        let mut shooting = Self::default();
        field.set(&mut shooting.shot_seconds);
        field.set(&mut shooting.rumble);
        [&mut shooting.rumble_seconds, &mut shooting.reload_seconds].into_iter().for_each(|number| field.set(number));
        if field.version >= 0x55 {
            field.set(&mut shooting.bolt_seconds);
        }
        if field.version >= 0x66 {
            field.set(&mut shooting.aim_seconds);
        }
        field.set(&mut shooting.projectiles);
        if field.version >= 0x50 {
            shooting.projectile = field.link();
        }
        if field.version >= 0x7e {
            field.set(&mut shooting.rumble_pattern);
            field.set(&mut shooting.rumble_period);
        }
        shooting
    }
}

impl FormType for Weapon {
    const TAG: Tag = Tag(*b"WEAP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" | b"DNAM" | b"CRDT" | b"FNAM" | b"NNAM" if field.version < Self::LEAST => {}
            b"DNAM" => self.read_stats(field),
            b"CRDT" => self.read_critical(field),
            b"FNAM" => {
                let shooting = Shooting::read(field);
                if self.shooting.is_some() || shooting != Shooting::default() {
                    self.shooting = Some(shooting);
                }
            }
            b"NNAM" => self.built_in_part = field.link(),
            b"CNAM" => self.base = field.link(),
            b"INAM" => self.impacts = field.link(),
            b"LNAM" => self.ammo_for_others = field.link(),
            b"WAMD" => self.aim = field.link(),
            b"WZMD" => self.zoom = field.link(),
            b"MASE" => self.melee_speed = field.number().unwrap_or(2),
            b"VNAM" => self.stats.loudness = field.number().filter(|&loudness| loudness <= 5).unwrap_or(1),
            b"SNAM" => self.noises.attack = field.link(),
            b"XNAM" => self.noises.attack_of_player = field.link(),
            b"NAM7" => self.noises.attack_loop = field.link(),
            b"TNAM" => self.noises.attack_fails = field.link(),
            b"UNAM" => self.noises.idle = field.link(),
            b"NAM9" => self.noises.equip = field.link(),
            b"NAM8" => self.noises.unequip = field.link(),
            b"MOD4" => self.first_person_model.get_or_insert_default().read_numbered(field),
            b"MO4T" | b"MO4S" | b"MO4C" => match &mut self.first_person_model {
                Some(model) => model.read_numbered(field),
                None => field.skip(),
            },
            _ => {
                self.equipment.read(field);
                if !field.is_used() {
                    self.model.read(field);
                }
            }
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.equipment.link(forms);
        let is_staff = self.stats.kind == Some(WeaponKind::Staff);
        self.equipment.keep_enchantment(forms, |magic| {
            if is_staff {
                magic.kind == Some(SpellKind::StaffEnchantment)
            } else {
                magic.casting == Some(Casting::OnceStarted) && magic.delivery == Some(Delivery::Touched)
            }
        });
        self.stats.repair();
        self.noises.link(forms);
        forms.only(&mut self.ammo_for_others, &[LeveledItem::TAG]);
        forms.only(&mut self.aim, &[AimModel::TAG]);
        if self.stats.flags & Self::HAS_NO_MODEL != 0 {
            self.model = SwappedModel::default();
        }
    }
}

/// Something to wear.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Armor {
    /// What it has in common with weapons.
    pub equipment: Equipment,
    /// What it looks like when it lies around, for men and for women.
    pub models: [SwappedModel; 2],
    /// How its parts hang together.
    pub constraint_model: Model,
    /// Who can wear it.
    pub race: Option<Link<Race>>,
    /// The parts of the body that it is on, a bit for each.
    pub body_parts: u32,
    /// The armor that this one is made from.
    pub base: Option<Link<Armor>>,
    /// What it looks like when somebody wears it.
    pub worn: Vec<WornModel>,
    /// The price in caps.
    pub price: u32,
    /// The weight.
    pub weight: f32,
    /// How much it can take.
    pub health: u32,
    /// How much damage it stops.
    pub rating: u16,
    /// The number that the next models have.
    next_index: u16,
    /// Which of the models in `worn` one sees, if no part of it says otherwise.
    pub index: u16,
    /// How much it keeps one from staggering, from 0 to 4.
    pub stagger: u32,
}

/// What armor looks like when somebody wears it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornModel {
    /// Of several, only those with the number that the armor or its parts choose are used.
    pub index: u16,
    /// The model.
    pub model: Option<Link<ArmorModel>>,
}

impl Armor {
    /// Takes what armor has that is made from `base`. Its names, magic, places for parts, kinds of damage and actor
    /// values stay its own.
    pub(crate) fn copy(&mut self, base: &Self) {
        let Self {
            equipment,
            models,
            constraint_model,
            race,
            body_parts,
            worn,
            price,
            weight,
            health,
            rating,
            index,
            stagger,
            ..
        } = base.clone();
        let own = std::mem::take(&mut self.equipment);
        self.equipment = Equipment {
            title: own.title,
            enchantment: own.enchantment,
            enchantment_amount: own.enchantment_amount,
            attach_points: own.attach_points,
            damage_types: own.damage_types,
            properties: own.properties,
            ..equipment
        };
        (self.models, self.constraint_model, self.race, self.body_parts) = (models, constraint_model, race, body_parts);
        (self.price, self.weight, self.health, self.rating) = (price, weight, health, rating);
        (self.index, self.stagger, self.worn) = (index, stagger, worn);
    }

    /// Before this version of the editor's format, ratings were hundredths.
    const WHOLE_RATINGS: u16 = 68;
    /// The first version of the editor's format with `stagger`.
    const HAS_STAGGER: u16 = 0x63;
}

impl FormType for Armor {
    const TAG: Tag = Tag(*b"ARMO");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MOD2" | b"MO2T" | b"MO2S" | b"MO2C" => self.models[0].read_numbered(field),
            b"MOD4" | b"MO4T" | b"MO4S" | b"MO4C" => self.models[1].read_numbered(field),
            b"BMCT" => self.constraint_model.path = Some(field.text()),
            b"RNAM" => self.race = field.link(),
            b"TNAM" => self.base = field.link(),
            b"BOD2" | b"BMDT" => {
                field.set(&mut self.body_parts);
                field.skip();
            }
            b"DATA" => {
                self.price = field.number().unwrap_or(0);
                self.weight = field.number().unwrap_or(0.0);
                self.health = field.number().unwrap_or(0);
            }
            b"FNAM" => {
                field.set(&mut self.rating);
                field.set(&mut self.index);
                if field.version >= Self::HAS_STAGGER {
                    field.set(&mut self.stagger);
                }
                if field.version < Self::WHOLE_RATINGS {
                    self.rating = (f32::from(self.rating) * 0.01) as u16;
                }
            }
            b"INDX" => self.next_index = field.number().unwrap_or(self.next_index),
            b"MODL" => self.worn.push(WornModel { index: self.next_index, model: field.link() }),
            _ => self.equipment.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.equipment.link(forms);
        self.equipment.keep_enchantment(forms, |magic| {
            magic.casting == Some(Casting::AsLongAsWorn) && magic.delivery == Some(Delivery::Caster)
        });
        // The last one takes the place of one that does not exist.
        let mut place = 0;
        while let Some(worn) = self.worn.get(place) {
            if worn.model.is_some_and(|model| forms.has(model)) {
                place += 1;
            } else {
                self.worn.swap_remove(place);
            }
        }
    }
}

/// What a piece of armor looks like on a body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArmorModel {
    /// Who it is made for.
    pub race: Option<Link<Race>>,
    /// Others whom it fits.
    pub other_races: Vec<Option<Link<Race>>>,
    /// The parts of the body that it is on, a bit for each.
    pub body_parts: u32,
    /// What it looks like, for men and for women.
    pub models: [SwappedModel; 2],
    /// What it looks like through the eyes of the person who wears it, for men and for women.
    pub first_person_models: [SwappedModel; 2],
    /// The textures of the skin that it shows, for men and for women.
    pub skins: [Option<Link<TextureSet>>; 2],
    /// Other textures for the skin, for men and for women.
    pub skin_swaps: [Option<Link<FormList>>; 2],
    /// Of two on the same part of the body, the one with the larger number is seen. For men and for women.
    pub priorities: [u8; 2],
    /// Whether there are models for thin and heavy bodies, for men and for women. What the bits mean is not known yet.
    pub weights: [u8; 2],
    /// How much its steps are heard.
    pub loudness: u8,
    /// How far weapons are from the body with it.
    pub weapon_distance: f32,
    /// The sounds of its steps.
    pub footsteps: Option<Link<FootstepSet>>,
    /// Something that is shown on it.
    pub art: Option<Link<ArtObject>>,
    /// How the bones of a body change so that it fits, for men and for women. No bone is there twice.
    pub bone_scales: [Vec<(String, [f32; 3])>; 2],
    /// Whether the next bones are those of women, and the name of the next one.
    next_bone: (bool, String),
}

impl FormType for ArmorModel {
    const TAG: Tag = Tag(*b"ARMA");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAM0" => self.skins[0] = field.link(),
            b"NAM1" => self.skins[1] = field.link(),
            b"NAM2" => self.skin_swaps[0] = field.link(),
            b"NAM3" => self.skin_swaps[1] = field.link(),
            b"RNAM" => self.race = field.link(),
            b"MODL" => self.other_races.push(field.link()),
            b"SNDD" => self.footsteps = field.link(),
            b"ONAM" => self.art = field.link(),
            b"BOD2" => field.set(&mut self.body_parts),
            b"DNAM" | b"DATA" => {
                field.set(&mut self.priorities[0]);
                self.priorities[1] = self.priorities[0];
                let is_old = field.tag == Tag(*b"DATA");
                if !is_old {
                    field.set(&mut self.priorities[1]);
                }
                field.set(&mut self.weights);
                field.number::<u16>();
                field.set(&mut self.loudness);
                field.bytes(if is_old { 2 } else { 1 });
                field.set(&mut self.weapon_distance);
            }
            b"BSMP" => match field.number::<u32>() {
                Some(sex @ (0 | 1)) => self.next_bone.0 = sex == 1,
                // The original writes to a wrong place then.
                _ => field.reject(),
            },
            b"BSMB" => self.next_bone.1 = field.text(),
            b"BSMS" => {
                let Some(scale) = field.number() else { return };
                let (is_woman, bone) = &self.next_bone;
                let scales = &mut self.bone_scales[usize::from(*is_woman)];
                match scales.iter_mut().find(|(other, _)| other.eq_ignore_ascii_case(bone)) {
                    Some((_, old)) => *old = scale,
                    None => scales.push((bone.clone(), scale)),
                }
            }
            tag @ [b'M', b'O', ..] => {
                let place = if tag[2] == b'D' { tag[3] } else { tag[2] };
                match place {
                    b'2' | b'3' => self.models[usize::from(place - b'2')].read_numbered(field),
                    b'4' | b'5' => self.first_person_models[usize::from(place - b'4')].read_numbered(field),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        // The last one takes the place of one that does not exist.
        let mut place = 0;
        while let Some(race) = self.other_races.get(place) {
            if race.is_some_and(|race| forms.has(race)) {
                place += 1;
            } else {
                self.other_races.swap_remove(place);
            }
        }
    }
}

/// How precisely one shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimModel {
    /// The least angle by which shots miss, in degrees.
    pub least_angle: f32,
    /// The greatest angle by which shots miss, in degrees.
    pub greatest_angle: f32,
    /// How much the angle grows with each shot.
    pub angle_per_shot: f32,
    /// How much the angle shrinks in a second.
    pub recovery: f32,
    /// How long it takes until the angle shrinks, in milliseconds.
    pub recovery_delay: u32,
    /// What the angle is multiplied by for somebody who sneaks.
    pub sneaking: f32,
    /// How fast the weapon comes back after a shot.
    pub recoil_spring: f32,
    /// What `recoil_spring` is multiplied by for somebody who aims.
    pub recoil_spring_aiming: f32,
    /// The greatest angle by which a shot moves the weapon, in degrees.
    pub greatest_recoil: f32,
    /// The least angle by which a shot moves the weapon, in degrees.
    pub least_recoil: f32,
    /// What the recoil is multiplied by for somebody who does not aim.
    pub recoil_from_hip: f32,
    /// After how many shots the recoil is greatest.
    pub runaway_shots: u32,
    /// How far to the sides the weapon can move, in degrees.
    pub recoil_arc: f32,
    /// How far the middle of `recoil_arc` is turned, in degrees.
    pub recoil_arc_turn: f32,
    /// What the angle is multiplied by for somebody who aims.
    pub aiming: f32,
    /// How calmly one aims.
    pub stability: f32,
}

impl Default for AimModel {
    fn default() -> Self {
        Self {
            least_angle: 2.0,
            greatest_angle: 8.0,
            angle_per_shot: 0.3,
            recovery: 2.0,
            recovery_delay: 60,
            sneaking: 0.8,
            recoil_spring: 125.0,
            recoil_spring_aiming: 1.0,
            greatest_recoil: 2.0,
            least_recoil: 0.25,
            recoil_from_hip: 1.0,
            runaway_shots: 10,
            recoil_arc: 60.0,
            recoil_arc_turn: 0.0,
            aiming: 0.0,
            stability: 1.0,
        }
    }
}

impl FormType for AimModel {
    const TAG: Tag = Tag(*b"AMDL");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 != *b"DNAM" {
            return;
        }
        let angles = [&mut self.least_angle, &mut self.greatest_angle, &mut self.angle_per_shot, &mut self.recovery];
        for value in angles {
            field.set(value);
        }
        field.set(&mut self.recovery_delay);
        for value in [
            &mut self.sneaking,
            &mut self.recoil_spring,
            &mut self.recoil_spring_aiming,
            &mut self.greatest_recoil,
            &mut self.least_recoil,
            &mut self.recoil_from_hip,
        ] {
            field.set(value);
        }
        field.set(&mut self.runaway_shots);
        for value in [&mut self.recoil_arc, &mut self.recoil_arc_turn, &mut self.aiming, &mut self.stability] {
            field.set(value);
        }
    }
}
