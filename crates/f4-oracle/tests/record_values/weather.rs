//! Weather and climates.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    global::Global,
    sky::{Climate, ClimateWeather},
    weather::{CloudLayer, Weather, WeatherNumbers},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, compare_one, field,
    labels::{WEATHER_AND_GLOBAL, make_labels},
    linked, list,
    models::{same_model, same_path},
    raw, raw_all,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"WTHR", b"UNAM") => Some(12 + has(130, 12)),
        _ => None,
    }
}

/// The first of 256 numbers of forms that the game finds a weather for, and behind them of ones with a global.
pub const WEATHERS: u32 = 0xf1_2300;

/// Lets the game find a weather and a global in this thread, which it wants to have when it reads a climate.
pub fn make_weathers() {
    make_labels();
    let weather = game().load_form(Tag(*b"WTHR"), 131, &[]).address;
    let global = game().load_form(Global::TAG, 131, &[]).address;
    WEATHER_AND_GLOBAL.set(Some([weather, global]));
}

fn same_climate(ours: &Form<Climate>, theirs: &GameForm) {
    let ours = &ours.data;
    same_path(&ours.night_sky, theirs, 0x28);
    same_path(&ours.sun, theirs, 0x68);
    same_path(&ours.sun_glare, theirs, 0x78);
    let ([rise, risen], [set, gone]) = (ours.sunrise, ours.sunset);
    // SAFETY: the places and types are those of `TESClimate`.
    unsafe { assert_eq!([rise, risen, set, gone, ours.volatility, ours.moons], theirs.get::<[u8; 6]>(0x80)) };
    same_weathers(&ours.weathers, theirs, 0x50);
}

pub fn same_weathers(ours: &[ClimateWeather], theirs: &GameForm, offset: usize) {
    let is = |id: u32, kind: u32| id & 0xff_ff00 == WEATHERS + kind * 0x100;
    // The port keeps those that do not exist until all plugins are read.
    let weathers = ours.iter().filter(|weather| linked::is_linked() || is(weather.weather.id.0, 0));
    let has_global = |id: u32| if linked::is_linked() { id != 0 } else { is(id, 1) };
    let weathers: Vec<_> = weathers.map(|ours| (ours.chance, has_global(raw(ours.chance_from) as u32))).collect();
    // SAFETY: the places and types are those of `WeatherEntry`.
    let theirs =
        list(theirs, offset).into_iter().map(|theirs| unsafe { (theirs.get(8), theirs.get::<u64>(0x10) != 0) });
    assert_eq!(weathers, theirs.collect::<Vec<_>>());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn climates_mean_the_same() {
    make_weathers();
    compare::<Climate>(&[b"MODL", b"MODT", b"FNAM", b"GNAM"], &[], false, same_climate);
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..random.below(3) {
            let entries = (0..random.below(9)).flat_map(|_| {
                let kind = |random: &mut Random| WEATHERS + random.below(5) / 2 * 0x100 + random.below(256);
                [kind(&mut random), random.below(4), kind(&mut random)]
            });
            let mut value: Vec<u8> = entries.flat_map(u32::to_le_bytes).collect();
            // A part of another one.
            value.extend(vec![1; random.below(3) as usize * 4]);
            data.extend(field(Tag(*b"WLST"), &value));
        }
        compare_one(131, &data, same_climate);
    }
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_weather(ours: &Form<Weather>, theirs: &GameForm) {
    // SAFETY, for all of these: the places and types are those of `TESWeather`.
    let same = |ours: &[f32], offset: usize| {
        let theirs: Vec<u32> = (0..ours.len()).map(|place| unsafe { theirs.get(offset + place * 4) }).collect();
        assert_eq!(ours.iter().map(|number| number.to_bits()).collect::<Vec<_>>(), theirs, "at {offset:x}");
    };
    let ours = &ours.data;
    assert_eq!(ours.clouds.len(), 32);
    for (place, CloudLayer { texture, speed, colors, alphas }) in ours.clouds.iter().enumerate() {
        same_path(texture, theirs, 0x30 + place * 0x10);
        unsafe {
            assert_eq!(*speed, [theirs.get::<u8>(0x248 + place), theirs.get::<u8>(0x228 + place)]);
            assert_eq!(*colors, theirs.get::<[[u8; 4]; 8]>(0x268 + place * 0x20));
        }
        same(alphas, 0x668 + place * 0x20);
    }
    let WeatherNumbers { wind_speed, old_cloud_speed: [first, second], transition, .. } = ours.numbers;
    let WeatherNumbers { sun_glare, sun_damage, precipitation, thunder, thunder_frequency, .. } = ours.numbers;
    let WeatherNumbers { flags, lightning, effect, wind_direction, wind_direction_range, .. } = ours.numbers;
    unsafe {
        assert_eq!((ours.hidden_clouds, ours.cloud_count), (theirs.get(0xa68), theirs.get(0xdf0)));
        let numbers = [wind_speed, first, second, transition, sun_glare, sun_damage];
        assert_eq!((numbers, precipitation, thunder), (theirs.get(0xa6c), theirs.get(0xa72), theirs.get(0xa74)));
        assert_eq!(([thunder_frequency, flags], lightning), (theirs.get(0xa76), theirs.get(0xa78)));
        let wind = [wind_direction, wind_direction_range, ours.numbers.wind_turbulence];
        assert_eq!((effect, wind), (theirs.get(0xa7b), theirs.get(0xa7d)));
        assert_eq!(ours.colors, theirs.get::<[[[u8; 4]; 8]; 19]>(0xac8));
    }
    let [day, night] = &ours.fog;
    let fog = [&day.distance[..], &night.distance, &[day.power, night.power, day.limit, night.limit], &day.border];
    let more_fog = [&night.border[..], &[day.high_density, night.high_density], &day.far_border, &night.far_border];
    same(&[fog.concat(), more_fog.concat()].concat(), 0xa80);
    same(ours.fog_color_scales.as_flattened(), 0xd28);
    same(&[ours.volatility, ours.visibility], 0xfb0);
    for (place, spell) in ours.spells.iter().enumerate() {
        let theirs = unsafe { (theirs.get(0xda8 + place * 0x10), theirs.get(0xdb0 + place * 0x10)) };
        assert_eq!((raw(spell.spell), spell.threshold.to_bits()), theirs);
    }
    for (place, light) in ours.ambient.iter().enumerate() {
        let mut colors = [[0; 4]; 7];
        colors[..6].copy_from_slice(light.colors.as_flattened());
        colors[6] = light.shine;
        assert_eq!(colors, unsafe { theirs.get::<[[u8; 4]; 7]>(0xe78 + place * 0x20) }, "light {place}");
        same(&[light.fresnel], 0xe94 + place * 0x20);
    }
    same_model(&ours.aurora, theirs, 0xf78);
    unsafe {
        assert_eq!(ours.image_spaces.map(raw), theirs.get::<[u64; 8]>(0xdf8));
        assert_eq!(ours.god_rays.map(raw), theirs.get::<[u64; 8]>(0xe38));
        assert_eq!(raw(ours.sun_flare), theirs.get::<u64>(0xfa8));
        assert_eq!([raw(ours.precipitation), raw(ours.effect)], theirs.get::<[u64; 2]>(0xfb8));
        assert_eq!(raw_all(&ours.sky_objects), theirs.array::<u64>(0xdd8));
        let sounds: Vec<(u64, u32)> = list(theirs, 0xdc8).iter().map(|sound| (sound.get(0), sound.get(8))).collect();
        assert_eq!(ours.sounds.iter().map(|sound| (raw(sound.sound), sound.kind)).collect::<Vec<_>>(), sounds);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weather_means_the_same() {
    let mut texts: Vec<[u8; 4]> = (b'0'..b'P').map(|layer| [layer, b'0', b'T', b'X']).collect();
    texts.extend([*b"MODL", *b"MODT"]);
    let texts: Vec<_> = texts.iter().collect();
    compare::<Weather>(&texts, &[], false, same_weather);
    let mut random = Random::new(1);
    let fields: [(&[u8; 4], &[usize]); 22] = [
        (b"NAM0", &[272, 544, 608]),
        (b"NAM1", &[4]),
        (b"NAM2", &[32]),
        (b"NAM3", &[32]),
        (b"NAM4", &[128]),
        (b"FNAM", &[32, 56, 72]),
        (b"DATA", &[17, 19, 20]),
        (b"DALC", &[32]),
        (b"ONAM", &[4, 32]),
        (b"QNAM", &[32]),
        (b"RNAM", &[32]),
        (b"PNAM", &[512, 1024]),
        (b"JNAM", &[512, 1024]),
        (b"IMSP", &[16, 32]),
        (b"WGDR", &[32]),
        (b"SNAM", &[8]),
        (b"TNAM", &[4]),
        (b"UNAM", &[24]),
        (b"ANAM", &[1]),
        (b"BNAM", &[1]),
        (b"00TX", &[1]),
        (b"ENAM", &[1]),
    ];
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(9) {
            let (tag, sizes) = fields[random.below(fields.len() as u32) as usize];
            let size = sizes[random.below(sizes.len() as u32) as usize];
            let mut value: Vec<u8> = (0..size).map(|_| random.below(256) as u8).collect();
            if size == 1 {
                value = vec![b'a' + random.below(26) as u8, 0];
            }
            if tag == b"JNAM" {
                // No processor says which one of two broken numbers their sum is.
                value.chunks_mut(4).for_each(|number| number[3] &= 0x3f);
            }
            data.extend(field(Tag(*tag), &value));
        }
        let version = if random.below(2) == 0 { 129 } else { 131 };
        compare_one(version, &data, same_weather);
    }
}
