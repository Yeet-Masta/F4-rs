//! Experience that the player gets.

use std::sync::Arc;

use f4_core::name::Name;

use super::{Host, limited};
use crate::{
    hud::{Scene, Widget, modes::Part, notifications::Counted, panel::Panel, values::Watch},
    objects::Clip,
};

/// Shows experience that is [`Counted`] with a bar and a number.
#[derive(Debug)]
pub struct ExperienceMeter {
    panel: Panel,
    watch: Watch<Counted>,
    bar: Option<Clip>,
    /// What moves at a new level.
    level_up: Option<Clip>,
    number: Option<Clip>,
    /// Whether it is shown together with the news that it is for. Then it goes slowly.
    comes_with_news: bool,
}

impl ExperienceMeter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let movie = &mut *scene.reach.movie;
        // One of these names is misspelled in the movie.
        let [word, bar, level_up, number] =
            ["xptext", "LevelUPBar", "LeveUpTextClip", "NumberText"].map(|name| clip.part(movie, name));
        if let Some(word) = word {
            word.show_text(movie, &scene.reach.engine.meter_settings().experience);
        }
        let panel = scene.panel(clip, Part::ExperienceMeter);
        Self { panel, watch: Watch::default(), bar, level_up, number, comes_with_news: false }
    }

    fn show<E: Host>(&mut self, counted: Counted, scene: &mut Scene<'_, '_, E>) {
        let Counted { points, progress, reaches_level, comes_with_news } = counted;
        let filled = filled(progress, scene.reach.engine.meter_settings().tuning.wraps_levels);
        if let Some(number) = &self.number {
            number.show_text(scene.reach.movie, &format!("{points:04}"));
        }
        if let Some(bar) = &self.bar {
            scene.reach.movie.set_member(bar.object(), "Percent", filled.into());
        }
        self.comes_with_news = comes_with_news;
        if reaches_level {
            self.show_new_level(scene);
        }
        self.panel.fade_speed = scene.settings().fading.speed;
        self.panel.show();
    }

    fn show_new_level<E: Host>(&self, scene: &mut Scene<'_, '_, E>) {
        let level = scene.reach.engine.vitals().level;
        scene.reach.engine.show_new_level(format!("$$YOU'VE_REACHED_LEVEL {level}."));
        if let Some(text) = &self.level_up {
            let level_up = Arc::clone(&scene.reach.engine.meter_settings().level_up);
            scene.with_movie(|movie, game| movie.invoke(text.object(), "AnimateText", &[level_up.into()], game));
        }
        scene.play(Some(Name::new("UILevelUpText")));
    }
}

/// The share of the bar that is filled. If it `wraps`, it begins anew after each level.
fn filled(progress: f32, wraps: bool) -> f32 {
    match (wraps, progress) {
        (true, 0.0..=1.0) => progress,
        (true, 1.0..) => progress % 1.0,
        (true, _) => progress % 1.0 + 1.0,
        (false, _) => limited(progress, 1.0),
    }
}

impl<E: Host> Widget<E> for ExperienceMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(counted)) => self.show(counted, scene),
            Some(None) => {
                self.panel.fade_speed = if self.comes_with_news {
                    scene.reach.engine.meter_settings().tuning.quest_fade_speed
                } else {
                    scene.settings().fading.speed
                };
                self.panel.hide();
            }
            None => {}
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

#[cfg(test)]
mod tests {
    use super::filled;

    #[test]
    fn a_bar_begins_anew_after_each_level() {
        assert_eq!(
            [0.0, 0.25, 1.0, 1.25, 2.5, -0.25].map(|share| filled(share, true)),
            [0.0, 0.25, 1.0, 0.25, 0.5, 0.75]
        );
        assert_eq!([0.25, 1.25, -0.25, f32::NAN].map(|share| filled(share, false)), [0.25, 1.0, 0.0, 0.0]);
    }
}
