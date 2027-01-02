//! The game and its frames.

#[cfg(test)]
mod tests;

use std::{
    mem,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use f4_forms::{Forms, Link, cell::Cell, impact::Impact};
use f4_gameplay::Engine;
use f4_platform::{
    files::Files,
    input::{Hardware, Input},
    settings::current::CurrentSettings,
};
use f4_scene::cell;
use f4_script::Natives;
use f4_ui::Menus;
use f4_world::{
    ReferenceKey,
    calendar::{Calendar, Rest, RestPace},
    cells::{self, CellRecords, Cells, Change, Clock, Place, PlacedThing},
};
use glam::Vec2;

use crate::{
    day::{Day, cell_of, here},
    debris::{self, Debris},
    doors,
    footing::Footing,
    hands::Hands,
    hits::{Flight, Hits},
    picture::{Picture, Screen},
    saved::{SaveError, SavedGame, Waiting},
    solids::Solids,
    stage::{Pace, Stage},
    typing::Typing,
    viewpoint::Viewpoint,
};

/// What a game is made from. None of it changes, so others can read it beside the frame.
#[derive(Clone, Debug)]
pub struct Sources {
    /// What the plugins say.
    pub forms: Arc<Forms>,
    /// Where they have the contents of cells.
    pub records: Arc<CellRecords>,
    /// Meshes, textures and all else.
    pub files: Arc<Files>,
}

/// The running game.
///
/// Every part of it is a field, here or in [`Engine`], and nothing of it is global. What a part needs of another is
/// given to it when it is called.
///
/// Players of Flash movies may be bound to one thread, and with them is the game. Jobs borrow single fields, which are
/// not.
pub struct Game {
    /// Everything that scripts and menus can work on.
    pub engine: Engine,
    /// The functions that scripts can call. Extenders add theirs before the first frame.
    pub natives: Natives<Engine>,
    /// The menus that can be opened.
    pub menus: Menus<Engine>,
    /// Whether time goes on in the world.
    pub pace: Pace,
    /// The settings of the player.
    pub settings: CurrentSettings,
    /// What the weather does where the player is.
    pub day: Day,
    /// What the player does with keys, mouse and gamepad.
    pub hands: Hands,
    /// Where the player's eyes are.
    pub viewpoint: Viewpoint,
    /// What lines are typed into, if the program of the game was there to say which commands there are.
    pub typing: Option<Typing>,
    /// How they move.
    pub footing: Footing,
    /// What stops and carries them.
    pub solids: Solids,
    /// What was hit, by the marks on it.
    pub hits: Hits,
    /// What flies off things that are hit. There is none until somebody puts [one that is on](Debris::new) here.
    pub debris: Debris,
    /// Whether the player wanted to leave in the last frame. There is no menu yet that would ask.
    pub wants_to_leave: bool,
    /// What happened to cells since the last picture.
    changes: Vec<Change>,
    /// Whether the player came to another place since the last picture.
    has_arrived: bool,
    /// The door that the player uses. They are behind it when the next frame begins, as in the original.
    door: Option<ReferenceKey>,
    /// The cell that the player is in, for the weather.
    here: Option<Place>,
    /// What a save says about what has not been in the world since.
    waiting: Waiting,
}

impl Game {
    /// A game that has not begun: the player is nowhere. What is always there is in the world already.
    pub fn new(sources: Sources, mut settings: CurrentSettings, input: Input) -> Self {
        let (solids, hits) = (Solids::new(sources.clone()), Hits::new(&mut settings));
        let Sources { forms, records, .. } = sources;
        let mut engine = Engine { cells: Cells::new(settings.group(), forms.settings.group()), ..Engine::default() };
        engine.cells.start(records, &mut engine.references, &forms);
        let mut game = Self {
            natives: Natives::default(),
            menus: Menus::default(),
            pace: Pace::default(),
            day: Day::new(&forms, &mut settings),
            hands: Hands::new(input, settings.group(), &forms),
            settings,
            engine: Engine { calendar: Calendar::new(&forms), forms, ..engine },
            viewpoint: Viewpoint::default(),
            typing: None,
            footing: Footing::default(),
            solids,
            hits,
            debris: Debris::default(),
            wants_to_leave: false,
            changes: Vec::new(),
            has_arrived: false,
            door: None,
            here: None,
            waiting: Waiting::default(),
        };
        // No two games have the same luck.
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.subsec_nanos());
        game.engine.begin_with_people(seed);
        let mut always: Vec<_> = game.engine.references.iter().map(|(key, thing)| (thing.id(), key)).collect();
        always.sort_unstable_by_key(|&(id, _)| id);
        game.engine.let_come(&always.into_iter().map(|(_, key)| key).collect::<Vec<_>>());
        game
    }

    /// Brings the player to a place. Everything that is there is in the world at once.
    pub fn go_to(&mut self, place: Place, viewpoint: Viewpoint) {
        let changes = self.with_cells(|cells, game| match place {
            Place::Room(room) => Some(cells.enter_room(room, game)),
            Place::Square(world, _) => {
                Some(cells.enter_world(game.forms.get(world)?, viewpoint.place.truncate(), game))
            }
        });
        self.arrive(viewpoint, changes.unwrap_or_default());
    }

    /// Brings the player into a cell, to where its visitors stand. Gives that place, or nothing if the cell is empty: then
    /// they are in its middle.
    pub fn visit(&mut self, place: Place) -> Option<Viewpoint> {
        let middle = match place {
            Place::Room(_) => Vec2::ZERO,
            Place::Square(_, at) => Vec2::from(at.map(|at| f32::from(at) + 0.5)) * Cell::SIZE,
        };
        self.go_to(place, Viewpoint { place: middle.extend(0.0), ..Viewpoint::default() });
        let cells = &self.engine.cells;
        // What is always there outside belongs to the world as a whole and not to this cell.
        let is_own =
            |thing: &PlacedThing| matches!(place, Place::Room(_)) || thing.flags() & CellRecords::IS_ALWAYS_THERE == 0;
        let things = cells.contents(place).iter().filter_map(|&key| match &**cells.record(key)? {
            thing @ PlacedThing::Object(form) if is_own(thing) => Some((**form).clone()),
            _ => None,
        });
        let (position, angle) = cell::start(&things.collect::<Vec<_>>())?;
        let viewpoint = Viewpoint::standing(position, angle);
        self.go_to(place, viewpoint);
        Some(viewpoint)
    }

    /// Goes on from a save. This has to be the first thing that happens in a game.
    ///
    /// # Errors
    ///
    /// If the place of the player is gone with its plugin.
    pub fn go_on_from(&mut self, saved: SavedGame) -> Result<(), SaveError> {
        let [place, angle] = saved.stand();
        let (changes, waiting) = saved.enter(&mut self.engine)?;
        self.waiting = waiting;
        self.arrive(Viewpoint { pitch: angle.x, ..Viewpoint::standing(place, angle) }, changes);
        Ok(())
    }

    /// Lets one frame pass, which takes this many seconds.
    ///
    /// # Errors
    ///
    /// If the screen cannot show it.
    pub fn frame<S: Screen>(
        &mut self,
        seconds: f32,
        devices: &mut impl Hardware,
        screen: &mut S,
    ) -> Result<(), S::Error> {
        // A menu that opens now stops the next frame, as in the original.
        let pace = self.pace;
        for stage in Stage::ORDER.into_iter().filter(|stage| stage.runs(pace)) {
            match stage {
                Stage::Begin => self.begin(pace, seconds),
                Stage::Controls => self.listen(pace, seconds, devices),
                // How a frame is divided into steps comes with the engine for physics.
                Stage::Physics => {
                    if let Some(physics) = &mut self.engine.physics {
                        physics.step(seconds, &mut self.engine.physics_events);
                    }
                }
                // Each of them will do much more there.
                Stage::Actors => self.engine.let_people_recover(pace.of_world(seconds)),
                Stage::Surroundings => {
                    let seconds = pace.of_world(seconds);
                    self.day.go_on(&mut self.engine, seconds);
                    let moment = debris::Moment { seconds, time_scale: 1.0, player: self.viewpoint.place };
                    self.debris.go_on(moment, &self.solids.world);
                }
                Stage::Picture => self.show(pace.of_world(seconds), screen)?,
                // What they call does not exist yet.
                Stage::Menus
                | Stage::Minds
                | Stage::Senses
                | Stage::Plans
                | Stage::Scripts
                | Stage::Placement
                | Stage::Streaming
                | Stage::Effects => {}
            }
        }
        Ok(())
    }

    /// Lets time go on, and the cells become those around the player.
    fn begin(&mut self, pace: Pace, seconds: f32) {
        self.engine.physics_events.clear();
        self.engine.forget_news_of_people();
        let seconds = pace.of_world(seconds);
        self.engine.clock.advance(seconds);
        self.engine.calendar.go_on(seconds);
        self.hits.marks.update(seconds);
        if let Some(door) = self.door.take() {
            self.go_through(door);
        }
        let position = self.viewpoint.place.truncate();
        let changes = self.with_cells(|cells, game| Some(cells.update(position, game)));
        self.follow(changes.unwrap_or_default());
        self.solids.go_on();
    }

    /// Lets everything that the game has for cells follow what happened to them.
    fn follow(&mut self, changes: Vec<Change>) {
        self.waiting.load_people(&changes, &mut self.engine);
        self.engine.let_people_follow(&changes);
        self.solids.follow(&changes, &self.engine);
        for change in &changes {
            if let Change::Unloaded { place, .. } = change
                && let Some(cell) = cell_of(*place, &self.engine.forms)
            {
                self.hits.marks.remove_from_cell(cell.id);
            }
        }
        self.changes.extend(changes);
        let (here, point) = (here(&self.engine, self.viewpoint.place), self.viewpoint.place);
        if let Some(place) = here.filter(|_| here != self.here) {
            self.day.enter(&mut self.engine, place, point);
        }
        self.here = here;
    }

    /// Lets so many hours go by at once. The weather goes on with them.
    pub fn pass_time(&mut self, hours: i32) {
        let pace: RestPace = self.engine.forms.settings.group();
        let mut rest = Rest::new(hours);
        while let Some(before) = rest {
            let seconds = Rest::go_on(&mut rest, &mut self.engine.calendar, &pace);
            self.day.go_on(&mut self.engine, seconds);
            if rest == Some(before) {
                // A mod can make steps that take no time. The original never ends then.
                break;
            }
        }
    }

    /// Begins with the likeliest weather of the climate where the player is, and not with any that there can be.
    pub fn begin_with_usual_weather(&mut self) {
        let Engine { forms, weather, calendar, .. } = &mut self.engine;
        let climate = weather.climate.and_then(|climate| forms.get(climate));
        if let Some(usual) = climate.and_then(|climate| climate.data.weathers.first()) {
            weather.set(usual.weather, false, calendar.hour);
            // That forgets the region, so the cell counts as a new one.
            self.here = None;
        }
    }

    /// Lets something hit what it gets to, such as a bullet. Says whether that has left a mark.
    pub fn hit(&mut self, impact: Link<Impact>, flight: Flight) -> bool {
        let Self { engine, solids, hits, .. } = self;
        let cell_at = |point| Some(cell_of(here(engine, point)?, &engine.forms)?.id);
        hits.add(impact, flight, cell_at, (&solids.world, &engine.forms))
    }

    /// Goes to where a door leads. If that is nowhere, the player stays.
    fn go_through(&mut self, door: ReferenceKey) {
        let Some((place, angle)) = self.engine.references.exit(door) else { return };
        if let Some(changes) = self.with_cells(|cells, game| cells.go_through(door, game)) {
            self.arrive(Viewpoint::standing(place, angle), changes);
        }
    }

    fn arrive(&mut self, viewpoint: Viewpoint, changes: Vec<Change>) {
        self.viewpoint = viewpoint;
        self.footing.arrive();
        self.debris.clear();
        self.follow(changes);
        // Else one would fall through the floor that is not there yet.
        self.solids.wait();
        self.has_arrived = true;
    }

    /// Does what the player wants. While the game is paused, that is only to leave.
    fn listen(&mut self, pace: Pace, seconds: f32, devices: &mut impl Hardware) {
        /// How far one gets in a second, and how many times faster one runs.
        const SPEED: f32 = 400.0;
        const RUN: f32 = 8.0;
        /// How many times faster time goes by.
        const HASTE: f32 = 100.0;
        let wishes = self.hands.read(devices, seconds);
        self.wants_to_leave = wishes.leaves;
        if pace == Pace::Paused {
            return;
        }
        self.viewpoint.turn(wishes.turn, &self.hands.settings);
        let speed = if wishes.runs { SPEED * RUN } else { SPEED };
        if wishes.flies {
            self.footing.fly();
        }
        self.footing.go_on(&mut self.viewpoint, &self.solids.world, wishes.ways, speed, seconds);
        if wishes.hurries {
            self.engine.calendar.go_on(seconds * (HASTE - 1.0));
        }
        if wishes.uses {
            self.door = doors::in_reach(&self.viewpoint, &self.engine.references, &self.engine.cells);
        }
    }

    /// Shows what everything is now.
    fn show<S: Screen>(&mut self, seconds: f32, screen: &mut S) -> Result<(), S::Error> {
        let changes = mem::take(&mut self.changes);
        screen.take_debris(&self.debris.instances());
        screen.show(&Picture {
            engine: &self.engine,
            changes: &changes,
            marks: &self.hits.marks,
            has_arrived: mem::take(&mut self.has_arrived),
            viewpoint: self.viewpoint,
            day: &self.day,
            seconds,
        })
    }

    /// Goes elsewhere, which can lead nowhere. What comes into the world is as a save has it, if the game goes on from
    /// one.
    fn with_cells(
        &mut self,
        go: impl FnOnce(&mut Cells, &mut cells::Game<'_>) -> Option<Vec<Change>>,
    ) -> Option<Vec<Change>> {
        let (cells, mut game) = around(&mut self.engine);
        let changes = go(cells, &mut game)?;
        self.waiting.follow(&changes, cells, &mut game);
        Some(changes)
    }
}

/// The cells, and what they need from the rest of the game.
pub(crate) fn around(engine: &mut Engine) -> (&mut Cells, cells::Game<'_>) {
    let Engine { cells, references, forms, calendar, .. } = engine;
    // Nobody knows yet where all enemies are dead.
    let clock = Clock { hours: calendar.whole_hours_passed(), is_cleared: &|_| false, factors: None };
    (cells, cells::Game { references, forms, clock })
}
