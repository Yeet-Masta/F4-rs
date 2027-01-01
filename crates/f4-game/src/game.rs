//! The game and its frames.

use f4_gameplay::Engine;
use f4_script::Natives;
use f4_ui::Menus;

use crate::stage::{Pace, Stage};

/// The running game.
///
/// Every part of it is a field, here or in [`Engine`], and nothing of it is global. What a part needs of another is
/// given to it when it is called.
///
/// Players of Flash movies may be bound to one thread, and with them is the game. Jobs borrow single fields, which are
/// not.
#[derive(Default)]
pub struct Game {
    /// Everything that scripts and menus can work on.
    pub engine: Engine,
    /// The functions that scripts can call. Extenders add theirs before the first frame.
    pub natives: Natives<Engine>,
    /// The menus that can be opened.
    pub menus: Menus<Engine>,
    /// Whether time goes on in the world.
    pub pace: Pace,
}

impl Game {
    /// Lets one frame pass, which takes this many seconds.
    pub fn frame(&mut self, seconds: f32) {
        // A menu that opens now stops the next frame, as in the original.
        let pace = self.pace;
        for stage in Stage::ORDER.into_iter().filter(|stage| stage.runs(pace)) {
            self.run(stage, seconds);
        }
    }

    fn run(&mut self, stage: Stage, seconds: f32) {
        let engine = &mut self.engine;
        match stage {
            Stage::Begin => engine.physics_events.clear(),
            // How a frame is divided into steps comes with the engine for physics.
            Stage::Physics => {
                if let Some(physics) = &mut engine.physics {
                    physics.step(seconds, &mut engine.physics_events);
                }
            }
            // What they call does not exist yet.
            Stage::Controls
            | Stage::Actors
            | Stage::Menus
            | Stage::Minds
            | Stage::Senses
            | Stage::Plans
            | Stage::Scripts
            | Stage::Placement
            | Stage::Streaming
            | Stage::Surroundings
            | Stage::Effects
            | Stage::Picture => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_physics::{BodyKey, Event};

    use super::Game;
    use crate::stage::Pace;

    #[test]
    fn a_frame_forgets_what_happened_in_the_last_one() {
        for pace in [Pace::Running, Pace::Paused] {
            let mut game = Game { pace, ..Game::default() };
            game.engine.physics_events.push(Event::Broke { body: BodyKey::default() });
            game.frame(0.1);
            assert!(game.engine.physics_events.is_empty());
        }
    }
}
