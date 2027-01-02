//! To cast spells.

use std::{collections::BTreeMap, ffi::c_void};

use f4_ai::packages::{
    inputs::{Inputs, Value},
    places::{Area, Fixed, Kind},
    rules::{flags::Flags, objects::ObjectKind},
    targets::found::Access,
    tree::{
        Outcome,
        use_object::{
            aiming::Aim,
            magic::{CastProblem, Caster, Casting, Grip, Hand, Order, Phase, Progress, Stand},
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, Link,
    package::{PackageTarget, TargetChoice},
};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;

use super::{
    activation::{OBJECTS, forget_all, make_up, next_frame, our_area},
    aiming::{prepare_actions, travel_number, visit_people},
    stage::{
        Choose, Did, LAST, ME, Ours, Stage, TestTarget, Theirs, class, form, frame_room, game_with_stage, given,
        inputs, key, link, number, number_of, object, read, room, same_bytes, show as show_stage, take_theirs, theirs,
        write,
    },
};

const INIT: usize = 0x1_4070_b940;
/// Where somebody begins.
const FIRST_AREA: usize = 0x1_4070_ba70;
const PROCESS: usize = 0x1_4070_baf0;
const NEW: usize = 0x1_4070_cdd0;
const NOTE_SPELL: usize = 0x1_4070_ceb0;
const STOP: usize = 0x1_4070_cf40;
const SAVE: usize = 0x1_4070_d0f0;
const LOAD: usize = 0x1_4070_d3e0;

/// Something that somebody did with magic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spell {
    Choose {
        kind: u32,
        both: bool,
    },
    /// Into a hand, or into both if there is none.
    Take(u32, Option<Hand>),
    Join(Hand, bool),
    SkipChecks(Hand),
    Cast(u32, u32, Hand),
    CastWithBoth(u32),
    Interrupt(Hand),
}

/// What is known of some magic.
#[derive(Clone, Copy, Debug)]
struct Magic {
    /// Its type, of which 0 is a spell and 13 a scroll.
    spell_type: u32,
    is_left: bool,
    /// In how many hands it can be.
    hands: u32,
    is_two_handed: bool,
    casting_type: u32,
    charge: f32,
    is_magic: bool,
}

/// The facts of this test.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    magic: BTreeMap<u32, Magic>,
    chosen: Option<u32>,
    problem: u32,
    in_hands: [u32; 2],
    progress: [u32; 2],
    casts: [bool; 2],
    can_cast: bool,
}

const SPELLS: [u32; 4] = [0x1101, 0x1102, 0x1103, 0x1104];
/// The kind of these.
pub fn kind_of(object: u32) -> Option<ObjectKind> {
    SPELLS.contains(&object).then_some(ObjectKind::Spell)
}
const SCROLL: u32 = 13;
const SLOTS: [u32; 2] = [0x1200, 0x1201];
const HANDS: [Hand; 2] = [Hand::Left, Hand::Right];
const RELEASE: [u32; 2] = [0x23, 0x27];

impl Stage {
    fn spell(&mut self, spell: Spell) {
        self.did.push(Did::Spell(spell));
    }
    fn magic_of(&self, magic: u32) -> Magic {
        self.magic.magic[&magic]
    }
}

impl Caster for Ours {
    fn is_magic(&self, object: Link<Any>) -> bool {
        self.stage.magic_of(object.id.0).is_magic
    }
    fn grip(&self, magic: Link<Any>) -> Option<Grip> {
        let Magic { spell_type, is_left, hands, .. } = self.stage.magic_of(magic.id.0);
        matches!(spell_type, 0 | SCROLL).then_some(Grip { is_left, fits_both: spell_type == 0 && hands > 1 })
    }
    fn is_held(&self, magic: Link<Any>) -> bool {
        self.stage.magic_of(magic.id.0).casting_type == 2
    }
    fn charge_seconds(&self, magic: Link<Any>) -> f32 {
        self.stage.magic_of(magic.id.0).charge
    }
    fn choose_spell(&mut self, kind: ObjectKind, both: bool) -> (Option<Link<Any>>, CastProblem) {
        self.stage.spell(Spell::Choose { kind: kind.number(), both });
        (self.stage.magic.chosen.and_then(link), CastProblem(self.stage.magic.problem))
    }
    fn in_hand(&self, hand: Hand) -> Option<Link<Any>> {
        link(self.stage.magic.in_hands[hand as usize])
    }
    fn take_into(&mut self, magic: Link<Any>, hand: Hand, both: bool) {
        let Magic { hands, is_two_handed, .. } = self.stage.magic_of(magic.id.0);
        // The game asks for each hand that it fits into.
        for place in 0..if both && !is_two_handed { hands } else { 1 } {
            let hand = match both {
                true if is_two_handed => None,
                true => Some(HANDS[place as usize % 2]),
                false => Some(hand),
            };
            self.stage.spell(Spell::Take(magic.id.0, hand));
        }
    }
    fn progress(&self, hand: Hand) -> Progress {
        match self.stage.magic.progress[hand as usize] {
            0 | 7..=9 => Progress::Idle,
            1 | 2 => Progress::Charging,
            3 => Progress::Ready,
            4 => Progress::Starting,
            5 => Progress::Releasing,
            6 => Progress::Hitting,
            other => panic!("{other}"),
        }
    }
    fn is_casting(&self, hand: Hand) -> bool {
        self.stage.magic.casts[hand as usize]
    }
    fn join_hands(&mut self, hand: Hand, joins: bool) {
        self.stage.spell(Spell::Join(hand, joins));
    }
    fn skip_checks(&mut self, hand: Hand) {
        self.stage.spell(Spell::SkipChecks(hand));
    }
    fn cast(&mut self, magic: Link<Any>, target: ReferenceKey, hand: Hand) -> bool {
        self.stage.spell(Spell::Cast(magic.id.0, number(target), hand));
        self.stage.magic.can_cast
    }
    fn cast_with_both(&mut self, target: ReferenceKey) -> bool {
        self.stage.spell(Spell::CastWithBoth(number(target)));
        self.stage.magic.can_cast
    }
    fn release(&mut self, hand: Hand) -> bool {
        self.stage.act_at(RELEASE[hand as usize], 0, 0, None)
    }
    fn interrupt(&mut self, hand: Hand) {
        self.stage.spell(Spell::Interrupt(hand));
    }
}

fn act(spell: Spell) {
    theirs(|stage| stage.spell(spell));
}

/// What casts with each hand, in the game.
fn hands() -> [usize; 2] {
    thread_local!(static HANDS: [usize; 2] = {
        let class = class(&[(0xa0, skip_checks as _), (0xb0, source as _), (0xc0, join_hands as _)]);
        [0_u32, 1].map(|hand| {
            let object = room(0x80);
            // SAFETY: there is so much room.
            unsafe {
                write(object, 0, class);
                write(object, 0x60, hand);
            }
            object
        })
    });
    HANDS.with(|&hands| hands)
}

fn hand_of(caster: usize) -> Hand {
    HANDS[hands().iter().position(|&hand| hand == caster).unwrap()]
}

unsafe extern "win64" fn source(caster: usize) -> u32 {
    hand_of(caster) as u32
}
unsafe extern "win64" fn skip_checks(caster: usize) {
    act(Spell::SkipChecks(hand_of(caster)));
}
unsafe extern "win64" fn join_hands(caster: usize, joins: bool) {
    act(Spell::Join(hand_of(caster), joins));
}

/// The hand for a source, which the actor is asked for.
pub unsafe extern "win64" fn caster(_: usize, source: u32) -> usize {
    hands()[source as usize]
}

/// Slots for the hands, by the original's order: the right one comes first if somebody asks for the first weapon.
unsafe extern "win64" fn slot(_: usize, place: u32) -> usize {
    form(SLOTS[place as usize])
}

fn hand_of_slot(slot: usize) -> Option<Hand> {
    (slot != 0).then(|| HANDS[SLOTS.iter().position(|&number| number == number_of(slot)).unwrap()])
}

unsafe extern "win64" fn caster_of_slot(_: usize, slot: usize) -> usize {
    hands()[hand_of_slot(slot).unwrap() as usize]
}

unsafe extern "win64" fn find_spell(_: usize, kind: u32, both: bool, problem: *mut u32) {
    act(Spell::Choose { kind, both });
    // SAFETY: the game passes room for it.
    unsafe { *problem = theirs(|stage| stage.magic.problem) };
}

unsafe extern "win64" fn found_spell(_: usize) -> usize {
    form(theirs(|stage| stage.magic.chosen).unwrap_or(0))
}

unsafe extern "win64" fn in_slot(_: usize, found: usize, slot: usize) -> usize {
    let hand = hand_of_slot(slot).unwrap();
    let magic = theirs(|stage| stage.magic.in_hands[hand as usize]);
    // SAFETY: the game passes room for an object and its data.
    unsafe { write(found, 0, [form(magic), 0]) };
    found
}

unsafe extern "win64" fn take_spell(_: usize, who: usize, spell: usize, slot: usize) -> bool {
    assert_eq!(number_of(who), ME);
    act(Spell::Take(number_of(spell), hand_of_slot(slot)));
    // Nothing depends on it.
    number_of(spell).is_multiple_of(2)
}

pub unsafe extern "win64" fn take_object(
    _: usize,
    who: usize,
    object: *const usize,
    other: u32,
    count: u32,
    slot: usize,
) -> bool {
    assert_eq!((number_of(who), other, count), (ME, 0, 1));
    // SAFETY: the game passes an object with its data.
    let object = number_of(unsafe { *object });
    if let Some(can_equip) = super::weapon::equip(object) {
        return can_equip;
    }
    act(Spell::Take(object, hand_of_slot(slot)));
    true
}

unsafe extern "win64" fn cast_with_both(_: usize, target: usize) -> bool {
    act(Spell::CastWithBoth(number_of(target)));
    theirs(|stage| stage.magic.can_cast)
}

unsafe extern "win64" fn cast(caster: usize, magic: usize, target: usize, other: bool) -> bool {
    assert!(!other);
    act(Spell::Cast(number_of(magic), number_of(target), hand_of(caster)));
    theirs(|stage| stage.magic.can_cast)
}

unsafe extern "win64" fn interrupt(caster: usize, other: bool) {
    assert!(!other);
    act(Spell::Interrupt(hand_of(caster)));
}

/// Shows everybody who is loaded to the function of the game that looks who is in the way.
unsafe extern "win64" fn for_everybody(_: usize, visitor: *const usize) {
    const LOOK: usize = 0x1_4070_d8a0;
    // SAFETY: the signature is that of the original, and the game passes a pointer to what it takes.
    visit_people(|who| unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> u32>(LOOK)(*visitor, who) != 0
    });
}

macro_rules! of_magic {
    ($($name:ident: $type:ty = $magic:ident => $value:expr;)*) => {$(
        unsafe extern "win64" fn $name(object: usize) -> $type {
            let $magic = theirs(|stage| stage.magic_of(number_of(object)));
            $value
        }
    )*};
}

of_magic! {
    is_magic: bool = magic => magic.is_magic;
    spell_type: u32 = magic => magic.spell_type;
    casting_type: u32 = magic => magic.casting_type;
    charge_seconds: f32 = magic => magic.charge;
    is_two_handed: bool = magic => magic.is_two_handed;
}

/// Where magic has the part that knows into which slots it fits.
const SLOT_PART: usize = 0xd0;

unsafe extern "win64" fn slots_of(part: usize) -> usize {
    let magic = number_of(part - SLOT_PART);
    let Magic { is_left, hands, .. } = theirs(|stage| stage.magic_of(magic));
    // A slot that stands for several has a list of them.
    let slot = if is_left { form(SLOTS[0]) } else { form(0x1210 + magic) };
    let list = frame_room(0x20);
    // SAFETY: there is so much room.
    unsafe {
        write(list, 0, [form(SLOTS[0]), form(SLOTS[1]), form(SLOTS[0])]);
        write(slot, 0x20, list);
        write(slot, 0x30, hands);
    }
    slot
}

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_40e1_1710, slot as _),
        (0x1_40e1_10f0, find_spell as _),
        (0x1_40e6_fb20, found_spell as _),
        (0x1_4070_eba0, caster_of_slot as _),
        (0x1_40e1_17f0, caster as _),
        (0x1_40e2_bf70, in_slot as _),
        (0x1_40e1_bf80, take_spell as _),
        (0x1_40e1_bcd0, take_object as _),
        (0x1_40e1_38d0, cast_with_both as _),
        (0x1_40c6_3050, cast as _),
        (0x1_40c6_3910, interrupt as _),
        (0x1_4070_e3d0, for_everybody as _),
    ]
}

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(facts: &Facts) {
    thread_local!(static CLASSES: [usize; 2] = [
        class(&[
            (0x180, is_magic as _),
            (0x338, spell_type as _),
            (0x348, casting_type as _),
            (0x3c0, charge_seconds as _),
            (0x3d8, is_two_handed as _),
        ]),
        class(&[(0x38, slots_of as _)]),
    ]);
    const SPELL: u8 = 0x19;
    let [class, slot_class] = CLASSES.with(|&classes| classes);
    // SAFETY: the objects have all this at these places.
    unsafe {
        for &magic in facts.magic.keys() {
            write(form(magic), 0, class);
            write(form(magic), SLOT_PART, slot_class);
            write(form(magic), super::stage::part::TYPE, SPELL);
        }
        for (hand, object) in hands().into_iter().enumerate() {
            write(object, 0x28, usize::from(facts.casts[hand]));
            write(object, 0x30, facts.progress[hand]);
        }
    }
}

fn make_up_magic(random: &mut Random) -> BTreeMap<u32, Magic> {
    let magic = |random: &mut Random| Magic {
        spell_type: random.one_of(&[0, 0, 0, SCROLL, 5]),
        is_left: random.one_in(3),
        hands: random.below(4),
        is_two_handed: random.one_in(3),
        casting_type: random.one_of(&[1, 2]),
        charge: random.between(0.0, 1.0),
        is_magic: !random.one_in(6),
    };
    SPELLS.into_iter().map(|number| (number, magic(random))).collect()
}

/// What one frame is like for somebody who aims.
pub fn next_hands(random: &mut Random, stage: &mut Stage) {
    stage.heading = random.angle();
    stage.taking.swims = random.one_in(6);
    stage.taking.rides = random.one_in(6);
    stage.taking.step = if random.one_in(2) { random.below(4) } else { 0 };
    let hands = &mut stage.hands;
    hands.can_aim = !random.one_in(6);
    hands.arrives = random.one_in(40);
    hands.loses_way = random.one_in(40);
    hands.weapon = random.one_of(&[3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 5, 0, 1, 2]);
}

fn next_magic(random: &mut Random, facts: &mut Facts, magic: Option<u32>) {
    let goes_well = !random.one_in(3);
    let some = |random: &mut Random| match (!goes_well && random.one_in(2), magic) {
        (false, Some(magic)) => magic,
        _ => random.one_of(&[0, SPELLS[0], SPELLS[1]]),
    };
    facts.chosen = random.maybe(|random| random.one_of(&SPELLS));
    facts.problem = if random.one_in(3) { random.below(9) } else { 0 };
    facts.in_hands = [some(random), some(random)];
    let steps: &[u32] = if goes_well { &[3, 3, 3, 4, 6] } else { &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9] };
    facts.progress = [(); 2].map(|()| random.one_of(steps));
    facts.casts = [random.one_in(4), random.one_in(4)];
    facts.can_cast = !random.one_in(3);
}

/// Compares what both remember.
fn compare(ours: &Casting<u32>, state: usize, about: &str) {
    // SAFETY: the state has its parts at these places.
    unsafe {
        assert_eq!(ours.stand as u32, read::<u32>(state, 0x10), "{about}");
        assert_eq!(ours.phase as u32, read::<u32>(state, 0x14), "{about}");
        assert_eq!(ours.problem.0, read::<u32>(state, 0x18), "{about}");
        let area: usize = read(state, 0x20);
        assert_eq!(ours.area, if area == 0 { None } else { our_area(area) }, "{about}");
        assert_eq!(ours.travel, travel_number(read(state, 0x30)), "{about}");
        assert_eq!(ours.magic.map_or(0, |magic| magic.id.0), number_of(read(state, 0x38)), "{about}");
        assert_eq!(ours.kind.map_or(0, ObjectKind::number), read::<u32>(state, 0x40), "{about}");
        assert_eq!(ours.caster.map_or(0, number), read::<u32>(state, 0x44), "{about}");
        assert_eq!(ours.target.map_or(0, number), read::<u32>(state, 0x48), "{about}");
        assert_eq!(ours.hand as u32, read::<u32>(state, 0x4c), "{about}");
        assert_eq!(ours.casts_left, read::<i16>(state, 0x50), "{about}");
        assert_eq!(ours.seconds_left.to_bits(), read::<u32>(state, 0x54), "{about}");
    }
}

/// An area near the middle, where the person is most of the time.
pub fn make_up_area(random: &mut Random, stage: &Stage) -> Area {
    let space = stage.activation.space(random.one_of(&[ME, ME, ME, 3]));
    Area::Fixed(Fixed {
        position: stage.things.get(&ME).map_or(glam::Vec3::ZERO, |me| me.position) + random.position(60.0),
        space,
        radius: 90.0,
        heading: None,
        prefers_soft_path: false,
    })
}

/// The targets of the package.
pub fn make_up_targets(random: &mut Random, stage: &mut Stage) {
    stage.is_list = random.one_in(2);
    let count = if stage.is_list { random.below(4) } else { 1 };
    stage.targets = (0..count)
        .map(|_| TestTarget {
            number: if random.one_in(12) { ME } else { random.index_between(2, LAST + 1) },
            object: 0,
            count: 1,
            access: Access::Free,
        })
        .collect();
}

/// What is cast, and how.
fn make_up_order(random: &mut Random) -> (PackageTarget, Inputs) {
    let who = match random.below(8) {
        0..4 => TargetChoice::Object(random.maybe(|random| link(random.one_of(&SPELLS))).flatten()),
        4..7 => TargetChoice::Kind(random.one_of(&[21, 22, 23, 24, 24, 11, 0])),
        _ => TargetChoice::Myself,
    };
    let magic = PackageTarget { who, value: 0 };
    let float = |random: &mut Random| Some(Value::Float(random.between(0.0, 2.0)));
    let int = |random: &mut Random| Some(Value::Int(random.integer_between(-1, 5)));
    let switch = |random: &mut Random| Some(Value::Bool(random.one_in(2)));
    let values = inputs([
        (3, switch(random)),
        (4, float(random)),
        (5, float(random)),
        (6, float(random)),
        (7, float(random)),
        (8, int(random)),
        (9, int(random)),
        (10, random.maybe(switch).flatten()),
    ]);
    (magic, values)
}

/// Tells both sides that somebody has cast a spell.
fn note_spell(game: &Game, casting: &mut Casting<u32>, state: usize, stage: &Stage, (caster, spell): (u32, u32)) {
    type Event = unsafe extern "win64" fn(usize, usize, usize) -> u32;
    show_stage(game, stage);
    let event = room(0x10);
    // SAFETY: the signature is that of the original. The listener is a part of the state, and the event has
    // who it is and the number of the spell.
    unsafe {
        write(event, 0, object(caster));
        write(event, 8, spell);
        game.function::<Event>(NOTE_SPELL)(state + 8, event, 0);
    }
    if let Some(spell) = link(spell) {
        casting.note_spell(key(caster), spell);
    }
}

#[test]
#[ignore = "needs private/kit"]
fn spells_are_cast_alike() {
    let seeds: u32 = if std::env::var_os("F4_ALL_USES").is_some() { 400_000 } else { 12_000 };
    let game = game_with_stage();
    prepare_actions(&game);
    let mut phases = BTreeMap::<u32, u32>::new();
    let [mut finished, mut failed, mut both, mut blocked] = [0; 4];
    for seed in 1..seeds {
        forget_all();
        let aim: Aim = game.settings(seed % 500 + 1);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let kind = random.one_of(&[Kind::Actor, Kind::Actor, Kind::Actor, Kind::Object]);
        make_up(random, &mut ours.stage, OBJECTS[1].0, kind);
        make_up_targets(random, &mut ours.stage);
        ours.stage.hands.forgets_gone = true;
        ours.stage.hands.area = random.maybe(|random| make_up_area(random, &ours.stage));
        ours.stage.magic.magic = make_up_magic(random);

        let state = room(0x80);
        // SAFETY: the signature is that of the original, and there is so much room.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(NEW)(state) };
        let mut casting = Casting::default();
        compare(&casting, state, "new");
        let their_side = Theirs::new(state, &[0, 2]);
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(their_side.procedure, 0, class(&[(0x48, INIT as *const c_void)])) };
        let (magic, mut values) = make_up_order(random);
        their_side.set_inputs(&values);
        their_side.set_found_input(1, &magic);
        values.set(1, Value::Target(magic));
        let order = Order::from(given(&values));
        for frame in 0..40 {
            if random.one_in(15) {
                make_up(random, &mut ours.stage, OBJECTS[1].0, kind);
            }
            if random.one_in(30) {
                ours.stage.hands.area = random.maybe(|random| make_up_area(random, &ours.stage));
            }
            next_frame(random, &mut ours.stage, None);
            next_hands(random, &mut ours.stage);
            ours.stage.level = if random.one_in(25) { random.below(5) as u8 } else { 0 };
            if !random.one_in(12) {
                ours.stage.activation.sit_up(ME);
            }
            let in_mind = casting.magic.map(|magic| magic.id.0);
            next_magic(random, &mut ours.stage.magic, in_mind);
            ours.stage.hands.possible = RELEASE.into_iter().filter(|_| !random.one_in(3)).collect();
            let kinds = [ObjectKind::Spell, ObjectKind::SelfSpell, ObjectKind::Weapon];
            let carried = SPELLS.into_iter().filter(|_| random.one_in(3)).collect::<Vec<_>>();
            ours.stage.hands.carried = carried.into_iter().map(|object| (object, random.one_of(&kinds))).collect();
            ours.manner.flags.set(Flags::HAS_SPEED, false);
            let seconds = random.between(0.0, 0.6);
            let about = format!("seed {seed}, frame {frame}, {order:?}, {casting:?} {:?}", ours.stage);
            if frame == 0 && random.one_in(4) {
                let theirs = their_side.first_area(&game, FIRST_AREA, &ours.stage);
                let first = casting.first_area(&order, &mut ours);
                assert_eq!(first, (theirs != 0).then(|| our_area(theirs)).flatten(), "{about}");
                assert_eq!(std::mem::take(&mut ours.stage.did), take_theirs(), "{about}");
            }
            let their_outcome = their_side.go_on(&game, PROCESS, &ours.stage, seconds);
            let outcome = casting.go_on(&order, &aim, seconds, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            assert_eq!(did, take_theirs(), "{about}");
            assert_eq!(outcome, their_outcome, "{about}");
            compare(&casting, state, &about);

            *phases.entry(casting.phase as u32).or_default() += 1;
            finished += u32::from(outcome == Outcome::Succeeded);
            failed += u32::from(outcome == Outcome::Failed);
            both += did.iter().filter(|did| matches!(did, Did::Spell(Spell::CastWithBoth(_)))).count() as u32;
            blocked += u32::from(casting.stand == Stand::Turning && ours.stage.hands.can_aim);
            // Most spells that end have nothing to do with the package.
            if random.one_in(if casting.phase == Phase::Releasing { 2 } else { 8 }) {
                let caster = if random.one_in(6) { 3 } else { ME };
                let spell = if random.one_in(6) { SPELLS[3] } else { in_mind.unwrap_or(SPELLS[0]) };
                note_spell(&game, &mut casting, state, &ours.stage, (caster, spell));
                compare(&casting, state, &about);
            }
            if outcome != Outcome::Continues {
                break;
            }
        }
        if random.one_in(4) {
            show_stage(&game, &ours.stage);
            // SAFETY: the signature is that of the original, which takes what packages share.
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(STOP)(state, their_side.shared) };
            casting.stop(&mut ours);
            assert_eq!(std::mem::take(&mut ours.stage.did), take_theirs(), "seed {seed}");
        }
    }
    let seen = format!("{finished} {failed} {both} {blocked} {phases:?}");
    assert!(finished > seeds / 50 && failed > seeds / 20 && both > seeds / 20 && blocked > 100, "{seen}");
    assert!(phases.len() == 6 && phases.values().all(|&count| count > 100), "{seen}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_casting() {
    let mut game = game_with_stage();
    let random = &mut Random::new(5);
    for _ in 0..200 {
        let casting = Casting {
            area: random.maybe(|random| make_up_area(random, &Stage::default())),
            travel: random.maybe(|random| random.below(99)),
            magic: random.maybe(|random| link(random.one_of(&SPELLS))).flatten(),
            kind: random.maybe(|random| ObjectKind::from_number(1 + random.below(29))).flatten(),
            problem: CastProblem(random.below(9)),
            caster: random.maybe(|_| key(ME)),
            target: random.maybe(|random| key(random.index_between(2, LAST + 1))),
            casts_left: random.integer_between(-1, 9) as i16,
            seconds_left: random.between(0.0, 3.0),
            stand: random.one_of(&[Stand::OnTheWay, Stand::Turning, Stand::Good]),
            phase: random.one_of(&[
                Phase::Equipping,
                Phase::Ready,
                Phase::Casting,
                Phase::Pausing,
                Phase::Done,
                Phase::Releasing,
            ]),
            hand: random.one_of(&HANDS),
        };
        same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| casting.save(world, writer),
            |reader, world| Casting::load(world, reader),
            |loaded| assert_eq!(*loaded, casting),
        );
    }
}
