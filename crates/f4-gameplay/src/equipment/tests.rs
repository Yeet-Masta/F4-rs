//! Tests with made-up things, which need no game. `f4-oracle` compares the same functions with the game.

use f4_forms::{
    FormId, Forms, Link, actor_value::ActorValue, combat::EquipSlot, instance::Assembly, magic::Enchantment,
};

use f4_world::ownership::Who;

use super::{
    Body, Deed, Dressing, Gear, InUse, Message, Place, PutOn, SlotKinds, SpecialForms, TakeOff, Toggle, Waiting,
    Wearer,
    choosing::Judge,
    figures::is_overloaded,
    letting_go::{Giving, Leaving, can_pick_up},
};
use crate::inventory::{
    Inventory, Particulars, Stack,
    made_up::{Always, field, load},
    moving::{Event, Exchange, Holder, HolderKind, PLAYER},
};

const RIGHT: FormId = FormId(0x801);
const LEFT: FormId = FormId(0x802);
const BOTH: FormId = FormId(0x803);
const PISTOL: FormId = FormId(0x804);
const RIFLE: FormId = FormId(0x805);
const KNIFE: FormId = FormId(0x806);
const BULLETS: FormId = FormId(0x807);
const COAT: FormId = FormId(0x808);
const PEOPLE: FormId = FormId(0x809);
/// Junk for 45 and for 46 caps.
const CHEAP: FormId = FormId(0x80b);
const DEAR: FormId = FormId(0x80c);
/// A slot for one hand or the other, and a dagger for it.
const EITHER: FormId = FormId(0x80d);
const DAGGER: FormId = FormId(0x80e);
/// A weapon for cells, and the cells.
const LASER: FormId = FormId(0x80f);
const CELLS: FormId = FormId(0x810);
/// Bullets that no player can have.
const DUDS: FormId = FormId(0x80a);

/// A pistol for the right hand, a knife for the left one, a rifle for both, bullets for the rifle, and a coat.
fn forms() -> Forms {
    let links = |links: &[FormId]| links.iter().flat_map(|link| link.0.to_le_bytes()).collect::<Vec<_>>();
    let slot = |slot| field(b"ETYP", &links(&[slot]));
    let bone = |slot, bone: &[u8]| [field(b"QNAM", &links(&[slot])), field(b"ZNAM", bone)].concat();
    let price = |caps: i32| field(b"DATA", &[caps.to_le_bytes(), [0; 4]].concat());
    let all_parents = field(b"DATA", &1_u32.to_le_bytes());
    let hands = [bone(RIGHT, b"Weapon\0"), bone(LEFT, b"Shield\0")].concat();
    // What it shoots, the flags, the damage and the health.
    let duds = [0_u32, 1 << 1, 0, 0].map(u32::to_le_bytes);
    let cells = [0_u32, 0, 0, 100].map(u32::to_le_bytes);
    load(&[
        (b"EQUP", RIGHT, Vec::new()),
        (b"EQUP", LEFT, Vec::new()),
        (b"EQUP", BOTH, [field(b"PNAM", &links(&[RIGHT, LEFT])), all_parents].concat()),
        (b"WEAP", PISTOL, slot(RIGHT)),
        (b"WEAP", RIFLE, slot(BOTH)),
        (b"WEAP", KNIFE, slot(LEFT)),
        (b"AMMO", BULLETS, Vec::new()),
        (b"AMMO", DUDS, field(b"DNAM", duds.as_flattened())),
        (b"ARMO", COAT, field(b"BOD2", &1_u32.to_le_bytes())),
        (b"RACE", PEOPLE, hands),
        (b"MISC", CHEAP, price(45)),
        (b"EQUP", EITHER, field(b"PNAM", &links(&[RIGHT, LEFT]))),
        (b"WEAP", DAGGER, slot(EITHER)),
        (b"WEAP", LASER, [slot(RIGHT), field(b"DNAM", &links(&[CELLS]))].concat()),
        (b"AMMO", CELLS, field(b"DNAM", cells.as_flattened())),
        (b"MISC", DEAR, price(46)),
    ])
}

/// Nothing is wrong with them, and they attack with what is at this place.
#[derive(Default)]
struct Healthy {
    attacks_with: Option<Place>,
}

impl Body for Healthy {
    fn is_crippled(&self, _: Link<ActorValue>) -> bool {
        false
    }

    fn is_attacking(&self, place: Place) -> bool {
        self.attacks_with == Some(place)
    }

    fn is_starting_attack(&self, place: Place) -> bool {
        self.is_attacking(place)
    }

    fn rounds(&self, _: Place) -> u32 {
        7
    }

    fn can_wear_magic(&self, _: Link<Enchantment>) -> bool {
        true
    }

    fn uses_with_animation(&mut self, _: FormId) -> bool {
        false
    }

    fn consumes(&mut self, _: FormId, _: usize) -> bool {
        true
    }
}

/// Likes weapons with higher numbers better.
struct ByNumber;

impl Judge for ByNumber {
    fn damage_per_second(&self, weapon: FormId, _: Option<&Assembly>) -> f32 {
        weapon.0 as f32
    }

    fn has_animations(&self, _: FormId, _: Option<&Assembly>) -> bool {
        true
    }
}

/// Somebody with one of each of these things.
struct Person {
    forms: Forms,
    holder: Holder,
    gear: Gear,
    inventory: Inventory,
    body: Healthy,
    can_wait: bool,
    deeds: Vec<Deed>,
    events: Vec<Event>,
}

impl Person {
    fn with(id: FormId, things: &[FormId]) -> Self {
        let forms = forms();
        let mut inventory = Inventory::default();
        for &thing in things {
            inventory.add(thing, Stack::new(1, Particulars::default()), &forms);
        }
        Self {
            forms,
            holder: Holder { id, base: FormId(0x901), kind: HolderKind::Living, owner: None, level: 1 },
            gear: Gear { in_use: Some(Vec::new()), ..Gear::default() },
            inventory,
            body: Healthy::default(),
            can_wait: false,
            deeds: Vec::new(),
            events: Vec::new(),
        }
    }

    fn does<R>(&mut self, action: impl FnOnce(&mut Dressing<'_, '_, Healthy>) -> R) -> R {
        let slots = [RIGHT, LEFT, BOTH, EITHER].map(Link::new);
        let wearer = Wearer {
            holder: &self.holder,
            race: &self.forms.races.get(PEOPLE).unwrap().data,
            skin: None,
            shown_weapons: 0,
            can_wait: self.can_wait,
            is_in_power_armor: false,
            fights_from_furniture: false,
            has_weapon_out: true,
            is_fighting: false,
            shines: false,
            wears_weapons: false,
            takes_stimpaks: false,
            is_robot: false,
        };
        action(&mut Dressing {
            gear: &mut self.gear,
            inventory: &mut self.inventory,
            wearer,
            body: &mut self.body,
            shown: None,
            exchange: &mut Exchange {
                forms: &self.forms,
                supply: &mut Always { drawn: Vec::new() },
                events: &mut self.events,
            },
            special: &SpecialForms::default(),
            slots: SlotKinds { for_items: &slots, optional: &[] },
            replacing: None,
            deeds: &mut self.deeds,
        })
    }

    fn puts_on(&mut self, object: FormId) -> bool {
        self.does(|dressing| dressing.put_on(&PutOn::new(object, 0)))
    }

    fn in_hands(&self) -> Vec<FormId> {
        self.gear.in_use.iter().flatten().map(|item| item.object).collect()
    }

    fn wears(&self, object: FormId) -> bool {
        super::is_worn(&self.inventory, object)
    }
}

const SOMEBODY: FormId = FormId(0x900);

#[test]
fn something_for_both_hands_empties_them() {
    let mut person = Person::with(SOMEBODY, &[PISTOL, KNIFE, RIFLE]);
    assert!(person.puts_on(PISTOL) && person.puts_on(KNIFE));
    assert_eq!(person.in_hands(), [PISTOL, KNIFE]);
    assert!(person.puts_on(RIFLE));
    assert_eq!(person.in_hands(), [RIFLE]);
    assert_eq!([PISTOL, KNIFE, RIFLE].map(|weapon| person.wears(weapon)), [false, false, true]);
}

#[test]
fn only_the_player_takes_up_again_what_was_in_single_hands() {
    for (id, after) in [(PLAYER, vec![PISTOL, KNIFE]), (SOMEBODY, vec![])] {
        let mut person = Person::with(id, &[PISTOL, KNIFE, RIFLE]);
        for weapon in [PISTOL, KNIFE, RIFLE] {
            person.puts_on(weapon);
        }
        person.does(|dressing| dressing.take_off(&TakeOff::new(RIFLE)));
        assert_eq!(person.in_hands(), after, "{id}");
    }
}

#[test]
fn what_is_fixed_only_gives_way_by_force() {
    let mut person = Person::with(PLAYER, &[PISTOL, RIFLE]);
    person.does(|dressing| dressing.put_on(&PutOn { is_fixed: true, ..PutOn::new(PISTOL, 0) }));
    assert!(!person.puts_on(RIFLE));
    person.does(|dressing| {
        dressing.toggle(Toggle { object: PISTOL, stack: 0, slot: None, can_take_off: true, is_forced: false })
    });
    assert!(person.deeds.contains(&Deed::Said(Message::CannotTakeOff)));
    assert_eq!(person.in_hands(), [PISTOL]);
    assert!(person.does(|dressing| dressing.put_on(&PutOn { is_forced: true, ..PutOn::new(RIFLE, 0) })));
    assert_eq!(person.in_hands(), [RIFLE]);
}

#[test]
fn what_cannot_be_taken_off_comes_off_when_it_is_taken_away() {
    let mut person = Person::with(SOMEBODY, &[COAT]);
    person.does(|dressing| dressing.put_on(&PutOn { is_fixed: true, ..PutOn::new(COAT, 0) }));
    assert!(person.wears(COAT));
    person.deeds.clear();
    person.does(|dressing| {
        let coat = Leaving { object: COAT, count: 1, stack: None };
        dressing.lose(coat, &ByNumber, |inventory, holder, removal, exchange| {
            inventory.discard(holder, removal, exchange);
        });
    });
    // The original leaves the magic of it.
    assert!(person.deeds.contains(&Deed::MagicEnds(COAT)) && person.inventory.is_empty());
}

#[test]
fn a_change_waits_once_and_is_done_when_its_model_is_there() {
    let mut person = Person::with(SOMEBODY, &[COAT, PISTOL]);
    person.can_wait = true;
    for object in [COAT, PISTOL, COAT] {
        person.does(|dressing| dressing.put_on(&PutOn { may_wait: true, ..PutOn::new(object, 0) }));
    }
    assert_eq!(person.gear.waiting.iter().map(Waiting::object).collect::<Vec<_>>(), [COAT, PISTOL]);
    assert!(!person.wears(COAT));
    person.does(|dressing| dressing.do_waiting(|waiting| waiting.object() == PISTOL));
    assert!(!person.wears(COAT) && person.wears(PISTOL));
    person.gear.forget(COAT, 0);
    assert!(person.gear.waiting.is_empty());
}

#[test]
fn an_attack_stops_when_its_weapon_goes() {
    for (attacks_with, is_stopped) in [(Place(0), true), (Place(1), false)] {
        let mut person = Person::with(SOMEBODY, &[PISTOL]);
        person.puts_on(PISTOL);
        person.body.attacks_with = Some(attacks_with);
        person.deeds.clear();
        person.does(|dressing| dressing.take_off(&TakeOff::new(PISTOL)));
        assert_eq!(person.deeds.contains(&Deed::AttackStopped), is_stopped);
    }
}

#[test]
fn the_shots_stay_in_a_dropped_weapon() {
    let mut person = Person::with(SOMEBODY, &[PISTOL]);
    person.puts_on(PISTOL);
    let pistol = Leaving { object: PISTOL, count: 1, stack: None };
    let drop = |dressing: &mut Dressing<'_, '_, Healthy>| {
        dressing.drop(pistol, &Particulars::default(), false, &Giving::default(), &ByNumber)
    };
    let dropped = person.does(drop);
    assert_eq!(dropped.iter().map(|one| one.particulars.item.rounds).collect::<Vec<_>>(), [Some(7)]);
    assert!(person.in_hands().is_empty() && person.deeds.contains(&Deed::RoundsSet(Place::MAIN, 0)));
}

#[test]
fn cheap_things_on_somebodys_property_are_for_the_player() {
    for (object, owner) in [(CHEAP, Some(FormId(7))), (DEAR, None)] {
        let mut person = Person::with(SOMEBODY, &[object]);
        let leaving = Leaving { object, count: 1, stack: None };
        let dropped = person
            .does(|dressing| dressing.drop(leaving, &Particulars::default(), true, &Giving::default(), &ByNumber));
        let owners = dropped.iter().map(|one| one.particulars.ownership.owner.map(|owner| owner.who));
        assert_eq!(owners.collect::<Vec<_>>(), [owner.map(|id| Who::Base(Link::new(id)))]);
    }
}

#[test]
fn weapons_share_the_bullets_that_are_left() {
    let mut person = Person::with(PLAYER, &[PISTOL, KNIFE]);
    for weapon in [PISTOL, KNIFE] {
        person.puts_on(weapon);
    }
    for item in person.gear.in_use.iter_mut().flatten() {
        item.ammo = Some(BULLETS);
    }
    person.holder.id = SOMEBODY;
    person.inventory.add(BULLETS, Stack::new(11, Particulars::default()), &person.forms);
    person.deeds.clear();
    let bullet = Leaving { object: BULLETS, count: 1, stack: None };
    person.does(|dressing| dressing.drop(bullet, &Particulars::default(), false, &Giving::default(), &ByNumber));
    // Each had 7, and 10 are left.
    let set = [Deed::RoundsSet(Place(0), 7), Deed::RoundsSet(Place(1), 3)];
    assert_eq!(person.deeds.iter().filter(|deed| set.contains(deed)).count(), 2);
}

#[test]
fn what_was_in_the_other_hand_comes_back_with_a_new_weapon() {
    let mut person = Person::with(PLAYER, &[PISTOL, KNIFE, RIFLE]);
    for weapon in [PISTOL, KNIFE, RIFLE, PISTOL] {
        person.puts_on(weapon);
    }
    assert_eq!(person.in_hands(), [PISTOL, KNIFE]);
}

#[test]
fn a_dagger_changes_hands_or_gets_a_second_one() {
    for (daggers, places) in [(1, vec![Place(1)]), (2, vec![Place(0), Place(1)])] {
        let mut person = Person::with(PLAYER, &[]);
        person.inventory.add(DAGGER, Stack::new(daggers, Particulars::default()), &person.forms);
        for slot in [RIGHT, LEFT] {
            let toggle =
                Toggle { object: DAGGER, stack: 0, slot: Some(Link::new(slot)), can_take_off: true, is_forced: false };
            person.does(|dressing| dressing.toggle(toggle));
        }
        assert_eq!(person.gear.in_use().iter().map(|item| item.place).collect::<Vec<_>>(), places);
    }
}

#[test]
fn the_first_of_the_fullest_cells_is_loaded() {
    let mut person = Person::with(PLAYER, &[LASER]);
    for (title, health) in [("Empty", 0.1), ("Full", 0.5), ("As full", 0.5)] {
        let mut particulars = Particulars::default();
        particulars.item.set_health(health);
        particulars.item.rename(title);
        person.inventory.add(CELLS, Stack::new(1, particulars), &person.forms);
    }
    person.puts_on(LASER);
    person.gear.in_use.as_mut().unwrap()[0].ammo = None;
    person.does(|dressing| dressing.use_picked_up(CELLS, &ByNumber));
    assert_eq!(person.gear.in_use()[0].ammo, Some(CELLS));
    // What is worn comes first.
    let first = &person.inventory.get(CELLS).unwrap().stacks()[0];
    assert!(first.is_worn());
    let mut full = Particulars::default();
    full.item.rename("Full");
    assert_eq!(first.particulars.item.name, full.item.name);
}

#[test]
fn a_blow_strikes_out_what_no_quest_needs_if_it_is_out() {
    let mut person = Person::with(PLAYER, &[PISTOL]);
    assert!(!person.does(|dressing| dressing.disarm(|_, _| true)));
    person.puts_on(PISTOL);
    let mut fallen = Vec::new();
    let strikes = |dressing: &mut Dressing<'_, '_, Healthy>| {
        dressing.disarm(|_, item: &InUse| {
            fallen.push(item.object);
            true
        })
    };
    assert!(person.does(strikes));
    assert_eq!(fallen, [PISTOL]);
    assert!(person.deeds.ends_with(&[Deed::Said(Message::LostWeapon), Deed::Disarmed]));
}

#[test]
fn of_several_at_a_place_the_order_is_that_of_the_original() {
    let item = |object, place| InUse {
        object: FormId(object),
        assembly: None,
        slot: Link::<EquipSlot>::new(RIGHT),
        place: Place(place),
        ammo: None,
    };
    let mut gear = Gear { in_use: Some(Vec::new()), ..Gear::default() };
    for (object, place) in [(1, 2), (2, 0), (3, 2), (4, 1), (5, 2), (6, u32::MAX)] {
        gear.insert(item(object, place));
    }
    // Worked out by hand: a search by halves stops at the first equal place that it meets.
    let objects: Vec<u32> = gear.in_use().iter().map(|item| item.object.0).collect();
    assert_eq!(objects, [2, 4, 5, 3, 1, 6]);
}

#[test]
fn whole_numbers_decide_who_carries_too_much() {
    assert!(!is_overloaded(200.9, 200.0));
    assert!(is_overloaded(201.0, 200.9));
    // -5 as a whole number without a sign is larger than anything that one can carry.
    assert!(!is_overloaded(201.0, -5.0));
}

#[test]
fn what_is_not_for_players_stays_where_it_lies() {
    let forms = forms();
    assert_eq!(
        [BULLETS, DUDS, PISTOL, COAT].map(|object| can_pick_up(object, None, &forms)),
        [true, false, true, true]
    );
}
