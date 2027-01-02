//! Light from outside: things whose own light follows the weather of a region, or the color of a lamp.
//!
//! Windows that are bright by day, beams of light that fall through holes in a roof, and lamps that stand for daylight in
//! a room all have a source for their color. Mostly it is a region that is nowhere on the map, whose weathers only have
//! that color for each time of the day.

use std::collections::HashMap;

use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Forms, Link,
    global::Global,
    light::Light,
    region::{Region, RegionEntryKind},
    sky::ClimateWeather,
    weather::{SkyColor, Weather},
};
use f4_world::weather::WeatherChances;
use glam::Vec3;

use super::{Flash, Sky, SkyModels};
use crate::light::color;

/// Where light from outside has its color from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightSource {
    /// The weather of a region, as it lights effects at this hour.
    Region(Link<Region>),
    /// The color of a light. Whether it flickers does not matter.
    Light(Link<Light>),
}

impl LightSource {
    /// The source that the record of a placed thing names, in
    /// [`emittance`](f4_forms::placed::Placed::emittance). Other forms than these two give no light.
    pub fn new(link: Link<Any>, forms: &Forms) -> Option<Self> {
        let (region, light) = (Link::new(link.id), Link::new(link.id));
        if forms.get::<Region>(region).is_some() {
            Some(Self::Region(region))
        } else {
            forms.get::<Light>(light).is_some().then_some(Self::Light(light))
        }
    }
}

/// What gets its color from outside about a thing in the world.
///
/// For a surface, that is the color of its own light, in place of the one of its material. An effect is multiplied by it,
/// and no lamp lights it any more: it is drawn without
/// [`Features::EFFECT_LIGHTING`](f4_render::Features::EFFECT_LIGHTING).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LitFromOutside {
    /// It is a model of the sky. Its parts with [`Features::EXTERNAL_LIGHT`](f4_render::Features::EXTERNAL_LIGHT) have
    /// the color that the weather has for such models.
    SkyModel,
    /// Its parts with [`Features::EXTERNAL_LIGHT`](f4_render::Features::EXTERNAL_LIGHT) have the color of this.
    Parts(LightSource),
    /// It is a lamp, and its own color is multiplied by that of this. Without a source, the region counts that the player
    /// was in when they were outside.
    Lamp(Option<LightSource>),
}

impl LitFromOutside {
    /// What changes about a thing, if anything does. `has_parts` says whether any part of its model has
    /// [`Features::EXTERNAL_LIGHT`](f4_render::Features::EXTERNAL_LIGHT), and `source` is the one of its record.
    pub fn new(
        object: Link<Any>,
        has_parts: bool,
        source: Option<Link<Any>>,
        models: &SkyModels,
        forms: &Forms,
    ) -> Option<Self> {
        let named = source.filter(|source| forms.type_of(source.id).is_some());
        let source = named.and_then(|source| LightSource::new(source, forms));
        if forms.get::<Light>(Link::new(object.id)).is_some() {
            // One that names something without light keeps its own color.
            (source.is_some() || has_parts && named.is_none()).then_some(Self::Lamp(source))
        } else if !has_parts {
            None
        } else if models.contains(object) {
            Some(Self::SkyModel)
        } else {
            source.map(Self::Parts)
        }
    }
}

/// The weather that each region has now.
///
/// A region whose weathers include the one in the sky has that. Any other has one of its own, which changes whenever the
/// one in the sky does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionWeathers(HashMap<FormId, Link<Weather>>);

impl RegionWeathers {
    /// The weather of regions that have none.
    const USUAL: FormId = FormId(0x15e);

    /// Lets all regions follow the weather in the sky. To call when that
    /// [is new](f4_world::weather::Course::is_new), and when a game begins. `value` gives the global variables that some
    /// chances are taken from.
    pub fn follow(
        &mut self,
        weather: Link<Weather>,
        forms: &Forms,
        value: &dyn Fn(Link<Global>) -> Option<f32>,
        dice: &mut Random,
    ) {
        for region in forms.regions.iter() {
            self.offer(Link::new(region.id), weather, forms, value, dice);
        }
    }

    /// Gives a weather to a region if it can have that, and one of its own if not. A save does this with the region and
    /// the weather that the player was in.
    pub fn offer(
        &mut self,
        region: Link<Region>,
        weather: Link<Weather>,
        forms: &Forms,
        value: &dyn Fn(Link<Global>) -> Option<f32>,
        dice: &mut Random,
    ) {
        let chances = WeatherChances { weathers: weathers(region, forms), value };
        let weather = if chances.have(Some(weather)) { Some(weather) } else { chances.pick(dice) };
        match weather {
            Some(weather) => self.0.insert(region.id, weather),
            None => self.0.remove(&region.id),
        };
    }

    /// The weather of a region.
    pub fn weather(&self, region: Link<Region>) -> Link<Weather> {
        self.0.get(&region.id).copied().unwrap_or(Link::new(Self::USUAL))
    }
}

/// All weathers that a region can have.
fn weathers(region: Link<Region>, forms: &Forms) -> &[ClimateWeather] {
    let entries = forms.get(region).into_iter().flat_map(|region| &region.data.entries);
    let mut lists = entries.filter_map(|entry| match &entry.kind {
        RegionEntryKind::Weather(weathers) => Some(&**weathers),
        RegionEntryKind::Map(_)
        | RegionEntryKind::Landscape(_)
        | RegionEntryKind::Grass
        | RegionEntryKind::Sound { .. } => None,
    });
    lists.next().unwrap_or_default()
}

impl Sky<'_> {
    /// The color of a source of light, as screens show it. There is none if its form is missing.
    pub fn light_of(&self, source: LightSource, regions: &RegionWeathers, forms: &Forms) -> Option<Vec3> {
        match source {
            LightSource::Region(region) => {
                let weather = &forms.get(regions.weather(region))?.data;
                let lit =
                    Sky { weather, change: None, flash: Flash::default(), ..*self }.color(SkyColor::EffectLighting);
                // Lightning has the color that the weather in the sky gives it, also while that changes.
                Some(Sky { change: None, ..*self }.lit_up(lit, self.flash.sunlight))
            }
            LightSource::Light(light) => Some(color(forms.get(light)?.data.color)),
        }
    }

    /// The color that a thing gets from outside, as screens show it. `outside` is the region that the player was in when
    /// they were outside ([`Course::outside_region`](f4_world::weather::Course::outside_region)).
    pub fn light_from_outside(
        &self,
        lit: LitFromOutside,
        outside: Option<Link<Region>>,
        regions: &RegionWeathers,
        forms: &Forms,
    ) -> Option<Vec3> {
        match lit {
            LitFromOutside::SkyModel => Some(self.color(SkyColor::SkyStatics)),
            LitFromOutside::Parts(source) => self.light_of(source, regions, forms),
            LitFromOutside::Lamp(source) => {
                let source = source.or(outside.map(LightSource::Region));
                Some(source.and_then(|source| self.light_of(source, regions, forms)).unwrap_or(Vec3::ONE))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::sky::Climate;
    use f4_world::weather::Course;

    use super::*;
    use crate::{
        sky::{Change, FlashSettings},
        testing::{forms, record},
    };

    const RED: [u8; 4] = [255, 0, 0, 0];
    const GREEN: [u8; 4] = [0, 255, 0, 0];
    const BLUE: [u8; 4] = [0, 0, 255, 0];
    const USUAL: u32 = 0x15e;
    const RED_WEATHER: u32 = 0x800;
    const GREEN_WEATHER: u32 = 0x801;
    const RED_REGION: u32 = 0x802;
    const GREEN_REGION: u32 = 0x803;
    const NO_WEATHER: u32 = 0x804;
    const LAMP: u32 = 0x805;
    const TREE: u32 = 0x806;

    /// Two weathers and the usual one, a region for each, one without any, a lamp and a tree.
    fn world() -> Forms {
        // All other colors are white.
        let weather = |id, color: [u8; 4]| {
            let mut colors = vec![[255; 4]; SkyColor::COUNT * 8];
            colors[SkyColor::EffectLighting as usize * 8..][..8].fill(color);
            record("WTHR", id, 0, &[("NAM0", colors.as_flattened())])
        };
        let region = |id, weather: u32| {
            let weathers = [weather, 100, 0].map(u32::to_le_bytes);
            record("REGN", id, 0, &[("RDAT", &[3, 0, 0, 0, 0, 50, 0, 0]), ("RDWT", weathers.as_flattened())])
        };
        let light = [&[0; 8][..], &[0, 51, 255, 0], &[0; 40]].concat();
        forms(&[
            weather(USUAL, BLUE),
            weather(RED_WEATHER, RED),
            weather(GREEN_WEATHER, GREEN),
            region(RED_REGION, RED_WEATHER),
            region(GREEN_REGION, GREEN_WEATHER),
            record("REGN", NO_WEATHER, 0, &[]),
            record("LIGH", LAMP, 0, &[("DATA", &light)]),
            record("TREE", TREE, 0, &[]),
        ])
    }

    fn link<T>(id: u32) -> Link<T> {
        Link::new(FormId(id))
    }

    #[test]
    fn regions_have_weathers_of_their_own() {
        let (forms, mut regions) = (world(), RegionWeathers::default());
        let weathers =
            |regions: &RegionWeathers| [RED_REGION, GREEN_REGION, NO_WEATHER].map(|id| regions.weather(link(id)).id.0);
        assert_eq!(weathers(&regions), [USUAL; 3]);
        regions.follow(link(GREEN_WEATHER), &forms, &|_| None, &mut Random::new(1));
        assert_eq!(weathers(&regions), [RED_WEATHER, GREEN_WEATHER, USUAL]);
    }

    #[test]
    fn light_has_the_color_of_its_source() {
        let (forms, climate) = (world(), Climate::default());
        let mut regions = RegionWeathers::default();
        regions.follow(link(GREEN_WEATHER), &forms, &|_| None, &mut Random::new(1));
        let mut weather = Weather::default();
        weather.numbers.lightning = [255, 128, 255];
        let sky = Sky::new(&weather, &climate, 12.0);
        let of_region = |sky: &Sky<'_>, id| sky.light_of(LightSource::Region(link(id)), &regions, &forms).unwrap();
        for (id, color) in [(RED_REGION, Vec3::X), (GREEN_REGION, Vec3::Y), (NO_WEATHER, Vec3::Z)] {
            assert!(of_region(&sky, id).abs_diff_eq(color, 1e-3), "{id:x}");
        }
        // Lightning makes it brighter also while the weather changes, but not brighter than the sky's weather says.
        let sky = Sky {
            change: Some(Change { from: &weather, progress: 0.5 }),
            flash: FlashSettings::default().flash(0.75),
            ..sky
        };
        assert!(of_region(&sky, RED_REGION).abs_diff_eq(Vec3::new(1.0, 128.0 / 255.0, 0.75), 1e-3));
        let lamp = sky.light_of(LightSource::Light(link(LAMP)), &regions, &forms).unwrap();
        assert!(lamp.abs_diff_eq(Vec3::new(0.0, 0.2, 1.0), 1e-6));
    }

    #[test]
    fn lamps_without_a_source_take_that_of_the_player() {
        let (forms, climate, weather) = (world(), Climate::default(), Weather::default());
        let mut regions = RegionWeathers::default();
        regions.follow(link(GREEN_WEATHER), &forms, &|_| None, &mut Random::new(1));
        let (sky, models) = (Sky::new(&weather, &climate, 12.0), SkyModels::default());
        let lit = |object, has_parts, source: Option<u32>| {
            LitFromOutside::new(link(object), has_parts, source.map(link), &models, &forms)
        };
        let region = LightSource::Region(link(RED_REGION));
        assert_eq!(lit(LAMP, false, Some(RED_REGION)), Some(LitFromOutside::Lamp(Some(region))));
        assert_eq!(lit(LAMP, false, None), None);
        assert_eq!(lit(LAMP, true, Some(TREE)), None);
        assert_eq!(lit(TREE, true, Some(RED_REGION)), Some(LitFromOutside::Parts(region)));
        assert_eq!(lit(TREE, false, Some(RED_REGION)), None);
        assert_eq!(lit(TREE, true, None), None);

        let lamp = lit(LAMP, true, None).unwrap();
        let course = Course { outside_region: Some(link(GREEN_REGION)), ..Course::default() };
        let color = |outside| sky.light_from_outside(lamp, outside, &regions, &forms).unwrap();
        assert!(color(course.outside_region).abs_diff_eq(Vec3::Y, 1e-3));
        assert_eq!(color(None), Vec3::ONE);
    }
}
