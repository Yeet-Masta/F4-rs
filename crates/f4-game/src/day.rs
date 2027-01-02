//! The weather over the player: how it goes on, and what comes of it in the sky, for the wind and for what gets wet.

use f4_core::random::Random;
use f4_forms::{Form, Forms, Link, cell::Cell, global::Global, weather::Weather, world::FromParent};
use f4_gameplay::Engine;
use f4_platform::settings::current::CurrentSettings;
use f4_scene::sky::{Change, Drift, Exposure, FlashSettings, Moon, MoonSettings, Sky};
use f4_world::{
    cells::{Place, square_at},
    weather::{Downpour, Gusts, Lightning, LightningSettings, Pace, Surroundings, WetnessSettings, Wind, WindSettings},
};
use glam::Vec3;

use crate::source_world;

/// What the weather does where the player is. Which weather there is stands in [`Engine::weather`].
pub struct Day {
    /// The wind.
    pub wind: Wind,
    /// How wet everything is, and how strong the rain is.
    pub downpour: Downpour,
    /// How far clouds have moved.
    pub drift: Drift,
    /// Decides what is up to chance. It begins the same each time, unless somebody puts another one here.
    pub dice: Random,
    /// How much of the sky one sees.
    exposure: Exposure,
    lightning: Lightning,
    settings: DaySettings,
    /// How long it has gone on, in seconds outside of the game.
    seconds: f64,
}

/// Everything that plugins and players can change about it.
struct DaySettings {
    pace: Pace,
    wetness: WetnessSettings,
    lightning: LightningSettings,
    flash: FlashSettings,
    moons: MoonSettings,
    wind: WindSettings,
}

impl Day {
    /// Without any sky yet, as the player is nowhere.
    pub fn new(forms: &Forms, settings: &mut CurrentSettings) -> Self {
        const SEED: u32 = 1;
        Self {
            wind: Wind::default(),
            downpour: Downpour::default(),
            drift: Drift::default(),
            dice: Random::new(SEED),
            exposure: Exposure::Hidden,
            lightning: Lightning::default(),
            settings: DaySettings {
                pace: forms.settings.group(),
                wetness: settings.group(),
                lightning: forms.settings.group(),
                flash: forms.settings.group(),
                moons: forms.settings.group(),
                wind: settings.group(),
            },
            seconds: 0.0,
        }
    }

    /// Gets into another cell with the player, who is at this point of it. Its region can have another weather.
    pub fn enter(&mut self, engine: &mut Engine, place: Place, point: Vec3) {
        let Engine { forms, weather, .. } = engine;
        let cell = cell_of(place, forms);
        let climate = match place {
            Place::Room(_) => {
                self.exposure = cell.map_or(Exposure::Hidden, |cell| Exposure::of(&cell.data, None));
                None
            }
            Place::Square(world, _) => {
                // Some worlds have a light of their own instead, which nobody uses yet.
                self.exposure = Exposure::Open;
                forms.get(world).and_then(|world| source_world(forms, world, FromParent::Climate).data.climate)
            }
        };
        weather.set_climate(climate, forms);
        if let Some(cell) = cell {
            weather.enter(&cell.data, point.truncate(), forms);
        }
    }

    /// Lets the weather go on by so many seconds. In a room without a sky, it waits.
    pub fn go_on(&mut self, engine: &mut Engine, seconds: f32) {
        /// Nothing plays thunder yet. That is about how long one is, in seconds.
        const THUNDER: f32 = 5.0;
        self.seconds += f64::from(seconds);
        if self.exposure == Exposure::Hidden {
            return;
        }
        let Engine { forms, weather, calendar, .. } = engine;
        let forms = &**forms;
        let is_outside = self.exposure == Exposure::Open;
        // Nobody changes global variables yet, but for those of the time.
        let value = |global: Link<Global>| Some(forms.get(global)?.data.value);
        let hour = calendar.hour;
        let around = Surroundings { forms, value: &value, hour, is_outside, pace: &self.settings.pace };
        weather.go_on(&around, &mut self.dice);
        if is_outside {
            self.wind.go_on(weather, forms, &mut self.dice);
        }
        self.downpour.go_on(seconds, weather, !is_outside, forms, &self.settings.wetness);
        let now = self.milliseconds();
        let thunders = self.lightning.flash(now, &LightningSettings { duration: THUNDER }) > 0.0;
        self.lightning.go_on(now, weather, forms, |_| thunders, &mut self.dice);
        if let Some(sky) = self.sky(engine) {
            self.drift.go_on(&sky, seconds);
        }
    }

    /// The sky now, if one sees any.
    pub fn sky<'a>(&self, engine: &'a Engine) -> Option<Sky<'a>> {
        if self.exposure == Exposure::Hidden {
            return None;
        }
        let Engine { forms, weather: course, calendar, .. } = engine;
        let weather = |link: Link<Weather>| forms.get(link).map(|form| &form.data);
        let flash = self.lightning.flash(self.milliseconds(), &self.settings.lightning);
        Some(Sky {
            weather: weather(course.weather?)?,
            change: course.before.and_then(weather).map(|from| Change { from, progress: course.progress }),
            climate: &forms.get(course.climate?)?.data,
            hour: calendar.hour,
            flash: self.settings.flash.flash(flash),
            exposure: self.exposure,
        })
    }

    /// The moons that one sees in the sky.
    pub fn moons(&self, sky: &Sky<'_>, engine: &Engine) -> Vec<Moon> {
        sky.moons(engine.calendar.whole_days_passed(), &self.settings.moons)
    }

    /// How the wind comes and goes.
    pub fn gusts(&self) -> Gusts {
        self.wind.gusts(&self.settings.wind)
    }

    /// For how long it has gone on.
    fn milliseconds(&self) -> u64 {
        const MILLISECONDS: f64 = 1000.0;
        (self.seconds * MILLISECONDS) as u64
    }
}

/// The record of a cell, if there is one.
pub(crate) fn cell_of(place: Place, forms: &Forms) -> Option<&Form<Cell>> {
    forms.get(match place {
        Place::Room(room) => room,
        Place::Square(world, at) => *forms.get(world)?.data.cells.get(&at)?,
    })
}

/// The square that a point of a world is in, or the room that the player is in.
pub(crate) fn here(engine: &Engine, point: Vec3) -> Option<Place> {
    let nearby = engine.cells.nearby();
    let square = || Some(Place::Square(nearby.world()?, square_at(point.truncate())));
    nearby.room().map(Place::Room).or_else(square)
}
