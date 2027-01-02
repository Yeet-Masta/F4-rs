//! Ammunition of the weapon that the player holds, and grenades and mines.
//!
//! [`Supply`] counts them, and [`AmmunitionCounter`] and [`ThrowableCounter`] show them for a while whenever something has
//! changed.

use f4_core::settings::settings;
use f4_forms::equipment::WeaponKind;

pub use super::power_armor::Ammunition;
use super::{
    Make, Place, Scene, Widget,
    modes::Part,
    panel::Panel,
    values::{Fact, Knows, Watch},
};
use crate::objects::Clip;

/// The grenades or mines that are ready to be thrown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Throwables {
    /// What they are.
    pub kind: ThrowableKind,
    /// How many there are.
    pub count: u32,
}

impl Throwables {
    /// The first grenades or mines among the weapons that the player has ready, each with how many of it they have.
    pub fn first(weapons: impl IntoIterator<Item = (WeaponKind, u32)>) -> Option<Self> {
        weapons.into_iter().find_map(|(weapon, count)| {
            let kind = match weapon {
                WeaponKind::Grenade => ThrowableKind::Grenade,
                WeaponKind::Mine => ThrowableKind::Mine,
                WeaponKind::HandToHand
                | WeaponKind::OneHandSword
                | WeaponKind::Dagger
                | WeaponKind::OneHandAxe
                | WeaponKind::Mace
                | WeaponKind::TwoHandSword
                | WeaponKind::TwoHandAxe
                | WeaponKind::Bow
                | WeaponKind::Staff
                | WeaponKind::Gun => return None,
            };
            Some(Self { kind, count })
        })
    }
}

/// What is thrown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThrowableKind {
    /// A grenade. This also stands for nothing.
    #[default]
    Grenade,
    /// A mine.
    Mine,
}

/// The weapon that the player holds, as far as its ammunition needs it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldWeapon {
    /// How it is used.
    pub kind: WeaponKind,
    /// Whether it never runs out.
    pub is_endless: bool,
    /// Whether it takes ammunition that players can see. If it takes none, there is nothing.
    pub takes_playable: Option<bool>,
    /// The ammunition that is chosen for it, if there is some.
    pub chosen: Option<ChosenAmmunition>,
}

/// The ammunition that is chosen for a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChosenAmmunition {
    /// How much of it is in the weapon.
    pub loaded: u32,
    /// How much the player has in all.
    pub carried: u32,
    /// Whether each has a charge of its own that shots use up, as a fusion core does.
    pub has_charge: bool,
    /// Whether the weapon knows what was put into it, and only that counts. So it is with the default objects `AmmoJunkJet`
    /// and `AmmoSyringer`.
    pub stays_in_weapon: bool,
}

impl HeldWeapon {
    /// What the counter shows for it, if it needs ammunition.
    pub fn ammunition(&self) -> Option<Ammunition> {
        let takes_ammunition = match self.kind {
            WeaponKind::HandToHand
            | WeaponKind::OneHandSword
            | WeaponKind::Dagger
            | WeaponKind::OneHandAxe
            | WeaponKind::Mace
            | WeaponKind::TwoHandSword
            | WeaponKind::TwoHandAxe => false,
            WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine => true,
        };
        let is_playable = self.takes_playable?;
        let stays_in_weapon = self.chosen.is_some_and(|chosen| chosen.stays_in_weapon);
        if !takes_ammunition || !(is_playable || stays_in_weapon) {
            return None;
        }
        if self.is_endless {
            return Some(Ammunition { loaded: u32::MAX, reserve: u32::MAX });
        }
        let ChosenAmmunition { loaded, carried, has_charge, .. } = self.chosen.unwrap_or_default();
        let all = if stays_in_weapon { loaded } else { carried };
        let reserve = if has_charge { all } else { all.wrapping_sub(loaded) };
        Some(Ammunition { loaded, reserve })
    }
}

/// Counts what the player can shoot and throw.
#[derive(Debug, Default)]
pub struct Supply {
    /// Of the weapon that they hold, if that needs any.
    pub ammunition: Fact<Ammunition>,
    /// Grenades or mines.
    pub throwables: Fact<Throwables>,
}

impl Supply {
    /// Finds out how it is now.
    pub fn update(&mut self, held: Option<&HeldWeapon>, throwables: Option<Throwables>) {
        match held.and_then(HeldWeapon::ammunition) {
            Some(ammunition) => _ = self.ammunition.update(ammunition),
            None => self.ammunition.forget(),
        }
        let had_some = self.throwables.get().is_some_and(|before| before.count > 0);
        if let Some(throwables) = throwables.or_else(|| had_some.then(Throwables::default)) {
            self.throwables.update(throwables);
        }
    }
}

/// What the player does with the weapon in their hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponState {
    /// It is put away.
    Away,
    /// The player wants to take it out.
    WantsOut,
    /// The player takes it out.
    Drawing,
    /// It is ready.
    Drawn,
    /// The player wants to put it away.
    WantsAway,
    /// The player puts it away.
    PuttingAway,
}

/// What the crosshair is for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrosshairMode {
    /// Nothing.
    Nothing,
    /// A weapon that is put away.
    Holstered,
    /// A weapon to strike with.
    Melee,
    /// The fists.
    HandToHand,
    /// A gun.
    Gun,
    /// A gun whose sights the player looks through.
    IronSights,
    /// A gun whose scope the player looks through.
    Scope,
    /// Telling a companion what to do.
    Command,
    /// Something that can be used.
    Activate,
}

impl CrosshairMode {
    /// Whether the crosshair is that of a weapon.
    fn is_for_weapon(self) -> bool {
        match self {
            Self::Holstered | Self::Melee | Self::HandToHand | Self::Gun | Self::IronSights | Self::Scope => true,
            Self::Nothing | Self::Command | Self::Activate => false,
        }
    }

    /// Whether ammunition is hidden, as nothing can be shot.
    fn hides_ammunition(self) -> bool {
        match self {
            Self::Nothing | Self::Holstered | Self::Melee | Self::HandToHand => true,
            Self::Gun | Self::IronSights | Self::Scope | Self::Command | Self::Activate => false,
        }
    }
}

/// The player has loaded a weapon. Told each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reloaded;

settings! {
    /// How long one sees ammunition.
    pub struct Showing {
        /// For how many milliseconds after a change.
        stays: u32 = Ini("uAmmoCounterFadeTimeMS:Interface", 10_000),
    }
}

/// What the counters need of the game.
pub trait Host: super::Host + Knows<Throwables> + Knows<Reloaded> + Knows<WeaponState> + Knows<CrosshairMode> {
    /// The settings.
    fn showing(&self) -> Showing;
}

/// The parts of the HUD that are here, for [`kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 2] {
    [
        (Place::Ammunition, |scene, clip| Box::new(AmmunitionCounter::new(scene, clip))),
        (Place::ExplosiveAmmunition, |scene, clip| Box::new(ThrowableCounter::new(scene, clip))),
    ]
}

/// Shows [`Ammunition`].
#[derive(Debug)]
pub struct AmmunitionCounter {
    panel: Panel,
    ammunition: Watch<Ammunition>,
    reloaded: Watch<Reloaded>,
    loaded: Number,
    reserve: Number,
    weapon: Option<WeaponState>,
    crosshair: Option<CrosshairMode>,
}

/// A number in the movie.
#[derive(Debug, Default)]
struct Number {
    clip: Option<Clip>,
    value: Option<u32>,
}

impl Number {
    /// Shows another number, and says whether it is one.
    fn show<E>(&mut self, value: u32, scene: &mut Scene<'_, '_, E>) -> bool {
        /// More does not fit.
        const MOST: u32 = 999;
        let value = value.min(MOST);
        let is_new = replace(&mut self.value, Some(value));
        if is_new && let Some(clip) = &self.clip {
            clip.show_text(scene.reach.movie, &format!("{value:03}"));
        }
        is_new
    }
}

/// Takes over a value if there is one, and says whether it is another one than before.
fn replace<T: PartialEq>(value: &mut Option<T>, new: Option<T>) -> bool {
    let is_new = new.is_some() && *value != new;
    if is_new {
        *value = new;
    }
    is_new
}

impl AmmunitionCounter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let movie = &mut *scene.reach.movie;
        let [loaded, reserve] = ["ClipCount_tf", "ReserveCount_tf"].map(|name| {
            let clip = clip.part(movie, name);
            if let Some(clip) = &clip {
                clip.show_text(movie, "");
            }
            Number { clip, value: None }
        });
        let panel = scene.panel(clip, Part::Ammunition);
        Self {
            panel,
            ammunition: Watch::default(),
            reloaded: Watch::default(),
            loaded,
            reserve,
            weapon: None,
            crosshair: None,
        }
    }
}

impl<E: Host> Widget<E> for AmmunitionCounter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        let is_told = scene.news(&mut self.ammunition).is_some();
        let ammunition: Option<Ammunition> = now(scene);
        let weapon: Option<WeaponState> = now(scene);
        let crosshair: Option<CrosshairMode> = now(scene);

        let mut has_changed = false;
        if let Some(Ammunition { loaded, reserve }) = ammunition {
            has_changed |= self.loaded.show(loaded, scene);
            has_changed |= self.reserve.show(reserve, scene);
            // An empty weapon keeps reminding.
            has_changed |= loaded == 0 && reserve == 0;
        }
        has_changed |= replace(&mut self.weapon, weapon);
        has_changed |= replace(&mut self.crosshair, crosshair) && crosshair.is_some_and(CrosshairMode::is_for_weapon);

        let is_hidden = ammunition.is_none()
            || weapon.is_none_or(|weapon| weapon == WeaponState::PuttingAway)
            || crosshair.is_none_or(CrosshairMode::hides_ammunition);
        if is_hidden {
            self.panel.hide();
        } else if is_told || scene.news(&mut self.reloaded) == Some(Some(Reloaded)) || has_changed {
            self.panel.show_for(scene.reach.engine.showing().stays, &scene.now);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// What is known about a value now.
fn now<T: Copy, E: Knows<T>>(scene: &Scene<'_, '_, E>) -> Option<T> {
    scene.reach.engine.fact().get().copied()
}

/// Shows [`Throwables`].
#[derive(Debug)]
pub struct ThrowableCounter {
    panel: Panel,
    watch: Watch<Throwables>,
    count: Option<Clip>,
    icon: Option<Clip>,
}

impl ThrowableCounter {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let [count, icon] = ["AvailableCount_tf", "TypeIcon_mc"].map(|name| clip.part(scene.reach.movie, name));
        Self { panel: scene.panel(clip, Part::ExplosiveAmmunition), watch: Watch::default(), count, icon }
    }
}

impl<E: Host> Widget<E> for ThrowableCounter {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        /// More does not fit.
        const MOST: u32 = 99;
        if let Some(Some(Throwables { kind, count })) = scene.news(&mut self.watch) {
            if let Some(clip) = &self.count {
                clip.show_text(scene.reach.movie, &count.min(MOST).to_string());
            }
            let frame: u32 = match kind {
                ThrowableKind::Grenade => 1,
                ThrowableKind::Mine => 2,
            };
            if let Some(icon) = &self.icon {
                scene.with_movie(|movie, game| icon.stop_at(movie, frame, game));
            }
            self.panel.show_for(scene.reach.engine.showing().stays, &scene.now);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
