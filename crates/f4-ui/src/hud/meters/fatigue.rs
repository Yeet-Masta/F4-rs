//! That the player is tired.

use super::{Host, Yielding};
use crate::{
    hud::{Scene, Widget, modes::Part, panel::Panel, values::Watch},
    objects::Clip,
};

/// The player wants to do something for which they are too tired. Told each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooTired;

/// Says for a while that the player is [`TooTired`].
#[derive(Debug)]
pub struct FatigueWarning {
    panel: Panel,
    watch: Watch<TooTired>,
    yielding: Yielding,
}

impl FatigueWarning {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        // It has the modes of the meter of action points, as it stands beside that.
        let mut panel = scene.panel(clip, Part::ActionPointsMeter);
        let (colors, movie) = (scene.colors, &mut *scene.reach.movie);
        let text = panel.add_part(movie, "FatigueWarning_tf", &colors);
        panel.add_part(movie, "FatigueHead_mc", &colors);
        panel.set_warning(movie, true, &colors);
        if let Some(text) = text {
            text.show_text(movie, &scene.reach.engine.meter_settings().too_tired);
        }
        Self { panel, watch: Watch::default(), yielding: Yielding::default() }
    }
}

impl<E: Host> Widget<E> for FatigueWarning {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let now = self.yielding.moment(&mut self.panel, scene);
        if let Some(Some(TooTired)) = scene.news(&mut self.watch) {
            self.panel.show_for(scene.reach.engine.meter_settings().tuning.fatigue_stays, &now);
        }
        self.panel.update(scene.reach.movie, &now);
    }
}
