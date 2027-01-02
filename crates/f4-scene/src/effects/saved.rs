//! What a save has of effects: [`Part::TemporaryEffects`](f4_save::Part::TemporaryEffects).
//!
//! Most of what is seen for a short time comes back only as a clock: see [`SavedEffect::Burst`].

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Text, Writer};

/// Something that a save stores in one way.
trait Stored: Sized {
    fn read(reader: &mut Reader<'_>) -> Result<Self>;
    fn write(&self, writer: &mut Writer<'_>);
}

/// Declares structs that are stored as their fields in order.
macro_rules! stored {
    ($($(#[$about:meta])* pub struct $name:ident { $($(#[$field_about:meta])* pub $field:ident: $type:ty,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$field_about])* pub $field: $type,)* }

        impl Stored for $name {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                Ok(Self { $($field: Stored::read(reader)?,)* })
            }

            fn write(&self, writer: &mut Writer<'_>) {
                $(self.$field.write(writer);)*
            }
        }
    )*};
}

stored! {
    /// All effects that a save has.
    pub struct SavedEffects {
        /// Decals on walls and things that stay.
        pub decals: Vec<Decal>,
        /// Nodes that hold the decals on a body.
        pub decal_nodes: Vec<DecalNode>,
        /// The [number](Life::number) that the next effect gets.
        pub next_number: u32,
        /// Effects that are somewhere in the world.
        pub world: Vec<SavedEffect>,
        /// Effects that stick to somebody.
        pub sticking: Vec<SavedEffect>,
        /// Effects on models that menus show.
        pub in_menus: Vec<SavedEffect>,
    }

    /// What all effects have. Times are in seconds.
    pub struct Life {
        /// How long it stays. Those that [stick](Sticking) to somebody last as long as their reason if it is negative.
        pub lifetime: f32,
        /// How long it has been there.
        pub age: f32,
        /// Whether it was begun. Only [`Ground`] uses it.
        pub is_begun: bool,
        /// Its number, by which others find it.
        pub number: u32,
    }

    /// A file by the numbers that archives have for it.
    pub struct File {
        /// That of its folder.
        pub folder: u32,
        /// That of its name.
        pub name: u32,
        /// Its extension.
        pub extension: [u8; 4],
    }

    /// A texture.
    pub struct Texture {
        /// Its file.
        pub file: File,
        /// How many of its largest sizes were left out.
        pub load_level: u32,
        /// Whether its colors are in sRGB.
        pub is_srgb: bool,
        /// Whether it has six sides.
        pub is_cube: bool,
    }

    /// A node or shape of something in the world.
    pub struct Part {
        /// What it belongs to.
        pub reference: FormId,
        /// The name of the child of the root that it is in. Empty for the root itself.
        pub child: Text,
        /// How many nodes and shapes that child has. With another number, nothing is found.
        pub count: i32,
        /// Its place among them, or -1 for the root.
        pub index: i32,
    }

    /// A decal on a wall or a thing.
    pub struct Decal {
        /// Its clock.
        pub life: Life,
        /// The cell that it is in.
        pub cell: FormId,
        /// Whether it stays for good.
        pub is_lasting: bool,
        /// Its textures, by their use.
        pub textures: [Option<Texture>; 10],
        /// Where and how it is. Without a cell there is nothing.
        pub look: Option<DecalLook>,
    }

    /// Where a decal is, and how it looks.
    pub struct DecalLook {
        /// How it is turned: w, x, y and z.
        pub rotation: [f32; 4],
        /// Its middle.
        pub place: [f32; 3],
        /// The part of a thing that it goes along with.
        pub on: Option<Part>,
        /// Its width, height and depth.
        pub size: [f32; 3],
        /// Which quarter of its picture it shows, as a number of the original.
        pub quarter: u8,
        /// The number that marks the pixels of what it is on.
        pub stencil: u16,
        /// How much one sees of it.
        pub alpha: f32,
        /// Whether it makes what is below it darker.
        pub multiplies: bool,
        /// Whether it takes the normals of what is below it into account.
        pub uses_normals: bool,
        /// Whether it is the first that is drawn with its look.
        pub is_first: bool,
        /// Whether it reached into the camera.
        pub touches_camera: bool,
        /// Whether its depth throws shadows.
        pub has_depth_shadows: bool,
        /// How deep its picture looks.
        pub depth_scale: f32,
        /// How many steps are taken at most to find that depth.
        pub depth_steps: u8,
    }

    /// The nodes for decals on a body.
    pub struct DecalNode {
        /// Whether they go along with its bones.
        pub is_skinned: bool,
        /// The node that they hang on.
        pub on: Option<Part>,
        /// How many of them there are.
        pub count: u32,
    }

    /// A decal that was cut out of a body.
    pub struct SkinDecal {
        /// Its clock.
        pub life: Life,
        /// The cell that it is in.
        pub cell: FormId,
        /// Where it hit.
        pub place: [f32; 3],
        /// The direction in which it hit.
        pub direction: [f32; 3],
        /// Its size.
        pub size: f32,
        /// How its box is turned: w, x, y and z.
        pub projection: [f32; 4],
        /// The parts of the body that it is on. The bits are not known yet.
        pub body_parts: i32,
        /// How it is turned.
        pub turn: f32,
        /// Which quarter of its picture it shows, as a number of the original, or 255 for all.
        pub quarter: u8,
        /// Its texture.
        pub texture: Option<Texture>,
        /// The shape that it was cut out of.
        pub shape: Option<Part>,
        /// The node that it hangs on.
        pub node: Option<Part>,
    }

    /// A mesh that [bends with the land](super::ground).
    pub struct Ground {
        /// Its clock.
        pub life: Life,
        /// How it is turned: w, x, y and z.
        pub rotation: [f32; 4],
        /// Where it is.
        pub place: [f32; 3],
        /// Its mesh.
        pub mesh: File,
        /// The name of its node that takes somebody along, or empty.
        pub carrying_node: Text,
        /// Whom it takes along.
        pub target: FormId,
        /// The cell that it is in.
        pub cell: FormId,
        /// What its collision does not touch, as a number of the original.
        pub collision_group: u32,
    }

    /// Rain or snow that a script or a command [lets fall](super::falling).
    pub struct Falling {
        /// Its clock, which it does not use.
        pub life: Life,
        /// What falls.
        pub precipitation: FormId,
        /// How long it takes to appear or to go, in seconds.
        pub fade_time: f32,
        /// How long it has been doing so, in seconds.
        pub faded: f32,
        /// Whether it appears.
        pub appears: bool,
    }

    /// What all effects have that stick to somebody.
    pub struct Sticking {
        /// Its clock.
        pub life: Life,
        /// Whether what caused it is over.
        pub is_over: bool,
        /// Whom it is on.
        pub target: FormId,
        /// What leads it.
        pub lead: SavedLead,
    }

    /// What leads an effect on its own.
    pub struct OwnLead {
        /// Whom it is on.
        pub target: FormId,
        /// The glow.
        pub shader: FormId,
        /// The model.
        pub art: FormId,
        /// Whom it faces.
        pub facing: FormId,
    }

    /// A model on somebody.
    pub struct Model {
        /// What it shares with others.
        pub sticking: Sticking,
        /// What is shown.
        pub art: FormId,
        /// What its animations do.
        pub animation: Animation,
        /// How far it is: see [`Flags`](super::model::Flags).
        pub flags: u32,
    }

    /// A glow on somebody.
    pub struct Glow {
        /// What it shares with others.
        pub sticking: Sticking,
        /// How far it is in its course, in seconds.
        pub progress: f32,
        /// A factor for how strong it is. It is always 1.
        pub strength: f32,
        /// A factor for its size. It is always 1.
        pub scale: f32,
        /// How long it has been seen, in seconds.
        pub seen_for: f32,
        /// How far it is: see [`Flags`](super::cover::Flags).
        pub flags: u32,
        /// What somebody wears, if only that glows. It is always nothing.
        pub worn: FormId,
        /// Its record.
        pub shader: FormId,
        /// How many others cover it.
        pub covered_by: u32,
    }

    /// What one sees where somebody will be summoned.
    pub struct Summoning {
        /// What it shares with others.
        pub sticking: Sticking,
        /// What is shown.
        pub art: FormId,
        /// Whether its animation is over.
        pub is_complete: bool,
        /// Where it is.
        pub place: [f32; 3],
        /// What its animations do.
        pub animation: Animation,
    }

    /// What animations of a model do, in a layout of their own.
    pub struct Animation {
        /// The version of its layout.
        pub layout: u8,
        /// What is in it.
        pub contents: Block,
    }
}

/// Bytes with their number in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block(pub Vec<u8>);

/// What leads an effect, as far as a save has it.
#[derive(Clone, Debug, PartialEq)]
pub enum SavedLead {
    /// Something that is saved in another place, or nothing.
    Elsewhere,
    /// The effect itself.
    Own(OwnLead),
    /// The effect itself, which is in front of the camera.
    Camera {
        /// Whether it turns with the camera.
        turns: bool,
        /// What it has in common with others.
        own: OwnLead,
    },
}

/// An effect of one of the kinds that the original knows. Their numbers are those in files.
#[derive(Clone, Debug, PartialEq)]
pub enum SavedEffect {
    /// A mesh that bends with the land.
    Ground(Ground),
    /// Blood on a weapon. Only its clock is saved, so nothing is seen of it after loading.
    WeaponBlood(Life),
    /// A decal on a wall. The original has them in [`SavedEffects::decals`] instead.
    Decal(Decal),
    /// A decal on a body.
    SkinDecal(SkinDecal),
    /// Sparks, smoke and the like. Only the clock is saved, so nothing is seen of them after loading.
    Burst(Life),
    /// Something that fell off. Only its clock is saved, so nothing is seen of it after loading.
    Debris(Life),
    /// Rain or snow.
    Falling(Falling),
    /// Something else that has only a clock.
    Other(Life),
    /// Something without a look that sticks to somebody.
    Sticking(Sticking),
    /// A model on somebody.
    Model(Model),
    /// A glow on somebody.
    Glow(Glow),
    /// What one sees where somebody will be summoned.
    Summoning(Summoning),
}

impl SavedEffects {
    /// Reads all effects of a save.
    ///
    /// # Errors
    ///
    /// If something is missing or left, or an effect is of a kind that the game does not know.
    pub fn read(mut reader: Reader<'_>) -> Result<Self> {
        let effects = Stored::read(&mut reader)?;
        reader.finish()?;
        Ok(effects)
    }

    /// Writes them as the game does.
    pub fn write(&self, writer: &mut Writer<'_>) {
        Stored::write(self, writer);
    }
}

impl SavedEffect {
    /// Its clock.
    pub fn life(&self) -> &Life {
        match self {
            Self::WeaponBlood(life) | Self::Burst(life) | Self::Debris(life) | Self::Other(life) => life,
            Self::Ground(effect) => &effect.life,
            Self::Decal(effect) => &effect.life,
            Self::SkinDecal(effect) => &effect.life,
            Self::Falling(effect) => &effect.life,
            Self::Sticking(effect) => &effect.life,
            Self::Model(effect) => &effect.sticking.life,
            Self::Glow(effect) => &effect.sticking.life,
            Self::Summoning(effect) => &effect.sticking.life,
        }
    }
}

/// An error about the contents, which are not what the game writes.
fn invalid(reader: &Reader<'_>, problem: String) -> Error {
    // A part is read from its end as well as from its start, and a reader knows only how much is left.
    Error::Invalid { position: reader.left(), problem: format!("{problem}, counted from the end") }
}

impl Stored for SavedEffect {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(match reader.read::<u32>()? {
            0 => Self::Ground(Stored::read(reader)?),
            1 => Self::WeaponBlood(Stored::read(reader)?),
            2 => Self::Decal(Stored::read(reader)?),
            3 => Self::SkinDecal(Stored::read(reader)?),
            4 => Self::Burst(Stored::read(reader)?),
            5 => Self::Debris(Stored::read(reader)?),
            6 => Self::Falling(Stored::read(reader)?),
            7 => Self::Other(Stored::read(reader)?),
            8 => Self::Sticking(Stored::read(reader)?),
            9 => Self::Model(Stored::read(reader)?),
            10 => Self::Glow(Stored::read(reader)?),
            11 => Self::Summoning(Stored::read(reader)?),
            kind => return Err(invalid(reader, format!("an effect of the unknown kind {kind}"))),
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let (kind, effect): (u32, &dyn Write) = match self {
            Self::Ground(effect) => (0, effect),
            Self::WeaponBlood(life) => (1, life),
            Self::Decal(effect) => (2, effect),
            Self::SkinDecal(effect) => (3, effect),
            Self::Burst(life) => (4, life),
            Self::Debris(life) => (5, life),
            Self::Falling(effect) => (6, effect),
            Self::Other(life) => (7, life),
            Self::Sticking(effect) => (8, effect),
            Self::Model(effect) => (9, effect),
            Self::Glow(effect) => (10, effect),
            Self::Summoning(effect) => (11, effect),
        };
        kind.write(writer);
        effect.write_to(writer);
    }
}

/// [`Stored`] without what keeps it from being behind a `&dyn`.
trait Write {
    fn write_to(&self, writer: &mut Writer<'_>);
}

impl<T: Stored> Write for T {
    fn write_to(&self, writer: &mut Writer<'_>) {
        self.write(writer);
    }
}

impl Stored for SavedLead {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u8>()? {
            0 => Ok(Self::Elsewhere),
            1 => Stored::read(reader).map(Self::Own),
            2 => Ok(Self::Camera { turns: Stored::read(reader)?, own: Stored::read(reader)? }),
            kind => Err(invalid(reader, format!("something of the unknown kind {kind} that leads an effect"))),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Elsewhere => 0u8.write(writer),
            Self::Own(own) => {
                1u8.write(writer);
                own.write(writer);
            }
            Self::Camera { turns, own } => {
                2u8.write(writer);
                turns.write(writer);
                own.write(writer);
            }
        }
    }
}

/// Numbers, as they are in memory.
macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Stored for $type {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                reader.read()
            }

            fn write(&self, writer: &mut Writer<'_>) {
                writer.bytes(self.to_le_bytes());
            }
        }
    )*};
}
numbers!(u8 u16 u32 i32 f32);

impl Stored for bool {
    /// As in the original, everything but 0 is true.
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(reader.read::<u8>()? != 0)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        u8::from(*self).write(writer);
    }
}

impl Stored for FormId {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        reader.form()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.form(*self);
    }
}

impl Stored for Text {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        reader.text().map(|text| Self(text.into()))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.text(&self.0);
    }
}

impl Stored for Block {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let length = reader.count()?;
        // Not larger than a `usize` on any machine that this runs on, and `bytes` checks it.
        reader.bytes(length as usize).map(|bytes| Self(bytes.to_vec()))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.count(self.0.len() as u32);
        writer.bytes(&self.0);
    }
}

impl<T: Stored, const COUNT: usize> Stored for [T; COUNT] {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let values: Vec<T> = (0..COUNT).map(|_| Stored::read(reader)).collect::<Result<_>>()?;
        values.try_into().map_err(|_| invalid(reader, format!("no {COUNT} values")))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.iter().for_each(|value| value.write(writer));
    }
}

/// Something that may be missing, with a byte in front that says so.
impl<T: Stored> Stored for Option<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let is_there = bool::read(reader)?;
        is_there.then(|| Stored::read(reader)).transpose()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.is_some().write(writer);
        if let Some(value) = self {
            value.write(writer);
        }
    }
}

/// A list, with its length in front.
impl<T: Stored> Stored for Vec<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        // The length can be wrong, so nothing is reserved for it.
        (0..reader.count()?).map(|_| Stored::read(reader)).collect()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.count(self.len() as u32);
        self.iter().for_each(|value| value.write(writer));
    }
}

#[cfg(test)]
mod tests {
    use f4_save::FormNumbers;

    use super::*;

    #[test]
    fn effects_are_stored_as_the_game_does() {
        #[rustfmt::skip]
        let data = [
            // No decals, and one node for some that hangs on nothing.
            0, 4, 1, 0, 2, 0, 0, 0,
            // The next number, nothing in the world, and one glow on somebody.
            9, 0, 0, 0, 0, 4, 10, 0, 0, 0,
            // Its clock: as long as its lead, for two seconds, and its number.
            0, 0, 0x80, 0xbf, 0, 0, 0, 0x40, 0, 8, 0, 0, 0,
            // It goes on, on the first form of the list, and follows a lead in front of the camera that turns.
            0, 0x40, 0, 1, 2, 1, 0x40, 0, 1, 0x40, 0, 2, 0, 0, 0, 0, 0, 0,
            // Its course, both factors and the time that it was seen.
            0, 0, 0, 0x40, 0, 0, 0x80, 0x3f, 0, 0, 0x80, 0x3f, 0, 0, 0x80, 0x3f,
            // What it has done, nothing that is worn, its record, and one that covers it.
            0x18, 0, 0, 0, 0, 0, 0, 0x40, 0, 2, 1, 0, 0, 0,
            // Nothing in menus.
            0,
        ];
        let mut numbers = FormNumbers::default();
        let effects = SavedEffects::read(Reader::new(&data, &numbers, 68)).unwrap();
        assert_eq!(effects.decal_nodes, [DecalNode { is_skinned: true, on: None, count: 2 }]);
        let [SavedEffect::Glow(glow)] = effects.sticking.as_slice() else { panic!("{effects:?}") };
        assert_eq!(glow.sticking.life, Life { lifetime: -1.0, age: 2.0, is_begun: false, number: 8 });
        assert!(matches!(glow.sticking.lead, SavedLead::Camera { turns: true, .. }));
        assert_eq!((glow.progress, glow.seen_for, glow.flags, glow.covered_by), (2.0, 1.0, 0x18, 1));
        let mut writer = Writer::new(&mut numbers);
        effects.write(&mut writer);
        assert_eq!(writer.finish(), data);
        for length in 0..data.len() {
            assert!(SavedEffects::read(Reader::new(&data[..length], &FormNumbers::default(), 68)).is_err());
        }
        let unknown = data.map(|byte| if byte == 10 { 12 } else { byte });
        assert!(SavedEffects::read(Reader::new(&unknown, &FormNumbers::default(), 68)).is_err());
    }
}
