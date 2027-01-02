//! Values of people of the owner's plugins, with their races, classes and perks.

use std::{collections::BTreeSet, ffi::c_void};

use f4_ai::{
    perks::Place,
    values::{Owner, Records, Rules, State, Traits, Values},
};
use f4_formats::plugin::Tag;
use f4_forms::{FormType, Forms, Link, actor_value::ActorValue, person::Person};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};

use crate::{
    actor::{self, Made, World, world},
    changes::{Infos, tuning},
    plugins::{self, PLUGINS},
};

mod in_engine;

/// Somebody with real records in a made-up world.
struct Somebody<'a> {
    world: World,
    records: Records<'a>,
}

impl Owner for Somebody<'_> {
    fn state(&self) -> State {
        self.world.state
    }

    fn recorded(&self, value: Link<ActorValue>, traits: Traits) -> f32 {
        self.records.value(value, traits)
    }

    fn of_race(&self, value: Link<ActorValue>) -> f32 {
        self.world.of_race(value)
    }

    fn armor_rating(&self) -> f32 {
        self.world.armor_rating
    }

    fn ask_perks(&self, place: Place, number: f32) -> f32 {
        self.world.perks(place, number)
    }

    fn can_change(&self, _: Link<ActorValue>) -> bool {
        true
    }
}

/// The actor values that are used here: those that the game itself defines. A plugin gives some other names and
/// defaults, which must not get into the game's own, as other tests use them too.
fn built_in() -> Forms {
    Forms::default()
}

/// Follows the links of the values that a form of the game has, which are still numbers.
fn follow_values(infos: &Infos, sheet: usize) {
    const LIST: usize = 0x8;
    // SAFETY: a `BGSPropertySheet` has a pointer to an array of pairs there, each with a form and a number.
    unsafe {
        let list = *((sheet + LIST) as *const usize);
        if list == 0 {
            return;
        }
        let count = *((list + 0x10) as *const u32) as usize;
        let pairs = *(list as *const *mut [usize; 2]);
        for index in 0..count {
            let pair = &mut *pairs.add(index);
            if let Some(info) = infos.by_number(pair[0]) {
                pair[0] = info;
            }
        }
    }
}

/// Compares somebody, and says whether both sides know all of their records.
fn compare(game: &Game, infos: &Infos, rules: &Rules<'_>, link: Link<Person>, is_player: bool) -> bool {
    const PROPERTIES: [usize; 2] = [0xa8, 0x58];
    const RACE: usize = 0x1b8;
    const CLASS: usize = 0x240;

    let person = &PLUGINS.forms.get(link).unwrap().data;
    let race = person.race.and_then(|race| Some((PLUGINS.forms.get(race)?, race.id)));
    let class = person.class.and_then(|class| Some((PLUGINS.forms.get(class)?, class.id)));
    let (Some((race, race_id)), Some((class, class_id))) = (race, class) else { return false };
    let forms = [(Tag(*b"RACE"), race_id), (Tag(*b"CLAS"), class_id), (Person::TAG, link.id)]
        .map(|(tag, id)| plugins::form(game, tag, id));
    let [Some(race_there), Some(class_there), Some(there)] = forms else { return false };
    for (form, place) in [race_there, class_there].into_iter().zip(PROPERTIES) {
        follow_values(infos, form + place);
    }
    follow_values(infos, there + 0x1a0);

    let made = Made::new(game);
    world().state.is_player = is_player;
    made.set_state(game, &world().state);
    // SAFETY: the places of the race and the class of a person, and of the base of an actor.
    unsafe {
        *((there + RACE) as *mut usize) = race_there;
        *((there + CLASS) as *mut usize) = class_there;
        *((made.actor + 0xe0) as *mut usize) = there;
    }

    let somebody = Somebody {
        world: world().clone(),
        records: Records { person, race: Some(&race.data), class: Some(&class.data) },
    };
    let (mut values, mut consequences) = (Values::default(), Vec::new());
    let mut ours = rules.values(&mut values, &somebody, &mut consequences);
    for value in infos.all() {
        // SAFETY: the signatures of `GetActorValue` and `GetPermanentActorValue`.
        let original = unsafe {
            let info = infos.of(value);
            [0x140df6c50, 0x140df6dd0].map(|address| {
                game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(address)(made.actor + 0x58, info)
            })
        };
        let ours = [ours.now(value), ours.permanent(value)];
        for (ours, original) in ours.into_iter().zip(original) {
            assert!(same(ours, original), "{link:?}, {value:?}: {ours} here, {original} in the game");
        }
    }
    true
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_have_their_values() {
    /// How many people are looked at, unless `F4_ALL_PEOPLE` is set.
    const SAMPLE: usize = 400;

    /// What forgets the animations that a race had before, and what gives it those of another. The game has no list of
    /// them here.
    const ANIMATIONS: [usize; 2] = [0x1_4003_0600, 0x1_4003_0420];
    extern "win64" fn nothing() -> bool {
        false
    }

    let mut game = game();
    actor::prepare(&mut game);
    for address in ANIMATIONS {
        // SAFETY: the stand-in looks at no argument, and only the second original gives something back.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    world().state.level = 12;
    world().armor_rating = 30.0;
    let infos = Infos::new(&game);
    let forms = built_in();
    let rules = Rules::new(&forms, tuning(&game, 1));
    let people = plugins::links(&PLUGINS.forms.people);
    let step = if std::env::var_os("F4_ALL_PEOPLE").is_some() { 1 } else { people.len() / SAMPLE };
    let mut kinds = BTreeSet::new();
    let mut compared = 0;
    for &person in people.iter().step_by(step) {
        for is_player in [false, true] {
            compared += usize::from(compare(&game, &infos, &rules, person, is_player));
        }
        let person = &PLUGINS.forms.get(person).unwrap().data;
        kinds.insert((person.stats.flags & (1 << 4) != 0, person.behavior.aggression, person.properties.0.is_empty()));
    }
    println!("{compared} of {} compared, {} kinds", people.len() * 2, kinds.len());
    assert!(compared > SAMPLE, "only {compared}");
    assert!(kinds.len() > 5, "{kinds:?}");
}
