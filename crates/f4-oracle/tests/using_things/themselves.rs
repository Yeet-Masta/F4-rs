//! What things do by themselves: open and close, break, wait for others, and notice who is in them.

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    destructible::{Destructible, DestructionStage},
    furnishing::MovableStatic,
    load_order::{Plugin, Slot},
    placed::{Shape, ShapeKind},
};
use f4_gameplay::furnishings::{
    area::Areas,
    destruction::{self, Danger, Effect},
    opening::{Model, Movement, Opener, Opening, Scene, Step},
};
use f4_oracle::{
    game::{Game, game},
    numbers::{many_cases, number},
};
use f4_save::{ObjectChanges, ReferenceChanges};
use f4_world::{ReferenceKey, events::Event};
use glam::{Vec3, Vec4};
use proptest::prelude::*;

use crate::{
    Translation,
    answers::{self, log},
    few_cases,
    stage::{self, COMPANION, NEIGHBOR, Object, PLAYER, SEAT, Stage, THING, alone, call, id_of, read, write, zeroed},
    stand_ins,
};

const DEFAULT_OPEN: u32 = ObjectChanges::DEFAULT_OPEN.bits();
const OPEN: u32 = ObjectChanges::OPEN.bits();

/// Our steps in the words of the log. Without a model, nothing can be seen.
fn lines(steps: &[Step], has_model: bool) -> Vec<String> {
    let line = |step: &Step| {
        Some(match *step {
            Step::OpenView | Step::CloseView | Step::Alert if !has_model => return None,
            Step::Light { is_on: true } if !has_model => return None,
            Step::Sound(sound) => format!("sound {:x} {THING:x}", sound.id.0),
            Step::Light { is_on } => format!("light {THING:x} {is_on}"),
            Step::OpenView => format!("view {THING:x} true"),
            Step::CloseView => format!("view {THING:x} false"),
            Step::Play { opens, at_once } => format!("play {opens} {at_once}"),
            Step::CloseLater => format!("close later {THING:x}"),
            Step::Enter { fades } => format!("enter {fades}"),
            Step::Alert => "alert".to_owned(),
            Step::Tell(Event::OpenedOrClosed { thing, by, is_open }) => {
                format!("opened {:x} {:x} {is_open}", thing.0, by.map_or(0, |by| by.0))
            }
            Step::Tell(ref event) => panic!("nobody sends {event:?}"),
        })
    };
    steps.iter().filter_map(line).collect()
}

/// What is done with something that opens.
#[derive(Clone, Copy, Debug)]
enum Deed {
    Swing(Option<u32>),
    Set { is_open: bool, at_once: bool },
    End { is_open: bool },
}

fn compare_opening(seed: u32) {
    /// Where a thing has its cell, where a cell says what it does, and the number for "things move in it".
    const CELL: usize = 0xb8;
    const CELL_STATE: usize = 0x44;
    const IS_ACTIVE: u8 = 8;
    let (mut game, kinds) = alone();
    stand_ins::let_things_open(&mut game);
    let random = &mut Random::new(seed);
    answers::begin(random.number());
    let kind = loop {
        let kind = kinds.any(random);
        // Some kinds do not open.
        if Opening::is_for(kind.tag) || random.below(8) == 0 {
            break kind;
        }
    };
    let mut stage = Stage::new(&game, kinds, kind, random);
    let (key, theirs) = (stage.keys[&THING], stage.theirs[&THING]);

    let was_changed = random.below(2) == 0;
    let is_open_at_first = random.below(2) == 0;
    let ours = stage.references.get_mut(key).unwrap();
    ours.changes.set(ReferenceChanges::from_bits_retain(DEFAULT_OPEN), was_changed);
    stage::change(THING, DEFAULT_OPEN, was_changed);
    const AT_FIRST: u8 = 8;
    if is_open_at_first {
        ours.actions |= AT_FIRST;
        stage.write_actions(THING);
    }
    let is_cell_active = random.below(3) > 0;
    let cell = zeroed(0x200);
    write(cell, CELL_STATE, if is_cell_active { IS_ACTIVE } else { 1 });
    write(theirs, CELL, cell);

    let movement = answers::movement(THING);
    let graph = [None, Some(false), Some(true)][random.below(3) as usize];
    let is_in_workshop = random.below(2) == 0;
    stage::set_model(graph, is_in_workshop);
    let model = match (movement, graph) {
        (Some(0), _) => Model::Animated(Movement::Still),
        (Some(1), _) => Model::Animated(Movement::Opening),
        (Some(_), _) => Model::Animated(Movement::Closing),
        (None, Some(can_move)) => Model::Graph { can_move },
        (None, None) => Model::Plain,
    };
    if random.below(2) == 0 {
        let opener = [PLAYER, NEIGHBOR, THING, SEAT][random.below(4) as usize];
        stage.set_opener(THING, opener);
    }
    let deed = match random.below(4) {
        0 => Deed::Set { is_open: random.below(2) == 0, at_once: random.below(2) == 0 },
        1 => Deed::End { is_open: random.below(2) == 0 },
        _ => Deed::Swing([None, Some(PLAYER), Some(NEIGHBOR), Some(COMPANION)][random.below(4) as usize]),
    };

    let scene = Scene {
        forms: &kinds.forms,
        player: stage.player.key,
        is_player_asleep: stage.player.is_asleep,
        model,
        is_cell_active,
        is_in_workshop,
    };
    let keys = stage.keys.clone();
    let mut opener = Opener { scene, references: &mut stage.references, uses: &mut stage.uses };
    log().clear();
    let steps = match deed {
        Deed::Swing(by) => {
            let object = by.map_or(0, |by| stage.theirs[&by]);
            call!(game, 0x1_4014_2c10, fn(Object, Object), theirs, object);
            opener.swing(key, by.map(|by: u32| -> ReferenceKey { keys[&by] }))
        }
        Deed::Set { is_open, at_once } => {
            call!(game, 0x1_4014_3c30, fn(Object, bool, bool), theirs, is_open, at_once);
            opener.set(key, is_open, at_once)
        }
        Deed::End { is_open } => {
            call!(game, 0x1_4014_30f0, fn(Object, bool), theirs, is_open);
            opener.end(key, is_open)
        }
    };
    // Rooms that are shown on the way are not part of this.
    let theirs_did: Vec<_> = log().iter().filter(|line| !line.starts_with("way")).cloned().collect();
    assert_eq!(lines(&steps, movement.is_some()), theirs_did, "{kind:?} {model:?} {deed:?}");
    let [our_state, their_state] = stage.states();
    assert_eq!(our_state, their_state, "{kind:?} {model:?} {deed:?}");
    let ours = stage.references.get(key).unwrap();
    assert_eq!(ours.changes.bits() & OPEN, stage::changes_of(THING) & OPEN, "{kind:?} {model:?} {deed:?}");
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_open_and_close_the_same(seed: u32) {
        compare_opening(seed);
    }

    /// Whether something is open is asked with the animations of its model.
    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_things_are_open(seed: u32) {
        let (game, kinds) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        for kind in &kinds.all {
            prop_assert_eq!(Opening::is_for(kind.tag), call!(game, 0x1_4014_2ba0, fn(Object) -> bool, kind.form()));
        }
        let kind = &kinds.all[random.below(kinds.all.len() as u32) as usize];
        let stage = Stage::new(&game, kinds, kind, random);
        let ours = f4_gameplay::activate::Surroundings::movement(&stage.answers, stage.keys[&THING]);
        let actions = stage.references.get(stage.keys[&THING]).unwrap().actions;
        let ours = match Opening::of(kind.tag, actions, ours) {
            None => 0,
            Some(Opening::Open) => 1,
            Some(Opening::Opening) => 2,
            Some(Opening::Closed) => 3,
            Some(Opening::Closing) => 4,
        };
        prop_assert_eq!(ours, call!(game, 0x1_4014_39b0, fn(Object) -> u32, stage.theirs[&THING]), "{:?}", kind);
    }

    /// What is used with something else comes as late, and nothing that is its own parent can become one.
    #[test]
    #[ignore = "needs the game's executable"]
    fn what_waits_comes_at_the_same_time(seed: u32) {
        let (game, kinds) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let levers: Vec<_> = kinds.usable().into_iter().filter(|kind| kind.tag == Tag(*b"ACTI")).collect();
        let kind = levers[random.below(levers.len() as u32) as usize];
        let mut stage = Stage::new(&game, kinds, kind, random);
        let parent = stage.theirs[&THING];
        // What the thing did at once is compared elsewhere.
        let key = stage.keys[&THING];
        stage.with(&mut Vec::new(), |rules| rules.activate(key, &f4_gameplay::activate::Use::by(key)));
        call!(game, 0x1_4048_1850, fn(Object, Object), parent, parent);
        let is_waiting = stage.uses.parents.is_waiting(key);
        for _ in 0..4 {
            let seconds = random.between(0.1, 0.9);
            // SAFETY: a number of the game, which nothing else uses now.
            unsafe { *game.global::<f32>(SECONDS) = seconds };
            log().clear();
            if !is_waiting {
                break;
            }
            let mut requests = Vec::new();
            stage.with(&mut requests, |rules| rules.update(seconds));
            let goes_on = call!(game, 0x1_4048_19b0, fn(Object) -> bool, parent);
            let ours = Translation { ids: &stage.answers.ids, kinds }.all(&requests);
            prop_assert_eq!(&ours, &*log());
            prop_assert_eq!(stage.uses.parents.is_waiting(key), goes_on);
            if !goes_on {
                break;
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_things_can_be_parents(seed: u32) {
        const FLAGS: usize = 0x10;
        let (game, kinds) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let kind = kinds.any(random);
        let mut stage = Stage::new(&game, kinds, kind, random);
        let mut things = vec![THING, SEAT];
        for id in [0x0100_0200, 0x0100_0201, 0x0100_0202] {
            stage.add(id, kinds.any(random));
            things.push(id);
        }
        for _ in 0..random.below(5) {
            let pick = |random: &mut Random| things[random.below(things.len() as u32) as usize];
            let (child, parent) = (pick(random), pick(random));
            stage.add_parent(child, parent, 0.0, false);
        }
        for &id in &things {
            let flag = [0, 0, 1 << 5, 1 << 14, 1 << 11][random.below(5) as usize];
            stage.references.get_mut(stage.keys[&id]).unwrap().flags |= flag;
            write(stage.theirs[&id], FLAGS, read::<u32>(stage.theirs[&id], FLAGS) | flag);
        }
        for &child in &things {
            for &parent in &things {
                let ours = stage.uses.parents.can_be_parent(
                    stage.keys[&child], stage.keys[&parent], &stage.references, &kinds.forms,
                );
                let theirs = call!(
                    game, 0x1_403f_53d0, fn(Object, Object) -> bool, stage.theirs[&parent], stage.theirs[&child],
                );
                prop_assert_eq!(ours, theirs, "{:x} {:x}", child, parent);
            }
        }
    }
}

/// Where the game has the seconds of a frame.
const SECONDS: usize = 0x1_45b5_b6d0;

/// A form that breaks, here and in the game, with the explosions of its stages.
struct Breakable {
    forms: Forms,
    id: FormId,
    thing: Object,
    /// The part of the form that says how it breaks.
    how: Object,
}

impl Breakable {
    fn ours(&self) -> &Destructible {
        self.forms.get(Link::<MovableStatic>::new(self.id)).unwrap().data.destructible.as_ref().unwrap()
    }
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// Made-up values that protect against damage.
const VALUES: [u32; 2] = [0x2e1, 0x2e2];

/// The fields of some stages, each of which begins when less health is left.
fn stages(count: u8, explosions: &[Object], random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    let mut percents: Vec<u8> = (0..count).map(|_| random.below(101) as u8).collect();
    percents.sort_unstable_by(|a, b| b.cmp(a));
    for (index, percent) in percents.into_iter().enumerate() {
        let mut flag = |rarity, bit: u8| if random.below(rarity) == 0 { bit } else { 0 };
        let flags = flag(5, 1) | flag(5, 2) | flag(3, 4) | flag(5, 8) | flag(3, 16);
        let model_stage = random.below(4) as u8;
        let explosion = if random.below(2) == 0 { id_of(explosions[random.below(2) as usize]) } else { 0 };
        let self_damage = [0, 0, 5, 40][random.below(4) as usize];
        let (debris, debris_count) = ([0, 0x77][random.below(2) as usize], random.below(3));
        let numbers = [self_damage, explosion, debris, debris_count].map(u32::to_le_bytes).concat();
        data.extend(field(b"DSTD", &[&[percent, index as u8, model_stage, flags][..], &numbers].concat()));
        if random.below(5) == 0 {
            data.extend(field(b"DMDL", b"Broken.nif\0"));
        }
        if random.below(3) == 0 {
            data.extend(field(b"DSTA", if index % 2 == 0 { b"Burst\0" } else { b"Crack\0" }));
        }
        data.extend(field(b"DSTF", &[]));
    }
    data
}

/// Makes something random that breaks.
fn breakable(game: &Game, random: &mut Random) -> Breakable {
    /// Parts of the original's classes: what a form has about breaking, its stages, and those of one.
    const ABOUT: usize = 0x8;
    const STAGES: usize = 0x8;
    const EXPLOSION: usize = 0x8;
    const MODEL: usize = 0x20;
    const WITHSTANDS: usize = 0x10;
    /// Where a kind of damage has the value that protects against it.
    const PROTECTED_BY: usize = 0x20;
    const VERSION: u16 = 131;
    let mut records: Vec<(Tag, u32, Vec<u8>)> = Vec::new();
    let mut explosions = Vec::new();
    for _ in 0..2 {
        // What matters are the damage, and how far it reaches.
        let mut data = vec![0; 76];
        data[28..32].copy_from_slice(&random.between(0.0, 100.0).to_le_bytes());
        data[36..40].copy_from_slice(&random.between(50.0, 250.0).to_le_bytes());
        let data = field(b"DATA", &data);
        let form = game.load_form(Tag(*b"EXPL"), VERSION, &data).address;
        records.push((Tag(*b"EXPL"), id_of(form), data));
        explosions.push(form);
    }
    let mut kinds_of_damage = Vec::new();
    // Two kinds of damage have the same value against them, so both count.
    for value in [VALUES[0], VALUES[1], VALUES[0]] {
        // It is in the record by its number, and a pointer later. Only the same one counts, whatever it is.
        let data = field(b"DNAM", &[value, 0].map(u32::to_le_bytes).concat());
        let form = game.load_form(Tag(*b"DMGT"), VERSION, &data).address;
        write(form, PROTECTED_BY, u64::from(value));
        records.push((Tag(*b"DMGT"), id_of(form), data));
        kinds_of_damage.push(form);
    }
    let count = random.below(6) as u8;
    let health = [1, 50, 100, 333, 2000][random.below(5) as usize];
    let dangerous = if random.below(4) > 0 { 0x80 } else { 0 };
    let mut data = field(b"DEST", &[&u32::to_le_bytes(health)[..], &[count, dangerous, 0, 0]].concat());
    let withstands: Vec<u32> = (0..random.below(4))
        .flat_map(|_| {
            let kind = id_of(kinds_of_damage[random.below(3) as usize]);
            [kind, [0, 1, 30, 99, 100, 250][random.below(6) as usize]]
        })
        .collect();
    if !withstands.is_empty() {
        data.extend(field(b"DAMC", &withstands.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>()));
    }
    data.extend(stages(count, &explosions, random));
    let form = game.load_form(Tag(*b"MSTT"), VERSION, &data).address;
    let id = id_of(form);
    records.push((Tag(*b"MSTT"), id, data));

    let how = call!(game, 0x1_4013_a360, fn(Object) -> Object, form);
    let about: Object = read(how, ABOUT);
    let withstood: Object = read(about, WITHSTANDS);
    // If a kind is there twice, the game keeps one.
    let count_of_kinds = if withstood == 0 { 0 } else { read::<u32>(withstood, 0x10) as usize };
    for place in 0..count_of_kinds {
        let list: Object = read(withstood, 0);
        let kind = kinds_of_damage.iter().copied().find(|&it| id_of(it) == read::<u32>(list, place * 16)).unwrap();
        write(list, place * 16, kind);
    }
    let mut models = Vec::new();
    for index in 0..usize::from(count) {
        let stage: Object = read(read::<Object>(about, STAGES), index * 8);
        let explosion: u64 = read(stage, EXPLOSION);
        let explosion = explosions.iter().copied().find(|&it| u64::from(id_of(it)) == explosion).unwrap_or(0);
        write(stage, EXPLOSION, explosion);
        models.push(read(stage, MODEL));
    }
    stage::set_models(models);
    let thing = zeroed(0x200);
    let original = game.create_form(Tag(*b"REFR")).unwrap().address;
    // SAFETY: the game made an object of at least this size.
    unsafe { std::ptr::copy_nonoverlapping(original as *const u8, thing as *mut u8, 0x110) };
    write(thing, 0xe0, form);
    // It has a table of its own for its behavior graph, in which one function is replaced.
    const GRAPH: usize = 0x48;
    const ANIMATE: usize = 0x8;
    const TABLE_SIZE: usize = 0x200;
    let table = zeroed(TABLE_SIZE);
    // SAFETY: the tables of the executable are followed by others.
    unsafe { std::ptr::copy_nonoverlapping(read::<Object>(thing, GRAPH) as *const u8, table as *mut u8, TABLE_SIZE) };
    write(table, ANIMATE, stand_ins::animates as *const () as usize);
    write(thing, GRAPH, table);

    let header = |tag: &[u8; 4], size: usize, numbers: [u32; 4]| {
        let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
        tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect::<Vec<u8>>()
    };
    let mut plugin = header(b"TES4", 0, [1, 0, 0, VERSION.into()]);
    for (tag, id, data) in &records {
        plugin.extend(header(&tag.0, data.len(), [0, *id, 0, VERSION.into()]));
        plugin.extend(data);
    }
    let mut forms = Forms::default();
    let made_up =
        Plugin { name: "made up.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: vec![] };
    forms.load(&made_up, &plugin, None).unwrap();
    Breakable { forms, id: FormId(id), thing, how }
}

/// An object in place of a model, all of whose functions say that it is nothing special.
fn plain_node() -> Object {
    extern "win64" fn no() -> usize {
        0
    }
    let table = zeroed(0x400);
    for place in (0..0x400).step_by(8) {
        write(table, place, no as *const () as usize);
    }
    let node = zeroed(0x200);
    write(node, 0, table);
    const COUNT: usize = 8;
    write(node, COUNT, 1000_u32);
    node
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_break_the_same(seed: u32, settings: u32, left in 0.0_f32..1.2, by_itself: bool) {
        /// What only a reference that is ready and can be broken has.
        const FLAGS: usize = 0x10;
        const LIST: usize = 0x100;
        const IS_READY: u32 = 1 << 24 | 1 << 3;
        const NOT_HURT: f32 = -1.0;
        let (game, _) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let danger: Danger = game.settings(settings);
        let breakable = breakable(&game, random);
        let (ours, forms, how, thing) = (breakable.ours(), &breakable.forms, breakable.how, breakable.thing);
        write(thing, FLAGS, IS_READY);
        let list: Object = read(thing, LIST);
        let full = ours.health;
        let health = match random.below(6) {
            0 | 1 => None,
            // Exactly where a stage begins, or close to it.
            2 if !ours.stages.is_empty() => {
                let stage = &ours.stages[random.below(ours.stages.len() as u32) as usize];
                Some(f32::from(stage.health) * 0.01 * full as f32)
            }
            _ => Some((left * full as f32).min(full as f32)),
        };
        call!(game, 0x1_4009_6b20, fn(Object, f32), list, health.unwrap_or(NOT_HURT));

        let count = call!(game, 0x1_4013_c5b0, fn(Object) -> i32, thing);
        prop_assert_eq!(destruction::stage(ours, health).map_or(-1, |stage| stage as i32), count, "{:?} {:?}", ours, health);
        let points = health.unwrap_or(1.0);
        let theirs = call!(game, 0x1_4013_d090, fn(Object, f32) -> u32, thing, points);
        prop_assert_eq!(destruction::self_damage(ours, points), theirs);

        let percent = random.below(101) as u8;
        let mut explosion: Object = 0;
        let theirs = call!(
            game, 0x1_4013_ccc0, fn(Object, u8, f32, f32, &mut Object) -> f32,
            how, percent, danger.radius, danger.damage, &mut explosion,
        );
        let theirs = (theirs != f32::MAX).then(|| (theirs, id_of(explosion)));
        prop_assert_eq!(danger.damage_to_explosion(ours, percent, forms).map(|(it, by)| (it, by.id.0)), theirs);
        explosion = 0;
        let theirs = call!(
            game, 0x1_4013_cd60, fn(Object, u8, f32, f32, &mut Object, Object) -> f32,
            how, percent, danger.radius, danger.damage, &mut explosion, 0,
        );
        let theirs = (theirs != -1.0).then(|| (theirs, id_of(explosion)));
        let soon = danger.time_to_explosion(ours, percent, forms);
        prop_assert_eq!(soon.map(|soon| (soon.time, soon.explosion.id.0)), theirs);

        let (per_second, time) = (random.between(0.0, 30.0), random.between(0.0, 60.0));
        log().clear();
        call!(game, 0x1_4013_cea0, fn(Object, f32, f32, Object) -> bool, thing, per_second, time, zeroed(0x40));
        let soon = destruction::explosions_within(ours, health, per_second, time, forms);
        let soon: Vec<_> = soon.iter().map(|(by, time)| format!("soon {:x} {time}", by.id.0)).collect();
        prop_assert_eq!(soon, log().clone());

        stage::set_node(plain_node());
        log().clear();
        let shows = call!(game, 0x1_4013_c030, fn(Object, Object, bool) -> bool, how, thing, false);
        let shown = destruction::shown_damage(ours, health);
        prop_assert_eq!(shown != 0, shows);
        prop_assert_eq!((shown != 0).then(|| format!("shows {shown}")), log().first().cloned());

        // What a hit does.
        let damage =
            [0.0, full as f32 * 0.0001, 1.0, full as f32 * random.unit(), full as f32 * 2.0][random.below(5) as usize];
        log().clear();
        let value = [0, VALUES[0], VALUES[1]][random.below(3) as usize];
        call!(
            game, 0x1_4013_b870, fn(Object, Object, u64, f32, bool),
            how, thing, value.into(), damage, by_itself,
        );
        let value = (value != 0).then(|| Link::new(FormId(value)));
        let damage = destruction::resisted(ours, damage, value, forms);
        let theirs = log().clone();
        let now = call!(game, 0x1_4009_6af0, fn(Object) -> f32, list);
        let Some(broken) = danger.hit(ours, health, damage, by_itself, forms) else {
            prop_assert_eq!(theirs, Vec::<String>::new());
            return Ok(());
        };
        let mut lines: Vec<_> = broken.effects.iter().map(|effect| match *effect {
            Effect::Destroy => "destroy 0".to_owned(),
            Effect::ShowDamage(number) => format!("shows {number}"),
            Effect::DamageItself(damage) => format!("itself {damage}"),
            Effect::Replace { stage } => format!("model {stage}"),
            Effect::Disable => "disable".to_owned(),
            Effect::Debris { stage, marks } => {
                let DestructionStage { debris, debris_count, .. } = ours.stages[stage];
                format!("debris {:x} {debris_count} {marks}", debris.unwrap().id.0)
            }
            Effect::Explode { stage, marks } => format!("explode {:x} {marks}", ours.stages[stage].explosion.unwrap().id.0),
            Effect::Animate { stage } => format!("animate {}", ours.stages[stage].sequence.as_deref().unwrap()),
            Effect::Move => "moves".to_owned(),
        }).collect();
        lines.push(broken.threat.map_or_else(|| "no threat".to_owned(), |threat| {
            format!("threat {:x} {}", threat.explosion.id.0, threat.time)
        }));
        if !broken.stages.is_empty() {
            lines.push(format!("stages {} {}", broken.stages.start, broken.stages.end));
        }
        prop_assert_eq!(lines, theirs, "{:?} {:?} {}", ours, health, damage);
        prop_assert_eq!(broken.health, now);
    }

    /// How something is that was left alone while it damaged itself.
    #[test]
    #[ignore = "needs the game's executable"]
    fn things_burn_out_the_same(seed: u32, left in 0.0_f32..1.0) {
        const LIST: usize = 0x100;
        let (game, _) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let breakable = breakable(&game, random);
        let (ours, list) = (breakable.ours(), read::<Object>(breakable.thing, LIST));
        let health = left * ours.health as f32;
        call!(game, 0x1_4009_6b20, fn(Object, f32), list, health);
        log().clear();
        call!(game, 0x1_4013_c160, fn(Object, Object), breakable.how, breakable.thing);
        let theirs = call!(game, 0x1_4009_6af0, fn(Object) -> f32, list);
        let (ours, model) = destruction::burnt_out(ours, health).unwrap_or((health, None));
        prop_assert_eq!(ours, theirs);
        let replaced = log().iter().find(|line| line.starts_with("model")).cloned();
        prop_assert_eq!(model.map(|stage| format!("model {stage}")), replaced);
    }
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn areas_have_the_same_inside(
        seed: u32, kind in 1_u32..6, size in [number(), number(), number()], point in [number(), number(), number()],
        is_near: bool,
    ) {
        /// Where the table of an area has the function.
        const CONTAINS: usize = 0x18;
        let game = game();
        let areas: Areas = game.settings(seed);
        // Half of the points are near the border.
        let point = if is_near { [0, 1, 2].map(|axis| size[axis] * (point[axis] % 1.5)) } else { point };
        let black = [0.0_f32; 4];
        let theirs = call!(
            game, 0x1_401b_bc00, fn(u32, &[f32; 3], &[f32; 4]) -> Object, kind, &size, &black,
        );
        let function: usize = read(read(theirs, 0), CONTAINS);
        let kind = [ShapeKind::Box, ShapeKind::Sphere, ShapeKind::Plane, ShapeKind::Line, ShapeKind::Ellipsoid]
            [kind as usize - 1];
        let shape = Shape { kind, size: size.into(), color: Vec4::ZERO };
        let inside = call!(game, function, fn(Object, &[f32; 3]) -> bool, theirs, &point);
        prop_assert_eq!(areas.contains(&shape, Vec3::from_array(point)), inside);
    }
}
