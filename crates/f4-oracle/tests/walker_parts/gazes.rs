//! Somebody who is told to look at something, in both programs.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    controller::{
        gaze::{Gaze, GazeSettings, GazeStage, Importance},
        planning::{Proposal, Vigor, Weighted},
    },
    follow::{
        Look,
        facing::{FaceTarget, FacingSettings, LookAt, Viewer},
    },
    walk::{angles::wrapped, saved::Saved},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{
        Address, Choices, answer, begin, body, call, get, is_complete, memory, object, part, put, registry, set_body,
        state_with,
    },
    people::names,
    streams::{Loading, Saving, read, write},
};

thread_local! {
    static VIEWER: RefCell<Viewer> = RefCell::default();
    static PATH: RefCell<Option<Vec3>> = const { RefCell::new(None) };
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn height(_: Address) -> f32 {
        VIEWER.with_borrow(|viewer| viewer.height)
    }

    pub unsafe extern "win64" fn can_turn(_: Address) -> bool {
        body(|body| body.can_turn)
    }

    pub unsafe extern "win64" fn viewer(_: Address, position: Address, angles: Address) {
        let viewer = VIEWER.with_borrow(|viewer| *viewer);
        // SAFETY: the game passes places for two vectors.
        unsafe {
            answer(position, viewer.position.to_array());
            answer(angles, viewer.angles.to_array());
        }
    }

    pub unsafe extern "win64" fn leans(_: Address) -> bool {
        VIEWER.with_borrow(|viewer| viewer.leans)
    }

    pub unsafe extern "win64" fn path(_: Address, place: Address) -> bool {
        let Some(path) = PATH.with_borrow(|path| *path) else { return false };
        // SAFETY: the game passes a place for a vector.
        unsafe { answer(place, path.to_array()) };
        true
    }
}

/// `BSPathingFaceTarget`.
pub fn target_of_game(target: Option<FaceTarget>) -> Address {
    let place = memory(0x20);
    let Some(target) = target else {
        // As the constructor leaves it.
        put(place, 4, [f32::MAX; 3]);
        put(place, 0x14, [f32::MAX; 2]);
        return place;
    };
    let (kind, point, heading) = match target.at {
        LookAt::Heading(heading) => (1, Vec3::ZERO, heading),
        LookAt::Point(point) => (2, point, 0.0),
        LookAt::Level(point) => (3, point, 0.0),
    };
    put(place, 0, kind);
    put(place, 4, point.to_array());
    put(place, 0x10, [heading, target.left, target.right]);
    place
}

fn any_target(choices: &mut Choices, around: Vec3) -> FaceTarget {
    let point = around + choices.vector(400.0);
    let at = match choices.0.below(3) {
        0 => LookAt::Heading(choices.between(-3.2, 3.2)),
        1 => LookAt::Point(point),
        _ => LookAt::Level(point),
    };
    FaceTarget { at, left: choices.between(0.0, 0.8), right: choices.between(0.0, 0.8) }
}

/// The game's `MovementAgentActorState`.
struct Original<'g> {
    game: &'g Game,
    part: Address,
}

impl<'g> Original<'g> {
    fn new(game: &'g Game) -> Self {
        let it = memory(0x80);
        call!(game, 0x1_4250_2540, (Address) -> Address, it);
        put(
            it,
            0x10,
            object(&state_with(&[
                (16, answers::height as *const c_void),
                (24, answers::can_turn as *const c_void),
                (26, answers::viewer as *const c_void),
                (27, answers::leans as *const c_void),
            ])),
        );
        put(it, 0x50, registry(&[(names::PATH, object(&[(26, answers::path as *const c_void)]))]));
        Self { game, part: it }
    }

    fn next(&self) -> Proposal {
        let place = memory(0x80);
        call!(self.game, 0x1_4250_2960, (Address, Address, Address), part(self.part, 0x18), memory(0x10), place);
        let look = get::<Weighted<[f32; 3]>>(place, 0x30);
        let vigor = get::<f32>(place, 0x40);
        Proposal {
            look: (look.weight > 0.0)
                .then(|| Weighted { weight: look.weight, value: Look::At(Vec3::from(look.value)) }),
            vigor: (vigor > 0.0).then(|| {
                let numbers: Address = get(place, 0x48);
                let [x, y, z, _, acceleration, deceleration, turn_acceleration] = get::<[f32; 7]>(numbers, 0x10);
                let vigor_of = Vigor { acceleration, deceleration, turn: Vec3::new(x, y, z), turn_acceleration };
                Weighted { weight: vigor, value: vigor_of }
            }),
            ..Proposal::default()
        }
    }
}

/// Whether both want the same. Directions come from angles with another formula for sines in the game, and are not well
/// known if they are steep.
fn is_same(ours: &Proposal, theirs: &Proposal) -> bool {
    const TOLERANCE: Vec3 = Vec3::new(1e-3, 1e-3, 1e-4);
    let is_same_look = match (ours.look, theirs.look) {
        (Some(Weighted { weight, value: Look::At(angles) }), Some(theirs)) => {
            let Look::At(other) = theirs.value else { return false };
            let off = Vec3::from_array((angles - other).to_array().map(wrapped));
            weight == theirs.weight && off.abs().cmple(TOLERANCE).all()
        }
        (ours, theirs) => ours == theirs,
    };
    is_same_look && ours.vigor == theirs.vigor
}

#[test]
#[ignore = "needs the game's executable"]
fn people_look_at_their_targets_in_the_same_way() {
    let game = game();
    let (mut settings, mut facing) = (GazeSettings::default(), FacingSettings::default());
    let (mut turned, mut ignored, mut rested) = (0, 0, 0);
    for seed in 0..4_000 {
        begin();
        let choices = &mut Choices::new(seed);
        if seed % 50 == 0 {
            (settings, facing) = (game.settings(seed), game.settings(seed));
        }
        let (mut ours, mut original) = (Gaze::default(), Original::new(&game));
        let mut body = choices.body();
        for step in 0..30 {
            if choices.one_in(6) {
                let before = body;
                body = choices.body();
                body.position = before.position + choices.vector(100.0);
            }
            body.can_turn = !choices.one_in(12);
            set_body(&body);
            let viewer = Viewer {
                position: body.position + choices.vector(80.0),
                angles: choices.vector(3.2),
                height: choices.between(0.0, 120.0),
                leans: choices.one_in(3),
            };
            VIEWER.replace(viewer);
            let path = (!choices.one_in(3)).then(|| choices.vector(1.0));
            PATH.replace(path);
            if step == 0 || choices.one_in(10) {
                let (importance, is_on) = (choices.0.below(2), !choices.one_in(4));
                ours.enter(if importance == 0 { Importance::Usual } else { Importance::Always }, is_on);
                // A number and a flag, as the sets of parts have them.
                let bytes = [importance as u8, 0, 0, 0, is_on.into()];
                let loading = Loading::new(&game, &bytes, 68);
                call!(game, 0x1_4250_2820, (Address, Address), original.part, loading.stream);
                assert_eq!(loading.place(), bytes.len());
            }
            if step == 0 || choices.one_in(6) {
                let target = (!choices.one_in(6)).then(|| any_target(choices, body.position));
                let (turn, acceleration) = (choices.between(0.0, 1.0), choices.between(0.0, 3.0));
                ours.look_at(target, turn, acceleration);
                let of_game = target_of_game(target);
                let place = part(original.part, 0x20);
                call!(game, 0x1_4250_2b90, (Address, Address, f32, f32), place, of_game, turn, acceleration);
            }
            let when = format!("{seed} {step}: {ours:?} {body:?} {viewer:?} {path:?}");
            let can_be_ignored = call!(game, 0x1_4250_2ca0, (Address) -> bool, part(original.part, 0x28));
            assert_eq!(ours.can_be_ignored(&body, &viewer, path, &settings, &facing), can_be_ignored, "{when}");
            let (proposal, theirs) = (ours.next(&body, &viewer, path, &settings, &facing), original.next());
            assert!(is_same(&proposal, &theirs), "{when}\n{proposal:?}\n{theirs:?}");
            turned += u32::from(ours.stage == GazeStage::Turns);
            rested += u32::from(ours.stage == GazeStage::Rests && ours.target.is_some());
            ignored += u32::from(can_be_ignored && ours.target.is_some());
            if let Some(Weighted { value: Look::At(angles), .. }) = proposal.look
                && choices.one_in(2)
            {
                // They turn there, or nearly.
                body.angles.z = angles.z + choices.one_of(&[0.0, 0.01, 0.1]);
            }
            if choices.one_in(8) {
                let saving = Saving::new(&game);
                call!(game, 0x1_4250_2e00, (Address, Address), original.part, saving.stream);
                let bytes = write(|output| ours.visit(output));
                assert_eq!(bytes, saving.written(), "{when}");
                // Both go on from what was saved.
                original = Original::new(&game);
                let loading = Loading::new(&game, &bytes, 68);
                call!(game, 0x1_4250_2e90, (Address, Address), original.part, loading.stream);
                ours = Gaze::default();
                read(&bytes, 68, |input| ours.visit(input));
            }
        }
        assert!(is_complete(), "{seed}");
    }
    println!("{turned} turned, {rested} rested, {ignored} ignored");
    assert!(turned > 20_000 && rested > 10_000 && ignored > 2_000);
}
