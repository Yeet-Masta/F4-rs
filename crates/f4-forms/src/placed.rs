//! What is in cells: things, people, projectiles and hazards.

use std::mem;

use f4_formats::plugin::Tag;
use glam::{Vec2, Vec3, Vec4};

use crate::{
    Any, FormType, Link,
    cell::{Cell, Ownership, read_currents},
    image::ImageSpace,
    item::Key,
    keyword::{Keyword, LocationRefType},
    leveled::LeveledItem,
    light::LightingTemplate,
    material::MaterialSwap,
    message::Message,
    navigation::Navigation,
    package::{PackageEvent, TopicChoice},
    record::Field,
    world_location::WorldLocation,
    zone::EncounterZone,
};

/// A thing in a cell.
pub type PlacedObject = Placed<{ u32::from_le_bytes(*b"REFR") }>;
/// A person or a creature in a cell.
pub type PlacedPerson = Placed<{ u32::from_le_bytes(*b"ACHR") }>;
/// A grenade or a mine in a cell.
pub type PlacedGrenade = Placed<{ u32::from_le_bytes(*b"PGRE") }>;
/// A missile in a cell.
pub type PlacedMissile = Placed<{ u32::from_le_bytes(*b"PMIS") }>;
/// An arrow in a cell.
pub type PlacedArrow = Placed<{ u32::from_le_bytes(*b"PARW") }>;
/// A beam in a cell.
pub type PlacedBeam = Placed<{ u32::from_le_bytes(*b"PBEA") }>;
/// A flame in a cell.
pub type PlacedFlame = Placed<{ u32::from_le_bytes(*b"PFLA") }>;
/// A cone in a cell, such as that of a shout.
pub type PlacedCone = Placed<{ u32::from_le_bytes(*b"PCON") }>;
/// A barrier in a cell.
pub type PlacedBarrier = Placed<{ u32::from_le_bytes(*b"PBAR") }>;
/// A hazard in a cell.
pub type PlacedHazard = Placed<{ u32::from_le_bytes(*b"PHZD") }>;

/// Something in a cell. `TAG` is what its records are called.
///
/// Fields that the original only reads for cells are not here, and neither are a few that no official plugin has.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed<const TAG: u32> {
    /// What it is one of.
    pub base: Option<Link<Any>>,
    /// Where it is.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub angle: Vec3,
    /// How large it is, in hundredths.
    pub scale: u16,
    /// What happens when somebody uses it. Bits such as [`USE_DEFAULT`](Self::USE_DEFAULT).
    pub actions: u8,
    /// How many of it are there, if more than one.
    pub count: Option<u16>,
    /// What is left of its health, if not all.
    pub health: Option<f32>,
    /// How many rounds are in it.
    pub ammo: Option<u32>,
    /// How far it reaches, such as light.
    pub radius: Option<f32>,
    /// Whose it is.
    pub owner: Option<Ownership>,
    /// The rank in the faction that owns it from which one may use it.
    pub owner_rank: Option<i32>,
    /// Its lock.
    pub lock: Option<Lock>,
    /// Where it leads to, if it is a door.
    pub teleport: Option<Box<Teleport>>,
    /// What a door says about where it leads to.
    pub teleport_name: Option<Link<Message>>,
    /// The meshes to walk on that a door is on.
    pub mesh_portal: Option<MeshPortal>,
    /// What it shows on the map.
    pub marker: Option<Box<MapMarker>>,
    /// Other things that it has to do with.
    pub linked: Vec<LinkedObject>,
    /// Whether what it is linked to can go away.
    pub is_linked_for_now: bool,
    /// Things that it has power from or gives power to.
    pub power_links: Vec<PowerLink>,
    /// Lines for power of a settlement.
    pub power_grids: Vec<Vec<PowerNode>>,
    /// What it is for in its location.
    pub location_types: Vec<Link<LocationRefType>>,
    /// The location that somebody belongs to.
    pub location: Option<Link<WorldLocation>>,
    /// What it is only there with.
    pub enable_parent: Option<EnableParent>,
    /// What it is fixed to.
    pub attached_to: Option<Link<Any>>,
    /// Whether other things are fixed to it.
    pub has_attached: bool,
    /// What it is used with.
    pub activate_parents: Option<ActivateParents>,
    /// Who and what is there.
    pub encounter_zone: Option<Link<EncounterZone>>,
    /// How strong somebody from a list is.
    pub level_choice: Option<u32>,
    /// The list that it comes from.
    pub item_list: Option<Link<LeveledItem>>,
    /// The container that what appears here goes into.
    pub spawn_container: Option<Link<Any>>,
    /// Where somebody stops on their way, and what they do there.
    pub patrol: Option<Box<Patrol>>,
    /// Whether people do not use it when they have nothing to do.
    pub is_ignored_by_sandbox: bool,
    /// How much people look at it.
    pub look_weight: Option<f32>,
    /// What a favor from somebody costs.
    pub favor_cost: Option<f32>,
    /// How a body lies.
    pub ragdoll: Option<Box<Ragdoll>>,
    /// The shape of something that cannot be seen, such as a trigger.
    pub shape: Option<Box<Shape>>,
    /// What it collides with, by its number.
    pub collision_layer: Option<u32>,
    /// Half the size of a box that hides what is in it from outside.
    pub half_extents: Option<Vec3>,
    /// The box that it is in.
    pub multi_bound: Option<Link<Any>>,
    /// What there is to know of a room that hides what is behind its walls.
    pub room: Option<Box<Room>>,
    /// The two rooms that it is between.
    pub portal: Option<[Option<Link<Any>>; 2]>,
    /// The planes that hide things together with this one: right, left, below and above.
    pub occlusion_planes: Option<[Option<Link<Any>>; 4]>,
    /// The room that sounds from it are in.
    pub acoustic_parent: Option<Link<Any>>,
    /// Other materials for its model.
    pub material_swap: Option<Link<MaterialSwap>>,
    /// What gives it its color of light.
    pub emittance: Option<Link<Any>>,
    /// How see-through a pixel can be before it is left out, and whether that is so.
    pub alpha_cutoff: Option<[u8; 2]>,
    /// Changes to its light.
    pub light: Option<Box<LightChanges>>,
    /// How wide and high a decal that it throws is.
    pub decal_scale: Option<Vec2>,
    /// How a wire hangs.
    pub wire: Option<Box<Wire>>,
    /// How a station is heard from here.
    pub radio: Option<Box<Radio>>,
    /// Water that flows, as in [`Cell::currents`].
    pub currents: Vec<Vec4>,
    /// How it makes water flow.
    pub current_velocity: Option<CurrentVelocity>,
    next: Next,
}

/// What the next field is, for fields that belong together.
///
/// The original does not look at what most of these are called.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Next {
    #[default]
    Any,
    /// The original leaves it out.
    Nothing,
    /// What people do where they stop.
    PatrolAction,
    /// The flags of a marker, which can be left out.
    MarkerFlags,
    /// The name of a marker.
    MarkerName,
    /// What a marker looks like.
    MarkerKind,
    /// This many vectors for currents.
    Currents(u32),
    /// Links of a room.
    Room { has_image_space: bool, has_lighting: bool, rooms: u16 },
}

/// A lock of a [`Placed`] object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lock {
    /// How hard it is to pick.
    pub level: u8,
    /// Its key.
    pub key: Option<Link<Key>>,
    /// Bits. The lowest one is always set.
    pub flags: u8,
}

/// Where a door leads to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Teleport {
    /// The other door.
    pub door: Option<Link<Any>>,
    /// Where one comes out.
    pub position: Vec3,
    /// Which way one looks then.
    pub angle: Vec3,
    /// Bits.
    pub flags: u8,
    /// A cell that is shown on the way.
    pub cell: Option<Link<Cell>>,
}

/// The place of a door on a mesh to walk on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshPortal {
    /// The mesh.
    pub mesh: Option<Link<Navigation>>,
    /// Its triangle.
    pub triangle: u16,
}

/// What the map shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapMarker {
    /// Its name.
    pub name: Option<String>,
    /// Bits, such as whether one can see it from the start.
    pub flags: u8,
    /// Which picture it has.
    pub kind: u16,
}

/// Something that a [`Placed`] object has to do with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkedObject {
    /// What it is for. Each object has one link for a keyword, and the last one counts.
    pub keyword: Option<Link<Keyword>>,
    /// The other object.
    pub object: Option<Link<Any>>,
}

/// A line for power between two objects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PowerLink {
    /// The other object.
    pub object: Option<Link<Any>>,
    /// What kind of link it is.
    pub kind: u32,
}

/// One end of a line for power.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerNode {
    /// The object at this end.
    pub object: Option<Link<Any>>,
    /// The object at the other end.
    pub other: Option<Link<Any>>,
    /// The line.
    pub wire: Option<Link<Any>>,
}

/// What a [`Placed`] object is only there with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnableParent {
    /// The other object.
    pub object: Link<Any>,
    /// Bits, such as the lowest one for only being there without it.
    pub flags: u8,
}

/// Objects that make a [`Placed`] one do something when they are used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivateParents {
    /// Bits, such as the lowest one for not being usable on its own.
    pub flags: u8,
    /// The others with the seconds until something happens, the last one of the record first.
    pub parents: Vec<(Option<Link<Any>>, f32)>,
}

/// Where somebody stops on their way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patrol {
    /// For how many seconds.
    pub time: f32,
    /// What they do there.
    pub action: PackageEvent,
}

/// How a body lies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ragdoll {
    /// Where its bones are.
    pub bones: Vec<RagdollBone>,
    /// How all of it is turned.
    pub angle: Vec3,
}

/// A bone of a [`Ragdoll`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RagdollBone {
    /// Its number.
    pub number: u8,
    /// Where it is.
    pub position: Vec3,
    /// How it is turned.
    pub angle: Vec3,
}

/// The shape of something that cannot be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// What it is.
    pub kind: ShapeKind,
    /// How large it is from its middle, or its radius first.
    pub size: Vec3,
    /// Its color in the editor.
    pub color: Vec4,
}

/// What a [`Shape`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeKind {
    /// A box.
    Box,
    /// A ball.
    Sphere,
    /// A rectangle, whose height is the third number of its size.
    Plane,
    /// A line.
    Line,
    /// An ellipsoid.
    Ellipsoid,
}

/// A room of a building, for hiding what is behind its walls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    /// Bits.
    pub flags: u8,
    /// What the picture is like there.
    pub image_space: Option<Link<ImageSpace>>,
    /// Its light.
    pub lighting: Option<Link<LightingTemplate>>,
    /// Rooms that one sees from it, the last one of the record first.
    pub rooms: Vec<Link<Any>>,
}

/// Changes to a light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightChanges {
    /// How wide its cone is.
    pub field_of_view: f32,
    /// How bright it is.
    pub fade: f32,
    /// How far away one can still see it.
    pub end_distance: f32,
    /// How far shadows are from what throws them.
    pub shadow_bias: f32,
    /// Where its cone begins.
    pub near_clip: f32,
    /// How bright the air in it is.
    pub air: f32,
}

/// How a wire hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    /// How much longer it is than the way between its ends.
    pub slack: f32,
    /// How thick it is.
    pub thickness: f32,
    /// How far its other end is from its middle.
    pub half_extents: Vec3,
    /// Whether its other end is loose.
    pub is_loose: bool,
}

/// How a station is heard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radio {
    /// Its number on the dial.
    pub frequency: f32,
    /// From how far away it begins to be weak.
    pub weak_from: f32,
    /// How far away one can hear it.
    pub weak_to: f32,
    /// Whether one can hear it everywhere.
    pub is_everywhere: bool,
}

/// How something makes water flow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurrentVelocity {
    /// Where to, and how fast.
    pub linear: Vec3,
    /// How fast around each axis.
    pub angular: Vec3,
}

impl<const TAG: u32> Default for Placed<TAG> {
    fn default() -> Self {
        Self {
            base: None,
            position: Vec3::ZERO,
            angle: Vec3::ZERO,
            scale: 100,
            actions: Self::USE_DEFAULT,
            count: None,
            health: None,
            ammo: None,
            radius: None,
            owner: None,
            owner_rank: None,
            lock: None,
            teleport: None,
            teleport_name: None,
            mesh_portal: None,
            marker: None,
            linked: Vec::new(),
            is_linked_for_now: false,
            power_links: Vec::new(),
            power_grids: Vec::new(),
            location_types: Vec::new(),
            location: None,
            enable_parent: None,
            attached_to: None,
            has_attached: false,
            activate_parents: None,
            encounter_zone: None,
            level_choice: None,
            item_list: None,
            spawn_container: None,
            patrol: None,
            is_ignored_by_sandbox: false,
            look_weight: None,
            favor_cost: None,
            ragdoll: None,
            shape: None,
            collision_layer: None,
            half_extents: None,
            multi_bound: None,
            room: None,
            portal: None,
            occlusion_planes: None,
            acoustic_parent: None,
            material_swap: None,
            emittance: None,
            alpha_cutoff: None,
            light: None,
            decal_scale: None,
            wire: None,
            radio: None,
            currents: Vec::new(),
            current_velocity: None,
            next: Next::Any,
        }
    }
}

impl Default for LightChanges {
    fn default() -> Self {
        Self { field_of_view: 0.0, fade: 0.0, end_distance: 0.0, shadow_bias: 1.0, near_clip: 0.0, air: 0.0 }
    }
}

impl Default for Wire {
    fn default() -> Self {
        Self { slack: 0.0, thickness: 10.0, half_extents: Vec3::ZERO, is_loose: false }
    }
}

impl<const TAG: u32> Placed<TAG> {
    /// Using it does what is usual for what it is.
    pub const USE_DEFAULT: u8 = 1;
    /// It is open at first.
    pub const IS_OPEN: u8 = 8;

    /// Reads a field that belongs to the one before it.
    fn read_next(&mut self, next: Next, field: &mut Field<'_>) {
        match next {
            Next::Any => self.read_field(field),
            Next::Nothing => field.skip(),
            Next::PatrolAction => {
                let action = &mut self.patrol.get_or_insert_default().action;
                match &field.tag.0 {
                    b"TNAM" => action.topic = TopicChoice::Topic(field.link()),
                    b"PDTO" => action.topic = TopicChoice::read(field),
                    tag => {
                        if tag == b"INAM" {
                            action.animation = field.link();
                        }
                        self.next = Next::PatrolAction;
                    }
                }
            }
            Next::MarkerFlags if &field.tag.0 == b"FNAM" => {
                field.set(&mut self.marker.get_or_insert_default().flags);
                self.next = Next::MarkerName;
            }
            Next::MarkerFlags | Next::MarkerName if &field.tag.0 == b"FULL" => {
                self.marker.get_or_insert_default().name = Some(field.translated());
                self.next = Next::MarkerKind;
            }
            Next::MarkerKind if &field.tag.0 == b"TNAM" => field.set(&mut self.marker.get_or_insert_default().kind),
            // The original leaves out a field that it did not expect there.
            Next::MarkerFlags | Next::MarkerName | Next::MarkerKind => {}
            Next::Currents(count) => {
                if let Some(currents) = read_currents(field, count) {
                    self.currents = currents;
                }
            }
            Next::Room { has_image_space, has_lighting, rooms } => {
                self.read_room(field, has_image_space, has_lighting, rooms);
            }
        }
    }

    fn read_room(&mut self, field: &mut Field<'_>, has_image_space: bool, has_lighting: bool, mut rooms: u16) {
        let room = self.room.get_or_insert_default();
        if has_lighting {
            room.lighting = field.link();
        } else if has_image_space {
            room.image_space = field.link();
        } else if &field.tag.0 != b"XRMR" {
            if let Some(other) = field.link() {
                room.rooms.insert(0, other);
            }
            rooms -= 1;
        }
        self.expect_room(has_image_space && has_lighting, false, rooms);
    }

    fn expect_room(&mut self, has_image_space: bool, has_lighting: bool, rooms: u16) {
        if has_image_space || has_lighting || rooms > 0 {
            self.next = Next::Room { has_image_space, has_lighting, rooms };
        }
    }

    fn read_field(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAME" => self.base = field.link(),
            b"DATA" => {
                let mut place = [[0.0; 3]; 2];
                field.set_all(place.as_flattened_mut());
                [self.position, self.angle] = place.map(Vec3::from_array);
            }
            b"XSCL" => {
                let scale = field.number::<f32>().unwrap_or(0.0) * 100.0;
                // The original's conversion gives the least number for all that do not fit.
                let whole = if scale < i32::MAX as f32 { scale as i32 } else { i32::MIN };
                self.scale = whole.wrapping_add((scale - whole as f32 >= 0.5).into()) as u16;
            }
            b"ONAM" => {
                field.skip();
                self.actions |= Self::IS_OPEN;
            }
            b"XACT" => self.actions = field.number::<u32>().unwrap_or(0) as u8,
            b"XCNT" => self.count = field.number::<u32>().map(|count| count as u16).filter(|&count| count > 1),
            b"XHLT" => self.health = field.number().filter(|&health| differs(health, 1.0) && differs(health, -1.0)),
            b"XAMC" => self.ammo = field.number().filter(|&ammo| ammo != 0),
            b"XRDS" => self.radius = field.number().filter(|&radius| differs(radius, 0.0)),
            b"XOWN" => self.owner = Ownership::read(field),
            b"XRNK" => self.owner_rank = field.number().filter(|&rank| rank != -1),
            b"XEZN" => self.encounter_zone = field.link(),
            b"XLCM" => {
                const NONE: u32 = 4;
                self.level_choice = Some(field.number().unwrap_or(0)).filter(|&level| level != NONE);
            }
            b"XLIB" => self.item_list = field.link(),
            b"XSPC" => self.spawn_container = field.link(),
            b"XLCN" => self.location = field.link(),
            b"XIS2" => {
                field.skip();
                self.is_ignored_by_sandbox = true;
            }
            b"XHTW" => {
                let weight = field.number().unwrap_or(0.0);
                self.look_weight = Some(weight).filter(|&weight| differs(weight, 1.0));
                // The original goes on to the next case by mistake, and takes this for the cost too.
                self.favor_cost = Some(weight).filter(|&cost| differs(cost, 0.0));
            }
            b"XFVC" => self.favor_cost = field.number().filter(|&cost| differs(cost, 0.0)),
            // Layers and groups of the editor, and fields that the original does not use.
            b"XLYR" | b"XRFG" | b"XOCP" | b"XMBP" | b"XPTL" | b"MNAM" | b"RCLR" | b"LNAM" => field.skip(),
            b"XCZC" | b"XCZR" => {
                field.skip();
                self.next = Next::Nothing;
            }
            _ => {
                self.read_links(field);
                self.read_looks(field);
            }
        }
    }

    /// Reads what it has to do with others.
    fn read_links(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"XLOC" => {
                // The rest of both numbers is unused, and so is what follows.
                let level = field.number::<u32>().unwrap_or(0) as u8;
                let key = field.link();
                let flags = field.number::<u32>().unwrap_or(0) as u8 | 1;
                field.skip();
                self.lock = Some(Lock { level, key, flags });
            }
            b"XTEL" => {
                let mut teleport = Teleport { door: field.link(), ..Teleport::default() };
                let mut place = [[0.0; 3]; 2];
                field.set_all(place.as_flattened_mut());
                [teleport.position, teleport.angle] = place.map(Vec3::from_array);
                // Three bytes are unused.
                teleport.flags = field.number::<u32>().unwrap_or(0) as u8;
                teleport.cell = field.link();
                self.teleport = Some(Box::new(teleport));
            }
            b"XTNM" => self.teleport_name = field.link(),
            b"XNDP" => {
                let portal = MeshPortal { mesh: field.link(), triangle: field.number().unwrap_or(0) };
                field.skip();
                self.mesh_portal.get_or_insert(portal);
            }
            b"XMRK" => {
                field.skip();
                self.marker.get_or_insert_default();
                self.next = Next::MarkerFlags;
            }
            b"XLKR" => {
                let keyword = if field.left() == 4 { None } else { field.link() };
                self.link_to(LinkedObject { keyword, object: field.link() });
            }
            b"XLKT" => {
                field.skip();
                self.is_linked_for_now = true;
            }
            b"XPLK" => {
                let object = field.link();
                self.power_links.push(PowerLink { object, kind: field.number().unwrap_or(0) });
            }
            b"XWPG" => {
                field.skip();
                self.power_grids.push(Vec::new());
            }
            b"XWPN" => {
                let node = PowerNode { object: field.link(), other: field.link(), wire: field.link() };
                if let Some(grid) = self.power_grids.last_mut() {
                    grid.push(node);
                }
            }
            b"XLRT" => {
                for kind in field.links().into_iter().flatten() {
                    if !self.location_types.contains(&kind) {
                        self.location_types.push(kind);
                    }
                }
            }
            b"XESP" => {
                let object = field.link();
                let flags = field.number::<u32>().unwrap_or(0) as u8;
                self.enable_parent = object.map(|object| EnableParent { object, flags });
            }
            b"XATR" => self.attached_to = field.link(),
            b"XATP" => {
                field.skip();
                self.has_attached = true;
            }
            b"XAPD" => {
                let flags =
                    if field.left() == 4 { field.number::<u32>().map(|flags| flags as u8) } else { field.number() };
                if let Some(flags) = flags {
                    self.activate_parents.get_or_insert_default().flags = flags;
                }
            }
            b"XAPR" => {
                let parent = (field.link(), field.number().unwrap_or(0.0));
                self.activate_parents.get_or_insert_default().parents.insert(0, parent);
            }
            b"XPRD" => {
                let time = field.number().unwrap_or(0.0);
                self.patrol = Some(Box::new(Patrol { time, action: PackageEvent::default() }));
            }
            b"XPPA" => {
                field.skip();
                self.patrol.get_or_insert_default().action = PackageEvent::default();
                self.next = Next::PatrolAction;
            }
            b"XMBR" => self.multi_bound = field.link(),
            b"XRMR" => {
                const HAS_IMAGE_SPACE: u32 = 0x4000;
                const HAS_LIGHTING: u32 = 0x8000;
                let flags = field.number::<u32>().unwrap_or(0);
                self.room = Some(Box::new(Room { flags: (flags >> 16) as u8, ..Room::default() }));
                self.expect_room(flags & HAS_IMAGE_SPACE != 0, flags & HAS_LIGHTING != 0, flags as u16 & 0x3fff);
            }
            b"XPOD" => self.portal = Some([(); 2].map(|()| field.link())),
            b"XORD" => self.occlusion_planes = Some([(); 4].map(|()| field.link())),
            b"XASP" => self.acoustic_parent = field.link(),
            _ => {}
        }
    }

    /// Reads what it looks like, and other numbers.
    fn read_looks(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"XRGD" => match Ragdoll::read_bones(field) {
                Some(bones) => self.ragdoll.get_or_insert_default().bones = bones,
                None => self.ragdoll = None,
            },
            b"XRGB" => self.ragdoll.get_or_insert_default().angle = vector(field),
            b"XPRM" => {
                let size = vector(field);
                let color = Vec4::from_array(field.number().unwrap_or_default());
                let kind = match field.number::<u32>() {
                    Some(1) => ShapeKind::Box,
                    Some(2) => ShapeKind::Sphere,
                    Some(3) => ShapeKind::Plane,
                    Some(4) => ShapeKind::Line,
                    Some(5) => ShapeKind::Ellipsoid,
                    _ => return,
                };
                self.shape = Some(Box::new(Shape { kind, size, color }));
            }
            b"XTRI" => self.collision_layer = field.number(),
            b"XMBO" => self.half_extents = Some(vector(field)),
            b"XMSP" => self.material_swap = field.link().or(self.material_swap),
            b"XEMI" => self.emittance = field.link(),
            b"XALP" => self.alpha_cutoff = Some(field.number::<u16>().unwrap_or(0).to_le_bytes()),
            b"XLIG" => {
                let mut light = LightChanges::default();
                field.set(&mut light.field_of_view);
                field.set(&mut light.fade);
                field.set(&mut light.end_distance);
                field.set(&mut light.shadow_bias);
                field.set(&mut light.near_clip);
                field.set(&mut light.air);
                self.light = Some(Box::new(light)).filter(|light| **light != LightChanges::default());
            }
            b"XPDD" => self.decal_scale = Some(Vec2::from_array(field.number().unwrap_or_default())),
            b"XBSD" => {
                // Records of before that had two more numbers.
                const WITHOUT_FLEXIBILITY: u16 = 0x83;
                let mut wire = Wire::default();
                field.set(&mut wire.slack);
                field.set(&mut wire.thickness);
                wire.half_extents = vector(field);
                if field.version < WITHOUT_FLEXIBILITY {
                    let _: [_; 2] = [(); 2].map(|()| field.bytes(4));
                }
                wire.is_loose = field.number::<u32>().unwrap_or(0) as u8 != 0;
                // The first one counts.
                self.wire.get_or_insert(Box::new(wire));
            }
            b"XRDO" => {
                let mut radio = Radio::default();
                field.set(&mut radio.frequency);
                field.set(&mut radio.weak_from);
                field.set(&mut radio.weak_to);
                radio.is_everywhere = field.number::<u32>().unwrap_or(0) as u8 != 0;
                self.radio = Some(Box::new(radio));
            }
            b"XWCN" => self.next = field.number().map_or(Next::Any, Next::Currents),
            b"XCVL" | b"XCVR" => {
                let velocity = vector(field);
                if self.current_velocity.is_some() || velocity != Vec3::ZERO {
                    let CurrentVelocity { linear, angular } = self.current_velocity.get_or_insert_default();
                    *(if &field.tag.0 == b"XCVL" { linear } else { angular }) = velocity;
                }
            }
            _ => {}
        }
    }

    fn link_to(&mut self, link: LinkedObject) {
        if let Some(old) = self.linked.iter_mut().find(|old| old.keyword == link.keyword) {
            *old = link;
        } else if link.object.is_some() || !self.linked.is_empty() || self.is_linked_for_now {
            self.linked.push(link);
        }
    }
}

impl Ragdoll {
    /// Gives nothing if the field has a wrong size.
    fn read_bones(field: &mut Field<'_>) -> Option<Vec<RagdollBone>> {
        const SIZE: usize = 0x1c;
        let count = field.left() / SIZE;
        if count == 0 || !field.left().is_multiple_of(count) {
            return None;
        }
        let bones = (0..count).map(|_| {
            // Three bytes are unused.
            let [number, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
            RagdollBone { number, position: vector(field), angle: vector(field) }
        });
        Some(bones.collect())
    }
}

/// Whether two numbers differ. For the original, what is no number equals all others.
fn differs(number: f32, other: f32) -> bool {
    !number.is_nan() && number != other
}

fn vector(field: &mut Field<'_>) -> Vec3 {
    Vec3::from_array(field.number().unwrap_or_default())
}

impl<const TAG: u32> FormType for Placed<TAG> {
    const TAG: Tag = Tag(TAG.to_le_bytes());

    /// The original keeps what it is one of, and whether other things are fixed to it, if the new record does not
    /// say it.
    fn again(&self) -> Self {
        Self { base: self.base, has_attached: self.has_attached, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        let next = mem::take(&mut self.next);
        self.read_next(next, field);
    }

    fn finish(&mut self, _: u32) {
        self.next = Next::Any;
    }
}
