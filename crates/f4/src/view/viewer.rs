//! Shows the running game in pictures.

use std::{collections::HashSet, thread::Scope};

use anyhow::{Context, Result};
use f4_formats::shader::ShaderGroup;
use f4_forms::{FormId, Link, cell::Cell, inheritance::People, world::World};
use f4_game::Picture;
use f4_gameplay::{
    Engine,
    furnishings::opening::{is_open, is_see_through},
};
use f4_render::light::Lights;
use f4_scene::visibility::RoomMap;
use f4_world::Reference;
#[cfg(test)]
use f4_world::cells::Place;
use wgpu::{CommandEncoder, Texture};

#[cfg(test)]
use super::draw::Things;
use super::{
    camera::camera,
    canvas::{Canvas, Moving, Shot},
    card::Card,
    cells::Around,
    far::Far,
    hidden::LeftOut,
    library::Library,
    load::Game,
    marks::{MarkLooks, Marked},
    mover::Mover,
    player::Player,
    scene::{Scene, room_map},
    sky::SkyParts,
};

/// Everything that is needed to show the game, and what is shown at the moment.
pub struct Viewer<'scope, 'env, 'a: 'scope> {
    scope: &'scope Scope<'scope, 'env>,
    game: &'a Game,
    card: &'a Card,
    canvas: Canvas<'a>,
    library: Library<'a>,
    around: Around<'a>,
    /// The place whose light there is now.
    here: Option<Here>,
    scene: Option<Scene<'a>>,
    /// What walls hide in the room where the player is, if somebody found that out and nothing has changed since.
    pub walls: Option<RoomMap>,
    sky: Option<SkyParts>,
    marks: MarkLooks,
    /// What is far away in the world where the player was last. It stays while they are in a room.
    far: Option<Far<'a>>,
    guest: Option<Mover<'a>>,
    /// The player, as one sees them from outside. They are made ready for that with the first picture.
    player: Option<Player<'a>>,
    people: &'a People<'a>,
    /// For how long the world has moved, in seconds.
    seconds: f32,
    size: [u32; 2],
}

/// A room or a whole world.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Here {
    Room(Link<Cell>),
    World(Link<World>),
}

/// Whether one sees through a door: it is open or gone, or has gaps or glass.
fn lets_see(door: FormId, engine: &Engine) -> bool {
    let Engine { references, forms, .. } = engine;
    let door = references.key(door).and_then(|key| references.get(key)).filter(|door| !door.is_disabled());
    let has_gaps = |door: &Reference| door.base.and_then(|base| forms.doors.get(base.id)).is_none_or(is_see_through);
    door.is_none_or(|door| is_open(door, forms) || has_gaps(door))
}

impl Here {
    fn of(engine: &Engine) -> Option<Self> {
        let nearby = engine.cells.nearby();
        nearby.room().map(Self::Room).or_else(|| nearby.world().map(Self::World))
    }
}

/// What a viewer takes from others.
pub struct Tools<'a> {
    pub game: &'a Game,
    pub people: &'a People<'a>,
    pub card: &'a Card,
    /// The game's shaders.
    pub groups: &'a [ShaderGroup<'a>],
    pub guest: Option<Mover<'a>>,
}

impl<'scope, 'env, 'a: 'scope> Viewer<'scope, 'env, 'a> {
    /// A viewer that has shown nothing. What is read from files is read by threads of the scope.
    pub fn new(scope: &'scope Scope<'scope, 'env>, tools: Tools<'a>, size: [u32; 2]) -> Result<Self> {
        let Tools { game, people, card, groups, guest } = tools;
        let canvas = Canvas::new(card, groups, size)?;
        let library = Library::new(&game.installed.files, card);
        let around = Around::new(scope, game, people, &library, canvas.preparer());
        Ok(Self {
            scope,
            game,
            card,
            canvas,
            library,
            around,
            here: None,
            scene: None,
            walls: None,
            sky: None,
            marks: MarkLooks::default(),
            far: None,
            guest,
            player: None,
            people,
            seconds: 0.0,
            size,
        })
    }

    /// Changes the size of the pictures.
    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        self.canvas.resize(size);
    }

    /// Draws a picture. It waits for what has to be there, if the player has just arrived.
    pub fn draw(&mut self, picture: &Picture<'_>) -> Result<(CommandEncoder, Texture)> {
        let &Picture { engine, changes, has_arrived, eye, width, body, shows_body, day, marks, seconds } = picture;
        self.look_around(engine)?;
        let scene = self.scene.as_ref().context("the player is nowhere")?;
        let moment = scene.moment(day, engine)?;
        if let Some(sky) = &moment.sky {
            let climate = engine.weather.climate;
            let parts = self.sky.take().filter(|parts| parts.climate == climate);
            let parts = self.sky.insert(parts.unwrap_or_else(|| SkyParts::new(&self.library, sky, climate)));
            parts.follow(&self.library, sky, has_arrived);
        }
        let view = camera(&eye, width, self.size);
        self.around.follow(changes, engine, &view, &moment);
        if has_arrived {
            self.around.wait();
        }
        self.around.go_on(seconds, view.position, moment.wind);
        self.seconds += seconds;

        let nearby = engine.cells.nearby();
        if let Some((far, loaded)) = self.far.as_mut().zip(nearby.loaded()) {
            if self.around.is_complete() {
                let world = Link::new(far.world().id);
                let real: HashSet<_> = self.around.seen().filter_map(|(place, _)| place.square_in(world)).collect();
                let real = real.into_iter().map(|at| at.map(i32::from)).collect();
                self.canvas.make_room(&self.library, far, &view, (loaded, real));
            }
            self.canvas.go_on(&self.library, far, &view, (!has_arrived).then_some(seconds));
        }
        if let Some(guest) = &mut self.guest {
            guest.go_on(seconds);
        }
        if let Some(body) = body {
            let player = match &mut self.player {
                Some(player) => player,
                None => self.player.insert(Player::new(self.game, self.people, &self.library, body.actor())?),
            };
            player.follow(body);
        }
        let guest = self.guest.as_ref().map(|guest| Moving { things: guest.things(), focus: None });
        // While nobody talks, the game gives this to the player alone: `f4_render::light::focus::MOST`.
        let player = self.player.as_ref().filter(|_| shows_body);
        let player = player.map(|player| Moving { things: player.things(), focus: Some(player.place()) });
        let movers: Vec<_> = guest.into_iter().chain(player).collect();
        self.marks.follow(marks, &self.library, &engine.forms);
        let (lamps, masks) = self.around.lamps();
        let lights = Lights { sun: moment.sun, ambient: moment.ambient, lamps: lamps.to_vec(), masks: masks.to_vec() };
        let sight = self.walls.as_ref().and_then(|walls| walls.seen_from(&view, |door| lets_see(door, engine)));
        let shot = Shot {
            view: &view,
            sight: sight.as_ref(),
            lights: &lights,
            moment: &moment,
            seconds: self.seconds,
            passed: seconds,
            is_first: has_arrived,
            sky: self.sky.as_ref(),
            marks: Marked { marks, looks: &self.marks },
            movers: &movers,
            colors: &self.library.color_table(moment.image_space.colors.as_deref()),
        };
        let scenery: Vec<_> = self.around.seen().map(|(_, scenery)| scenery).collect();
        let far = self.far.as_mut().filter(|_| nearby.room().is_none());
        self.canvas.draw(&self.library, &scenery, far, &shot)
    }

    /// Gets the light and the sky of the place where the player is, if that is another one than before.
    fn look_around(&mut self, engine: &Engine) -> Result<()> {
        let here = Here::of(engine);
        if self.here == here {
            return Ok(());
        }
        self.walls = None;
        match here {
            Some(Here::Room(room)) => {
                self.scene = Some(Scene::room(self.game, room)?);
                self.walls = self.library.noted("what walls hide", room_map(self.game, room)).flatten();
            }
            Some(Here::World(world)) => {
                let world = self.game.forms.get(world).context("there is no such world")?;
                self.scene = Some(Scene::world(self.game, world)?);
                if self.far.as_ref().is_none_or(|far| far.world().id != world.id) {
                    let missing = engine.references.iter().filter(|(_, reference)| reference.is_disabled());
                    let missing = missing.map(|(_, reference)| reference.id()).collect();
                    self.far = Some(Far::new(self.scope, self.game, world, missing, self.card, &self.library));
                }
            }
            None => self.scene = None,
        }
        self.here = here;
        Ok(())
    }

    /// Waits until everything is ready that the player can see.
    #[cfg(test)]
    pub fn wait(&mut self) {
        self.around.wait();
    }

    /// How much there is to draw in each cell that one sees.
    #[cfg(test)]
    pub fn census(&self) -> Vec<(Place, [usize; 9])> {
        self.around.seen().map(|(place, scenery)| (place, scenery.census())).collect()
    }

    /// The parts of the player, if one sees them from outside.
    #[cfg(test)]
    pub fn seen_player(&self, shows_body: bool) -> Option<&Things<'a>> {
        self.player.as_ref().filter(|_| shows_body).map(Player::things)
    }

    /// What walls have hidden of the last picture, if it was known what they hide.
    #[cfg(test)]
    pub fn left_out(&self) -> Option<LeftOut> {
        self.canvas.left_out
    }

    /// How many lamps there are.
    #[cfg(test)]
    pub fn lamps(&self) -> usize {
        self.around.lamps().0.len()
    }

    /// All cells of which there is something, or will be.
    #[cfg(test)]
    pub fn places(&self) -> impl Iterator<Item = Place> {
        self.around.places()
    }

    /// What there is to see, in words, and what could not be drawn as it should be.
    pub fn report(&self, out: &mut impl std::io::Write) -> Result<()> {
        writeln!(out, "{}", self.around.summary())?;
        writeln!(out, "far away and grass: {:?}", self.canvas.count)?;
        if let Some(LeftOut { parts, lamps, clouds }) = self.canvas.left_out {
            writeln!(out, "walls hide {parts} parts of things, {lamps} lamps and {clouds} things that change")?;
        }
        Ok(self.library.report(out)?)
    }
}
