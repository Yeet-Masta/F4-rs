//! The health of an enemy.

use std::sync::Arc;

use super::Host;
use crate::{
    hud::{
        Scene, Widget,
        message::{MeterKind, Order},
        meter::Bar,
        modes::Part,
        panel::Panel,
        values::Watch,
    },
    movie::Movie,
    objects::Clip,
};

/// What one sees about somebody whom the player fights or aims at. [`Chooser`](super::target::Chooser) finds it out.
#[derive(Clone, Debug, PartialEq)]
pub struct EnemyHealth {
    /// The name.
    pub name: Arc<str>,
    /// How much health is left, in percent.
    pub percent: f32,
    /// In V.A.T.S., the health before the planned shots, in percent. It is behind the other one.
    pub percent_behind: f32,
    /// Whether it has the color of warnings, as with an enemy.
    pub warns: bool,
    /// Whether there is a star for a legendary enemy.
    pub is_legendary: bool,
    /// Whether there is a skull, as the enemy is much stronger.
    pub is_strong: bool,
}

/// Shows the health of an enemy, while there is an [`EnemyHealth`].
#[derive(Debug)]
pub struct EnemyHealthMeter {
    bar: Bar,
    watch: Watch<EnemyHealth>,
    name: Option<Clip>,
    star: Option<Clip>,
    skull: Option<Clip>,
    /// The width of the star, in pixels of the movie.
    star_width: f32,
}

impl EnemyHealthMeter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let panel = scene.panel(clip, Part::EnemyHealthMeter);
        let (colors, movie) = (scene.colors, &mut *scene.reach.movie);
        let mut bar = Bar::new(movie, panel, &colors);
        let [star, skull] = ["LegendaryIcon_mc", "SkullIcon_mc"].map(|name| bar.panel.add_part(movie, name, &colors));
        let star_width = star.as_ref().map_or(0.0, |star| number(movie, star, "width"));
        let name = bar.panel.clip().part(movie, "DisplayText_tf");
        if let Some(name) = &name {
            movie.set_member(name.object(), "autoSize", "center".into());
        }
        scene.with_movie(|movie, game| bar.set_label(movie, "", false, game));
        bar.fill_second(scene.reach.movie, 0.0);
        Self { bar, watch: Watch::default(), name, star, skull, star_width }
    }

    fn show<E: Host>(&mut self, enemy: &EnemyHealth, scene: &mut Scene<'_, '_, E>) {
        let between_icons = scene.reach.engine.meter_settings().tuning.between_icons;
        self.bar.panel.show();
        scene.with_movie(|movie, game| self.bar.set_label(movie, &enemy.name, true, game));
        let movie = &mut *scene.reach.movie;
        self.bar.fill(movie, enemy.percent);
        self.bar.fill_second(movie, enemy.percent_behind);
        self.bar.panel.set_warning(movie, enemy.warns, &scene.colors);

        // The icons stand behind the name, in a row.
        let mut x = self.name.as_ref().map_or(0.0, |name| number(movie, name, "width") + number(movie, name, "x"));
        for (icon, is_shown, width) in
            [(&self.star, enemy.is_legendary, self.star_width), (&self.skull, enemy.is_strong, 0.0)]
        {
            let Some(icon) = icon else { continue };
            movie.set_member(icon.object(), "visible", is_shown.into());
            if is_shown {
                movie.set_member(icon.object(), "x", x.into());
                x += between_icons + width;
            }
        }
    }
}

fn number(movie: &mut dyn Movie, clip: &Clip, name: &str) -> f32 {
    movie.member(clip.object(), name).number()
}

impl<E: Host> Widget<E> for EnemyHealthMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.bar.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(enemy)) => self.show(&enemy, scene),
            Some(None) => self.bar.panel.hide(),
            None => {}
        }
        self.bar.panel.update(scene.reach.movie, &scene.now);
    }

    fn take(&mut self, order: &Order, _: &mut Scene<'_, '_, E>) -> bool {
        // It stays for as long as there is an enemy, whatever the order says.
        matches!(order, Order::KeepMeter { meter: MeterKind::EnemyHealth, .. })
    }
}
