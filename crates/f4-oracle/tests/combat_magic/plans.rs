//! When to take something with magic into the hands, when to begin with it and when to stop: all 16 ways to use magic,
//! in all four things that have magic in them, step by step.

use f4_ai::combat::{
    aim::{Aim, AimFlags, Rank},
    board::{Board, Key, keys},
    controller::{AimKey, Fighter},
    magic::{Charm, Mage, Plan, Rules, appraise},
    weapons::{
        Object as Thing, Price, Purse,
        magic::{Caster, Durations, Vessel},
    },
};
use f4_core::random::Random;
use f4_forms::{Any, Link, magic::Delivery};
use f4_oracle::game::Game;
use f4_world::time::{Clock, Timer};
use proptest::prelude::*;

use super::{
    fighter::fighter,
    original::{Theirs, call, empty_caster, function, keep_aim, our_timers, read, slot, whom, write},
    ours::{Case, Ours, look_around, moment},
    rules::rules,
    saves,
    scene::{Book, ME, PEOPLE, Scene, cases, person, place_of, scene},
    stage::{Object, set_time},
};

/// What happens in one step.
#[derive(Clone, Copy, Debug)]
enum Step {
    CallsFor,
    CanBegin,
    MustStop,
    Chance,
    HoldTime,
    Target,
    Begin,
    Stop,
    LayDown,
    Save,
}

impl Step {
    const ALL: [Self; 14] = [
        Self::CallsFor,
        Self::CallsFor,
        Self::CanBegin,
        Self::CanBegin,
        Self::CanBegin,
        Self::MustStop,
        Self::MustStop,
        Self::Chance,
        Self::HoldTime,
        Self::Target,
        Self::Begin,
        Self::Stop,
        Self::LayDown,
        Self::Save,
    ];
}

/// Some magic, used in the way that fits it, or in another one.
pub fn case(
    book: &'static Book,
    random: &mut Random,
    vessel: Vessel,
    caster: Option<Caster>,
    settings: &(Rules, Durations),
) -> Case {
    /// So many are looked at to find some that fits.
    const TRIES: usize = 200;
    let all = book.magic_for(vessel);
    let pick = |random: &mut Random| all[random.below(all.len() as u32) as usize];
    let found = (0..TRIES).find_map(|_| {
        let magic = pick(random);
        let object = Thing::plain(Link::<Any>::new(magic));
        let ours = Ours::with_magic(magic);
        let found = appraise(object, None, &ours, &settings.0)?;
        // If no effect of magic that flies is the main one, the original ends as soon as somebody wants to cast it.
        let known = ours.magic(object)?;
        if known.delivery == Some(Delivery::Aimed) && !book.has_main_effect(magic) {
            return None;
        }
        caster.is_none_or(|caster| caster == found.caster).then_some((magic, found))
    });
    let range = [0.0, random.between(0.0, 3000.0)];
    if let Some((magic, found)) = found.filter(|_| caster.is_none() || random.below(3) != 0) {
        return Case {
            magic,
            vessel,
            caster: found.caster,
            effect: found.effect as usize,
            duration: found.duration,
            magnitude: found.magnitude,
            cost: found.cost,
            range,
        };
    }
    let caster = caster.expect("magic that is of use");
    loop {
        let magic = pick(random);
        let item = &book.items[&magic];
        let effect = random.below(item.effects.len() as u32) as usize;
        // A weapon out of nothing needs a weapon. Without one the original ends.
        if caster != Caster::BoundItem || item.effects[effect].base.data.associated.is_some() {
            let duration = random.below(4) as f32 * 15.0 + random.below(2) as f32;
            let (magnitude, cost) = (random.between(0.0, 60.0), random.between(-5.0, 60.0));
            return Case { magic, vessel, caster, effect, duration, magnitude, cost, range };
        }
    }
}

/// An item of the game for a case.
pub fn item(theirs: &mut Theirs, case: &Case, magic: usize) -> usize {
    theirs.staff.set(0xd0, magic);
    let form = if case.vessel == Vessel::Staff { theirs.staff.address() } else { magic };
    let item = theirs.item(case.vessel, case.caster, form, 1.0);
    let list: usize = read(magic, 0x98);
    write(item, 0x38, read::<usize>(list, case.effect * 8));
    write(item, 0x40, [case.duration, case.magnitude, case.cost, case.range[0], case.range[1]]);
    let category = call!(function(item, slot::item::CATEGORY), fn(usize) -> u32, item);
    write(item, 0x24, category | (case.vessel.kind() as u32) << 4);
    item
}

/// Lets some of the pauses run that somebody makes between spells of a kind.
pub fn start_timers(board: &mut Board, random: &mut Random, clock: Clock) {
    const ALL: [Key<Timer>; 7] = [
        keys::MAGIC_RESTORE,
        keys::MAGIC_SUMMON,
        keys::MAGIC_STAGGER,
        keys::MAGIC_DISARM,
        keys::MAGIC_REANIMATE,
        keys::MAGIC_PARALYZE,
        keys::MAGIC_SCRIPT,
    ];
    for key in ALL {
        if random.below(4) == 0 {
            board.set(key, Timer::start(random.between(0.0, 10.0), clock));
        }
    }
}

/// Both sides with the same item in their hands.
struct Both {
    book: &'static Book,
    case: Case,
    theirs: Theirs,
    their_item: usize,
    their_plan: usize,
    their_aim: Object,
    ours: Ours,
    plan: Plan,
    aim: AimKey,
    who: Fighter,
    rules: Rules,
    dice: Random,
    seconds: f32,
    clock: Clock,
}

/// So many others hold on to an object that the game never deletes it.
fn keep(object: usize) -> usize {
    write(object, 8, 1000_u32);
    object
}

impl Both {
    fn new(
        game: &mut Game,
        book: &'static Book,
        (vessel, caster): (Vessel, Option<Caster>),
        seed: u32,
        random: &mut Random,
    ) -> Self {
        let (rules, durations, _) = rules(game, if seed.is_multiple_of(4) { 0 } else { seed });
        Scene::begin(book, seed);
        let case = case(book, random, vessel, caster, &(rules, durations));
        let mut theirs = Theirs::new(game);
        let magic = book.address(case.magic);
        let their_item = item(&mut theirs, &case, magic);
        let mut ours = Ours::new(&case, &durations);

        let seconds = random.between(20.0, 50.0);
        let clock = set_time(game, seconds);
        let mut who = fighter(person(ME), clock);
        start_timers(&mut who.board, random, clock);
        theirs.set_timers(&who.board);

        let shown = call!(function(their_item, slot::item::MAGIC), fn(usize) -> usize, their_item);
        assert_eq!(shown, magic);
        let their_plan = call!(function(their_item, slot::item::MAKE_CASTER), fn(usize) -> usize, their_item);
        keep(their_plan);
        let plan = Plan::new(ours.item, &ours.thing, &ours).unwrap();
        assert_eq!(plan.caster(), case.caster);
        let number = |object: usize, slot| call!(function(object, slot), fn(usize) -> u32, object);
        assert_eq!(plan.class().0, number(their_plan, slot::CLASS), "{case:?}");
        let category = ours.thing.category as u32;
        assert_eq!(category, number(their_item, slot::item::CATEGORY), "{case:?}");
        assert_eq!(category, number(their_plan, slot::CATEGORY), "{case:?}");

        let mut their_aim = Object::new(0xd0);
        keep(their_aim.address());
        their_aim.set(0x10, theirs.controller.address());
        let aim = ours.aims.insert(Aim::follow(0.0, false, Rank::High));
        let dice = game.random(seed);
        let mut this = Self {
            book,
            case,
            theirs,
            their_item,
            their_plan,
            their_aim,
            ours,
            plan,
            aim,
            who,
            rules,
            dice,
            seconds,
            clock,
        };
        this.look_around(game);
        // Somebody who wakes the dead always has an aim, as the magic goes to others.
        if case.caster == Caster::Reanimate || random.below(2) == 0 {
            let use_aim = function(this.their_plan, slot::USE_AIM);
            call!(use_aim, fn(usize, usize), this.their_plan, this.their_aim.address());
            let mut now = moment(&mut this.who, &mut this.ours, &this.rules, &mut this.dice, clock);
            this.plan.use_aim(aim, &mut now);
        }
        this
    }

    fn look_around(&mut self, game: &Game) {
        self.theirs.look_around(game, self.book.address(self.case.magic));
        self.theirs.hold(self.their_item);
        look_around(&mut self.who, self.clock);
    }

    /// Asks or tells both the same. Says whether the answer was yes, if it was a question.
    fn step(&mut self, game: &mut Game, step: Step, about: &str) -> bool {
        let Self { their_item, their_plan, .. } = *self;
        let controller = self.theirs.controller.address();
        let mut now = moment(&mut self.who, &mut self.ours, &self.rules, &mut self.dice, self.clock);
        let (plan, thing) = (&mut self.plan, now.mage.thing);
        macro_rules! theirs {
            ($slot:expr $(=> $result:ty)?) => {
                call!(function(their_plan, $slot), fn(usize, usize) $(-> $result)?, their_plan, controller)
            };
        }
        match step {
            Step::CallsFor => {
                let calls = now.view().calls_for(&thing);
                let should_equip = function(their_item, slot::item::SHOULD_EQUIP);
                assert_eq!(calls, call!(should_equip, fn(usize, usize) -> bool, their_item, controller), "{about}");
                let price = now.view().price(&Charm::of(&thing).unwrap());
                assert_eq!(price.map(|price| self.seen(price)), self.their_price(), "the price: {about}");
                return calls;
            }
            Step::CanBegin => {
                let can_begin = plan.can_begin(&mut now);
                assert_eq!(can_begin, theirs!(slot::CAN_BEGIN => bool), "{about}");
                return can_begin;
            }
            Step::MustStop => {
                let must_stop = plan.must_stop(&mut now);
                assert_eq!(must_stop, theirs!(slot::MUST_STOP => bool), "{about}");
                return must_stop;
            }
            Step::Chance => {
                let chance = plan.chance(&now);
                assert_eq!(chance.to_bits(), theirs!(slot::CHANCE => f32).to_bits(), "{about}: {chance}");
            }
            Step::HoldTime => {
                let time = plan.hold_time(&mut now);
                assert_eq!(time.to_bits(), theirs!(slot::HOLD_TIME => f32).to_bits(), "{about}: {time}");
            }
            Step::Target => {
                let target = plan.target(now.view()).map(place_of);
                let mut found = [0_usize; 2];
                let get = function(their_plan, slot::TARGET);
                call!(get, fn(usize, &mut [usize; 2], usize), their_plan, &mut found, controller);
                let theirs = whom(found[0]).or((found[1] as u32).checked_sub(1).map(|place| place as usize));
                assert_eq!(target, theirs, "{about}");
            }
            Step::Begin => {
                plan.begin(&mut now);
                theirs!(slot::BEGIN);
            }
            Step::Stop => {
                plan.stop(&mut now);
                theirs!(slot::STOP);
            }
            Step::LayDown => {
                now.lay_down(&thing);
                let lay_down = function(their_item, slot::item::LAY_DOWN);
                call!(lay_down, fn(usize, usize), their_item, controller);
            }
            Step::Save => {
                let data = saves::theirs(game, function(their_plan, slot::SAVE), their_plan);
                self.plan = saves::load_plan(self.plan.class(), &data, &mut self.ours, self.clock);
                keep_aim(self.their_aim.address());
                self.their_plan = keep(empty_caster(self.case.caster));
                saves::load_theirs(game, function(self.their_plan, slot::LOAD), self.their_plan, &data);
            }
        }
        true
    }

    fn seen(&self, price: Price) -> (usize, f32) {
        let (Purse::Value(value) | Purse::Charge(value)) = price.from;
        (self.book.address(value.id), price.amount)
    }

    /// What the original says that the item costs, and from which actor value.
    fn their_price(&self) -> Option<(usize, f32)> {
        let (item, controller) = (self.their_item, self.theirs.controller.address());
        let mut found = (0, 0.0);
        let get = function(item, slot::item::PRICE);
        let has_price = call!(get, fn(usize, usize, &mut (usize, f32)) -> bool, item, controller, &mut found);
        Some(found).filter(|&(value, _)| has_price && value != 0)
    }

    /// Compares everything that both remember.
    fn compare(&self, game: &mut Game, about: &str) {
        assert_eq!(our_timers(&self.who.board), self.theirs.timers(), "the pauses after {about}");
        let ours = saves::plan(&self.plan, &self.ours, self.clock);
        let theirs = saves::theirs(game, function(self.their_plan, slot::SAVE), self.their_plan);
        assert_eq!(ours, theirs, "the plan after {about}: {:?}", self.plan);

        let aim = &self.ours.aims[self.aim];
        let target = aim.target.map(|target| (0..PEOPLE).find(|&place| target == person(place).into()).unwrap());
        let their_target = self.their_aim.get::<u32>(0x24).checked_sub(1).map(|place| place as usize);
        assert_eq!(target, their_target, "the aim after {about}");
        let flags = aim.flags & AimFlags::ALWAYS_HITS;
        assert_eq!(flags.bits(), self.their_aim.get::<u32>(0x34), "the aim after {about}");
    }
}

/// Goes through some steps with both sides. Gives the way to use magic, and the steps that said yes or were done.
fn walk(
    game: &mut Game,
    book: &'static Book,
    vessel: Vessel,
    caster: Option<Caster>,
    seed: u32,
) -> (Caster, Vec<Step>) {
    let mut random = Random::new(seed);
    let mut both = Both::new(game, book, (vessel, caster), seed, &mut random);
    let mut answers = Vec::new();
    for count in 0..16 {
        if random.below(3) != 0 {
            let most = if random.below(3) == 0 { 30.0 } else { 2.0 };
            both.seconds += random.between(0.0, most);
            both.clock = set_time(game, both.seconds);
        }
        // In some steps nothing changes but the time.
        if random.below(4) != 0 {
            scene(|scene| scene.turn(count));
        }
        both.look_around(game);
        let step = Step::ALL[random.below(Step::ALL.len() as u32) as usize];
        let about = format!("{step:?} as step {count} of {:?} with the seed {seed}", both.case);
        if both.step(game, step, &about) {
            answers.push(step);
        }
        both.compare(game, &about);
    }
    (both.case.caster, answers)
}

proptest! {
    #![proptest_config(cases(24))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn all_ways_to_use_magic_are_the_same(seed: u32) {
        let book = Book::made_up();
        let mut game = book.world.game();
        for caster in Caster::ALL {
            for vessel in Vessel::ALL {
                walk(&mut game, book, vessel, Some(caster), seed.wrapping_add(caster as u32 * 4 + vessel as u32));
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn magic_of_the_game_is_used_the_same(seed: u32) {
        let book = Book::real();
        let mut game = book.world.game();
        for count in 0..64 {
            let vessel = Vessel::ALL[count as usize % 4];
            walk(&mut game, book, vessel, None, seed.wrapping_add(count));
        }
    }
}

/// Each question has to be answered with yes now and then for each way to use magic, as far as it ever is.
#[test]
#[ignore = "needs the game's executable"]
fn nothing_is_always_refused() {
    let book = Book::made_up();
    let mut game = book.world.game();
    let mut counts = [[0; 3]; 16];
    for seed in 0..640 {
        let caster = Caster::ALL[seed as usize % 16];
        let (caster, steps) = walk(&mut game, book, Vessel::ALL[seed as usize / 16 % 4], Some(caster), seed);
        for step in steps {
            let question = match step {
                Step::CallsFor => 0,
                Step::CanBegin => 1,
                Step::MustStop => 2,
                _ => continue,
            };
            counts[caster as usize][question] += 1;
        }
    }
    for (caster, counts) in Caster::ALL.into_iter().zip(counts) {
        assert!(counts[0] > 0 && counts[1] > 0, "{caster:?}: {counts:?}");
    }
    for caster in
        [Caster::Offensive, Caster::Ward, Caster::Restore, Caster::Stagger, Caster::Cloak, Caster::Light, Caster::Armor]
    {
        assert!(counts[caster as usize][2] > 0, "{caster:?}: {counts:?}");
    }
}
