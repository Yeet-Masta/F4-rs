//! A walk by a list of keys, without a window.
//!
//! It is for looking at pictures of a walk and for measuring it, where nobody can press keys. Each line of the list is
//! one of these, and what comes after a `#` does not count:
//!
//! ```text
//! hold 2.5 W Shift     lets time go on for some seconds while these keys are down, or none
//! look 90 0            turns the eyes to a direction, in degrees: clockwise from north, and down
//! mouse 100 -20        moves the mouse to the right and down
//! picture street       writes street.bmp of what one sees then
//! type getcurrenttime  types a line into the console, and says what that prints
//! ```

use std::{fs, io::Write, path::Path, thread, time::Duration};

use anyhow::{Context, Result, bail};
use f4_game::{Game, Picture, Screen};
use f4_platform::input::{
    Hardware, buttons::Button, gamepad::State, keyboard::Keyboard, mouse::Mouse, rumble::Strength,
};
use wgpu::{CommandEncoderDescriptor, PollType, Texture};

use super::{
    card::{self, Card},
    costs::{Costs, Measured},
    viewer::Viewer,
};

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Time goes on for some seconds while keys are down.
    Hold(f32, Vec<Button>),
    /// The eyes turn to a direction, in degrees.
    Look([f32; 2]),
    /// The mouse moves, to the right and down.
    Mouse([i32; 2]),
    /// A picture is written, with this name.
    Picture(String),
    /// A line is typed into the console.
    Type(String),
}

/// Reads a list of keys.
pub fn read(list: &str) -> Result<Vec<Step>> {
    let lines = list.lines().zip(1..).map(|(line, number)| {
        let words: Vec<_> = line.split('#').next().unwrap_or_default().split_whitespace().collect();
        step(&words).with_context(|| format!("line {number} of the list of keys"))
    });
    lines.filter_map(Result::transpose).collect()
}

/// The step in the words of a line, if it has any.
fn step(words: &[&str]) -> Result<Option<Step>> {
    Ok(Some(match *words {
        [] => return Ok(None),
        ["hold", seconds, ref keys @ ..] => {
            Step::Hold(seconds.parse()?, keys.iter().map(|key| button(key)).collect::<Result<_>>()?)
        }
        ["look", heading, pitch] => Step::Look([heading.parse()?, pitch.parse()?]),
        ["mouse", right, down] => Step::Mouse([right.parse()?, down.parse()?]),
        ["picture", name] => Step::Picture(name.to_owned()),
        ["type", _, ..] => Step::Type(words[1..].join(" ")),
        [what, ..] => bail!("{what} is not hold, look, mouse, picture or type with what belongs to it"),
    }))
}

/// The key with a name. Letters and digits are their own.
pub fn button(name: &str) -> Result<Button> {
    Ok(Button(match name.as_bytes() {
        &[letter @ (b'A'..=b'Z' | b'0'..=b'9')] => letter.into(),
        b"Space" => 0x20,
        b"Escape" => 0x1b,
        b"Shift" => 0xa0,
        b"Ctrl" => 0xa2,
        _ => bail!("there is no key {name}"),
    }))
}

/// Keys and a mouse that do what a list says.
#[derive(Debug, Default)]
pub struct Keys {
    down: Vec<Button>,
    moved: [i32; 2],
}

impl Keys {
    /// These keys are down all the time.
    #[cfg(test)]
    pub fn with(down: Vec<Button>) -> Self {
        Self { down, ..Self::default() }
    }
}

impl Hardware for Keys {
    fn read(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) -> Option<State> {
        const KEYS: i32 = 256;
        (0..KEYS).map(Button).for_each(|key| keyboard.set(key, self.down.contains(&key)));
        mouse.move_by(std::mem::take(&mut self.moved));
        None
    }

    fn shake(&mut self, _: Strength) {}

    fn shine(&mut self, _: Option<[u32; 3]>) {}
}

/// Draws pictures that nobody sees, unless they are asked for.
pub struct Windowless<'v, 'scope, 'env, 'a: 'scope> {
    pub viewer: &'v mut Viewer<'scope, 'env, 'a>,
    pub card: &'a Card,
    /// The last picture.
    last: Option<Texture>,
    has_arrived: bool,
    /// How long the processor had worked when the last picture went to the graphics card.
    processor: Duration,
    frame: Measured,
}

impl<'v, 'scope, 'env, 'a: 'scope> Windowless<'v, 'scope, 'env, 'a> {
    /// Nothing is drawn yet.
    pub fn new(viewer: &'v mut Viewer<'scope, 'env, 'a>, card: &'a Card) -> Self {
        let (processor, frame) = (Duration::ZERO, Measured::begin());
        Self { viewer, card, last: None, has_arrived: false, processor, frame }
    }

    /// The last picture.
    pub fn read(&self) -> Result<card::Picture> {
        let last = self.last.as_ref().context("there is no picture yet")?;
        let commands = self.card.device.create_command_encoder(&CommandEncoderDescriptor::default());
        card::Picture::read(&self.card.device, &self.card.queue, commands, last)
    }

    /// Writes the last picture into a `.bmp` file.
    pub fn write(&self, file: &Path) -> Result<()> {
        fs::write(file, self.read()?.bitmap()).with_context(|| format!("cannot write {}", file.display()))
    }
}

impl Screen for Windowless<'_, '_, '_, '_> {
    type Error = anyhow::Error;

    fn show(&mut self, picture: &Picture<'_>) -> Result<()> {
        let (commands, image) = self.viewer.draw(picture)?;
        self.card.queue.submit([commands.finish()]);
        self.processor = self.frame.so_far();
        self.card.device.poll(PollType::wait_indefinitely())?;
        (self.last, self.has_arrived) = (Some(image), picture.has_arrived);
        Ok(())
    }
}

/// Does what a list says, with a fixed number of frames for each second and as fast as somebody would play. Says how
/// long they took. Pictures go into a folder.
pub fn follow(
    out: &mut impl Write,
    steps: &[Step],
    game: &mut Game,
    screen: &mut Windowless<'_, '_, '_, '_>,
    pictures: &Path,
) -> Result<Costs> {
    const FRAMES: f32 = 60.0;
    let (mut keys, mut costs) = (Keys::default(), Costs::default());
    for step in steps {
        match step {
            Step::Hold(seconds, down) => {
                keys.down.clone_from(down);
                for _ in 0..(seconds * FRAMES).round() as usize {
                    screen.frame = Measured::begin();
                    game.frame(1.0 / FRAMES, &mut keys, screen)?;
                    let whole = screen.frame.so_far();
                    costs.add(screen.processor, whole, screen.has_arrived);
                    thread::sleep(Duration::from_secs_f32(1.0 / FRAMES).saturating_sub(whole));
                }
            }
            Step::Look([heading, pitch]) => {
                (game.viewpoint.heading, game.viewpoint.pitch) = (heading.to_radians(), pitch.to_radians());
            }
            Step::Mouse(moved) => keys.moved = *moved,
            Step::Type(line) => {
                for line in game.type_line(line) {
                    writeln!(out, "{line}")?;
                }
            }
            Step::Picture(name) => screen.write(&pictures.join(format!("{name}.bmp")))?,
        }
    }
    Ok(costs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_say_what_to_do() {
        let list = "# Over the bridge\nhold 2.5 W Shift  # and run\n\nlook 90 -5.5\nmouse -3 4\npicture bridge\nhold 1\ntype  player.getpos x # where";
        let steps = [
            Step::Hold(2.5, vec![Button(0x57), Button(0xa0)]),
            Step::Look([90.0, -5.5]),
            Step::Mouse([-3, 4]),
            Step::Picture("bridge".to_owned()),
            Step::Hold(1.0, Vec::new()),
            Step::Type("player.getpos x".to_owned()),
        ];
        assert_eq!(read(list).unwrap(), steps);
        for (wrong, problem) in [
            ("hold 1\nhold 1 F99", "there is no key F99"),
            ("hold 1\nhold", "hold is not hold, look, mouse, picture or type with what belongs to it"),
            ("hold 1\nlook up 1", "invalid float literal"),
        ] {
            let error = read(wrong).unwrap_err();
            assert_eq!(
                (error.to_string(), error.root_cause().to_string()),
                ("line 2 of the list of keys".to_owned(), problem.to_owned())
            );
        }
    }
}
