//! Critical hits that are saved up for V.A.T.S.

use super::{Host, Vitals};
use crate::{
    hud::{
        Scene, Widget,
        message::{MeterKind, Order},
        meter::Bar,
        modes::Part,
        panel::{Moment, Panel},
    },
    objects::Clip,
};

/// Shows how far the next critical hit is filled, and a star for each one that is saved up.
#[derive(Debug)]
pub struct CriticalMeter {
    bar: Bar,
    stars: Option<Clip>,
    percent: f32,
    /// Whether it stays on the screen.
    is_kept: bool,
}

impl CriticalMeter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let panel = scene.panel(clip, Part::CriticalMeter);
        let colors = scene.colors;
        let mut bar = Bar::new(scene.reach.movie, panel, &colors);
        scene.with_movie(|movie, game| bar.set_label(movie, "$CRIT", false, game));
        let stars = bar.panel.add_part(scene.reach.movie, "CritMeterStars_mc", &colors);
        // It is only shown when this changes.
        let percent = scene.reach.engine.vitals().critical;
        Self { bar, stars, percent, is_kept: false }
    }

    fn show<E: Host>(&mut self, vitals: &Vitals, now: &Moment, scene: &mut Scene<'_, '_, E>) {
        const FULL: f32 = 100.0;
        let stays = scene.reach.engine.meter_settings().staying.shorter.cast_unsigned();
        let (was_full, is_full) = (self.percent >= FULL, vitals.critical >= FULL);
        self.percent = vitals.critical;
        self.bar.fill(scene.reach.movie, self.percent);
        self.bar.panel.show_for(stays, now);
        let stars = [vitals.critical_hits.into(), vitals.most_critical_hits.into()];
        scene.with_movie(|movie, game| {
            if was_full != is_full {
                self.bar.set_flashing(movie, is_full, game);
            }
            if let Some(clip) = &self.stars {
                movie.invoke(clip.object(), "SetCritStars", &stars, game);
            }
        });
    }
}

impl<E: Host> Widget<E> for CriticalMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.bar.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let (now, vitals) = (scene.now, scene.reach.engine.vitals());
        if vitals.critical != self.percent || self.is_kept {
            self.show(&vitals, &now, scene);
        }
        self.bar.panel.update(scene.reach.movie, &now);
    }

    fn take(&mut self, order: &Order, _: &mut Scene<'_, '_, E>) -> bool {
        let Order::KeepMeter { meter: MeterKind::Critical, is_kept } = *order else { return false };
        self.is_kept = is_kept;
        if !is_kept {
            self.bar.panel.hide();
        }
        true
    }
}
