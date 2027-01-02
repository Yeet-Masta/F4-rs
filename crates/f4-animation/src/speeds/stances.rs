//! Where the head and the weapon of somebody are, without playing an animation first.
//!
//! Whoever looks for cover has to know whether they can see and shoot over it before they go there. Files in
//! `AnimTextData\AnimationStanceData` say where the parts of the body are in each [`Stance`], and where a shot starts.
//! Places are seen from the feet of somebody who looks along y, in game units.

mod build;

use std::collections::HashMap;

use f4_formats::{Result, reader::Reader};
use glam::{Mat3, Quat, Vec3};

pub use self::build::Directions;
use self::build::shot_key;
use crate::library::name;

/// How somebody stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stance {
    /// What they do with their body.
    pub posture: Posture,
    /// Whether they aim through the sights.
    pub is_sighted: bool,
}

/// What somebody does with their body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Posture {
    /// Standing.
    Normal,
    /// Sneaking.
    Sneaking,
    /// Behind something that is very low.
    VeryLowCover,
    /// Behind something low.
    LowCover,
    /// Behind something of middle height.
    MiddleCover,
    /// Beside something high.
    HighCover,
}

impl Stance {
    /// The number that stands for it in files.
    fn key(self) -> u16 {
        (self.posture as u16) | u16::from(self.is_sighted) << 8
    }
}

/// A weapon, as far as the place of a shot depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Hold {
    /// The number of the way in which it attacks.
    pub attack: u8,
    /// The number of the place where it is equipped.
    pub place: u8,
}

impl Hold {
    fn key(self) -> u16 {
        u16::from_le_bytes([self.attack, self.place])
    }
}

/// A place of the body, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// The place.
    pub translation: Vec3,
    /// How it is turned.
    pub rotation: Quat,
}

impl Joint {
    /// A point that is at `offset` from the joint, for somebody of a size. The size does not change `offset`.
    pub fn point(&self, size: f32, offset: Vec3) -> Vec3 {
        let place = self.translation * size;
        // Some files have only zeros for the rotation. As a matrix, this turns nothing.
        if offset == Vec3::ZERO { place } else { place + Mat3::from_quat(self.rotation) * offset }
    }
}

/// Where parts of the body are in a stance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// The head, from which somebody looks.
    pub head: Joint,
    /// The middle of the body.
    pub torso: Joint,
    /// What is turned to where somebody aims.
    pub aim: Joint,
}

/// Where the weapon is in a stance.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// While they aim straight ahead.
    pub ahead: Joint,
    /// While they aim elsewhere, if that is known.
    pub grid: Option<Grid>,
}

/// Places for a number of directions. All angles are in degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// How many directions there are from side to side, and how many up and down for each.
    pub size: [u8; 2],
    /// The first direction, to the side and up.
    pub start: [f32; 2],
    /// How far it is from one direction to the next, to the side and up.
    pub step: [f32; 2],
    /// The places, those for the first direction to the side first.
    pub joints: Vec<Joint>,
}

/// The stances of a graph with its folders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stances {
    bodies: HashMap<u32, Body>,
    /// In the order of the file.
    shots: Vec<(u32, Shot)>,
}

impl Stances {
    /// Reads a file in `AnimationStanceData`.
    ///
    /// # Errors
    ///
    /// If it is damaged.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        // In the second kind, places are not turned. None of the game's own files is of it.
        let joint = match &*name(&mut reader)? {
            "AnimationBoneTransform" => turned_joint,
            "NiPoint3" => plain_joint,
            other => return Err(reader.invalid(format!("unknown stance data {other:?}"))),
        };
        let _version = reader.read::<u32>()?;
        let mut stances = Self::default();
        for _ in 0..reader.read::<u32>()? {
            let key = reader.read()?;
            let body = Body { head: joint(&mut reader)?, torso: joint(&mut reader)?, aim: joint(&mut reader)? };
            stances.bodies.entry(key).or_insert(body);
        }
        for _ in 0..reader.read::<u32>()? {
            let key = reader.read()?;
            let shot = Shot { ahead: joint(&mut reader)?, grid: read_grid(&mut reader, joint)? };
            stances.shots.push((key, shot));
        }
        reader.finish()?;
        Ok(stances)
    }

    /// Where the parts of the body are in a stance.
    pub fn body(&self, stance: Stance) -> Option<&Body> {
        self.bodies.get(&stance.key().into())
    }

    /// Where a weapon is in a stance.
    pub fn shot(&self, stance: Stance, hold: Hold) -> Option<&Shot> {
        let key = shot_key(stance, hold);
        self.shots.iter().find(|(there, _)| *there == key).map(|(_, shot)| shot)
    }
}

/// A place with a turn before it, whose real part comes first.
fn turned_joint(reader: &mut Reader) -> Result<Joint> {
    let [w, x, y, z] = reader.read()?;
    Ok(Joint { rotation: Quat::from_xyzw(x, y, z, w), ..plain_joint(reader)? })
}

fn plain_joint(reader: &mut Reader) -> Result<Joint> {
    Ok(Joint { translation: reader.read::<[f32; 3]>()?.into(), rotation: Quat::IDENTITY })
}

fn read_grid(reader: &mut Reader, joint: impl Fn(&mut Reader) -> Result<Joint>) -> Result<Option<Grid>> {
    /// The original takes higher numbers as negative ones.
    const LARGEST: u8 = i8::MAX as u8;

    let size: [u8; 2] = reader.read()?;
    if size.iter().any(|&side| side > LARGEST) {
        return Err(reader.invalid(format!("a grid of {size:?}")));
    }
    let (start, step) = (reader.read()?, reader.read()?);
    let count = usize::from(size[0]) * usize::from(size[1]);
    let joints = (0..count).map(|_| joint(reader)).collect::<Result<Vec<_>>>()?;
    // The place ahead says as much as a single one.
    Ok((count > 1).then_some(Grid { size, start, step, joints }))
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::{Hold, Joint, Posture, Stance, Stances};

    const SNEAKS: Stance = Stance { posture: Posture::Sneaking, is_sighted: true };
    const HOLD: Hold = Hold { attack: 2, place: 1 };

    fn numbers(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    /// A file with points that are not turned.
    fn file(size: [u8; 2], points: usize) -> Vec<u8> {
        let mut file = b"\x09NiPoint3\0\x01\0\0\0\x01\0\0\0\x01\x01\0\0".to_vec();
        file.extend(numbers(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]));
        file.extend(b"\x01\0\0\0\x01\x01\x02\x01");
        file.extend(numbers(&[1.0, 1.0, 1.0]));
        file.extend(size);
        file.extend(numbers(&[-45.0, -60.0, 15.0, 30.0]));
        file.extend(numbers(&vec![2.0; points * 3]));
        file
    }

    #[test]
    fn stances_and_weapons_have_numbers() {
        let stances = Stances::read(&file([2, 3], 6)).unwrap();
        let body = stances.body(SNEAKS).unwrap();
        assert_eq!([body.head, body.torso, body.aim].map(|joint| joint.translation.x), [1.0, 4.0, 7.0]);
        assert_eq!(stances.body(Stance { is_sighted: false, ..SNEAKS }), None);
        let grid = stances.shot(SNEAKS, HOLD).unwrap().grid.as_ref().unwrap();
        assert_eq!((grid.size, grid.start, grid.step), ([2, 3], [-45.0, -60.0], [15.0, 30.0]));
        assert_eq!(grid.joints.len(), 6);
        assert_eq!(stances.shot(SNEAKS, Hold { place: 0, ..HOLD }), None);
    }

    #[test]
    fn a_grid_has_more_than_one_place() {
        for (size, points) in [([1, 1], 1), ([0, 5], 0)] {
            let stances = Stances::read(&file(size, points)).unwrap();
            assert_eq!(stances.shot(SNEAKS, HOLD).unwrap().grid, None);
        }
        assert!(Stances::read(&file([2, 3], 5)).is_err());
        assert!(Stances::read(&file([0xff, 0xff], 1)).is_err());
    }

    #[test]
    fn the_size_of_somebody_does_not_change_the_weapon() {
        let joint =
            Joint { translation: Vec3::new(0.0, 0.0, 100.0), rotation: Quat::from_rotation_z(0.5_f32.asin() * 3.0) };
        assert_eq!(joint.point(2.0, Vec3::ZERO), Vec3::new(0.0, 0.0, 200.0));
        assert!(joint.point(2.0, Vec3::X).abs_diff_eq(Vec3::new(0.0, 1.0, 200.0), 1e-5));
        let without_rotation = Joint { rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), ..joint };
        assert_eq!(without_rotation.point(1.0, Vec3::X), Vec3::new(1.0, 0.0, 100.0));
    }
}
