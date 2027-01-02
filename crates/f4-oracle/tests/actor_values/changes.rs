//! The same random changes to the values of an actor of the game and of ours.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    ffi::c_void,
    sync::{Mutex, atomic::AtomicU32},
};

use f4_ai::values::{
    ActorValues, Consequence, Delays, Fall, Known, Layer, Rules, State, StoredValues, Traits, Tuning, Values,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
};
use f4_oracle::{
    game::{Game, game},
    numbers::{number, same},
    records::GameForm,
};
use f4_save::{ChangedObject, Extra, FormNumbers, Reader, ReferenceChanges, Writer};
use f4_world::{ActorKey, Reference, References};
use proptest::{
    prelude::*,
    sample::select,
    test_runner::{TestCaseError, TestRunner},
};

use crate::{
    actor::{self, Made, World, world},
    buffer::{self, Saving},
};

/// Something that happens to values.
#[derive(Clone, Copy, Debug)]
enum Act {
    Change(Layer, Link<ActorValue>, f32, bool),
    Restore(Link<ActorValue>, f32),
    SetBase(Link<ActorValue>, f32),
    ChangeBase(Link<ActorValue>, f32),
    Delay(Link<ActorValue>, f32),
    RecoverHealth(f32),
    RecoverConditions(f32),
    Recover(f32),
    ForgetDerived,
    ForgetSkills,
    ForgetAll,
}

/// A value that the game knows: mostly one that something follows from.
fn value() -> impl Strategy<Value = Link<ActorValue>> {
    let all: Vec<_> = Forms::default().actor_values.iter().map(|value| Link::new(value.id)).collect();
    let special = all.iter().copied().filter(|&value| Known::of(value).is_some()).collect::<Vec<_>>();
    let pools = [Known::Health, Known::ActionPoints, Known::Rads, Known::Fatigue, Known::Endurance, Known::Strength];
    let limbs = all.iter().copied().filter(|value| {
        let forms = Forms::default();
        forms.get(*value).is_some_and(|value| value.data.kind == ActorValueKind::Condition)
    });
    let limbs = limbs.collect::<Vec<_>>();
    prop_oneof![
        4 => select(pools.map(Known::link).to_vec()),
        2 => select(limbs),
        5 => select(special),
        2 => Just(Known::CarryWeight.link()),
        1 => Just(Known::PerceptionCondition.link()),
        1 => select(all),
    ]
}

fn act() -> impl Strategy<Value = Act> {
    // Whole numbers meet limits exactly, and the tiny ones are about as small as what the game ignores.
    let whole = || (-20i8..20, select(vec![1.0, 10.0])).prop_map(|(number, step)| f32::from(number) * step);
    let tiny = || select(vec![0.0001f32, 0.00005, -0.00005, 1.0, -1.0]);
    let amount = || prop_oneof![4 => -200.0f32..200.0, 4 => whole(), 1 => tiny(), 2 => number(), 1 => Just(0.0f32)];
    let layer = select(vec![Layer::Permanent, Layer::Temporary, Layer::Damage, Layer::Damage]);
    let seconds = 0.0f32..10.0;
    prop_oneof![
        8 => (layer, value(), amount(), any::<bool>()).prop_map(|(layer, value, by, known)| {
            Act::Change(layer, value, by, known)
        }),
        2 => (value(), amount()).prop_map(|(value, by)| Act::Restore(value, by)),
        2 => (value(), amount()).prop_map(|(value, base)| Act::SetBase(value, base)),
        2 => (value(), amount()).prop_map(|(value, by)| Act::ChangeBase(value, by)),
        1 => (value(), prop_oneof![Just(0.0f32), 0.0f32..20.0]).prop_map(|(value, by)| Act::Delay(value, by)),
        1 => seconds.clone().prop_map(Act::RecoverHealth),
        1 => seconds.clone().prop_map(Act::RecoverConditions),
        2 => seconds.prop_map(Act::Recover),
        1 => Just(Act::ForgetDerived),
        1 => Just(Act::ForgetSkills),
        1 => Just(Act::ForgetAll),
    ]
}

fn state() -> impl Strategy<Value = State> {
    let fall = select(vec![Fall::Stands, Fall::Stands, Fall::Essential, Fall::BleedingOut]);
    let bleedout = (prop_oneof![Just(0.0f32), 0.0f32..50.0], any::<Option<i16>>(), 0.0f32..1.0);
    // Mostly about as much as somebody can carry, or exactly that: 25 pounds for each point of strength, and 150.
    let exactly = (0u8..8).prop_map(|strength| f32::from(strength) * 25.0 + 150.0);
    let carried = prop_oneof![1 => 0.0f32..1000.0, 3 => 0.0f32..300.0, 2 => exactly];
    let rarely = proptest::array::uniform13(proptest::bool::weighted(0.3));
    (rarely, 0u16..100, fall, bleedout, 0.0f32..0.9, carried, 0u8..4).prop_map(
        |(is, level, fall, (bleedout_rate, bleedout_health, bleedout_part), injured_part, carried, aggression)| State {
            is_player: is[0],
            level,
            is_essential: is[1],
            is_companion: is[2],
            fall,
            needs_help: is[3],
            is_down_for_now: is[4],
            is_immobile: is[5],
            is_in_combat: is[6],
            fights_player: is[7],
            recovers_in_combat: is[8],
            has_no_essential_bonus: is[9],
            is_straining: is[10] && !is[0],
            bleedout_rate,
            bleedout_health,
            bleedout_part,
            injured_part,
            carried,
            aggression,
            is_immortal: is[11] && is[0],
            is_invulnerable: is[12] && is[0],
        },
    )
}

fn surroundings() -> impl Strategy<Value = World> {
    let perks = prop_oneof![Just((1.0f32, 0.0f32)), (-1.0f32..2.0, -5.0f32..5.0)];
    let recorded = prop_oneof![1 => Just(0.0f32), 1 => (1u8..6).prop_map(f32::from), 1 => 0.0f32..50.0];
    (state(), recorded, 0.0f32..3.0, 0.0f32..300.0, perks, proptest::option::weighted(0.2, value())).prop_map(
        |(state, recorded, of_race, armor_rating, (factor, bonus), gone)| World {
            state,
            recorded,
            of_race,
            armor_rating,
            factor,
            bonus,
            gone,
            body: None,
            told: Vec::new(),
        },
    )
}

/// The game's form for each value.
pub struct Infos(Vec<(Link<ActorValue>, usize)>);

impl Infos {
    pub fn new(game: &Game) -> Self {
        let values = game.actor_values();
        Self(values.iter().map(|GameForm { address }| (actor::value_of(*address as *const u8), *address)).collect())
    }

    pub fn of(&self, value: Link<ActorValue>) -> usize {
        self.by_number(value.id.0 as usize).expect("a value of the game")
    }

    pub fn by_number(&self, number: usize) -> Option<usize> {
        self.0.iter().find(|(link, _)| link.id.0 as usize == number).map(|(_, address)| *address)
    }

    pub fn all(&self) -> impl Iterator<Item = Link<ActorValue>> {
        self.0.iter().map(|(link, _)| *link)
    }
}

/// What the game calls in place of a method with a number, by the address of an object.
type WithNumber = unsafe extern "win64" fn(usize, usize, f32);
type Seconds = unsafe extern "win64" fn(usize, f32);

/// Where an actor keeps its values, and where the part begins that others ask for them.
const STORED: usize = 0x338;
const OWNER: usize = 0x58;
const APART: usize = 0x444;

/// Does something to the actor of the game.
fn act_there(game: &Game, infos: &Infos, made: &Made, act: Act, source: usize) {
    let (actor, owner) = (made.actor, made.actor + OWNER);
    // SAFETY: the signatures of the originals, for an actor that the game made.
    unsafe {
        match act {
            Act::Change(layer, value, by, is_known) => {
                let change: unsafe extern "win64" fn(usize, u32, usize, f32, usize) = game.function(0x140df7140);
                change(actor, layer as u32, infos.of(value), by, if is_known { source } else { 0 });
            }
            Act::Restore(value, by) => game.function::<WithNumber>(0x140df7080)(owner, infos.of(value), by),
            Act::SetBase(value, base) => game.function::<WithNumber>(0x140df7020)(owner, infos.of(value), base),
            Act::ChangeBase(value, by) => game.function::<WithNumber>(0x140df7050)(owner, infos.of(value), by),
            Act::Delay(value, by) => {
                let process = *((actor + 0x300) as *const usize);
                game.function::<WithNumber>(0x140e47140)(process, infos.of(value), by);
            }
            Act::RecoverHealth(seconds) => game.function::<Seconds>(0x140df6270)(actor, seconds),
            Act::RecoverConditions(seconds) => game.function::<Seconds>(0x140df6370)(actor, seconds),
            Act::Recover(seconds) => {
                // What `Actor::UpdateMagic` calls, in its order.
                let is_straining = world().state.is_straining;
                for function in [0x140df6270, 0x140df6450, 0x140df6370, 0x140df65a0] {
                    game.function::<Seconds>(function)(actor, seconds);
                }
                if !is_straining {
                    game.function::<Seconds>(0x140df6500)(actor, seconds);
                }
            }
            Act::ForgetDerived | Act::ForgetSkills => {
                let forget = if matches!(act, Act::ForgetDerived) { 0x140df8ac0 } else { 0x140df8c50 };
                game.with_actor_values(|| game.function::<unsafe extern "win64" fn(usize)>(forget)(actor));
            }
            Act::ForgetAll => game.function::<unsafe extern "win64" fn(usize, bool)>(0x140df7510)(actor, true),
        }
    }
}

fn act_here(values: &mut ActorValues<'_, World>, act: Act, source: ActorKey) {
    match act {
        Act::Change(layer, value, by, is_known) => values.change(layer, value, by, is_known.then_some(source)),
        Act::Restore(value, by) => values.restore(value, by),
        Act::SetBase(value, base) => values.set_base(value, base),
        Act::ChangeBase(value, by) => values.change_base(value, by),
        Act::Delay(value, by) => values.delay(value, by),
        Act::RecoverHealth(seconds) => values.recover_health(seconds),
        Act::RecoverConditions(seconds) => values.recover_conditions(seconds),
        Act::Recover(seconds) => values.recover(seconds),
        Act::ForgetDerived => values.forget_derived(),
        Act::ForgetSkills => values.forget_skills(),
        Act::ForgetAll => values.forget_bases(),
    }
}

/// What only this side says, or the game says in a way that the stand-ins do not see.
fn is_seen(consequence: &Consequence) -> bool {
    use Consequence::{Confidence, Grounded, Invisible, Limb, Paralyzed, ReloadSpeed, WardHit};
    !matches!(
        consequence,
        Confidence(_) | Grounded(_) | Invisible(_) | Limb { .. } | Paralyzed(_) | ReloadSpeed(_) | WardHit
    )
}

/// The name of a kind of consequence.
fn kind(consequence: &Consequence) -> String {
    format!("{consequence:?}").split([' ', '(']).next().unwrap().to_owned()
}

/// The same without who crippled a limb, which the game does not say.
fn without_who(consequence: Consequence) -> Consequence {
    match consequence {
        Consequence::Crippled { condition, is_crippled, limps, .. } => {
            Consequence::Crippled { condition, is_crippled, limps, by: None }
        }
        other => other,
    }
}

/// Compares everything that is kept of the values.
fn compare(game: &Game, forms: &Forms, made: &Made, values: &Values) -> Result<(), TestCaseError> {
    let mut saving = Saving::new();
    // SAFETY: the signature of `ActorValueStorage::SaveGame`, and the places of the fields of both classes.
    let (apart, flags, delays) = unsafe {
        game.function::<unsafe extern "win64" fn(usize, &mut Saving)>(0x140e261f0)(made.actor + STORED, &mut saving);
        (
            *((made.actor + APART) as *const [[u32; 3]; 4]),
            *((made.cached + 0x2c) as *const u32),
            *((made.high + 0x5c) as *const [u32; 5]),
        )
    };
    // Objects that are no actors have the same in their extra data, which can be read on its own.
    const ACTOR_VALUES: u8 = 0xc2;
    let there = [&[1 << 2, ACTOR_VALUES], saving.written()].concat();
    let mut numbers = FormNumbers::default();
    let reader = Reader::new(&there, &numbers, 68);
    let mut object = ChangedObject::read(FormId(0x1_0000), ReferenceChanges::GAME_ONLY, reader).unwrap();
    let Some([Extra::ActorValues(saved)]) = object.reference.extra.as_deref_mut() else { panic!("{object:?}") };
    // First as something that one can read.
    prop_assert_eq!(format!("{:?}", values.stored), format!("{:?}", StoredValues::from_saved(saved, forms)));
    *saved = values.stored.saved();
    let mut writer = Writer::new(&mut numbers);
    object.write(&mut writer);
    prop_assert_eq!(writer.finish(), there);
    let ours = values.apart.map(|changes| [changes.permanent, changes.temporary, changes.damage].map(f32::to_bits));
    prop_assert_eq!(ours, apart, "health, action points, stamina and rads");
    prop_assert_eq!(values.is_damaged, [21, 22, 23, 24].map(|bit| flags >> bit & 1 != 0));
    let Delays { health, conditions, stamina, action_points, rads } = values.delays.unwrap();
    prop_assert_eq!([health, conditions, stamina, action_points, rads].map(f32::to_bits), delays);
    Ok(())
}

pub fn tuning(game: &Game, seed: u32) -> Tuning {
    Tuning {
        derived: game.settings(seed),
        radiation: game.settings(seed),
        fatigue: game.settings(seed),
        bleedout: game.settings(seed),
        recovery: game.settings(seed),
        limits: game.settings(seed),
        costs: game.settings(seed),
    }
}

/// The conditions that recover. The running game notes them when it starts.
fn note_conditions(game: &Game) {
    for value in game.actor_values() {
        // SAFETY: the signature of `AddConditionActorValue`, which ignores other values and those that it has.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x14069f010)(value.address) };
    }
}

/// Gives the list of changes of an actor room for all that a test adds.
///
/// A change can lead to another one, such as that of perception if the head is crippled. The game keeps a pointer into the
/// list meanwhile, and if the list had to grow, goes on with memory that is free already. Then there is nothing to match.
fn make_room(game: &Game, infos: &Infos, made: &Made) {
    /// More than the changes that a test can lead to.
    const ROOM: usize = 64;
    for address in [0x140e25f50, 0x140e260a0] {
        for value in infos.all().take(ROOM) {
            // SAFETY: the signatures of `AddModifiers` and `DeleteModifiers` of `ActorValueStorage`.
            unsafe {
                let function: unsafe extern "win64" fn(usize, usize) -> usize = game.function(address);
                function(made.actor + STORED, infos.of(value));
            }
        }
    }
}

fn a_source() -> (usize, ActorKey) {
    let mut references = References::default();
    let key = references.add(Reference::actor(FormId(0x1_0000))).unwrap();
    // The game only passes it on.
    (0x1000, references.actor(key).unwrap())
}

/// Lets both sides do the same, and gives the kinds of consequences that it had.
fn check(
    seed: u32,
    surroundings: &World,
    acts: Vec<(Act, Link<ActorValue>)>,
) -> Result<BTreeSet<String>, TestCaseError> {
    let mut kinds = BTreeSet::new();
    let mut game = game();
    actor::prepare(&mut game);
    buffer::prepare(&game);
    note_conditions(&game);
    let infos = Infos::new(&game);
    let forms = Forms::default();
    let rules = Rules::new(&forms, tuning(&game, seed));
    let made = Made::new(&game);
    make_room(&game, &infos, &made);
    made.set_state(&game, &surroundings.state);
    *world() = surroundings.clone();
    let limbs = forms.actor_values.iter().filter(|value| value.data.kind == ActorValueKind::Condition);
    let limbs: Vec<_> = limbs.map(|value| Link::new(value.id)).collect();
    let limbs_there: Vec<_> = limbs.iter().map(|&limb| infos.of(limb)).collect();
    let (source, key) = a_source();
    actor::set_source(source, Some(key));

    let mut values = Values { delays: Some(Delays::default()), ..Values::default() };
    for (act, asked) in acts {
        let mut consequences = Vec::new();
        let mut ours = rules.values(&mut values, surroundings, &mut consequences);
        act_there(&game, &infos, &made, act, source);
        act_here(&mut ours, act, key);

        let info = infos.of(asked);
        // SAFETY: the signatures of `GetActorValue`, `GetPermanentActorValue`, `GetBaseActorValue`,
        // `GetClampedActorValue`, `GetRestoreActorValueRate`, `IsCrippled`, `IsActorValueDamaged`, and of the parts
        // of a value and of health.
        unsafe {
            type Ask = unsafe extern "win64" fn(usize, usize) -> f32;
            let (actor, owner) = (made.actor, made.actor + OWNER);
            let ask = |address, object| game.function::<Ask>(address)(object, info);
            let answers = [
                (ours.now(asked), ask(0x140df6c50, owner)),
                (ours.permanent(asked), ask(0x140df6dd0, owner)),
                (ours.base(asked), ask(0x140df6ef0, owner)),
                (ours.limited(asked), ask(0x1406a1f70, owner)),
                (ours.recovery_rate(asked), ask(0x140df66c0, actor)),
                (ours.part_left(asked), ask(0x140d7a100, actor)),
            ];
            for (place, (here, there)) in answers.into_iter().enumerate() {
                prop_assert!(same(here, there), "{act:?}, {asked:?}, {place}: {here} here, {there} in the game");
            }
            let part: unsafe extern "win64" fn(usize, f32) -> f32 = game.function(0x140d7a310);
            prop_assert!(same(ours.part_of_health(7.0), part(actor, 7.0)));
            let is: [unsafe extern "win64" fn(usize, usize) -> bool; 2] =
                [0x140df7870, 0x140df6140].map(|address| game.function(address));
            prop_assert_eq!([ours.is_crippled(asked), ours.is_damaged(asked)], is.map(|is| is(actor, info)));
            let is_any: unsafe extern "win64" fn(usize) -> bool = game.function(0x140df7790);
            let there = actor::with_limbs(&limbs_there, || is_any(actor));
            prop_assert_eq!(ours.is_any_crippled(limbs.iter().copied()), there);
            let legs: unsafe extern "win64" fn(usize) -> u8 = game.function(0x140df76c0);
            prop_assert_eq!(ours.crippled_legs(), usize::from(legs(actor)));
            let is_empty: unsafe extern "win64" fn(usize) -> bool = game.function(0x140e25af0);
            prop_assert_eq!(values.stored.is_empty(), is_empty(actor + STORED));
        }

        kinds.extend(consequences.iter().map(kind));
        consequences.retain(is_seen);
        let ours: Vec<_> = consequences.into_iter().map(without_who).collect();
        let told = std::mem::take(&mut world().told);
        // As text, in which what is not a number is equal to itself.
        prop_assert_eq!(format!("{ours:?}"), format!("{told:?}"), "{:?}", act);
        compare(&game, &forms, &made, &values)?;
    }

    Ok(kinds)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_changes_give_the_same_values() {
    /// All kinds of consequences.
    const KINDS: usize = 31;

    let seen = RefCell::new(BTreeSet::new());
    let config = ProptestConfig::default();
    let cases = if std::env::var_os("PROPTEST_CASES").is_some() { config.cases } else { 6_000 };
    let mut runner = TestRunner::new(ProptestConfig { cases, source_file: Some(file!()), ..config });
    let seed = prop_oneof![Just(0u32), any::<u32>()];
    // Who cannot die falls down if they are hit when they have no health left, which hardly happens by chance.
    let blow = (-2000.0f32..-500.0).prop_map(|by| Act::Change(Layer::Damage, Known::Health.link(), by, false));
    // Limits are met exactly if only whole numbers add up.
    let limited = select(vec![Known::Health, Known::ActionPoints, Known::Endurance, Known::Strength]);
    let layer = select(vec![Layer::Permanent, Layer::Damage, Layer::Damage, Layer::Damage]);
    let whole = (layer, limited, -13i8..8, select(vec![1.0, 10.0]))
        .prop_map(|(layer, known, by, step)| Act::Change(layer, known.link(), f32::from(by) * step, false));
    let acts = prop_oneof![
        4 => proptest::collection::vec((act(), value()), 1..25),
        2 => proptest::collection::vec((whole, value()), 1..25),
        1 => proptest::collection::vec((blow, value()), 2..4),
    ];
    let result = runner.run(&(seed, surroundings(), acts), |(seed, surroundings, acts)| {
        seen.borrow_mut().extend(check(seed, &surroundings, acts)?);
        Ok(())
    });
    if let Err(error) = result {
        panic!("{error}");
    }
    assert_eq!(seen.borrow().len(), KINDS, "{:?}", seen.borrow());
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

    /// Flags that the game sets in the actor itself.
    #[test]
    #[ignore = "needs the game's executable"]
    fn switches(changes in proptest::collection::vec((0usize..3, select(vec![-1.0f32, 0.0, 1.0, 2.5])), 1..8)) {
        const IS_PARALYZED: (usize, u32) = (0x2d0, 31);
        const IS_INVISIBLE: (usize, u32) = (0x120, 1);
        const IS_GROUNDED: (usize, u32) = (0x134, 5);

        let mut game = game();
        actor::prepare(&mut game);
        let infos = Infos::new(&game);
        let forms = Forms::default();
        let rules = Rules::new(&forms, tuning(&game, 1));
        let made = Made::new(&game);
        let world = world().clone();
        let mut values = Values::default();
        let mut is = [false; 3];
        for (which, by) in changes {
            let value = [Known::Paralysis, Known::Invisibility, Known::Dragonrend][which].link();
            let act = Act::Change(Layer::Temporary, value, by, false);
            act_there(&game, &infos, &made, act, 0);
            let mut consequences = Vec::new();
            rules.values(&mut values, &world, &mut consequences).change(Layer::Temporary, value, by, None);
            for consequence in consequences {
                match consequence {
                    Consequence::Paralyzed(now) => is[0] = now,
                    Consequence::Invisible(now) => is[1] = now,
                    Consequence::Grounded(now) => is[2] = now,
                    _ => {}
                }
            }
            let there = [IS_PARALYZED, IS_INVISIBLE, IS_GROUNDED].map(|(place, bit)| {
                // SAFETY: the actor has flags there.
                unsafe { *((made.actor + place) as *const u32) >> bit & 1 != 0 }
            });
            prop_assert_eq!(is, there);
        }
    }

    /// What the game gives to animations and to fights. The actor of the other tests has neither.
    #[test]
    #[ignore = "needs the game's executable"]
    fn reload_speed_and_confidence(before in number(), change in number()) {
        static RELOAD_SPEED: Mutex<Option<f32>> = Mutex::new(None);
        /// Counts who holds the animations. The game frees them after the last one.
        static ANIMATIONS: [AtomicU32; 4] = [const { AtomicU32::new(1 << 30) }; 4];

        extern "win64" fn animations(_: usize, to: &mut usize) -> bool {
            *to = ANIMATIONS.as_ptr().expose_provenance();
            true
        }
        extern "win64" fn set_reload_speed(_: usize, speed: &&f32) {
            *RELOAD_SPEED.lock().unwrap() = Some(**speed);
        }

        /// The part of an `Actor` that has its animations, and the place of `animations` among its functions.
        const ANIMATED: usize = 0x48;
        const GET_ANIMATIONS: usize = 4;
        /// Who controls how the actor fights, what that has about their state, and the confidence in it.
        const CONTROLLER: usize = 0x328;
        const STATE: usize = 0x48;
        const CONFIDENCE: usize = 0x6f;
        type Changed = unsafe extern "win64" fn(usize, usize, f32, f32);

        // Less than that does not count as a change.
        prop_assume!(change.abs() > 0.0001);
        let mut game = game();
        actor::prepare(&mut game);
        let infos = Infos::new(&game);
        let forms = Forms::default();
        let rules = Rules::new(&forms, tuning(&game, 1));
        let world = World { recorded: 0.0, ..world().clone() };
        let after = |known: Known| {
            let (mut values, mut consequences) = (Values::default(), Vec::new());
            values.stored.set_base(known.link(), before);
            rules.values(&mut values, &world, &mut consequences).change(Layer::Temporary, known.link(), change, None);
            consequences
        };
        let made = Made::new(&game);
        let table = [animations as *const c_void; GET_ANIMATIONS + 1];
        let (mut state, mut controller) = ([0u8; 0x80], [0; 0x10]);
        controller[STATE / 8] = state.as_mut_ptr().expose_provenance();
        // SAFETY: the actor has pointers there, and these functions are called after an actor value changed. Only the
        // second stand-in replaces a function, which gets the animations and a reference to the speed.
        unsafe {
            *((made.actor + ANIMATED) as *mut *const *const c_void) = table.as_ptr();
            *((made.actor + CONTROLLER) as *mut *const usize) = controller.as_ptr();
            game.with_replaced(0x1_40df_b4f0, set_reload_speed as *const c_void, |game| {
                let changed: Changed = game.function(0x1_40df_79c0);
                changed(made.actor, infos.of(Known::WeaponReloadSpeed.link()), before, change);
            });
            game.function::<Changed>(0x1_40df_8220)(made.actor, infos.of(Known::Confidence.link()), before, change);
        }

        let speed = RELOAD_SPEED.lock().unwrap().take().unwrap();
        let is_it = |it: &Consequence| matches!(it, Consequence::ReloadSpeed(ours) if same(*ours, speed));
        prop_assert!(after(Known::WeaponReloadSpeed).iter().any(is_it), "{speed}");
        // SAFETY: the array is still there, and the game has written to it.
        let confidence = unsafe { state.as_ptr().add(CONFIDENCE).read_volatile() };
        prop_assert!(after(Known::Confidence).contains(&Consequence::Confidence(confidence)), "{}", confidence);
    }
}

/// What the game gives its own values when it starts: who is worked out from whom, and by a function or not.
#[test]
#[ignore = "needs the game's executable"]
fn derived_values() {
    let mut game = game();
    actor::prepare(&mut game);
    let values = game.actor_values();
    let mut with_dependents = 0;
    for info in &values {
        let value = actor::value_of(info.address as *const u8);
        // SAFETY: the places of the list of dependents, its length, and of the function that works out the value.
        let (dependents, count, function): ([usize; 15], u32, usize) =
            unsafe { (info.get(0x78), info.get(0x174), info.get(0x108)) };
        let dependents: Vec<_> =
            dependents[..count as usize].iter().map(|&info| actor::value_of(info as *const u8)).collect();
        let ours = Known::of(value).map_or(&[][..], Known::dependents);
        assert_eq!(ours.iter().map(|known| known.link()).collect::<Vec<_>>(), dependents, "{value:?}");
        with_dependents += usize::from(count > 0);

        let is_derived = matches!(
            Known::of(value),
            Some(
                Known::Health
                    | Known::ActionPoints
                    | Known::CarryWeight
                    | Known::MeleeDamage
                    | Known::UnarmedDamage
                    | Known::VoiceRate
                    | Known::BowSpeedBonus
                    | Known::DamageResistance
                    | Known::RadHealthMax
                    | Known::FatigueActionPointsMax
            )
        );
        assert_eq!(is_derived, function != 0, "{value:?}");
    }
    assert_eq!(with_dependents, 7);
}

proptest! {
    #![proptest_config(f4_oracle::numbers::many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn limits(flags: u32, value in number()) {
        let game = game();
        let form = game.create_form(Tag(*b"AVIF")).unwrap();
        // SAFETY: a value has its flags there, and the signature is that of `ClampActorValue`.
        let original = unsafe {
            ((form.address + 0x16c) as *mut u32).write(flags);
            game.function::<unsafe extern "win64" fn(usize, f32) -> f32>(0x14069f6a0)(form.address, value)
        };
        f4_oracle::assert_same!(Traits::from_bits_retain(flags).limit(value), original);
    }
}
