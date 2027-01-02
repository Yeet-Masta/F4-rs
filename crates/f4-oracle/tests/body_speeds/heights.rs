//! How high people are.

use std::cell::Cell;

use f4_ai::{
    life::{KnockedDown, Stance},
    movement::body::height::{Heights, KnownHeight, LookingHeight, Pose, PoseHeights, eye_level, measured},
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};

use crate::{
    original::{self, Made, World, amount, chance, place},
    paces::with_all,
};

/// Where the part for those who are close has the heights of poses, and what is added to the head.
const POSES: usize = 0x370;
const ABOVE_HEAD: usize = 0x3a0;
/// Where the part for those close by has the height.
const HEIGHT: usize = 0x2bc;
/// Where the remembered values have the height of the eyes, and the bits that say which are known.
const EYES: usize = 0x14;
const KNOWN: usize = 0x2c;
const EYES_ARE_KNOWN: u32 = 1 << 9;
/// Whether somebody is a ragdoll, in the flags of an actor.
const IS_LIMP: u32 = 1 << 18;
/// The usual height of eyes, in the player.
const USUAL_EYES: usize = 0xb90;
/// How high a node stands, in a node.
const PLACE: usize = 0xa8;
const SCALE: f32 = 69.991_25;

const BODY: usize = 0x1_40d8_66a0;
const NOW: usize = 0x1_40d8_6a10;
const EYES_NOW: usize = 0x1_40d8_6b20;
const EYES_STANDING: usize = 0x1_40d8_96e0;
const CAN_SNEAK: usize = 0x1_40d8_6eb0;
const SNEAKING: usize = 0x1_40d8_6930;
const LOOK: usize = 0x1_40dc_3450;
const LOOK_IN_POSE: usize = 0x1_40d8_6e40;
const IN_POSE: usize = 0x1_40d8_6c30;
const EYES_IN_POSE: usize = 0x1_40d8_6da0;
const ALL: usize = 0x1_40d8_6c70;
/// The same as [`BODY`], for who steers them.
const FOR_STEERING: usize = 0x1_40dc_33b0;

thread_local! {
    /// The head of the model, by address, and how high the box of a limp body is, in meters.
    static HEAD: Cell<usize> = const { Cell::new(0) };
    static LIMP: Cell<Option<f32>> = const { Cell::new(None) };
    /// Where people look at the actor, by the animations of a pose.
    static LOOKED_AT: Cell<f32> = const { Cell::new(0.0) };
}

extern "win64" fn head(_: usize) -> usize {
    HEAD.get()
}

extern "win64" fn limp_body() -> usize {
    usize::from(LIMP.get().is_some())
}

extern "win64" fn limp_box(_: usize, to: &mut [[f32; 4]; 2]) -> bool {
    *to = [[1.0, 2.0, 0.0, 0.0], [3.0, 5.0, LIMP.get().unwrap_or(0.0), 0.0]];
    true
}

extern "win64" fn looked_at(_: usize, _: u32, _: usize) -> f32 {
    LOOKED_AT.get()
}

const REPLACED: [(usize, *const ()); 4] = [
    (0x1_40e7_8520, head as *const ()),
    (0x1_40e7_8eb0, limp_body as *const ()),
    (0x1_41d8_10c0, limp_box as *const ()),
    (0x1_40e0_4dd0, looked_at as *const ()),
];

/// Somebody whose heights are asked for.
struct Person {
    world: World,
    /// 0 is all.
    attention: u8,
    poses: PoseHeights,
    /// The usual height of eyes.
    usual: f32,
    /// What is remembered.
    height: Option<f32>,
    eyes: Option<f32>,
    /// How high the box of the body is if physics moves it, in meters.
    limp: Option<f32>,
    /// Where the head is, and how far its top is above that.
    head: Option<[f32; 2]>,
}

impl Person {
    fn new(random: &mut Random) -> Self {
        // The eyes of the player are those of the camera.
        let mut world = World { is_player: false, ..World::new(random) };
        if chance(random, 8) {
            world.look = world.look.map(|look| look.with_z(0.0));
        }
        let mut pose = || if chance(random, 3) { 0.0 } else { amount(random, 150.0) };
        let poses = PoseHeights([(); 6].map(|()| [pose(), pose()]));
        Self {
            world,
            attention: random.below(3) as u8,
            poses: if chance(random, 3) { PoseHeights::default() } else { poses },
            usual: amount(random, 120.0),
            height: chance(random, 2).then(|| random.between(1.0, 150.0)),
            eyes: chance(random, 2).then(|| random.between(1.0, 150.0)),
            limp: chance(random, 3).then(|| amount(random, 2.0)),
            head: chance(random, 2).then(|| [amount(random, 5000.0), amount(random, 20.0)]),
        }
    }

    /// Lets the actor of the game be like that, with what it remembers.
    fn set(&self, game: &Game, made: &Made, node: usize) {
        made.set(game, &self.world, self.attention);
        LIMP.set(self.limp);
        HEAD.set(if self.head.is_some() { node } else { 0 });
        let [place, above] = self.head.unwrap_or_default();
        // SAFETY: the places are those of the original's fields.
        unsafe {
            *((made.middle_high + POSES) as *mut PoseHeights) = self.poses;
            *((made.middle_high + ABOVE_HEAD) as *mut f32) = above;
            *((node + PLACE) as *mut f32) = place;
            *((made.high + HEIGHT) as *mut f32) = self.height.unwrap_or(0.0);
            *((made.cached + EYES) as *mut f32) = self.eyes.unwrap_or(-1.0);
            *((made.cached + KNOWN) as *mut u32) = if self.eyes.is_some() { EYES_ARE_KNOWN } else { 0 };
            *((made.player + USUAL_EYES) as *mut f32) = self.usual;
            *((made.actor + place::FLAGS) as *mut u32) = if self.limp.is_some() { IS_LIMP } else { 0 };
        }
    }

    /// The height of the body, when it is asked for the first and the second time.
    fn body(&self) -> [f32; 2] {
        let World { lowest, highest, scale, posture, .. } = &self.world;
        let measure = || measured(lowest.z, highest.z, *scale);
        if self.attention != 0 {
            return [measure(); 2];
        }
        let lies = matches!(posture.knocked, KnockedDown::WaitingForGame | KnockedDown::Waiting);
        let limp = self.limp.filter(|_| lies).map(|height| height * SCALE);
        let mut known = KnownHeight::default();
        known.set(self.height.unwrap_or(0.0));
        [(); 2].map(|()| known.get(measure, limp))
    }

    fn eyes(&self) -> f32 {
        let World { look, feet, scale, .. } = &self.world;
        self.eyes.unwrap_or_else(|| eye_level(look.map(|look| look.z), feet.z, self.usual, *scale))
    }
}

/// Asks about somebody in another pose than they are in.
fn compare_pose(game: &Game, made: &Made, heights: &Heights, pose: Pose, settings: &LookingHeight) {
    let key = [pose.stance as u8, u8::from(pose.aims), 0];
    // SAFETY: the signatures are those of the originals.
    unsafe {
        let sneaking = game.function::<unsafe extern "win64" fn(usize, bool) -> f32>(SNEAKING);
        let sneaks = [heights.in_pose(Pose::SNEAKING), heights.eyes_in_pose(Pose::SNEAKING)];
        assert_eq!([false, true].map(|eyes| sneaking(made.actor, eyes)), sneaks);
        let in_pose = [IN_POSE, EYES_IN_POSE, LOOK_IN_POSE].map(|address| {
            game.function::<unsafe extern "win64" fn(usize, &[u8; 3]) -> f32>(address)(made.actor, &key)
        });
        let ours =
            [heights.in_pose(pose), heights.eyes_in_pose(pose), heights.looked_at(pose, LOOKED_AT.get(), settings)];
        assert_eq!(in_pose, ours, "{pose:?}");

        // A list with room for six numbers of its own.
        let mut list = [0_u64; 6];
        list[0] = 0x8000_0000 | 6;
        game.function::<unsafe extern "win64" fn(usize, &mut [u64; 6])>(ALL)(made.actor, &mut list);
        let all = list[1..4].iter().flat_map(|pair| [*pair as u32, (pair >> 32) as u32].map(f32::from_bits));
        assert_eq!(all.collect::<Vec<_>>(), heights.in_all_stances());
        assert_eq!(list[4], 6);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_as_high() {
    let mut game = game();
    let made = original::prepare(&mut game);
    let node = original::zeros(0x200);
    let mut random = Random::new(21);
    with_all(&mut game, &REPLACED, &mut |game| {
        for round in 0..20_000 {
            let settings: LookingHeight = game.settings(round % 50);
            let person = Person::new(&mut random);
            let world = &person.world;
            LOOKED_AT.set(if chance(&mut random, 2) { 0.0 } else { amount(&mut random, 100.0) });
            person.set(game, &made, node);
            let [first, body] = person.body();
            for height in [first, body] {
                assert_eq!(made.ask(game, BODY, 0).to_bits(), height.to_bits(), "{world:?}");
            }

            let heights = Heights { body, eyes: person.eyes(), poses: person.poses };
            let pose = Pose::of(&world.posture);
            let head = person.head.map(|[place, above]| above + (place - world.feet.z));
            let ours = [
                heights.eyes,
                heights.now(pose, head),
                heights.eyes_in_pose(pose),
                heights.looked_at(pose, LOOKED_AT.get(), &settings),
                body,
            ];
            let steering = place::STATE;
            let theirs = [(EYES_STANDING, 0), (NOW, 0), (EYES_NOW, 0), (LOOK, steering), (FOR_STEERING, steering)]
                .map(|(address, part)| made.ask(game, address, part));
            assert_eq!(theirs.map(f32::to_bits), ours.map(f32::to_bits), "{heights:?} {pose:?} {world:?}");
            assert_eq!(made.is(game, CAN_SNEAK, 0), heights.can_sneak());
            let other = Pose { stance: Stance::from_number(random.below(6) as u8), aims: chance(&mut random, 2) };
            compare_pose(game, &made, &heights, other, &settings);
        }
    });
}
