//! What one may ask of a cell as it is now.

use f4_forms::form::FormId;
use f4_forms::{
    Any, Form, FormType, Forms, Link,
    cell::{Cell, CellKind},
    faction::Faction,
    image::ImageSpace,
    light::{GodRays, LightingTemplate},
    music::MusicType,
    person::Person,
    region::Region,
    water::Water,
    world::World,
};
use glam::Vec2;

use super::{Worldspace, known, usual_water};
use crate::{
    cell::CellState,
    ownership::Who,
    places::{Atlas, locations, square_at},
};

/// A cell with what changed about it since the game began.
#[derive(Clone, Copy, Debug)]
pub struct CellNow<'a> {
    form: &'a Form<Cell>,
    state: Option<&'a CellState>,
    forms: &'a Forms,
}

/// Whether one sees the land in a quarter of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandShown {
    /// One does.
    Yes,
    /// It is hidden, but one can stand on it.
    Hidden,
    /// It is not there.
    Missing,
}

/// Somebody who is in a cell, as far as it decides whether they may be there.
pub trait Visitor {
    /// The person that they are one of. Nothing for creatures that are no persons.
    fn person(&self) -> Option<Link<Person>>;

    /// Whom they belong to themselves, such as somebody's pet.
    fn owner(&self) -> Option<Link<Any>>;

    /// The rank of a person in a faction, if they are in it.
    fn rank(&self, person: Link<Person>, faction: Link<Faction>) -> Option<i32>;

    /// Whether a person is the player, and the owner of something lets the player use it as a friend.
    fn is_welcome(&self, person: Link<Person>, owner: Link<Any>) -> bool;
}

impl CellState {
    /// The flag of a cell where one may be although somebody owns it.
    const IS_PUBLIC: u16 = 1 << 5;
    /// The same, but only until the game changes it again. Records do not have it.
    const IS_PUBLIC_FOR_NOW: u16 = 1 << 6;
    /// For a room, that one can travel from there with the map, and for a square of land that one cannot.
    const TRAVEL: u16 = 1 << 2;
    /// The flag of a cell whose owner tells visitors to leave.
    const WARNS_VISITORS: u16 = 1 << 9;

    /// Lets everybody be in a cell, or only those who own it.
    pub fn set_public(&mut self, is_public: bool) {
        self.set(Self::IS_PUBLIC, is_public);
    }

    /// The same for a while, such as for as long as a shop is open.
    pub fn set_public_for_now(&mut self, is_public: bool) {
        self.set(Self::IS_PUBLIC_FOR_NOW, is_public);
    }

    /// Lets the owner tell visitors to leave, or not.
    pub fn set_warning(&mut self, warns: bool) {
        self.set(Self::WARNS_VISITORS, warns);
    }

    /// Lets one travel away with the map, or not.
    pub fn set_travel(&mut self, is_allowed: bool) {
        let is_room = self.flags & Cell::IS_ROOM != 0;
        self.set(Self::TRAVEL, is_allowed == is_room);
    }

    fn set(&mut self, flag: u16, is_set: bool) {
        self.flags = if is_set { self.flags | flag } else { self.flags & !flag };
    }
}

impl<'a> CellNow<'a> {
    /// The bit in the flags of a record for a room where one cannot wait.
    const NO_WAITING: u32 = Worldspace::NO_WAITING;

    /// A cell with its record and, if the game came across it, what changed.
    pub fn new(form: &'a Form<Cell>, state: Option<&'a CellState>, forms: &'a Forms) -> Self {
        Self { form, state, forms }
    }

    fn record(&self) -> &'a Cell {
        &self.form.data
    }

    fn has(&self, flag: u16) -> bool {
        self.state.map_or(self.record().flags, |state| state.flags) & flag != 0
    }

    /// The world of a square of land.
    pub fn world(&self) -> Option<Worldspace<'a>> {
        let world = self.record().world.filter(|_| !self.record().is_room())?;
        Worldspace::new(world, self.forms)
    }

    /// Its name for the editor and the console. Squares of land without one share a name, and rooms without one have
    /// none.
    pub fn name(&self) -> &'a str {
        /// The game setting `sDefaultCellName`.
        const WILDERNESS: &str = "Wilderness";
        let without = if self.record().is_room() { "" } else { WILDERNESS };
        self.form.name.as_ref().map_or(without, |name| name)
    }

    /// The cell with its world, as messages for people who make mods name it.
    pub fn description(&self) -> String {
        let (name, id) = (self.name(), self.form.id.0);
        if self.record().is_room() {
            return format!("'{name}' ({id:08X})");
        }
        let Some(world) = self.world().map(|world| world.form()) else {
            return format!("'{name}' ({id:08X}) Invalid WorldSpace");
        };
        let is_persistent = self.form.flags & Cell::IS_PERSISTENT != 0;
        let kind = if is_persistent { "Persistent cell " } else { "" };
        let [x, y] = self.record().position().unwrap_or_default();
        let (of, of_id) = (world.name.as_deref().unwrap_or_default(), world.id.0);
        format!("{kind}'{name}' ({id:08X}) ({x}, {y}) in WorldSpace '{of}' ({of_id:08X})")
    }

    /// How high the water of a square of land is, or nothing without any. In rooms, only things have water.
    pub fn water_height(&self) -> Option<f32> {
        /// Cells with a height from here on say that they have that of the world.
        const NO_HEIGHT: f32 = 2_147_483_648.0;
        if !self.has(Cell::HAS_WATER) || self.record().is_room() {
            return None;
        }
        match self.record().water_height {
            height if height < NO_HEIGHT => Some(height),
            _ => self.world().map(|world| world.water_height()),
        }
    }

    /// Its water.
    pub fn water(&self) -> Link<Water> {
        let own = known(self.record().water, self.forms);
        own.or_else(|| self.world().map(|world| world.water())).unwrap_or_else(usual_water)
    }

    /// Its music: its own, that of its location, that of the region where the player is, or that of its world.
    pub fn music(&self, atlas: &Atlas, region: Option<Link<MusicType>>) -> Option<Link<MusicType>> {
        let own = known(self.record().music, self.forms);
        let of_location = || locations::music(atlas.location_of_cell(Link::new(self.form.id), self.forms)?, self.forms);
        own.or_else(of_location).or_else(|| {
            let world = self.record().world.filter(|_| !self.record().is_room());
            let of_world = || known(self.forms.get(world?)?.data.music, self.forms);
            region.filter(|_| !self.record().is_room()).or_else(of_world)
        })
    }

    /// The region whose weather a room has.
    pub fn sky_region(&self) -> Option<Link<Region>> {
        known(self.record().sky_region.filter(|_| self.record().is_room()), self.forms)
    }

    /// What the picture is like there, or nothing if that follows from the weather.
    ///
    /// It does outdoors and in rooms where one sees the sky, but not in worlds that are lit like a room.
    pub fn image_space(&self) -> Option<Link<ImageSpace>> {
        /// What rooms share that do not say it.
        const USUAL: FormId = FormId(0x167);
        let is_lit_like_room = || self.world().is_some_and(|world| lighting(world.form(), self.forms).is_some());
        let has_own = if self.record().is_room() { !self.has(Cell::SHOWS_SKY) } else { is_lit_like_room() };
        has_own.then(|| known(self.record().image_space, self.forms).unwrap_or(Link::new(USUAL)))
    }

    /// Its beams of light: its own, or those of the light that it takes a part from.
    pub fn god_rays(&self) -> Option<Link<GodRays>> {
        let own = known(self.record().god_rays, self.forms);
        own.or_else(|| known(self.forms.get(self.record().lighting?)?.data.god_rays, self.forms))
    }

    /// Whether one may be there although somebody owns it.
    pub fn is_public(&self) -> bool {
        self.has(CellState::IS_PUBLIC | CellState::IS_PUBLIC_FOR_NOW)
    }

    /// Whether one may wait and sleep there.
    pub fn allows_waiting(&self) -> bool {
        if self.record().is_room() {
            return self.form.flags & Self::NO_WAITING == 0;
        }
        self.world().is_none_or(|world| world.allows_waiting())
    }

    /// Whether one may travel away with the map.
    pub fn allows_travel(&self) -> bool {
        if self.record().is_room() {
            return self.has(CellState::TRAVEL);
        }
        !self.has(CellState::TRAVEL) && self.world().is_none_or(|world| world.allows_travel())
    }

    /// Whether the cell belongs to somebody, or to their faction in which they have a high enough rank. `owner` is the
    /// person or the faction that owns it.
    pub fn belongs_to(&self, visitor: &impl Visitor, owner: Link<Any>) -> bool {
        let Some(person) = visitor.person() else { return false };
        let as_person = |owner: Link<Any>| {
            (self.forms.type_of(owner.id) == Some(Person::TAG)).then(|| Link::<Person>::new(owner.id))
        };
        let master = visitor.owner();
        if master.is_some_and(|master| master == owner && as_person(master).is_none()) {
            return true;
        }
        let person = master.and_then(as_person).unwrap_or(person);
        let least_rank = self.state.map_or(self.record().owner_rank, |state| state.ownership.rank).unwrap_or(0);
        let is_theirs = match self.forms.type_of(owner.id) {
            Some(Person::TAG) => owner.id == person.id,
            Some(Faction::TAG) => {
                // Who is not in the faction has the rank -1, which is enough for a cell that asks for less.
                visitor.rank(person, Link::new(owner.id)).unwrap_or(-1) >= least_rank
            }
            _ => return false,
        };
        is_theirs || visitor.is_welcome(person, owner)
    }

    /// Whether somebody is where they should not be. For the player, this only counts while crimes do.
    pub fn is_trespass(&self, visitor: &impl Visitor, owner: Option<Link<Any>>) -> bool {
        owner.is_some_and(|owner| !self.is_public() && !self.belongs_to(visitor, owner))
    }

    /// Who owns it. If that is an actor in the world, their base counts where somebody asks for the owner.
    pub fn owner(&self) -> Option<Who> {
        self.state?.ownership.owner.map(|owner| owner.who)
    }

    /// Whether one sees the land in a quarter: the south-west, south-east, north-west or north-east one.
    pub fn land_shown(&self, quarter: usize) -> LandShown {
        /// For each hidden quarter, this many bits higher, there is one if it is missing.
        const MISSING: usize = 4;
        if self.world().is_some_and(|world| world.form().data.flags & World::HAS_NO_LAND != 0) {
            return LandShown::Missing;
        }
        let Some(CellKind::Land(land)) = &self.record().kind else { return LandShown::Yes };
        match [quarter, quarter + MISSING].map(|bit| land.hidden_quarters >> bit & 1 != 0) {
            [false, _] => LandShown::Yes,
            [true, false] => LandShown::Hidden,
            [true, true] => LandShown::Missing,
        }
    }

    /// Whether one sees the land at a place, in the quarter where that place is in its own cell.
    pub fn land_shown_at(&self, place: Vec2) -> LandShown {
        let in_cell = place.to_array().map(|place| {
            let rest = place % Cell::SIZE;
            if rest > 0.0 { rest } else { rest + Cell::SIZE }
        });
        let [is_east, is_north] = in_cell.map(|place| usize::from(place >= Cell::SIZE / 2.0));
        self.land_shown(is_north * 2 + is_east)
    }

    /// Whether a place of its world is on this square of land. No place is in a room.
    pub fn contains(&self, place: Vec2) -> bool {
        self.record().position().is_some_and(|position| position == square_at(place))
    }

    /// How far a place is from this square of land, or 0 on it.
    pub fn distance(&self, place: Vec2) -> f32 {
        let corner = Vec2::from(self.record().position().unwrap_or_default().map(|place| place as f32)) * Cell::SIZE;
        if place.x > corner.x + Cell::SIZE && (corner.y..=corner.y + Cell::SIZE).contains(&place.y) {
            return corner.x - place.x;
        }
        place.distance(place.clamp(corner, corner + Cell::SIZE))
    }
}

/// The light of a world that is lit like a room.
fn lighting(world: &Form<World>, forms: &Forms) -> Option<Link<LightingTemplate>> {
    known(world.data.lighting, forms)
}
