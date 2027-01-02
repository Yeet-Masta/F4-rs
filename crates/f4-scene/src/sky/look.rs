//! How the sky and the weather make the whole picture look.

use f4_forms::{
    Forms,
    form::FormId,
    image::{Focus, ImageLight, ImageSpace},
};

use super::Sky;

/// A texture that gives a picture other colors, and how much of it there is.
pub type ColorTable<'a> = (Option<&'a str>, f32);

impl<'a> Sky<'a> {
    /// How the picture looks: all numbers lie between those of the weathers and the times. It has the texture for
    /// colors that there is most of.
    pub fn image_space(&self, forms: &'a Forms) -> Option<ImageSpace> {
        let mut mixed = None;
        for (space, part) in self.image_spaces(forms) {
            add(mixed.get_or_insert_with(nothing), space, part);
        }
        let tables = self.color_tables(forms);
        let most = tables.into_iter().reduce(|most, table| if table.1 > most.1 { table } else { most });
        let colors = most.and_then(|(path, _)| path).map(str::to_owned);
        mixed.map(|mixed| ImageSpace { colors, ..mixed })
    }

    /// The textures that the picture gets its colors from, each once.
    pub fn color_tables(&self, forms: &'a Forms) -> Vec<ColorTable<'a>> {
        let mut tables: Vec<ColorTable<'a>> = Vec::new();
        for (space, part) in self.image_spaces(forms) {
            let path = space.colors.as_deref();
            match tables.iter_mut().find(|(known, _)| *known == path) {
                Some((_, known)) => *known += part,
                None => tables.push((path, part)),
            }
        }
        tables
    }

    /// The looks of each part of the sky. Weathers that do not say one have the usual one.
    fn image_spaces(&self, forms: &'a Forms) -> impl Iterator<Item = (&'a ImageSpace, f32)> + use<'a> {
        const USUAL: FormId = FormId(0x167);
        let usual = forms.image_spaces.get(USUAL);
        self.parts().filter(|(.., part)| *part > 0.0).filter_map(move |(weather, time, part)| {
            let own = weather.image_spaces[time].and_then(|space| forms.get(space));
            Some((&own.or(usual)?.data, part))
        })
    }
}

/// A look without anything, to add others to.
fn nothing() -> ImageSpace {
    let light = ImageLight {
        adapt_speed: 0.0,
        toe: 0.0,
        bloom_threshold: 0.0,
        bloom_scale: 0.0,
        exposure: [0.0; 2],
        sunlight_scale: 0.0,
        sky_scale: 0.0,
        average: 0.0,
    };
    ImageSpace {
        light,
        saturation: 0.0,
        brightness: 0.0,
        contrast: 0.0,
        tint: [0.0; 4],
        focus: Focus::default(),
        colors: None,
    }
}

fn add(sum: &mut ImageSpace, space: &ImageSpace, part: f32) {
    let numbers = |space: &ImageSpace| {
        let ImageSpace { light, saturation, brightness, contrast, tint, focus, .. } = space;
        let [most, least] = light.exposure;
        let eye = [light.adapt_speed, light.toe, light.bloom_threshold, light.bloom_scale, most, least];
        let light = [light.sunlight_scale, light.sky_scale, light.average, *saturation, *brightness, *contrast];
        let focus = [focus.strength, focus.distance, focus.range, focus.vignette_radius, focus.vignette_strength];
        (eye, light, *tint, focus)
    };
    let mode = add_mode(sum.focus.mode, space.focus.mode, part);
    let (mine, theirs) = (numbers(sum), numbers(space));
    let [adapt_speed, toe, bloom_threshold, bloom_scale, most, least] = add_all(mine.0, theirs.0, part);
    let [sunlight_scale, sky_scale, average, saturation, brightness, contrast] = add_all(mine.1, theirs.1, part);
    let [strength, distance, range, vignette_radius, vignette_strength] = add_all(mine.3, theirs.3, part);
    *sum = ImageSpace {
        light: ImageLight {
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            exposure: [most, least],
            sunlight_scale,
            sky_scale,
            average,
        },
        saturation,
        brightness,
        contrast,
        tint: add_all(mine.2, theirs.2, part),
        focus: Focus { strength, distance, range, mode, vignette_radius, vignette_strength },
        colors: None,
    };
}

fn add_all<const N: usize>(sum: [f32; N], values: [f32; N], part: f32) -> [f32; N] {
    std::array::from_fn(|place| part * values[place] + sum[place])
}

/// Adds the number that says what is blurred. Some of its bits are a radius, which is mixed, and the others are kept if
/// any part has them.
fn add_mode(sum: f32, mode: f32, part: f32) -> f32 {
    const RADIUS: u32 = 3;
    const IS_RADIUS: u32 = 0xf << RADIUS;
    let [sum, mode] = [sum, mode].map(|number| number as i64 as u32);
    let radius = (mode >> RADIUS) as f32 * part + (sum >> RADIUS) as f32;
    ((radius as u32) << RADIUS | (sum | mode) & !IS_RADIUS) as f32
}

#[cfg(test)]
mod tests {
    use f4_forms::{form::Link, sky::Climate, weather::Weather};

    use super::*;
    use crate::{
        sky::Change,
        testing::{forms, record},
    };

    #[test]
    fn looks_are_mixed() {
        let look = |id, saturation: f32, colors: &[u8]| {
            let old = [saturation, 1.0, 1.0].map(f32::to_le_bytes);
            record("IMGS", id, 0, &[("CNAM", old.as_flattened()), ("TX00", colors)])
        };
        let forms = forms(&[look(0x900, 1.0, b"a.dds\0"), look(0x901, 3.0, b"b.dds\0")]);
        let weather = |id| {
            let mut weather = Weather::default();
            weather.image_spaces = [Some(Link::new(FormId(id))); 8];
            weather
        };
        let (from, to) = (weather(0x900), weather(0x901));
        let climate = Climate { sunrise: [36, 36], sunset: [108, 108], ..Climate::default() };
        let sky = |progress| {
            let change = Some(Change { from: &from, progress });
            Sky { change, ..Sky::new(&to, &climate, 12.0) }.image_space(&forms).unwrap()
        };
        assert_eq!([0.0, 0.25, 1.0].map(|progress| sky(progress).saturation), [1.0, 1.5, 3.0]);
        assert_eq!([0.25, 0.75].map(|progress| sky(progress).colors.unwrap()), [r"a.dds", r"b.dds"].map(str::to_owned));
    }

    #[test]
    fn what_is_blurred_keeps_its_bits() {
        // Half of the radius 4, and then half of the radius 2.
        let sum = add_mode(0.0, 33.0, 0.5);
        assert_eq!([sum, add_mode(sum, 18.0, 0.5)], [17.0, 27.0]);
    }
}
