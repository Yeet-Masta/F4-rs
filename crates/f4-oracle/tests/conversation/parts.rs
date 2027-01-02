//! Somebody joins a scene or leaves it, from a state that is made up.

use f4_ai::{
    conversation::{
        InScene,
        parts::{Leaving, Outside, Part},
    },
    packages::rules::kind::Kind,
};
use f4_core::random::Random;
use f4_forms::{Link, scene::Scene};

use crate::{
    original::{self, read, set_bits, write},
    passing::Both,
    street::{CROWD, once_in, pick},
};

/// Flags of somebody: that they are in a scene, and that they need another package, later or at once.
const FLAGS: usize = 0x2d0;
const IS_IN_SCENE: u32 = 1 << 3;
/// Flags of somebody: that the game keeps their package from a scene.
const MORE_FLAGS: usize = 0x440;
const KEEPS_PACKAGE: u32 = 1 << 4;
/// Where the game has the object that saves and loads.
const SAVES: usize = 0x1_45a7_3360;
/// Flags of somebody: that a scene holds them to their package.
const PACKAGE_FLAGS: usize = 0x43c;
const IS_KEPT: u32 = 1;
/// Where the player has the scene to which they can come back.
const KEPT_SCENE: usize = 0xd70;
/// The flag of a scene that runs.
const IS_RUNNING: u32 = 1;

/// What the game is told of somebody and a scene.
#[derive(Clone, Copy, Debug, Default)]
pub struct Case {
    pub part: Part,
    pub ignores_combat: bool,
    pub keeps_package: bool,
    /// What keeps somebody from looking for another package.
    pub is_forbidden: bool,
    pub is_commanded: bool,
    pub is_moved_by_game: bool,
}

/// What came of it in the game: in which scene somebody is now.
type Joined = Option<Option<Link<Scene>>>;

/// Lets somebody join a scene or leave theirs on both sides.
pub fn go_on(both: &mut Both<'_, '_>, random: &mut Random, seed: u32) {
    type SetScene = unsafe extern "win64" fn(usize, usize);

    let who = random.below(CROWD as u32) as usize;
    let case = Case {
        part: Part {
            is_optional: once_in(random, 3),
            follows_only_scene: once_in(random, 3),
            cannot_be_commanded: once_in(random, 3),
            is_running: !once_in(random, 4),
        },
        ignores_combat: once_in(random, 3),
        keeps_package: once_in(random, 3),
        is_forbidden: once_in(random, 4),
        is_commanded: once_in(random, 4),
        is_moved_by_game: once_in(random, 2),
    };
    let is_shared = (0..CROWD).any(|other| (other == who) != (both.ours.shared[other] == who));
    if !is_shared && once_in(random, 4) {
        // Few have the package that matters here.
        let package = Some(pick(random, &[Kind::Spectator, Kind::Sandbox]));
        both.ours.crowd[who].person.package = package;
        original::street(|street| street.crowd[who].person.package = package);
        original::show(who);
    }
    let person = both.ours.crowd[who].person;
    let scene = if once_in(random, 2) { None } else { Some(pick(random, &both.choices.scenes)) };
    let (key, it) = (both.ours.keys[who], original::body(who));
    let keeps_package = case.keeps_package;
    let is_held = person.seat.is_some() || !case.is_moved_by_game;
    let may_choose_package = !case.is_forbidden && !case.is_commanded && (who != 0 || !is_held);
    original::set_part(both.stage, who, &case, scene);
    let player = original::body(0).actor;
    write(player + KEPT_SCENE, 1usize);
    write(it.actor + 0x310, 1usize);
    set_bits(it.actor + PACKAGE_FLAGS, IS_KEPT, true);
    set_bits(it.actor + MORE_FLAGS, KEEPS_PACKAGE, keeps_package);
    // No save is being loaded. Other functions that run here know that there is none at all.
    let saves: usize = read(SAVES);
    write(SAVES, original::zeros(0x400));
    both.compare(
        format_args!("{who}: {scene:?}, {case:#?}, {person:#?}"),
        seed,
        |talks, stage| -> (Joined, [bool; 2]) {
            (stage.people.has_kept_scene, stage.people.is_kept_to_package) = (true, true);
            let joined = if let Some(scene) = scene {
                let has_joined = talks.join_scene(stage, key, scene, &case.part, case.ignores_combat);
                has_joined.then_some(Some(scene))
            } else {
                talks.leave_scene(stage, key, Leaving { keeps_package, may_choose_package });
                Some(None)
            };
            (joined, [stage.people.has_kept_scene, stage.people.is_kept_to_package])
        },
        |stage, _| {
            let address = if scene.is_some() { original::new_scene() } else { 0 };
            // SAFETY: the signature is that of `Actor::SetCurrentScene`.
            unsafe { stage.game.function::<SetScene>(0x1_40d7_2f20)(it.actor, address) };
            let joined = original::take_joined();
            if let Some(joined) = joined {
                assert_eq!(read::<u32>(it.actor + FLAGS) & IS_IN_SCENE != 0, joined.is_some());
            }
            let is_kept_to_package = read::<u32>(it.actor + PACKAGE_FLAGS) & IS_KEPT != 0;
            (joined, [read::<usize>(player + KEPT_SCENE) != 0, is_kept_to_package])
        },
    );
    write(SAVES, saves);
    set_bits(it.actor + MORE_FLAGS, KEEPS_PACKAGE, false);
    if scene.is_some() && !case.part.is_running {
        return;
    }
    let scene = scene.map(|scene| InScene { scene, is_paused: false, is_chat: false });
    let somebody = &mut both.ours.crowd[who];
    (somebody.person.scene, somebody.scene_ends) = (scene, false);
    original::street(|street| street.crowd[who].person.scene = scene);
    original::show_scene(both.stage, who);
}

/// The running flag for the scene that somebody joins.
pub const fn running(case: &Case) -> u32 {
    if case.part.is_running { IS_RUNNING } else { 0 }
}

/// What disturbs a scene, by its number in the game.
pub fn outside(number: u32) -> Option<Outside> {
    Some(match number {
        1 => Outside::Combat,
        2 => Outside::Talk,
        3 => Outside::WatchedCombat,
        _ => return None,
    })
}
