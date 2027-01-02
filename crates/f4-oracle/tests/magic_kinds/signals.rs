//! What an effect hears of from elsewhere: the player's buttons and menus, animations, weapons, and who sees the player.

use f4_forms::magic::Archetype;
use f4_gameplay::magic::{
    active::{EffectKey, Work},
    effects::{Deed, Obstacle},
};
use f4_oracle::records::GameForm;

use crate::{
    casting::scene::Scene,
    original::{self, read, with, write},
    theirs,
};

/// Something that effects of somebody are told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// The player presses the button to jump, or lets go of it.
    Button(bool),
    /// A menu opens.
    Menu,
    /// The player begins to aim in V.A.T.S., or is done.
    Aim(bool),
    /// Something hit a ward.
    WardWasHit,
    /// The animation of an arrival is where somebody appears.
    Arrival,
    WeaponWasChanged,
    WeaponWasPutAway,
}

/// What effects of a kind hear of, if they hear of anything.
pub fn of_kind(kind: Archetype) -> &'static [Signal] {
    match kind {
        Archetype::Jetpack => &[Signal::Button(true), Signal::Button(true), Signal::Button(false), Signal::Menu],
        Archetype::SlowTime => &[Signal::Aim(true), Signal::Aim(false)],
        Archetype::AccumulatingMagnitude => &[Signal::WardWasHit],
        Archetype::SummonCreature => &[Signal::Arrival],
        Archetype::EnhanceWeapon => &[Signal::WeaponWasChanged, Signal::WeaponWasPutAway],
        _ => &[],
    }
}

/// Tells the effects of somebody in both, as far as the game would.
pub fn send(scene: &mut Scene<'_>, signal: Signal, who: usize) {
    let body = &scene.stage.people[who].body;
    let is_in_air = body.jumps || body.motion.is_some_and(|motion| motion.is_falling);
    let is_for_player = matches!(signal, Signal::Button(_) | Signal::Menu | Signal::Aim(_));
    // A button only counts in the air.
    if is_for_player && scene.stage.player != Some(who) || signal == Signal::Button(true) && !is_in_air {
        return;
    }
    let arriving: Vec<EffectKey> = scene.effects[who]
        .iter()
        .filter(|(_, active)| matches!(&active.work, Work::Deed(Deed::Summoning(_))))
        .map(|(key, _)| key)
        .collect();
    scene.with_effects(who, |affected| match signal {
        Signal::Button(true) => affected.turn_on_jetpack(),
        Signal::Button(false) | Signal::Menu => affected.turn_off_jetpack(),
        Signal::Aim(is_aiming) => affected.aim_in_vats(is_aiming),
        Signal::WardWasHit => affected.hold_wards(),
        Signal::Arrival => arriving.into_iter().for_each(|key| affected.arrive(key)),
        Signal::WeaponWasChanged => affected.weapon_was_changed(),
        Signal::WeaponWasPutAway => affected.weapon_was_put_away(),
    });
    let effects = original::effects(scene.people, who, |magic, place| scene.archetype_of(magic, place));
    let list = with(|it| it.lists[who]);
    // SAFETY: a list of effects, in the same order.
    let addresses: Vec<usize> = unsafe { GameForm { address: list }.array(0) };
    for (effect, seen) in addresses.into_iter().zip(effects) {
        // SAFETY: an effect of this archetype.
        unsafe { tell(effect, scene.archetype_of(seen.magic, seen.place), signal) };
    }
    scene.compare(format!("{signal:?} to {who}"));
}

/// Calls what one effect of the game hears this with.
///
/// # Safety
///
/// There must be an effect of this archetype.
unsafe fn tell(effect: usize, archetype: Archetype, signal: Signal) {
    /// The parts of an effect that hear of buttons, of menus, of aiming, and of weapons.
    const BUTTONS: usize = 0xb8;
    const MENUS: usize = 0xc8;
    const AIMING: usize = 0xa8;
    const WEAPONS: usize = 0xb8;

    const BUTTON: usize = 0x1_40c6_0970;
    const MENU: usize = 0x1_40c6_08b0;
    const AIM: usize = 0x1_40c8_3340;
    const NAMES_OF_MENUS: usize = 0x1_4204_c870;
    const WARD: usize = 0x1_40df_bcb0;
    const ARRIVAL: usize = 0x1_40c8_6870;
    const WEAPON: usize = 0x1_40d2_3db0;
    /// The name of the event that an arrival waits for.
    const NAME_OF_ARRIVAL: usize = 0x1_45a6_af38;

    type Hear<T> = unsafe extern "win64" fn(usize, &T);
    /// How a button is: where it has its value, and for how long it was held.
    #[repr(C)]
    struct Button([u32; 14], f32, f32);
    #[repr(C)]
    struct OfMenu(usize, bool);

    // SAFETY: the signatures of the original, and the events as far as it looks at them.
    unsafe {
        let hear = |function: usize| std::mem::transmute::<usize, Hear<u32>>(function);
        match (signal, archetype) {
            (Signal::Button(is_down), Archetype::Jetpack) => {
                let button = Button([0; 14], if is_down { 1.0 } else { 0.0 }, if is_down { 0.0 } else { 0.5 });
                std::mem::transmute::<usize, Hear<Button>>(BUTTON)(effect + BUTTONS, &button);
            }
            (Signal::Menu, Archetype::Jetpack) => {
                std::mem::transmute::<usize, Hear<OfMenu>>(MENU)(effect + MENUS, &OfMenu(0, true));
            }
            (Signal::Aim(is_aiming), Archetype::SlowTime) => {
                let names = std::mem::transmute::<usize, unsafe extern "win64" fn() -> usize>(NAMES_OF_MENUS)();
                std::mem::transmute::<usize, Hear<OfMenu>>(AIM)(effect + AIMING, &OfMenu(read(names), is_aiming));
            }
            (Signal::WardWasHit, _) => {
                std::mem::transmute::<usize, Hear<usize>>(WARD)(0, &effect);
            }
            (Signal::Arrival, Archetype::SummonCreature) => {
                let name: usize = read(NAME_OF_ARRIVAL);
                std::mem::transmute::<usize, Hear<usize>>(ARRIVAL)(effect, &name);
            }
            (Signal::WeaponWasChanged, Archetype::EnhanceWeapon) => hear(WEAPON)(effect + WEAPONS, &0),
            (Signal::WeaponWasPutAway, Archetype::EnhanceWeapon) => hear(WEAPON)(effect + WEAPONS, &2),
            _ => {}
        }
    }
}

/// The answer whether somebody sees the player comes late, if one waits for it. Gives whether one did.
pub fn answer(scene: &mut Scene<'_>, who: usize, is_seen: bool) -> bool {
    let Some(asked) = theirs::take_question() else { return false };
    scene.with_effects(who, |affected| affected.player_was_looked_for(is_seen));
    theirs::answer(asked, is_seen);
    scene.compare(format!("{is_seen} that the player is seen"));
    true
}

/// What keeps a caster of the game from casting this kind of magic.
pub fn obstacle(caster: usize, kind: Archetype, goes_on: bool) -> Option<Obstacle> {
    const NEXT_HIT: usize = 0x40;
    /// Where the game has the numbers of its reasons, which it gives out when it needs them.
    const REASONS: [(usize, Obstacle); 4] = [
        (0x1_4378_7740, Obstacle::TimeIsSlow),
        (0x1_4378_7b78, Obstacle::HoldsSomething),
        (0x1_4378_aab0, Obstacle::NoWeapon),
        (0x1_4378_aab4, Obstacle::WeaponIsEnchanted),
    ];
    let check: usize = match kind {
        Archetype::SlowTime => 0x1_40c8_35e0,
        Archetype::Telekinesis => 0x1_40c8_9b30,
        Archetype::EnhanceWeapon => 0x1_40d2_3940,
        other => panic!("{other:?}"),
    };
    let mut reason = 0_u32;
    // SAFETY: a caster, the signature of all three, and four numbers of the game.
    unsafe {
        write(caster + NEXT_HIT, if goes_on { 1.0_f32 } else { 0.0 });
        let check =
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize, usize, &mut u32) -> bool>(check);
        if check(caster, 0, 0, &mut reason) {
            return None;
        }
        let found = REASONS.into_iter().find(|&(at, _)| read::<u32>(at) == reason);
        Some(found.expect("a reason").1)
    }
}
