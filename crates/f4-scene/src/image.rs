//! What is done to the whole picture of a cell.

use f4_forms::{Forms, cell::Cell, form::FormId, image::ImageSpace};
use f4_render::finish_pass::Finish;

/// How the picture of a room looks. Rooms that do not say it share one record, which must be there.
///
/// Rooms where one sees the sky get this from the weather in the original.
pub fn space<'a>(cell: &Cell, forms: &'a Forms) -> Option<&'a ImageSpace> {
    const USUAL: FormId = FormId(0x167);
    let own = cell.image_space.and_then(|space| forms.get(space));
    own.or_else(|| forms.image_spaces.get(USUAL)).map(|form| &form.data)
}

/// The numbers of a look that the last steps for a picture need.
pub fn finish(space: &ImageSpace) -> Finish {
    let ImageSpace { light, saturation, brightness, contrast, tint, .. } = space;
    Finish {
        exposure: light.exposure,
        average: light.average,
        adapt_speed: light.adapt_speed,
        toe: light.toe,
        bloom_threshold: light.bloom_threshold,
        bloom_scale: light.bloom_scale,
        saturation: *saturation,
        brightness: *brightness,
        contrast: *contrast,
        tint: *tint,
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::form::Link;

    use super::*;
    use crate::testing::{forms, record};

    #[test]
    fn rooms_share_one_look() {
        let look = |id, saturation: f32| record("IMGS", id, 0, &[("CNAM", &saturation.to_le_bytes())]);
        let forms = forms(&[look(0x167, 0.25), look(0x900, 0.75)]);
        let saturation = |own: Option<u32>| {
            let mut cell = Cell::default();
            cell.image_space = own.map(|id| Link::new(FormId(id)));
            finish(space(&cell, &forms).unwrap()).saturation
        };
        assert_eq!([None, Some(0x900), Some(0x901)].map(saturation), [0.25, 0.75, 0.25]);
    }
}
