//! Races: what people and creatures have in common.

pub mod attack;
pub mod extra;
pub mod face;
pub mod figure;
pub mod movement;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    actor_value::ActorValue,
    body::BodyParts,
    class::Properties,
    color::ColorForm,
    combat::EquipSlot,
    condition::Conditions,
    effect::{ArtObject, Debris},
    equipment::{Armor, Weapon},
    explosion::Explosion,
    impact::ImpactSet,
    keyword::{Keyword, Keywords},
    material::TextureSet,
    model::Model,
    movement::{MovementType, Speeds, read_speeds},
    person::{Attacks, Person, read_spells},
    physics::MaterialType,
    record::Field,
    sound::Sound,
    voice::VoiceType,
};

/// A race of people, or a kind of creature.
///
/// What is there twice is for men and women, in this order.
#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    /// The name.
    pub title: Option<String>,
    /// What it is.
    pub description: Option<String>,
    /// Spells and perks that all of them have.
    pub spells: Vec<Option<Link<Any>>>,
    /// What they look like without clothes.
    pub skin: Option<Link<Armor>>,
    /// The parts of the body that the skin covers, as bits.
    pub body_parts: u32,
    /// The labels.
    pub keywords: Keywords,
    /// Values of all of them. The original has some for races whose record has none, which no file leaves out.
    pub properties: Properties,
    /// How they attack.
    pub attacks: Attacks,
    /// Their numbers.
    pub numbers: RaceNumbers,
    /// The files with their skeletons.
    pub skeletons: [Option<String>; 2],
    /// The files with the skeletons that have bones for the face, for races that say so in `numbers`.
    pub face_skeletons: [Option<String>; 2],
    /// Models that have the textures of the body.
    pub bodies: [Model; 2],
    /// The files that say how they move.
    pub behaviors: [Model; 2],
    /// Limits for changes of the face.
    pub face_limits: [f32; 2],
    /// The voices of people who have no other. Nothing for those of the whole game.
    pub voices: [Option<Link<VoiceType>>; 2],
    /// What can be shot off, and how likely it is to be hit.
    pub body_part_data: Option<Link<BodyParts>>,
    /// Where things can be attached to them.
    pub attach_points: Vec<Option<Link<Keyword>>>,
    /// What impacts on them look like.
    pub blood: Option<Link<MaterialType>>,
    /// What a lost limb looks like.
    pub lost_limb: Option<Link<ArtObject>>,
    /// The textures of the end of a lost limb.
    pub meat_cap: Option<Link<TextureSet>>,
    /// The textures around the end of a lost limb.
    pub meat_collar: Option<Link<TextureSet>>,
    /// The sound when somebody opens a dead one.
    pub open_sound: Option<Link<Sound>>,
    /// The sound when somebody closes a dead one.
    pub close_sound: Option<Link<Sound>>,
    /// The names of the parts of the body. Those without a name are empty.
    pub part_names: [String; 32],
    /// The values that say how healthy the parts of the body are.
    pub part_values: [Option<Link<ActorValue>>; 32],
    /// Where they can hold things, each with the name of the bone.
    pub slots: Vec<(Option<Link<EquipSlot>>, String)>,
    /// The kinds of weapons that they can use, as bits.
    pub usable_weapons: u32,
    /// What they fight with if they have no weapon.
    pub unarmed: Option<Link<Weapon>>,
    /// The race whose changes of the face they use.
    pub face_race: Option<Link<Race>>,
    /// The race whose armor fits them.
    pub armor_race: Option<Link<Race>>,
    /// A quest with what they say.
    pub dialogue: Option<Link<Any>>,
    /// Other speeds for some ways to move.
    pub speeds: Vec<(Option<Link<MovementType>>, Speeds)>,
    /// The names of the changes of the face for sounds that they speak.
    pub phonemes: Vec<String>,
    /// Pairs of opposite changes of the face, by their numbers.
    pub sliders: Vec<(u32, [String; 2])>,
    /// How they walk, swim, fly and sneak.
    pub movements: [Option<Link<MovementType>>; 4],
    /// The pictures with the colors of hair: the usual one and another one.
    pub hair_colors: [Option<String>; 2],
    /// Their heads.
    pub heads: [Head; 2],
    /// How bones differ if somebody is thin, muscular or large.
    pub body_shapes: [BodyShapes; 2],
    /// The least and the longest time between things that idle ones say.
    pub chatter_times: [f32; 2],
    /// Their animations.
    pub animations: Animations,
    /// Where the reader is.
    state: State,
}

/// Numbers of a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceNumbers {
    /// How tall they are.
    pub heights: [f32; 2],
    /// How thin, muscular and large they are if nothing else is said.
    pub weights: [[f32; 3]; 2],
    /// Bits that say what they can do. What most of them mean is not known yet.
    pub flags: u32,
    /// How fast they become faster.
    pub acceleration: f32,
    /// How fast they become slower.
    pub deceleration: f32,
    /// How large they are, from 0 for small to 3 for very large.
    pub size: u32,
    /// The part of the body that is the head. As for the others, -1 if they have none.
    pub head: i32,
    /// The part of the body that is the hair.
    pub hair: i32,
    /// The part of the body that is the beard.
    pub beard: i32,
    /// The part of the health below which they are injured.
    pub injured_health: f32,
    /// The part of the body that is the shield.
    pub shield: i32,
    /// The part of the body that is the body.
    pub body: i32,
    /// How far from their target they can aim.
    pub aim_tolerance: f32,
    /// How narrow the circles are in which they fly.
    pub flight_radius: f32,
    /// How fast they turn faster.
    pub turn_acceleration: f32,
    /// How exactly they turn.
    pub turn_tolerance: f32,
    /// More bits that say what they can do.
    pub more_flags: u32,
    /// Where somebody who rides one is.
    pub mount_offset: [f32; 3],
    /// Where somebody who rode one gets off.
    pub dismount_offset: [f32; 3],
    /// Where the camera is while somebody rides one.
    pub mount_camera_offset: [f32; 3],
    /// The part of the body that is the Pip-Boy.
    pub pip_boy: i32,
    /// The experience for killing one.
    pub experience: i16,
    /// What happens when a limb is crippled.
    pub crippled: Burst,
    /// What happens when a limb is cut off.
    pub dismembered: Burst,
    /// What happens when a limb explodes.
    pub exploded: Burst,
    /// The explosion for a part of a limb.
    pub part_explosion: Option<Link<Explosion>>,
    /// How far they can lean forward or back, in degrees.
    pub highest_pitch: f32,
    /// How far they can lean to the side, in degrees.
    pub highest_roll: f32,
}

/// What happens to a limb.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Burst {
    /// An explosion.
    pub explosion: Option<Link<Explosion>>,
    /// The pieces that fly around.
    pub debris: Option<Link<Debris>>,
    /// The marks on what is near.
    pub impacts: Option<Link<ImpactSet>>,
    /// How large the pieces are.
    pub debris_scale: f32,
    /// How many pieces there are.
    pub debris_count: u8,
    /// How many marks there are.
    pub decal_count: u8,
}

/// What heads can look like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    /// Make-up, scars and the like that people can choose.
    pub tints: Vec<TintGroup>,
    /// The textures that the face can have.
    pub faces: Vec<Link<TextureSet>>,
    /// The textures of the face if nothing else is said.
    pub face: Option<Link<TextureSet>>,
    /// People whose looks can be chosen.
    pub presets: Vec<Link<Person>>,
    /// The colors that the hair can have.
    pub hair_colors: Vec<Link<ColorForm>>,
    /// The color of the hair if nothing else is said.
    pub hair_color: Option<Link<ColorForm>>,
    /// The parts of the head if nothing else is said.
    pub parts: Vec<Link<Any>>,
    /// Groups of changes of the face.
    pub shapes: Vec<ShapeGroup>,
    /// Parts of the face whose bones can be moved.
    pub regions: Vec<FaceRegion>,
    /// How much larger the neck of somebody large is.
    pub neck_scales: [f32; 3],
    /// Where the pictures are that say where the face has wrinkles.
    pub wrinkles: String,
}

/// Tints of which people choose some.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TintGroup {
    /// The name.
    pub title: String,
    /// The place in the menu.
    pub place: u32,
    /// The tints.
    pub choices: Vec<TintChoice>,
}

/// A tint that people can choose.
#[derive(Clone, Debug, PartialEq)]
pub struct TintChoice {
    /// What it is for, which also says what `look` is.
    pub slot: u16,
    /// The number that people with this tint have.
    pub id: u16,
    /// The name.
    pub title: String,
    /// What must be true so that somebody can choose it.
    pub conditions: Conditions,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u8,
    /// What it looks like.
    pub look: TintFiles,
}

/// What a tint looks like. The numbers that say how it is mixed with what is below are those of the original.
#[derive(Clone, Debug, PartialEq)]
pub enum TintFiles {
    /// A mask.
    Mask {
        /// The file.
        file: String,
        /// How it is mixed.
        mixing: u32,
    },
    /// A mask with a choice of colors.
    Palette {
        /// The file.
        file: String,
        /// The place of the color that is chosen first. -1 if none is.
        first: i32,
        /// The colors.
        colors: Vec<TintColor>,
    },
    /// Textures for the color, for bumps and for how it shines.
    Textures {
        /// The files.
        files: [String; 3],
        /// How it is mixed.
        mixing: u32,
        /// How strong it is if nothing else is said.
        strength: f32,
    },
}

/// A color of a tint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TintColor {
    /// The color.
    pub color: Option<Link<ColorForm>>,
    /// How strong it is.
    pub strength: f32,
    /// The number that people with this color have.
    pub id: u16,
    /// How it is mixed.
    pub mixing: u32,
}

/// Changes of the face of which people choose one, and others that they mix.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeGroup {
    /// The name.
    pub name: String,
    /// The changes of which people choose one.
    pub choices: Vec<ShapeChoice>,
    /// The numbers of the [pairs of changes](Race::sliders) that people mix.
    pub sliders: Vec<u32>,
    /// The number of the mask that says where it has an effect. 65535 if there is none.
    pub mask: u16,
}

/// A change of the face that people can choose.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeChoice {
    /// The number that people with it have.
    pub id: u32,
    /// The name.
    pub title: String,
    /// The name of the change in the model.
    pub shape: String,
    /// Textures that belong to it.
    pub textures: Option<Link<TextureSet>>,
    /// Whether the player can choose it. The original keeps the whole byte.
    pub is_playable: u8,
}

/// A part of the face whose bones can be moved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceRegion {
    /// The number that people with changes there have.
    pub id: u32,
    /// The name.
    pub title: String,
}

/// How bones differ with the build of the body, by their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyShapes {
    /// How large they are for somebody thin, muscular and large.
    pub scales: Vec<(String, [[f32; 3]; 3])>,
    /// Four numbers that limit how people change them.
    pub limits: Vec<(String, [f32; 4])>,
}

/// The animations of a race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animations {
    /// Another race whose animations they use too.
    pub shared_with: Option<Link<Race>>,
    /// Whether `sets` are for that race, not for this one.
    pub are_for_other: bool,
    /// Folders with animations.
    pub sets: Vec<AnimationSet>,
}

/// Folders with animations for something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationSet {
    /// The file that says how they are used.
    pub behavior: String,
    /// What they are for.
    pub role: u16,
    /// Whether they are for the eyes of the player.
    pub is_first_person: bool,
    /// The labels that whoever moves must have.
    pub keywords: Vec<Option<Link<Keyword>>>,
    /// The labels that what they use must have.
    pub target_keywords: Vec<Option<Link<Keyword>>>,
    /// The folders.
    pub folders: Vec<String>,
}

/// What the next fields are about.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    /// The place of men or women in everything that is there twice.
    sex: usize,
    /// Which part of the record it is.
    part: Part,
    /// How many of `part_names` were there.
    names: usize,
    /// The tint, and how many of its textures were there. Nothing outside of a group of tints.
    tint: Option<TintState>,
    /// The number of the pair of changes.
    slider: Option<u32>,
    /// The group of changes, for men or women.
    shapes: Option<(usize, usize)>,
    /// The place of the change in its group.
    shape: Option<usize>,
    /// The part of the face, for men or women.
    region: Option<(usize, usize)>,
    /// Whose bones they are, and whether it is about their limits.
    bones: Option<(usize, bool)>,
    /// The name of the bone.
    bone: String,
    /// The way to move whose speeds are in the next field.
    movement: Option<Option<Link<MovementType>>>,
    /// The animations.
    animations: AnimationSet,
}

/// A part of the record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Other,
    Head,
    Body,
}

/// Where the reader is in a group of tints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TintState {
    /// Before the first tint.
    Group,
    /// At the name of a tint.
    Title,
    /// In a tint that had so many textures.
    Tint(usize),
}

impl Default for Race {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            spells: Vec::new(),
            skin: None,
            body_parts: 0,
            keywords: Keywords::default(),
            properties: Properties::default(),
            attacks: Attacks::default(),
            numbers: RaceNumbers::default(),
            skeletons: Default::default(),
            face_skeletons: Default::default(),
            bodies: Default::default(),
            behaviors: Default::default(),
            face_limits: [0.0; 2],
            voices: [None; 2],
            body_part_data: None,
            attach_points: Vec::new(),
            blood: None,
            lost_limb: None,
            meat_cap: None,
            meat_collar: None,
            open_sound: None,
            close_sound: None,
            part_names: Default::default(),
            part_values: [None; 32],
            slots: Vec::new(),
            usable_weapons: u32::MAX,
            unarmed: None,
            face_race: None,
            armor_race: None,
            dialogue: None,
            speeds: Vec::new(),
            phonemes: Vec::new(),
            sliders: Vec::new(),
            movements: [None; 4],
            hair_colors: Default::default(),
            heads: Default::default(),
            body_shapes: Default::default(),
            chatter_times: [0.0; 2],
            animations: Animations::default(),
            state: State::default(),
        }
    }
}

impl Default for RaceNumbers {
    fn default() -> Self {
        Self {
            heights: [1.0; 2],
            weights: [[1.0 / 3.0; 3]; 2],
            flags: 0,
            acceleration: 1.0,
            deceleration: 1.0,
            size: 1,
            head: -1,
            hair: -1,
            beard: -1,
            injured_health: 0.0,
            shield: -1,
            body: -1,
            aim_tolerance: 0.0,
            flight_radius: 0.0,
            turn_acceleration: 0.25,
            // What the setting `fDefaultAngleTolerance` says if no file changes it.
            turn_tolerance: 5.0,
            more_flags: 0,
            mount_offset: [0.0; 3],
            dismount_offset: [0.0; 3],
            mount_camera_offset: [0.0, -300.0, 0.0],
            pip_boy: -1,
            experience: 0,
            crippled: Burst::default(),
            dismembered: Burst::default(),
            exploded: Burst::default(),
            part_explosion: None,
            highest_pitch: 90.0,
            highest_roll: 90.0,
        }
    }
}

impl RaceNumbers {
    /// The flag of races whose skeletons have other ones with bones for the face.
    pub const HAS_FACE_SKELETON: u32 = 1 << 1;

    fn read(&mut self, field: &mut Field<'_>) {
        let version = field.version;
        field.set_all(&mut self.heights);
        if version >= 109 {
            field.set_all(self.weights.as_flattened_mut());
        } else {
            field.bytes(8);
        }
        field.set(&mut self.flags);
        field.set(&mut self.acceleration);
        field.set(&mut self.deceleration);
        field.set(&mut self.size);
        field.set(&mut self.head);
        field.set(&mut self.hair);
        field.set(&mut self.injured_health);
        field.set(&mut self.shield);
        if version >= 124 {
            field.set(&mut self.beard);
        }
        if version < 89 {
            field.bytes(12);
        }
        field.set(&mut self.body);
        field.set(&mut self.aim_tolerance);
        field.set(&mut self.flight_radius);
        field.set(&mut self.turn_acceleration);
        field.set(&mut self.turn_tolerance);
        field.set(&mut self.more_flags);
        field.set_all(&mut self.mount_offset);
        field.set_all(&mut self.dismount_offset);
        field.set_all(&mut self.mount_camera_offset);
        field.set(&mut self.pip_boy);
        field.set(&mut self.experience);
        if version >= 83 {
            self.dismembered.read_numbers(field);
            self.exploded.read_numbers(field);
            self.dismembered.read_links(field);
            self.exploded.read_links(field);
        }
        if version >= 96 {
            self.crippled.read_numbers(field);
            self.crippled.read_links(field);
        }
        if version >= 118 {
            self.part_explosion = field.link();
        }
        if version >= 98 {
            field.set(&mut self.highest_pitch);
        }
        if version >= 101 {
            field.set(&mut self.highest_roll);
        }
    }
}

impl Burst {
    fn read_numbers(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.debris_scale);
        field.set(&mut self.debris_count);
        field.set(&mut self.decal_count);
    }

    fn read_links(&mut self, field: &mut Field<'_>) {
        self.explosion = field.link();
        self.debris = field.link();
        self.impacts = field.link();
    }
}

impl TintFiles {
    /// What a tint in this slot looks like.
    fn for_slot(slot: u16) -> Self {
        match slot {
            ..7 => Self::Mask { file: String::new(), mixing: 0 },
            7..21 => Self::Palette { file: String::new(), first: -1, colors: Vec::new() },
            21.. => Self::Textures { files: Default::default(), mixing: 0, strength: 0.0 },
        }
    }

    /// Takes what a field says. `count` is how many textures were there before.
    fn read(&mut self, count: &mut usize, field: &mut Field<'_>) {
        /// The original takes other numbers as 0.
        const HIGHEST_MIXING: u32 = 4;
        let known = |mixing: u32| if mixing <= HIGHEST_MIXING { mixing } else { 0 };

        match (&field.tag.0, self) {
            (b"TTET", Self::Mask { file, .. } | Self::Palette { file, .. }) if *count == 0 => {
                *file = field.text();
                *count += 1;
            }
            (b"TTET", Self::Textures { files, .. }) if *count < files.len() => {
                files[*count] = field.text();
                *count += 1;
            }
            (b"TTEB", Self::Mask { mixing, .. }) => *mixing = known(field.number().unwrap_or(0)),
            (b"TTEB", Self::Textures { mixing, .. }) => *mixing = field.number().unwrap_or(0),
            (b"TTED", Self::Palette { first, .. }) => field.set(first),
            (b"TTED", Self::Textures { strength, .. }) => field.set(strength),
            (b"TTEC", Self::Palette { colors, .. }) => {
                let has_mixing = field.version >= 0x6e;
                while field.left() >= if has_mixing { 14 } else { 10 } {
                    let mut color = TintColor { color: field.link(), ..TintColor::default() };
                    field.set(&mut color.strength);
                    field.set(&mut color.id);
                    if has_mixing {
                        color.mixing = known(field.number().unwrap_or(0));
                    }
                    colors.push(color);
                }
            }
            // The original would never end.
            _ => {}
        }
    }
}

impl Head {
    /// Takes what a field says about tints. Gives where the reader is then.
    fn read_tint(&mut self, state: Option<TintState>, field: &mut Field<'_>) -> Option<TintState> {
        let Some(place) = state else {
            if field.tag.0 == *b"TTGP" {
                self.tints.push(TintGroup { title: field.translated(), ..TintGroup::default() });
                return Some(TintState::Group);
            }
            return None;
        };
        let group = self.tints.last_mut()?;
        match (&field.tag.0, place) {
            (b"TTGE", _) => {
                field.set(&mut group.place);
                return None;
            }
            (b"TETI", _) => {
                let (slot, id) = (field.number().unwrap_or(0), field.number().unwrap_or(0));
                group.choices.push(TintChoice {
                    slot,
                    id,
                    title: String::new(),
                    conditions: Conditions::default(),
                    flags: 0,
                    look: TintFiles::for_slot(slot),
                });
                return Some(TintState::Title);
            }
            _ => {}
        }
        let choice = group.choices.last_mut()?;
        match (&field.tag.0, place) {
            (b"TTGP", TintState::Title) => {
                choice.title = field.translated();
                return Some(TintState::Tint(0));
            }
            (b"TTEF", TintState::Tint(0)) => {
                choice.flags = field.number::<u16>().unwrap_or(0) as u8;
            }
            (b"CTDA" | b"CIS1" | b"CIS2", TintState::Tint(0)) => choice.conditions.read(field),
            (_, TintState::Tint(mut count)) => {
                choice.look.read(&mut count, field);
                return Some(TintState::Tint(count));
            }
            _ => {}
        }
        Some(place)
    }

    /// Takes what a field says about changes of the face, which belong to the group and the choice at these places.
    fn read_shape(&mut self, group: usize, choice: &mut Option<usize>, field: &mut Field<'_>) {
        let Some(group) = self.shapes.get_mut(group) else { return };
        match &field.tag.0 {
            // How many choices there are, which the next fields show too.
            b"MPPC" => return field.skip(),
            b"MPPK" => return field.set(&mut group.mask),
            b"MPGS" => {
                group.sliders.extend(std::iter::from_fn(|| field.number::<u32>()));
                return;
            }
            b"MPPI" => {
                *choice = Some(group.choices.len());
                group.choices.push(ShapeChoice {
                    id: field.number().unwrap_or(0),
                    title: String::new(),
                    shape: String::new(),
                    textures: None,
                    is_playable: 1,
                });
                return;
            }
            _ => {}
        }
        let Some(choice) = choice.and_then(|choice| group.choices.get_mut(choice)) else { return };
        match &field.tag.0 {
            b"MPPN" => choice.title = field.translated(),
            b"MPPM" => choice.shape = field.text(),
            b"MPPT" => choice.textures = field.link(),
            b"MPPF" => field.set(&mut choice.is_playable),
            _ => {}
        }
    }
}

/// What is left of a list when forms that do not exist are taken out of it.
///
/// As in the original, the last one takes the place of each that goes. This can be seen where the first of two counts.
fn existing<T>(list: &[T], exists: impl Fn(&T) -> bool) -> Vec<&T> {
    let mut left: Vec<_> = list.iter().collect();
    let mut place = 0;
    while let Some(item) = left.get(place) {
        if exists(item) {
            place += 1;
        } else {
            left.swap_remove(place);
        }
    }
    left
}

/// Adds something that is there and not in the list yet.
fn add_new<T: PartialEq>(list: &mut Vec<T>, item: Option<T>) {
    list.extend(item.filter(|item| !list.contains(item)));
}

/// Sets the value for a name whose case does not matter.
fn set<T>(values: &mut Vec<(String, T)>, name: &str, value: T) {
    match values.iter_mut().find(|(other, _)| other.eq_ignore_ascii_case(name)) {
        Some((_, old)) => *old = value,
        None => values.push((name.to_owned(), value)),
    }
}

impl Race {
    /// The first version whose field `RBPC` has forms. Before, it had numbers of actor values, which the port does not
    /// read.
    const LEAST: u16 = 0x4e;

    /// The file with the skeleton that has bones for the face.
    fn face_skeleton(skeleton: &str, sex: usize) -> Option<String> {
        let end = skeleton.len().checked_sub(4).filter(|end| *end > 0)?;
        let name = skeleton.get(..end)?;
        Some(format!("{name}{}_faceBones.nif", ["", "_female"][sex]))
    }

    /// Takes what a field says about the parts of the body and what they can hold.
    fn read_body(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"GNAM" => self.body_part_data = field.link(),
            b"NAM4" => self.blood = field.link(),
            b"NAM7" => self.lost_limb = field.link(),
            b"CNAM" => self.meat_cap = field.link(),
            b"NAM2" => self.meat_collar = field.link(),
            b"NAME" => {
                let Some(place) = self.part_names.get_mut(self.state.names) else { return field.reject() };
                *place = field.text();
                self.state.names += 1;
            }
            b"RBPC" if field.version >= Self::LEAST => self.part_values = [(); 32].map(|()| field.link()),
            b"VNAM" => field.set(&mut self.usable_weapons),
            b"QNAM" => {
                let slot = field.link();
                if self.slots.iter().all(|(other, _)| *other != slot) {
                    self.slots.push((slot, String::new()));
                }
            }
            b"ZNAM" => {
                let Some((_, bone)) = self.slots.last_mut() else { return };
                *bone = field.text();
            }
            b"UNWP" => self.unarmed = field.link(),
            _ => {}
        }
    }

    /// Takes what a field says about heads.
    fn read_head(&mut self, field: &mut Field<'_>) {
        let sex = self.state.sex;
        match &field.tag.0 {
            b"HCLF" => self.heads.iter_mut().for_each(|head| head.hair_color = field.link()),
            b"HEAD" if self.state.part == Part::Head => add_new(&mut self.heads[sex].parts, field.link()),
            b"INAM" | b"JNAM" => self.heads.iter_mut().for_each(|head| add_new(&mut head.parts, field.link())),
            b"RPRM" => self.heads[0].presets.extend(field.link()),
            b"RPRF" => self.heads[1].presets.extend(field.link()),
            b"AHCM" => self.heads[0].hair_colors.extend(field.link()),
            b"AHCF" => self.heads[1].hair_colors.extend(field.link()),
            b"FTSM" => add_new(&mut self.heads[0].faces, field.link()),
            b"FTSF" => add_new(&mut self.heads[1].faces, field.link()),
            b"DFTM" => self.heads[0].face = field.link(),
            b"DFTF" => self.heads[1].face = field.link(),
            b"XNAM" => {
                // Not used.
                field.number::<u32>();
                let (face, sex) = (field.link(), field.number::<u32>().unwrap_or(0) as usize);
                let Some(head) = self.heads.get_mut(sex) else { return field.reject() };
                add_new(&mut head.faces, face);
            }
            b"NNAM" => field.set_all(&mut self.heads[sex].neck_scales),
            b"WMAP" => self.heads[sex].wrinkles = field.text(),
            b"MPGN" => {
                let (name, shapes) = (field.text(), &mut self.heads[sex].shapes);
                let place = shapes.iter().position(|group| group.name.eq_ignore_ascii_case(&name));
                self.state.shapes = Some((sex, place.unwrap_or(shapes.len())));
                if place.is_none() {
                    shapes.push(ShapeGroup { name, choices: Vec::new(), sliders: Vec::new(), mask: u16::MAX });
                }
            }
            b"MPPC" | b"MPPI" | b"MPPN" | b"MPPM" | b"MPPT" | b"MPPF" | b"MPPK" | b"MPGS" => {
                let Some((sex, group)) = self.state.shapes else { return };
                self.heads[sex].read_shape(group, &mut self.state.shape, field);
            }
            b"MSID" => {
                let id = field.number().unwrap_or(0);
                self.sliders.retain(|(other, _)| *other != id);
                self.sliders.push((id, Default::default()));
                self.state.slider = Some(id);
            }
            b"MSM0" | b"MSM1" => {
                let Some((_, shapes)) = self.sliders.last_mut().filter(|_| self.state.slider.is_some()) else { return };
                shapes[usize::from(field.tag.0 == *b"MSM1")] = field.text();
            }
            b"FMRI" => {
                let id = field.number().unwrap_or(0);
                let find = |sex: usize| Some((sex, self.heads[sex].regions.iter().position(|other| other.id == id)?));
                let place = find(0).or_else(|| find(1)).unwrap_or((sex, self.heads[sex].regions.len()));
                let regions = &mut self.heads[place.0].regions;
                if place.1 == regions.len() {
                    regions.push(FaceRegion { id, title: String::new() });
                }
                self.state.region = Some(place);
            }
            b"FMRN" => {
                let Some((sex, place)) = self.state.region else { return };
                self.heads[sex].regions[place].title = field.translated();
            }
            _ => {}
        }
    }

    /// Takes what a field says about how bones differ with the build of the body.
    fn read_body_shape(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"BSMP" | b"BMMP" => {
                let is_limit = field.tag.0 == *b"BMMP";
                let sex = field.number::<u32>().unwrap_or(0) as usize;
                if sex >= self.body_shapes.len() {
                    return field.reject();
                }
                self.state.bones = Some((sex, is_limit));
            }
            b"BSMB" => self.state.bone = field.text(),
            b"BSMS" => {
                let Some((sex, is_limit)) = self.state.bones else { return };
                let (shapes, bone) = (&mut self.body_shapes[sex], &self.state.bone);
                if is_limit {
                    let mut limits = [0.0; 4];
                    field.set_all(&mut limits);
                    set(&mut shapes.limits, bone, limits);
                } else {
                    let mut scales = [[0.0; 3]; 3];
                    field.set_all(scales.as_flattened_mut());
                    set(&mut shapes.scales, bone, scales);
                }
            }
            _ => {}
        }
    }

    /// Takes what a field says about animations.
    fn read_animations(&mut self, field: &mut Field<'_>) {
        let next = &mut self.state.animations;
        match &field.tag.0 {
            b"SRAC" | b"SADD" => {
                self.animations =
                    Animations { shared_with: field.link(), are_for_other: field.tag.0 == *b"SADD", sets: Vec::new() };
            }
            b"SAKD" => next.keywords.push(field.link()),
            b"STKD" => next.target_keywords.push(field.link()),
            b"SGNM" => next.behavior = field.text(),
            b"SAPT" => next.folders.push(field.text()),
            b"SRAF" => {
                let (role, flags) = (field.number().unwrap_or(0), field.number::<u16>().unwrap_or(0));
                let set = std::mem::take(next);
                self.animations.sets.push(AnimationSet { role, is_first_person: flags & 1 != 0, ..set });
            }
            _ => {}
        }
    }
}

impl FormType for Race {
    const TAG: Tag = Tag(*b"RACE");

    fn again(&self) -> Self {
        // The original forgets to clear these.
        let bodies = self.bodies.each_ref().map(|body| Model { path: body.path.clone(), ..Model::default() });
        let hair_colors = self.hair_colors.clone();
        Self { sliders: self.sliders.clone(), bodies, hair_colors, ..Self::default() }
    }

    fn finish(&mut self, _: u32) {
        self.state = State::default();
    }

    fn read(&mut self, field: &mut Field<'_>) {
        let sex = self.state.sex;
        if self.state.tint.is_some() || field.tag.0 == *b"TTGP" {
            self.state.tint = self.heads[sex].read_tint(self.state.tint, field);
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"SPCT" | b"SPLO" => read_spells(&mut self.spells, field),
            b"WNAM" => self.skin = field.link(),
            b"BOD2" => field.set(&mut self.body_parts),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PRPS" => self.properties = Properties::read(field),
            b"ATKD" | b"ATKE" | b"ATKW" | b"ATKS" | b"ATKR" | b"ATKT" => self.attacks.read(field),
            b"DATA" => self.numbers.read(field),
            // Marks, which are empty.
            b"MNAM" | b"FNAM" => {
                self.state.sex = usize::from(field.tag.0 == *b"FNAM");
                field.skip();
            }
            b"NAM0" | b"NAM1" | b"NAM3" | b"NAM6" => {
                self.state.part = match &field.tag.0 {
                    b"NAM0" => Part::Head,
                    b"NAM1" => Part::Body,
                    _ => Part::Other,
                };
                field.skip();
            }
            b"ANAM" => {
                let skeleton = field.text();
                if self.numbers.flags & RaceNumbers::HAS_FACE_SKELETON != 0
                    && let Some(file) = Self::face_skeleton(&skeleton, sex)
                {
                    self.face_skeletons[sex] = Some(file);
                }
                self.skeletons[sex] = Some(skeleton);
            }
            b"VTCK" => match field.left() {
                // The original then takes the voices of the whole game.
                4 => {
                    field.skip();
                    self.voices = [None; 2];
                }
                8 => self.voices = [(); 2].map(|()| field.link()),
                _ => {}
            },
            b"PNAM" => field.set(&mut self.face_limits[0]),
            b"UNAM" => field.set(&mut self.face_limits[1]),
            b"ONAM" => self.open_sound = field.link(),
            b"LNAM" => self.close_sound = field.link(),
            b"NAM8" => self.face_race = field.link(),
            b"RNAM" => self.armor_race = field.link(),
            b"QSTI" => self.dialogue = field.link(),
            b"MTYP" => self.state.movement = Some(field.link()),
            b"SPED" => {
                let Some(movement) = self.state.movement.take() else { return };
                self.speeds.push((movement, read_speeds(field)));
            }
            b"WKMV" => self.movements[0] = field.link(),
            b"SWMV" => self.movements[1] = field.link(),
            b"FLMV" => self.movements[2] = field.link(),
            b"SNMV" => self.movements[3] = field.link(),
            b"PHTN" => self.phonemes.push(field.text()),
            b"PTOP" | b"NTOP" => {
                let place = usize::from(field.tag.0 == *b"NTOP");
                self.chatter_times[place] = field.number().unwrap_or(0.0);
                // The original forgets both if both are 0, and takes what is not a number the same way.
                if self.chatter_times.iter().all(|time| *time == 0.0 || time.is_nan()) {
                    self.chatter_times = [0.0; 2];
                }
            }
            b"APPR" => self.attach_points = field.links(),
            b"HNAM" => self.hair_colors[0] = Some(field.text()),
            b"HLTX" => self.hair_colors[1] = Some(field.text()),
            b"GNAM" | b"NAM4" | b"NAM7" | b"CNAM" | b"NAM2" | b"NAME" | b"RBPC" | b"VNAM" | b"QNAM" | b"ZNAM"
            | b"UNWP" => {
                self.read_body(field);
            }
            b"HEAD" | b"INAM" | b"JNAM" | b"HCLF" | b"XNAM" | b"NNAM" | b"WMAP" | b"RPRM" | b"RPRF" | b"AHCM"
            | b"AHCF" | b"FTSM" | b"FTSF" | b"DFTM" | b"DFTF" | b"MPGN" | b"MPPC" | b"MPPI" | b"MPPN" | b"MPPM"
            | b"MPPT" | b"MPPF" | b"MPPK" | b"MPGS" | b"MSID" | b"MSM0" | b"MSM1" | b"FMRI" | b"FMRN" => {
                self.read_head(field);
            }
            b"BSMP" | b"BMMP" | b"BSMB" | b"BSMS" => self.read_body_shape(field),
            b"SRAC" | b"SADD" | b"SAKD" | b"STKD" | b"SGNM" | b"SAPT" | b"SRAF" => self.read_animations(field),
            // The original ignores all of these.
            b"INDX" | b"TINL" | b"MTNM" | b"MLSI" | b"PHWT" | b"PHKV" | b"RNMV" | b"SPMV" => field.skip(),
            _ => {
                let models = if self.state.part == Part::Body { &mut self.bodies } else { &mut self.behaviors };
                models[sex].read(field);
            }
        }
    }
}
