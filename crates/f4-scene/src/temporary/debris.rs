//! Pieces that fall off and lie around: of things that break, and casings of bullets.

use f4_core::settings::settings;

settings! {
    /// How many pieces there can be.
    pub struct DebrisSettings {
        /// How many of those that are counted there can be. If there are more, the oldest go at once.
        most: i32 = Game("iDebrisMaxCount", 25),
        /// How long they take to fade at the end of their time, in seconds.
        fade_time: f32 = Game("fDebrisFadeTime", 1.0),
    }
}

/// A piece. `K` names its mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece<K> {
    /// The mesh.
    pub mesh: K,
    /// How long it is there, in seconds.
    pub lifetime: f32,
    /// Whether it counts for [`DebrisSettings::most`].
    pub is_counted: bool,
    /// Whether it comes from the weapon that the player sees through their own eyes.
    pub is_from_own_hand: bool,
}

#[derive(Clone, Copy, Debug)]
struct Lying<K> {
    piece: Piece<K>,
    age: f32,
    has_to_go: bool,
}

/// All pieces that lie around.
#[derive(Clone, Debug)]
pub struct Debris<K> {
    /// The oldest first.
    pieces: Vec<Lying<K>>,
}

impl<K> Default for Debris<K> {
    fn default() -> Self {
        Self { pieces: Vec::new() }
    }
}

impl<K> Debris<K> {
    /// Adds a piece. If there are too many now, the oldest go with the next [`update`](Self::update).
    pub fn add(&mut self, piece: Piece<K>, settings: &DebrisSettings) {
        let is_counted = piece.is_counted;
        self.pieces.push(Lying { piece, age: 0.0, has_to_go: false });
        if is_counted {
            let count = self.pieces.iter().filter(|lying| lying.piece.is_counted).count();
            // As in the original, a negative limit is a very large one.
            let too_many = count.saturating_sub(usize::try_from(settings.most).unwrap_or(usize::MAX));
            let counted = self.pieces.iter_mut().filter(|lying| lying.piece.is_counted);
            counted.take(too_many).for_each(|lying| lying.has_to_go = true);
        }
    }

    /// Goes on with the time, and gives the pieces that are gone.
    pub fn update(&mut self, seconds: f32) -> Vec<Piece<K>> {
        let gone = self.pieces.extract_if(.., |lying| {
            lying.age += seconds;
            lying.has_to_go || lying.age > lying.piece.lifetime
        });
        gone.map(|lying| lying.piece).collect()
    }

    /// All pieces, and how visible each is.
    pub fn iter(&self, settings: &DebrisSettings) -> impl Iterator<Item = (&Piece<K>, f32)> {
        let fade_time = settings.fade_time;
        self.pieces.iter().map(move |lying| {
            let left = lying.piece.lifetime - lying.age;
            (&lying.piece, if left <= fade_time { left / fade_time } else { 1.0 })
        })
    }

    /// Those that are still in front of everything else, as the weapon in the player's hand is. This ends after half
    /// a second.
    pub fn in_front(&self) -> impl Iterator<Item = &Piece<K>> {
        const TIME: f32 = 0.5;
        self.pieces.iter().filter(|lying| lying.piece.is_from_own_hand && lying.age <= TIME).map(|lying| &lying.piece)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_pieces_go_first() {
        let settings = DebrisSettings { most: 2, ..DebrisSettings::default() };
        let piece = |mesh, is_counted| Piece { mesh, lifetime: 5.0, is_counted, is_from_own_hand: mesh == 'd' };
        let mut debris = Debris::default();
        [piece('a', false), piece('b', true), piece('c', true), piece('d', true)]
            .into_iter()
            .for_each(|piece| debris.add(piece, &settings));
        assert_eq!(debris.update(0.5).iter().map(|piece| piece.mesh).collect::<Vec<_>>(), ['b']);
        assert_eq!(debris.in_front().map(|piece| piece.mesh).collect::<Vec<_>>(), ['d']);
        assert!(debris.update(4.0).is_empty());
        assert!(debris.in_front().next().is_none());
        assert!(debris.iter(&settings).all(|(_, seen)| seen == 0.5));
        assert_eq!(debris.update(0.75).len(), 3);
    }
}
