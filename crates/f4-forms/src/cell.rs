//! Cells: rooms, and squares of land.

use std::collections::{BTreeMap, BTreeSet};

use f4_formats::plugin::Tag;
use glam::{Vec3, Vec4};

use crate::{
    Any, FormType, Link,
    acoustics::AcousticSpace,
    image::ImageSpace,
    light::{GodRays, LightingTemplate, RoomLight},
    music::MusicType,
    record::Field,
    region::Region,
    water::Water,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};

/// A room, or a square of land. The things in it have records of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Its name.
    pub title: Option<String>,
    /// The world that it is in. Rooms have none.
    pub world: Option<Link<World>>,
    /// Bits such as [`IS_ROOM`](Self::IS_ROOM).
    pub flags: u16,
    /// What only rooms or only squares of land have. Without flags in its record, a cell has none.
    pub kind: Option<CellKind>,
    /// Light for a room, of which it can take a part.
    pub lighting: Option<Link<LightingTemplate>>,
    /// How high its water is, or [`f32::MAX`] if it does not say.
    pub water_height: f32,
    /// Its water.
    pub water: Option<Link<Water>>,
    /// Water that flows. Each current has a speed, a speed around itself, and a vector for its shape. The bits of the
    /// last number of that say which shape it is: everywhere, a ball, a capsule or a half space. More vectors for the
    /// shape can follow.
    pub currents: Vec<Vec4>,
    /// What the picture is like there.
    pub image_space: Option<Link<ImageSpace>>,
    /// Beams of light.
    pub god_rays: Option<Link<GodRays>>,
    /// Its music.
    pub music: Option<Link<MusicType>>,
    /// What it sounds like there.
    pub acoustic_space: Option<Link<AcousticSpace>>,
    /// The location that it belongs to.
    pub location: Option<Link<WorldLocation>>,
    /// Who and what is there.
    pub encounter_zone: Option<Link<EncounterZone>>,
    /// The region whose weather a room has.
    pub sky_region: Option<Link<Region>>,
    /// The regions that it is in, each once, the last one of the record first.
    pub regions: Vec<Link<Region>>,
    /// Whose it is.
    pub owner: Option<Ownership>,
    /// The rank that members of the faction that owns it must have.
    pub owner_rank: Option<i32>,
    /// Who or what its locks are for.
    pub lock_list: Option<Link<Any>>,
    /// A world that is seen from a room.
    pub far_view: Option<FarView>,
    /// What the editor found out about what is visible from where.
    pub visibility: Visibility,
    /// Meshes that the editor made from many objects.
    pub combined: CombinedObjects,
    /// Whether the next field has the currents themselves, and how many there are.
    next_currents: Option<u32>,
}

/// What only rooms or only squares of land have.
#[derive(Clone, Debug, PartialEq)]
pub enum CellKind {
    /// A room, with its light and fog.
    Room(Box<RoomLight>),
    /// A square of land.
    Land(LandCell),
}

/// What only squares of land have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LandCell {
    /// Where it is, in cells to the east and to the north.
    pub position: [i32; 2],
    /// One bit for each quarter whose land is hidden.
    pub hidden_quarters: u8,
    /// How high the highest things in it are.
    pub heights: Option<CellHeights>,
    /// Bits for the land that is seen from far away.
    pub visible_land: Option<Vec<u8>>,
}

/// How high the highest things in a [`LandCell`] are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellHeights {
    /// The height that a step of 0 means.
    pub lowest: f32,
    /// Steps of 128 above that, for 32 by 32 parts of the cell.
    pub steps: Vec<u8>,
}

/// Whose a cell or an object is.
#[derive(Clone, Debug, PartialEq)]
pub struct Ownership {
    /// The person or the faction.
    pub owner: Option<Link<Any>>,
    /// The person as an object in the world.
    pub reference: u32,
    /// Whether it is no crime to take things there.
    pub is_no_crime: bool,
}

/// A world that is seen from a room.
#[derive(Clone, Debug, PartialEq)]
pub struct FarView {
    /// The world.
    pub world: Option<Link<World>>,
    /// The place of the room in it.
    pub offset: Vec3,
}

/// What the editor found out about what is visible from where in a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visibility {
    /// The day when it did, as the editor counts them, or 0 if it did not.
    pub date: u16,
    /// The other cell whose file has it. That file is in the folder of the same plugin.
    pub cell: Option<Link<Cell>>,
    /// The objects that it is about.
    ///
    /// The original keeps their numbers as they are in the plugin, although other plugins can come before it.
    pub references: BTreeSet<Link<Any>>,
}

/// Meshes that the editor made from many objects of a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombinedObjects {
    /// The day when it did, as the editor counts them, or 0 if it did not.
    pub date: u16,
    /// The numbers in the names of the meshes.
    pub meshes: Vec<u32>,
    /// The objects that are in a mesh, with the number of the mesh. Records before version 0x72 do not say which.
    pub references: BTreeMap<Link<Any>, u32>,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            title: None,
            world: None,
            flags: 0,
            kind: None,
            lighting: None,
            water_height: f32::MAX,
            water: None,
            currents: Vec::new(),
            image_space: None,
            god_rays: None,
            music: None,
            acoustic_space: None,
            location: None,
            encounter_zone: None,
            sky_region: None,
            regions: Vec::new(),
            owner: None,
            owner_rank: None,
            lock_list: None,
            far_view: None,
            visibility: Visibility::default(),
            combined: CombinedObjects::default(),
            next_currents: None,
        }
    }
}

impl CellHeights {
    /// How high the highest thing is.
    pub fn highest(&self) -> f32 {
        const STEP: f32 = 128.0;
        f32::from(self.steps.iter().copied().max().unwrap_or(0)) * STEP + self.lowest
    }
}

impl Cell {
    /// It is a room and not a square of land.
    pub const IS_ROOM: u16 = 1;
    /// It has water. All squares of land do.
    pub const HAS_WATER: u16 = 2;
    /// A room where one sees the sky.
    pub const SHOWS_SKY: u16 = 1 << 8;
    /// In such a room, the sun throws shadows.
    pub const HAS_SUN_SHADOWS: u16 = 1 << 11;
    /// Bit in the flags of the record of the one cell in each world whose objects are always there.
    pub const IS_PERSISTENT: u32 = 0x400;
    /// Bits that records do not say: one is only for games that are saved, and the other stays as it was.
    const NOT_IN_RECORDS: u16 = 0x50;
    /// How wide a square of land is.
    pub const SIZE: f32 = 4096.0;

    /// Whether it is a room.
    pub fn is_room(&self) -> bool {
        self.flags & Self::IS_ROOM != 0
    }

    /// Where a square of land is, in cells to the east and to the north.
    pub fn position(&self) -> Option<[i32; 2]> {
        match &self.kind {
            Some(CellKind::Land(land)) => Some(land.position),
            _ => None,
        }
    }

    fn read_flags(&mut self, field: &mut Field<'_>) {
        // Old ones have one byte.
        if field.left() == 1 {
            self.flags = field.number::<u8>().unwrap_or(0).into();
        } else {
            field.set(&mut self.flags);
        }
        self.flags &= !Self::NOT_IN_RECORDS;
        self.kind = Some(if self.is_room() {
            CellKind::Room(Box::default())
        } else {
            self.flags |= Self::HAS_WATER;
            CellKind::Land(LandCell::default())
        });
    }
}

impl LandCell {
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"XCLC" => {
                field.set_all(&mut self.position);
                field.set(&mut self.hidden_quarters);
                // The original has four bytes and only uses this one.
                field.skip();
            }
            b"MHDT" => {
                let lowest = field.number().unwrap_or(0.0);
                self.heights = Some(CellHeights { lowest, steps: field.rest().to_vec() });
            }
            b"TVDT" => {
                let whole = field.left() / 4 * 4;
                self.visible_land = field.bytes(whole).map(<[u8]>::to_vec);
            }
            _ => {}
        }
    }
}

impl Ownership {
    /// Gives nothing for an old record without an owner.
    pub(crate) fn read(field: &mut Field<'_>) -> Option<Self> {
        const HAS_MORE: u16 = 0x54;
        let owner = field.link();
        if field.version < HAS_MORE {
            return owner.is_some().then_some(Self { owner, reference: 0, is_no_crime: false });
        }
        let [mut reference, mut is_no_crime] = [0, 0];
        field.set(&mut reference);
        field.set(&mut is_no_crime);
        Some(Self { owner, reference, is_no_crime: is_no_crime as u8 != 0 })
    }
}

impl CombinedObjects {
    fn read(&mut self, field: &mut Field<'_>) {
        const HAS_MESHES: u16 = 0x72;
        let (Some(meshes), Some(mut numbers)) = (field.number::<u32>(), field.number::<u32>()) else { return };
        self.meshes = (0..meshes).map_while(|_| field.number()).collect();
        self.references.clear();
        while numbers > 0 && field.left() > 0 {
            let reference = field.link();
            let mut mesh = 0;
            if field.version >= HAS_MESHES {
                field.set(&mut mesh);
                numbers = numbers.saturating_sub(1);
            }
            numbers = numbers.saturating_sub(1);
            self.references.extend(reference.map(|reference| (reference, mesh)));
        }
    }
}

/// Reads this many vectors for currents, or gives nothing if they are all near 0.
pub(crate) fn read_currents(field: &mut Field<'_>, count: u32) -> Option<Vec<Vec4>> {
    let currents: Vec<_> = (0..count).map_while(|_| field.number().map(Vec4::from_array)).collect();
    let is_something = |number: f32| number.abs() >= 0.001;
    currents.iter().flat_map(|current| current.to_array()).any(is_something).then_some(currents)
}

impl FormType for Cell {
    const TAG: Tag = Tag(*b"CELL");

    /// The original keeps what the editor found out if the new record does not say it, but not when that was.
    fn again(&self) -> Self {
        Self {
            flags: self.flags,
            water_height: self.water_height,
            regions: self.regions.clone(),
            visibility: Visibility { date: 0, ..self.visibility.clone() },
            combined: CombinedObjects { date: 0, ..self.combined.clone() },
            ..Self::default()
        }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if let Some(count) = self.next_currents.take() {
            // The original does not look at what this field is called.
            if let Some(currents) = read_currents(field, count) {
                self.currents = currents;
            }
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => self.read_flags(field),
            b"XCLL" | b"LNAM" => {
                if let Some(CellKind::Room(light)) = &mut self.kind {
                    if &field.tag.0 == b"XCLL" {
                        light.read(field);
                        light.fog.complete();
                    } else {
                        field.set(&mut light.inherited);
                    }
                }
            }
            b"XCLC" | b"MHDT" | b"TVDT" => {
                if let Some(CellKind::Land(land)) = &mut self.kind {
                    land.read(field);
                }
            }
            b"LTMP" => self.lighting = field.link(),
            b"XCLW" => {
                field.set(&mut self.water_height);
                let height = self.water_height;
                // This is where whole numbers end.
                if height < 2_147_483_648.0 || height.is_nan() {
                    // What is no number becomes the lowest one in the original.
                    let whole = if height.is_nan() { i32::MIN } else { height as i32 } as f32;
                    self.water_height = whole + f32::from(u8::from(height - whole >= 0.5));
                }
            }
            b"XCWT" => self.water = field.link(),
            b"XWCN" => self.next_currents = field.number(),
            b"XCIM" => self.image_space = field.link(),
            b"XGDR" => self.god_rays = field.link(),
            b"XCMO" => self.music = field.link(),
            b"XCAS" => self.acoustic_space = field.link(),
            b"XLCN" => self.location = field.link(),
            b"XEZN" => self.encounter_zone = field.link(),
            b"XCCM" => self.sky_region = field.link(),
            b"XCLR" => {
                if field.left().is_multiple_of(4) {
                    self.regions.clear();
                    for region in field.links().into_iter().flatten() {
                        if !self.regions.contains(&region) {
                            self.regions.push(region);
                        }
                    }
                    self.regions.reverse();
                }
            }
            b"XOWN" => self.owner = Ownership::read(field),
            b"XRNK" => self.owner_rank = field.number().filter(|&rank| rank != -1),
            b"XILL" => self.lock_list = field.link(),
            b"XILW" => {
                let world = field.link();
                let mut offset = Vec3::ZERO;
                field.set_all(offset.as_mut());
                // The original looks for an earlier one under a wrong number, adds this one, and uses the first.
                self.far_view.get_or_insert(FarView { world, offset });
            }
            b"VISI" => field.set(&mut self.visibility.date),
            b"RVIS" => {
                let (number, cell) = field.number_and_form();
                self.visibility.cell = cell.link().filter(|_| number != u32::MAX);
            }
            b"XPRI" => {
                if field.left() >= 4 {
                    self.visibility.references = field.links().into_iter().flatten().collect();
                }
            }
            b"PCMB" => field.set(&mut self.combined.date),
            b"XCRI" => self.combined.read(field),
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.next_currents = None;
    }
}
