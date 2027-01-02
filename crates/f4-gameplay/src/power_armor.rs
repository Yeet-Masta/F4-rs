//! Power armor: getting in and out, the pieces on the frame, the fusion core, and what hits do to both.
//!
//! A frame is furniture that stands in the world. Its pieces and its core are in its inventory. Who gets in wears them
//! from then on, together with an armor that stands for the frame itself, and the furniture is hidden until they get out.
//!
//! - [`Suit`] is what has to be kept of somebody who is in power armor, gets in, or gets out.
//! - [`Change`] moves things between them and their [`Frame`], and says what others have to do:
//!   [`enter`](Change::enter), then [`open`](Change::open) and [`go_on`](Change::go_on) until they are out.
//! - [`battery`] is about the charge of the core, and what uses it.
//! - [`pieces`] says which limb a piece protects.
//! - [`damage`] is what hits do to pieces, and to who is inside.
//! - [`looks`] are the parts that one sees on a frame, and what happens when something is put on it or taken from it.
//! - [`room`] says whether there is room to get out.
//!
//! What others have to do is a list of [`Deed`]s, in the order of the original. As in [`equipment`](crate::equipment),
//! nothing here knows of models, sounds or menus.

pub mod battery;
mod core_change;
pub mod damage;
mod entering;
mod leaving;
pub mod looks;
pub mod pieces;
pub mod room;
#[cfg(test)]
mod tests;

pub use entering::{Approach, Entrance, robbed};
pub use leaving::{Loading, MakeFrame, Moment, Opening, Seat, Surroundings};

use f4_core::name::Name;
use f4_forms::{
    Form, FormId, Forms, Link,
    acoustics::SoundSnapshot,
    activator::Furniture,
    actor_value::ActorValue,
    combat::CombatStyle,
    equipment::{Ammo, Armor, Weapon},
    instance::Assembly,
    keyword::Keyword,
    light::Light,
    list::Outfit,
    perk::Perk,
    race::Race,
    sound::Sound,
};
use f4_save::actor::Attention;
use f4_world::ownership::Who;

use crate::{
    equipment::{self, Body, Dressing},
    inventory::{Inventory, moving::Holder, worth::Carried},
};
use battery::BatteryRules;

/// How far somebody is with getting into power armor or out of it. The numbers are those of saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Phase {
    /// Nothing happened yet.
    #[default]
    New = 0,
    /// They get in.
    Entering = 1,
    /// They are in it.
    Inside = 2,
    /// They get out, and the model of the frame is read.
    WaitsForFrame = 3,
    /// The animations of their own body are read.
    WaitsForAnimations = 4,
    /// They have their own race again, and the model of their body is read.
    WaitsForBody = 5,
    /// They step out of the frame.
    SteppingOut = 6,
}

impl Phase {
    /// The phase with a number of a save.
    pub fn from_number(number: u8) -> Option<Self> {
        use Phase::{Entering, Inside, New, SteppingOut, WaitsForAnimations, WaitsForBody, WaitsForFrame};
        let all = [New, Entering, Inside, WaitsForFrame, WaitsForAnimations, WaitsForBody, SteppingOut];
        all.into_iter().find(|phase| *phase as u8 == number)
    }
}

/// What is kept of somebody who uses power armor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suit {
    /// The reference of the frame. People who begin in power armor have none until they get out.
    pub frame: Option<FormId>,
    /// How far they are.
    pub phase: Phase,
    /// Whether they have the race for power armor in place of their own.
    pub is_worn: bool,
    /// Whether the place lets them get out. Some do not.
    pub can_leave: bool,
    /// Whether the camera passes through the frame, as it follows who gets out.
    pub camera_passes: bool,
}

impl Default for Suit {
    fn default() -> Self {
        Self { frame: None, phase: Phase::New, is_worn: false, can_leave: true, camera_passes: false }
    }
}

impl Suit {
    /// What a save has of it: the frame, and how far they are.
    ///
    /// Who was inside has the race for power armor again. Who was getting out stays without it, as in the original.
    pub fn from_save(frame: Option<FormId>, phase: Phase) -> Self {
        Self { frame, phase, is_worn: phase == Phase::Inside, ..Self::default() }
    }
}

impl Suit {
    /// Somebody inside came into an area with the label [`no_exit_label`](SuitForms::no_exit_label), or left it. Of
    /// several that overlap, the last one counts, as in the original.
    pub fn pass_border(&mut self, is_entered: bool) {
        if self.is_worn {
            self.can_leave = !is_entered;
        }
    }
}

/// Whether somebody is in power armor.
pub fn is_inside(suit: Option<&Suit>) -> bool {
    suit.is_some_and(|suit| suit.is_worn)
}

/// A frame that stands in the world.
#[derive(Debug)]
pub struct Frame<'a> {
    /// Which reference it is.
    pub holder: &'a Holder,
    /// Its pieces and its core. It has to be filled before somebody gets in.
    pub inventory: &'a mut Inventory,
    /// The parts that one sees on it, if it was looked at yet.
    pub looks: &'a mut Option<Assembly>,
}

/// Sounds of the core.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoreSounds {
    /// Little is left in it.
    pub low: Option<Link<Sound>>,
    /// It is used up.
    pub empty: Option<Link<Sound>>,
    /// The next one is put in by itself.
    pub next: Option<Link<Sound>>,
    /// It is full.
    pub full: Option<Link<Sound>>,
    /// It begins to lose its charge.
    pub drain: Option<Link<Sound>>,
    /// It begins to charge.
    pub recharge: Option<Link<Sound>>,
}

/// Forms that the rules are about, which the game finds by the names of its default objects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SuitForms {
    /// The race of who is inside.
    pub race: Option<Link<Race>>,
    /// The armor that stands for the frame, if nothing else is said.
    pub frame: Option<Link<Armor>>,
    /// An empty frame.
    pub furniture: Option<Link<Furniture>>,
    /// The core of an ordinary frame.
    pub core: Option<Link<Ammo>>,
    /// How many people fight in it.
    pub combat_style: Option<Link<CombatStyle>>,
    /// The value by which more or less charge is used.
    pub drain_rate: Option<Link<ActorValue>>,
    /// The light of helmets.
    pub light: Option<Link<Light>>,
    /// The weapon that throws out the core.
    pub core_launcher: Option<Link<Weapon>>,
    /// The perk for that.
    pub core_launcher_perk: Option<Link<Perk>>,
    /// Sounds of the core.
    pub sounds: CoreSounds,
    /// The humming that the player hears inside.
    pub hum: Option<Link<Sound>>,
    /// How loud everything else is for the player inside.
    pub quiet: Option<Link<SoundSnapshot>>,
    /// The label of armor that stands for a frame.
    pub frame_label: Option<Link<Keyword>>,
    /// The label of pieces.
    pub piece_label: Option<Link<Keyword>>,
    /// The label of cores.
    pub core_label: Option<Link<Keyword>>,
    /// The label of furniture that is a frame.
    pub furniture_label: Option<Link<Keyword>>,
    /// The label of the link between people and their frame.
    pub link_label: Option<Link<Keyword>>,
    /// The label of armor with a light of its own.
    pub light_label: Option<Link<Keyword>>,
    /// The label of armor whose core cannot be stolen.
    pub keeps_core_label: Option<Link<Keyword>>,
    /// The label of people whose pieces are never damaged.
    pub keeps_pieces_label: Option<Link<Keyword>>,
    /// The label of areas in which nobody gets out.
    pub no_exit_label: Option<Link<Keyword>>,
}

impl SuitForms {
    /// Finds them among all forms.
    pub fn find(forms: &Forms) -> Self {
        fn find<T>(forms: &Forms, name: &str) -> Option<Link<T>> {
            let object = forms.default_objects.get(forms.named(Name::new(name))?)?;
            object.data.form.map(|form| Link::new(form.id))
        }
        Self {
            race: find(forms, "PowerArmorRace_DO"),
            frame: find(forms, "PowerArmorDefaultFrameArmor_DO"),
            furniture: find(forms, "PowerArmorDefaultFrameFurniture_DO"),
            core: find(forms, "PowerArmorDefaultBatteryObject_DO"),
            combat_style: find(forms, "PowerArmorCombatStyle_DO"),
            drain_rate: find(forms, "PowerArmorBatteryDamageRateValue_DO"),
            light: find(forms, "PipboyLightOverride_DO"),
            core_launcher: find(forms, "PowerArmorFusionCoreLaunchWeapon_DO"),
            core_launcher_perk: find(forms, "PowerArmorFusionCoreLaunchPerk_DO"),
            sounds: CoreSounds {
                low: find(forms, "PowerArmorBatteryCriticalSound_DO"),
                empty: find(forms, "PowerArmorBatteryLevelDepleted_DO"),
                next: find(forms, "PowerArmorBatteryAutoLoadSound_DO"),
                full: find(forms, "PowerArmorBatteryLevelMaximumSound_DO"),
                drain: find(forms, "PowerArmorBatteryDrainSound_DO"),
                recharge: find(forms, "PowerArmorBatteryRechargeSound_DO"),
            },
            hum: find(forms, "PowerArmorInteriorHumSound_DO"),
            quiet: find(forms, "PowerArmorInteriorSoundCategorySnapshot_DO"),
            frame_label: find(forms, "PowerArmorFrameKeyword_DO"),
            piece_label: find(forms, "PowerArmorArmorKeyword_DO"),
            core_label: find(forms, "PowerArmorBatteryKeyword_DO"),
            furniture_label: find(forms, "PowerArmorKeyword_DO"),
            link_label: find(forms, "PowerArmorLinkedFurnitureKeyword_DO"),
            light_label: find(forms, "PipboyLightOverrideKeyword_DO"),
            keeps_core_label: find(forms, "PowerArmorPreventCoreStealingKeyword_DO"),
            keeps_pieces_label: find(forms, "PowerArmorPreventArmorDamageKeyword_DO"),
            no_exit_label: find(forms, "PowerArmorPreventExitTriggerKeyword_DO"),
        }
    }

    /// Whether something is a core: junk, ammunition, or something to eat, with the label for it.
    pub fn is_core(&self, object: FormId, forms: &Forms) -> bool {
        let object = Carried::find(forms, object);
        let can_be = matches!(object, Some(Carried::Misc(_) | Carried::Ammo(_) | Carried::Ingestible(_)));
        can_be && object.zip(self.core_label).is_some_and(|(object, label)| object.labels(None, forms).contains(&label))
    }

    /// Whether armor is a piece of power armor, without what its parts make of it.
    pub fn is_piece(&self, armor: &Form<Armor>) -> bool {
        self.piece_label.is_some_and(|label| armor.data.equipment.keywords.0.contains(&label))
    }

    /// The first core that somebody has, or that is in a frame.
    pub fn core_in(&self, inventory: &Inventory, forms: &Forms) -> Option<FormId> {
        inventory.held().iter().map(|held| held.object()).find(|object| self.is_core(*object, forms))
    }
}

/// What the values of somebody are now.
pub trait Values {
    /// The value with all that changes it.
    fn now(&self, value: Link<ActorValue>) -> f32;

    /// Its base.
    fn base(&self, value: Link<ActorValue>) -> f32;
}

/// How an actor value changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueChange {
    /// It is this from now on.
    Set(f32),
    /// This is added to what was taken from it. Below 0, it is harm.
    Damage(f32),
    /// So much of what was taken comes back.
    Restore(f32),
    /// All that changed it is forgotten, and only the base stays.
    Forget,
}

/// What others have to do, or have to hear of.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Something came of putting on or taking off.
    Dressed(equipment::Deed),
    /// An actor value changes.
    Value(Link<ActorValue>, ValueChange),
    /// Who sees it knows that somebody stole the frame, which belongs to this owner.
    Stolen(Who),
    /// The model of somebody is read again with their race, at once. The camera of the player stays where it is.
    BodyReplaced,
    /// The model of somebody will be read again with their race.
    BodyOutdated,
    /// The ways into the frame, or into the furniture that stands for it, are needed soon.
    WaysWanted,
    /// The frame is hidden as somebody wears it now, and stays in memory.
    FrameHidden,
    /// The frame can be seen and used again.
    FrameShown,
    /// The model of the frame goes, and the frame is disabled, as nobody gets out.
    FrameGone,
    /// The frame no longer has to stay in memory.
    FrameReleased,
    /// The frame goes to where somebody stands, and looks where they look. It is so much higher while it cannot be seen.
    FrameMoved {
        /// How much higher, in game units.
        above: f32,
    },
    /// The frame is where somebody stands now. They do not collide with it.
    FramePlaced,
    /// The frame is linked to who wore it, if they have no such link.
    FrameLinked,
    /// The frame belongs to somebody from now on.
    FrameGiven(Who),
    /// The frame stands upright from now on.
    FrameLeveled,
    /// One place at the frame is kept for somebody.
    SeatKept,
    /// That place is free again.
    SeatFreed,
    /// The model of the frame has to show other pieces: see [`looks::looks_of`].
    FrameChanged {
        /// Whether a new core begins hidden, as an animation puts it in.
        hides_core: bool,
    },
    /// The inventory of the frame is filled anew, as its record says.
    FrameRefilled,
    /// Somebody sits in the frame, at once.
    Seated,
    /// Somebody gets up from the frame that they used, at once.
    StoodUp,
    /// Somebody does not collide with anything.
    CollisionOff,
    /// The camera passes through the frame, or does not any more.
    CameraPasses(bool),
    /// The camera follows somebody in furniture.
    CameraFollowsSeat,
    /// The player cannot do anything, or can again.
    ControlsLocked(bool),
    /// The player used this frame last, which the map shows.
    LastUsed(FormId),
    /// Somebody is in this frame. If it is the one that the player used last, the map shows none any more.
    Found(FormId),
    /// The HUD has the colors for power armor, or its own.
    ColorsChanged(bool),
    /// The player sees and hears the inside of the armor, or no longer does.
    CockpitShown(bool),
    /// The light of the Pip-Boy goes off, if it is on.
    LightOff,
    /// The player does not steer a companion any more.
    CommandEnded,
    /// How somebody fights has to be chosen anew, if they fight.
    StyleChanged,
    /// How fast somebody is has to be worked out anew.
    SpeedChanged,
    /// The player hears a sound around them.
    Heard(Link<Sound>),
    /// The player hears a sound of menus.
    Noticed(Notice),
    /// Statistics and scripts hear that a core was used up.
    CoreUsedUp,
    /// Statistics hear that a core was thrown out.
    CoreThrown,
    /// A weapon fires once, with its usual ammunition.
    Fired(Link<Weapon>),
    /// Something was taken out of the inventory of the player, who reads it.
    Spent(FormId),
    /// The player gets something back from the frame, and reads it.
    Returned(FormId),
    /// A limb is crippled: see [`cripple`](crate::wounds::limbs::cripple). It is named by its
    /// [kind](f4_forms::body::BodyPartNumbers::kind).
    Crippled(u8),
    /// Scripts hear that the limb with this condition is crippled.
    CrippleTold(Link<ActorValue>),
    /// Somebody staggers as far as they can, as a piece broke.
    Staggered,
    /// Somebody puts away what they hold.
    WeaponPutAway,
    /// Somebody stops within a second.
    Halted,
    /// Somebody goes to where there is room to get out.
    RoomWanted,
    /// Somebody is in a place where they cannot be, and has to be moved.
    Misplaced,
    /// The player wants to see soon how they get out: models and animations are read ahead.
    ReadAhead,
    /// What was read ahead is not needed.
    ReadAheadDropped,
}

/// What the player is warned of by a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// A piece is nearly broken.
    PieceIsWeak,
    /// A piece broke.
    PieceBroke,
}

impl Notice {
    /// The name of the sound.
    pub fn sound(self) -> &'static str {
        match self {
            Self::PieceIsWeak => "UIPowerArmorPartStatusRed",
            Self::PieceBroke => "UIPowerArmorPartStatusDestroyed",
        }
    }
}

/// Changes what somebody has to do with power armor.
///
/// It is made for each change, like the [`Dressing`] in it.
pub struct Change<'c, 'a, 'b, B> {
    /// What they wear and have.
    pub dressing: Dressing<'a, 'b, B>,
    /// See [`Suit`]. Nothing for who has nothing to do with power armor.
    pub suit: &'c mut Option<Suit>,
    /// Their own race. Their race now is that of the [`Wearer`](equipment::Wearer).
    pub own_race: &'a Race,
    /// Their outfit, as long as they have no model.
    pub outfit: Option<&'c Outfit>,
    /// Their frame, if it is there.
    pub frame: Option<Frame<'c>>,
    /// How closely the game looks at them.
    pub attention: Attention,
    /// Their values before all that is in `deeds`.
    pub values: &'c dyn Values,
    /// See [`SuitForms`].
    pub known: &'c SuitForms,
    /// The rules for the core.
    pub rules: &'c BatteryRules,
    /// What others have to do, in order.
    pub deeds: &'c mut Vec<Deed>,
}

impl<'b, B: Body> Change<'_, '_, 'b, B> {
    fn forms(&self) -> &'b Forms {
        self.dressing.exchange.forms
    }

    fn is_player(&self) -> bool {
        self.dressing.wearer.holder.id == crate::inventory::moving::PLAYER
    }

    /// Takes over what came of changes of clothes. Other deeds are told after that, so that the order stays.
    fn take_over(&mut self) {
        for deed in std::mem::take(self.dressing.deeds) {
            if let equipment::Deed::PowerArmorChanged { object, condition } = deed {
                self.piece_changed(object, condition);
            } else {
                self.deeds.push(Deed::Dressed(deed));
            }
        }
    }

    fn tell(&mut self, deed: Deed) {
        self.take_over();
        self.deeds.push(deed);
    }

    fn change(&mut self, value: Link<ActorValue>, change: ValueChange) {
        self.tell(Deed::Value(value, change));
    }

    /// The value with all that changes it, also what was told and is not done yet.
    fn now(&self, value: Link<ActorValue>) -> f32 {
        let changes = self.deeds.iter().filter_map(|deed| match deed {
            Deed::Value(changed, change) if *changed == value => Some(*change),
            _ => None,
        });
        changes.fold(self.values.now(value), |now, change| match change {
            ValueChange::Set(value) => value,
            ValueChange::Damage(by) | ValueChange::Restore(by) => now + by,
            ValueChange::Forget => now,
        })
    }

    /// Plays a sound for the player, if there is one.
    fn let_hear(&mut self, sound: Option<Link<Sound>>) {
        if let Some(sound) = sound {
            self.tell(Deed::Heard(sound));
        }
    }

    fn phase(&self) -> Option<Phase> {
        self.suit.map(|suit| suit.phase)
    }

    fn set_phase(&mut self, phase: Phase) {
        if let Some(suit) = self.suit {
            suit.phase = phase;
        }
    }

    /// Whether the game has a model of them.
    fn is_near(&self) -> bool {
        is_near(self.attention)
    }
}

/// Whether the game has a model of who it looks at so closely.
fn is_near(attention: Attention) -> bool {
    matches!(attention, Attention::High | Attention::MiddleHigh)
}
