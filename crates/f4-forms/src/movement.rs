//! How fast actors move.

pub mod names;

use f4_formats::plugin::Tag;

use crate::{FormType, record::Field};

/// Speeds for left, right, forward, back, pitch, roll and yaw, each when standing, walking, running and sprinting.
pub type Speeds = [[f32; 4]; 7];

/// How fast an actor moves in some state, such as sneaking.
#[derive(Clone, Debug, PartialEq)]
pub struct MovementType {
    /// The name that animations use.
    pub name: String,
    /// The highest speeds.
    pub speeds: Speeds,
    /// How high above the ground it is.
    pub float_height: f32,
    /// How strongly it turns when it flies.
    pub flight_angle_gain: f32,
}

impl Default for MovementType {
    fn default() -> Self {
        Self { name: String::new(), speeds: [[0.0; 4]; 7], float_height: 0.0, flight_angle_gain: 0.1 }
    }
}

/// Reads speeds. Older versions have fewer, from which the others follow.
pub(crate) fn read_speeds(field: &mut Field<'_>) -> Speeds {
    let mut speeds = [[0.0; 4]; 7];
    if field.version >= 104 {
        speeds.as_flattened_mut().iter_mut().for_each(|speed| field.set(speed));
        return speeds;
    }

    // Walking and running speeds for each direction.
    let mut old = [[0.0; 2]; 7];
    let turns_are_alike = field.version < 60;
    let count = if turns_are_alike { 10 } else { 14 };
    old.as_flattened_mut()[..count].iter_mut().for_each(|speed| field.set(speed));
    // The rest has no use now.
    field.skip();
    if turns_are_alike {
        old[5] = old[4];
        old[6] = old[4];
    }
    for (direction, (speeds, [walk, run])) in speeds.iter_mut().zip(old).enumerate() {
        *speeds = if direction < 4 { [0.0, walk, run, 0.0] } else { [walk, walk, run, run] };
    }
    let [_, _, run, sprint] = &mut speeds[2];
    *sprint = *run * 1.75;
    speeds
}

impl FormType for MovementType {
    const TAG: Tag = Tag(*b"MOVT");

    // The original gives a form speeds only when another record replaces it, not when it makes it.
    fn again(&self) -> Self {
        const MOVE: [f32; 4] = [0.0, 100.0, 400.0, 700.0];
        const TURN: [f32; 4] = [std::f32::consts::PI; 4];
        Self { speeds: [MOVE, MOVE, MOVE, MOVE, TURN, TURN, TURN], ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MNAM" => self.name = field.text(),
            b"SPED" => self.speeds = read_speeds(field),
            b"JNAM" => field.set(&mut self.float_height),
            b"LNAM" => field.set(&mut self.flight_angle_gain),
            // The original ignores it.
            b"INAM" => field.skip(),
            _ => {}
        }
    }
}
