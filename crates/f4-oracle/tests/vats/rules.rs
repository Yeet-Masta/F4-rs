//! Time, harm to the player, and the light on the target.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use f4_forms::camera::CameraShot;
use f4_gameplay::vats::{
    light::{LightSettings, Lit},
    time::{Shown, SlowTime, TimeSettings, WorldTime, of_others, of_player},
};
use f4_oracle::{
    assert_same,
    numbers::many_cases,
    shading::{Memory, nothing},
};
use glam::Vec3;
use proptest::prelude::*;

use super::{functions, layout, prepared, set_player, with_all};

static IS_MENU_OPEN: AtomicBool = AtomicBool::new(false);
static LEVEL: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static MODEL: AtomicUsize = AtomicUsize::new(0);

mod stand_ins {
    use super::*;

    pub extern "win64" fn is_menu_open() -> bool {
        IS_MENU_OPEN.load(Relaxed)
    }
    pub extern "win64" fn light_level() -> f32 {
        f32::from_bits(LEVEL[0].load(Relaxed))
    }
    pub extern "win64" fn moving_light() -> f32 {
        f32::from_bits(LEVEL[1].load(Relaxed))
    }
    pub extern "win64" fn model() -> usize {
        MODEL.load(Relaxed)
    }
}

/// A factor as shots have them. Some shots have none.
fn factor() -> impl Strategy<Value = f32> {
    prop_oneof![1 => Just(0.0f32), 4 => 0f32..2.0]
}

fn slow_time() -> impl Strategy<Value = SlowTime> {
    (factor(), factor()).prop_map(|(world, player)| SlowTime { world, player })
}

fn world_time() -> impl Strategy<Value = WorldTime> {
    (factor(), factor()).prop_map(|(factor, next)| WorldTime { factor, next })
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn time(
        seed: u32,
        is_shown: bool,
        has_shot: bool,
        factors in [factor(), factor()],
        slow in slow_time(),
        world in world_time(),
        reloads: bool,
        is_with_player: bool,
        who in 0..3usize,
    ) {
        const TIME: usize = 0x1_4384_57d0;
        /// A command that loads the weapon, and where a command has the handle of its target.
        const RELOAD: u32 = 5;
        const SHOT: u32 = 4;
        const TARGET: usize = 8;

        let mut game = prepared();
        let settings: TimeSettings = game.settings(seed);
        let [mut vats, mut context, mut shot, mut command, mut player, mut other] = [(); 6].map(|()| Memory::new());
        set_player(&game, &player);
        let stranger = Memory::new();
        for (place, factor) in [0x70, 0x74].into_iter().zip(factors) {
            shot.set(place, factor);
        }
        context.set(layout::SHOT, if has_shot { shot.address() } else { 0 });
        command.set(0, 1000u32);
        command.set(4, if reloads { RELOAD } else { SHOT });
        command.set(TARGET, 1u32);
        command.set(layout::IS_PAIRED, if is_with_player { 4u8 } else { 0 });
        let commands = [command.address()];
        vats.set(layout::IS_ON, u32::from(is_shown));
        vats.set(layout::CONTEXT, context.address());
        vats.set(layout::COMMANDS, commands.as_ptr());
        vats.set(layout::COMMAND_COUNT, 1u32);
        vats.set(layout::SLOW, [slow.world, slow.player]);
        vats.set(layout::STRANGER, stranger.address());
        player.set(0x1a, 0x41u8);
        other.set(0x1a, 0x41u8);
        other.set(0x20 + 8, 1_000_000u32);
        // SAFETY: the stand-ins take the arguments of the originals that they look at, and `GetTimeMultiplier` gets an
        // object and somebody who have all that it looks at.
        let theirs = unsafe {
            *game.global::<[f32; 2]>(TIME) = [world.factor, world.next];
            let replaced = [
                (0x1_404a_34c0, stand_ins::is_menu_open as *const c_void),
                (0x1_4000_ab60, give_target as *const c_void),
            ];
            TARGET_OF_COMMAND.store(other.address(), Relaxed);
            IS_MENU_OPEN.store(true, Relaxed);
            with_all(&mut game, &replaced, |game| {
                let who = [player.address(), stranger.address(), other.address()][who];
                if who == stranger.address() {
                    (stranger.address() as *mut u8).add(0x1a).write(0x41);
                }
                game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x1_40fe_3da0)(vats.address(), who)
            })
        };
        let form = CameraShot { time_factors: [factors[0], factors[1], 0.0], ..CameraShot::default() };
        let shown = Shown { shot: (is_shown && has_shot).then_some(&form), reloads };
        let of_player = of_player(&settings, shown, slow, world);
        let ours = if who < 2 {
            of_player
        } else {
            of_others(shown, (is_shown && is_with_player).then_some(of_player), world)
        };
        assert_same!(ours, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn slowed_time_and_harm(seed: u32, before in slow_time(), now in slow_time(), is_shown: bool, is_open: bool) {
        static FACTOR: AtomicU32 = AtomicU32::new(0);
        extern "win64" fn set_factor(_: usize, factor: f32, _: bool) {
            FACTOR.store(factor.to_bits(), Relaxed);
        }
        const NOT_SET: u32 = u32::MAX;

        let mut game = prepared();
        let settings: TimeSettings = game.settings(seed);
        let mut vats = Memory::new();
        vats.set(layout::IS_ON, u32::from(is_shown));
        vats.set(layout::SLOW, [before.world, before.player]);
        IS_MENU_OPEN.store(is_open, Relaxed);
        FACTOR.store(NOT_SET, Relaxed);
        let replaced = [
            (0x1_41b1_39a0, set_factor as *const c_void),
            (0x1_4204_c870, nothing as *const c_void),
            (0x1_4204_2160, stand_ins::is_menu_open as *const c_void),
        ];
        // SAFETY: the signatures are those of `SetMagicTimeSlowdown` and `GetPlayerDamageMult`.
        let harm = unsafe {
            with_all(&mut game, &replaced, |game| {
                let set = game.function::<unsafe extern "win64" fn(usize, f32, f32)>(0x1_40fe_39f0);
                set(vats.address(), now.world, now.player);
                game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_40fe_0d30)(vats.address())
            })
        };
        let mut ours = before;
        let factor = ours.set(now.world, now.player).map_or(NOT_SET, f32::to_bits);
        prop_assert_eq!(factor, FACTOR.load(Relaxed));
        prop_assert_eq!([ours.world, ours.player], vats.get::<[f32; 2]>(layout::SLOW));
        assert_same!(settings.damage_factor(is_shown, is_open), harm);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn light(
        seed: u32,
        from in prop::array::uniform3(-500f32..500.0),
        position in prop::array::uniform3(-500f32..500.0),
        middle in prop::array::uniform3(-500f32..500.0),
        level in -200f32..600.0,
        moving_part in 0f32..1.0,
        is_near in 0..20u32,
    ) {
        let from = if is_near == 0 { position } else { from };
        let mut game = prepared();
        let settings: LightSettings = game.settings(seed);
        let [mut vats, mut holder, mut lamp, mut person, mut model] = [(); 5].map(|()| Memory::new());
        lamp.set(0, functions(&[(0x168, nothing as *const c_void)]));
        holder.set(0xb8, lamp.address());
        vats.set(0x78, holder.address());
        model.set(0xb0, middle);
        person.set(0, functions(&[(0x460, stand_ins::model as *const c_void)]));
        person.set(0x1a, 0x41u8);
        person.set(0xd0, position);
        person.set(0x300, person.address());
        MODEL.store(model.address(), Relaxed);
        LEVEL[0].store(level.to_bits(), Relaxed);
        LEVEL[1].store(moving_part.to_bits(), Relaxed);
        let replaced = [
            (0x1_40e4_60c0, stand_ins::light_level as *const c_void),
            (0x1_40e7_6f00, stand_ins::moving_light as *const c_void),
        ];
        // SAFETY: the signature is that of `SetVATSLight`, and the objects have all that it looks at.
        unsafe {
            with_all(&mut game, &replaced, |game| {
                let target = person.address();
                let update = game.function::<unsafe extern "win64" fn(usize, &[f32; 3], &usize)>(0x1_40fe_4ed0);
                update(vats.address(), &from, &target);
            });
        }
        let [from, position, middle] = [from, position, middle].map(Vec3::from);
        let ours = settings.lamp(from, &Lit { position, middle, level, moving_part });
        // Nobody sees the last bits of a light.
        let is_near = |ours: f32, theirs: f32| (ours - theirs).abs() <= 1e-3 + theirs.abs() * 1e-5;
        let place: Vec3 = lamp.get(0xa0);
        for (ours, theirs) in ours.position.to_array().into_iter().zip(place.to_array()) {
            prop_assert!(is_near(ours, theirs), "{} here, {} in the game", ours, theirs);
        }
        let radius: [f32; 3] = lamp.get(0x138);
        prop_assert!(is_near(ours.radius, radius[0]), "{} here, {radius:?} in the game", ours.radius);
        let color: [f32; 3] = lamp.get(0x12c);
        for (ours, theirs) in ours.color.to_array().into_iter().zip(color) {
            assert_same!(ours, theirs);
        }
    }
}

static TARGET_OF_COMMAND: AtomicUsize = AtomicUsize::new(0);

/// `BSPointerHandleManagerInterface::GetSmartPointer` for the target of the command.
extern "win64" fn give_target(_: &u32, out: &mut usize) -> bool {
    *out = TARGET_OF_COMMAND.load(Relaxed);
    true
}
