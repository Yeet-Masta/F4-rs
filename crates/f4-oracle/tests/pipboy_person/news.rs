//! The same news of the player for the game and for us: the same tree, and the same in the movie.

use std::{collections::BTreeSet, sync::atomic::Ordering::Relaxed};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, actor_value::ActorValueKind};
use f4_gameplay::inventory::{Marks, Particulars, Stack};
use f4_oracle::game::Game;
use f4_ui::{
    items::{Object as Item, Thing, figures::Kind},
    movie::{Movie, Object, Value},
    pipboy::{
        data::{Group, Source, Tree},
        person::{
            EffectChange, News, Person,
            ailments::radiation_share,
            info::{Info, InfoPage},
            special::{Special, SpecialPage},
            stats::{Settings, Stats, StatsPage},
        },
    },
};

use super::{
    Address, call,
    loaded::Loaded,
    locked,
    person::{MEDICINE, Ours, World, with_person, with_world},
    player::{self, ARMOR_FACTOR, dress},
    read,
    trees::{Theirs, described},
    values::{Raw, Store, THEIRS, Tree as Shown},
    write, zeros,
};

const GROUPS: [Group; 3] = [Group::Stats, Group::Special, Group::PlayerInfo];

/// Actor values that the Pip-Boy shows, or for which it shows something else.
const VALUES: [u32; 20] = [
    0x2c2, 0x2c3, 0x2c4, 0x2c5, 0x2c6, 0x2c7, 0x2c8, 0x2c9, 0x2d4, 0x2d5, 0x2dc, 0x2e1, 0x357, 0x36c, 0x36d, 0x36e,
    0x36f, 0x370, 0x371, 0x2bc,
];

/// Both sides with the same player.
struct Both<'a> {
    game: &'a Game,
    loaded: &'static Loaded,
    player: Address,
    tree: Tree,
    sources: Vec<Box<dyn Source<Ours>>>,
    ours: Ours,
    theirs: Theirs<'a>,
}

/// An event about the things of the player. The player has the number 0 here.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct ListEvent {
    kind: u32,
    owner: u32,
    object: Address,
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, loaded: &'static Loaded, player: Address, random: &mut Random) -> Self {
        let own = dress(player, random, loaded, game);
        let ours = Ours::new(loaded, own);
        let sources: Vec<Box<dyn Source<Ours>>> =
            vec![Box::new(Stats::new(game.settings::<Settings>(0))), Box::<Special>::default(), Box::<Info>::default()];
        Self { game, loaded, player, tree: Tree::default(), sources, ours, theirs: Theirs::new(game) }
    }

    /// Begins with another player.
    fn fill(&mut self, random: &mut Random) {
        with_world(|world| {
            *world = World::some(random, self.loaded);
            for value in VALUES.into_iter().map(FormId).chain(resistances(self.loaded)) {
                world.change_value(value, random);
            }
            for _ in 0..random.below(6) {
                world.add_effect(random, self.loaded);
            }
        });
        /// Where the player has their points for perks.
        const PERK_POINTS: usize = 0xcf1;
        write(self.player, PERK_POINTS, with_world(|world| world.perk_points));
        self.change_clothes(random);
        for source in &mut self.sources {
            source.clear();
            self.tree.clear(self.tree.group(source.group()));
            source.fill(&mut self.tree, &self.ours, false);
        }
        self.theirs.fill(&GROUPS);
    }

    fn change_clothes(&mut self, random: &mut Random) {
        // Of two weapons at once, the game lists each kind twice, and it does not see what is worn from behind another
        // stack. Both are tests of their own.
        loop {
            self.ours.own = dress(self.player, random, self.loaded, self.game);
            if self.weapons() < 2 && !self.hides_worn() {
                break;
            }
        }
        ARMOR_FACTOR.store([0.0_f32, 1.0, 1.35][random.below(3) as usize].to_bits(), Relaxed);
    }

    /// How many kinds of weapons the player holds, without grenades and mines.
    fn weapons(&self) -> usize {
        let is_held =
            |thing: &&Thing<'_>| matches!(thing.object, Item::Weapon(_)) && !(30..=40).contains(&self.ours.icon(thing));
        let worn = self.ours.worn();
        worn.iter().filter(is_held).map(|thing| thing.object.id()).collect::<BTreeSet<_>>().len()
    }

    /// Whether the player wears something of which the first stack is not worn.
    fn hides_worn(&self) -> bool {
        let worn = self.ours.worn();
        let has_first =
            |thing: &Thing<'_>| worn.iter().any(|other| other.stack == 0 && other.object.id() == thing.object.id());
        !worn.iter().all(has_first)
    }

    fn update(&mut self, news: Option<News>) {
        self.ours.news = news.into_iter().collect();
        for source in &mut self.sources {
            source.update(&mut self.tree, &self.ours);
        }
    }

    fn compare(&self, when: &str) {
        for group in GROUPS {
            self.theirs.compare(&self.tree, group, when);
        }
    }

    /// What protects each place of the figure, as text.
    fn places(&self) -> String {
        let group = self.tree.group(Group::PlayerInfo);
        described(&self.tree, self.tree.member(group, Name::new("SlotResists")).unwrap()).join("\n")
    }

    fn take_changes(&mut self) {
        self.theirs.take_changes();
        let _ = self.tree.take_changes();
    }

    /// Lets something happen, tells the game, and gives the news for us.
    fn happen(&mut self, random: &mut Random) -> News {
        match random.below(12) {
            0..3 => self.change_value(random),
            3 | 4 => self.change_things(random),
            5 | 6 => {
                let effect = with_world(|world| world.add_effect(random, self.loaded));
                self.tell_of_effect(effect.address, EffectChange::Began);
                News::Effect(effect.key(), EffectChange::Began)
            }
            7 | 8 => self.change_effect(random),
            9 => self.change_load(random),
            _ => self.change_person(random),
        }
    }

    fn change_value(&self, random: &mut Random) -> News {
        let all: Vec<_> = VALUES.into_iter().map(FormId).chain(resistances(self.loaded)).collect();
        let value = all[random.below(all.len() as u32) as usize];
        with_world(|world| world.change_value(value, random));
        let event = [self.loaded.address(value), self.player];
        self.theirs.tell(Group::Stats, 0x98, 0x1_40c4_0c00, &event);
        self.theirs.tell(Group::Special, 0x98, 0x1_40c3_fc80, &event);
        self.theirs.tell(Group::PlayerInfo, 0x98, 0x1_40c3_beb0, &event);
        News::Value(Link::new(value))
    }

    fn change_things(&mut self, random: &mut Random) -> News {
        const CAPS: FormId = FormId(0xf);
        let forms = &self.loaded.forms;
        let (weapon, armor) = (forms.weapons.iter().next().unwrap().id, forms.armor.iter().next().unwrap().id);
        let id = [CAPS, MEDICINE[0], MEDICINE[1], weapon, armor][random.below(5) as usize];
        let object = self.loaded.address(id);
        // Only some events say that the thing itself is different.
        let way = random.below(4);
        if way != 3 {
            with_world(|world| world.change_load(random));
        }
        if MEDICINE.contains(&id) && way == 0 {
            // It is told that the player takes it while they still have it, and counts one less.
            with_world(|world| world.medicine = world.medicine.map(|count| count + 1));
            self.theirs.tell(Group::Stats, 0xb8, 0x1_40c4_0fa0, &[object, self.player]);
            with_world(|world| world.medicine = world.medicine.map(|count| count - 1));
        }
        with_world(|world| world.change_counts(random));
        match way {
            0 => {
                let event = ListEvent { kind: random.below(3), owner: 0, object };
                self.tell_of_list(&event);
                News::Count(id)
            }
            1 => {
                self.change_clothes(random);
                self.tell_of_list(&ListEvent { kind: 3, owner: 0, object });
                News::Thing(id)
            }
            2 => {
                self.change_clothes(random);
                let item = zeros(0x10);
                write(item, 0, object);
                with_world(|world| world.asked = item);
                self.theirs.tell(Group::Stats, 0xc0, 0x1_40c4_10b0, &[0_u32; 2]);
                self.theirs.tell(Group::PlayerInfo, 0xe0, 0x1_40c3_c6a0, &[0_u32; 2]);
                self.tell_of_medicine();
                News::Thing(id)
            }
            _ => {
                // Nobody puts on or wields anything else.
                let id = if random.below(2) == 0 { weapon } else { armor };
                self.change_clothes(random);
                let instance = [self.loaded.address(id), 0];
                let event = [0, (&raw const instance).addr(), self.player];
                self.theirs.tell(Group::PlayerInfo, 0xa8, 0x1_40c3_c260, &event);
                self.tell_of_medicine();
                News::Thing(id)
            }
        }
    }

    fn tell_of_list(&self, event: &ListEvent) {
        self.theirs.tell(Group::Stats, 0xa0, 0x1_40c4_0c50, event);
        self.theirs.tell(Group::PlayerInfo, 0xa0, 0x1_40c3_c130, event);
        self.tell_of_medicine();
    }

    /// Lets the game count all medicine, as we do with any news of a thing.
    fn tell_of_medicine(&self) {
        for medicine in MEDICINE {
            let event = ListEvent { kind: 1, owner: 0, object: self.loaded.address(medicine) };
            self.theirs.tell(Group::Stats, 0xa0, 0x1_40c4_0c50, &event);
        }
    }

    fn tell_of_effect(&self, effect: Address, change: EffectChange) {
        let status: usize = match change {
            EffectChange::Began => 0,
            EffectChange::Ended => 1,
            EffectChange::Switched => 2,
        };
        self.theirs.tell(Group::Stats, 0xa8, 0x1_40c4_0d20, &[effect, status]);
        self.theirs.tell(Group::PlayerInfo, 0xe8, 0x1_40c3_c740, &[effect, status]);
    }

    /// Ends an effect, or switches it on or off.
    fn change_effect(&self, random: &mut Random) -> News {
        let count = with_world(|world| world.effects.len() as u32);
        if count == 0 {
            return self.change_value(random);
        }
        let place = random.below(count) as usize;
        let (effect, change) = with_world(|world| {
            if random.below(2) == 0 {
                (world.effects.remove(place), EffectChange::Ended)
            } else {
                let effect = &mut world.effects[place];
                effect.is_active = random.below(2) == 0;
                effect.write_flags();
                (*effect, EffectChange::Switched)
            }
        });
        self.tell_of_effect(effect.address, change);
        News::Effect(effect.key(), change)
    }

    fn change_load(&self, random: &mut Random) -> News {
        with_world(|world| world.change_load(random));
        match random.below(3) {
            0 => self.theirs.tell(Group::PlayerInfo, 0xf0, 0x1_40c3_c7f0, &0),
            1 => self.theirs.tell(Group::PlayerInfo, 0xf8, 0x1_40c3_c830, &0),
            _ => {
                let event = ListEvent { kind: 5, owner: 0, object: 0 };
                self.theirs.tell(Group::PlayerInfo, 0xa0, 0x1_40c3_c130, &event);
            }
        }
        News::Load
    }

    fn change_person(&mut self, random: &mut Random) -> News {
        match random.below(4) {
            0 => {
                with_world(|world| world.change_name(random));
                self.theirs.tell(Group::PlayerInfo, 0xd0, 0x1_40c3_c580, &0);
                News::Name
            }
            1 => {
                let level = with_world(|world| {
                    let points = world.perk_points;
                    world.change_points(random);
                    world.perk_points = points;
                    world.level
                });
                self.theirs.tell(Group::PlayerInfo, 0xb0, 0x1_40c3_bd10, &level);
                News::Level
            }
            2 => {
                let points = with_world(|world| {
                    let level = world.level;
                    world.change_points(random);
                    world.level = level;
                    world.perk_points
                });
                self.theirs.tell(Group::PlayerInfo, 0xb8, 0x1_40c3_bde0, &[points, 0xff, 0xff, 0xff]);
                News::PerkPoints
            }
            _ => {
                with_world(|world| world.change_load(random));
                self.change_clothes(random);
                self.theirs.tell(Group::PlayerInfo, 0xc0, 0x1_40c3_c2d0, &0_u64);
                News::PerkEffects
            }
        }
    }

    /// What the game does in each frame: the time goes on, and the HUD looks at the figure.
    fn pass_frame(&self) {
        self.theirs.tell(Group::PlayerInfo, 0xc8, 0x1_40c3_c330, &0);
        if with_world(|world| world.hears_frames) {
            self.theirs.tell(Group::PlayerInfo, 0xd8, 0x1_40c3_c660, &0);
        }
        // The flags, and whether there are any.
        let mut flags = [0_u32, 0, 1];
        call!(self.game, 0x1_40bc_4880, fn(&mut [u32; 3]) -> Address, &mut flags);
        self.theirs.tell(Group::Stats, 0xb0, 0x1_40c4_0e30, &flags);
    }

    /// Hands the groups to a movie on both sides, and compares what these have then.
    fn show(&self, movies: &mut Movies, when: &str) {
        let Movies { ours, info, menu } = movies;
        StatsPage::write(&self.tree, info, ours);
        SpecialPage::write(&self.tree, info, ours);
        InfoPage::write(&self.tree, info, ours);
        for show in [0x1_40b9_e630, 0x1_40b9_dbc0, 0x1_40b9_c1b0] {
            call!(self.game, show, fn(Address), *menu);
        }
        movies.compare(when);
    }
}

/// The movies of both, which last longer than what they show.
pub struct Movies {
    pub ours: Store,
    pub info: Object,
    /// A menu of the game, which has the object of its movie behind the table of functions.
    pub menu: Address,
}

/// What a movie has before the game puts anything into it.
fn new_info(store: &mut Store) -> Object {
    let Value::Object(info) = store.create_object(None) else { unreachable!() };
    for name in ["ActiveEffects", "PerksList", "TotalDamages", "TotalResists", "SlotResists"] {
        let list = store.create_array(&[]);
        store.set_member(&info, name, list);
    }
    let places: Vec<_> = (0..7).map(|_| store.create_object(None)).collect();
    let places = store.create_array(&places);
    Movie::set_member(store, &info, "SPECIALList", places);
    info
}

impl Movies {
    pub fn new() -> Self {
        let mut ours = Store::new();
        let info = new_info(&mut ours);
        let theirs = new_info(&mut locked(&THEIRS));
        let menu = zeros(0x40);
        write(menu, 8, Box::leak(Box::new(Raw::of_object(theirs.number() as usize))) as *mut Raw);
        Self { ours, info, menu }
    }

    /// Compares what the movies have now.
    #[track_caller]
    pub fn compare(&self, when: &str) {
        let ours = self.ours.object(self.info.number());
        let theirs = read::<Raw>(read(self.menu, 8), 0).tree();
        if ours != theirs {
            let (Shown::Object(ours), Shown::Object(theirs)) = (ours, theirs) else { panic!("no objects") };
            for name in ours.keys().chain(theirs.keys()).filter(|name| ours.get(*name) != theirs.get(*name)) {
                println!("{name}\nours   {:?}\ntheirs {:?}", ours.get(name), theirs.get(name));
            }
            panic!("the movies differ {when}");
        }
    }

    /// How many items a list has.
    pub fn count(&self, list: &str) -> usize {
        let Shown::Object(members) = self.ours.object(self.info.number()) else { panic!("no object") };
        let Some(Shown::List(items)) = members.get(list) else { panic!("no list {list}") };
        items.len()
    }
}

/// The actor values that protect from something.
fn resistances(loaded: &'static Loaded) -> impl Iterator<Item = FormId> {
    let all = loaded.forms.actor_values.iter();
    all.filter(|form| form.data.kind == ActorValueKind::Resistance).map(|form| form.id)
}

#[test]
#[ignore = "needs the game"]
fn the_tree_and_the_movie_are_the_same_after_the_same_news() {
    with_person(|loaded, game, player| {
        let random = &mut Random::new(3);
        let mut both = Both::new(game, loaded, player, random);
        let mut seen = Seen::default();
        for series in 0..if std::env::var_os("F4_ALL_NEWS").is_some() { 2_000 } else { 60 } {
            both.fill(random);
            both.compare(&format!("at the start of series {series}"));
            let mut movies = Movies::new();
            for step in 0..40 {
                with_world(|world| world.go_on(random));
                let news = (random.below(8) != 0).then(|| both.happen(random));
                both.pass_frame();
                both.update(news);
                let when = format!("after {news:?} in step {step} of series {series}");
                both.compare(&when);
                if random.below(3) == 0 {
                    both.show(&mut movies, &when);
                    seen.look(&movies);
                    both.take_changes();
                    both.compare(&format!("when shown, {when}"));
                }
            }
        }
        seen.check();
    });
}

/// What was shown at least once, so that the test does not pass because nothing happens.
#[derive(Debug, Default)]
struct Seen {
    effects: usize,
    own_names: usize,
    in_percent: usize,
    without_duration: usize,
    /// All flags of the figure together.
    flags: [u32; 2],
    /// How many kinds of damage there were: one for fists, and all for weapons.
    kinds_of_damage: BTreeSet<usize>,
    /// Kinds of resistance, which are fewer without some of them.
    kinds_of_resistance: BTreeSet<usize>,
    healing: bool,
}

impl Seen {
    fn look(&mut self, movies: &Movies) {
        let Shown::Object(members) = movies.ours.object(movies.info.number()) else { panic!("no object") };
        let effects = format!("{:?}", members["ActiveEffects"]);
        let count = |what: &str| effects.matches(what).count();
        self.effects += count("showAsPercent");
        self.own_names += count("usesCustomDesc");
        self.in_percent += count("\"showAsPercent\": Bool(true)");
        self.without_duration += count("showAsPercent") - count("duration");
        for (all, name) in self.flags.iter_mut().zip(["BodyFlags", "HeadFlags"]) {
            let Shown::Unsigned(flags) = members[name] else { panic!("{name} are no flags") };
            *all |= flags;
        }
        self.kinds_of_damage.insert(movies.count("TotalDamages"));
        self.kinds_of_resistance.insert(movies.count("TotalResists"));
        self.healing |= matches!(members["CurrentHPGain"], Shown::Number(gain) if gain > 0.001);
    }

    fn check(&self) {
        println!("{self:?}");
        let counts = [self.effects, self.own_names, self.in_percent, self.without_duration];
        assert!(counts.iter().all(|count| *count > 20) && self.healing, "{self:?}");
        assert_eq!(self.flags, [0b1111, 0b1_1111]);
        assert!(self.kinds_of_damage.iter().eq(&[1, 6]), "{self:?}");
        assert!(self.kinds_of_resistance.len() > 2, "{self:?}");
    }
}

#[test]
#[ignore = "needs the game"]
fn radiation_is_the_same_part_of_what_kills() {
    const RADIATION: FormId = FormId(0x2e1);
    with_person(|loaded, game, player| {
        let ours = Ours::new(loaded, dress(player, &mut Random::new(1), loaded, game));
        for rads in [0.0, -1.0, 0.1, 333.0, 999.9, 1_000.0, 1e9, f32::INFINITY] {
            with_world(|world| world.values.insert(RADIATION, rads));
            let theirs = call!(game, 0x1_40bc_4c00, fn() -> f32);
            // The usual setting of `fLethalRads`.
            assert_eq!(radiation_share(&ours, 1_000.0).to_bits(), theirs.to_bits(), "{rads}");
        }
    });
}

/// Ours shows what is worn. The game only looks whether the first stack of a form is.
#[test]
#[ignore = "needs the game"]
fn what_is_worn_counts_from_behind_another_stack() {
    with_person(|loaded, game, player| {
        let random = &mut Random::new(5);
        let mut both = Both::new(game, loaded, player, random);
        both.fill(random);
        let armor = loaded.forms.armor.iter().find(|armor| armor.data.rating > 20 && armor.data.body_parts == 1 << 11);
        let armor = armor.expect("something for the chest");
        ARMOR_FACTOR.store(1.0_f32.to_bits(), Relaxed);
        for is_first in [true, false] {
            let mut own = player::Both::new(game);
            for is_worn in [is_first, !is_first] {
                let marks = Marks::from_bits_retain(u16::from(is_worn));
                // Another health keeps the stacks apart.
                let mut particulars = Particulars::default();
                particulars.item.set_health(if is_worn { 1.5 } else { 1.0 });
                own.add(armor.id, Stack { count: 1, marks, particulars }, loaded, game);
            }
            write(player, 0xf8, own.theirs);
            both.ours.own = own;
            both.tell_of_list(&ListEvent { kind: 3, owner: 0, object: loaded.address(armor.id) });
            both.update(Some(News::Thing(armor.id)));
            let (ours, theirs) = (both.places(), both.theirs.places());
            assert!(ours.contains("value:"), "{ours}");
            assert_eq!(theirs.contains("value:"), is_first, "{theirs}");
            assert!(!is_first || ours == theirs, "{ours}\n{theirs}");
        }
    });
}

/// None of the owner's resistances is without a picture, so that the big test never has one.
#[test]
#[ignore = "needs the game"]
fn what_has_no_picture_has_the_same_number() {
    with_person(|loaded, game, _| {
        let mut without = 0;
        for form in loaded.forms.actor_values.iter() {
            let theirs = call!(game, 0x1_40af_15e0, fn(Address) -> u32, loaded.address(form.id));
            // `info::picture_of` has a test of its own for this number.
            assert_eq!(Kind::of_resistance(form.id).map_or(u32::MAX, |kind| kind as u32), theirs, "{}", form.id);
            without += usize::from(theirs == u32::MAX);
        }
        assert!(without > 100, "only {without}");
    });
}

/// Ours adds up what several weapons do, and the game lists the kinds again for each, where only the first has numbers.
#[test]
#[ignore = "needs the game"]
fn two_weapons_are_listed_once() {
    with_person(|loaded, game, player| {
        let random = &mut Random::new(12);
        let mut both = Both::new(game, loaded, player, random);
        let mut compared = 0;
        while compared < 20 {
            both.fill(random);
            both.ours.own = dress(player, random, loaded, game);
            if both.weapons() != 2 || both.hides_worn() {
                continue;
            }
            // The player's strength decides about weapons.
            let strength = FormId(0x2c2);
            let event = [loaded.address(strength), player];
            both.theirs.tell(Group::PlayerInfo, 0x98, 0x1_40c3_beb0, &event);
            both.update(Some(News::Value(Link::new(strength))));
            let mut movies = Movies::new();
            InfoPage::write(&both.tree, &movies.info, &mut movies.ours);
            call!(game, 0x1_40b9_c1b0, fn(Address), movies.menu);

            let amounts = |list: Shown| -> Vec<(u32, f64)> {
                let Shown::Object(mut members) = list else { panic!("no object") };
                let Some(Shown::List(items)) = members.remove("TotalDamages") else { panic!("no list") };
                let amount = |item: &Shown| {
                    let Shown::Object(item) = item else { panic!("no object") };
                    let (Shown::Unsigned(kind), Shown::Number(value)) = (&item["type"], &item["value"]) else {
                        panic!("{item:?}")
                    };
                    (*kind, *value)
                };
                items.iter().map(amount).collect()
            };
            let ours = amounts(movies.ours.object(movies.info.number()));
            let theirs = amounts(read::<Raw>(read(movies.menu, 8), 0).tree());
            assert_eq!((ours.len(), theirs.len()), (6, 12));
            for (kind, value) in ours {
                let sum: f64 = theirs.iter().filter(|(other, _)| *other == kind).map(|(_, value)| value).sum();
                // The game adds up numbers of four bytes, in another order.
                assert!((sum - value).abs() <= value.abs() * 1e-6, "{kind}: {value}, in the game {sum}");
            }
            compared += 1;
        }
    });
}
