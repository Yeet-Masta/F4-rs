//! Textures that are made and changed while the program runs. Nothing in the game needs this, but plugins may.

use f4_core::random::Random;

use super::{Format, Texture};

/// What a new texture shows. Colors have red, green, blue and alpha.
pub enum Filling<'a> {
    /// The same everywhere.
    Color([u8; 4]),
    /// A gray for each pixel, line by line, which is its alpha too. Only the lowest byte counts.
    Grays(&'a [u32]),
    /// A gray by chance for each pixel, which is its alpha too.
    Noise(&'a mut Random),
}

/// The size of a [`Format::Bgra8`] pixel.
const PIXEL: usize = 4;

impl Texture {
    /// A new texture without smaller levels.
    pub fn filled(width: u32, height: u32, filling: Filling) -> Self {
        let count = width as usize * height as usize;
        let data = match filling {
            Filling::Color([red, green, blue, alpha]) => [blue, green, red, alpha].repeat(count),
            Filling::Grays(grays) => {
                let missing = count.saturating_sub(grays.len());
                let grays = grays.iter().copied().chain(std::iter::repeat_n(0, missing));
                grays.take(count).flat_map(|gray| [gray as u8; PIXEL]).collect()
            }
            Filling::Noise(random) => (0..count).flat_map(|_| [random.below(256) as u8; PIXEL]).collect(),
        };
        Self { width, height, levels: 1, sides: 1, format: Format::Bgra8, data }
    }

    /// How many bytes all its levels have from one on, for all sides.
    pub fn size_from(&self, level: u32) -> usize {
        (level..self.levels).map(|level| self.level(0, level).len()).sum::<usize>() * self.sides as usize
    }

    /// Makes up to so many smaller levels from the smallest one that there is, each pixel from four. That ends with the
    /// level that has only one pixel. Only for squares with [`Format::Bgra8`].
    pub fn add_levels(&mut self, count: u32) {
        if self.width != self.height || self.format != Format::Bgra8 || self.sides != 1 {
            return;
        }
        for _ in 0..count {
            let Some(last) = self.levels.checked_sub(1) else { return };
            let width = (self.width >> last) as usize;
            if width < 2 {
                return;
            }
            let pixels = self.level(0, last);
            let sum = |x: usize, y: usize, part: usize| {
                let of = |x: usize, y: usize| u32::from(pixels[(y * width + x) * PIXEL + part]);
                of(2 * x, 2 * y) + of(2 * x + 1, 2 * y) + of(2 * x, 2 * y + 1) + of(2 * x + 1, 2 * y + 1)
            };
            let half = width / 2;
            let places = (0..half).flat_map(|y| (0..half).map(move |x| (x, y)));
            let smaller: Vec<u8> = places
                .flat_map(|(x, y)| (0..PIXEL).map(move |part| (x, y, part)))
                .map(|(x, y, part)| (sum(x, y, part) / 4) as u8)
                .collect();
            self.data.extend(smaller);
            self.levels += 1;
        }
    }

    /// Puts the largest level of another texture over its own, with the upper left corner at a place. Says whether it
    /// did: both need the same [`Format::Bgra8`], and it has to fit.
    pub fn paste(&mut self, other: &Self, x: u32, y: u32) -> bool {
        let fits = |start: u32, size: u32, whole: u32| start.checked_add(size).is_some_and(|end| end <= whole);
        let is_plain = [self.format, other.format] == [Format::Bgra8; 2];
        if !is_plain || !fits(x, other.width, self.width) || !fits(y, other.height, self.height) || other.width == 0 {
            return false;
        }
        let (line, whole_line) = (other.width as usize * PIXEL, self.width as usize * PIXEL);
        let start = y as usize * whole_line + x as usize * PIXEL;
        for (row, pixels) in other.level(0, 0).chunks_exact(line).enumerate() {
            self.data[start + row * whole_line..][..line].copy_from_slice(pixels);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn levels_are_made_from_the_one_before() {
        let mut texture = Texture::filled(4, 4, Filling::Grays(&[0, 4, 8, 8, 4, 8, 8, 8, 1, 1, 1, 1, 1, 1, 1, 2]));
        texture.add_levels(9);
        assert_eq!(texture.levels, 3);
        assert_eq!(texture.level(0, 1), [[4; 4], [8; 4], [1; 4], [1; 4]].concat());
        assert_eq!(texture.level(0, 2), [3; 4]);
        assert_eq!([texture.size_from(0), texture.size_from(1), texture.size_from(3)], [84, 20, 0]);
    }

    #[test]
    fn noise_has_all_grays() {
        let texture = Texture::filled(64, 64, Filling::Noise(&mut Random::new(1)));
        let grays: HashSet<u8> = texture.data.iter().copied().collect();
        assert_eq!(grays.len(), 256);
        assert!(texture.data.as_chunks().0.iter().all(|pixel| *pixel == [pixel[0]; PIXEL]));
    }

    #[test]
    fn only_what_fits_is_put_over_another() {
        let mut texture = Texture::filled(3, 2, Filling::Color([1, 2, 3, 4]));
        let dot = Texture::filled(1, 1, Filling::Grays(&[9]));
        assert!(texture.paste(&dot, 2, 1) && !texture.paste(&dot, 3, 0) && !texture.paste(&dot, u32::MAX, 0));
        assert_eq!(texture.data, [[3, 2, 1, 4].repeat(5), vec![9; 4]].concat());
    }
}
