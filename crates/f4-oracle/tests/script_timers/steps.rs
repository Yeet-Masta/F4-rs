//! Everything that can happen in a made-up game, and how likely it is.

use f4_forms::FormId;
use f4_script::Handle;
use proptest::{collection::vec, option, prelude::*, sample::select};

use super::{
    asking::{Question, question},
    theirs::listeners,
    world::{
        ALIASES, BASES, COMPONENT, EFFECTS, FACTION, GONE, ITEM, KEYWORDS, LISTS, MESSAGE, PEOPLE, PROJECTILES, QUESTS,
        THINGS, WEAPONS,
    },
};

/// Something that a script asks for, that happens, or that changes what is true.
#[derive(Clone, Debug)]
pub enum Step {
    /// A frame of so many milliseconds, perhaps in a menu, with so many days in the world.
    Frame {
        length: u32,
        in_menu: bool,
        days: f32,
        is_resting: bool,
    },
    /// By which clock, and how long.
    Wait(usize, f32),
    StartTimer {
        in_world: bool,
        listener: usize,
        number: u32,
        length: f32,
    },
    CancelTimer {
        in_world: bool,
        listener: usize,
        number: u32,
    },
    /// A script calls a function.
    Ask(Question),
    Forget(usize),
    ForgetThing(Handle),
    Rename(Handle, Handle),

    RegisterDistance {
        listener: usize,
        things: [Handle; 2],
        is_less: bool,
        distance: f32,
    },
    UnregisterDistance {
        listener: usize,
        things: [Handle; 2],
    },
    RegisterSight {
        listener: usize,
        things: [Handle; 2],
        is_gain: bool,
        nodes: Option<[&'static str; 2]>,
    },
    UnregisterSight {
        listener: usize,
        things: [Handle; 2],
    },

    RegisterPlayer {
        what: usize,
        listener: usize,
        is_wanted: bool,
    },
    Sleep {
        begin: f32,
        end: f32,
        bed: Option<FormId>,
    },
    WakeUp {
        was_interrupted: bool,
        bed: Option<FormId>,
    },
    WaitBegins {
        begin: f32,
        end: f32,
    },
    WaitEnds(bool),
    Teleport,

    RegisterHit {
        is_wanted: bool,
        listener: usize,
        target: Handle,
        filter: HitFilter,
    },
    UnregisterHits(usize, Option<Handle>),
    /// The flags are those of the original. Without them, nothing but the forms is known.
    Strike {
        target: FormId,
        aggressor: Option<FormId>,
        source: Option<FormId>,
        projectile: Option<FormId>,
        flags: Option<u32>,
    },
    RegisterEffect {
        is_wanted: bool,
        listener: usize,
        target: Handle,
        caster: Option<Handle>,
        effect: Option<FormId>,
        is_match: bool,
    },
    Effect {
        target: FormId,
        caster: Option<FormId>,
        effect: Option<FormId>,
    },
    RegisterRadiation {
        is_wanted: bool,
        listener: usize,
        target: Handle,
    },
    Radiation {
        target: FormId,
        is_ingested: bool,
    },

    RegisterMenu {
        is_wanted: bool,
        listener: usize,
        menu: &'static str,
    },
    Menu {
        menu: &'static str,
        is_opening: bool,
    },
    RegisterLooks {
        is_wanted: bool,
        listener: usize,
    },
    Looks(u32),
    RegisterTutorial {
        is_wanted: bool,
        listener: usize,
        what: &'static str,
    },
    Tutorial {
        what: &'static str,
        message: Option<FormId>,
    },

    FilterItems {
        is_wanted: bool,
        listener: usize,
        filter: Option<FormId>,
    },
    ClearItemFilters(usize),
    MoveItems {
        base: FormId,
        count: i32,
        reference: Option<FormId>,
        number: u16,
        from: Option<FormId>,
        to: Option<FormId>,
    },
    Equip {
        actor: FormId,
        base: FormId,
        reference: Option<FormId>,
        number: u16,
        is_equipped: bool,
    },
    Play {
        reference: Option<FormId>,
        player: Option<FormId>,
        number: u16,
    },
    Speak {
        player: FormId,
        reference: Option<FormId>,
        number: u16,
        value: f32,
    },

    RegisterAnimation {
        is_wanted: bool,
        listener: usize,
        sender: FormId,
        what: &'static str,
        /// The reference has no animations just now.
        is_hidden: bool,
    },
    /// For what it waits, and whether the first reference has no animations just now.
    WaitForAnimations(Vec<(FormId, &'static str)>, bool),
    Animate {
        sender: FormId,
        what: &'static str,
    },
    ForgetAnimations(FormId),

    WaitForWalk(u32),
    EndWalk(u32, bool),
    WaitForSound(u32),
    EndSound(u32, bool),
    WaitForStory(u32),
    EndStory(u32, bool),
    WaitForQuest(FormId, Option<u16>),
    EndQuestWait {
        quest: FormId,
        outcome: usize,
        is_stage_set: bool,
    },
    WaitForStage(FormId, u16),
    /// The last stack that waits for a stage does not any more.
    StopWaitingForStage,
    EndStagePart(FormId, u16, u8),

    SetDistance(FormId, FormId, f32),
    SetLook {
        viewer: FormId,
        target: FormId,
        is_seen: bool,
        took_ray: bool,
    },
    SetGone(FormId, bool),
    SetKeyword(FormId, FormId, bool),
    SetMember(FormId, bool),
    SetBases(FormId, [Option<FormId>; 2]),
    Fill(Handle, Vec<FormId>),
    SetAnimated(FormId, bool),
    SetComponent(bool),
}

/// What a script wants to know of hits. The numbers are those that scripts give.
#[derive(Clone, Copy, Debug)]
pub struct HitFilter {
    pub aggressor: Option<Handle>,
    pub source: Option<FormId>,
    pub projectile: Option<FormId>,
    pub numbers: [i32; 4],
    pub is_match: bool,
}

/// The parts that stages have. The third one has two with the same number, and the last one has none.
pub fn stages() -> Vec<(u16, Vec<u8>)> {
    vec![(10, vec![0, 1]), (20, vec![3]), (30, vec![1, 1]), (40, vec![])]
}

const MENUS: [&str; 3] = ["PipboyMenu", "DialogueMenu", "pipboymenu"];
const HINTS: [&str; 2] = ["OnCooking", "OnLockpicking"];
const SAID: [&str; 3] = ["footLeft", "weaponFire", "FootLeft"];

fn listener() -> impl Strategy<Value = usize> {
    0..listeners().len()
}

fn thing() -> impl Strategy<Value = FormId> {
    select(&THINGS[..])
}

fn person() -> impl Strategy<Value = FormId> {
    select(&THINGS[..PEOPLE])
}

/// Something that one can wait for: a reference, an alias, or something that is not there.
fn target() -> impl Strategy<Value = Handle> {
    prop_oneof![5 => thing().prop_map(Handle::Form), 3 => select(&ALIASES[..]), 1 => Just(Handle::Form(GONE))]
}

fn alias_or_thing() -> impl Strategy<Value = Handle> {
    prop_oneof![3 => thing().prop_map(Handle::Form), 2 => select(&ALIASES[..])]
}

/// A script that asks for so much that several of its filters let the same thing through, or any other.
fn curious() -> impl Strategy<Value = usize> {
    prop_oneof![Just(0), listener()]
}

/// What it asks about, or something else.
fn watched() -> impl Strategy<Value = Handle> {
    prop_oneof![Just(Handle::Form(THINGS[0])), alias_or_thing()]
}

/// What a filter for somebody can name.
fn somebody() -> impl Strategy<Value = Option<Handle>> {
    let forms = [&THINGS[..2], &BASES, &KEYWORDS, &[FACTION, LISTS[0].0, LISTS[1].0]].concat();
    prop_oneof![
        2 => Just(None),
        5 => select(forms).prop_map(|form| Some(Handle::Form(form))),
        2 => select(&ALIASES[..]).prop_map(Some),
    ]
}

/// What a filter for a weapon or the like can name.
fn something(forms: &[FormId]) -> impl Strategy<Value = Option<FormId>> + use<> {
    let lists = LISTS.map(|(list, _)| list);
    option::weighted(0.6, select([forms, &KEYWORDS, &lists].concat()))
}

fn seconds() -> impl Strategy<Value = f32> {
    prop_oneof![
        8 => 0.0_f32..0.5,
        3 => (0_u8..8).prop_map(|steps| f32::from(steps) / 16.0),
        1 => select(vec![0.0, -1.0, 1e-4, 0.033, 0.034, 90_000.0, 1e9, 1e30, f32::NAN, f32::INFINITY]),
    ]
}

/// Lengths of the world, in hours.
fn hours() -> impl Strategy<Value = f32> {
    prop_oneof![8 => 0.0_f32..3.0, 1 => select(vec![0.0, -1.0, 0.03, 0.034, 1e7, 1e30, f32::NAN, f32::INFINITY])]
}

fn of_time() -> impl Strategy<Value = Step> {
    use Step::{CancelTimer, StartTimer, Wait};

    let number = || 0_u32..4;
    prop_oneof![
        4 => (0_usize..2, seconds()).prop_map(|(clock, length)| Wait(clock, length)),
        2 => hours().prop_map(|length| Wait(2, length)),
        6 => (listener(), number(), seconds())
            .prop_map(|(listener, number, length)| StartTimer { in_world: false, listener, number, length }),
        4 => (listener(), number(), hours())
            .prop_map(|(listener, number, length)| StartTimer { in_world: true, listener, number, length }),
        2 => (any::<bool>(), listener(), number())
            .prop_map(|(in_world, listener, number)| CancelTimer { in_world, listener, number }),
    ]
}

fn of_places() -> impl Strategy<Value = Step> {
    use Step::{RegisterDistance, RegisterSight, SetDistance, SetLook, UnregisterDistance, UnregisterSight};

    let things = || [target(), target()];
    let nodes = || option::of([select(vec!["", "Head"]), select(vec!["", "Chest"])]);
    let distance = || prop_oneof![4 => (0_u8..12).prop_map(f32::from), 1 => Just(f32::MAX.sqrt())];
    prop_oneof![
        5 => (listener(), things(), any::<bool>(), distance()).prop_map(
            |(listener, things, is_less, distance)| RegisterDistance { listener, things, is_less, distance }
        ),
        1 => (listener(), things()).prop_map(|(listener, things)| UnregisterDistance { listener, things }),
        5 => (listener(), things(), any::<bool>(), nodes())
            .prop_map(|(listener, things, is_gain, nodes)| RegisterSight { listener, things, is_gain, nodes }),
        1 => (listener(), things()).prop_map(|(listener, things)| UnregisterSight { listener, things }),
        3 => (thing(), thing(), 0_u8..12)
            .prop_map(|(one, other, root)| SetDistance(one, other, f32::from(root) * f32::from(root))),
        3 => (thing(), thing(), any::<bool>(), prop::bool::weighted(0.4))
            .prop_map(|(viewer, target, is_seen, took_ray)| SetLook { viewer, target, is_seen, took_ray }),
    ]
}

fn of_player() -> impl Strategy<Value = Step> {
    use Step::{RegisterPlayer, Sleep, Teleport, WaitBegins, WaitEnds, WakeUp};

    let days = || (0_u16..900).prop_map(|parts| f32::from(parts) / 7.0);
    prop_oneof![
        6 => (0_usize..3, listener(), prop::bool::weighted(0.7))
            .prop_map(|(what, listener, is_wanted)| RegisterPlayer { what, listener, is_wanted }),
        1 => (days(), days(), option::of(thing())).prop_map(|(begin, end, bed)| Sleep { begin, end, bed }),
        1 => (any::<bool>(), option::of(thing()))
            .prop_map(|(was_interrupted, bed)| WakeUp { was_interrupted, bed }),
        1 => (days(), days()).prop_map(|(begin, end)| WaitBegins { begin, end }),
        1 => any::<bool>().prop_map(WaitEnds),
        1 => Just(Teleport),
    ]
}

fn hit_filter() -> impl Strategy<Value = HitFilter> {
    let number = || select(vec![-1, -1, -1, 0, 1, 7]);
    let numbers = [number(), number(), number(), number()];
    (somebody(), something(&WEAPONS), something(&PROJECTILES), numbers, prop::bool::weighted(0.8)).prop_map(
        |(aggressor, source, projectile, numbers, is_match)| HitFilter {
            aggressor,
            source,
            projectile,
            numbers,
            is_match,
        },
    )
}

/// A filter that asks for one thing only, so that a hit often fits several.
fn simple_filter() -> impl Strategy<Value = HitFilter> {
    (0_usize..4, 0..2).prop_map(|(place, number)| {
        let mut numbers = [-1; 4];
        numbers[place] = number;
        HitFilter { aggressor: None, source: None, projectile: None, numbers, is_match: true }
    })
}

fn of_fights() -> impl Strategy<Value = Step> {
    use Step::{Effect, Radiation, RegisterEffect, RegisterHit, RegisterRadiation, Strike, UnregisterHits};

    /// A power attack, a sneaking one, two ways of bashing, two of blocking, and something else.
    const FLAGS: [u32; 7] = [1 << 17, 1 << 11, 1 << 15, 1 << 16, 1, 2, 1 << 5];
    let flags =
        || vec(select(FLAGS.to_vec()), 0..4).prop_map(|flags| flags.into_iter().fold(0, |all, flag| all | flag));
    prop_oneof![
        8 => (prop::bool::weighted(0.85), curious(), watched(), hit_filter())
            .prop_map(|(is_wanted, listener, target, filter)| RegisterHit { is_wanted, listener, target, filter }),
        6 => (prop::bool::weighted(0.8), simple_filter()).prop_map(|(is_wanted, filter)| {
            RegisterHit { is_wanted, listener: 0, target: Handle::Form(THINGS[0]), filter }
        }),
        4 => flags().prop_map(|flags| {
            Strike { target: THINGS[0], aggressor: None, source: None, projectile: None, flags: Some(flags) }
        }),
        1 => (listener(), option::of(alias_or_thing())).prop_map(|(who, target)| UnregisterHits(who, target)),
        8 => (
            prop_oneof![Just(THINGS[0]), thing()],
            option::weighted(0.8, thing()),
            option::weighted(0.8, select(&WEAPONS[..])),
            option::of(select(&PROJECTILES[..])),
            option::weighted(0.9, flags()),
        )
            .prop_map(|(target, aggressor, source, projectile, flags)| {
                Strike { target, aggressor, source, projectile, flags }
            }),
        5 => (
            prop::bool::weighted(0.85),
            curious(),
            watched(),
            somebody(),
            something(&EFFECTS),
            prop::bool::weighted(0.8),
        )
            .prop_map(|(is_wanted, listener, target, caster, effect, is_match)| {
                RegisterEffect { is_wanted, listener, target, caster, effect, is_match }
            }),
        5 => (prop_oneof![Just(THINGS[0]), thing()], option::weighted(0.8, thing()), option::weighted(0.8, select(&EFFECTS[..])))
            .prop_map(|(target, caster, effect)| Effect { target, caster, effect }),
        3 => (prop::bool::weighted(0.8), curious(), watched())
            .prop_map(|(is_wanted, listener, target)| RegisterRadiation { is_wanted, listener, target }),
        2 => (thing(), any::<bool>()).prop_map(|(target, is_ingested)| Radiation { target, is_ingested }),
    ]
}

fn of_menus() -> impl Strategy<Value = Step> {
    use Step::{Looks, Menu, RegisterLooks, RegisterMenu, RegisterTutorial, Tutorial};

    let is_wanted = || prop::bool::weighted(0.7);
    prop_oneof![
        4 => (is_wanted(), listener(), select(&MENUS[..]))
            .prop_map(|(is_wanted, listener, menu)| RegisterMenu { is_wanted, listener, menu }),
        3 => (select(&MENUS[..]), any::<bool>()).prop_map(|(menu, is_opening)| Menu { menu, is_opening }),
        3 => (is_wanted(), listener()).prop_map(|(is_wanted, listener)| RegisterLooks { is_wanted, listener }),
        2 => (0_u32..9).prop_map(Looks),
        4 => (is_wanted(), listener(), select(&HINTS[..]))
            .prop_map(|(is_wanted, listener, what)| RegisterTutorial { is_wanted, listener, what }),
        2 => (select(&HINTS[..]), option::of(Just(MESSAGE)))
            .prop_map(|(what, message)| Tutorial { what, message }),
    ]
}

fn of_items() -> impl Strategy<Value = Step> {
    use Step::{ClearItemFilters, Equip, FilterItems, MoveItems, Play, Speak};

    let filters = [&WEAPONS[..], &[ITEM, COMPONENT, THINGS[4]], &KEYWORDS, &LISTS.map(|(list, _)| list)].concat();
    let base = || select([&WEAPONS[..], &[ITEM]].concat());
    let number = || select(vec![0_u16, 0, 3, 9]);
    let some = || option::weighted(0.7, thing());
    prop_oneof![
        6 => (prop::bool::weighted(0.7), listener(), option::weighted(0.9, select(filters)))
            .prop_map(|(is_wanted, listener, filter)| FilterItems { is_wanted, listener, filter }),
        1 => listener().prop_map(ClearItemFilters),
        5 => (base(), -1_i32..50, some(), number(), some(), some()).prop_map(
            |(base, count, reference, number, from, to)| MoveItems { base, count, reference, number, from, to }
        ),
        2 => (person(), base(), some(), number(), any::<bool>()).prop_map(
            |(actor, base, reference, number, is_equipped)| Equip { actor, base, reference, number, is_equipped }
        ),
        1 => (some(), some(), number())
            .prop_map(|(reference, player, number)| Play { reference, player, number }),
        1 => (thing(), some(), number(), -8_i8..8).prop_map(|(player, reference, number, value)| {
            Speak { player, reference, number, value: f32::from(value) / 3.0 }
        }),
    ]
}

fn of_animations() -> impl Strategy<Value = Step> {
    use Step::{Animate, ForgetAnimations, RegisterAnimation, WaitForAnimations};

    let said = || select(&SAID[..]);
    let is_hidden = || prop::bool::weighted(0.2);
    prop_oneof![
        4 => (prop::bool::weighted(0.7), listener(), thing(), said(), is_hidden()).prop_map(
            |(is_wanted, listener, sender, what, is_hidden)| {
                RegisterAnimation { is_wanted, listener, sender, what, is_hidden: is_hidden && is_wanted }
            }
        ),
        3 => (vec((thing(), said()), 1..4), is_hidden())
            .prop_map(|(events, is_hidden)| WaitForAnimations(events, is_hidden)),
        6 => (thing(), said()).prop_map(|(sender, what)| Animate { sender, what }),
        1 => thing().prop_map(ForgetAnimations),
    ]
}

fn of_waits() -> impl Strategy<Value = Step> {
    use Step::{
        EndQuestWait, EndSound, EndStagePart, EndStory, EndWalk, StopWaitingForStage, WaitForQuest, WaitForSound,
        WaitForStage, WaitForStory, WaitForWalk,
    };

    let (number, yes) = (|| 1_u32..4, any::<bool>);
    let (quest, stage) = (|| select(&QUESTS[..]), || select(vec![10_u16, 20, 30, 40]));
    prop_oneof![
        2 => number().prop_map(WaitForWalk),
        1 => (number(), yes()).prop_map(|(walk, has_arrived)| EndWalk(walk, has_arrived)),
        2 => number().prop_map(WaitForSound),
        1 => (number(), yes()).prop_map(|(sound, was_played)| EndSound(sound, was_played)),
        2 => number().prop_map(WaitForStory),
        1 => (number(), yes()).prop_map(|(event, has_begun)| EndStory(event, has_begun)),
        4 => (quest(), option::of(stage())).prop_map(|(quest, stage)| WaitForQuest(quest, stage)),
        2 => (quest(), 0_usize..3, prop::bool::weighted(0.7))
            .prop_map(|(quest, outcome, is_stage_set)| EndQuestWait { quest, outcome, is_stage_set }),
        3 => (quest(), stage()).prop_map(|(quest, stage)| WaitForStage(quest, stage)),
        1 => Just(StopWaitingForStage),
        5 => (quest(), stage(), select(vec![0_u8, 1, 1, 3]))
            .prop_map(|(quest, stage, part)| EndStagePart(quest, stage, part)),
    ]
}

fn of_world() -> impl Strategy<Value = Step> {
    use Step::{Fill, SetAnimated, SetBases, SetComponent, SetGone, SetKeyword, SetMember};

    let forms = [&THINGS[..], &WEAPONS, &PROJECTILES, &EFFECTS, &[ITEM]].concat();
    // Nothing that is in a list, as the original goes on finding it there until the game is loaded again.
    let can_go = [&THINGS[..], &[KEYWORDS[0], LISTS[0].0, BASES[0]]].concat();
    prop_oneof![
        3 => (select(can_go), prop::bool::weighted(0.3)).prop_map(|(form, is_gone)| SetGone(form, is_gone)),
        3 => (select(forms), select(&KEYWORDS[..]), any::<bool>())
            .prop_map(|(form, keyword, has_it)| SetKeyword(form, keyword, has_it)),
        1 => (person(), any::<bool>()).prop_map(|(person, is_in)| SetMember(person, is_in)),
        1 => (person(), [option::of(select(&BASES[..])), option::of(select(&BASES[..]))])
            .prop_map(|(person, bases)| SetBases(person, bases)),
        2 => (select(&ALIASES[..2]), option::weighted(0.8, thing()))
            .prop_map(|(alias, filled)| Fill(alias, filled.into_iter().collect())),
        1 => vec(thing(), 0..3).prop_map(|all| Fill(ALIASES[2], all)),
        2 => (thing(), prop::bool::weighted(0.8)).prop_map(|(thing, is_so)| SetAnimated(thing, is_so)),
        1 => any::<bool>().prop_map(SetComponent),
    ]
}

/// A game with up to so many steps, of which about a quarter are frames.
pub fn game(steps: usize) -> impl Strategy<Value = Vec<Step>> {
    // Once in a while somebody leaves the game alone for a day, which is as long as a script can wait.
    let length = prop_oneof![400 => 0_u32..120, 1 => 86_399_900_u32..86_400_100];
    let frame = (length, prop::bool::weighted(0.2), 0_u8..30, prop::bool::weighted(0.1)).prop_map(
        |(length, in_menu, parts, is_resting)| {
            // Up to 43 minutes of the world.
            Step::Frame { length, in_menu, days: f32::from(parts) / 1000.0, is_resting }
        },
    );
    let step = prop_oneof![
        30 => frame,
        12 => of_time(),
        12 => of_places(),
        5 => of_player(),
        14 => of_fights(),
        7 => of_menus(),
        7 => of_items(),
        8 => of_animations(),
        10 => of_waits(),
        6 => of_world(),
        25 => question().prop_map(Step::Ask),
        1 => listener().prop_map(Step::Forget),
        1 => alias_or_thing().prop_map(Step::ForgetThing),
        1 => (alias_or_thing(), alias_or_thing()).prop_map(|(from, to)| Step::Rename(from, to)),
    ];
    vec(step, 1..=steps)
}
