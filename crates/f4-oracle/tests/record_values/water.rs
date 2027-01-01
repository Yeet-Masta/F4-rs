//! Water.

use f4_formats::plugin::Tag;
use f4_forms::{Form, water::Water};
use f4_oracle::records::GameForm;

use crate::{Special, compare, compare_one, field, models::same_path, raw, shown, text};

pub const SPECIAL: Special = Special { least_version, ..Special::NONE };

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"WATR" => 120,
        _ => 0,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn water_means_the_same() {
    // SAFETY: the places and types are those of `TESWaterForm`.
    let same_water = |ours: &Form<Water>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!(shown(&ours.title), text(theirs, 0x28));
        for (place, texture) in ours.textures.iter().enumerate() {
            same_path(texture, theirs, 0x70 + place * 0x10);
        }
        assert_eq!([ours.opacity, ours.flags], theirs.get::<[u8; 2]>(0x98));
        assert_eq!([raw(ours.material), raw(ours.sound)], theirs.get::<[u64; 2]>(0xa0));
        assert_eq!(ours.weather_waters.map(raw), theirs.get::<[u64; 3]>(0x180));
        assert_eq!([raw(ours.drink_effect), raw(ours.touch_effect)], theirs.get::<[u64; 2]>(0x1c0));
        assert_eq!(raw(ours.image_space), theirs.get::<u64>(0x208));
        let velocities = [ours.velocity, ours.angular_velocity].map(|velocity| velocity.map(f32::to_bits));
        assert_eq!(velocities, theirs.get::<[[u32; 3]; 2]>(0x210));

        let look = &ours.look;
        let color = |color: [u8; 4]| f32::from_bits(u32::from_le_bytes(color));
        let numbers = [
            &[look.depth, color(look.shallow_color), color(look.deep_color), look.shallow_color_range][..],
            &[look.deep_color_range, look.shallow_alpha, look.deep_alpha, look.shallow_alpha_range],
            &[look.deep_alpha_range, color(look.underwater_color), look.underwater_amount, look.underwater_near],
            &[look.underwater_far, look.wave_strength, look.shallow_wave_falloff, look.deep_wave_falloff],
            &[look.reflection, look.fresnel, look.surface_effect_falloff, look.displacement_force],
            &[look.displacement_velocity, look.displacement_falloff, look.displacement_dampener],
            &[look.displacement_size, color(look.reflection_color), look.sun_specular_power],
            &[look.sun_specular_strength, look.sun_sparkle_power, look.sun_sparkle_strength, look.light_radius],
            &[look.light_brightness, look.shininess],
            &look.wind_directions,
            &look.wind_speeds,
            &look.amplitudes,
            &look.scales,
            &look.falloffs,
            &[look.silt_amount, color(look.light_silt_color), color(look.dark_silt_color)],
        ]
        .concat();
        assert_eq!(numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>(), theirs.get::<[u32; 50]>(0xb0));
        assert_eq!(look.has_reflections, theirs.get::<u8>(0x178) != 0);
    };
    compare::<Water>(&[b"FULL", b"NAM2", b"NAM3", b"NAM4"], &[], false, same_water);
    for data in [field(Tag(*b"DATA"), &[1; 201]), field(Tag(*b"DATA"), &[1; 2]), field(Tag(*b"TNAM"), &[1; 4])] {
        compare_one(131, &data, same_water);
    }
}
