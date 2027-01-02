//! The directions in which parts of the face can be changed, and which one the movie shows for which.

use std::collections::BTreeMap;

use f4_forms::person::BoneShape;

/// A way to change a part of the face. The numbers are those of the movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Axis {
    MoveX,
    MoveY,
    MoveZ,
    TurnX,
    TurnY,
    TurnZ,
    /// All sizes are one in people. Which of the three it is only matters for what a region can do.
    SizeX,
    SizeY,
    SizeZ,
}

impl Axis {
    /// All of them, in the order of their numbers.
    pub const ALL: [Self; 9] = [
        Self::MoveX,
        Self::MoveY,
        Self::MoveZ,
        Self::TurnX,
        Self::TurnY,
        Self::TurnZ,
        Self::SizeX,
        Self::SizeY,
        Self::SizeZ,
    ];

    /// The axis with a number of the movie.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(number as usize).copied()
    }

    /// The bit for it in [`Region::axes`](super::Region::axes).
    pub fn bit(self) -> u16 {
        1 << self as u16
    }

    /// The axes of `all` that some bone can be moved along, from how far each of them goes at least and at most.
    pub fn moved<'a>(all: impl IntoIterator<Item = &'a BoneShape>) -> u16 {
        let moves = |shape: &BoneShape| {
            let amounts = [shape.position, shape.rotation, shape.scale];
            let moved = Self::ALL.into_iter().zip(amounts.as_flattened().to_vec()).filter(|(_, by)| *by != 0.0);
            moved.fold(0, |bits, (axis, _)| bits | axis.bit())
        };
        all.into_iter().map(moves).fold(0, |bits, more| bits | more)
    }

    /// How far a part of the face is changed along this axis.
    pub(super) fn amount(self, shape: &BoneShape) -> f32 {
        let place = self as usize;
        [shape.position, shape.rotation, shape.scale][place / 3][place % 3]
    }

    /// Changes a part of the face along this axis. There is one size for all three.
    pub(super) fn set_amount(self, shape: &mut BoneShape, amount: f32) {
        let place = self as usize;
        match place / 3 {
            0 => shape.position[place % 3] = amount,
            1 => shape.rotation[place % 3] = amount,
            _ => shape.scale[0] = amount,
        }
    }
}

/// An axis, and whether the movie shows it the other way round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The axis in the face.
    pub axis: Axis,
    /// Whether more of it is less for the player.
    pub is_reversed: bool,
}

/// What the file of a race says about its face in the menu, `…FacialBoneRegionUIRemapping….txt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mapping {
    /// For each region that is not as usual: what moving and turning along each axis does.
    regions: BTreeMap<u32, [Shown; 6]>,
    /// The region for each shade of the picture that says where regions are.
    shades: BTreeMap<u32, u32>,
    /// The numbers of what others say while a region is changed.
    remarks: BTreeMap<u32, u32>,
    /// The axes of pairs of changes, by the numbers of the pairs.
    sliders: BTreeMap<u32, Shown>,
}

impl Mapping {
    /// The name of the file for a race. `sex` is 0 for men and 1 for women.
    pub fn file(race: &str, sex: usize) -> String {
        let sex = if sex == 0 { "Male" } else { "Female" };
        format!(r"Meshes\Actors\Character\CharacterAssets\{race}FacialBoneRegionUIRemapping{sex}.txt")
    }

    /// Reads the file. Regions that the race does not have are left out.
    ///
    /// Each line has what it is about, `Region` or `Slider`, and then values between tabs. A region has the axes for
    /// moving and turning along X, Y and Z, each maybe with a minus, then the shade, and then the number of a remark.
    pub fn read(text: &str, has_region: impl Fn(u32) -> bool) -> Self {
        let mut mapping = Self::default();
        // The original ends at a line without anything.
        for line in text.split('\n').take_while(|line| !line.is_empty()) {
            let mut words = line.split('\t').filter(|word| !word.is_empty());
            let Some(kind) = words.next().filter(|word| !word.starts_with(';')) else { continue };
            let Some(id) = words.next().map(whole) else { continue };
            let begins_with = |word: &str| kind.get(..word.len()).is_some_and(|kind| kind.eq_ignore_ascii_case(word));
            if begins_with("Slider") {
                if let Some(axis) = words.next().and_then(slider_axis) {
                    mapping.sliders.insert(id, axis);
                }
            } else if begins_with("Region") && has_region(id) {
                mapping.read_region(id, words);
            }
        }
        mapping
    }

    fn read_region<'a>(&mut self, id: u32, mut words: impl Iterator<Item = &'a str>) {
        let usual = Axis::ALL.map(|axis| Shown { axis, is_reversed: false });
        let mut axes: [Shown; 6] = std::array::from_fn(|place| usual[place]);
        for (place, shown) in axes.iter_mut().enumerate() {
            let Some(word) = words.next() else { break };
            if let Some(read) = region_axis(word, place) {
                *shown = read;
            }
        }
        if axes != usual[..6] {
            self.regions.insert(id, axes);
        }
        let mut word = words.next();
        if let Some(shade) = word.filter(|word| word.starts_with(|first: char| first.is_ascii_digit())) {
            self.shades.insert(whole(shade), id);
            word = words.next();
        }
        if let Some(remark) = word.filter(|word| !word.starts_with(';')) {
            self.remarks.insert(id, whole(remark));
        }
    }

    /// What changing a region along an axis does to the face.
    pub fn region_axis(&self, region: u32, axis: Axis) -> Shown {
        let axes = self.regions.get(&region).and_then(|axes| axes.get(axis as usize));
        axes.copied().unwrap_or(Shown { axis, is_reversed: false })
    }

    /// The axis that a pair of changes has in the movie.
    pub fn slider_axis(&self, slider: u32) -> Option<Shown> {
        self.sliders.get(&slider).copied()
    }

    /// The region with a shade.
    pub fn region_of_shade(&self, shade: u32) -> Option<u32> {
        self.shades.get(&shade).copied()
    }

    /// The number of what others say while a region is changed, or 0.
    pub fn remark(&self, region: u32) -> u32 {
        self.remarks.get(&region).copied().unwrap_or(0)
    }
}

/// An axis of a region, such as `-Z`. At places from 3 on, it is one to turn about.
fn region_axis(word: &str, place: usize) -> Option<Shown> {
    let (is_reversed, letter) = word.strip_prefix('-').map_or((false, word), |letter| (true, letter));
    let number = match letter.chars().next()?.to_ascii_lowercase() {
        'x' => 0,
        'y' => 1,
        'z' => 2,
        _ => return None,
    };
    Some(Shown { axis: Axis::from_number(number + if place >= 3 { 3 } else { 0 })?, is_reversed })
}

/// The axis of a pair of changes, which counts from 1. Below 0, it is the other way round.
fn slider_axis(word: &str) -> Option<Shown> {
    let (is_reversed, number) = word.trim_start().strip_prefix('-').map_or((false, word), |number| (true, number));
    Some(Shown { axis: Axis::from_number(whole(number).checked_sub(1)?)?, is_reversed })
}

/// The number at the beginning of a word, or 0.
fn whole(word: &str) -> u32 {
    let digits = word.trim_start().chars().map_while(|digit| digit.to_digit(10));
    digits.fold(0, |number: u32, digit| number.wrapping_mul(10).wrapping_add(digit))
}

#[cfg(test)]
mod tests {
    use super::{Axis, Mapping, Shown};

    #[test]
    fn files_say_what_is_shown_the_other_way_round() {
        let text = ";Name\tPosX\nRegion\t7\t-Z\tY\tX\tX\t-Y\tZ\t30\t2\t;Ears\r\nRegion\t8\tX\tY\tZ\tX\tY\tZ\t35\t;Nose\n\
                    Region\t9\tZ\nSlider\t40\t-2\nSlider\t41\t1\t;eyes\n";
        let mapping = Mapping::read(text, |region| region != 9);
        let shown = |axis, is_reversed| Shown { axis, is_reversed };
        assert_eq!(mapping.region_axis(7, Axis::MoveX), shown(Axis::MoveZ, true));
        assert_eq!(mapping.region_axis(7, Axis::TurnY), shown(Axis::TurnY, true));
        assert_eq!(mapping.region_axis(7, Axis::SizeX), shown(Axis::SizeX, false));
        assert_eq!(mapping.region_axis(8, Axis::MoveX), shown(Axis::MoveX, false));
        assert_eq!(mapping.region_axis(9, Axis::MoveX), shown(Axis::MoveX, false), "there is no such region");
        assert_eq!([30, 35, 36].map(|shade| mapping.region_of_shade(shade)), [Some(7), Some(8), None]);
        assert_eq!([7, 8].map(|region| mapping.remark(region)), [2, 0]);
        assert_eq!(mapping.slider_axis(40), Some(shown(Axis::MoveY, true)));
        assert_eq!(mapping.slider_axis(41), Some(shown(Axis::MoveX, false)));
        assert_eq!(mapping.slider_axis(42), None);
    }
}
