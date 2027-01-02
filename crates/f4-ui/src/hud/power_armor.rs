//! The cockpit of power armor: where its needles, counters and lamps stand.
//!
//! The cockpit is a model with a behavior graph. The game sets variables of that graph, a [`Dial`] for each thing that
//! moves, and the graph turns them into movement. This is only about these numbers, and about when one sees the cockpit.

use f4_core::{name::Name, settings::settings};
use f4_world::{Message, MessageKind};

use super::{
    Make, Scene, Widget,
    meter::percent_left,
    modes::{Mode, shows_cockpit},
    values::{Fact, Knows, Watch},
    widgets::LightIsOn,
};
use crate::{
    hud,
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::Value,
    names::{GameMenu, Named, named},
    objects::Clip,
};

named! {
    /// A variable of the cockpit's graph. Mods that replace the cockpit have them, too.
    pub enum Dial {
        /// Where the player looks, from 1 to 0 once around.
        Compass = "fHUD_CompassDial",
        /// Health, from 0 to 1.
        Health = "fHUD_HPDial",
        /// Action points, from 0 to 1. The name comes from older versions of the game.
        ActionPoints = "fHUD_PowerDial",
        /// How much of the health is not lost to radiation, from 0 to 1.
        MostHealth = "fHUD_MaxPowerDial",
        /// How many of the action points are not lost to fatigue, from 0 to 1.
        MostActionPoints = "fHUD_FatigueDial",
        /// What is left in the battery, from 0 to 1.
        Battery = "fHUD_RadioDial",
        /// How strong radiation is here, from 0 to 1.
        Radiation = "fHUD_RadsDial",
        /// The tens of the batteries that the player has with them.
        BatteriesTens = "fHUD_RadsCounterTens",
        /// The ones of these batteries.
        BatteriesOnes = "fHUD_RadsCounterOnes",
        /// The hundreds of the ammunition in the weapon.
        LoadedHundreds = "fHUD_ClipCounterHunds",
        /// The tens of it.
        LoadedTens = "fHUD_ClipCounterTens",
        /// The ones of it.
        LoadedOnes = "fHUD_ClipCounterOnes",
        /// The hundreds of the ammunition that is left.
        ReserveHundreds = "fHUD_AmmoCounterHunds",
        /// The tens of it.
        ReserveTens = "fHUD_AmmoCounterTens",
        /// The ones of it.
        ReserveOnes = "fHUD_AmmoCounterOnes",
        /// 1 if the lamp for the helmet is red.
        HeadColor = "fHUD_cHeadColor",
        /// 1 if the lamp for the helmet is on.
        HeadLamp = "fHUD_cHeadLamp",
        /// 1 if the lamp for the torso is red.
        TorsoColor = "fHUD_cTorsoColor",
        /// 1 if the lamp for the torso is on.
        TorsoLamp = "fHUD_cTorsoLamp",
        /// 1 if the lamp for the left arm is red.
        LeftArmColor = "fHUD_cArmLColor",
        /// 1 if the lamp for the left arm is on.
        LeftArmLamp = "fHUD_cArmLLamp",
        /// 1 if the lamp for the right arm is red.
        RightArmColor = "fHUD_cArmRColor",
        /// 1 if the lamp for the right arm is on.
        RightArmLamp = "fHUD_cArmRLamp",
        /// 1 if the lamp for the left leg is red.
        LeftLegColor = "fHUD_cLegLColor",
        /// 1 if the lamp for the left leg is on.
        LeftLegLamp = "fHUD_cLegLLamp",
        /// 1 if the lamp for the right leg is red.
        RightLegColor = "fHUD_cLegRColor",
        /// 1 if the lamp for the right leg is on.
        RightLegLamp = "fHUD_cLegRLamp",
    }
}

settings! {
    /// What the instruments measure against.
    pub struct Scales {
        /// Radiation that kills.
        lethal_radiation: f32 = Game("fLethalRads", 1000.0),
        /// Fatigue that leaves no action points.
        lethal_fatigue: f32 = Game("fLethalFatigue", 1000.0),
        /// What is in a new battery.
        full_battery: f32 = Game("fNewBatteryCapacity", 100.0),
        /// Below this share of a full battery, a red light blinks.
        low_battery: f32 = Ini("fPAEmergencyLightBlinkPercent:Interface", 0.15),
        /// How many milliseconds are between two blinks.
        blink: u32 = Ini("uPAEmergencyLIghtBlinkTimer", 1000),
        /// Below this percentage, the lamp for a piece of the armor is red.
        critical_damage: f32 = Ini("fPowerArmorCriticalDamagePercent:Interface", 25.0),
    }
}

/// An actor value, and the damage that it has taken, which is not positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worn {
    /// How much there is now.
    pub value: f32,
    /// How much is missing.
    pub damage: f32,
}

/// What the instruments show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gauges {
    /// Where the camera looks, in radians.
    pub heading: f32,
    /// The player's health.
    pub health: Worn,
    /// The player's action points.
    pub action_points: Worn,
    /// The radiation that the player has taken.
    pub radiation: f32,
    /// The player's fatigue.
    pub fatigue: f32,
    /// The battery.
    pub battery: Worn,
    /// How many more batteries the player has.
    pub batteries: u32,
    /// The condition of helmet, torso, left and right arm, left and right leg, in percent.
    pub pieces: [f32; 6],
    /// How much radiation reaches the player in a second, if there is any.
    pub exposure: Option<f32>,
    /// How many things around give off radiation.
    pub radiation_sources: u32,
}

/// The ammunition of the weapon that the player holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ammunition {
    /// In the weapon.
    pub loaded: u32,
    /// Besides that.
    pub reserve: u32,
}

/// Something that happens in the cockpit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// One sees it from now on, or from another camera.
    Show {
        /// Whether one sees the frame around the instruments, as the camera is in the helmet.
        has_frame: bool,
    },
    /// One does not see it any more.
    Hide,
    /// The red light begins to blink, or stops. Others learn it from a [`LowBattery`](super::widgets::LowBattery).
    LowBattery(bool),
    /// The red light flashes once. The graph gets [`FLASH`], and one hears [`FLASH_SOUND`].
    Flash,
    /// The light of the helmet falls on the instruments, or does not any more.
    Spot(bool),
}

/// The event of the graph for [`Change::Flash`].
pub const FLASH: &str = "PADashLightOn";
/// The sound for [`Change::Flash`].
pub const FLASH_SOUND: &str = "UIPowerArmorBatteryLevelLowLightFlash";

/// What the cockpit needs of the game. It knows the ammunition if the weapon uses any.
pub trait Host: Knows<Ammunition> + Knows<LightIsOn> {
    /// What the instruments measure.
    fn gauges(&self) -> Gauges;

    /// What they measure against.
    fn scales(&self) -> &Scales;

    /// Whether the player looks like somebody in power armor.
    fn wears_power_armor(&self) -> bool;

    /// Whether the camera is in the player's head.
    fn is_first_person(&self) -> bool;

    /// Whether the models of the cockpit are loaded. If not, they have to be, as the cockpit waits for them.
    fn load_cockpit(&mut self) -> bool;

    /// Sets variables of the cockpit's graph.
    fn turn(&mut self, dials: &[(Dial, f32)]);

    /// Learns what happens in the cockpit.
    fn change_cockpit(&mut self, change: Change);
}

/// What the cockpit remembers from frame to frame.
#[derive(Debug, Default)]
pub struct Cockpit {
    is_seen: bool,
    was_first_person: bool,
    /// Whether it waits for its models.
    is_waiting: bool,
    battery_is_low: bool,
    flashed_at: u64,
    /// The needle for radiation does not jump.
    radiation: f32,
    ammunition: Watch<Ammunition>,
    light: Watch<LightIsOn>,
}

impl Cockpit {
    /// Moves the instruments, if one sees them. `now` is in milliseconds.
    pub fn update<H: Host + ?Sized>(&mut self, modes: &[Mode], now: u64, host: &mut H) {
        let is_seen = host.wears_power_armor() && shows_cockpit(modes);
        let is_first_person = host.is_first_person();
        if (is_seen, is_first_person) != (self.is_seen, self.was_first_person) {
            (self.is_seen, self.was_first_person) = (is_seen, is_first_person);
            if is_seen {
                self.is_waiting = true;
            } else {
                host.change_cockpit(Change::Hide);
                self.set_low_battery(false, host);
            }
        }
        if self.is_waiting {
            if host.load_cockpit() && is_seen {
                self.is_waiting = false;
                let light: &Fact<LightIsOn> = host.fact();
                let light = light.get() == Some(&LightIsOn(true));
                host.change_cockpit(Change::Show { has_frame: is_first_person });
                host.change_cockpit(Change::Spot(light));
            }
        } else if is_seen {
            self.measure(now, host);
        }
    }

    fn measure<H: Host + ?Sized>(&mut self, now: u64, host: &mut H) {
        let (gauges, scales) = (host.gauges(), *host.scales());
        let share = |worn: Worn| percent_left(worn.value, worn.damage) * 0.01;
        let battery = 1.0 / scales.full_battery;
        let mut dials = vec![
            (Dial::Compass, 1.0 - full_turns(gauges.heading) * (1.0 / 360.0)),
            (Dial::Health, share(gauges.health)),
            (Dial::ActionPoints, share(gauges.action_points)),
            (Dial::MostHealth, 1.0 - limited(gauges.radiation / scales.lethal_radiation)),
            (Dial::MostActionPoints, 1.0 - limited(gauges.fatigue / scales.lethal_fatigue)),
            (Dial::Battery, battery * gauges.battery.value),
        ];
        self.look_at_battery(battery * (gauges.battery.value - gauges.battery.damage), &scales, now, host);
        if let Some(light) = self.light.news(host.fact()) {
            let is_on = light == Some(&LightIsOn(true));
            host.change_cockpit(Change::Spot(is_on));
        }

        dials.extend(batteries(gauges.batteries));
        if let Some(ammunition) = self.ammunition.news(host.fact()) {
            dials.extend(counters(ammunition.copied()));
        }
        dials.extend(lamps(&gauges.pieces, scales.critical_damage));
        dials.extend(self.radiation(gauges.exposure, gauges.radiation_sources));
        host.turn(&dials);
    }

    fn look_at_battery<H: Host + ?Sized>(&mut self, share: f32, scales: &Scales, now: u64, host: &mut H) {
        if share >= scales.low_battery {
            self.set_low_battery(false, host);
        } else if now.wrapping_sub(self.flashed_at) > u64::from(scales.blink) {
            self.set_low_battery(true, host);
            self.flashed_at = now;
            host.change_cockpit(Change::Flash);
        }
    }

    fn set_low_battery<H: Host + ?Sized>(&mut self, is_low: bool, host: &mut H) {
        if self.battery_is_low != is_low {
            self.battery_is_low = is_low;
            host.change_cockpit(Change::LowBattery(is_low));
        }
    }

    /// Moves the needle for radiation by a tenth of the way, and gives it if it moved.
    fn radiation(&mut self, exposure: Option<f32>, sources: u32) -> Option<(Dial, f32)> {
        /// The needle goes as far as it can at ten in a second.
        const SHARE: f32 = 0.1;
        /// Below this, it stands still.
        const SMALLEST: f32 = 0.001;
        if let Some(exposure) = exposure {
            self.radiation = (self.radiation * 9.0 + limited(exposure * SHARE)) * 0.1;
        } else if sources == 0 && self.radiation > 0.0 {
            let radiation = self.radiation * 9.0 * 0.1;
            self.radiation = if radiation > SMALLEST { radiation } else { 0.0 };
        } else {
            return None;
        }
        Some((Dial::Radiation, self.radiation))
    }
}

/// An angle in degrees from 0 to 360.
fn full_turns(radians: f32) -> f32 {
    /// How many degrees are in a radian, as the original rounds it.
    const DEGREES: f32 = 57.295_776;
    let degrees = DEGREES * radians;
    if degrees > 360.0 {
        degrees % 360.0
    } else if degrees < 0.0 {
        degrees % 360.0 + 360.0
    } else {
        degrees
    }
}

/// A share from 0 to 1. What is no number is 0.
fn limited(share: f32) -> f32 {
    if share.is_nan() { 0.0 } else { share.clamp(0.0, 1.0) }
}

/// The digits of a number as the wheels of a counter show them, the ones first: each wheel is turned by its digit, and
/// not by the digits below.
fn digits(number: u32) -> [f32; 3] {
    let wheel = |unit: u32, share: f32| (number / unit % 10 * unit) as f32 * share;
    [wheel(1, 0.1), wheel(10, 0.01), wheel(100, 0.001)]
}

fn batteries(count: u32) -> [(Dial, f32); 2] {
    /// As far as both wheels go.
    const LAST: f32 = 0.9;
    let [ones, tens, _] = if count > 99 { [LAST; 3] } else { digits(count) };
    [(Dial::BatteriesOnes, ones), (Dial::BatteriesTens, tens)]
}

/// The counters for ammunition. Without any, they are between two digits.
fn counters(ammunition: Option<Ammunition>) -> impl Iterator<Item = (Dial, f32)> {
    const MOST: u32 = 999;
    const DIALS: [[Dial; 3]; 2] = [
        [Dial::LoadedOnes, Dial::LoadedTens, Dial::LoadedHundreds],
        [Dial::ReserveOnes, Dial::ReserveTens, Dial::ReserveHundreds],
    ];
    let wheels = match ammunition {
        Some(Ammunition { loaded, reserve }) => [loaded, reserve].map(|count| digits(count.min(MOST))),
        None => [[1.0; 3]; 2],
    };
    DIALS.into_iter().flatten().zip(wheels.into_iter().flatten())
}

/// The lamps for the pieces of the armor. Those that are broken or not there have none.
fn lamps(pieces: &[f32; 6], critical: f32) -> impl Iterator<Item = (Dial, f32)> {
    const LAMPS: [(Dial, Dial); 6] = [
        (Dial::HeadLamp, Dial::HeadColor),
        (Dial::TorsoLamp, Dial::TorsoColor),
        (Dial::LeftArmLamp, Dial::LeftArmColor),
        (Dial::RightArmLamp, Dial::RightArmColor),
        (Dial::LeftLegLamp, Dial::LeftLegColor),
        (Dial::RightLegLamp, Dial::RightLegColor),
    ];
    LAMPS.into_iter().zip(*pieces).flat_map(move |((lamp, color), percent)| {
        let is_on = percent > 0.0 && percent <= 100.0;
        let is_red = is_on && percent < critical;
        [(lamp, f32::from(u8::from(is_on))), (color, f32::from(u8::from(is_red)))]
    })
}

/// The model that the compass of the cockpit is drawn on.
pub const MODEL: &str = "PowerArmorRenderer";

/// The compass of the cockpit, which has a movie of its own.
pub struct CockpitMenu<E> {
    make: Make<E>,
    compass: Option<Box<dyn Widget<E>>>,
    modes: Watch<Vec<Mode>>,
}

/// The menu `PowerArmorHUDMenu`, with a compass that `make` makes.
pub fn kind<E: hud::Host + 'static>(make: Make<E>) -> MenuKind<E> {
    let features = Features::ALLOWS_SAVING | Features::LEAVES_CURSOR;
    let name = GameMenu::PowerArmorHud.text();
    let functions: [&str; 0] = [];
    let mut kind = MenuKind::new(name, hud::ROOT, Depth::Hud, features, functions, move |_| {
        Box::new(CockpitMenu { make, compass: None, modes: Watch::default() })
    });
    kind.behavior.surface = Surface::Model(Name::new(MODEL));
    kind
}

impl<E: hud::Host> CockpitMenu<E> {
    /// Lets the compass do something, if the movie has one.
    fn with_compass(&mut self, reach: &mut Reach<'_, E>, work: impl FnOnce(&mut dyn Widget<E>, &mut Scene<'_, '_, E>)) {
        let Some(mut compass) = self.compass.take() else { return };
        work(&mut *compass, &mut Scene::new(reach, self));
        self.compass = Some(compass);
    }
}

impl<E: hud::Host> Menu<E> for CockpitMenu<E> {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, E>) -> Value {
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                let clip = Clip::at(reach.movie, &format!("{}.CompassWidget_mc", hud::ROOT));
                let make = self.make;
                self.compass = clip.map(|clip| make(&mut Scene::new(reach, self), clip));
                Reaction::Handled
            }
            MessageKind::Hide => Reaction::Handled,
            MessageKind::ShowAgain
            | MessageKind::ForceHide
            | MessageKind::Update
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged
            | MessageKind::Custom => Reaction::PassOn,
        }
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let modes = self.modes.news(reach.engine.modes()).map(|modes| modes.cloned().unwrap_or_default());
        self.with_compass(reach, |compass, scene| {
            if let Some(modes) = modes {
                compass.panel().set_modes(scene.reach.movie, &modes, &scene.now);
            }
            compass.update(scene);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Dial, batteries, counters, digits, full_turns, lamps};

    #[test]
    fn wheels_stand_at_their_digits() {
        assert_eq!(digits(0), [0.0; 3]);
        for (wheel, expected) in digits(207).into_iter().zip([0.7, 0.0, 0.2]) {
            assert!((wheel - expected).abs() < 1e-6, "{wheel} and {expected}");
        }
        assert_eq!(batteries(100), [(Dial::BatteriesOnes, 0.9), (Dial::BatteriesTens, 0.9)]);
        assert!(counters(None).all(|(_, wheel)| wheel == 1.0));
    }

    #[test]
    fn a_needle_goes_around_once() {
        for (radians, degrees) in [(0.0, 0.0), (-std::f32::consts::FRAC_PI_2, 270.0), (7.0, 41.07)] {
            assert!((full_turns(radians) - degrees).abs() < 0.01, "{radians}");
        }
    }

    #[test]
    fn a_lamp_is_red_before_it_goes_out() {
        let lamps: Vec<_> = lamps(&[100.0, 24.0, 0.0, -1.0, 101.0, 25.0], 25.0).map(|(_, state)| state).collect();
        assert_eq!(lamps, [1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    }
}
