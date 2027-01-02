//! The regions around the player: what they hear there, the music of their cell, and the borders of the world.
//!
//! What regions say at a point is [`Surroundings`], which is in `f4_world`. Here it goes along with the player.

pub mod music;
pub mod sounds;

use f4_forms::{Forms, Link, cell::Cell, region::Region, weather::Weather};
use f4_world::places::regions::{self, Surroundings};
use glam::{Vec2, Vec3};

pub use self::{
    music::{MusicMessage, PlayerMusic},
    sounds::{RegionSounds, SoundOrder, SoundSettings, Speaker},
};

/// The regions that the player is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerRegions {
    /// What they do. It is found out whenever the player comes into another cell, and holds for all of it.
    pub around: Surroundings,
}

impl PlayerRegions {
    /// The player came into a cell, at this point of it. `occlusion_accuracy` is what the game uses without regions.
    pub fn enter(&mut self, cell: &Cell, position: Vec3, occlusion_accuracy: f32, forms: &Forms) {
        self.around = Surroundings::at(cell, position.truncate(), occlusion_accuracy, &self.around, forms);
    }

    /// The player left a cell. Until they are in the next one, there are no sounds and no borders. Weather and music
    /// stay.
    pub fn leave(&mut self) {
        self.around.sounds.clear();
        self.around.borders.clear();
        self.around.is_within_borders = false;
        self.around.is_square_within_borders = false;
    }

    /// Whether a point is inside of a region with borders that the cell of the player belongs to. Nothing is if it belongs
    /// to none, so only ask in a world with borders.
    pub fn is_within_borders(&mut self, point: Vec2, forms: &Forms) -> bool {
        let borders = self.around.borders.iter().filter_map(|&region| forms.get(region));
        let mut areas = borders.filter(|region| !region.is_deleted()).flat_map(|region| &region.data.areas);
        let is_within = areas.any(|area| regions::is_inside(area, point));
        self.around.is_within_borders = is_within;
        is_within
    }

    /// Whether nobody has to look for borders, as the whole square of land is within.
    pub fn is_far_from_borders(&self) -> bool {
        self.around.is_square_within_borders
    }

    /// What a save says: the region whose weather there is, and which one that is.
    ///
    /// `weather_of` says which weather a region has now.
    pub fn saved(
        &self,
        weather_of: impl Fn(Link<Region>) -> Option<Link<Weather>>,
    ) -> (Option<Link<Region>>, Option<Link<Weather>>) {
        (self.around.weather, self.around.weather.and_then(weather_of))
    }

    /// Takes the region with the weather from a save. The caller gives the region its weather.
    pub fn load(&mut self, region: Option<Link<Region>>) {
        self.around.weather = region;
    }
}
