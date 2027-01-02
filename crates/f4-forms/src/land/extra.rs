//! What the quarters of a land are made of: questions, and changes by hand.

use super::{Land, Layer, Quarter};
use crate::{Link, landscape::GroundTexture, material::TextureSet};

/// Some ground, or nothing for the default one.
type Ground = Option<Link<GroundTexture>>;

impl Land {
    /// Somebody marked it to be seen in more detail.
    const IS_DETAILED: u32 = 1 << 5;

    /// Whether somebody marked it to be seen in more detail.
    pub fn is_detailed(&self) -> bool {
        self.flags & Self::IS_DETAILED != 0
    }
}

impl Quarter {
    /// The layer that has this ground.
    pub fn layer_of(&self, ground: Link<GroundTexture>) -> Option<usize> {
        self.layers.iter().position(|layer| layer.as_ref().is_some_and(|layer| layer.texture == Some(ground)))
    }

    /// The layer where more ground can go: the first empty one.
    ///
    /// A quarter shows at most four sets of textures. If it has more than three, only ground with one of them fits.
    /// `textures` gives the set of some ground.
    pub fn free_layer(
        &self,
        ground: Link<GroundTexture>,
        textures: impl Fn(Ground) -> Option<Link<TextureSet>>,
    ) -> Option<usize> {
        const MOST_BEFORE: usize = 3;
        let mut sets = vec![textures(self.texture)];
        for layer in self.layers.iter().flatten() {
            let set = textures(layer.texture);
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
        let fits = sets.len() <= MOST_BEFORE || sets.contains(&textures(Some(ground)));
        self.layers.iter().position(Option::is_none).filter(|_| fits)
    }

    /// How much of a layer a point has, from 0 to 1. There is nothing of what does not exist.
    pub fn amount(&self, layer: usize, point: usize) -> f32 {
        let amount = self.layers.get(layer).and_then(|layer| layer.as_ref()?.amounts.get(point));
        part(amount.copied().unwrap_or(0))
    }

    /// Puts more of some ground on a point, and takes as much of the others away. There is at most one of it.
    ///
    /// Ground that is not there yet needs a [free layer](Self::free_layer). If there is none, layers go away that are
    /// [hardly used](Self::remove_rare). If that does not help, nothing else happens.
    pub fn add_amount(
        &mut self,
        ground: Link<GroundTexture>,
        point: usize,
        amount: f32,
        textures: impl Fn(Ground) -> Option<Link<TextureSet>> + Copy,
    ) {
        /// Layers that have less than one point of the quarter for themselves make room.
        const RARE: f32 = 1.0;
        /// Less than this is nothing.
        const LEAST: f32 = 0.001;
        if point >= Self::POINTS || amount.is_nan() || amount <= 0.0 {
            return;
        }
        let amount = amount.min(1.0);
        let layer = if self.texture == Some(ground) {
            None
        } else if let Some(layer) = self.layer_of(ground) {
            Some(layer)
        } else {
            let mut free = self.free_layer(ground, textures);
            if free.is_none() && self.remove_rare(RARE) {
                free = self.free_layer(ground, textures);
            }
            let Some(free) = free else { return };
            self.layers[free] = Some(Layer { texture: Some(ground), amounts: Box::new([0; Self::POINTS]) });
            Some(free)
        };
        let before = match layer {
            Some(layer) => self.amount(layer, point),
            None => self.uncovered(point),
        };
        let rest = ((1.0 - before) - amount) / (1.0 - before);
        // Where the ground is all there is, this divides by 0.
        let rest = if rest >= 0.0 { rest } else { 0.0 };
        for (place, other) in self.layers.iter_mut().enumerate() {
            let Some(other) = other else { continue };
            let old = part(other.amounts[point]);
            let new = if Some(place) == layer { old + amount } else { old * rest };
            let new = if new >= LEAST { new.min(1.0) } else { 0.0 };
            other.amounts[point] = (new * 255.0) as u8;
        }
    }

    /// How much of the ground below all layers a point shows.
    fn uncovered(&self, point: usize) -> f32 {
        1.0 - (0..Self::LAYERS).fold(0.0, |sum, layer| sum + self.amount(layer, point))
    }

    /// Takes layers away whose amounts at all points together are less than `least`, and says whether there were some.
    ///
    /// An empty layer is one too. The others move to the front.
    ///
    /// As in the original, the layer behind one that goes away is not looked at.
    pub fn remove_rare(&mut self, least: f32) -> bool {
        let mut is_changed = false;
        for layer in 0..Self::LAYERS {
            let used: f32 = (0..Self::POINTS).fold(0.0, |sum, point| sum + self.amount(layer, point));
            if used < least {
                self.layers[layer..].rotate_left(1);
                self.layers[Self::LAYERS - 1] = None;
                is_changed = true;
            }
        }
        is_changed
    }
}

/// A byte as a part of 1.
fn part(amount: u8) -> f32 {
    const ONE: f32 = 1.0 / 255.0;
    f32::from(amount) * ONE
}
