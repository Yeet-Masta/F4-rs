//! Action points.

use f4_core::name::Name;
use f4_forms::FormId;

use super::{Host, Vitals, limited, make_room, paint_parts};
use crate::{
    hud::{
        Place, Scene, Widget,
        message::{MeterKind, Order},
        meter::{Bar, Meter, ValueMeter},
        modes::{Mode, Part, shows_cockpit},
        panel::{Moment, Panel},
        values::Watch,
    },
    movie::{Movie, Value},
    objects::{
        self, Clip,
        color::{GameColors, Tint},
    },
};

/// The player has let go of the button for a heavy attack. Told each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeleeReleased;

/// What each planned action in V.A.T.S. costs, which the meter marks on its bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionPointCosts(pub Vec<f32>);

/// Shows action points while some are missing, and how much of them fatigue takes away.
#[derive(Debug)]
pub struct ActionPointsMeter {
    meter: ValueMeter,
    /// Whether it stays on the screen.
    is_kept: bool,
    costs: Watch<ActionPointCosts>,
    released: Watch<MeleeReleased>,
    /// Whether one has heard that there are too few. That is heard once for each heavy attack.
    was_heard: bool,
}

impl ActionPointsMeter {
    /// The actor value `ActionPoints`.
    const ACTION_POINTS: FormId = FormId(0x2d5);
    /// What one hears when there are too few.
    const TOO_FEW: &str = "UIActionPointsLow";

    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        const COSTS: &str = "ActionPointSegments_mc";
        const TINTS: [(&str, Tint); 5] = [
            ("DisplayText_tf", Tint::Hud),
            ("MeterBar_mc", Tint::Hud),
            ("Bracket_mc", Tint::Hud),
            ("Optional_mc", Tint::Warning),
            (COSTS, Tint::Warning),
        ];
        let panel = scene.panel(clip, Part::ActionPointsMeter);
        let (colors, staying) = (scene.colors, scene.reach.engine.meter_settings().staying);
        let mut bar = Bar::new(scene.reach.movie, panel, &colors);
        scene.with_movie(|movie, game| bar.set_label(movie, "$AP", false, game));
        let movie = &mut *scene.reach.movie;
        bar.panel.add_part(movie, COSTS, &colors);
        paint_parts(&mut bar.panel, movie, &colors, &TINTS);
        let meter = Meter::new(bar, MeterKind::ActionPoints, &staying);
        let meter =
            ValueMeter::new(movie, meter, Self::ACTION_POINTS, |function| Place::ActionPointsMeter.function(function));
        Self { meter, is_kept: false, costs: Watch::default(), released: Watch::default(), was_heard: false }
    }

    /// Shows how it is now. Without `always`, the meter stays away while nothing is missing.
    fn show<E: Host>(&mut self, always: bool, now: &Moment, scene: &mut Scene<'_, '_, E>) {
        let left = scene.reach.engine.vitals().action_points.percent_left();
        if always || left < 100.0 {
            self.meter.meter.show_percent(scene.reach.movie, left, now);
        } else {
            self.meter.meter.set_percent(scene.reach.movie, left, now);
        }
    }

    fn show_costs<E: Host>(&self, costs: &ActionPointCosts, scene: &mut Scene<'_, '_, E>) {
        scene.with_movie(|movie, game| {
            let list = movie.create_array(&[]);
            if let Some(list) = list.object() {
                for cost in &costs.0 {
                    objects::push(movie, list, (*cost).into());
                }
            }
            movie.invoke(self.meter.meter.bar.panel.clip().object(), "AddSegments", &[list], game);
        });
    }

    /// Plays the sound for too few action points, if the player sees the meter or the cockpit of power armor. A wide
    /// subtitle in front of the meter does not count.
    fn play_too_few<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        let sees_cockpit = scene.reach.engine.wears_power_armor()
            && scene.reach.engine.modes().get().is_some_and(|modes| shows_cockpit(modes));
        if !self.was_heard && (self.meter.meter.bar.panel.would_be_seen(&scene.now) || sees_cockpit) {
            self.was_heard = true;
            scene.play(Some(Name::new(Self::TOO_FEW)));
        }
    }

    fn look_for_release<E: Host>(&mut self, scene: &Scene<'_, '_, E>) {
        if scene.news(&mut self.released).is_some() {
            self.was_heard = false;
        }
    }
}

impl<E: Host> Widget<E> for ActionPointsMeter {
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
        self.look_for_release(scene);
        if let Some(Some(costs)) = scene.news(&mut self.costs) {
            self.show_costs(&costs, scene);
        }
        let now = scene.now;
        make_room(&mut self.meter.meter.bar.panel, scene);
        let Vitals { fatigue, .. } = scene.reach.engine.vitals();
        let covered = limited(fatigue / scene.reach.engine.meter_settings().tuning.lethal_fatigue, 1.0);
        self.meter.meter.bar.fill_second(scene.reach.movie, covered * 100.0);
        self.show(self.is_kept, &now, scene);
        self.meter.meter.bar.panel.update(scene.reach.movie, &now);
    }

    fn take(&mut self, order: &Order, scene: &mut Scene<'_, '_, E>) -> bool {
        let now = scene.now;
        if *order == Order::RefreshMeters {
            self.show(true, &now, scene);
            return false;
        }
        let left = scene.reach.engine.vitals().action_points.percent_left();
        let is_taken = scene.with_movie(|movie, game| self.meter.take(movie, order, left, &now, game)).is_taken;
        match order {
            Order::KeepMeter { is_kept, .. } if is_taken => self.is_kept = *is_kept,
            Order::FlashMeter(_) if is_taken => {
                self.look_for_release(scene);
                self.play_too_few(scene);
            }
            Order::KeepMeter { .. }
            | Order::FlashMeter(_)
            | Order::SetMode { .. }
            | Order::RefreshMeters
            | Order::ShowHit
            | Order::ShowLocation(_) => {}
        }
        is_taken
    }

    fn call(&mut self, function: &str, _: &[Value], scene: &mut Scene<'_, '_, E>) {
        // While it blinks, nothing is heard.
        self.meter.call(function, &scene.now);
    }
}
