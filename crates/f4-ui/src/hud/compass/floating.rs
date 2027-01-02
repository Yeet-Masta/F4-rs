//! Markers that float in the world, where the camera sees what they are for.

use super::{Host, add_part, paint_only_parts};
use crate::{
    hud::{Scene, Widget, modes::Part, panel::Panel},
    movie::Movie,
    objects::{
        Clip,
        color::{GameColors, Tint},
    },
};

/// Shows the markers that [float](crate::hud::markers::Marker::floats).
#[derive(Debug)]
pub struct FloatingMarkers {
    panel: Panel,
    all: Vec<Float>,
}

/// One of them in the movie, which shows another marker later.
#[derive(Debug)]
struct Float {
    clip: Clip,
    /// Its number among the colored parts.
    part: usize,
    frame: &'static str,
    warns: bool,
}

impl FloatingMarkers {
    /// Makes them from what they are in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let mut panel = scene.panel(clip, Part::FloatingQuestMarkers);
        panel.set_shown(scene.reach.engine.compass().floating.is_shown);
        Self { panel, all: Vec::new() }
    }

    fn show<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        let engine = &*scene.reach.engine;
        let (settings, area) = (engine.compass().markers, engine.visible_area());
        let wanted: Vec<_> = engine.markers().iter().filter(|marker| marker.floats).copied().collect();
        // Of all that could be seen, so that none has to be made when the camera turns.
        let count = wanted.len();
        let view = engine.view().copied();
        let seen = wanted.into_iter().filter_map(|marker| {
            let place = marker.place_in_movie(view?.place(marker.position)?, &area, &settings)?;
            Some((marker, place))
        });
        let seen: Vec<_> = seen.collect();

        let (Self { panel, all }, colors) = (self, scene.colors);
        scene.with_movie(|movie, game| {
            let holder = panel.clip().clone();
            while all.len() < count {
                let Some((clip, part)) = add_part(panel, &holder, "FloatingTarget", movie, &colors, game) else {
                    break;
                };
                all.push(Float { clip, part, frame: "", warns: false });
            }
            let mut free = all.iter_mut().rev();
            for ((marker, [x, y]), float) in seen.iter().zip(&mut free) {
                let (has_new_frame, has_new_color) = (float.frame != marker.frame(), float.warns != marker.is_hostile);
                (float.frame, float.warns) = (marker.frame(), marker.is_hostile);
                if has_new_frame {
                    float.clip.stop_at(movie, float.frame, game);
                }
                if has_new_frame || has_new_color {
                    float.paint(panel, movie, &colors);
                }
                float.clip.place(movie, |placement| {
                    (placement.x, placement.y) = (*x, *y);
                    placement.set_alpha(marker.floating_alpha(&settings));
                });
            }
            for float in free {
                float.clip.place(movie, |placement| placement.set_alpha(0.0));
            }
        });
    }
}

impl Float {
    fn paint(&self, panel: &mut Panel, movie: &mut dyn Movie, colors: &GameColors) {
        let tint = if self.warns { Tint::Warning } else { Tint::Hud };
        panel.colored.parts[self.part].paint(movie, tint, 1.0, colors);
    }
}

impl<E: Host> Widget<E> for FloatingMarkers {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        paint_only_parts(&mut self.panel, scene.reach.movie, &scene.colors);
        self.panel.set_shown(scene.reach.engine.compass().floating.is_shown);
        if self.panel.can_be_seen(&scene.now) {
            self.show(scene);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
