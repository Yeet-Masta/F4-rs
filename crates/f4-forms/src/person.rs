//! People, and everything else that can walk and fight.

mod extra;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    activator::{Furniture, Terminal},
    class::{Class, Properties},
    color::ColorForm,
    combat::{CombatStyle, EquipSlot},
    destructible::Destructible,
    equipment::Armor,
    faction::Faction,
    global::Global,
    head::HeadPart,
    item::Contents,
    keyword::{Keyword, KeywordKind, Keywords},
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    list::FormList,
    magic::Spell,
    material::TextureSet,
    package::Package,
    perk::Perk,
    race::Race,
    record::Field,
    sound::Sound,
    voice::VoiceType,
};

/// Somebody, or a kind of creature.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// The name that players see.
    pub title: Option<String>,
    /// A shorter name.
    pub short_title: Option<String>,
    /// What players see instead of "Talk" when they look at the person.
    pub activate_text: Option<String>,
    /// The race.
    pub race: Option<Link<Race>>,
    /// What the person wears as skin, if not that of the race.
    pub skin: Option<Link<Armor>>,
    /// The skin that is shown from far away.
    pub far_skin: Option<Link<Armor>>,
    /// The class.
    pub class: Option<Link<Class>>,
    /// The voice.
    pub voice: Option<Link<VoiceType>>,
    /// Labels.
    pub keywords: Keywords,
    /// The factions, with the rank in each.
    pub factions: Vec<(Link<Faction>, i8)>,
    /// Level, and other numbers.
    pub stats: PersonStats,
    /// Whom the person is copied from.
    pub templates: Templates,
    /// How the person behaves.
    pub behavior: Behavior,
    /// What the person does over the day. The first that fits counts.
    pub packages: Vec<Link<Package>>,
    /// Lists of packages for special moments.
    pub special_packages: SpecialPackages,
    /// Spells and abilities. Some places can be empty.
    pub spells: Vec<Option<Link<Any>>>,
    /// The perks, with the rank of each.
    pub perks: Vec<(Option<Link<Perk>>, u8)>,
    /// Values of the person. The original has some for people whose record has none, which no file leaves out.
    pub properties: Properties,
    /// What the person has.
    pub contents: Contents,
    /// What remains when the person dies.
    pub death_items: Option<Link<LeveledItem>>,
    /// What the person wears.
    pub outfit: Option<Link<Any>>,
    /// What the person wears in bed.
    pub sleep_outfit: Option<Link<Any>>,
    /// The frame of the power armor that the person begins in.
    pub power_armor: Option<Link<Furniture>>,
    /// How the person fights.
    pub combat_style: Option<Link<CombatStyle>>,
    /// Attacks that differ from those of the race.
    pub attacks: Attacks,
    /// What one can give to the person.
    pub gifts: Option<Link<FormList>>,
    /// The faction that notices crimes against the person.
    pub crime_faction: Option<Link<Faction>>,
    /// The kind of place where this person must be.
    pub location_type: Option<Link<Keyword>>,
    /// What one sees when one uses the person as a terminal.
    pub terminal: Option<Link<Any>>,
    /// Labels of the places where parts can be attached.
    pub attach_points: Vec<Option<Link<Keyword>>>,
    /// How the person breaks.
    pub destructible: Option<Destructible>,
    /// How loud the person is: 0 loud, 1 normal, 2 silent, 3 very loud, 4 quiet.
    pub loudness: u8,
    /// The sounds that the person makes all the time.
    pub sounds: Option<PersonSounds>,
    /// Another person whose sounds are used.
    pub sounds_of: Option<Link<Person>>,
    /// What the person looks like.
    pub looks: Looks,
}

/// Numbers of a person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersonStats {
    /// See the constants. What the other bits mean is not known yet.
    pub flags: u32,
    /// What is added to the experience for killing the person.
    pub experience: i16,
    /// The level, or a thousandth of what the level of the player is multiplied by, depending on `flags`.
    pub level: u16,
    /// The least level if it depends on the player.
    pub least_level: u16,
    /// The highest level if it depends on the player.
    pub highest_level: u16,
    /// How much the person likes others.
    pub disposition: u16,
    /// Bits for what is taken from the templates, one for each [`PersonPart`](crate::inheritance::PersonPart).
    pub from_templates: u16,
    /// The health at which the person falls down instead of dying.
    pub bleedout: i16,
    /// The health that follows from class and level.
    pub health: i16,
    /// The action points that follow from class and level.
    pub action_points: i16,
    /// How far away the model for far away is shown.
    pub far_distance: u16,
    /// How many weapons the person shows.
    pub shown_weapons: u8,
}

/// Whom a person is copied from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Templates {
    /// Another person, or a list of people.
    pub base: Option<Link<Any>>,
    /// Others for parts of the person, in the order of [`PersonPart`](crate::inheritance::PersonPart).
    pub parts: Option<[Option<Link<Any>>; 13]>,
    /// How likely the person is a legendary one.
    pub legendary_chance: Option<Link<Global>>,
    /// Whom the person is copied from then.
    pub legendary: Option<Link<Any>>,
}

/// How a person behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Behavior {
    /// Whom the person attacks: 0 nobody, 1 enemies, 2 enemies and neutrals, 3 everybody.
    pub aggression: u8,
    /// How soon the person flees: from 0, always, to 4, never.
    pub confidence: u8,
    /// How often the person moves about.
    pub energy: u8,
    /// Which crimes the person commits.
    pub morality: u8,
    /// Whom the person helps: 0 nobody, 1 allies, 2 friends and allies.
    pub assistance: u8,
    /// Whether `radii` counts.
    pub has_radii: bool,
    /// How near one can come before the person warns, warns and attacks, and attacks.
    pub radii: [u16; 3],
    /// Whether the person does not slow down before the target.
    pub has_no_slow_approach: bool,
}

/// Lists of packages for special moments.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpecialPackages {
    /// What the person does if nothing else fits.
    pub default: Option<Link<FormList>>,
    /// If the person watches a fight.
    pub spectator: Option<Link<FormList>>,
    /// If the person sees a dead body.
    pub sees_body: Option<Link<FormList>>,
    /// If the person warns somebody as a guard.
    pub guard_warns: Option<Link<FormList>>,
    /// When a fight begins.
    pub enters_combat: Option<Link<FormList>>,
    /// When the person follows somebody and gets an order.
    pub follower_order: Option<Link<FormList>>,
    /// In an elevator.
    pub elevator: Option<Link<FormList>>,
}

impl SpecialPackages {
    /// Takes lists away in which there is nothing, or something else than packages.
    pub(crate) fn link(&mut self, forms: &Forms) {
        // [`Forms`] has lists before people, so they have already lost what does not exist.
        let has_packages = |list: Link<FormList>| {
            let list = forms.get(list).map_or(&[][..], |list| &list.data.forms);
            !list.is_empty() && list.iter().flatten().all(|form| forms.is_any(form.id, &[Package::TAG]))
        };
        let Self { default: _, spectator, sees_body, guard_warns, enters_combat, follower_order, elevator } = self;
        for list in [spectator, sees_body, guard_warns, enters_combat, follower_order, elevator] {
            *list = list.filter(|&list| has_packages(list));
        }
    }
}

impl Templates {
    /// Takes links away that lead to nobody.
    fn link(&mut self, forms: &Forms) {
        let Self { base, parts, legendary_chance: _, legendary } = self;
        for template in [base, legendary].into_iter().chain(parts.iter_mut().flatten()) {
            forms.only(template, &[Person::TAG, LeveledCharacter::TAG]);
        }
    }
}

/// Attacks of a person or a race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attacks {
    /// The attacks, each with the name of the event of the movements that begins it.
    pub attacks: Vec<(String, Attack)>,
    /// A race whose attacks are used for what is not said here.
    pub default_race: Option<Link<Race>>,
    /// The attack whose name is in the next field.
    next: Option<Attack>,
    /// The place of the attack that the next fields are about.
    last: Option<usize>,
}

/// An attack.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Attack {
    /// What the damage is multiplied by.
    pub damage_factor: f32,
    /// How often it is chosen, compared to others.
    pub chance: f32,
    /// A spell that works on whom it hits.
    pub spell: Option<Link<Any>>,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u32,
    /// The angle at which it begins.
    pub attack_angle: f32,
    /// The angle in which it hits.
    pub strike_angle: f32,
    /// What is added to how much it makes others stagger.
    pub stagger: i32,
    /// Its label.
    pub kind: Option<Link<Keyword>>,
    /// How likely it knocks somebody down.
    pub knockdown: f32,
    /// How long the person rests after it, in seconds.
    pub recovery_seconds: f32,
    /// What the action points for it are multiplied by.
    pub action_points_factor: f32,
    /// Where the weapon for it is held.
    pub weapon_slot: Option<Link<EquipSlot>>,
    /// The slot that something must be in.
    pub required_slot: Option<Link<EquipSlot>>,
}

/// Sounds that a person makes all the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersonSounds {
    /// The sounds.
    pub loops: Vec<LoopingSound>,
    /// Whether they stop when the person is unconscious.
    pub stop_if_unconscious: bool,
    /// The label for the next sound.
    keyword: Option<Link<Keyword>>,
}

/// A sound that a person makes all the time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoopingSound {
    /// The sound.
    pub sound: Option<Link<Sound>>,
    /// The label that it depends on.
    pub keyword: Option<Link<Keyword>>,
}

/// What a person looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct Looks {
    /// How tall the person is, at least and at most, compared to others of the race.
    pub height: [f32; 2],
    /// How thin, muscular and large the person is.
    pub weight: [f32; 3],
    /// The parts of the head.
    pub head_parts: Vec<Option<Link<HeadPart>>>,
    /// The color of the hair.
    pub hair_color: Option<Link<ColorForm>>,
    /// The color of the beard.
    pub beard_color: Option<Link<ColorForm>>,
    /// The textures of the face.
    pub face: Option<Link<TextureSet>>,
    /// The color of the body as red, green, blue and strength.
    pub body_tint: [u8; 4],
    /// The shape of the face, by the numbers that the race gives to changes of it.
    pub face_shapes: Vec<(u32, f32)>,
    /// How much regions of the body are changed, from -1 to 1. Nothing if none is.
    pub body_shapes: Option<[f32; 5]>,
    /// How bones of the face are moved, by the numbers that the race gives to regions of it.
    pub face_bones: Vec<(u32, BoneShape)>,
    /// What all of `face_bones` is multiplied by.
    pub face_bones_factor: f32,
    /// Make-up, scars and the like.
    pub tints: Vec<Tint>,
    /// Another person whose face this is, if it is from a template. That one may have it from another again.
    pub face_of: Option<Link<Person>>,
    /// Numbers for `face_shapes`, whose values are in the next field.
    keys: Vec<u32>,
    /// The number for the next one of `face_bones`.
    bone: u32,
}

/// How a bone of the face is moved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoneShape {
    /// By how much it is moved.
    pub position: [f32; 3],
    /// By how much it is turned.
    pub rotation: [f32; 3],
    /// By how much it is larger.
    pub scale: [f32; 3],
}

/// Something on the face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    /// The number that the race gives to it.
    pub id: u16,
    /// How strong it is, in percent.
    pub strength: u8,
    /// What it is.
    pub look: TintLook,
}

/// The kind of a tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintLook {
    /// A mask.
    Mask,
    /// A mask with a color, and the number of that color in the race.
    ///
    /// The color is red, green, blue and a byte that is not used.
    Palette([u8; 4], u16),
    /// A set of textures.
    Textures,
}

impl Default for Person {
    fn default() -> Self {
        Self {
            title: None,
            short_title: None,
            activate_text: None,
            race: None,
            skin: None,
            far_skin: None,
            class: None,
            voice: None,
            keywords: Keywords::default(),
            factions: Vec::new(),
            stats: PersonStats::default(),
            templates: Templates::default(),
            behavior: Behavior::default(),
            packages: Vec::new(),
            special_packages: SpecialPackages::default(),
            spells: Vec::new(),
            perks: Vec::new(),
            properties: Properties::default(),
            contents: Contents::default(),
            death_items: None,
            outfit: None,
            sleep_outfit: None,
            power_armor: None,
            combat_style: None,
            attacks: Attacks::default(),
            gifts: None,
            crime_faction: None,
            location_type: None,
            terminal: None,
            attach_points: Vec::new(),
            destructible: None,
            loudness: 1,
            sounds: None,
            sounds_of: None,
            looks: Looks::default(),
        }
    }
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            height: [1.0; 2],
            weight: [1.0 / 3.0; 3],
            head_parts: Vec::new(),
            hair_color: None,
            beard_color: None,
            face: None,
            body_tint: [0; 4],
            face_shapes: Vec::new(),
            body_shapes: None,
            face_bones: Vec::new(),
            face_bones_factor: 1.0,
            tints: Vec::new(),
            face_of: None,
            keys: Vec::new(),
            bone: 0,
        }
    }
}

impl Default for PersonStats {
    fn default() -> Self {
        Self {
            flags: 0,
            experience: 0,
            level: 1,
            least_level: 0,
            highest_level: 0,
            // What the setting `iBaseDisposition` says if no file changes it.
            disposition: 35,
            from_templates: 0,
            bleedout: 0,
            health: 0,
            action_points: 0,
            far_distance: 0,
            shown_weapons: 1,
        }
    }
}

impl PersonStats {
    /// The flag of a woman, or of a female creature.
    pub const IS_FEMALE: u32 = 1;
    /// The flag of people through whom everything passes.
    pub const IS_GHOST: u32 = 1 << 29;
    /// The flag of people whom nothing harms.
    pub const IS_INVULNERABLE: u32 = 1 << 31;
    /// The flag of a person who cannot die.
    pub const IS_ESSENTIAL: u32 = 1 << 1;
    /// The flag of a person who is there again some time after dying.
    pub const RESPAWNS: u32 = 1 << 3;
    /// The flag of a person whom the display of how hidden the player is ignores.
    pub const IS_NOT_ON_STEALTH_METER: u32 = 1 << 6;
    /// The flag of a person whom only the player can kill.
    pub const IS_PROTECTED: u32 = 1 << 11;
    /// The flag of a person whose tints count even if the game uses faces that were made before.
    pub const HAS_OWN_FACE: u32 = 1 << 2;
    /// The flag of a person with own `sounds`, which `sounds_of` does not count for.
    pub const HAS_OWN_SOUNDS: u32 = 1 << 8;
    /// The flag of a person whose health and action points follow from class and level.
    pub const HAS_AUTOMATIC_STATS: u32 = 1 << 4;
    /// The flag of a person whose `level` is a factor for that of the player.
    pub const DEPENDS_ON_PLAYER: u32 = 1 << 7;
    /// The flag of a person for whom leveled lists give a template anew for each part, also if it is the same list.
    pub const CHOOSES_FOR_EACH_PART: u32 = 1 << 9;
    /// The flag of a person whose `bleedout` counts.
    pub const HAS_OWN_BLEEDOUT: u32 = 1 << 18;
    /// The flag of a person who moves like one of the other sex.
    pub const HAS_OPPOSITE_ANIMATIONS: u32 = 1 << 19;

    /// The bit of `from_templates` of a person who has everything from the templates already.
    pub const IS_COMPLETE: u16 = 1 << 15;
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            aggression: 0,
            confidence: 2,
            energy: 50,
            morality: 3,
            assistance: 0,
            has_radii: false,
            radii: [0; 3],
            has_no_slow_approach: false,
        }
    }
}

impl Behavior {
    /// Reads `AIDT`.
    fn read(field: &mut Field<'_>) -> Self {
        let mut byte = || field.number::<u8>().unwrap_or(0);
        let [aggression, confidence, energy, morality, _, assistance, has_radii, _] = std::array::from_fn(|_| byte());
        let radii = [0; 3].map(|none: u32| u16::try_from(field.number().unwrap_or(none)).unwrap_or(u16::MAX));
        // The original only keeps the lowest bit of flags.
        let has_no_slow_approach = field.number::<u8>().unwrap_or(0) & 1 != 0;
        // Not used.
        field.skip();
        Self {
            // The original only has room for the lowest bits.
            aggression: aggression & 3,
            confidence: if confidence & 7 < 5 { confidence & 7 } else { 0 },
            energy,
            morality: if morality < 4 { morality } else { Self::default().morality },
            assistance: assistance & 3,
            has_radii: has_radii & 1 != 0,
            radii,
            has_no_slow_approach,
        }
    }
}

impl SpecialPackages {
    /// Takes what a field says if it is about these.
    pub(crate) fn read(&mut self, field: &mut Field<'_>) {
        let list = match &field.tag.0 {
            b"DPLT" => return self.default = field.link(),
            b"SPOR" => &mut self.spectator,
            b"OCOR" => &mut self.sees_body,
            b"GWOR" => &mut self.guard_warns,
            b"ECOR" => &mut self.enters_combat,
            b"FCPL" => &mut self.follower_order,
            b"RCLR" => &mut self.elevator,
            _ => return,
        };
        *list = field.link();
    }
}

impl Attacks {
    /// The first version of the editor's format with `stagger`. Before, there was a number that is not used.
    const HAS_STAGGER: u16 = 87;

    /// Takes what a field says if it is about attacks.
    pub(crate) fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ATKD" => {
                let mut attack = Attack::default();
                field.set(&mut attack.damage_factor);
                field.set(&mut attack.chance);
                attack.spell = field.link();
                field.set(&mut attack.flags);
                field.set(&mut attack.attack_angle);
                field.set(&mut attack.strike_angle);
                if field.version < Self::HAS_STAGGER {
                    field.number::<u32>();
                }
                attack.kind = field.link();
                field.set(&mut attack.knockdown);
                field.set(&mut attack.recovery_seconds);
                field.set(&mut attack.action_points_factor);
                if field.version >= Self::HAS_STAGGER {
                    field.set(&mut attack.stagger);
                }
                self.next = Some(attack);
            }
            b"ATKE" => {
                let Some(attack) = self.next.take() else { return };
                let name = field.text();
                let is_same = |(other, _): &(String, Attack)| other.eq_ignore_ascii_case(&name);
                let place = self.attacks.iter().position(is_same).unwrap_or(self.attacks.len());
                if let Some(old) = self.attacks.get_mut(place) {
                    old.1 = attack;
                } else {
                    self.attacks.push((name, attack));
                }
                self.last = Some(place);
            }
            b"ATKW" | b"ATKS" => {
                let is_weapon = field.tag.0 == *b"ATKW";
                let slot = field.link();
                if let Some((_, attack)) = self.last.and_then(|place| self.attacks.get_mut(place)) {
                    *if is_weapon { &mut attack.weapon_slot } else { &mut attack.required_slot } = slot;
                }
            }
            // The original does not use this.
            b"ATKT" => field.skip(),
            b"ATKR" => self.default_race = field.link(),
            _ => {}
        }
    }
}

impl Looks {
    /// How many changes of the face there were in old versions.
    const OLD_FACE_SHAPES: u32 = 19;

    /// Takes what a field says if it is about looks.
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            // The original keeps the least height below the highest one, and takes what is not a number as 0.
            b"NAM6" | b"NAM4" => {
                let is_least = field.tag.0 == *b"NAM6";
                let height = field.number().filter(|height: &f32| *height != 0.0 && !height.is_nan()).unwrap_or(1.0);
                self.height = match self.height {
                    [_, most] if is_least => [height, if height > most { height } else { most }],
                    [least, _] => [if height < least { height } else { least }, height],
                };
            }
            b"MWGT" => field.set_all(&mut self.weight),
            b"PNAM" | b"HEAD" | b"ENAM" => self.head_parts.push(field.link()),
            b"HCLF" => self.hair_color = field.link(),
            b"BCLF" => self.beard_color = field.link(),
            b"FTST" => self.face = field.link(),
            b"QNAM" => {
                // The original converts to a whole number and keeps the lowest byte.
                self.body_tint = [0.0; 4].map(|none: f32| {
                    let strength = field.number().unwrap_or(none) * 255.0;
                    // Numbers that are too large become the lowest one there, whose lowest byte is 0.
                    if strength.abs() < 2_147_483_648.0 { strength as i32 as u8 } else { 0 }
                });
            }
            b"MSDK" => self.keys = std::iter::from_fn(|| (field.left() >= 4).then(|| field.number())?).collect(),
            b"MSDV" => {
                self.face_shapes.clear();
                for key in std::mem::take(&mut self.keys) {
                    let Some(value) = field.number() else { break };
                    Self::set(&mut self.face_shapes, key, value);
                }
            }
            b"NAM9" => {
                self.face_shapes = (0..Self::OLD_FACE_SHAPES).map(|key| (key, field.number().unwrap_or(0.0))).collect();
            }
            b"MRSV" => {
                // The original takes what is not a number as the lowest one.
                let shapes = [0.0; 5].map(|none: f32| field.number().unwrap_or(none).max(-1.0).clamp(-1.0, 1.0));
                self.body_shapes = Some(shapes).filter(|shapes| shapes.iter().any(|shape| *shape != 0.0));
            }
            b"FMRI" => field.set(&mut self.bone),
            b"FMRS" => {
                let mut shape = BoneShape::default();
                field.set_all(&mut shape.position);
                field.set_all(&mut shape.rotation);
                field.set_all(&mut shape.scale);
                // The original marks numbers that are not set with this one, and takes what is not a number the same way.
                for number in shape.position.iter_mut().chain(&mut shape.rotation).chain(&mut shape.scale) {
                    if number.is_nan() || *number == f32::MAX {
                        *number = 0.0;
                    }
                }
                Self::set(&mut self.face_bones, self.bone, shape);
            }
            b"FMIN" => {
                // The original takes what is not a number as 1.
                self.face_bones_factor = field.number().filter(|factor: &f32| !factor.is_nan()).unwrap_or(1.0);
            }
            b"TETI" => {
                let look = match field.number::<u16>() {
                    Some(0) => TintLook::Mask,
                    Some(1) => TintLook::Palette([0xff; 4], u16::MAX),
                    Some(2) => TintLook::Textures,
                    _ => return field.reject(),
                };
                self.tints.push(Tint { id: field.number().unwrap_or(0), strength: 0, look });
            }
            b"TEND" => {
                let Some(tint) = self.tints.last_mut() else { return };
                field.set(&mut tint.strength);
                if let TintLook::Palette(color, id) = &mut tint.look {
                    field.set_all(color);
                    field.set(id);
                }
            }
            _ => {}
        }
    }

    /// Sets the value for a number.
    fn set<T>(values: &mut Vec<(u32, T)>, key: u32, value: T) {
        match values.iter_mut().find(|(other, _)| *other == key) {
            Some((_, old)) => *old = value,
            None => values.push((key, value)),
        }
    }
}

impl PersonSounds {
    /// Takes what a field says if it is about sounds.
    fn read(this: &mut Option<Self>, field: &mut Field<'_>) {
        match (&field.tag.0, this) {
            (b"CS2K", Some(sounds)) => sounds.keyword = field.link(),
            (b"CS2D", Some(sounds)) => {
                sounds.loops.push(LoopingSound { sound: field.link(), keyword: sounds.keyword.take() });
            }
            (b"CS2E", Some(_)) => field.skip(),
            (b"CS2F", Some(sounds)) => field.set_bool(&mut sounds.stop_if_unconscious),
            _ => {}
        }
    }
}

impl Person {
    /// Before this version of the editor's format, `ACBS`, `DNAM` and `AIDT` had other orders, which the port does not
    /// read.
    const LEAST: u16 = 0x47;
}

/// Takes what a field says if it is about spells.
pub(crate) fn read_spells(spells: &mut Vec<Option<Link<Any>>>, field: &mut Field<'_>) {
    if field.tag.0 == *b"SPCT" {
        let count = field.number::<u32>().unwrap_or(0) as usize;
        // No file has more, and a broken one must not fill the memory.
        if count > usize::from(u16::MAX) {
            return field.reject();
        }
        if count > 0 {
            *spells = vec![None; count];
        }
        return;
    }
    let Some(spell) = field.link().filter(|spell| !spells.contains(&Some(*spell))) else { return };
    match spells.iter_mut().find(|place| place.is_none()) {
        Some(place) => *place = Some(spell),
        None => spells.push(Some(spell)),
    }
}

impl FormType for Person {
    const TAG: Tag = Tag(*b"NPC_");

    fn again(&self) -> Self {
        // The original forgets to clear the skin, and begins with other numbers than for a new person.
        let behavior = Behavior { confidence: 4, energy: 0, ..Behavior::default() };
        Self { far_skin: self.far_skin, behavior, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        let stats = &mut self.stats;
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"SHRT" => self.short_title = Some(field.translated()),
            b"ATTX" => self.activate_text = Some(field.translated()),
            b"RNAM" => self.race = field.link(),
            b"WNAM" => self.skin = field.link(),
            b"ANAM" => self.far_skin = field.link(),
            b"CNAM" => self.class = field.link(),
            b"VTCK" => self.voice = field.link(),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"ACBS" | b"DNAM" | b"AIDT" if field.version < Self::LEAST => {}
            b"ACBS" => {
                field.set(&mut stats.flags);
                field.set(&mut stats.experience);
                field.set(&mut stats.level);
                field.set(&mut stats.least_level);
                field.set(&mut stats.highest_level);
                field.set(&mut stats.disposition);
                field.set(&mut stats.from_templates);
                field.set(&mut stats.bleedout);
                // Not used.
                field.skip();
            }
            b"DNAM" => {
                field.set(&mut stats.health);
                field.set(&mut stats.action_points);
                field.set(&mut stats.far_distance);
                field.set(&mut stats.shown_weapons);
                // Not used.
                field.skip();
            }
            b"AIDT" => self.behavior = Behavior::read(field),
            b"SNAM" => {
                let (faction, rank) = (field.link(), field.number().unwrap_or(0));
                let Some(faction) = faction else { return };
                match self.factions.iter().position(|(other, _)| *other == faction) {
                    // The original takes this as "no longer a member".
                    Some(place) if rank == -1 => drop(self.factions.remove(place)),
                    Some(place) => self.factions[place].1 = rank,
                    None => self.factions.push((faction, rank)),
                }
            }
            b"TPLT" => self.templates.base = field.link(),
            b"TPTA" => self.templates.parts = Some([(); 13].map(|()| field.link())),
            b"LTPC" => self.templates.legendary_chance = field.link(),
            b"LTPT" => self.templates.legendary = field.link(),
            b"PKID" => self.packages.extend(field.link()),
            b"DPLT" | b"SPOR" | b"OCOR" | b"GWOR" | b"ECOR" | b"FCPL" | b"RCLR" => self.special_packages.read(field),
            b"SPCT" | b"SPLO" => read_spells(&mut self.spells, field),
            // How many there are, which the next fields show too.
            b"PRKZ" => field.skip(),
            b"PRKR" => self.perks.push((field.link(), field.number().unwrap_or(0))),
            b"PRPS" => self.properties = Properties::read(field),
            b"COCT" | b"CNTO" | b"COED" => self.contents.read(field),
            b"INAM" => self.death_items = field.link(),
            b"DOFT" => self.outfit = field.link(),
            b"SOFT" => self.sleep_outfit = field.link(),
            b"PFRN" => self.power_armor = field.link(),
            b"ZNAM" => self.combat_style = field.link(),
            b"GNAM" => self.gifts = field.link(),
            b"CRIF" => self.crime_faction = field.link(),
            b"FTYP" => self.location_type = field.link(),
            b"NTRM" => self.terminal = field.link(),
            b"APPR" => self.attach_points = field.links(),
            b"NAM8" => {
                // The original takes everything else as normal.
                self.loudness = u8::try_from(field.number().unwrap_or(1u32)).ok().filter(|loud| *loud < 5).unwrap_or(1);
            }
            b"CSCR" => {
                self.sounds_of = field.link();
                self.sounds = None;
                stats.flags &= !PersonStats::HAS_OWN_SOUNDS;
            }
            b"CS2H" => {
                // How many there are, which the next fields show too.
                field.skip();
                stats.flags |= PersonStats::HAS_OWN_SOUNDS;
                self.sounds_of = None;
                let sounds = self.sounds.get_or_insert_default();
                sounds.loops.clear();
                sounds.keyword = None;
            }
            b"CS2K" | b"CS2D" | b"CS2E" | b"CS2F" => PersonSounds::read(&mut self.sounds, field),
            // A number without a use, and a mark.
            b"NAM5" | b"DATA" => field.skip(),
            b"ATKD" | b"ATKE" | b"ATKW" | b"ATKS" | b"ATKT" | b"ATKR" => self.attacks.read(field),
            _ => self.looks.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        self.destructible.iter_mut().for_each(|it| it.link(forms));
        self.factions.retain(|&(faction, _)| forms.has(faction));
        self.perks.retain(|&(perk, _)| perk.is_some_and(|perk| forms.has(perk)));
        self.contents.link(forms);
        forms.link_labels(&mut self.attach_points, KeywordKind::AttachPoint);
        // The original has two lists: spells come first.
        forms.keep_types(&mut self.spells, &[Spell::TAG, LeveledSpell::TAG]);
        self.spells.sort_by_key(|spell| spell.is_some_and(|spell| forms.type_of(spell.id) == Some(LeveledSpell::TAG)));
        self.templates.link(forms);
        self.special_packages.link(forms);
        forms.only(&mut self.terminal, &[Terminal::TAG]);
    }
}
