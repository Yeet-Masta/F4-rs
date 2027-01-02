//! Which effects have a picture, and in which color: `HUDActiveEffectsModel`.

use std::{ffi::c_void, ptr, sync::LazyLock};

use f4_forms::magic::MagicEffect;
use f4_oracle::game::game;
use f4_ui::hud::effects::{Cause, Choice, EffectIcons, ShownEffect, Urgency, full_duration};
use proptest::prelude::*;

use super::{
    player::Replaced,
    run,
    world::{Address, Given, World, call, get, memory, set, stand_ins},
};

/// How many effects there are.
const EFFECTS: usize = 6;

/// The default objects for the colors of pictures, by where they are, the most urgent first.
const KEYWORDS: [(usize, Urgency); 3] =
    [(0x1_459d_ca60, Urgency::High), (0x1_459d_ca98, Urgency::Medium), (0x1_459d_cad0, Urgency::Low)];

/// An effect of the player.
#[derive(Clone, Debug)]
struct Effect {
    icon: u32,
    source: From,
    is_active: bool,
    is_instant: bool,
    duration: u32,
    flags: u32,
    taper_seconds: f32,
}

/// What an effect comes from.
#[derive(Clone, Debug)]
enum From {
    Nothing,
    /// With a number for each of [`KEYWORDS`] that it has.
    Ingestible([bool; 3]),
    Addiction,
    Spell,
}

impl From {
    fn cause(&self) -> Cause {
        match self {
            Self::Ingestible(has) => {
                let urgency = KEYWORDS.iter().zip(has).find(|(_, has)| **has).map(|((_, urgency), _)| *urgency);
                Cause::Ingestible(urgency.unwrap_or_default())
            }
            Self::Addiction => Cause::Addiction,
            Self::Nothing | Self::Spell => Cause::Other,
        }
    }
}

impl Effect {
    /// The setting that it is one of.
    fn base(&self) -> MagicEffect {
        MagicEffect { flags: self.flags, taper_seconds: self.taper_seconds, ..MagicEffect::default() }
    }

    /// What we know of it, if the Pip-Boy shows it.
    fn shown(&self) -> Option<ShownEffect> {
        /// Menus never show it.
        const IS_HIDDEN: u32 = 1 << 15;
        let is_endless = self.flags & MagicEffect::HAS_NO_DURATION != 0;
        // What `EffectItem::GetDuration` gives.
        let duration = if is_endless { 0 } else { self.duration as i32 };
        let lasts = !self.is_instant || full_duration(duration, &self.base()) > 0.0 || is_endless;
        (self.is_active && self.flags & IS_HIDDEN == 0 && lasts).then(|| ShownEffect {
            icon: self.icon,
            cause: self.source.cause(),
            is_detrimental: self.flags & DETRIMENTAL != 0,
        })
    }
}

const DETRIMENTAL: u32 = 1 << 2;

fn any_effect() -> impl Strategy<Value = Effect> {
    let icon = prop_oneof![4 => 0..59_u32, 1 => prop::sample::select(vec![0, 48, 49, 50, 58, 59, 60, 63])];
    let source = prop_oneof![
        1 => Just(From::Nothing),
        4 => any::<[bool; 3]>().prop_map(From::Ingestible),
        1 => Just(From::Addiction),
        1 => Just(From::Spell),
    ];
    let bits = [DETRIMENTAL, MagicEffect::HAS_NO_DURATION, MagicEffect::HAS_NO_MAGNITUDE, 1 << 15];
    let chances = [0.5, 0.2, 0.2, 0.05].map(prop::bool::weighted);
    let flags = chances.prop_map(move |is_on| {
        bits.iter().zip(is_on).filter(|(_, is_on)| *is_on).fold(0, |flags, (bit, _)| flags | bit)
    });
    let times = (prop::sample::select(vec![0_u32, 0, 60]), prop::sample::select(vec![0.0_f32, 0.0, 2.5]));
    (icon, source, prop::bool::weighted(0.8), any::<bool>(), times, flags).prop_map(
        |(icon, source, is_active, is_instant, (duration, taper_seconds), flags)| Effect {
            icon,
            source,
            is_active,
            is_instant,
            duration,
            flags,
            taper_seconds,
        },
    )
}

/// What happens to an effect, by the original's numbers.
#[derive(Clone, Copy, Debug)]
enum Change {
    Began,
    Ended,
    Switched,
}

/// `nsPipboyStatsData::GetEffectIconID`
extern "win64" fn icon_of(effect: *const Address) -> u32 {
    // SAFETY: the game gives a pointer to an effect that we made.
    get(unsafe { *effect }, 0xf0)
}

/// `BGSKeywordForm::HasKeyword`. We have the addresses of the keywords behind the table.
extern "win64" fn has_keyword(keywords: Address, keyword: usize, _: usize) -> bool {
    !(0..KEYWORDS.len()).all(|index| get::<usize>(keywords, 8 + index * 8) != keyword)
}

/// `MagicItem::GetMagicType`, which each has beside its type of form.
extern "win64" fn magic_type(source: Address) -> u32 {
    get(source, 0x1c)
}

/// What stands for the three keywords.
static WORDS: LazyLock<[usize; 3]> = LazyLock::new(|| [(); 3].map(|()| memory(0x20) as usize));
static EFFECTS_OF_PLAYER: LazyLock<usize> = LazyLock::new(|| memory(0x20) as usize);

extern "win64" fn effects_of_player() -> usize {
    *EFFECTS_OF_PLAYER
}

fn new_effect() -> Address {
    let (effect, item, setting) = (memory(0x100), memory(0x30), memory(0x1c0));
    set(effect, 0x8, 1_u32);
    set(effect, 0x50, item);
    set(item, 0x10, setting);
    effect
}

fn write_effect(object: Address, effect: &Effect) {
    const IS_INACTIVE: u32 = 1 << 15;
    /// The number for what is cast at once, and another one.
    const INSTANT: u32 = 3;
    let item: Address = get(object, 0x50);
    let setting: Address = get(item, 0x10);
    set(object, 0xf0, effect.icon);
    set(object, 0x84, if effect.is_active { !IS_INACTIVE } else { IS_INACTIVE });
    set(object, 0x90, if effect.is_instant { INSTANT } else { 1 });
    set(item, 0x8, effect.duration);
    set(setting, 0x70, effect.flags);
    set(setting, 0xc8, effect.taper_seconds);
    // `kALCH` and `kSPEL`, and the kinds of magic for an addiction and for a spell
    let (form, magic, has) = match effect.source {
        From::Nothing => {
            set(object, 0x48, ptr::null_mut::<c_void>());
            return;
        }
        From::Ingestible(has) => (0x30_u8, 8_u32, has),
        From::Addiction => (0x1f, 10, [false; 3]),
        From::Spell => (0x1f, 0, [false; 3]),
    };
    let (source, table, keywords_table) = (memory(0x100), memory(0x400), memory(0x20));
    set(table, 0x338, magic_type as *const c_void);
    set(keywords_table, 8, has_keyword as *const c_void);
    set(source, 0, table);
    set(source, 0x1a, form);
    set(source, 0x1c, magic);
    set(source, 0x80, keywords_table);
    for (index, (word, has)) in WORDS.iter().zip(has).enumerate() {
        set(source, 0x88 + index * 8, if has { *word } else { usize::MAX });
    }
    set(object, 0x48, source);
}

/// `PlayerActiveEffectIcons::GetIconArray`: the numbers of the pictures, each with its color.
fn icons_of(icons: Address) -> Vec<[u32; 2]> {
    // A `BSScrapArray`
    let list = memory(0x20);
    call!(0x1_40a0_a030, (Address, Address), icons, list);
    let items: Address = get(list, 8);
    (0..get::<u32>(list, 0x18) as usize).map(|index| get(items, index * 8)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_effects_have_a_picture() {
    let mut game = game();
    // Before anything changes it, and again at the end.
    let _: Choice = game.settings(0);
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signature of the function.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_40c4_21c0, icon_of as *const c_void)]) };
    let objects: Vec<_> = (0..EFFECTS).map(|_| new_effect()).collect();
    let change = prop::sample::select(vec![Change::Began, Change::Ended, Change::Switched, Change::Switched]);
    let steps = prop::collection::vec((0..EFFECTS, any_effect(), change), 1..30);
    let values = (prop::collection::vec(any_effect(), EFFECTS), steps, 0..5_u32);
    run(3000, &values, |(mut effects, steps, shown)| {
        let mut world = World::new(Given::default());
        for ((address, _), word) in KEYWORDS.iter().zip(&*WORDS) {
            world.set_global(*address, *word as u64);
        }
        // `nsHUDActiveEffects::UpdateSetting`, and what the settings show then
        let mut choice = Choice::default();
        choice.set(shown);
        call!(0x1_40a0_9d40, (u32), shown);
        prop_assert_eq!(choice.get(), call!(0x1_40a0_9d20, () -> u32,));
        prop_assert_eq!(Choice::default().get(), call!(0x1_40a0_9d10, () -> u32,));

        let (table, list) = (memory(0x80), *EFFECTS_OF_PLAYER as Address);
        set(table, 0x38, effects_of_player as *const c_void);
        set(world.player, 0x110, table);
        set(list, 0, objects.as_ptr());
        set(list, 0x10, EFFECTS as u32);
        for (object, effect) in objects.iter().zip(&effects) {
            write_effect(*object, effect);
        }
        let model = memory(0x480);
        call!(0x1_40a0_a180, (Address) -> Address, model);
        let mut is_there = [true; EFFECTS];
        let compare = |effects: &[Effect], is_there: &[bool]| {
            let had = effects.iter().zip(is_there).filter(|(_, is_there)| **is_there).map(|(effect, _)| effect);
            let ours = EffectIcons::new(had.filter_map(Effect::shown), &choice);
            call!(0x1_40a0_a2c0, (Address), model);
            prop_assert!(get::<bool>(model, 0x450));
            let ours: Vec<_> = ours.iter().map(|(icon, urgency)| [icon, urgency as u32]).collect();
            prop_assert_eq!(ours, icons_of(model.wrapping_byte_add(0x430)));
            Ok(())
        };
        compare(&effects, &is_there)?;
        for (number, effect, change) in steps {
            // Who has ended can only begin.
            let (effect, change) = match (change, is_there[number]) {
                (Change::Ended, _) => (effects[number].clone(), Change::Ended),
                (Change::Switched | Change::Began, false) => (effect, Change::Began),
                (Change::Switched | Change::Began, true) => {
                    // Where it comes from stays.
                    (Effect { is_active: effect.is_active, ..effects[number].clone() }, Change::Switched)
                }
            };
            is_there[number] = !matches!(change, Change::Ended);
            write_effect(objects[number], &effect);
            effects[number] = effect;
            let event = memory(0x10);
            set(event, 0, objects[number]);
            set(event, 8, change as u32);
            call!(0x1_40a0_a550, (Address, Address) -> u32, model, event);
            compare(&effects, &is_there)?;
        }
        call!(0x1_40a0_a240, (Address) -> u64, model);
        Ok(())
    });
    let _: Choice = game.settings(0);
}
