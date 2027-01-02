//! What can be tested without the game. `using_things` in `f4-oracle` compares everything with it.

use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Any, FormId, Forms, Link,
    condition::Conditions,
    keyword::Keyword,
    load_order::{Plugin, Slot},
    placed::ActivateParents,
};
use f4_world::{ActorKey, Reference, ReferenceKey, References, events::Event, lock::Difficulty};

use super::{Activation, CellBehind, Labels, Outcome, Player, Request, Surroundings, Use, User, Uses};
use crate::furnishings::opening::Movement;

/// A world in which nobody has anything, and nothing is special.
struct Nothing;

impl Surroundings for Nothing {
    fn user(&self, _: ActorKey) -> User {
        User::default()
    }
    fn name(&self, _: ReferenceKey) -> String {
        "Lever".to_owned()
    }
    fn owner_name(&self, _: ReferenceKey) -> Option<String> {
        None
    }
    fn base_has_keyword(&self, _: FormId, _: Link<Keyword>) -> bool {
        false
    }
    fn has_keyword(&self, _: ReferenceKey, _: Link<Keyword>) -> bool {
        false
    }
    fn body_of(&self, _: ReferenceKey) -> Option<ReferenceKey> {
        None
    }
    fn is_empty(&self, _: ReferenceKey) -> bool {
        false
    }
    fn has_dropped_something(&self, _: ReferenceKey) -> bool {
        false
    }
    fn has_item(&self, _: ActorKey, _: Link<Any>) -> bool {
        false
    }
    fn may_use(&self, _: ActorKey, _: ReferenceKey, _: bool) -> bool {
        true
    }
    fn can_pass_lock(&self, _: ActorKey, _: ReferenceKey, _: bool, _: bool) -> bool {
        false
    }
    fn is_seen(&self, _: ActorKey) -> bool {
        false
    }
    fn cell_behind(&self, _: ReferenceKey) -> Option<CellBehind> {
        None
    }
    fn place_behind(&self, _: ReferenceKey) -> String {
        String::new()
    }
    fn level(&self, _: Option<ReferenceKey>) -> u16 {
        1
    }
    fn can_pick(&self, _: Difficulty) -> bool {
        false
    }
    fn can_hack(&self, _: Difficulty) -> bool {
        false
    }
    fn is_locked_out(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_in_reach(&self, _: ReferenceKey) -> bool {
        true
    }
    fn can_be_taken_from_here(&self, _: ReferenceKey) -> bool {
        true
    }
    fn is_furniture(&self, _: ReferenceKey) -> bool {
        false
    }
    fn has_free_place(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_used_by_others(&self, _: ReferenceKey, _: ActorKey) -> bool {
        false
    }
    fn knows_how_to_use(&self, _: ActorKey, _: ReferenceKey) -> bool {
        false
    }
    fn is_upright(&self, _: ReferenceKey) -> bool {
        true
    }
    fn conditions_hold(&self, _: &Conditions, _: ActorKey, _: ReferenceKey) -> bool {
        true
    }
    fn has_something_to_modify(&self, _: ReferenceKey) -> bool {
        false
    }
    fn will_be_featured(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_radio_on(&self, _: ReferenceKey) -> bool {
        false
    }
    fn can_address(&self, _: ReferenceKey) -> bool {
        false
    }
    fn harvest_count(&self, _: ActorKey, _: Link<Any>) -> f32 {
        1.0
    }
    fn movement(&self, _: ReferenceKey) -> Option<Movement> {
        None
    }
}

const LEVER: FormId = FormId(0x800);

/// The player with two levers.
struct Scene {
    forms: Forms,
    references: References,
    uses: Uses,
    player: ActorKey,
    levers: [ReferenceKey; 2],
}

impl Scene {
    fn new() -> Self {
        let header = |tag: &[u8; 4], id: FormId| {
            let numbers = [0, 0, id.0, 0, 131_u32].into_iter().flat_map(u32::to_le_bytes);
            tag.iter().copied().chain(numbers).collect::<Vec<u8>>()
        };
        let plugin = Plugin {
            name: "made up.esm".to_owned(),
            header: Header::default(),
            slot: Slot::Normal(0),
            masters: vec![],
        };
        let mut forms = Forms::default();
        let data = [header(b"TES4", FormId(0)), header(b"ACTI", LEVER)].concat();
        forms.load(&plugin, &data, None).unwrap();
        assert_eq!(forms.type_of(LEVER), Some(Tag(*b"ACTI")));

        let mut references = References::default();
        let player = references.add(Reference::actor(FormId(0x14))).unwrap();
        let player = references.actor(player).unwrap();
        let levers = [0x900, 0x901].map(|id| {
            let mut lever = Reference::object(FormId(id));
            lever.base = Some(Link::new(LEVER));
            lever.actions = super::USE_DEFAULT;
            references.add(lever).unwrap()
        });
        Self { forms, references, uses: Uses::default(), player, levers }
    }

    /// Lets a lever be used `delay` seconds after another.
    fn join(&mut self, child: usize, parent: usize, delay: f32) {
        let [child, parent] = [child, parent].map(|lever| self.levers[lever]);
        let id = |key| self.references.get(key).unwrap().id();
        let record = ActivateParents { flags: 0, parents: vec![(Some(Link::new(id(parent))), delay)] };
        self.uses.parents.add(child, id(child), &record);
    }

    /// The levers that are used, in this order.
    fn used(&mut self, act: impl FnOnce(&mut Activation<'_, Nothing>)) -> Vec<FormId> {
        let mut requests = Vec::new();
        act(&mut Activation {
            forms: &self.forms,
            references: &mut self.references,
            uses: &mut self.uses,
            surroundings: &Nothing,
            player: Player {
                key: self.player,
                cannot_use_anything: false,
                is_child: false,
                commanded: None,
                is_choosing_target: false,
                is_sentenced: false,
                is_escaping: false,
                can_pass_time: true,
                is_asleep: false,
                is_made_to_use: false,
                greeting_pause: 0.0,
            },
            labels: Labels::default(),
            lock_levels: Default::default(),
            terminals: Default::default(),
            requests: &mut requests,
        });
        let used = requests.iter().filter_map(|request| match request {
            Request::Tell(Event::Activated { thing, .. }) => Some(*thing),
            _ => None,
        });
        used.collect()
    }
}

#[test]
fn what_belongs_to_a_lever_is_used_with_it() {
    let mut scene = Scene::new();
    scene.join(1, 0, 0.0);
    let (player, lever) = (scene.player, scene.levers[0]);
    let used = scene.used(|rules| assert_eq!(rules.activate(lever, &Use::by(player.into())), Outcome::Done));
    assert_eq!(used, [0x900, 0x901].map(FormId));
}

#[test]
fn what_has_to_wait_comes_once() {
    let mut scene = Scene::new();
    scene.join(1, 0, 1.0);
    let (player, lever) = (scene.player, scene.levers[0]);
    assert_eq!(scene.used(|rules| _ = rules.activate(lever, &Use::by(player.into()))), [FormId(0x900)]);
    assert_eq!(scene.used(|rules| rules.update(0.5)), []);
    assert_eq!(scene.used(|rules| rules.update(0.5)), [FormId(0x901)]);
    assert_eq!(scene.used(|rules| rules.update(0.5)), []);
}

/// In the original, this never ends.
#[test]
fn levers_that_use_each_other_come_to_an_end() {
    let mut scene = Scene::new();
    scene.join(1, 0, 0.0);
    scene.join(0, 1, 0.0);
    let (player, lever) = (scene.player, scene.levers[0]);
    let used = scene.used(|rules| _ = rules.activate(lever, &Use::by(player.into())));
    assert_eq!(used.len(), Activation::<Nothing>::LONGEST_CHAIN as usize + 1);
}

#[test]
fn nobody_hears_of_what_is_ignored() {
    let mut scene = Scene::new();
    let (player, lever) = (scene.player, scene.levers[0]);
    scene.uses.limits.insert(lever, Uses::IS_IGNORED);
    let used = scene.used(|rules| assert_eq!(rules.activate(lever, &Use::by(player.into())), Outcome::Refused));
    assert_eq!(used, []);
}
