//! The game as the parts of the HUD see it, if it has the [`Facts`].

use f4_core::name::Name;
use f4_forms::FormId;

use super::{Facts, Present, Suit};
use crate::{
    buttons::{self, Icons},
    hud::{
        self, Player,
        ammo::{self, Ammunition, Reloaded, Throwables, WeaponState},
        compass,
        crosshair::{self, Aim, IsCrime, Lens, Spread},
        effects::{self, EffectIcons},
        markers::{Area, Marker, View},
        messages::Note,
        meters::{self, ActionPointCosts, EnemyHealth, MeleeReleased, TooTired, Vitals},
        modes::Mode,
        notifications::{self, Counted, Told},
        panel::Moment,
        power_armor::{self, Change, Dial, Gauges, Scales},
        quick_container::{self, Contents},
        radiation::{self, Appearing, Radiation, RadiationShare},
        rollover::{self, Prompt, Remapped},
        subtitles::{LongSubtitle, WideSubtitle},
        values::{Fact, Knows},
        widgets::{Condition, Explosives, Hits, LightIsOn, LowBattery, Stealth},
    },
    stack::Surroundings,
};

/// What the whole HUD needs of the game: the [`Facts`], and somebody who does what the HUD wants.
///
/// The [colors](buttons::Host::colors) of menus are [`Facts::colors`].
pub trait Host: Surroundings + buttons::Host {
    /// What the HUD shows.
    fn facts(&self) -> &Facts;

    /// The same, to change it.
    fn facts_mut(&mut self) -> &mut Facts;

    /// See [`hud::Host::button_text`].
    fn button_text(&self, action: Name) -> String;

    /// See [`rollover::Host::icons`].
    fn icons(&self, action: Name) -> Icons;

    /// See [`hud::Host::stop_commanding`].
    fn stop_commanding(&mut self);

    /// See [`hud::Host::hud_opened`]. The facts find out anew what the player looks at.
    fn hud_opened(&mut self);

    /// See [`notifications::Host::play_form`].
    fn play_form(&mut self, sound: FormId);

    /// The player reads that they have a new level. The game explains how to choose a perk if they have not seen that yet.
    fn new_level_shown(&mut self);

    /// See [`power_armor::Host::load_cockpit`].
    fn load_cockpit(&mut self) -> bool;

    /// See [`power_armor::Host::turn`].
    fn turn(&mut self, dials: &[(Dial, f32)]);

    /// See [`power_armor::Host::change_cockpit`]. The HUD knows already whether the battery is low.
    fn change_cockpit(&mut self, change: Change);
}

fn present(host: &impl Host) -> &Present {
    &host.facts().present
}

macro_rules! knows {
    ($($type:ty: $facts:ident => $fact:expr),* $(,)?) => {$(
        impl<E: Host> Knows<$type> for E {
            fn fact(&self) -> &Fact<$type> {
                let $facts = self.facts();
                $fact
            }
        }
    )*};
}
knows! {
    Stealth: facts => &facts.stealth,
    Condition: facts => &facts.condition,
    LightIsOn: facts => &facts.light,
    LowBattery: facts => &facts.low_battery,
    Explosives: facts => &facts.explosives,
    Hits: facts => &facts.hits,
    EnemyHealth: facts => &facts.chooser.shown,
    Radiation: facts => &facts.exposure.radiation,
    RadiationShare: facts => &facts.exposure.share,
    MeleeReleased: facts => &facts.released,
    ActionPointCosts: facts => &facts.costs,
    TooTired: facts => &facts.tired,
    Counted: facts => facts.told.notifications.experience().shown(),
    Ammunition: facts => &facts.supply.ammunition,
    Throwables: facts => &facts.supply.throwables,
    Reloaded: facts => &facts.reloaded,
    WeaponState: facts => &facts.weapon,
    EffectIcons: facts => &facts.icons,
    LongSubtitle: facts => facts.told.subtitles.long(),
    WideSubtitle: facts => facts.told.subtitles.wide(),
    Aim: facts => &facts.finder.aim,
    IsCrime: facts => &facts.finder.is_crime,
    Prompt: facts => &facts.finder.prompt,
    Contents: facts => &facts.keeper.contents,
    Remapped: facts => &facts.remapped,
}

impl<E: Host> hud::Host for E {
    fn moment(&self) -> Moment {
        present(self).moment
    }

    fn settings(&self) -> &hud::Settings {
        &self.facts().settings.hud
    }

    fn player(&self) -> Player {
        present(self).player
    }

    fn modes(&mut self) -> &mut Fact<Vec<Mode>> {
        &mut self.facts_mut().modes
    }

    fn button_text(&self, action: Name) -> String {
        Host::button_text(self, action)
    }

    fn stop_commanding(&mut self) {
        Host::stop_commanding(self);
    }

    fn hud_opened(&mut self) {
        self.facts_mut().look_again();
        Host::hud_opened(self);
    }
}

impl<E: Host> power_armor::Host for E {
    fn gauges(&self) -> Gauges {
        let Facts { present, exposure, .. } = self.facts();
        let Present { vitals: Vitals { health, action_points, fatigue, .. }, camera, radiation, .. } = *present;
        let Suit { battery, batteries, pieces } = present.suit;
        Gauges {
            heading: camera.heading,
            health,
            action_points,
            radiation,
            fatigue,
            battery,
            batteries,
            pieces,
            exposure: exposure.radiation.get().map(|Radiation(radiation)| *radiation),
            radiation_sources: exposure.sources.get().map_or(0, |sources| sources.0),
        }
    }

    fn scales(&self) -> &Scales {
        &self.facts().settings.scales
    }

    fn wears_power_armor(&self) -> bool {
        present(self).player.wears_power_armor
    }

    fn is_first_person(&self) -> bool {
        present(self).camera.is_first_person
    }

    fn load_cockpit(&mut self) -> bool {
        Host::load_cockpit(self)
    }

    fn turn(&mut self, dials: &[(Dial, f32)]) {
        Host::turn(self, dials);
    }

    fn change_cockpit(&mut self, change: Change) {
        if let Change::LowBattery(is_low) = change {
            self.facts_mut().low_battery.tell(LowBattery(is_low));
        }
        Host::change_cockpit(self, change);
    }
}

impl<E: Host> meters::Host for E {
    fn vitals(&self) -> Vitals {
        present(self).vitals
    }

    fn meter_settings(&self) -> &meters::Settings {
        &self.facts().settings.meters
    }

    fn show_new_level(&mut self, message: String) {
        self.facts_mut().note(Note::new(message));
        self.new_level_shown();
    }
}

impl<E: Host> radiation::Host for E {
    fn appearing(&self) -> Appearing {
        self.facts().settings.appearing
    }
}

impl<E: Host> ammo::Host for E {
    fn showing(&self) -> ammo::Showing {
        self.facts().settings.ammunition
    }
}

impl<E: Host> effects::Host for E {
    fn effect_colors(&self) -> effects::Colors {
        self.facts().settings.effect_colors
    }
}

impl<E: Host> notifications::Host for E {
    fn told(&mut self) -> &mut Told {
        &mut self.facts_mut().told
    }

    fn play_form(&mut self, sound: FormId) {
        Host::play_form(self, sound);
    }
}

impl<E: Host> compass::Host for E {
    fn compass(&self) -> &compass::Settings {
        &self.facts().settings.compass
    }

    fn markers(&self) -> &[Marker] {
        &self.facts().nearby.markers
    }

    fn direction(&self) -> f32 {
        let camera = &present(self).camera;
        camera.heading + camera.north
    }

    fn shows_waiting(&self) -> bool {
        present(self).shows_waiting
    }

    fn view(&self) -> Option<&View> {
        present(self).camera.view.as_ref()
    }

    fn visible_area(&self) -> Area {
        present(self).screen.area
    }
}

impl<E: Host> crosshair::Host for E {
    fn crosshair(&self) -> &crosshair::Settings {
        &self.facts().settings.crosshair
    }

    fn is_mounted(&self) -> bool {
        present(self).is_mounted
    }

    fn spread(&self) -> Option<Spread> {
        present(self).spread
    }

    fn lens(&self) -> Lens {
        present(self).camera.lens
    }

    fn screen_width(&self) -> u32 {
        present(self).screen.width
    }

    fn visible_area(&self) -> Area {
        present(self).screen.area
    }
}

impl<E: Host> rollover::Host for E {
    fn icons(&self, action: Name) -> Icons {
        Host::icons(self, action)
    }
}

impl<E: Host> quick_container::Host for E {
    fn quick_container(&self) -> &quick_container::Settings {
        &self.facts().settings.list
    }
}
