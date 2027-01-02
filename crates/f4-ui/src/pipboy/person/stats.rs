//! Limbs, medicine, and what works on the player.

use std::sync::Arc;

use f4_core::{name::Name, settings};
use f4_forms::{FormId, Link, perk::Perk};

use super::{
    Care, Medicine, News, Person,
    ailments::Ailments,
    effects::{self, Effects},
    shown, value,
};
use crate::{
    menu::Reach,
    movie::{Movie, Object, Value},
    pipboy::{
        data::{Entry, Group, Source, Tree},
        menu::{Host, Part, Request},
    },
};

settings! {
    /// Settings for what the figure shows.
    pub struct Settings {
        /// Radiation that kills.
        lethal_rads: f32 = Game("fLethalRads", 1000.0),
    }
}

/// The limbs, by the names of their condition in the tree and in the movie, in the order of the tree.
const LIMBS: [(&str, FormId); 6] = [
    ("HeadCondition", value::HEAD),
    ("TorsoCondition", value::TORSO),
    ("LArmCondition", value::LEFT_ARM),
    ("RArmCondition", value::RIGHT_ARM),
    ("LLegCondition", value::LEFT_LEG),
    ("RLegCondition", value::RIGHT_LEG),
];

/// The names of the counts of each kind of medicine.
const MEDICINE: [(&str, Medicine); 2] = [("StimpakCount", Medicine::Stimpak), ("RadawayCount", Medicine::RadAway)];

/// Fills [`Group::Stats`].
#[derive(Debug)]
pub struct Stats {
    settings: Settings,
    /// What the tree has, while a game runs.
    entries: Option<Entries>,
}

#[derive(Debug)]
struct Entries {
    limbs: [Entry; LIMBS.len()],
    body_flags: Entry,
    head_flags: Entry,
    medicine: [Entry; MEDICINE.len()],
    effects: Effects,
}

impl Stats {
    /// Nothing is known of the player yet.
    pub fn new(settings: Settings) -> Self {
        Self { settings, entries: None }
    }
}

impl<E: Person> Source<E> for Stats {
    fn group(&self) -> Group {
        Group::Stats
    }

    fn fill(&mut self, tree: &mut Tree, person: &E, _: bool) {
        let stats = tree.group(Group::Stats);
        let limbs = LIMBS.map(|(name, limb)| tree.insert(stats, Name::new(name), person.value(Link::new(limb))));
        let ailments = Ailments::of(person, self.settings.lethal_rads);
        self.entries = Some(Entries {
            limbs,
            body_flags: tree.insert(stats, Name::new("BodyFlags"), ailments.body),
            head_flags: tree.insert(stats, Name::new("HeadFlags"), ailments.head),
            medicine: MEDICINE.map(|(name, medicine)| tree.insert(stats, Name::new(name), person.count(medicine))),
            effects: Effects::new(tree, stats, person),
        });
    }

    fn update(&mut self, tree: &mut Tree, person: &E) {
        let Some(entries) = &mut self.entries else { return };
        for news in person.news() {
            match *news {
                News::Value(changed) => {
                    for (entry, (_, limb)) in entries.limbs.into_iter().zip(LIMBS) {
                        if limb == changed.id {
                            tree.set(entry, person.value(changed));
                        }
                    }
                }
                News::Count(_) | News::Thing(_) => {
                    for (entry, (_, medicine)) in entries.medicine.into_iter().zip(MEDICINE) {
                        tree.set(entry, person.count(medicine));
                    }
                }
                News::Effect(key, change) => entries.effects.change(tree, key, change, person),
                News::Load | News::Name | News::Level | News::PerkPoints | News::Rank(_) | News::PerkEffects => {}
            }
        }
        // Much of this changes without news, such as the conditions of effects.
        let ailments = Ailments::of(person, self.settings.lethal_rads);
        tree.set(entries.body_flags, ailments.body);
        tree.set(entries.head_flags, ailments.head);
    }

    fn clear(&mut self) {
        self.entries = None;
    }
}

/// Hands [`Group::Stats`] to the movie, and does what the buttons of the page are for.
#[derive(Clone, Copy, Debug, Default)]
pub struct StatsPage;

impl StatsPage {
    /// Changes the members of `info` that are about this group.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        let stats = tree.group(Group::Stats);
        let names = MEDICINE.iter().map(|(name, _)| *name).chain(LIMBS.iter().map(|(name, _)| *name));
        for name in names.chain(["HeadFlags", "BodyFlags"]) {
            movie.set_member(info, name, shown(tree, tree.member(stats, Name::new(name))));
        }
        effects::show(tree, stats, info, movie);
    }
}

impl<E: Host + Person + Care> Part<E> for StatsPage {
    fn group(&self) -> Group {
        Group::Stats
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }

    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let engine = &mut *reach.engine;
        match function {
            "UseStimpak" if engine.count(Medicine::Stimpak) == 0 => {
                engine.request(Request::Sound(Arc::from("UIMenuCancel")));
            }
            "UseStimpak" => engine.take(Medicine::Stimpak),
            // Nothing is heard if there is none.
            "UseRadaway" => engine.take(Medicine::RadAway),
            "PlayPerkSound" => {
                let perk = Link::<Perk>::new(FormId(arguments.first().map_or(0, Value::unsigned)));
                let sound = engine.forms().get(perk).and_then(|perk| perk.data.sound);
                engine.stop_perk_sound();
                if let Some(sound) = sound {
                    engine.play_perk_sound(sound);
                }
            }
            "StopPerkSound" => engine.stop_perk_sound(),
            _ => {}
        }
        Value::Undefined
    }
}
