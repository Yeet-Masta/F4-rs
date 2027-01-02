//! The weather in a save.

use f4_forms::FormId;
use f4_save::sky::{self, WeatherEffect};

use crate::weather::Course;

/// What a save says about the sky and is not the [course](Course) of the weather. Nothing uses it yet.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyRest {
    water_fog: [f32; 3],
    fog_height: f32,
    fog_power: f32,
    mode: u32,
    /// All bits but those of the weather.
    flags: u32,
    effect: Option<Box<WeatherEffect>>,
    last_effect: Option<Box<WeatherEffect>>,
}

/// Bits that say something about the weather.
mod flag {
    /// Another weather began with the last step.
    pub const IS_NEW: u32 = 1;
    /// The weather was set from outside.
    pub const WAS_SET: u32 = 1 << 1;
    /// Somebody hurries the change that goes on.
    pub const HURRIES: u32 = 1 << 3;
    /// The next change takes no time.
    pub const AT_ONCE: u32 = 1 << 4;
    /// The weather has to give way to another one.
    pub const CHOOSES_AGAIN: u32 = 1 << 21;
    /// One weather is turning into another one.
    pub const IS_CHANGING: u32 = 1 << 22;
    /// All of them.
    pub const OF_WEATHER: u32 = IS_NEW | WAS_SET | HURRIES | AT_ONCE | CHOOSES_AGAIN | IS_CHANGING;
}

impl SkyRest {
    /// Takes the weather out of a save. Which regions it comes from is not saved: [`Course::enter`] finds that out.
    ///
    /// A weather whose plugin is gone stays in it. [`Course`] goes on to the next one then, as it finds no record.
    pub fn load(saved: sky::Weather) -> (Course, Self) {
        let sky::Weather { sky, effect, last_effect } = saved;
        let has = |bit| sky.flags & bit != 0;
        let course = Course {
            climate: sky.climate.link(),
            weather: sky.weather.link(),
            before: sky.last_weather.link(),
            progress: sky.transition,
            usual: sky.default_weather.link(),
            forced: sky.forced_weather.link(),
            region: sky.region.link(),
            began: sky.last_update,
            hurried_from: has(flag::HURRIES).then_some(sky.acceleration_start),
            outside_region: None,
            room_region: None,
            chooses_again: has(flag::CHOOSES_AGAIN),
            changes_at_once: has(flag::AT_ONCE),
            was_set: has(flag::WAS_SET),
            is_new: has(flag::IS_NEW),
        };
        let rest = Self {
            water_fog: sky.water_fog,
            fog_height: sky.fog_height,
            fog_power: sky.fog_power,
            mode: sky.mode,
            flags: sky.flags & !flag::OF_WEATHER,
            effect,
            last_effect,
        };
        (course, rest)
    }

    /// The sky for a save at this hour of the day.
    pub fn saved(&self, course: &Course, hour: f32) -> sky::Weather {
        let bit = |is_set, bit| if is_set { bit } else { 0 };
        let flags = self.flags
            | bit(course.is_new, flag::IS_NEW)
            | bit(course.was_set, flag::WAS_SET)
            | bit(course.hurried_from.is_some(), flag::HURRIES)
            | bit(course.changes_at_once, flag::AT_ONCE)
            | bit(course.chooses_again, flag::CHOOSES_AGAIN)
            | bit(course.before.is_some(), flag::IS_CHANGING);
        let sky = sky::Sky {
            climate: course.climate.map_or(FormId(0), |climate| climate.id),
            weather: course.weather.map_or(FormId(0), |weather| weather.id),
            last_weather: course.before.map_or(FormId(0), |weather| weather.id),
            default_weather: course.usual.map_or(FormId(0), |weather| weather.id),
            forced_weather: course.forced.map_or(FormId(0), |weather| weather.id),
            region: course.region.map_or(FormId(0), |region| region.id),
            hour,
            last_update: course.began,
            transition: course.progress,
            flags,
            acceleration_start: course.hurried_from.unwrap_or(0.0),
            water_fog: self.water_fog,
            fog_height: self.fog_height,
            fog_power: self.fog_power,
            mode: self.mode,
        };
        sky::Weather { sky, effect: self.effect.clone(), last_effect: self.last_effect.clone() }
    }
}
