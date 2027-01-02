//! `f4 view` and `f4 walk`: draw a cell.

mod camera;
mod canvas;
mod card;
mod cells;
mod clouds;
mod costs;
mod draw;
mod far;
mod figure;
mod hands;
mod hidden;
mod joined;
mod lamps;
mod library;
mod limbs;
mod load;
mod marks;
mod mover;
mod people;
mod player;
mod scene;
mod script;
mod shelf;
mod sky;
#[cfg(test)]
mod tests;
mod viewer;
mod waters;
mod window;

use std::{fs, io::Write, path::Path, sync::Arc, thread, time::SystemTime};

use anyhow::{Context, Result};
use f4_core::{name::Name, random::Random};
use f4_formats::shader::read_shaders;
use f4_forms::{
    Link,
    cell::Cell,
    form::{Form, FormId},
    inheritance::People,
};
use f4_game::{Game as Running, SavedGame, Sources, Typing, Viewpoint};
use f4_gameplay::Engine;
use f4_platform::{input::hardware::Devices, settings::current::CurrentSettings};
use f4_scene::cell;
use f4_world::cells::{CellRecords, Place, PlacedThing, square_at};
use glam::Vec2;
use wgpu::InstanceDescriptor;
use winit::event_loop::EventLoop;

use self::{
    card::Card,
    load::{Game, WindowSettings},
    mover::Mover,
    script::{Keys, Windowless},
    viewer::{Tools, Viewer},
    window::Walk,
};

pub use self::{limbs::Lost, load::Options};

/// The hour if nobody asks for another one.
const NOON: f32 = 12.0;

/// What one wants to see.
pub struct Wish<'a> {
    /// Where the game and the files of the player are, as far as somebody says so.
    pub options: Options,
    /// Where the game begins.
    pub start: Start<'a>,
    /// The place of the camera and then, in degrees, where it looks: clockwise from north, and down. Else it is where
    /// visitors stand, or where the player was when they saved.
    pub from: Option<[f32; 5]>,
    /// Hours since midnight, or else noon or the time of the save. Only what is outside changes with it.
    pub hour: Option<f32>,
    /// Somebody who stands before the camera.
    pub guest: Option<Guest<'a>>,
    /// The name of an impact whose marks are to be seen where the camera looks.
    pub hits: Option<&'a str>,
}

/// Where a game begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start<'a> {
    /// In a cell with this name or number.
    Cell(&'a str),
    /// Where the player was when this file was saved.
    Save(&'a Path),
}

/// Somebody or something that moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guest<'a> {
    /// The name or number of a person, a race, or a thing with a behavior of its own such as a door.
    pub who: &'a str,
    /// The name of an animation, which can have folders before it.
    pub animation: &'a str,
    /// How long it has played in a picture, in seconds.
    pub seconds: f32,
    /// A limb that they have lost.
    pub lost: Option<Lost<'a>>,
}

/// The form with a name or a number.
fn find(game: &Game, form: &str) -> Option<FormId> {
    game.forms.named(Name::new(form)).or_else(|| u32::from_str_radix(form, 16).ok().map(FormId))
}

impl Wish<'_> {
    /// Begins a game in which the player is at this place. Writes what is missing for it.
    fn begin(&self, out: &mut impl Write, game: &Game) -> Result<Running> {
        let settings = CurrentSettings::new(game.installed.settings.clone());
        let controls = hands::controls(out, &game.installed)?;
        let (forms, files) = (Arc::clone(&game.forms), Arc::clone(&game.installed.files));
        let sources = Sources { forms, records: Arc::new(game.records()?), files };
        let mut running = Running::new(sources, settings, controls);
        let folder = game.installed.folder();
        let program = folder.join("Fallout4.exe");
        let typing = fs::read(&program).map_err(anyhow::Error::from);
        match typing.and_then(|program| Ok(Typing::new(&program, folder)?)) {
            Ok(typing) => running.typing = Some(typing),
            Err(problem) => writeln!(out, "no console: {}: {problem}", program.display())?,
        }
        let from = self.from.map(|[x, y, z, heading, pitch]| Viewpoint {
            place: [x, y, z].into(),
            heading: heading.to_radians(),
            pitch: pitch.to_radians(),
        });
        match self.start {
            Start::Cell(cell) => {
                running.engine.calendar.hour = self.hour.unwrap_or(NOON);
                begin_in_cell(&mut running, find_cell(game, cell)?, from)?;
            }
            Start::Save(file) => {
                let about = || file.display().to_string();
                let saved = SavedGame::read(&fs::read(file).with_context(about)?, &game.installed.order);
                running.go_on_from(saved.with_context(about)?).with_context(about)?;
                running.put(from.unwrap_or(running.viewpoint));
                running.engine.calendar.hour = self.hour.unwrap_or(running.engine.calendar.hour);
            }
        }
        if let Some(impact) = self.hits {
            let view = camera::camera(&running.viewpoint.eye(), running.camera.width(), SIZE);
            marks::hit(&mut running, &view, impact)?;
        }
        writeln!(out, "seen from {}", where_and_when(&running))?;
        Ok(running)
    }
}

fn find_cell<'a>(game: &'a Game, name: &str) -> Result<&'a Form<Cell>> {
    let cell = find(game, name).and_then(|id| game.forms.cells.get(id));
    cell.with_context(|| format!("there is no cell {name}"))
}

/// Brings the player into a cell: to a place in it, or where visitors stand.
fn begin_in_cell(running: &mut Running, cell: &Form<Cell>, from: Option<Viewpoint>) -> Result<()> {
    let middle = cell.data.position().map_or(Vec2::ZERO, |at| (at.map(|at| at as f32 + 0.5)).into()) * Cell::SIZE;
    let place = match cell.data.world {
        Some(world) if !cell.data.is_room() => Place::Square(world, square_at(middle)),
        _ => Place::Room(Link::new(cell.id)),
    };
    let viewpoint = match from {
        Some(viewpoint) => viewpoint,
        None => {
            running.go_to(place, Viewpoint { place: middle.extend(0.0), ..Viewpoint::default() });
            start(running, place).context("the cell is empty")?
        }
    };
    running.go_to(place, viewpoint);
    // A picture of a place is the same each time.
    running.begin_with_usual_weather();
    Ok(())
}

/// Where visitors of a cell stand that is loaded.
fn start(running: &Running, place: Place) -> Option<Viewpoint> {
    let cells = &running.engine.cells;
    // What is always there outside belongs to the world as a whole and not to this cell.
    let is_own =
        |thing: &PlacedThing| matches!(place, Place::Room(_)) || thing.flags() & CellRecords::IS_ALWAYS_THERE == 0;
    let things = cells.contents(place).iter().filter_map(|&key| match &**cells.record(key)? {
        thing @ PlacedThing::Object(form) if is_own(thing) => Some((**form).clone()),
        _ => None,
    });
    let (place, angle) = cell::start(&things.collect::<Vec<_>>())?;
    Some(Viewpoint::standing(place, angle))
}

/// How large pictures are that nobody sees in a window.
const SIZE: [u32; 2] = [1280, 720];

/// Draws a cell into a `.bmp` file.
pub fn picture(out: &mut impl Write, wish: &Wish<'_>, file: &Path) -> Result<()> {
    without_window(out, wish, |out, _, screen| {
        screen.write(file)?;
        screen.viewer.report(out)
    })
}

/// A walk without a window: what to do, and where pictures of it go.
pub struct Script<'a> {
    /// The file with the list of keys.
    pub keys: &'a Path,
    /// The folder for pictures.
    pub pictures: &'a Path,
}

/// Walks through cells by a list of keys, without a window, and says how long the pictures took.
pub fn follow(out: &mut impl Write, wish: &Wish<'_>, script: &Script<'_>) -> Result<()> {
    let list = fs::read_to_string(script.keys).with_context(|| script.keys.display().to_string())?;
    let steps = script::read(&list)?;
    without_window(out, wish, |out, running, screen| {
        let costs = script::follow(out, &steps, running, screen, script.pictures)?;
        writeln!(out, "{costs}")?;
        screen.viewer.report(out)?;
        farewell(out, running)
    })
}

/// Writes where a walk ended, and what was not there to walk on.
fn farewell(out: &mut impl Write, running: &Running) -> Result<()> {
    running.solids.problems.iter().try_for_each(|problem| writeln!(out, "  cannot read {problem}"))?;
    if let Err(problem) = &running.body {
        writeln!(out, "  one cannot see the player: {problem}")?;
    }
    Ok(writeln!(out, "left at {}", where_and_when(running))?)
}

/// Where the player is, what time it is, and the name of the weather.
fn where_and_when(running: &Running) -> String {
    let Engine { calendar, weather, forms, .. } = &running.engine;
    let weather = weather.weather.and_then(|weather| forms.get(weather)?.name);
    let weather = weather.map_or_else(|| "no weather".to_owned(), |name| name.to_string());
    format!("{} at {:.1} hours, {weather}", running.viewpoint, calendar.hour)
}

/// Begins a game without a window, draws its first picture, and does something with both.
fn without_window<W: Write, R>(
    out: &mut W,
    wish: &Wish<'_>,
    action: impl FnOnce(&mut W, &mut Running, &mut Windowless<'_, '_, '_, '_>) -> Result<R>,
) -> Result<R> {
    let game = load(out, &wish.options)?;
    let mut running = wish.begin(out, &game)?;
    let card = Card::new(InstanceDescriptor::new_without_display_handle())?;
    let guest = wish.guest.as_ref();
    let guest = guest.map(|guest| Mover::new(out, &game, &card, guest, &running.viewpoint)).transpose()?;
    let (people, package) = (people(&game), shaders(&game)?);
    let groups = read_shaders(&package)?;
    thread::scope(|scope| {
        let tools = Tools { game: &game, people: &people, card: &card, groups: &groups, guest };
        let mut viewer = Viewer::new(scope, tools, SIZE)?;
        let mut screen = Windowless::new(&mut viewer, &card);
        running.frame(0.0, &mut Keys::default(), &mut screen)?;
        action(out, &mut running, &mut screen)
    })
}

/// Opens a window in which one plays.
pub fn walk(out: &mut impl Write, wish: &Wish<'_>) -> Result<()> {
    let game = load(out, &wish.options)?;
    let mut running = wish.begin(out, &game)?;
    // Each walk has another weather.
    let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |time| time.subsec_nanos());
    running.day.dice = Random::new(seed);
    let events = EventLoop::new()?;
    let card = Card::new(InstanceDescriptor::new_with_display_handle(Box::new(events.owned_display_handle())))?;
    let guest = wish.guest.as_ref();
    let guest = guest.map(|guest| Mover::new(out, &game, &card, guest, &running.viewpoint)).transpose()?;
    let (people, package) = (people(&game), shaders(&game)?);
    let groups = read_shaders(&package)?;
    let (devices, problem) = Devices::with_gamepads();
    if let Some(problem) = problem {
        writeln!(out, "{problem}")?;
    }
    out.flush()?;
    let window = game.installed.settings.group::<WindowSettings>();
    thread::scope(|scope| {
        let tools = Tools { game: &game, people: &people, card: &card, groups: &groups, guest };
        // The window says how large it is when it opens.
        let viewer = Viewer::new(scope, tools, [1; 2])?;
        let mut walk = Walk::new(&card, running, viewer, (window, devices));
        events.run_app(&mut walk)?;
        walk.finish(out)
    })
}

/// All people as they are when a game starts.
fn people(game: &Game) -> People<'_> {
    const FIRST_LEVEL: u16 = 1;
    People::new(&game.forms, FIRST_LEVEL, game.installed.settings.group())
}

/// Loads the game, and writes what was left out.
fn load(out: &mut impl Write, options: &Options) -> Result<Game> {
    let game = Game::load(options)?;
    game.installed.problems.iter().try_for_each(|problem| writeln!(out, "problem: {problem}"))?;
    Ok(game)
}

/// The shaders of the game.
fn shaders(game: &Game) -> Result<Vec<u8>> {
    game.installed.files.read(r"ShadersFX\Shaders011.fxp").context("cannot read the shaders")
}
