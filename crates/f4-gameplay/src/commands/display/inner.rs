//! The images that a picture is made from, which one can look at with `ViewGBuffer`.

use f4_script::console::Call;

use super::{Parts, need, text};
use crate::commands::Running;

/// An image that the renderer makes on the way to a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InnerImage {
    /// The colors of things, without any light.
    Color,
    /// Where surfaces face.
    Normal,
    /// What surfaces reflect of their surroundings.
    Environment,
    /// Light that comes from everywhere.
    Ambient,
    /// What glows by itself.
    Glow,
    /// How everything has moved since the last picture.
    Motion,
    /// How far away everything is.
    Distance,
    /// Where reflections in the picture hit something.
    ReflectionHits,
    /// The colors of these reflections.
    ReflectionColor,
    /// The same, blurred.
    ReflectionBlur,
    /// The distances that they are searched in.
    ReflectionDistance,
    /// The light on surfaces.
    Light,
    /// The light that they reflect.
    Shine,
    /// The light on surfaces by the lamps that are worked out in tiles.
    TiledLight,
    /// The light that they reflect of those.
    TiledShine,
    /// Dark corners.
    Corners,
    /// Dark corners in half the size.
    HalfCorners,
    /// The map of the surroundings.
    LocalMap,
    /// The map of the surroundings with its colors.
    ColoredLocalMap,
    /// Where surfaces on that map face.
    LocalMapNormal,
    /// What was not seen yet on the map of the surroundings.
    Unseen,
    /// The same with its colors.
    ColoredUnseen,
    /// What is kept of the last pictures to smooth edges.
    LastPictures,
}

/// The images by what one types for them.
const NAMES: [(&str, InnerImage); 23] = [
    ("albedo", InnerImage::Color),
    ("normal", InnerImage::Normal),
    ("envmap", InnerImage::Environment),
    ("ambient", InnerImage::Ambient),
    ("emit", InnerImage::Glow),
    ("mv", InnerImage::Motion),
    ("ldepth", InnerImage::Distance),
    ("ssrnphit", InnerImage::ReflectionHits),
    ("ssrcolor", InnerImage::ReflectionColor),
    ("ssrblur", InnerImage::ReflectionBlur),
    ("ssrdepth", InnerImage::ReflectionDistance),
    ("diff", InnerImage::Light),
    ("spec", InnerImage::Shine),
    ("tilediff", InnerImage::TiledLight),
    ("tilespec", InnerImage::TiledShine),
    ("ao", InnerImage::Corners),
    ("ao2x", InnerImage::HalfCorners),
    ("local", InnerImage::LocalMap),
    ("clocal", InnerImage::ColoredLocalMap),
    ("clocalnorm", InnerImage::LocalMapNormal),
    ("fogofwar", InnerImage::Unseen),
    ("cfogofwar", InnerImage::ColoredUnseen),
    ("taa", InnerImage::LastPictures),
];

/// `ViewGBuffer`: shows an image, or the picture again if there is one already, whatever its name is.
pub(super) fn view(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    const HELP: &str = "\nView GBuffer textures\ngbuffer albedo \ngbuffer normal\ngbuffer ambient \ngbuffer emit \n\
                        gbuffer mv(Motion Vectors)";

    need(game, call, Parts::INNER_IMAGES)?;
    let shown = &mut game.engine.display.inner_image;
    let name = text(call, 0);
    if name.is_empty() {
        let line = if shown.take().is_some() { "\nGbuffer mode disabled" } else { HELP };
        game.lines.push(line.to_owned());
    } else if let Some((_, image)) = NAMES.iter().find(|(known, _)| *known == name) {
        *shown = if shown.is_some() { None } else { Some(*image) };
    }
    Some(())
}
