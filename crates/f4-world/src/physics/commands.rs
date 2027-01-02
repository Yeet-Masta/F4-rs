//! What others want of bodies while they may not change them.

use f4_physics::{BodyKey, Change, Engine, Physics, Pose, Velocity, engine::Waking};
use glam::Vec3;

/// Something that is done to a body later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Puts it somewhere.
    Put(Pose, Waking),
    /// Gives it another speed.
    Move(Velocity),
    /// Gives it another mass, or with 0 lets only the game move it.
    Weigh(f32),
    /// Puts it somewhere without turning it.
    Shift(Vec3, Waking),
    /// Gives it another size.
    Resize(f32),
}

/// What one of those who work side by side wants of bodies, until all of them are done.
///
/// So many can read the same bodies meanwhile. While bodies may be changed at once, nobody needs this.
#[derive(Clone, Debug, Default)]
pub struct Commands {
    all: Vec<(BodyKey, Command)>,
}

impl Command {
    /// Which ones come first, whenever they were given: a place, then a speed, a mass, a place without a rotation, and a
    /// size.
    fn turn(&self) -> u8 {
        match self {
            Self::Put(..) => 0,
            Self::Move(_) => 1,
            Self::Weigh(_) => 2,
            Self::Shift(..) => 3,
            Self::Resize(_) => 4,
        }
    }

    fn run(self, body: BodyKey, engine: &mut Engine) {
        match self {
            Self::Put(pose, waking) => engine.put_quietly(body, pose, waking),
            Self::Move(velocity) => engine.change(body, Change::Velocity(velocity)),
            Self::Weigh(kilograms) => engine.change(body, Change::Mass(kilograms)),
            Self::Shift(position, waking) => {
                let Some(state) = engine.body(body) else { return };
                engine.put_quietly(body, Pose { position, ..state.pose }, waking);
            }
            Self::Resize(size) => engine.change(body, Change::Scale(size)),
        }
    }
}

impl Commands {
    /// Remembers what is to be done to a body.
    pub fn give(&mut self, body: BodyKey, command: Command) {
        self.all.push((body, command));
    }

    /// Lets a body go somewhere so that it is there after some seconds and pushes what is in its way. Its speed is worked out
    /// now, from where it is before all other commands.
    pub fn lead(&mut self, engine: &Engine, body: BodyKey, pose: Pose, seconds: f32) {
        if let Some(velocity) = engine.velocity_to(body, pose, seconds) {
            self.give(body, Command::Move(velocity));
        }
    }

    /// Does what all of them want, one after the other in the order of `all`, and forgets it. So it makes no difference who
    /// was faster. Nothing happens to bodies that are gone by now.
    ///
    /// Of what one of them wants, all places come first, and then all speeds and so on. Commands of the same kind are in the
    /// order in which they were given.
    pub fn run(all: &mut [Self], engine: &mut Engine) {
        for commands in all {
            commands.all.sort_by_key(|(_, command)| command.turn());
            for (body, command) in commands.all.drain(..) {
                command.run(body, engine);
            }
        }
    }
}
