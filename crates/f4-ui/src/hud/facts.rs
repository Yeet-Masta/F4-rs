//! All that the HUD shows, from one frame to the next.
//!
//! [`Facts`] has every value that a part of the HUD asks for, and lives as long as the game that is played. Values come
//! from two sides:
//!
//! - In each frame, [`Facts::update`] finds out most of them anew. It asks [`Senses`], in the order of the original. What
//!   the player looks at comes first, but only if it can be something else: see [`Facts::look_again`].
//! - In between, others tell the rest: that the player reloads, sneaks or is hit, what people say, and so on.
//!
//! The game has to be a [`Host`], which has little more to do than to give the [`Facts`]. With that it has all that the
//! parts of the HUD ask for, as each of their traits is implemented here for every [`Host`].

mod host;
mod settings;

use std::sync::Arc;

use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::{host::Host, settings::Settings};
use super::{
    Player,
    ammo::{HeldWeapon, Reloaded, Supply, Throwables, WeaponState},
    compass::{self, Nearby},
    crosshair::{Lens, Spread},
    effects::{EffectIcons, ShownEffect},
    indicators::{Attackers, Blow, Car, Charge, Danger, Stance, find_explosives},
    markers::{Area, View},
    messages::Note,
    meter::Amount,
    meters::{
        ActionPointCosts, MeleeReleased, TooTired, Vitals,
        target::{self, Chooser, Targets},
    },
    modes::{Mode, Part},
    notifications::{self, Around, Notice, Told},
    panel::Moment,
    quick_container::{self, Inventory, Keeper, Now, Picked},
    radiation::{self, Change, Exposure, Source, Tick},
    rollover::{self, Finder, Remapped, sight::Sight},
    subtitles::{self, Dialogue, Line},
    values::{Fact, saving::SaveNews, survival::LoweredDifficulty},
    widgets::{Condition, Explosives, Hits, LightIsOn, LowBattery, Stealth},
};
use crate::{menus::prompt::choices::Choices, objects::color::GameColors, pipboy::person::effects::EffectKey};

/// How it is with the player in one frame, as plain data.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Present {
    /// What time it is, and whether the player is dead.
    pub moment: Moment,
    /// What the HUD wants to know when it opens.
    pub player: Player,
    /// What the meters show.
    pub vitals: Vitals,
    /// The actor value `Rads`.
    pub radiation: f32,
    /// What is hurt.
    pub condition: Condition,
    /// The power armor that the player wears.
    pub suit: Suit,
    /// Where the player is and looks.
    pub stance: Stance,
    /// The camera.
    pub camera: Camera,
    /// What the HUD is shown on.
    pub screen: Screen,
    /// How far shots of the player's weapon go astray, if it is one that shoots.
    pub spread: Option<Spread>,
    /// Whether the player rides on something.
    pub is_mounted: bool,
    /// Whether the player looks at the Pip-Boy.
    pub sees_pipboy: bool,
    /// Whether the player is in a dialogue.
    pub is_in_dialogue: bool,
    /// Whether the menu for waiting is open and not hidden.
    pub shows_waiting: bool,
    /// Whether the console is open.
    pub is_console_open: bool,
    /// Whether the loading screen is open.
    pub is_loading: bool,
    /// Whether one hears the music of a fight.
    pub has_battle_music: bool,
    /// Whether the sound of the counter for radiation is paused.
    pub is_counter_paused: bool,
}

/// What the cockpit shows of the power armor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Suit {
    /// The battery.
    pub battery: Amount,
    /// How many more batteries the player has.
    pub batteries: u32,
    /// The condition of helmet, torso, left and right arm, left and right leg, in percent.
    pub pieces: [f32; 6],
}

/// How the camera sees the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    /// Where it looks, in radians.
    pub heading: f32,
    /// The direction of north in the player's cell, in radians. Only cells inside have another than 0.
    pub north: f32,
    /// Whether it is in the player's head.
    pub is_first_person: bool,
    /// How large an angle is in the picture.
    pub lens: Lens,
    /// What it saw in the last frame, if there was one.
    pub view: Option<View>,
}

/// What the HUD is shown on. It has to be right when the HUD opens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    /// How many pixels wide it is.
    pub width: u32,
    /// The part of the HUD's movie that one sees: [`Stage::visible_frame`](crate::movie::screen::Stage::visible_frame).
    pub area: Area,
}

/// What [`Facts`] ask of the rest of the game in each frame.
///
/// Whoever implements this borrows what it needs and not the [`Facts`], such as a struct with the world and the player.
pub trait Senses: target::People + subtitles::People {
    /// Who offers [choices](Self::choices).
    type Source: Clone + PartialEq;

    /// The container that the player looks at, if it is one.
    fn picked(&self) -> Option<Picked>;

    /// What the player and the game do, as far as the small list of a container has to know it.
    fn now(&self) -> Now;

    /// The things in containers.
    fn things(&mut self) -> &mut dyn Inventory;

    /// What perks, companions and scripts let the player do with what they look at.
    fn choices(&self) -> &Choices<Self::Source>;

    /// What the player looks at. Nobody reads its `buttons`, `choices`, `is_suppressed` and `shows_contents`, as the
    /// [`Facts`] know these themselves.
    fn sight(&self) -> Sight<'_, Self::Source>;

    /// How it is with the player.
    fn present(&self) -> Present;

    /// An effect that changes the radiation of the player, if they still have it.
    fn source(&self, effect: EffectKey) -> Option<Source>;

    /// Grenades and mines in cells that are there.
    fn charges(&self) -> Vec<Charge>;

    /// Cars that could explode.
    fn cars(&self) -> Vec<Car>;

    /// In how many seconds a car explodes, if it burns already. Less than 0 stands for never.
    fn seconds_left(&self, danger: &Danger) -> Option<f32>;

    /// Where somebody is who has hit the player, if they are still there.
    fn position_of(&self, attacker: ReferenceKey) -> Option<Vec3>;

    /// The weapon that the player holds.
    fn held_weapon(&self) -> Option<HeldWeapon>;

    /// The grenades or mines that are ready: [`Throwables::first`].
    fn throwables(&self) -> Option<Throwables>;

    /// The help that the player reads now. It is only asked for while there is room, as its time goes by with each call.
    fn next_help(&mut self) -> Option<Arc<str>>;

    /// The effects that the Pip-Boy shows now.
    fn shown_effects(&self) -> Vec<ShownEffect>;

    /// What there is for the compass.
    fn surroundings(&self) -> compass::Surroundings<'_>;
}

/// What the rest of the game has to do after an [update](Facts::update), in this order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// What the small list of a container brings with it.
    List(quick_container::Deed),
    /// What the prompt brings with it.
    Prompt(rollover::Told),
    /// Opens a box with [`LoweredDifficulty::TEXT`] and a button to close it.
    TellDifficulty,
    /// Lets one hear how much radiation there is.
    Tick(Tick),
    /// What news bring with them.
    News(notifications::Effect),
}

/// All that the HUD shows.
///
/// What a part of the HUD watches has to stay the same [`Fact`]. So the HUD opens anew when these are replaced, as at the
/// beginning of another game.
#[derive(Debug, Default)]
pub struct Facts {
    /// The settings, without those of [`Told`].
    pub settings: Settings,
    /// Messages, news, the Vault Boy for perks, and subtitles.
    pub told: Told,
    /// What is said about saves.
    pub saving: SaveNews,
    /// Whether the player has to be told that the difficulty is a lower one.
    pub difficulty: LoweredDifficulty,
    /// Whose health the meter of an enemy can show.
    pub targets: Targets,
    /// How hidden the player is, while they sneak.
    pub stealth: Fact<Stealth>,
    /// Whether the light of the Pip-Boy or of power armor is on.
    pub light: Fact<LightIsOn>,
    /// What the player does with their weapon.
    pub weapon: Fact<WeaponState>,
    /// Told each time that the player has loaded a weapon.
    pub reloaded: Fact<Reloaded>,
    /// Told each time that the player lets go of the button for a heavy attack.
    pub released: Fact<MeleeReleased>,
    /// Told each time that the player is too tired for something.
    pub tired: Fact<TooTired>,
    /// What the planned actions in V.A.T.S. cost.
    pub costs: Fact<ActionPointCosts>,
    /// The small list of the container that the player looks at. It takes buttons [before](Keeper::press) the prompt does.
    pub keeper: Keeper,
    /// The prompt for what the player looks at, whether using that is a crime, and what the crosshair is for.
    pub finder: Finder,
    /// Told each time that the player has changed which button does what.
    pub remapped: Fact<Remapped>,
    /// Whether the list and the prompt had to be hidden when the player last looked, or nothing if they have to look again.
    looked: Option<bool>,
    /// What the player does, of which the last one counts. Only the HUD changes this.
    pub modes: Fact<Vec<Mode>>,
    /// Whether the battery of power armor is nearly empty. Only the cockpit changes this.
    pub low_battery: Fact<LowBattery>,
    /// How it was with the player at the last [update](Self::update), which also changes all that follows.
    pub present: Present,
    /// The colors of all menus, which are others in power armor.
    pub colors: GameColors,
    /// Whose health is shown.
    pub chooser: Chooser,
    /// The radiation that the player gets.
    pub exposure: Exposure<EffectKey>,
    /// What is about to explode.
    pub explosives: Fact<Explosives>,
    /// Who has hit the player.
    pub attackers: Attackers,
    /// Where these hits came from.
    pub hits: Fact<Hits>,
    /// What the player can shoot and throw.
    pub supply: Supply,
    /// Effects that have a picture.
    pub icons: Fact<EffectIcons>,
    /// What is hurt.
    pub condition: Fact<Condition>,
    /// What is on the compass.
    pub nearby: Nearby,
}

impl Facts {
    /// Finds out how everything is now. It has to be called once in each frame in which a game is loaded, before menus get
    /// their messages and go on, also while the game is paused. It has to be called before the HUD opens.
    pub fn update(&mut self, senses: &mut impl Senses) -> Vec<Deed> {
        let present = senses.present();
        let Present { moment, vitals, stance, .. } = present;
        self.present = present;
        self.colors = self.settings.palette.colors(present.player.wears_power_armor);
        let now = moment.milliseconds;
        let looked = self.look(senses);
        let Self { settings, told, modes, .. } = self;
        let modes = modes.get().map_or(&[][..], Vec::as_slice);
        let mut deeds = looked;

        told.subtitles.update(present.is_in_dialogue, &settings.reading, senses);
        self.saving.update(now);
        deeds.extend(self.difficulty.is_due(present.is_loading).then_some(Deed::TellDifficulty));

        let situation = target::Situation { now, camera: present.camera.heading, player_level: vitals.level };
        self.chooser.update(&self.targets, senses, &situation, &settings.choosing);

        let situation = radiation::Situation {
            now,
            sees_pipboy: present.sees_pipboy,
            wears_power_armor: present.player.wears_power_armor,
            share: (present.radiation / settings.scales.lethal_radiation).clamp(0.0, 1.0),
            is_silent: present.is_counter_paused,
        };
        let ticks = self.exposure.update(|key| senses.source(key), &situation, &settings.dosage, &settings.ticking);
        deeds.extend(ticks.into_iter().map(Deed::Tick));

        let (charges, cars) = (senses.charges(), senses.cars());
        let seconds_left = |danger: &Danger| senses.seconds_left(danger);
        find_explosives(&mut self.explosives, modes, &stance, charges, cars, &settings.warning, seconds_left);
        let position_of = |attacker| senses.position_of(attacker);
        self.attackers.update(&mut self.hits, modes, &stance, now, &settings.warning, position_of);
        self.supply.update(senses.held_weapon().as_ref(), senses.throwables());

        let Present { is_console_open, has_battle_music, .. } = present;
        let around = Around { now: moment, modes, is_console_open, has_battle_music };
        deeds.extend(told.update(&around, || senses.next_help()).into_iter().map(Deed::News));

        self.icons.update(EffectIcons::new(senses.shown_effects(), &settings.effects));
        self.condition.update(present.condition);
        self.nearby.update(&senses.surroundings(), &settings.nearby, &settings.compass.markers);
        deeds
    }

    /// Lets the next [update](Self::update) find out anew what the player looks at.
    ///
    /// Somebody has to call this whenever something changes that is in [`Picked`], [`Now`], [`Choices`] or a [`Sight`], when
    /// things go from one to another, after a button for the list, and when a menu closes that stops the player. The facts
    /// notice themselves when the HUD opens, and when its mode or a [menu](Keeper::note_menu) hides the list and the prompt.
    pub fn look_again(&mut self) {
        self.looked = None;
    }

    /// Finds out what the player looks at, if it can be something else. The list comes before the prompt, which is not there
    /// while the list is.
    fn look(&mut self, senses: &mut impl Senses) -> Vec<Deed> {
        let modes = self.modes.get().map_or(&[][..], Vec::as_slice);
        self.keeper.set_fitting(Part::ActivatePrompt.shown().is_shown(modes));
        let is_suppressed = self.keeper.is_suppressed();
        if self.looked.replace(is_suppressed) == Some(is_suppressed) {
            return Vec::new();
        }

        let (picked, now) = (senses.picked(), senses.now());
        // The list changes the things while it looks at the choices.
        let choices = senses.choices().all().to_vec();
        let list = self.keeper.look(picked.as_ref(), &now, &choices, senses.things());

        let choices = senses.choices();
        let sight = Sight {
            buttons: choices.rollover(),
            choices: choices.all(),
            is_suppressed,
            shows_contents: self.keeper.contents.get().is_some(),
            ..senses.sight()
        };
        let prompt = self.finder.look(&sight);
        list.into_iter().map(Deed::List).chain(prompt.into_iter().map(Deed::Prompt)).collect()
    }

    /// The player was hit.
    pub fn hit(&mut self, blow: &Blow) {
        let modes = self.modes.get().map_or(&[][..], Vec::as_slice);
        self.attackers.hit(blow, modes, self.present.moment.milliseconds);
    }

    /// Something happened to an effect that changes the radiation of the player: see [`Exposure::change`].
    pub fn change_effect(&mut self, key: EffectKey, source: &Source, is_eaten: bool, change: Change) {
        self.exposure.change(key, source, is_eaten, change, &self.settings.dosage, self.present.moment.milliseconds);
    }

    /// Puts a message into the corner.
    pub fn note(&mut self, note: Note) {
        self.told.corner.add(note, &self.told.settings.messages);
    }

    /// Takes news of a quest, an objective or a place.
    pub fn notice(&mut self, notice: Notice) {
        self.told.notifications.add(notice, &self.present.moment, &self.told.settings.pauses);
    }

    /// Somebody says something that the player may want to read.
    pub fn say(&mut self, line: Line, dialogue: Dialogue) {
        self.told.subtitles.add(line, dialogue, &self.settings.reading);
    }
}
