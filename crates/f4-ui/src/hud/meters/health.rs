//! The player's health.

use f4_forms::FormId;

use super::{Host, Vitals, limited, make_room, paint_parts};
use crate::{
    hud::{
        Place, Scene, Widget,
        message::{MeterKind, Order},
        meter::{Bar, Meter, ValueMeter},
        modes::{Mode, Part},
        panel::{Moment, Panel},
        radiation::RadiationShare,
        values::Watch,
    },
    movie::{Movie, Value},
    objects::{
        Clip,
        color::{GameColors, Tint},
    },
};

/// Shows the player's health while some is missing, how much will come back, and how much radiation takes away.
#[derive(Debug)]
pub struct HealthMeter {
    meter: ValueMeter,
    /// Whether it stays on the screen.
    is_kept: bool,
    /// The bar for radiation, which grows from the other end.
    radiation_bar: Option<Clip>,
    radiation: Watch<RadiationShare>,
}

impl HealthMeter {
    /// The actor value `Health`.
    const HEALTH: FormId = FormId(0x2d4);

    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        const RADIATION: &str = "RadsBar_mc";
        const TINTS: [(&str, Tint); 5] = [
            ("DisplayText_tf", Tint::Hud),
            ("MeterBar_mc", Tint::Hud),
            ("Bracket_mc", Tint::Hud),
            ("Optional_mc", Tint::Hud),
            (RADIATION, Tint::Warning),
        ];
        let panel = scene.panel(clip, Part::HealthMeter);
        let (colors, staying) = (scene.colors, scene.reach.engine.meter_settings().staying);
        let mut bar = Bar::new(scene.reach.movie, panel, &colors);
        scene.with_movie(|movie, game| bar.set_label(movie, "$HP", false, game));
        let movie = &mut *scene.reach.movie;
        let radiation_bar = bar.panel.add_part(movie, RADIATION, &colors);
        paint_parts(&mut bar.panel, movie, &colors, &TINTS);
        show_radiation(movie, radiation_bar.as_ref(), 0.0);
        let meter = Meter::new(bar, MeterKind::Health, &staying);
        let meter = ValueMeter::new(movie, meter, Self::HEALTH, |function| Place::HealthMeter.function(function));
        Self { meter, is_kept: false, radiation_bar, radiation: Watch::default() }
    }

    /// Shows how it is now. Without `always`, the meter stays away while nothing is missing.
    fn show<E: Host>(&mut self, always: bool, now: &Moment, scene: &mut Scene<'_, '_, E>) {
        let Vitals { health, coming_health, .. } = scene.reach.engine.vitals();
        let (left, movie) = (health.percent_left(), &mut *scene.reach.movie);
        let coming = limited(coming_health * 100.0, 100.0);
        if always || coming > 0.0 || left < 100.0 {
            self.meter.meter.show_percent(movie, left, now);
            self.meter.meter.bar.fill_second(movie, (coming + left).min(100.0));
        } else {
            self.meter.meter.set_percent(movie, left, now);
        }
    }
}

fn show_radiation(movie: &mut dyn Movie, bar: Option<&Clip>, share: f32) {
    if let Some(bar) = bar {
        movie.set_member(bar.object(), "Percent", share.into());
    }
}

impl<E: Host> Widget<E> for HealthMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.meter.meter.bar.panel
    }

    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        // Only its parts have colors.
        self.meter.meter.bar.panel.colored.recolor(movie, colors);
    }

    fn set_modes(&mut self, modes: &[Mode], scene: &mut Scene<'_, '_, E>) {
        make_room(&mut self.meter.meter.bar.panel, scene);
        self.meter.meter.bar.panel.set_modes(scene.reach.movie, modes, &scene.now);
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let now = scene.now;
        make_room(&mut self.meter.meter.bar.panel, scene);
        if let Some(share) = scene.news(&mut self.radiation) {
            let share = share.map_or(0.0, |RadiationShare(share)| share);
            show_radiation(scene.reach.movie, self.radiation_bar.as_ref(), share);
        }
        self.show(self.is_kept, &now, scene);
        self.meter.meter.bar.panel.update(scene.reach.movie, &now);
    }

    fn take(&mut self, order: &Order, scene: &mut Scene<'_, '_, E>) -> bool {
        let now = scene.now;
        if *order == Order::RefreshMeters {
            self.show(true, &now, scene);
            return false;
        }
        let left = scene.reach.engine.vitals().health.percent_left();
        let taken = scene.with_movie(|movie, game| self.meter.take(movie, order, left, &now, game));
        if let (true, Order::KeepMeter { is_kept, .. }) = (taken.is_taken, order) {
            self.is_kept = *is_kept;
        }
        taken.is_taken
    }

    fn call(&mut self, function: &str, _: &[Value], scene: &mut Scene<'_, '_, E>) {
        // It has no sounds.
        self.meter.call(function, &scene.now);
    }
}
