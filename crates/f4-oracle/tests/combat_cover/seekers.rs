//! Fighters who look for cover, in both programs.

use f4_ai::combat::{
    cover::{Build, CoverSettings, Edge, Heights, Quarry, Seeker, Stretch, Wishes},
    formulas::Range,
    state::{Report, TargetSight, Trace, Traces},
};
use f4_core::random::Random;
use f4_navigation::Location;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use crate::{
    actor::{self, Answers, Knows},
    edges::is_broken,
    fighting::NOW,
    ground::Ground,
    room,
    world::Maps,
};

/// Objects count those that use them at 8. With so many, the game never frees one.
pub const MANY_USERS: u32 = 1 << 20;

/// `CombatCoverEdge`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameEdge {
    pub info: usize,
    pub triangle: u16,
    _a: [u16; 3],
    pub edge: i32,
    _b: u32,
    pub ends: [[f32; 3]; 2],
    pub back: [f32; 3],
    pub along: [f32; 3],
    pub length: f32,
    pub key: u32,
    pub pieces: [u16; 2],
    _c: u32,
}

/// `CombatCoverEdgeSegment`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameStretch {
    pub kind: u32,
    pub heights: [u8; 2],
    pub flags: u16,
    pub ends: [f32; 2],
    pub sight: [f32; 2],
}

/// `CombatCoverSearchData`, up to its aim controller.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameSeeker {
    actor: u32,
    wishes: u32,
    liked: [f32; 2],
    possible: [f32; 2],
    radius: f32,
    reaches: [f32; 2],
    speed: f32,
    heights: [u8; 8],
    place: [f32; 3],
    threat: [f32; 3],
    aims_at: [f32; 3],
    _a: u32,
    other_threats: usize,
    capacity: u64,
    count: u64,
    aim: usize,
}

const _: () = {
    assert!(size_of::<GameEdge>() == 0x58);
    assert!(size_of::<GameStretch>() == 0x18);
    assert!(size_of::<GameSeeker>() == 0x78);
};

fn bits(vector: impl Into<[f32; 3]>) -> [u32; 3] {
    vector.into().map(f32::to_bits)
}

/// Holds two edges against each other.
pub fn is_same_edge(ours: &Edge, theirs: &GameEdge) -> bool {
    let (triangle, edge) = ours.triangle.map_or((u16::MAX, -1), |(triangle, edge)| (triangle, edge as i32));
    (triangle, edge) == (theirs.triangle, theirs.edge) && is_same_but_for_triangle(ours, theirs)
}

/// The same, where one edge can belong to several triangles. The game takes the first one in a table without an order.
pub fn is_same_but_for_triangle(ours: &Edge, theirs: &GameEdge) -> bool {
    Maps::id(theirs.info) == ours.mesh.id.0
        && ours.ends.map(bits) == theirs.ends.map(bits)
        && bits(ours.back) == bits(theirs.back)
        && bits(ours.along) == bits(theirs.along)
        && ours.length.to_bits() == theirs.length.to_bits()
        && ours.key() == theirs.key
        && ours.pieces == theirs.pieces
}

/// Holds two stretches against each other.
pub fn is_same_stretch(ours: &Stretch, theirs: &GameStretch) -> bool {
    ours.kind as u32 == theirs.kind
        && ours.heights == theirs.heights
        && ours.flags.bits() == theirs.flags
        && ours.ends.map(f32::to_bits) == theirs.ends.map(f32::to_bits)
        && ours.sight.map(|sight| sight.unwrap_or(f32::MAX).to_bits()) == theirs.sight.map(f32::to_bits)
}

/// An edge of ours for the game.
pub fn game_edge(ground: &Ground, edge: &Edge) -> GameEdge {
    let (triangle, number) = edge.triangle.map_or((u16::MAX, -1), |(triangle, edge)| (triangle, edge as i32));
    GameEdge {
        info: ground.maps.infos[&edge.mesh.id.0],
        triangle,
        _a: [0; 3],
        edge: number,
        _b: 0,
        ends: edge.ends.map(Into::into),
        back: edge.back.into(),
        along: edge.along.into(),
        length: edge.length,
        key: edge.key(),
        pieces: edge.pieces,
        _c: 0,
    }
}

/// A stretch of ours for the game.
pub fn game_stretch(stretch: &Stretch) -> GameStretch {
    GameStretch {
        kind: stretch.kind as u32,
        heights: stretch.heights,
        flags: stretch.flags.bits(),
        ends: stretch.ends,
        sight: stretch.sight.map(|sight| sight.unwrap_or(f32::MAX)),
    }
}

/// A place on any triangle that has cover.
pub fn place_with_cover(ground: &Ground, random: &mut Random) -> Option<Location> {
    const HAS_COVER: u32 = 7 << 16;
    (0..60).find_map(|_| {
        let place = ground.any_place(random);
        let mesh = ground.meshes.get(place.at.mesh())?;
        let triangle = place.at.triangle();
        let has_cover = mesh.triangles[usize::from(triangle)].flags & HAS_COVER != 0;
        (has_cover && !is_broken(mesh, triangle)).then_some(place)
    })
}

/// An enemy on the other side of cover at a place, mostly.
pub fn threat_to(ground: &Ground, place: Location, random: &mut Random) -> Vec3 {
    let mesh = ground.meshes.get(place.at.mesh()).unwrap();
    let here = mesh.triangles[usize::from(place.at.triangle())];
    let corner = |corner: usize| Vec3::from(mesh.vertices[usize::from(here.vertices[corner % 3])]);
    let edge = (0..3).find(|edge| here.flags & 1 << (16 + edge) != 0).unwrap_or(0);
    let (left, right) = (corner(edge + 1), corner(edge));
    let forward = (left - right).cross(Vec3::Z).normalize_or_zero();
    let forward = if random.below(8) == 0 { -forward } else { forward };
    let away = [150.0, 400.0, 900.0, 2500.0][random.below(4) as usize] * (0.5 + random.unit());
    let aside = (right - left).normalize_or_zero() * random.signed_unit() * away;
    (left + right) * 0.5 - forward * away + aside + Vec3::Z * random.signed_unit() * 150.0
}

/// Anybody who hides from an enemy.
pub fn any_seeker(place: Vec3, threat: Vec3, settings: &CoverSettings, random: &mut Random) -> Seeker {
    /// What the original's behaviors ask for, and some more.
    const WISHES: [u32; 9] = [0x201, 0x201, 0x201, 0x205, 0x102, 6, 1, 7, 0x801];
    let mut wishes = Wishes::from_bits_retain(WISHES[random.below(9) as usize]);
    wishes.set(Wishes::KEEP_SIDE, random.below(8) == 0);
    let build = any_build(random);
    let away = place.distance(threat);
    let range = |random: &mut Random| {
        let min = if random.below(2) == 0 { 0.0 } else { away * random.unit() };
        Range { min, max: if random.below(4) == 0 { f32::MAX } else { away * (0.9 + random.unit()) + 100.0 } }
    };
    let others = if random.below(3) == 0 { random.below(3) } else { 0 };
    let offset = |random: &mut Random| {
        Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.1) * 1500.0
    };
    let sight = TargetSight { report: Report { is_known: true, ..Report::NOTHING }, ..TargetSight::UNKNOWN };
    let others: Vec<_> = (0..others).map(|_| threat + offset(random)).collect();
    let enemy = Quarry {
        place: threat,
        sight: &sight,
        traces: None,
        seen_by_group: None,
        aim_offset: Vec3::Z * 60.0,
        others: &others,
        now: Clock::default(),
    };
    let seeker =
        Seeker::new(ActorKey::default(), place, wishes, [range(random), range(random)], &build, &enemy, settings);
    // Aims far to the side make more places possible.
    Seeker { aims_at: threat + Vec3::Z * 60.0, ..seeker }
}

/// How anybody could be built.
pub fn any_build(random: &mut Random) -> Build {
    let size = [0.5, 1.0, 1.0, 1.3][random.below(4) as usize] * (0.9 + random.unit() * 0.2);
    let tall = [128.0, 80.0, 50.0, 64.0, 70.0, 120.0].map(|height| height * size);
    let has_weapon = random.below(8) != 0;
    let mut reach = |usual: f32| if has_weapon && random.below(12) != 0 { usual } else { 0.0 };
    let weapon = [0.0, reach(44.0 * size), 0.0, reach(90.0 * size), reach(25.0 * size), reach(40.0 * size)];
    let head = [None, Some(70.0 * size), None, Some(-3.0), Some(8.0 * size), None];
    let weapon = [0, 1, 2, 3, 4, 5].map(|stance| weapon[stance] * (0.5 + random.unit()));
    Build {
        tall: if random.below(6) == 0 { [tall[0]; 6] } else { tall },
        hovers: if random.below(8) == 0 { random.signed_unit() * 50.0 } else { 0.0 },
        width: [30.0, 48.0, 64.0, 64.0, 120.0][random.below(5) as usize] * (0.9 + random.unit() * 0.2),
        length: random.between(10.0, 40.0),
        speed: random.between(100.0, 500.0),
        can_lean: random.below(3) != 0,
        weapon,
        head,
    }
}

/// The same fighter in the game. Their lists are never freed.
pub fn game_seeker(seeker: &Seeker) -> GameSeeker {
    let Heights { least, very_low, low, low_narrow, mid, high, standing, crouched } = seeker.heights;
    let others: Vec<[f32; 3]> = seeker.other_threats.iter().map(|&threat| threat.into()).collect();
    let count = others.len() as u64;
    GameSeeker {
        actor: 0,
        wishes: seeker.wishes.bits(),
        liked: [seeker.liked.min, seeker.liked.max],
        possible: [seeker.possible.min, seeker.possible.max],
        radius: seeker.radius,
        reaches: [seeker.high_reach, seeker.low_reach].map(|reach| reach.unwrap_or(f32::MAX)),
        speed: seeker.speed,
        heights: [least, very_low, low, low_narrow, mid, high, standing, crouched],
        place: seeker.place.into(),
        threat: seeker.threat.into(),
        aims_at: seeker.aims_at.into(),
        _a: 0,
        other_threats: others.leak().as_ptr().expose_provenance(),
        capacity: count,
        count,
        aim: 0,
    }
}

/// `CombatCoverSearch`.
pub struct GameSearch {
    pub address: usize,
}

impl GameSearch {
    /// Where it has the way up to now, the place from which the fighter comes to an edge, and how far that is along it.
    const WALKED: usize = 0x164;

    /// Lets the game make one. It is never freed.
    pub fn new(game: &Game, seeker: &Seeker) -> Self {
        const CREATE: usize = 0x1_4100_aa20;
        let memory = Box::leak(room(0x180)).as_mut_ptr();
        let data = game_seeker(seeker);
        // SAFETY: the signature is that of the constructor, which copies the fighter.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut u128, *const GameSeeker) -> usize>(CREATE)(memory, &data);
            memory.cast::<u8>().add(8).cast::<u32>().write(MANY_USERS);
        }
        Self { address: memory.expose_provenance() }
    }

    fn list<T: Copy>(&self, offset: usize) -> Vec<T> {
        // SAFETY: the game has such a list there, and has made the search.
        unsafe { GameForm { address: self.address }.array(offset) }
    }

    /// The places that it has come to.
    pub fn candidates(&self) -> Vec<GameCandidate> {
        let (edges, stretches) = (self.list::<GameEdge>(0x88), self.list::<GameStretch>(0xa0));
        self.list::<([u16; 2], f32)>(0xb8)
            .into_iter()
            .map(|([edge, stretch], offset)| GameCandidate {
                edge: edges[usize::from(edge)],
                stretch: stretches[usize::from(stretch)],
                offset,
            })
            .collect()
    }

    /// How good a place is.
    pub fn rank(&self, game: &Game, number: usize) -> u32 {
        const RANK: usize = 0x1_4100_b060;
        // SAFETY: the signature is that of the original, and there are more places than `number`.
        unsafe {
            let places: usize = GameForm { address: self.address }.get(0xb8);
            game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(RANK)(self.address, places + number * 8)
        }
    }

    pub fn set_walked(&self, walked: f32) {
        // SAFETY: the search is ours.
        unsafe {
            std::ptr::with_exposed_provenance_mut::<u8>(self.address).add(Self::WALKED).cast::<f32>().write(walked);
        }
    }
}

/// A place in the game.
#[derive(Clone, Copy, Debug)]
pub struct GameCandidate {
    pub edge: GameEdge,
    pub stretch: GameStretch,
    pub offset: f32,
}

fn any_place(around: Vec3, far: f32, random: &mut Random) -> Vec3 {
    around + Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit()) * far
}

/// Lets both programs make somebody who looks for cover out of an actor and what they know.
#[test]
#[ignore = "needs the game's executable"]
fn people_need_the_same_cover() {
    let mut game = game();
    actor::prepare(&mut game);
    let settings: CoverSettings = game.settings(0);
    // SAFETY: the game has the time there.
    unsafe { *game.global::<f32>(0x1_45ac_7a08) = NOW };
    let mut random = Random::new(42);
    let mut counts = [0; 3];
    for _ in 0..3000 {
        let build = any_build(&mut random);
        let (place, enemy) = (any_place(Vec3::ZERO, 2000.0, &mut random), any_place(Vec3::ZERO, 2000.0, &mut random));
        let mut is = || random.below(3) != 0;
        let report = Report {
            is_detected: is(),
            is_lost: is(),
            is_known: is(),
            is_suspected: is(),
            is_investigated: false,
            is_confirmed: false,
            ..Report::NOTHING
        };
        let mut now = Clock::default();
        now.advance(NOW);
        let sight = TargetSight {
            report,
            visible_place: if random.below(6) == 0 { Vec3::ZERO } else { any_place(enemy, 150.0, &mut random) },
            seen_at: TimeStamp::from_now([-1.0, -7.5, -20.0][random.below(3) as usize], now),
            ..TargetSight::UNKNOWN
        };
        let known = Trace { place: any_place(enemy, 500.0, &mut random), at: TimeStamp::now(now) };
        let traces = (random.below(3) != 0).then_some(Traces { known, attacked: Trace::default() });
        let seen_by_group = (random.below(2) == 0).then(|| any_place(enemy, 150.0, &mut random));
        let aim_offset = Vec3::new(1.0, 2.0, 70.0);
        let knows = Knows { suspected: sight.suspected_place(enemy, traces.as_ref()), seen_by_group, aim_offset };
        actor::set_answers(Answers {
            half_width: build.width * 0.5,
            length: build.length,
            build,
            knows,
            ..actor::answers()
        });
        let ranges = [(); 2].map(|()| Range { min: random.between(0.0, 500.0), max: random.between(500.0, 3000.0) });
        let wishes = [0x201, 0x205, 0x102, 6, 1, 0x40002][random.below(6) as usize];
        let quarry = Quarry {
            place: enemy,
            sight: &sight,
            traces: traces.as_ref(),
            seen_by_group,
            aim_offset,
            others: &[],
            now,
        };
        let wanted = Wishes::from_bits_retain(wishes);
        let ours = Seeker::new(ActorKey::default(), place, wanted, ranges, &build, &quarry, &settings);
        let in_game = ranges.map(|range| [range.min, range.max]);
        let theirs = actor::search_data(&mut game, wishes, in_game, (&sight, now), [place, enemy]);
        let words = |seeker: GameSeeker| {
            // SAFETY: it is made of plain numbers, and has no gaps up to the list of others.
            unsafe { std::mem::transmute::<GameSeeker, [u32; 30]>(seeker) }
                .map(|word| if word == 1 << 31 { 0 } else { word })
        };
        assert_eq!(words(game_seeker(&ours))[..21], words(theirs)[..21], "{ours:#?} {theirs:#?} {build:?} {quarry:?}");
        counts[0] += usize::from(ours.aims_at == sight.visible_place);
        counts[1] += usize::from(Some(ours.aims_at) == seen_by_group);
        counts[2] += usize::from(ours.wishes.contains(Wishes::ENEMY_IS_LOST));
    }
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
}
