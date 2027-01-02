//! The smaller parts of the HUD, which show one thing each.
//!
//! They all work alike: in every frame a part looks whether there is news about its [`Fact`], tells the movie, and fades
//! in or out.

mod location;
mod pointers;

use std::sync::Arc;

use bitflags::bitflags;
use f4_core::settings::settings;

pub use self::{
    location::{Location, Naming},
    pointers::{Explosive, ExplosiveKind, ExplosivePointers, Explosives, Hit, HitPointers, Hits, Pointing},
};
use super::{
    Host, Make, Place, Scene, Widget,
    message::Order,
    meter::add_function,
    modes::Part,
    panel::Panel,
    values::{Fact, Knows, Watch},
};
use crate::{movie::Value, objects::Clip};

/// The parts of the HUD that are here, for [`kind`](super::kind).
pub fn parts<E>() -> [(Place, Make<E>); 8]
where
    E: Host
        + Knows<Stealth>
        + Knows<Condition>
        + Knows<LightIsOn>
        + Knows<LowBattery>
        + Knows<Explosives>
        + Knows<Hits>,
{
    [
        (Place::StealthMeter, |scene, clip| Box::new(StealthMeter::new(scene, clip))),
        (Place::VaultBoyCondition, |scene, clip| Box::new(VaultBoy::new(scene, clip))),
        (Place::Explosives, |scene, clip| Box::new(ExplosivePointers::new(scene, clip))),
        (Place::DirectionalHits, |scene, clip| Box::new(HitPointers::new(scene, clip))),
        (Place::HitIndicator, |scene, clip| Box::new(HitMark::new(scene, clip))),
        (Place::LocationText, |scene, clip| Box::new(Location::new(scene, clip))),
        (Place::Flashlight, |scene, clip| Box::new(Flashlight::new(scene, clip))),
        (Place::BatteryWarning, |scene, clip| Box::new(BatteryWarning::new(scene, clip))),
    ]
}

/// Shows a mark when the player hits somebody.
#[derive(Debug)]
pub struct HitMark(Panel);

impl HitMark {
    /// What the movie calls when the mark has gone.
    const DONE: &str = "onAnimationComplete";

    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        /// It is there at once.
        const SPEED: f32 = 100_000.0;
        let mut panel = scene.panel(clip, Part::HitIndicator);
        panel.fade_speed = SPEED;
        add_function(scene.reach.movie, panel.clip().object(), Self::DONE, |name| Place::HitIndicator.function(name));
        Self(panel)
    }
}

impl<E: Host> Widget<E> for HitMark {
    fn panel(&mut self) -> &mut Panel {
        &mut self.0
    }

    fn take(&mut self, order: &Order, scene: &mut Scene<'_, '_, E>) -> bool {
        let is_mine = *order == Order::ShowHit;
        if is_mine {
            self.0.show();
            scene.with_movie(|movie, game| self.0.clip().play_from(movie, "Start", game));
        }
        is_mine
    }

    fn call(&mut self, function: &str, _: &[Value], _: &mut Scene<'_, '_, E>) {
        if function == Self::DONE {
            self.0.hide();
        }
    }
}

/// What the meter says while the player sneaks.
#[derive(Clone, Debug, PartialEq)]
pub struct Stealth {
    /// A word for how hidden the player is.
    pub text: Arc<str>,
    /// How far the brackets are open, in percent.
    pub percent: f32,
    /// Whether it has the color of warnings.
    pub warns: bool,
}

/// Shows how hidden the player is, while there is a [`Stealth`].
#[derive(Debug)]
pub struct StealthMeter {
    panel: Panel,
    watch: Watch<Stealth>,
    /// What it said last.
    text: Arc<str>,
}

impl StealthMeter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        Self { panel: scene.panel(clip, Part::StealthMeter), watch: Watch::default(), text: Arc::default() }
    }

    fn show<E: Host>(&mut self, stealth: &Stealth, scene: &mut Scene<'_, '_, E>) {
        /// The movie opens the brackets all the way at this.
        const WIDEST: f32 = 0.7;
        let Stealth { text, percent, warns } = stealth;
        let jumps = !self.panel.is_wanted(&scene.now) || *text != self.text;
        self.text = Arc::clone(text);
        self.panel.show();
        self.panel.warns = *warns;
        self.panel.paint(scene.reach.movie, &scene.colors);

        let percent = if percent.is_nan() { 0.0 } else { percent.clamp(0.0, 100.0) };
        let arguments = [(&**text).into(), (percent * WIDEST).into(), jumps.into()];
        scene.with_movie(|movie, game| {
            movie.invoke(self.panel.clip().object(), "SetStealthMeter", &arguments, game);
        });
    }
}

impl<E: Host + Knows<Stealth>> Widget<E> for StealthMeter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(stealth)) => self.show(&stealth, scene),
            Some(None) => self.panel.hide(),
            None => {}
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

bitflags! {
    /// Limbs that the player cannot use.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Limbs: u32 {
        /// The left arm.
        const LEFT_ARM = 1;
        /// The right arm.
        const RIGHT_ARM = 1 << 1;
        /// The left leg.
        const LEFT_LEG = 1 << 2;
        /// The right leg.
        const RIGHT_LEG = 1 << 3;
    }

    /// What one sees in the face of the Vault Boy.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Face: u32 {
        /// Any of the [`Limbs`] is hurt.
        const HURT = 1;
        /// The player is addicted to something.
        const ADDICTED = 1 << 1;
        /// The player is ill.
        const ILL = 1 << 2;
        /// The player has much radiation.
        const IRRADIATED = 1 << 3;
        /// The head is hurt.
        const HEAD = 1 << 4;
    }
}

/// How the Vault Boy looks, who stands for the player's body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Condition {
    /// What cannot be used.
    pub limbs: Limbs,
    /// What one sees in the face.
    pub face: Face,
}

settings! {
    /// How long the Vault Boy stays.
    pub struct Recovering {
        /// In milliseconds, after everything is well again.
        stays: u32 = Ini("uVaultBoyConditionDisplayTime:Interface", 5000),
    }
}

/// Shows the Vault Boy while something is hurt, and for a while after it has healed.
#[derive(Debug)]
pub struct VaultBoy {
    panel: Panel,
    watch: Watch<Condition>,
    boy: Option<Clip>,
}

impl VaultBoy {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let boy = clip.part(scene.reach.movie, "ConditionBoy_mc");
        Self { panel: scene.panel(clip, Part::VaultBoyCondition), watch: Watch::default(), boy }
    }
}

impl<E: Host + Knows<Condition>> Widget<E> for VaultBoy {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(Condition { limbs, face })) => {
                if let Some(boy) = &self.boy {
                    scene.reach.movie.set_member(boy.object(), "BodyFlags", limbs.bits().into());
                    scene.reach.movie.set_member(boy.object(), "HeadFlags", face.bits().into());
                }
                if !limbs.is_empty() || face.contains(Face::HEAD) {
                    self.panel.show();
                } else if self.panel.is_wanted(&scene.now) {
                    self.panel.show_for(scene.settings().recovering.stays, &scene.now);
                }
            }
            Some(None) => self.panel.hide(),
            None => {}
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Whether the player's light is on, that of the Pip-Boy or of power armor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightIsOn(pub bool);

/// Shows that the light is on.
#[derive(Debug)]
pub struct Flashlight {
    panel: Panel,
    watch: Watch<LightIsOn>,
}

impl Flashlight {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        Self { panel: scene.panel(clip, Part::Flashlight), watch: Watch::default() }
    }
}

impl<E: Host + Knows<LightIsOn>> Widget<E> for Flashlight {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(light) = scene.news(&mut self.watch) {
            self.panel.set_shown(light == Some(LightIsOn(true)));
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Whether a red light blinks in power armor, as its battery is nearly empty. The cockpit
/// [says so](super::power_armor::Change::LowBattery).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LowBattery(pub bool);

/// Says how to get out of power armor without a battery.
#[derive(Debug)]
pub struct BatteryWarning {
    panel: Panel,
    /// What has the text.
    holder: Option<Clip>,
}

impl BatteryWarning {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let holder = clip.part(scene.reach.movie, "WarningTextHolder_mc");
        // The original also has the modes of this other part here.
        Self { panel: scene.panel(clip, Part::ExplosiveAmmunition), holder }
    }
}

impl<E: Host + Knows<LowBattery>> Widget<E> for BatteryWarning {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let fact: &Fact<LowBattery> = scene.reach.engine.fact();
        let is_low = fact.get() == Some(&LowBattery(true));
        if is_low && !self.panel.is_wanted(&scene.now) {
            let text = Arc::clone(&scene.settings().no_power);
            if let Some(holder) = &self.holder {
                scene.reach.movie.set_member(holder.object(), "warningText", text.into());
            }
        }
        self.panel.set_shown(is_low);
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
