//! `f4 view` and `f4 walk`: draw a cell.

mod canvas;
mod card;
mod clouds;
mod draw;
mod far;
mod footing;
mod hands;
mod library;
mod load;
mod mover;
mod people;
mod scene;
mod sky;
mod viewpoint;
mod waters;
mod window;

use std::{collections::HashMap, f32::consts::PI, fs, io::Write, path::Path, thread};

use anyhow::{Context, Result};
use f4_core::name::Name;
use f4_formats::shader::read_shaders;
use f4_forms::{
    cell::Cell,
    form::{Form, FormId},
    inheritance::People,
};
use f4_gameplay::controls::fastest_turn;
use f4_platform::input::hardware::Devices;
use f4_render::{
    View,
    light::{Lamp, Lights},
};
use f4_scene::{cell, light, mesh, model::Appearance, water};
use glam::Vec2;
use wgpu::InstanceDescriptor;
use winit::event_loop::EventLoop;

use self::{
    canvas::{Canvas, Shot},
    card::Card,
    clouds::Clouds,
    draw::{Painter, Things},
    far::Far,
    footing::{Footing, Surroundings},
    hands::Hands,
    library::Library,
    load::{Game, WindowSettings},
    mover::Mover,
    scene::{Moment, Scene},
    viewpoint::Viewpoint,
    window::{Clock, Start, Walk},
};

pub use self::load::Options;

/// The hour if nobody asks for another one.
const NOON: f32 = 12.0;

/// What one wants to see.
pub struct Wish<'a> {
    /// Where the game and the files of the player are, as far as somebody says so.
    pub options: Options,
    /// The name or number of a cell.
    pub cell: &'a str,
    /// The place of the camera and then, in degrees, where it looks: clockwise from north, and down. Else it is where
    /// visitors stand.
    pub from: Option<[f32; 5]>,
    /// Hours since midnight, or else noon. Only what is outside changes with it.
    pub hour: Option<f32>,
    /// Somebody who stands before the camera.
    pub guest: Option<Guest<'a>>,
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
}

/// The form with a name or a number.
fn find(game: &Game, form: &str) -> Option<FormId> {
    game.forms.named(Name::new(form)).or_else(|| u32::from_str_radix(form, 16).ok().map(FormId))
}

impl Wish<'_> {
    fn cell<'a>(&self, game: &'a Game) -> Result<&'a Form<Cell>> {
        find(game, self.cell)
            .and_then(|id| game.forms.cells.get(id))
            .with_context(|| format!("there is no cell {}", self.cell))
    }

    fn viewpoint(&self, scene: &Scene<'_>) -> Result<Viewpoint> {
        /// How far the eyes of a person are above the ground, about.
        const HEIGHT: f32 = 120.0;
        if let Some([x, y, z, heading, pitch]) = self.from {
            return Ok(Viewpoint { place: [x, y, z].into(), heading: heading.to_radians(), pitch: pitch.to_radians() });
        }
        let (mut place, angle) = scene.start.context("the cell is empty")?;
        place.z += HEIGHT;
        Ok(Viewpoint { place, heading: angle.z, pitch: 0.0 })
    }
}

/// Draws a cell into a `.bmp` file.
pub fn picture(out: &mut impl Write, wish: &Wish<'_>, file: &Path) -> Result<()> {
    const SIZE: [u32; 2] = [1280, 720];
    let game = load(out, &wish.options)?;
    let scene = Scene::new(&game, wish.cell(&game)?)?;
    let viewpoint = wish.viewpoint(&scene)?;
    writeln!(out, "seen from {viewpoint}")?;
    let view = viewpoint.camera(SIZE);
    let card = Card::new(InstanceDescriptor::new_without_display_handle())?;
    let moment = scene.moment(wish.hour.unwrap_or(NOON))?;
    let (mut library, things, mut clouds, mut lights) = collect(out, &game, &scene, &card, &view)?;
    clouds.settle(view.position, moment.wind);
    (lights.sun, lights.ambient) = (moment.sun, moment.ambient);
    let guest = wish.guest.as_ref();
    let mover = guest.map(|guest| Mover::new(out, &game, &card, guest, &viewpoint)).transpose()?;

    let package = shaders(&library)?;
    let groups = read_shaders(&package)?;
    let mut canvas = Canvas::new(&card, &groups, SIZE)?;
    let ready = canvas.prepare(&mut library, &things);
    let colors = library.color_table(moment.image_space.colors.as_deref());
    let (seconds, passed) = (0.0, 0.0);
    let shot = Shot {
        view: &view,
        lights: &lights,
        moment: &moment,
        seconds,
        passed,
        clouds: &clouds,
        mover: mover.as_ref().map(|mover| &mover.things),
        colors: &colors,
    };
    let (commands, drawn) = thread::scope(|scope| {
        let mut far = scene.outside.as_ref().map(|outside| Far::new(scope, &game, outside, &card, &mut library));
        if let Some(far) = &mut far {
            canvas.go_on(&mut library, far, &view, None);
        }
        canvas.draw(&mut library, &things, &ready, far.as_mut(), &shot)
    })?;
    let drawn = card::Picture::read(&card.device, &card.queue, commands, &drawn)?;
    writeln!(out, "far away and grass: {:?}", canvas.count)?;
    library.report(out)?;
    fs::write(file, drawn.bitmap()).with_context(|| format!("cannot write {}", file.display()))
}

/// Opens a window in which one moves through a cell, while time goes on.
pub fn walk(out: &mut impl Write, wish: &Wish<'_>) -> Result<()> {
    let game = load(out, &wish.options)?;
    let scene = Scene::new(&game, wish.cell(&game)?)?;
    let viewpoint = wish.viewpoint(&scene)?;
    let events = EventLoop::new()?;
    let card = Card::new(InstanceDescriptor::new_with_display_handle(Box::new(events.owned_display_handle())))?;
    let (mut library, things, mut clouds, lights) = collect(out, &game, &scene, &card, &viewpoint.camera([1; 2]))?;
    let guest = wish.guest.as_ref();
    let mover = guest.map(|guest| Mover::new(out, &game, &card, guest, &viewpoint)).transpose()?;
    let package = shaders(&library)?;
    let groups = read_shaders(&package)?;
    let mut canvas = Canvas::new(&card, &groups, [1; 2])?;
    let ready = canvas.prepare(&mut library, &things);
    let surroundings = Surroundings::new(out, &game, &scene, |path| Some(library.model(path)?.file))?;
    library.report(out)?;
    let hands = Hands::load(out, &game.installed, fastest(&game))?;
    let (devices, problem) = Devices::with_gamepads();
    if let Some(problem) = problem {
        writeln!(out, "{problem}")?;
    }
    out.flush()?;
    let clock = Clock { hour: wish.hour.unwrap_or(NOON), scale: time_scale(&game), seconds: 0.0 };
    clouds.settle(viewpoint.place, scene.moment(clock.hour)?.wind);
    let window = game.installed.settings.group::<WindowSettings>();
    let footing = Footing::new(surroundings);
    thread::scope(|scope| {
        let far = scene.outside.as_ref().map(|outside| Far::new(scope, &game, outside, &card, &mut library));
        let start = Start { scene: &scene, clouds, mover, lights, viewpoint, clock, footing, window, devices, hands };
        let mut walk = Walk::new(&card, canvas, &mut library, (&things, &ready), far, start);
        events.run_app(&mut walk)?;
        walk.finish(out)
    })
}

/// The fastest that people can turn who stand, to the right and up, in radians per second.
fn fastest(game: &Game) -> Vec2 {
    /// What a way to move has that says nothing else.
    const USUAL: Vec2 = Vec2::splat(PI);
    let race = game.forms.named(Name::new("HumanRace")).and_then(|id| game.forms.races.get(id));
    let speeds = race.and_then(|race| {
        let walking = race.data.movements[0]?;
        let own = race.data.speeds.iter().find(|(movement, _)| *movement == Some(walking));
        Some(own.map_or(&game.forms.get(walking)?.data.speeds, |(_, speeds)| speeds))
    });
    speeds.map_or(USUAL, |speeds| fastest_turn(speeds, 0.0, false))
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

/// How many times faster days go by in a new game.
fn time_scale(game: &Game) -> f32 {
    /// As the game has it.
    const USUAL: f32 = 20.0;
    let global = game.forms.named(Name::new("TimeScale")).and_then(|id| game.forms.globals.get(id));
    global.map_or(USUAL, |global| global.data.value)
}

/// The shaders of the game.
fn shaders(library: &Library<'_>) -> Result<Vec<u8>> {
    library.files.read(r"ShadersFX\Shaders011.fxp").context("cannot read the shaders")
}

/// Everything that there is in a cell, and its lamps. They face the camera if they turn to one.
fn collect<'a>(
    out: &mut impl Write,
    game: &'a Game,
    scene: &Scene<'a>,
    card: &Card,
    camera: &View,
) -> Result<(Library<'a>, Things<'a>, Clouds, Lights)> {
    let mut painter = Painter::new(&game.installed.files, card);
    let Moment { sun, ambient, sky, .. } = scene.moment(NOON)?;
    let mut lights = Lights { sun, ambient, lamps: Vec::new(), masks: Vec::new() };
    let count = add_things(game, scene, camera, &mut painter, &mut lights);
    let heads = people::add_heads(game, scene, &mut painter)?;
    for (place, water) in &scene.waters {
        painter.add_water(water::SQUARE, place, Some(water));
    }
    for land in &scene.lands {
        for ground in &land.grounds {
            painter.add_land(&game.forms, ground, &land.place);
        }
    }
    if let Some(sky) = sky {
        painter.add_sky(&sky);
    }
    let (library, things, clouds) = painter.finish();
    writeln!(
        out,
        "{count} things, {heads} heads of people, {} lamps and {} particle systems",
        lights.lamps.len(),
        clouds.count()
    )?;
    Ok((library, things, clouds, lights))
}

/// Adds things with their lamps, and says how many of them there are to see.
fn add_things<'a>(
    game: &'a Game,
    scene: &Scene<'_>,
    camera: &View,
    painter: &mut Painter<'a>,
    lights: &mut Lights,
) -> usize {
    let things = &scene.things;
    let others: HashMap<FormId, &Form<_>> = things.iter().map(|thing| (thing.id, thing)).collect();
    let mut count = 0;
    for thing in things.iter().filter(|thing| cell::is_there(thing, &others)) {
        let place = cell::place(&thing.data);
        let look = Appearance::of(&thing.data, &game.forms);
        if let Some(look) = &look {
            painter.add(look, &place);
            let water = thing.data.base.and_then(|base| game.forms.activators.get(base.id)?.data.water);
            let water = water.and_then(|water| game.forms.get(water)).map(|water| &water.data);
            painter.add_water(look.path, &place, water);
            count += 1;
        }
        if let Some(lamp) = thing.data.base.and_then(|base| game.forms.lights.get(base.id)) {
            let mesh = look.and_then(|look| painter.mesh(look.path));
            let source = mesh.map_or(place, |mesh| mesh::lamp_place(&mesh).in_world(&place, camera));
            let area = light::lamp_box(&thing.data, &game.forms, &others);
            let Some(found) = light::lamp(&lamp.data, &thing.data, thing.flags, &source, area) else { continue };
            let mask = lamp.data.gobo.as_deref().and_then(|name| painter.mask(name));
            let mask = mask.map(|mask| {
                lights.masks.push(mask);
                lights.masks.len() - 1
            });
            lights.lamps.push(Lamp { mask, ..found });
        }
    }
    count
}
