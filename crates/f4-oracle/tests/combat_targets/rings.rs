//! The circles around targets.

use std::{collections::HashMap, f32::consts::FRAC_PI_4};

use f4_ai::combat::target::{Angle, Rings, RingsSettings, Stand, StandKey};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{Loading, Saving, prepare},
    names::{FORMS, NEWEST, Names, actor, bits, cases, handle, position, read, written},
    stage::{Actor, Object},
};

const PEOPLE: u32 = 7;
/// Everybody fights one of these.
const TARGETS: u32 = 2;

/// Where a place of the game has its angle.
const ANGLE: usize = 0x18;

/// `CombatTargetLocationAngle`.
pub type Numbers = [f32; 4];

pub fn numbers(angle: &Angle) -> Numbers {
    // Only saves have the start and the end.
    let stand = Stand { owner: None, target: None, angle: *angle, offset: Vec3::ZERO };
    let data = written(|writer| stand.save(&Names { gone: vec![] }, writer));
    let start = data.len() - 7 * 4;
    std::array::from_fn(|index| f32::from_le_bytes(data[start + index * 4..][..4].try_into().unwrap()))
}

/// `CombatTargetMap`, and the places that the game has made.
pub struct Original {
    map: Object,
    pub stands: HashMap<StandKey, usize>,
}

impl Original {
    pub fn new(game: &Game) -> Self {
        let map = Object::new(0x40);
        // SAFETY: its constructor, which also notes where the map is.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_4109_52d0)(map.address()) };
        Self { map, stands: HashMap::new() }
    }

    fn directions(&self, game: &Game, target: u32, who: u32, count: u32) -> Vec<Numbers> {
        type Find = unsafe extern "win64" fn(usize, u32, &u32, u32, usize) -> bool;
        let list = Object::new(0x20);
        // SAFETY: `FindTargetReservations`, and a list with so many entries.
        unsafe {
            let is_any = game.function::<Find>(0x1_4109_5360)(self.map.address(), target, &who, count, list.address());
            let found: Vec<_> = (0..list.get::<u32>(0x18) as usize)
                .map(|index| *game.global::<Numbers>(list.get::<usize>(8) + index * 16))
                .collect();
            assert_eq!(is_any, !found.is_empty());
            found
        }
    }

    fn can_take(&self, game: &Game, target: u32, who: u32, angle: &Numbers) -> bool {
        type CanTake = unsafe extern "win64" fn(usize, u32, &u32, &Numbers) -> bool;
        // SAFETY: `CanReserveTarget`.
        unsafe { game.function::<CanTake>(0x1_4109_54b0)(self.map.address(), target, &who, angle) }
    }

    pub fn take(&mut self, game: &Game, target: u32, who: u32, angle: &Numbers, offset: Vec3) -> usize {
        type Take = unsafe extern "win64" fn(usize, u32, &u32, &Numbers, &[f32; 3]) -> usize;
        // SAFETY: `ReserveTarget`.
        unsafe { game.function::<Take>(0x1_4109_5580)(self.map.address(), target, &who, angle, &offset.to_array()) }
    }

    fn release(&mut self, game: &Game, stand: StandKey) {
        let stand = self.stands.remove(&stand).unwrap();
        // SAFETY: `UnreserveTarget`, as the destructor of the place calls it.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4109_5750)(self.map.address(), stand) };
    }

    pub fn angle_of(&self, game: &Game, target: u32, who: u32) -> Option<Numbers> {
        type AngleOf = unsafe extern "win64" fn(usize, u32, &u32, &mut Numbers) -> bool;
        let mut angle = [0.0; 4];
        // SAFETY: `GetReservedAngle`.
        unsafe { game.function::<AngleOf>(0x1_4109_5a70)(self.map.address(), target, &who, &mut angle) }
            .then_some(angle)
    }

    fn gap_around(&self, game: &Game, target: u32, who: u32, angle: f32) -> Option<Numbers> {
        type GapAround = unsafe extern "win64" fn(usize, u32, &u32, f32, &mut Numbers) -> bool;
        let mut gap = [f32::NAN; 4];
        // SAFETY: `GetUnreservedAngle`. It always says yes, and leaves the angle as it is if there is none.
        assert!(unsafe {
            game.function::<GapAround>(0x1_4109_5b40)(self.map.address(), target, &who, angle, &mut gap)
        });
        (!gap[0].is_nan()).then_some(gap)
    }

    fn stand_of(&self, game: &Game, target: u32, who: u32) -> usize {
        // SAFETY: `GetReservedTargetLocation`.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, u32, &u32) -> usize>(0x1_4109_5ce0)(
                self.map.address(),
                target,
                &who,
            )
        }
    }
}

pub fn all_bits(angles: impl IntoIterator<Item = Numbers>) -> Vec<Vec<u32>> {
    angles.into_iter().map(bits).collect()
}

proptest! {
    #![proptest_config(cases(400))]

    /// People come and go around two targets.
    #[test]
    #[ignore = "needs the game's executable"]
    fn people_share_the_circle_around_a_target(seed: u32, steps in 1_usize..50) {
        let game = game();
        let mut random = Random::new(seed);
        let (mut ours, mut theirs) = (Rings::default(), Original::new(&game));
        for _ in 0..steps {
            let (who, target) = (1 + random.below(PEOPLE), 10 + random.below(TARGETS));
            let id = FORMS + target;
            let round = random.below(3) == 0;
            let middle = if round { random.below(8) as f32 * FRAC_PI_4 } else { random.angle() };
            let width = if round { FRAC_PI_4 } else { random.between(0.1, 2.0) };
            let angle = Angle::new(middle, width);

            let count = [24, 24, 1, 7][random.below(4) as usize];
            let directions = ours.directions(actor(target), actor(who), count);
            prop_assert_eq!(
                all_bits(directions.iter().map(numbers)), all_bits(theirs.directions(&game, id, who, count))
            );
            prop_assert_eq!(
                ours.can_take(actor(target), actor(who), &angle), theirs.can_take(&game, id, who, &numbers(&angle))
            );
            prop_assert_eq!(
                all_bits(ours.angle_of(actor(target), actor(who)).iter().map(numbers)),
                all_bits(theirs.angle_of(&game, id, who))
            );
            prop_assert_eq!(
                all_bits(ours.gap_around(actor(target), actor(who), middle).iter().map(numbers)),
                all_bits(theirs.gap_around(&game, id, who, middle))
            );
            let stand = ours.stand_of(actor(target), actor(who)).map_or(0, |stand| theirs.stands[&stand]);
            prop_assert_eq!(stand, theirs.stand_of(&game, id, who));

            if random.below(3) == 0 {
                let all: Vec<_> = theirs.stands.keys().copied().collect();
                // The order of the map is another one each time.
                let released = all.into_iter().min_by_key(|&stand| handle(stand) ^ random.below(16));
                if let Some(stand) = released {
                    ours.release(stand);
                    theirs.release(&game, stand);
                }
            } else {
                let offset = position(&mut random, 300.0);
                let stand = ours.take(actor(target), actor(who), angle, offset);
                let taken = theirs.take(&game, id, who, &numbers(&angle), offset);
                prop_assert_eq!(stand.is_some(), taken != 0);
                theirs.stands.extend(stand.map(|stand| (stand, taken)));
            }
        }
    }

    /// Places that somebody has beside a target in saves. The game puts what it reads into its map.
    #[test]
    #[ignore = "needs the game's executable"]
    fn stands_in_saves(seed: u32, count in 1_u32..8) {
        type Write = unsafe extern "win64" fn(usize, &mut Saving);
        type Read = unsafe extern "win64" fn(usize, &mut Loading<'_>);

        let mut game = game();
        prepare(&mut game);
        let _people: Vec<_> = (1..=PEOPLE).map(|handle| Actor::new(&game, handle)).collect();
        let target = Actor::new(&game, 10);
        let mut random = Random::new(seed);
        let names = Names { gone: vec![] };
        let (mut ours, theirs) = (Rings::default(), Original::new(&game));
        for who in 1..=count {
            let angle = Angle::new(random.angle(), random.between(0.1, 2.0));
            let stand = Stand {
                owner: Some(actor(who)), target: Some(actor(target.handle())), angle, offset: position(&mut random, 300.0),
            };
            let data = written(|writer| stand.save(&names, writer));
            let object = Object::new(0x38);
            let mut buffer = Loading::new(&data, NEWEST);
            let mut saving = Saving::new();
            // SAFETY: `LoadGame` and `SaveGame` of a place. Handles and numbers are all that it has.
            unsafe {
                super::places::with_people(&mut game, |game| {
                    game.function::<Read>(0x1_4109_23d0)(object.address(), &mut buffer);
                    game.function::<Write>(0x1_4109_22d0)(object.address(), &mut saving);
                });
            }
            prop_assert_eq!(buffer.position as usize, data.len());
            prop_assert_eq!(saving.written(), &*data);

            let stand = ours.restore(Stand::nowhere());
            read(saving.written(), |reader| ours.load_stand(stand, &names, reader));
            prop_assert_eq!(data, written(|writer| ours.stand(stand).unwrap().save(&names, writer)));
            std::mem::forget(object);
        }
        for who in 1..=count {
            prop_assert_eq!(
                all_bits(ours.angle_of(actor(target.handle()), actor(who)).iter().map(numbers)),
                all_bits(theirs.angle_of(&game, target.actor.get(0x14), who))
            );
        }
    }

    /// How much room somebody needs.
    #[test]
    #[ignore = "needs the game's executable"]
    fn room_beside_a_target(seed: u32, radius in 0.0_f32..200.0, width in 0.0_f32..400.0, distance in 1.0_f32..1000.0) {
        let mut game = game();
        let settings: RingsSettings = game.settings(seed % 4);
        let person = super::places::Person { radius, width, ..super::places::Person::new(&mut Random::new(seed)) };
        let somebody = super::places::Original::person(&game, 1, &person);
        let size = settings.size(radius, width);
        // SAFETY: `CalculateActorSize`, and `CalculateActorWidth` for a size and for somebody.
        let theirs = unsafe {
            super::places::with_people(&mut game, |game| [
                game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_4109_34d0)(somebody.address()),
                game.function::<unsafe extern "win64" fn(f32, f32) -> f32>(0x1_4109_3540)(size, distance),
                game.function::<unsafe extern "win64" fn(usize, f32) -> f32>(0x1_4109_d230)(somebody.address(), distance),
            ])
        };
        let needed = settings.width(size, distance);
        prop_assert_eq!(bits([size, needed, needed]), bits(theirs));
    }
    /// Who is on the side of a target where somebody has their place.
    #[test]
    #[ignore = "needs the game's executable"]
    fn places_look_in_one_direction(seed: u32, mult in 0.0_f32..2.0) {
        type CheckAngle = unsafe extern "win64" fn(usize, &[f32; 3], &[f32; 3], f32) -> bool;

        let game = game();
        let mut random = Random::new(seed);
        let angle = Angle::new(random.angle(), random.between(0.0, 3.0));
        let place = position(&mut random, 300.0);
        // Often right above, and often at the same place.
        let point = match random.below(6) {
            0 => place + Vec3::Z * 10.0,
            1 => place,
            _ => position(&mut random, 300.0),
        };
        let mut stand = Object::new(0x40);
        stand.set(ANGLE, numbers(&angle));
        // SAFETY: `CheckAngle` of a place, which only looks at its angle.
        let theirs = unsafe {
            game.function::<CheckAngle>(0x1_4109_2220)(stand.address(), &place.to_array(), &point.to_array(), mult)
        };
        prop_assert_eq!(angle.points_to(place, point, mult), theirs);
    }
}
