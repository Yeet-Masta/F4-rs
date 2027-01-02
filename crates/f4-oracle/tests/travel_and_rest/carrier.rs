//! Our side of the made-up world.

use f4_forms::{Link, world::World, world_location::WorldLocation};
use f4_gameplay::player::travel::{Carrier, Deed, Jail, LandingSpot, Request, Stand};
use f4_world::{ReferenceKey, cells::Place};
use glam::Vec3;

use crate::scene::{Scene, key, location, number};

/// What was done: a deed, or something that belongs to the one before.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Deed(Deed),
    Part(&'static str, u32),
}

impl From<Deed> for Did {
    fn from(deed: Deed) -> Self {
        Self::Deed(deed)
    }
}

pub struct Ours<'a> {
    pub scene: &'a Scene,
    pub place: Option<Place>,
    pub position: Vec3,
    pub did: Vec<Did>,
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        Self { scene, place: scene.place, position: scene.position, did: Vec::new() }
    }

    /// Says what the original does for a deed besides the one thing that stands for it.
    fn parts(&self, deed: Deed) -> Vec<Did> {
        let named = |names: &[&'static str]| names.iter().map(|name| Did::Part(name, 0)).collect::<Vec<_>>();
        match deed {
            Deed::PassTime(_) => named(&["effects", "clocks", "packages", "movement", "far away"]),
            Deed::Heal(_) => named(&["limbs"]),
            Deed::GetOff => named(&["weapon", "hands", "sheath", "animations"]),
            Deed::ShowPlayer => named(&["update", "camera"]),
            Deed::EndFights => named(&["detection"]),
            Deed::SpreadOut => {
                let people =
                    self.scene.people.iter().filter(|&&(who, is_driven)| self.scene.is_there(who) && !is_driven);
                people.map(|&(who, _)| Did::Part("safe point", who)).collect()
            }
            _ => Vec::new(),
        }
    }
}

impl Carrier for Ours<'_> {
    fn carry_out(&mut self, deed: Deed) {
        match deed {
            Deed::LeaveCell => self.place = None,
            Deed::Enter(place) => self.place = Some(place),
            Deed::StandAt(position) | Deed::Count(position) => self.position = position,
            _ => {}
        }
        self.did.push(deed.into());
        let parts = self.parts(deed);
        self.did.extend(parts);
    }

    fn has_question_open(&self) -> bool {
        self.scene.has_question
    }

    fn player_place(&self) -> Option<Place> {
        self.place
    }

    fn player_position(&self) -> Vec3 {
        self.position
    }

    fn player_heading(&self) -> f32 {
        self.scene.heading
    }

    fn eye_height(&self) -> f32 {
        self.scene.eye_height
    }

    fn has_model(&self) -> bool {
        self.scene.has_model
    }

    fn has_body(&self) -> bool {
        self.scene.has_body
    }

    fn walking_speed(&self) -> f32 {
        self.scene.walking_speed
    }

    fn is_overloaded(&self) -> bool {
        self.scene.is_overloaded
    }

    fn has_to_get_up(&self) -> bool {
        self.scene.sits && !self.scene.seat_comes_along
    }

    fn is_commanding(&self) -> bool {
        self.scene.commands
    }

    fn mount(&self) -> Option<ReferenceKey> {
        self.scene.mount.map(key)
    }

    fn serve(&mut self, jail: Jail) -> Option<Request> {
        self.did.push(Did::Part(if jail == Jail::Inside { "into jail" } else { "out of jail" }, 0));
        self.scene.after_jail.clone()
    }

    fn settle(&mut self) -> bool {
        self.scene.settles
    }

    fn take_seat(&mut self, _: ReferenceKey) -> bool {
        self.scene.has_seat
    }

    fn can_fly_to(&self, marker: ReferenceKey) -> bool {
        self.scene.can_fly_to(number(marker))
    }

    fn is_flying(&self, _: ReferenceKey) -> bool {
        self.scene.is_flying
    }

    fn landing_spot(&self, marker: ReferenceKey) -> Option<LandingSpot> {
        let marker = Some(number(marker)).filter(|&marker| self.scene.is_there(marker))?;
        let at = self.scene.linked(marker).unwrap_or(marker);
        Some(LandingSpot { at: key(at), is_furniture: self.scene.is_furniture(at) })
    }

    fn reserve(&mut self, _: ReferenceKey, furniture: ReferenceKey) -> bool {
        self.scene.reserves(number(furniture))
    }

    fn is_own_mount(&self, mount: ReferenceKey) -> bool {
        self.scene.mount_state(number(mount)) == [true, false]
    }

    fn is_in_cell(&self, _: ReferenceKey) -> bool {
        self.scene.mount_has_cell
    }

    fn is_there(&self, key: ReferenceKey) -> bool {
        self.scene.is_there(number(key))
    }

    fn stand(&self, key: ReferenceKey) -> Stand {
        self.scene.stand(number(key))
    }

    fn linked(&self, to: ReferenceKey) -> Option<ReferenceKey> {
        self.scene.linked(number(to)).map(key)
    }

    fn way_length(&self, to: ReferenceKey) -> Option<f32> {
        self.scene.way(number(to))
    }

    fn location_of(&self, key: ReferenceKey) -> Option<Link<WorldLocation>> {
        self.scene.location_of(number(key)).map(location)
    }

    fn location_at(&self, place: Place, _: Vec3) -> Option<Link<WorldLocation>> {
        self.scene.location_at(place).map(location)
    }

    fn marker_of(&self, location: Link<WorldLocation>) -> Option<ReferenceKey> {
        self.scene.marker_of(location.id.0).map(key)
    }

    fn is_furniture(&self, key: ReferenceKey) -> bool {
        self.scene.is_furniture(number(key))
    }

    fn behind(&self, door: ReferenceKey) -> Option<Place> {
        let stand = self.scene.behind(number(door));
        Some(f4_gameplay::player::travel::Space::from(stand.place?).cell_at(stand.position))
    }

    fn middle_if_outside(&self, world: Link<World>, point: Vec3) -> Option<[i16; 2]> {
        self.scene.middle_if_outside(world.id.0, point)
    }

    fn on_map(&self, world: Link<World>, point: Vec3) -> Vec3 {
        point + Vec3::splat(world.id.0 as f32)
    }

    fn is_loaded(&self, place: Place) -> bool {
        self.scene.is_loaded(place)
    }

    fn is_shown(&self, place: Place) -> bool {
        self.scene.is_shown(place)
    }

    fn is_transition_room(&self, place: Place) -> bool {
        self.scene.is_transition(place)
    }

    fn admits_followers(&self, place: Place) -> bool {
        let is_closed_world = matches!(place, Place::Square(world, _) if self.scene.is_closed_world(world.id.0));
        !is_closed_world && !self.scene.is_closed_cell(place)
    }

    fn land_height(&self, place: Place, _: Vec3) -> Option<f32> {
        self.scene.land(place)
    }

    fn is_dark(&self) -> bool {
        self.scene.is_dark
    }

    fn is_loading_save(&self) -> bool {
        self.scene.is_loading_save
    }
}
