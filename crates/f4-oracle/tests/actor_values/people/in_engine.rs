//! People who came into the world of the port have the values that an actor of the game has with their records.

use std::sync::Arc;

use f4_ai::values::{Known, Layer};
use f4_core::formulas::body::Derived;
use f4_forms::{Form, FormId, FormType, Forms, Link, actor_value::ActorValue, person::PersonStats};
use f4_gameplay::Engine;
use f4_oracle::{game::game, numbers::same};
use f4_world::Reference;

use super::follow_values;
use crate::{
    actor::{self, Made, world},
    changes::Infos,
    plugins::{self, PLUGINS},
};
use f4_formats::plugin::Tag;
use f4_forms::person::Person;

/// Whether a plugin has left a value of the game as it is. The game in this test knows no others.
fn is_as_built_in(value: Link<ActorValue>, built_in: &Forms) -> bool {
    let of = |forms: &Forms| forms.get(value).map(|Form { data, .. }| (data.flags, data.default.to_bits(), data.kind));
    of(&PLUGINS.forms) == of(built_in)
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_come_with_their_values() {
    /// How many people are looked at, unless `F4_ALL_PEOPLE` is set.
    const SAMPLE: usize = 300;
    const RACE: usize = 0x1b8;
    const CLASS: usize = 0x240;
    const BASE: usize = 0xe0;

    let mut game = game();
    actor::prepare(&mut game);
    let infos = Infos::new(&game);
    let built_in = Forms::default();
    // Both have the settings that the plugins want.
    game.set_settings::<Derived>(PLUGINS.forms.settings.group());
    world().armor_rating = 0.0;

    let mut engine = Engine { forms: Arc::clone(&PLUGINS.forms), ..Engine::default() };
    engine.begin_with_people(1);
    let people = plugins::links(&PLUGINS.forms.people);
    let own = people.iter().filter(|&&person| {
        // Those who are as their own record says. Others are compared where templates are.
        let stats = PLUGINS.forms.get(person).unwrap().data.stats;
        stats.from_templates == 0 && person.id != FormId(7)
    });
    let own: Vec<_> = own.copied().collect();
    let step = if std::env::var_os("F4_ALL_PEOPLE").is_some() { 1 } else { own.len() / SAMPLE };
    // The stand-in for perks answers something else for these two than nobody's perks do.
    let asks_perks = [Known::RadHealthMax, Known::FatigueActionPointsMax].map(Known::link);
    let values = infos.all().filter(|value| is_as_built_in(*value, &built_in) && !asks_perks.contains(value));
    let values: Vec<_> = values.collect();
    assert!(values.len() > 50, "{}", values.len());

    let mut compared = 0;
    for (place, &person) in own.iter().step_by(step).enumerate() {
        let record = &PLUGINS.forms.get(person).unwrap().data;
        let forms =
            [(Tag(*b"RACE"), record.race.map(|race| race.id)), (Tag(*b"CLAS"), record.class.map(|class| class.id))];
        let [Some(race), Some(class)] = forms.map(|(tag, id)| plugins::form(&game, tag, id?)) else { continue };
        let there = plugins::form(&game, Person::TAG, person.id).unwrap();
        for list in [race + 0xa8, class + 0x58, there + 0x1a0] {
            follow_values(&infos, list);
        }

        let mut reference = Reference::actor(FormId(0xff00_0000 + place as u32));
        reference.base = person.id.link();
        let key = engine.references.add(reference).unwrap();
        engine.let_come(&[key]);
        let who = engine.references.actor(key).unwrap();
        let level = engine.level(who).unwrap();
        world().state.level = level;
        world().state.is_player = false;
        let made = Made::new(&game);
        made.set_state(&game, &world().state);
        // SAFETY: the places of the race and the class of a person, and of the base of an actor.
        unsafe {
            *((there + RACE) as *mut usize) = race;
            *((there + CLASS) as *mut usize) = class;
            *((made.actor + BASE) as *mut usize) = there;
        }
        // The game would work out these two when it has read a person, which it has not done here.
        let is_automatic = record.stats.flags & PersonStats::HAS_AUTOMATIC_STATS != 0;
        let is_pool = |value| [Known::Health, Known::ActionPoints].map(Known::link).contains(&value);
        for &value in values.iter().filter(|&&value| !(is_automatic && is_pool(value))) {
            let by = -((value.id.0 % 5) as f32);
            engine.change_value(who, Layer::Permanent, value, by, None).unwrap();
            // SAFETY: the signatures of `ModActorValue` and `GetActorValue`.
            let theirs = unsafe {
                let info = infos.of(value);
                let change: unsafe extern "win64" fn(usize, u32, usize, f32, usize) = game.function(0x140df7140);
                change(made.actor, Layer::Permanent as u32, info, by, 0);
                game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x140df6c50)(made.actor + 0x58, info)
            };
            let ours = engine.value(who, value).unwrap();
            assert!(same(ours, theirs), "{person:?}, {value:?}: {ours} here, {theirs} in the game");
        }
        compared += 1;
        engine.forget_person(key);
        engine.references.remove(key).unwrap();
    }
    println!("{compared} of {} people, {} values", own.len(), values.len());
    assert!(compared > SAMPLE / 2, "only {compared}");
}
