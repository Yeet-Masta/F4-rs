//! How building begins, what each picture brings, and how it ends.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::session::{AreaLimit, Leaving, Moment, Notice, Session, Step};
use f4_oracle::game::Game;

use crate::{
    loaded::nothing,
    original::{Object, call, known, known_form, make_thing, read, room, world, write},
    stage::{
        CURRENT_WORKSHOP, WORKSHOP, add_settlement, alone, named, note, noting, replace_method, take_deeds, with_all,
    },
};

/// Where the game has the workbench of the last time.
const LAST_WORKSHOP: usize = 0x1_458d_fdc0;
/// The keyword `WorkshopLinkedBuildAreaEdgeKeyword`.
const BORDER: usize = 0x1_458e_0970;
/// How long nothing can be built, and how long the player can still be outside.
const PAUSE: usize = 0x1_458d_f60c;
const TIME_OUTSIDE: usize = 0x1_458d_f5d0;
/// Whether the player stops, and whether they can come back.
const IS_LEAVING: usize = 0x1_458d_f5eb;
const CAN_RETURN: usize = 0x1_458d_f5ec;
const HAS_NEW_ROOFS: usize = 0x1_458d_f615;
const PLAYER: usize = 0x1_45aa_4388;
const SECONDS: usize = 0x1_45b5_b6d0;

static IS_FIRST_PERSON: AtomicBool = AtomicBool::new(false);
static IS_INSIDE: AtomicBool = AtomicBool::new(false);

extern "win64" fn is_first_person(_: Object, _: u32) -> bool {
    IS_FIRST_PERSON.load(Ordering::Relaxed)
}

extern "win64" fn is_inside(_: Object, _: Object) -> bool {
    IS_INSIDE.load(Ordering::Relaxed)
}

extern "win64" fn allow_idle_camera(_: Object, is_allowed: bool) {
    note(Step::AllowIdleCamera(is_allowed));
}

extern "win64" fn show_border(_: Object, visitor: &Object, keyword: Object) {
    assert_eq!(keyword, known_form(BORDER));
    note(Step::ShowBorder(read(*visitor, 0)));
}

extern "win64" fn hide_menu(can_return: bool) {
    note(Step::HideMenu { can_return });
}

extern "win64" fn tell_mode(_: Object, event: Object) {
    /// Where the event says whether building begins.
    const IS_BEGINNING: usize = 8;
    note(Step::TellMode(read(event, IS_BEGINNING)));
}

/// What the player can do is off or on by groups of it.
extern "win64" fn allow(_: Object, _: u32, groups: u32, is_allowed: bool, _: u32) {
    note((groups, is_allowed));
}

extern "win64" fn make_layer(_: Object, layer: Object, _: Object) {
    write(layer, 0, room(0x10));
}

extern "win64" fn free_controls(_: Object) -> i32 {
    note(Step::FreeControls);
    // Somebody else still has it, so that the game does not free it.
    1
}

extern "win64" fn tell_border(_: Object, is_outside: &bool) {
    note(("outside", *is_outside));
}

fn functions() -> Vec<(usize, *const c_void)> {
    vec![
        // The camera.
        (0x1_4124_e7f0, is_first_person as _),
        (0x1_4124_a230, noting!(Step::ForceFirstPerson)),
        (0x1_4124_a520, noting!(Step::ForceThirdPerson)),
        (0x1_4124_a850, allow_idle_camera as _),
        // The controls.
        (0x1_41b2_0a70, make_layer as _),
        (0x1_41b2_1ea0, allow as _),
        (0x1_41b2_2460, free_controls as _),
        // The menu.
        (0x1_4021_22e0, noting!(Step::BuildMenu)),
        (0x1_40be_fd00, noting!(Step::ShowMenu)),
        (0x1_40be_fd70, hide_menu as _),
        // `BaseExtraList::AddExtra`, and the marks around a settlement.
        (0x1_4008_0410, noting!(Step::AddSettlement)),
        (0x1_4022_6110, show_border as _),
        // `CreateSharedWorkshopContainer`, `DestroySharedWorkshopContainer` and `Budget::Initialize`.
        (0x1_4020_e150, noting!(Step::ShareContainers)),
        (0x1_4020_e1f0, noting!(Step::ForgetContainers)),
        (0x1_4020_5040, noting!(Step::TakeSize)),
        (0x1_401f_5d40, noting!(Step::AddUpResources)),
        (0x1_4024_78c0, tell_mode as _),
        // The bodies of what can be scrapped.
        (0x1_4021_7620, noting!(Step::AddBodies)),
        (0x1_4021_7bf0, noting!(Step::RemoveBodies)),
        (0x1_4020_b6e0, noting!(Step::CancelEdit)),
        (0x1_4020_cce0, noting!(Step::RemoveOffer)),
        // What is done in each picture.
        (0x1_4020_fc00, noting!(Step::DropUnsupported)),
        (0x1_4020_e390, noting!(Step::AddUpWaiting)),
        (0x1_4021_9d00, noting!(Step::TakeAlong)),
        (0x1_4022_6860, noting!(Step::CheckBeds)),
        (0x1_401f_4960, is_inside as _),
        (0x1_4024_57c0, tell_border as _),
        (0x1_401f_2d20, noting!(Step::EmptyWorkbenches)),
        // How things look.
        (0x1_401f_6170, nothing as _),
        (0x1_401e_8220, nothing as _),
        (0x1_401e_82a0, nothing as _),
        (0x1_4283_40f0, nothing as _),
        (0x1_4283_4180, nothing as _),
        (0x1_40ae_1e90, nothing as _),
        (0x1_4004_31d0, nothing as _),
    ]
}

fn prepare(game: &Game) -> Object {
    const PUT_WEAPON_AWAY: usize = 0x648 / 8;
    const PERSON: usize = 0x1000;
    write(BORDER, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
    let player = room(PERSON);
    write(player, 0, [nothing as *const c_void; 400].to_vec().leak().as_ptr().expose_provenance());
    replace_method(player, PUT_WEAPON_AWAY, noting!(Step::PutWeaponAway));
    write(PLAYER, 0, player);
    player
}

/// What the game did, where the groups of controls count as one step.
fn steps_of_game() -> Vec<String> {
    let allowed: Vec<_> =
        [(u32::MAX, false), (1, true), (2, true), (8, true), (0x10, true), (0x100, false), (0x400, true)]
            .map(|group| format!("{group:?}"))
            .into();
    let mut steps = take_deeds();
    if let Some(start) = steps.windows(allowed.len()).position(|steps| *steps == allowed[..]) {
        steps.splice(start..start + allowed.len(), named([Step::LimitControls]));
    }
    steps
}

#[test]
#[ignore = "needs the game's executable"]
fn building_goes_on_in_the_same_steps() {
    /// Where the player says whether a weapon is out.
    const WEAPON: usize = 0x134;
    let mut game = alone();
    let player = prepare(&game);
    let limit: AreaLimit = game.settings(0);
    let functions = functions();
    let base = game.create_form(Tag(*b"ACTI")).unwrap().address;
    let none: u32 = read(0x1_438c_ce04, 0);
    let (mut ends, mut notices) = (0, 0);
    for seed in 1..=300 {
        let mut random = Random::new(seed);
        let mut session = Session::default();
        for handle in [CURRENT_WORKSHOP, LAST_WORKSHOP] {
            write(handle, 0, none);
        }
        for number in [PAUSE, TIME_OUTSIDE] {
            write(number, 0, 0.0_f32);
        }
        for flag in [IS_LEAVING, CAN_RETURN, HAS_NEW_ROOFS] {
            write(flag, 0, false);
        }
        let workbench = make_thing(&game, WORKSHOP, base);
        let has_settlement = random.below(2) == 0;
        if has_settlement {
            add_settlement(&game, workbench);
        }
        world().keywords.insert((workbench, known_form(known::WORKSHOP)));
        for turn in 0..2 {
            // The second time it is the same place, without naming it.
            let (chosen, was_first) = (turn == 0, random.below(2) == 0);
            IS_FIRST_PERSON.store(was_first, Ordering::Relaxed);
            take_deeds();
            with_all(&mut game, &functions, |game| {
                call!(game, 0x1_4020_a3a0, fn(Object), if chosen { workbench } else { 0 });
            });
            let ours = session.begin(chosen.then_some(WORKSHOP), was_first);
            let ours = ours.into_iter().filter(|step| !has_settlement || *step != Step::AddSettlement);
            assert_eq!(named(ours), steps_of_game(), "{seed}: the beginning");
            assert_eq!(session.workbench(), Some(WORKSHOP));

            while session.workbench().is_some() {
                let moment = Moment {
                    // Such numbers add up without rounding, so the time is over to the point now and then.
                    seconds: random.below(12) as f32 * 0.25,
                    is_inside: random.below(4) == 0,
                    has_weapon_out: random.below(3) == 0,
                };
                if random.below(4) == 0 {
                    session.note_new_roofs();
                    write(HAS_NEW_ROOFS, 0, true);
                }
                if random.below(4) == 0 {
                    session.wait(1.5);
                    write(PAUSE, 0, 1.5_f32);
                }
                if random.below(12) == 0 {
                    let can_return = random.below(2) == 0;
                    session.leave(Leaving { can_return });
                    call!(game, 0x1_4020_a7b0, fn(bool), can_return);
                }
                IS_INSIDE.store(moment.is_inside, Ordering::Relaxed);
                write(SECONDS, 0, moment.seconds);
                write(player, WEAPON, if moment.has_weapon_out { 3_u32 } else { random.below(3) } << 1);
                with_all(&mut game, &functions, |game| call!(game, 0x1_401e_f4e0, fn(Object), room(0x30)));

                let (before, after, notice) = session.pass(&moment, &limit);
                let told = match notice {
                    Some(Notice::Outside(_)) => vec![("outside", true)],
                    Some(Notice::BackInside) => vec![("outside", false)],
                    // The menu hears of the end, and nobody of this.
                    Some(Notice::TooLate) | None => Vec::new(),
                };
                let mut ours = named(told);
                ours.extend(named(before));
                // Who checks the beds adds up the resources then.
                ours.extend(after.iter().flat_map(|step| named([*step, Step::AddUpResources])));
                assert_eq!(ours, steps_of_game(), "{seed}: {moment:?}");
                assert_eq!(session.pause(), read::<f32>(PAUSE, 0), "{seed}: {moment:?}");
                notices += usize::from(notice.is_some());
                ends += usize::from(notice == Some(Notice::TooLate));
                let is_over = read::<u32>(CURRENT_WORKSHOP, 0) == none;
                assert_eq!(session.workbench().is_none(), is_over);
            }
        }
        assert_eq!(session.last_workbench(), Some(FormId(WORKSHOP.0)));
    }
    write(PLAYER, 0, 0_usize);
    assert!(ends > 50 && notices > 200, "{ends} ends, {notices} notices");
}
