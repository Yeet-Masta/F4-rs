//! Magic, which is also what the game calls the effects of food, drugs and what people wear.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    condition::Conditions,
    destructible::Destructible,
    effect::{ArtObject, ReferenceEffect},
    explosion::Explosion,
    finish::OBJECTS,
    image::ImageModifier,
    impact::ImpactSet,
    item::{ItemSounds, Worth},
    keyword::Keywords,
    light::Light,
    list::FormList,
    model::SwappedModel,
    perk::Perk,
    projectile::Projectile,
    record::Field,
    shader::EffectShader,
    sound::Sound,
};

/// Makes types for a choice whose number in the files is that of its place in the list.
macro_rules! choices {
    ($($(#[$about:meta])* $name:ident { $($choice:ident),* $(,)? })*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[expect(missing_docs, reason = "the names say it all")]
        pub enum $name { $($choice),* }

        impl $name {
            /// Reads a choice. Gives nothing for numbers without a meaning.
            fn read(field: &mut Field<'_>) -> Option<Self> {
                [$(Self::$choice),*].get(field.number::<u32>()? as usize).copied()
            }
        }
    )*};
}

choices! {
    /// What an effect does.
    Archetype {
        ValueModifier, Script, Dispel, CureDisease, Absorb, DualValueModifier, Calm, Demoralize, Frenzy, Disarm,
        CommandSummoned, Invisibility, Light, Darkness, NightEye, Lock, Open, BoundWeapon, SummonCreature, DetectLife,
        Telekinesis, Paralyze, Reanimate, SoulTrap, TurnUndead, Guide, Unused1, CureParalysis, CureAddiction,
        CurePoison, Concussion, Stimpak, AccumulatingMagnitude, Stagger, PeakValueModifier, Cloak, Unused2, SlowTime,
        Rally, EnhanceWeapon, SpawnHazard, Etherealize, Banish, SpawnScriptedReference, Disguise, Damage, Immunity,
        PermanentReanimate, Jetpack, Chameleon,
    }
    /// How long magic works.
    Casting { AsLongAsWorn, OnceStarted, WhileHeld }
    /// Whom magic reaches.
    Delivery { Caster, Touched, Aimed, TargetActor, TargetLocation }
    /// The kind of a spell or an enchantment.
    SpellKind {
        Spell, Disease, Power, LesserPower, Ability, Poison, Enchantment, Potion, Wortcraft, LeveledSpell, Addiction,
        VoicePower, StaffEnchantment, Scroll,
    }
}

/// An effect of magic, without how strong it is.
#[derive(Clone, Debug, PartialEq)]
pub struct MagicEffect {
    /// The name that players see.
    pub title: Option<String>,
    /// What the menu says about it.
    pub description: Option<String>,
    /// What stands for it in the menu.
    pub menu_object: Option<Link<Any>>,
    /// Its labels.
    pub keywords: Keywords,
    /// When it works.
    pub conditions: Conditions,
    /// Its sounds, with the number of the event that each is for. For each event, only the last one can be more than nothing.
    pub sounds: Vec<(u32, Option<Link<Sound>>)>,
    /// Effects that it ends, the last one in the file first.
    pub counters: Vec<Link<MagicEffect>>,
    /// See the constants. What the other bits mean is not known yet.
    pub flags: u32,
    /// How much a magnitude of 1 costs.
    pub base_cost: f32,
    /// What it works with. The type depends on `archetype`.
    pub associated: Option<Link<Any>>,
    /// The actor value that says how well one uses it.
    pub skill: Option<Link<ActorValue>>,
    /// The actor value that protects from it.
    pub resistance: Option<Link<ActorValue>>,
    /// Its light.
    pub light: Option<Link<Any>>,
    /// How strong it is while it fades out.
    pub taper_weight: f32,
    /// How whom it hits looks.
    pub hit_shader: Option<Link<EffectShader>>,
    /// How an object with it looks.
    pub enchantment_shader: Option<Link<EffectShader>>,
    /// The least skill to use it.
    pub least_skill: u32,
    /// The size of the area of spells that are made from it.
    pub spellmaking_area: u32,
    /// How long spells that are made from it take to cast, in seconds.
    pub spellmaking_seconds: f32,
    /// How it fades out.
    pub taper_curve: f32,
    /// How long it fades out, in seconds.
    pub taper_seconds: f32,
    /// How much of its strength is for `second_value`.
    pub second_value_weight: f32,
    /// What it does.
    pub archetype: Option<Archetype>,
    /// The actor value that it changes.
    pub value: Option<Link<ActorValue>>,
    /// What flies to the target.
    pub projectile: Option<Link<Projectile>>,
    /// What explodes there.
    pub explosion: Option<Link<Explosion>>,
    /// How long it works.
    pub casting: Option<Casting>,
    /// Whom it reaches.
    pub delivery: Option<Delivery>,
    /// Another actor value that it changes.
    pub second_value: Option<Link<ActorValue>>,
    /// What one sees at the hands of whoever casts it.
    pub casting_art: Option<Link<ArtObject>>,
    /// What one sees on whom it hits.
    pub hit_art: Option<Link<ArtObject>>,
    /// What happens where it hits.
    pub impacts: Option<Link<ImpactSet>>,
    /// How much one learns when one uses it.
    pub skill_factor: f32,
    /// What changes if both hands cast it.
    pub dual_cast: Option<Link<Any>>,
    /// How much larger it looks then.
    pub dual_cast_scale: f32,
    /// What one sees on an object with it.
    pub enchantment_art: Option<Link<ArtObject>>,
    /// More of what one sees on whom it hits.
    pub hit_visuals: Option<Link<ReferenceEffect>>,
    /// More of what one sees on an object with it.
    pub enchantment_visuals: Option<Link<ReferenceEffect>>,
    /// The spell that works while one holds it.
    pub equip_ability: Option<Link<Spell>>,
    /// How the picture changes for the player.
    pub image: Option<Link<ImageModifier>>,
    /// The perk that one has while it works.
    pub perk: Option<Link<Perk>>,
    /// How loud casting is for others: 0 loud, 1 normal, 2 silent, 3 very loud, 4 quiet.
    pub loudness: u32,
    /// How much people like to use it who are not the player.
    pub ai_score: f32,
    /// How long they wait until they use it again, in seconds.
    pub ai_delay: f32,
}

impl Default for MagicEffect {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            menu_object: None,
            keywords: Keywords::default(),
            conditions: Conditions::default(),
            sounds: Vec::new(),
            counters: Vec::new(),
            flags: 0,
            base_cost: 0.0,
            associated: None,
            skill: None,
            resistance: None,
            light: None,
            taper_weight: 0.0,
            hit_shader: None,
            enchantment_shader: None,
            least_skill: 0,
            spellmaking_area: 0,
            spellmaking_seconds: 0.0,
            taper_curve: 0.0,
            taper_seconds: 0.0,
            second_value_weight: 0.0,
            archetype: Some(Archetype::ValueModifier),
            value: None,
            projectile: None,
            explosion: None,
            casting: None,
            delivery: None,
            second_value: None,
            casting_art: None,
            hit_art: None,
            impacts: None,
            skill_factor: 0.0,
            dual_cast: None,
            dual_cast_scale: 1.0,
            enchantment_art: None,
            hit_visuals: None,
            enchantment_visuals: None,
            equip_ability: None,
            image: None,
            perk: None,
            loudness: 1,
            ai_score: 0.0,
            ai_delay: 0.0,
        }
    }
}

impl MagicEffect {
    /// The flag of an effect that makes others hostile.
    pub const IS_HOSTILE: u32 = 1;
    /// The flag of an effect whose duration does not count.
    pub const HAS_NO_DURATION: u32 = 1 << 9;
    /// The flag of an effect whose magnitude does not count.
    pub const HAS_NO_MAGNITUDE: u32 = 1 << 10;
    /// The flag of an effect whose area does not count.
    pub const HAS_NO_AREA: u32 = 1 << 11;
    /// The flag of an effect that makes a weapon for a time. The game finds that out from the archetype.
    pub const IS_BOUND_WEAPON: u32 = 1 << 18;
    /// The flag of an effect whose projectile stays as a wall. The game finds that out when all plugins are read.
    pub const IS_WALL: u32 = 1 << 25;

    /// Before this version of the editor's format, actor values had numbers of their own, which the port does not read.
    const LEAST: u16 = 0x4e;

    /// Reads `DATA`.
    fn read_data(&mut self, field: &mut Field<'_>) {
        fn number(field: &mut Field<'_>) -> f32 {
            field.number().unwrap_or(0.0)
        }
        self.flags = field.number().unwrap_or(0);
        self.base_cost = number(field);
        self.associated = field.link();
        self.skill = field.link();
        self.resistance = field.link();
        // How many effects it ends, which other fields show too, and two bytes without a use.
        field.number::<u32>();
        self.light = field.link();
        self.taper_weight = number(field);
        self.hit_shader = field.link();
        self.enchantment_shader = field.link();
        self.least_skill = field.number().unwrap_or(0);
        self.spellmaking_area = field.number().unwrap_or(0);
        self.spellmaking_seconds = number(field);
        self.taper_curve = number(field);
        self.taper_seconds = number(field);
        self.second_value_weight = number(field);
        self.archetype = Archetype::read(field);
        self.value = field.link();
        self.projectile = field.link();
        self.explosion = field.link();
        self.casting = Casting::read(field);
        self.delivery = Delivery::read(field);
        self.second_value = field.link();
        self.casting_art = field.link();
        self.hit_art = field.link();
        self.impacts = field.link();
        self.skill_factor = number(field);
        self.dual_cast = field.link();
        self.dual_cast_scale = number(field);
        self.enchantment_art = field.link();
        self.hit_visuals = field.link();
        self.enchantment_visuals = field.link();
        self.equip_ability = field.link();
        self.image = field.link();
        self.perk = field.link();
        self.loudness = field.number().unwrap_or(0);
        self.ai_score = number(field);
        self.ai_delay = number(field);
    }
}

impl FormType for MagicEffect {
    const TAG: Tag = Tag(*b"MGEF");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DNAM" => self.description = Some(field.translated()),
            b"MDOB" => self.menu_object = field.link(),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"DATA" if field.version < Self::LEAST => {}
            b"DATA" => self.read_data(field),
            b"SNDD" => {
                while field.left() >= 8 {
                    let event = field.number().unwrap_or(0);
                    let sound = field.link();
                    if !self.sounds.iter().any(|(other, sound)| *other == event && sound.is_some()) {
                        self.sounds.push((event, sound));
                    }
                }
                // Many have an empty field.
                field.skip();
            }
            // The original puts later ones first.
            b"ESCE" => {
                if let Some(effect) = field.link() {
                    self.counters.insert(0, effect);
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        forms.link_sounds(&mut self.sounds);
        self.counters.retain(|&effect| forms.has(effect));
        forms.only(&mut self.menu_object, &OBJECTS);
        forms.only(&mut self.light, &[Light::TAG]);
        let projectile = self.projectile.and_then(|projectile| forms.get(projectile));
        let is_wall = projectile.is_some_and(|projectile| projectile.data.flags & Projectile::BARRIER != 0);
        self.flags &= !(Self::IS_WALL | Self::IS_BOUND_WEAPON);
        if is_wall {
            self.flags |= Self::IS_WALL;
        }
        if self.archetype == Some(Archetype::BoundWeapon) {
            self.flags |= Self::IS_BOUND_WEAPON;
        }
    }
}

/// What all kinds of magic have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Magic {
    /// The name that players see.
    pub title: Option<String>,
    /// Its labels.
    pub keywords: Keywords,
    /// What it does.
    pub effects: Vec<AppliedEffect>,
    /// The effect whose numbers are in the next field.
    next: Option<Link<MagicEffect>>,
    /// Whether there was no room for the last effect. The conditions after it are for it, and go too.
    is_full: bool,
}

/// An effect, and how strong it is.
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedEffect {
    /// The effect.
    pub effect: Link<MagicEffect>,
    /// How strong it is.
    pub magnitude: f32,
    /// The size of the area where it works.
    pub area: u32,
    /// How long it works, in seconds.
    pub duration: u32,
    /// When it works.
    pub conditions: Conditions,
}

impl Magic {
    /// Puts right what only shows when all plugins are read.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        let mut known: Vec<AppliedEffect> = Vec::new();
        for effect in self.effects.drain(..) {
            if forms.has(effect.effect) {
                known.push(effect);
            } else if let Some(last) = known.last_mut() {
                // The original does not leave out the conditions of the effect. They count for the one before it, which
                // can even be that of another record. Here, they are lost then.
                last.conditions.0.extend(effect.conditions.0);
            }
        }
        self.effects = known;
    }

    /// The most effects that the original has room for.
    const MOST_EFFECTS: usize = 0xff;
    /// Before this version of the editor's format, `EFIT` had another order, which the port does not read.
    const LEAST: u16 = 22;

    /// Takes what a field says if it is about what all kinds of magic have.
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"EFID" => self.next = field.link(),
            b"EFIT" if field.version < Self::LEAST => {}
            b"EFIT" => {
                let magnitude = field.number().unwrap_or(0.0);
                let [area, duration] = [0; 2].map(|none| field.number().unwrap_or(none));
                let Some(effect) = self.next.take() else { return };
                self.is_full = self.effects.len() == Self::MOST_EFFECTS;
                if !self.is_full {
                    let conditions = Conditions::default();
                    self.effects.push(AppliedEffect { effect, magnitude, area, duration, conditions });
                }
            }
            b"CTDA" | b"CIS1" | b"CIS2" => match self.effects.last_mut() {
                Some(effect) if !self.is_full => effect.conditions.read(field),
                _ => field.skip(),
            },
            _ => {}
        }
    }
}

/// Something that people cast, or that works on them all the time.
#[derive(Clone, Debug, PartialEq)]
pub struct Spell {
    /// What it does.
    pub magic: Magic,
    /// What the menu says about it.
    pub description: Option<String>,
    /// Where it is held.
    pub slot: Option<Link<EquipSlot>>,
    /// What stands for it in the menu.
    pub menu_object: Option<Link<Any>>,
    /// What it costs, or -1 if that follows from its effects.
    pub cost: i32,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u32,
    /// What kind it is.
    pub kind: Option<SpellKind>,
    /// How long it takes to cast it, in seconds.
    pub charge_seconds: f32,
    /// How long it works.
    pub casting: Option<Casting>,
    /// Whom it reaches.
    pub delivery: Option<Delivery>,
    /// How long casting goes on, in seconds.
    pub cast_seconds: f32,
    /// How far it reaches.
    pub range: f32,
    /// The perk with which it costs half.
    pub perk: Option<Link<Perk>>,
}

impl Default for Spell {
    fn default() -> Self {
        Self {
            magic: Magic::default(),
            description: None,
            slot: None,
            menu_object: None,
            cost: -1,
            flags: 0,
            kind: Some(SpellKind::Spell),
            charge_seconds: 0.0,
            casting: None,
            delivery: None,
            cast_seconds: 0.0,
            range: 0.0,
            perk: None,
        }
    }
}

impl Spell {
    /// The first version of the editor's format in which `perk` counts.
    const HAS_PERK: u16 = 0x22;
}

impl FormType for Spell {
    const TAG: Tag = Tag(*b"SPEL");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"SPIT" => {
                field.set(&mut self.cost);
                field.set(&mut self.flags);
                self.kind = SpellKind::read(field);
                field.set(&mut self.charge_seconds);
                self.casting = Casting::read(field);
                self.delivery = Delivery::read(field);
                field.set(&mut self.cast_seconds);
                field.set(&mut self.range);
                self.perk = field.link().filter(|_| field.version >= Self::HAS_PERK);
            }
            b"DESC" => self.description = Some(field.description()),
            b"ETYP" => self.slot = field.link(),
            b"MDOB" => self.menu_object = field.link(),
            _ => self.magic.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.magic.link(forms);
        forms.only(&mut self.menu_object, &OBJECTS);
    }
}

/// Magic that belongs to an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Enchantment {
    /// What it does.
    pub magic: Magic,
    /// What it costs, or -1 if that follows from its effects.
    pub cost: i32,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u32,
    /// How long it works.
    pub casting: Option<Casting>,
    /// How much of it an object has, or -1 if that follows from its effects.
    pub amount: i32,
    /// Whom it reaches.
    pub delivery: Option<Delivery>,
    /// What kind it is.
    pub kind: Option<SpellKind>,
    /// How long it takes to cast it, in seconds.
    pub charge_seconds: f32,
    /// The enchantment that this one is a kind of.
    pub base: Option<Link<Enchantment>>,
    /// Labels of the objects that can have it.
    pub fits: Option<Link<FormList>>,
}

impl Default for Enchantment {
    fn default() -> Self {
        Self {
            magic: Magic::default(),
            cost: -1,
            flags: 0,
            casting: None,
            amount: -1,
            delivery: None,
            kind: Some(SpellKind::Enchantment),
            charge_seconds: 0.0,
            base: None,
            fits: None,
        }
    }
}

impl FormType for Enchantment {
    const TAG: Tag = Tag(*b"ENCH");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ENIT" => {
                field.set(&mut self.cost);
                field.set(&mut self.flags);
                self.casting = Casting::read(field);
                field.set(&mut self.amount);
                self.delivery = Delivery::read(field);
                self.kind = SpellKind::read(field);
                field.set(&mut self.charge_seconds);
                self.base = field.link();
                self.fits = field.link();
            }
            _ => self.magic.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.magic.link(forms);
    }
}

/// Food, drinks and drugs.
#[derive(Clone, Debug, PartialEq)]
pub struct Ingestible {
    /// What it does.
    pub magic: Magic,
    /// What the menu says about it.
    pub description: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: ItemSounds,
    /// What is heard when somebody makes something with it.
    pub crafting_sound: Option<Link<Sound>>,
    /// Where it is held.
    pub slot: Option<Link<EquipSlot>>,
    /// The weight.
    pub weight: f32,
    /// The price in caps, or -1 if that follows from its effects.
    pub price: i32,
    /// Bits that say what it is. What they mean is not known yet.
    pub flags: u32,
    /// What somebody has who is addicted to it.
    pub addiction: Option<Link<Spell>>,
    /// How likely one becomes addicted.
    pub addiction_chance: f32,
    /// What the addiction is called.
    pub addiction_title: Option<String>,
    /// What is heard when somebody eats, drinks or takes it.
    pub use_sound: Option<Link<Sound>>,
}

impl Default for Ingestible {
    fn default() -> Self {
        Self {
            magic: Magic::default(),
            description: None,
            model: SwappedModel::default(),
            destructible: None,
            sounds: ItemSounds::default(),
            crafting_sound: None,
            slot: None,
            weight: 0.0,
            price: -1,
            flags: 0,
            addiction: None,
            addiction_chance: 0.0,
            addiction_title: None,
            use_sound: None,
        }
    }
}

impl FormType for Ingestible {
    const TAG: Tag = Tag(*b"ALCH");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"DATA" => field.set(&mut self.weight),
            b"ENIT" => {
                field.set(&mut self.price);
                field.set(&mut self.flags);
                self.addiction = field.link();
                field.set(&mut self.addiction_chance);
                self.use_sound = field.link();
            }
            b"DESC" => self.description = Some(field.description()),
            b"DNAM" => self.addiction_title = Some(field.translated()),
            b"CUSD" => self.crafting_sound = field.link(),
            b"ETYP" => self.slot = field.link(),
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            _ => {
                self.magic.read(field);
                if !field.is_used() {
                    self.model.read(field);
                }
            }
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.magic.link(forms);
        self.destructible.iter_mut().for_each(|it| it.link(forms));
        self.sounds.link(forms);
        forms.link_sound(&mut self.crafting_sound);
        forms.link_sound(&mut self.use_sound);
    }
}

/// Something for a drug or a poison. The game has only one, which is not used.
#[derive(Clone, Debug, PartialEq)]
pub struct Ingredient {
    /// What it does.
    pub magic: Magic,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: ItemSounds,
    /// Where it is held.
    pub slot: Option<Link<EquipSlot>>,
    /// What it costs and weighs.
    pub worth: Worth,
    /// What its magic costs, or -1 if that follows from its effects.
    pub cost: i32,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u32,
}

impl Default for Ingredient {
    fn default() -> Self {
        Self {
            magic: Magic::default(),
            model: SwappedModel::default(),
            destructible: None,
            sounds: ItemSounds::default(),
            slot: None,
            worth: Worth::default(),
            cost: -1,
            flags: 0,
        }
    }
}

impl FormType for Ingredient {
    const TAG: Tag = Tag(*b"INGR");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"DATA" => self.worth.read(field),
            b"ENIT" => {
                field.set(&mut self.cost);
                field.set(&mut self.flags);
            }
            b"ETYP" => self.slot = field.link(),
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            _ => {
                self.magic.read(field);
                if !field.is_used() {
                    self.model.read(field);
                }
            }
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.magic.link(forms);
        self.destructible.iter_mut().for_each(|it| it.link(forms));
        self.sounds.link(forms);
    }
}
