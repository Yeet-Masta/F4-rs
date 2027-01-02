//! What saves say about bodies: where they are, and how those move that had not come to rest.

use bitflags::bitflags;
use f4_core::{
    maths::{AngleOrder, Transform, rotation::from_angles},
    name::Name,
};
use f4_formats::Result;
use f4_physics::{BodyKey, Change, METER, Motion, Pose, Velocity};
use f4_save::{FormNumbers, Reader, Writer, reference::Block};
use glam::{Mat3, Quat, Vec3};

use super::{Bodies, BodyWorld, TieFlags, Times};

/// The bodies of a thing as a save has them.
///
/// They are in the order of the objects in its mesh. Nothing says which mesh that was: if it has another number of
/// bodies by now, nobody knows which is which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedBodies {
    /// How somebody leans who walks, in radians: to the front and to the side.
    pub lean: Option<[f32; 2]>,
    /// The bodies.
    pub bodies: Vec<SavedBody>,
    /// How many of the bodies, which are the last ones, belong to limbs that came off.
    pub severed: usize,
}

/// A body as a save has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedBody {
    /// Where it is in the world. An [animated](BodyState::ANIMATED) object is there as seen from what it hangs on.
    /// Without this, it is where the thing itself is.
    pub pose: Option<Pose>,
    /// More about it. Nothing if all bodies of the thing either moved or rested, and none of them has any of these.
    pub state: Option<BodyState>,
    /// How it moves, if it had not come to rest.
    ///
    /// The spin has the scale of lengths, too, as if it was a velocity: [`METER`] times the angle of each second.
    pub velocity: Option<Velocity>,
}

bitflags! {
    /// What a save says about a body.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct BodyState: u8 {
        /// It had not come to rest, and has a [velocity](SavedBody::velocity).
        const AWAKE = 1;
        /// Only the game moves it.
        const KEYFRAMED = 1 << 1;
        /// An animation moves its object, which the body follows.
        const ANIMATED = 1 << 2;
        /// The object and the body [follow](TieFlags::FOLLOWS) each other.
        const FOLLOWS = 1 << 3;

        const _ = !0;
    }
}

bitflags! {
    /// What comes first.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Head: u8 {
        /// No body had come to rest.
        const ALL_AWAKE = 1;
        /// The first body is that of the whole thing, and so has no place of its own here.
        const FIRST_IS_ALL = 1 << 1;
        /// Each body has a [`BodyState`].
        const HAS_STATES = 1 << 2;
        const HAS_LEAN = 1 << 4;
        const HAS_SEVERED = 1 << 5;

        const _ = !0;
    }
}

/// Whose bodies come back from a save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Owner {
    /// A thing, or somebody who is dead or cannot move. All that can fall does.
    #[default]
    Thing,
    /// Somebody who walks around, whose animations move the bodies.
    Somebody,
}

impl SavedBodies {
    /// Reads what a save keeps for a thing that physics has moved. That is nothing if its mesh was not loaded.
    ///
    /// # Errors
    ///
    /// If it ends too early, or has more than it should.
    pub fn read(block: &Block) -> Result<Option<Self>> {
        if block.contents.is_empty() {
            return Ok(None);
        }
        // No form is named in here.
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&block.contents, &forms, block.layout);
        let head = Head::from_bits_retain(reader.read()?);
        let count = reader.count()?;
        let severed = if head.contains(Head::HAS_SEVERED) { reader.count()? as usize } else { 0 };
        let lean = if head.contains(Head::HAS_LEAN) { Some(reader.read()?) } else { None };
        let mut bodies = Vec::new();
        for index in 0..count {
            let is_all = index == 0 && head.contains(Head::FIRST_IS_ALL);
            let pose = if is_all { None } else { Some(read_pose(&mut reader)?) };
            let has_state = head.contains(Head::HAS_STATES);
            let state = if has_state { Some(BodyState::from_bits_retain(reader.read()?)) } else { None };
            let is_awake = state.map_or(head.contains(Head::ALL_AWAKE), |state| state.contains(BodyState::AWAKE));
            let velocity = if is_awake {
                let [linear, angular] = [reader.read::<[f32; 3]>()?, reader.read()?].map(Vec3::from_array);
                Some(Velocity { linear, angular })
            } else {
                None
            };
            bodies.push(SavedBody { pose, state, velocity });
        }
        reader.finish()?;
        Ok(Some(Self { lean, bodies, severed }))
    }

    /// Writes it as the game does, in the layout of a version.
    pub fn write(&self, layout: u8) -> Block {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        let has_states = self.bodies.iter().any(|body| body.state.is_some());
        let is_awake = |body: &SavedBody| body.velocity.is_some();
        let mut head = Head::empty();
        head.set(Head::ALL_AWAKE, !self.bodies.is_empty() && self.bodies.iter().all(is_awake));
        head.set(Head::FIRST_IS_ALL, self.bodies.first().is_some_and(|body| body.pose.is_none()));
        head.set(Head::HAS_STATES, has_states);
        head.set(Head::HAS_LEAN, self.lean.is_some());
        head.set(Head::HAS_SEVERED, self.severed > 0);
        writer.bytes([head.bits()]);
        writer.count(self.bodies.len() as u32);
        if self.severed > 0 {
            writer.count(self.severed as u32);
        }
        let numbers = |writer: &mut Writer, numbers: &[f32]| {
            numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        };
        if let Some(lean) = self.lean {
            numbers(&mut writer, &lean);
        }
        for (index, body) in self.bodies.iter().enumerate() {
            // Only the first one can do without a place.
            if let Some(Pose { position, rotation }) = body.pose.or((index > 0).then(Pose::default)) {
                numbers(&mut writer, &position.to_array());
                // The real part comes first.
                let [x, y, z, w] = rotation.to_array();
                numbers(&mut writer, &[w, x, y, z]);
            }
            if has_states {
                let mut state = body.state.unwrap_or_default();
                state.set(BodyState::AWAKE, is_awake(body));
                writer.bytes([state.bits()]);
            }
            if let Some(Velocity { linear, angular }) = body.velocity {
                numbers(&mut writer, &linear.to_array());
                numbers(&mut writer, &angular.to_array());
            }
        }
        Block { layout, contents: writer.finish() }
    }

    /// Lets what is saved go along when the thing is put somewhere else before it was loaded.
    ///
    /// Besides the way, it takes the angles by which the thing is turned. Like the original, this turns everything around
    /// the middle of the world and not around the thing.
    pub fn go_along(&mut self, way: Vec3, angles: Vec3) {
        let turn = from_angles(AngleOrder::Zxy, angles);
        for body in &mut self.bodies {
            let is_animated = body.state.is_some_and(|state| state.contains(BodyState::ANIMATED));
            if let Some(pose) = body.pose.as_mut().filter(|_| !is_animated) {
                pose.position = turn * pose.position + way;
                pose.rotation = Quat::from_mat3(&turn) * pose.rotation;
            }
        }
    }
}

fn read_pose(reader: &mut Reader) -> Result<Pose> {
    let position = Vec3::from_array(reader.read()?);
    let [w, x, y, z] = reader.read()?;
    Ok(Pose { position, rotation: Quat::from_xyzw(x, y, z, w) })
}

/// Another number of bodies in a save than there are. This happens if somebody has another mesh by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the save has {saved} bodies, and there are {now}")]
pub struct OtherBodies {
    /// How many the save has.
    pub saved: usize,
    /// How many there are.
    pub now: usize,
}

impl Bodies {
    /// What a save needs to know about the bodies.
    pub fn saved(&self, physics: &dyn BodyWorld, lean: Option<[f32; 2]>) -> SavedBodies {
        let (parts, severed) = self.in_saves(physics);
        let states = parts.iter().filter_map(|&(part, body)| Some((part, body, physics.body(body)?)));
        let states: Vec<_> = states.collect();
        let is_special =
            |part: usize, motion| motion == Motion::Keyframed || self.parts[part].flags().contains(TieFlags::ANIMATED);
        let count_awake = states.iter().filter(|(.., state)| state.is_awake).count();
        let has_states = (1..states.len()).contains(&count_awake)
            || states.iter().any(|&(part, _, state)| is_special(part, state.motion));
        let bodies = states.iter().map(|&(part, _, state)| {
            let flags = self.parts[part].flags();
            let is_animated = flags.contains(TieFlags::ANIMATED);
            let Transform { rotation, translation, .. } = *self.parts[part].place();
            let own = Pose { position: translation, rotation: Quat::from_mat3(&rotation) };
            let mut saved = BodyState::empty();
            saved.set(BodyState::AWAKE, state.is_awake);
            saved.set(BodyState::KEYFRAMED, state.motion == Motion::Keyframed);
            saved.set(BodyState::ANIMATED, is_animated);
            saved.set(BodyState::FOLLOWS, flags.contains(TieFlags::FOLLOWS));
            let Velocity { linear, angular } = state.velocity;
            SavedBody {
                pose: (part != 0).then_some(if is_animated { own } else { state.pose }),
                state: has_states.then_some(saved),
                velocity: state.is_awake.then_some(Velocity { linear, angular: angular * METER }),
            }
        });
        SavedBodies { lean, bodies: bodies.collect(), severed }
    }

    /// Puts the bodies to where a save has them, after they have [entered](Self::enter) the world. `home` is where the
    /// thing itself is.
    ///
    /// If limbs have come off that are not in the mesh yet, it returns their bodies, for when they are. Somebody who
    /// walks around has bodies that only the game moves, whatever the save says.
    ///
    /// # Errors
    ///
    /// If there are not as many bodies as in the save. They stay where they are then.
    pub fn restore(
        &mut self,
        physics: &mut dyn BodyWorld,
        saved: &SavedBodies,
        home: Pose,
        owner: Owner,
    ) -> Result<Vec<SavedBody>, OtherBodies> {
        let (parts, severed) = self.in_saves(physics);
        let motion = match owner {
            Owner::Thing => Motion::Dynamic,
            Owner::Somebody => Motion::Keyframed,
        };
        for (index, &(part, _)) in parts.iter().enumerate() {
            // What came off somebody lies around in any case.
            let has_come_off = index >= parts.len() - severed;
            self.set_motion(physics, part, if has_come_off { Motion::Dynamic } else { motion });
            self.set_flag(part, TieFlags::JUMPS, true);
        }
        self.update(physics, Times::default());

        let missing = if severed == 0 { saved.severed.min(saved.bodies.len()) } else { 0 };
        let (known, limbs) = saved.bodies.split_at(saved.bodies.len() - missing);
        if known.len() != parts.len() {
            return Err(OtherBodies { saved: saved.bodies.len(), now: parts.len() });
        }
        let places: Vec<_> = parts.iter().map(|&(part, _)| self.parts[part].flags()).collect();
        for (&(part, body), known) in parts.iter().zip(known) {
            self.set_flag(part, TieFlags::JUMPS, false);
            self.restore_body(physics, part, body, known, home);
        }
        self.update(physics, Times::default());
        for ((&(part, body), known), flags) in parts.iter().zip(known).zip(places) {
            if let Some(Velocity { linear, angular }) = known.velocity {
                physics.change(body, Change::Velocity(Velocity { linear, angular: angular / METER }));
            }
            self.set_flag(part, TieFlags::MOVES_PLACE, flags.contains(TieFlags::MOVES_PLACE));
            let state = known.state.unwrap_or_default();
            if flags.contains(TieFlags::ANIMATED) && !state.contains(BodyState::FOLLOWS) {
                self.put_apart(physics, part);
            }
        }
        Ok(limbs.to_vec())
    }

    fn restore_body(&mut self, physics: &mut dyn BodyWorld, part: usize, body: BodyKey, saved: &SavedBody, home: Pose) {
        /// What is farther away from the thing itself cannot belong to it: five cells.
        const FARTHEST: f32 = 5.0 * 4096.0;

        let Pose { position, rotation } = saved.pose.unwrap_or(home);
        let is_rotation = rotation.is_finite() && (rotation.length_squared() - 1.0).abs() < 0.001;
        let rotation = if is_rotation { rotation.normalize() } else { Quat::IDENTITY };
        let state = saved.state.unwrap_or_default();
        if state.contains(BodyState::KEYFRAMED) {
            self.set_motion(physics, part, Motion::Keyframed);
        }
        if state.contains(BodyState::ANIMATED) {
            let place = &mut self.parts[part].place;
            place.translation = if position.is_finite() { position } else { Vec3::ZERO };
            place.rotation = Mat3::from_quat(rotation);
            self.put_apart(physics, part);
            if state.contains(BodyState::FOLLOWS) {
                self.set_flag(part, TieFlags::FOLLOWS, true);
            }
            return;
        }
        let position = if position.is_finite() { position } else { home.position };
        if position.distance_squared(home.position) < FARTHEST * FARTHEST {
            physics.change(body, Change::Pose(Pose { position, rotation }));
            // Its object is there for good, and not only until the next update.
            self.set_flag(part, TieFlags::MOVES_PLACE, true);
        }
    }

    fn set_flag(&mut self, part: usize, flag: TieFlags, is_set: bool) {
        self.parts[part].flags_mut().into_iter().for_each(|flags| flags.set(flag, is_set));
    }

    /// The objects with bodies in the order of a save, and how many of them, the last ones, belong to limbs that came
    /// off.
    fn in_saves(&self, physics: &dyn BodyWorld) -> (Vec<(usize, BodyKey)>, usize) {
        /// What limbs that came off hang on.
        const LIMBS: &str = "Severed Limbs";

        let limbs = self.find(Name::new(LIMBS)).map_or(0..0, |limbs| self.below(limbs));
        let tied = |part: usize| Some((part, self.body(physics, part)?));
        let (severed, mut parts): (Vec<_>, Vec<_>) =
            (0..self.parts.len()).filter_map(tied).partition(|(part, _)| limbs.contains(part));
        let count = severed.len();
        parts.extend(severed);
        (parts, count)
    }
}
