//! Faces and voices of the owner's `Data` folder.

use f4_formats::{
    face::{FaceShape, read_emotions},
    sound::{Coding, Sound},
    voice::Voice,
};
use f4_oracle::data::check_archived;

#[test]
#[ignore = "needs the game's files"]
fn every_face_can_be_read() {
    let count = check_archived(".tri", |_, contents| {
        let face = FaceShape::read(&contents).map_err(|error| error.to_string())?;
        let vertices = face.triangles.iter().flatten().all(|&vertex| (vertex as usize) < face.vertices.len());
        let points = face.texture_triangles.iter().flatten().all(|&point| (point as usize) < face.texture_points.len());
        if !vertices || !points || face.morphs.iter().any(|morph| morph.name.is_empty() || !morph.scale.is_finite()) {
            return Err("a triangle or expression is wrong".into());
        }
        Ok(())
    });
    assert_eq!(count, 79);

    let count = check_archived("faceemotions.bin", |_, contents| {
        let emotions = read_emotions(&contents).map_err(|error| error.to_string())?;
        let strengths = emotions.iter().flat_map(|emotion| emotion.expressions);
        if emotions.len() != 301 || strengths.into_iter().any(|strength| !(0.0..=1.0).contains(&strength)) {
            return Err(format!("{} emotions", emotions.len()));
        }
        Ok(())
    });
    assert_eq!(count, 1);
}

#[test]
#[ignore = "needs the game's files"]
fn every_voice_can_be_read() {
    let count = check_archived(".fuz", |_, contents| {
        let voice = Voice::read(&contents).map_err(|error| error.to_string())?;
        let sound = Sound::read(voice.sound).map_err(|error| error.to_string())?;
        if !matches!(&sound.coding, Coding::Packed(packets) if packets.len() * usize::from(sound.block) == sound.data.len())
        {
            return Err(format!("{:?} with {} bytes", sound.coding, sound.data.len()));
        }
        for (mouth, gestures) in voice.lips.iter().flat_map(f4_formats::voice::Lips::frames) {
            if mouth.iter().chain(gestures).any(|value| !value.is_finite() || value.abs() > 1000.0) {
                return Err(format!("{mouth:?} {gestures:?}"));
            }
        }
        Ok(())
    });
    assert!(count >= 158_065, "only {count}");
}

#[test]
#[ignore = "needs the game's files"]
fn every_sound_can_be_read() {
    for (extension, least) in [(".xwm", 9_928), (".wav", 2_436)] {
        let count = check_archived(extension, |_, contents| {
            let sound = Sound::read(&contents).map_err(|error| error.to_string())?;
            let block = usize::from(sound.block);
            let samples = sound.data.len() / block;
            let right = match &sound.coding {
                Coding::Packed(packets) => packets.len() == samples && packets.is_sorted(),
                Coding::Plain(bits) => usize::from(sound.channels * bits / 8) == block,
            };
            if !right || sound.data.len() % block != 0 || sound.repeat.is_some_and(|[start, end]| start > end) {
                return Err(format!("{:?}, {samples} samples, repeats {:?}", sound.coding, sound.repeat));
            }
            Ok(())
        });
        assert!(count >= least, "only {count}");
    }
}
