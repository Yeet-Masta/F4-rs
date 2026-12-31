//! Materials of the owner's `Data` folder.

use f4_formats::material::{Effect, Surface};
use f4_oracle::data::check_archived;

#[test]
#[ignore = "needs the game's files"]
fn every_material_can_be_read() {
    let count = check_archived(".bgsm", |_, contents| {
        let surface = Surface::read(&contents).map_err(|error| error.to_string())?;
        let color = surface.parts.specular_color;
        if color.min_element() < 0.0 || !surface.common.alpha.is_finite() {
            return Err(format!("{surface:?}"));
        }
        Ok(())
    });
    assert!(count >= 8_330, "only {count} surfaces");

    let count = check_archived(".bgem", |_, contents| {
        let effect = Effect::read(&contents).map_err(|error| error.to_string())?;
        let falloff = effect.parts.falloff_range;
        if falloff.start.abs() > 1.0 || falloff.stop.abs() > 1.0 {
            return Err(format!("angles {falloff:?}"));
        }
        Ok(())
    });
    assert!(count >= 698, "only {count} effects");
}
