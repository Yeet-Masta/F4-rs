//! How loud something is, as a factor for its samples and in hundredths of a decibel.
//!
//! Files say how much quieter a sound is in hundredths of a decibel: an attenuation of 600 halves it.

/// The factor below which the original makes no difference any more.
pub const SILENCE: f32 = 1e-5;

/// The greatest attenuation: that of [`SILENCE`].
pub const MAX_ATTENUATION: u16 = 10_000;

/// How much quieter a sound is with this factor. Factors above 1 count as 1.
pub fn attenuation_of(volume: f32) -> u16 {
    // Written out, as the original takes what is no number for silence.
    let volume = if volume > 1.0 {
        1.0
    } else if volume >= SILENCE {
        volume
    } else {
        SILENCE
    };
    ((volume.log10() * -2000.0) as u16).min(MAX_ATTENUATION)
}

/// The factor for a sound with this attenuation.
pub fn volume_of(attenuation: u16) -> f32 {
    10_f32.powf(f32::from(attenuation) * -0.0005)
}

/// The factor for a number of decibels.
pub fn volume_of_decibels(decibels: f32) -> f32 {
    10_f32.powf(decibels * 0.05)
}

/// The volume for the place of a control in the settings. Both go from 0 to 1.
pub fn volume_of_slider(place: f32) -> f32 {
    // A ninth, as the original rounds it.
    const NINTH: f32 = 0.111_111_11;
    (10_f32.powf(place) - 1.0) * NINTH
}

/// The place of a control in the settings for a volume.
pub fn slider_of_volume(volume: f32) -> f32 {
    (volume * 9.0 + 1.0).ln() * (1.0 / 10_f32.ln())
}

/// The factor for the samples of a sound: a volume, made quieter by several attenuations.
///
/// As the original does, this counts in whole hundredths of a decibel.
pub fn total(volume: f32, attenuations: impl IntoIterator<Item = u16>) -> f32 {
    let sum: u32 = attenuations.into_iter().map(u32::from).sum();
    volume_of((u32::from(attenuation_of(volume)) + sum).min(MAX_ATTENUATION.into()) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_decibels_are_half() {
        assert_eq!(attenuation_of(0.5), 602);
        assert!((volume_of(602) - 0.5).abs() < 1e-4);
        assert!((volume_of_decibels(-20.0) - 0.1).abs() < 1e-7);
    }

    #[test]
    fn volumes_end_at_silence_and_at_one() {
        assert_eq!([2.0, 1.0, 1e-5, 0.0, -1.0, f32::NAN].map(attenuation_of), [0, 0, 10_000, 10_000, 10_000, 10_000]);
        assert_eq!(total(1.0, [0, 0]), 1.0);
        assert_eq!(total(0.1, [1000, 2000]), volume_of(5000));
        assert_eq!(total(1.0, [u16::MAX, u16::MAX]), volume_of(MAX_ATTENUATION));
    }

    #[test]
    fn sliders_and_volumes_belong_together() {
        assert_eq!([0.0, 1.0].map(volume_of_slider), [0.0, 1.0]);
        for place in [0.1, 0.5, 0.9] {
            assert!((slider_of_volume(volume_of_slider(place)) - place).abs() < 1e-6);
        }
    }
}
