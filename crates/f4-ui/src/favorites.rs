//! Favorites: twelve places for things that the player can use with a single key.
//!
//! The key of a thing is kept with its stack, so that it goes where the thing goes. [`Favorites`] is what the game
//! remembers besides: what was last at each place, and how many shots are left in weapons that were put away. The
//! [menu](crate::menus::favorites) shows the cross with all places.

use bitflags::bitflags;
use f4_core::name::Name;
use f4_forms::{FormId, Forms, equipment::WeaponKind};
use f4_world::{Message, MessageKind, Payload};

use crate::{
    menu::Action,
    movie::Value,
    names::{GameMenu, Named},
    pipboy::{
        data::{self, Entry, Tree},
        items::{line::Line, page::Stack},
    },
};

/// How many places there are.
pub const PLACES: usize = 12;

/// One of the places: three in each direction, from the left to the right and from the top to the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place(u8);

impl Place {
    /// The innermost place to the left.
    pub const LEFT: Self = Self(2);
    /// The innermost place to the right.
    pub const RIGHT: Self = Self(3);
    /// The innermost place at the top.
    pub const UP: Self = Self(8);
    /// The innermost place at the bottom.
    pub const DOWN: Self = Self(9);

    /// The place with a number, if there is one.
    pub fn new(number: impl TryInto<u8>) -> Option<Self> {
        number.try_into().ok().filter(|number| usize::from(*number) < PLACES).map(Self)
    }

    /// All places.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..PLACES).filter_map(Self::new)
    }

    /// Its number, from 0 on. Stacks have it as their key.
    pub fn number(self) -> usize {
        usize::from(self.0)
    }

    fn key(self) -> i8 {
        self.0.cast_signed()
    }

    /// The place that belongs to an action such as `Quickkey1`.
    fn of_action(action: Name) -> Option<Self> {
        Self::all().find(|place| action.eq_ignore_ascii_case(&format!("Quickkey{}", place.0 + 1)))
    }
}

/// What the player wants with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// To use what is at a place.
    Use(Place),
    /// To see the cross, with a place that is chosen.
    Open(Option<Place>),
}

impl Wish {
    /// What an action is for, if it has to do with favorites.
    pub fn of(action: Name) -> Option<Self> {
        if let Some(place) = Place::of_action(action) {
            return Some(Self::Use(place));
        }
        /// The actions that open the cross, each with the place that it chooses.
        const OPENING: [(&str, Option<Place>); 5] = [
            ("QuickkeyUp", Some(Place::UP)),
            ("QuickkeyDown", Some(Place::DOWN)),
            ("QuickkeyLeft", Some(Place::LEFT)),
            ("QuickkeyRight", Some(Place::RIGHT)),
            ("Quickkeys", None),
        ];
        let (_, place) = OPENING.into_iter().find(|(name, _)| action.eq_ignore_ascii_case(name))?;
        Some(Self::Open(place))
    }
}

/// Opens the cross, with a place that is chosen.
pub fn open(place: Option<Place>) -> Message {
    /// What the movie calls no place.
    const NONE: u32 = PLACES as u32;
    let place = place.map_or(NONE, |place| place.0.into());
    Message { menu: GameMenu::Favorites.name(), kind: MessageKind::Show, payload: Payload::Unsigned(place) }
}

bitflags! {
    /// What keeps the player from using favorites. A single one is enough.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Hindrances: u32 {
        /// A menu is open that stops time.
        const PAUSE = 1;
        /// The cross is open already.
        const IS_OPEN = 1 << 1;
        /// Somebody switched favorites off: see `layers::Features::FAVORITES`.
        const SWITCHED_OFF = 1 << 2;
        /// The player cannot change between first and third person at the moment.
        const FIXED_VIEW = 1 << 3;
        /// The camera shows who speaks.
        const DIALOGUE = 1 << 4;
        /// The player is dead, or dies.
        const DEATH = 1 << 5;
        /// The player builds in a settlement.
        const WORKSHOP = 1 << 6;
        /// The HUD lists what is in a container, and the keys go through the list.
        const CONTAINER = 1 << 7;
    }
}

/// The player's things, and the keys that they have.
pub trait Bag {
    /// What the Pip-Boy knows of the player's things. This is where favorites are looked up.
    fn tree(&self) -> &Tree;

    /// The key of each stack of a form, in their order. -1 is a favorite without a place.
    fn keys(&self, object: FormId) -> Vec<Option<i8>>;

    /// Gives a stack a key, or takes it away.
    fn set_key(&mut self, stack: Stack, key: Option<i8>);
}

/// What using a favorite needs of the game.
pub trait Host: Bag {
    /// All forms.
    fn forms(&self) -> &Forms;

    /// What keeps the player from using favorites now.
    fn hindrances(&self) -> Hindrances;

    /// The weapon in the player's hands.
    fn weapon(&self) -> Option<Stack>;

    /// How many shots are in that weapon.
    fn shots(&self) -> u32;

    /// Whether a form is the stimpak or the super stimpak: `StimpackObject_DO` and `SuperStimpackObject_DO`.
    fn is_stimpak(&self, object: FormId) -> bool;

    /// The next stimpak is for the player, and not for somebody whom they looked at.
    fn heal_player(&mut self);

    /// The weapon that the player takes next has so many shots in it.
    fn load_next_weapon(&mut self, shots: u32);

    /// Uses one thing of a stack, or wears it, or takes it off, as the player does. It says whether that worked.
    ///
    /// The HUD says neither that the player wears something now nor that there is less of it.
    fn toggle(&mut self, stack: Stack) -> bool;

    /// Draws the player with what they hold now.
    fn refresh_player(&mut self);

    /// Keeps the model of a weapon at hand for a place, so that the player can have it at once. It takes the place of the
    /// one before, and nothing lets that go.
    fn keep_model(&mut self, place: Place, weapon: Option<Stack>);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);
}

/// What the game remembers of favorites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favorites {
    /// What was last at each place. If the player gets it again, it goes there.
    last: [Option<FormId>; PLACES],
    /// How many shots are in the weapon at each place, since the player put it away.
    shots: [Option<u32>; PLACES],
    /// Whether the keys work for stimpaks. V.A.T.S. decides that while it is open.
    pub allows_stimpaks: bool,
}

impl Default for Favorites {
    fn default() -> Self {
        Self { last: [None; _], shots: [None; _], allows_stimpaks: true }
    }
}

/// Keys: who has which one.
impl Favorites {
    /// What was last at a place, also if the player has none of it any more.
    pub fn last(&self, place: Place) -> Option<FormId> {
        self.last[place.number()]
    }

    /// Gives stacks of a form a key, or takes it away from them. What was at that place before loses it. Any number of things
    /// can be favorites without a place.
    pub fn assign(&mut self, object: FormId, stacks: &[u16], key: Option<i8>, bag: &mut impl Bag) {
        let place = key.and_then(Place::new);
        if let Some(place) = place
            && let Some(old) = find(bag.tree(), place).map(|line| line.object())
            && let Some(stack) = bag.keys(old).iter().position(|other| *other == key)
        {
            self.set_key(old, stack, None, bag);
        }
        for stack in stacks {
            if let Some(old) = bag.keys(object).get(usize::from(*stack)).copied().flatten().and_then(Place::new) {
                self.shots[old.number()] = None;
            }
            self.set_key(object, usize::from(*stack), key, bag);
        }
        if let Some(place) = place {
            self.shots[place.number()] = None;
        }
    }

    fn set_key(&mut self, object: FormId, stack: usize, key: Option<i8>, bag: &mut impl Bag) {
        let Ok(place) = u16::try_from(stack) else { return };
        bag.set_key(Stack { object, place }, key);
        self.hear_key(object, bag);
    }

    /// Learns that a form has another key now. While a game is loaded, nobody is to say so.
    pub fn hear_key(&mut self, object: FormId, bag: &impl Bag) {
        if let Some(place) = bag.keys(object).into_iter().flatten().next().and_then(Place::new) {
            self.remember(object, place);
        }
    }

    /// Learns that the player has a kind of thing that they did not have before. What was a favorite is one again, if
    /// nothing else took its place.
    pub fn hear_new(&mut self, object: FormId, stack: u16, bag: &mut impl Bag) {
        let place = Place::all().find(|place| self.last[place.number()] == Some(object));
        if let Some(place) = place.filter(|place| find(bag.tree(), *place).is_none()) {
            self.assign(object, &[stack], Some(place.key()), bag);
        }
    }

    /// Looks through all the player's things after a game was loaded. Of several stacks with the same key, only the first
    /// one keeps it.
    pub fn finish_load(&mut self, objects: &[FormId], bag: &mut impl Bag) {
        let mut taken = Vec::new();
        for object in objects {
            for stack in 0..bag.keys(*object).len() {
                // Stacks that look the same again become one, so that there can be fewer now.
                let key = bag.keys(*object).get(stack).copied().flatten();
                let Some(key) = key.filter(|key| *key >= 0) else { continue };
                if taken.contains(&key) {
                    self.set_key(*object, stack, None, bag);
                    continue;
                }
                taken.push(key);
                match Place::new(key) {
                    Some(place) => self.remember(*object, place),
                    None => self.forget(*object),
                }
            }
        }
    }

    fn remember(&mut self, object: FormId, place: Place) {
        self.forget(object);
        self.last[place.number()] = Some(object);
    }

    fn forget(&mut self, object: FormId) {
        self.last.iter_mut().filter(|last| **last == Some(object)).for_each(|last| *last = None);
    }
}

/// Using what is at a place.
impl Favorites {
    /// Takes something that the player does, and says whether that was for favorites.
    pub fn act(&mut self, action: &Action, host: &mut impl Host) -> bool {
        let Some(wish) = Wish::of(action.name).filter(|_| host.hindrances().is_empty()) else { return false };
        if action.is_released() {
            match wish {
                Wish::Use(place) => {
                    if !self.use_at(place, host) {
                        host.play("UIMenuCancel");
                    }
                }
                Wish::Open(place) => host.send(open(place)),
            }
        }
        true
    }

    /// Uses what is at a place, or wears it, or takes it off. It says whether that worked.
    ///
    /// If [`Host::toggle`] has to get at these favorites, [prepare](Self::prepare) it first and then [`toggle`] it.
    pub fn use_at(&mut self, place: Place, host: &mut impl Host) -> bool {
        self.prepare(place, host).is_some_and(|stack| toggle(stack, host))
    }

    /// Does all that comes before [using](toggle) what is at a place, and says what that is. There is nothing to use if
    /// stimpaks are not allowed now.
    pub fn prepare(&mut self, place: Place, host: &mut impl Host) -> Option<Stack> {
        let stack = stack_at(host.tree(), place)?;
        if let Some(old) = place_in_hand(host) {
            self.shots[old.number()] = Some(host.shots());
        }
        if host.is_stimpak(stack.object) {
            if !self.allows_stimpaks {
                return None;
            }
            host.heal_player();
        }
        let is_loaded = host.forms().weapons.get(stack.object).is_some_and(|weapon| {
            // Others are not loaded.
            matches!(weapon.data.stats.kind, Some(WeaponKind::Gun | WeaponKind::Bow))
        });
        if is_loaded && let Some(shots) = self.shots[place.number()].take() {
            host.load_next_weapon(shots);
        }
        Some(stack)
    }

    /// Forgets how many shots were in the weapon that the player holds now, as it was loaded anew.
    pub fn forget_shots(&mut self, host: &impl Host) {
        if let Some(place) = place_in_hand(host) {
            self.shots[place.number()] = None;
        }
    }
}

/// Uses a stack that was [prepared](Favorites::prepare), and says whether that worked.
pub fn toggle(stack: Stack, host: &mut impl Host) -> bool {
    let worked = host.toggle(stack);
    host.refresh_player();
    worked
}

/// Models of weapons, which are loaded before they are needed.
pub fn keep_model(place: Place, host: &mut impl Host) {
    let weapon = stack_at(host.tree(), place).filter(|stack| host.forms().weapons.get(stack.object).is_some());
    host.keep_model(place, weapon);
}

/// The same for all places, after a game was loaded.
pub fn keep_models(host: &mut impl Host) {
    Place::all().for_each(|place| keep_model(place, host));
}

/// What a save has of favorites. The keys themselves are with the things.
impl Favorites {
    /// What the original writes for a weapon whose shots nobody knows.
    const UNKNOWN: i32 = -1;

    /// Forgets everything, as another game begins. Whether stimpaks are allowed stays.
    pub fn begin_game(&mut self) {
        *self = Self { allows_stimpaks: self.allows_stimpaks, ..Self::default() };
    }

    /// Takes over the shots of a save. Older ones have none.
    pub fn load_shots(&mut self, saved: &[i32]) {
        self.shots = std::array::from_fn(|place| saved.get(place).and_then(|shots| u32::try_from(*shots).ok()));
    }

    /// The shots for a save.
    pub fn saved_shots(&self) -> Vec<i32> {
        let saved = |shots: &Option<u32>| shots.and_then(|shots| i32::try_from(shots).ok()).unwrap_or(Self::UNKNOWN);
        self.shots.iter().map(saved).collect()
    }
}

/// The place that the weapon in the player's hands has.
fn place_in_hand(host: &impl Host) -> Option<Place> {
    let weapon = host.weapon()?;
    Place::new(host.keys(weapon.object).get(usize::from(weapon.place)).copied().flatten()?)
}

/// The names of what lines in the tree have. See [`crate::pipboy::items`].
mod names {
    pub const KEY: &str = "favorite";
    pub const PAGES: &str = "filterFlag";
    pub const CARD: &str = "itemCardInfoList";
    pub const DAMAGE_KIND: &str = "damageType";
}

fn member<'a>(tree: &'a Tree, entry: Entry, name: &str) -> Option<&'a data::Value> {
    tree.value(tree.member(entry, Name::new(name))?)
}

fn number(tree: &Tree, entry: Entry, name: &str) -> Option<i32> {
    member(tree, entry, name).map(|value| Value::from(value).integer())
}

/// The line of the Pip-Boy's list that is at a place.
fn find(tree: &Tree, place: Place) -> Option<Line<'_>> {
    Line::all(tree).find(|line| number(tree, line.entry, names::KEY) == Some(place.key().into()))
}

/// The stack at a place. If several look the same, this is the first one.
pub fn stack_at(tree: &Tree, place: Place) -> Option<Stack> {
    let line = find(tree, place)?;
    Some(Stack { object: line.object(), place: line.stacks().next()? })
}

/// What the cross shows at a place, by the names that the movie has for it.
pub type Shown = Vec<(&'static str, Value)>;

/// What the cross shows, for each place.
pub fn shown(tree: &Tree) -> [Option<Shown>; PLACES] {
    let mut shown = [const { None }; PLACES];
    for line in Line::all(tree) {
        if let Some(place) = number(tree, line.entry, names::KEY).and_then(Place::new) {
            shown[place.number()] = Some(show(tree, line.entry));
        }
    }
    shown
}

/// What the cross shows of a line, for weapons also how much ammunition there is.
fn show(tree: &Tree, line: Entry) -> Shown {
    /// The page for weapons, as a line says on which pages it is.
    const WEAPONS: i32 = crate::items::shown::Pages::WEAPONS.bits().cast_signed();
    /// The number that movies have for ammunition among the kinds of damage.
    const AMMUNITION: i32 = 10;

    let pick = |entry, wanted: &[(&'static str, &str)]| -> Shown {
        wanted.iter().filter_map(|(name, value)| Some((*name, member(tree, entry, value)?.into()))).collect()
    };
    let mut shown = pick(line, &[("text", "text"), ("count", "count"), ("FavIconType", "favIconType")]);
    if number(tree, line, names::PAGES).is_some_and(|pages| pages & WEAPONS != 0) {
        let rows = tree.member(line, Name::new(names::CARD)).map_or(&[][..], |card| tree.items(card));
        let ammo = rows.iter().find(|row| number(tree, **row, names::DAMAGE_KIND) == Some(AMMUNITION));
        shown.extend(ammo.into_iter().flat_map(|row| pick(*row, &[("ammoText", "text"), ("ammoCount", "value")])));
    }
    shown
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::FormId;

    use super::{Bag, Favorites, Place, Wish, shown, stack_at};
    use crate::pipboy::{
        data::{Group, New, Tree},
        items::page::Stack,
    };

    /// Two kinds of things: a pistol in two stacks, and a stimpak.
    struct Things {
        tree: Tree,
        keys: [Vec<Option<i8>>; 2],
    }

    const PISTOL: FormId = FormId(0);
    const STIMPAK: FormId = FormId(1);

    impl Things {
        fn new(keys: [Vec<Option<i8>>; 2]) -> Self {
            let mut things = Self { tree: Tree::default(), keys };
            things.list();
            things
        }

        /// Lists each stack as a line of its own, as the Pip-Boy does if they look different.
        fn list(&mut self) {
            let mut tree = Tree::default();
            let group = tree.group(Group::Inventory);
            let order = tree.insert(group, Name::new("sortedIDS"), New::List);
            let lines = tree.insert(group, Name::new("43"), New::List);
            for (form, keys) in (0_u32..).zip(&self.keys) {
                for (stack, key) in (0_u32..).zip(keys) {
                    let line = tree.push(lines, New::Object);
                    tree.insert(line, Name::new("formID"), form);
                    tree.insert(line, Name::new("favorite"), key.map_or(-2, i32::from));
                    tree.insert(line, Name::new("count"), stack + 1);
                    let stacks = tree.insert(line, Name::new("StackID"), New::List);
                    tree.push(stacks, stack);
                    tree.push(order, line.number());
                }
            }
            self.tree = tree;
        }
    }

    impl Bag for Things {
        fn tree(&self) -> &Tree {
            &self.tree
        }
        fn keys(&self, object: FormId) -> Vec<Option<i8>> {
            self.keys[object.0 as usize].clone()
        }
        fn set_key(&mut self, stack: Stack, key: Option<i8>) {
            self.keys[stack.object.0 as usize][usize::from(stack.place)] = key;
        }
    }

    #[test]
    fn a_place_has_one_thing() {
        let mut things = Things::new([vec![None, Some(3)], vec![None]]);
        let mut favorites = Favorites::default();
        favorites.load_shots(&[-1, -1, -1, 8]);
        let place = Place::new(3).unwrap();
        assert_eq!(stack_at(&things.tree, place), Some(Stack { object: PISTOL, place: 1 }));

        favorites.assign(STIMPAK, &[0], Some(3), &mut things);
        assert_eq!(things.keys, [vec![None, None], vec![Some(3)]]);
        assert_eq!((favorites.last(place), favorites.shots), (Some(STIMPAK), [None; _]));
    }

    #[test]
    fn what_comes_back_goes_to_its_place_if_that_is_free() {
        let mut things = Things::new([vec![Some(5)], vec![None]]);
        let mut favorites = Favorites::default();
        favorites.finish_load(&[PISTOL, STIMPAK], &mut things);
        for (other, back) in [(None, Some(5)), (Some(5), None)] {
            things.keys = [vec![None], vec![other]];
            things.list();
            favorites.hear_new(PISTOL, 0, &mut things);
            assert_eq!(things.keys[0], [back]);
        }
    }

    #[test]
    fn only_the_first_of_two_things_keeps_a_key_after_loading() {
        let mut things = Things::new([vec![Some(-1), Some(2)], vec![Some(2)]]);
        let mut favorites = Favorites::default();
        favorites.finish_load(&[PISTOL, STIMPAK], &mut things);
        assert_eq!(things.keys, [vec![Some(-1), Some(2)], vec![None]]);
        assert_eq!(favorites.last(Place::LEFT), Some(PISTOL));
    }

    #[test]
    fn saves_have_a_number_for_each_place() {
        let mut favorites = Favorites::default();
        assert_eq!(favorites.saved_shots(), [-1; 12]);
        // Mods can save more places, and old games fewer.
        favorites.load_shots(&[4; 20]);
        assert_eq!(favorites.saved_shots(), [4; 12]);
        favorites.load_shots(&[0]);
        assert_eq!(favorites.saved_shots()[..2], [0, -1]);
    }

    #[test]
    fn keys_are_known_by_their_names() {
        let wishes = ["quickkey1", "Quickkey12", "Quickkey13", "QuickkeyUp", "Quickkeys", "Jump"];
        let wishes = wishes.map(|name| Wish::of(Name::new(name)));
        let place = |number: u8| Place::new(number).unwrap();
        let used = [Wish::Use(place(0)), Wish::Use(place(11))].map(Some);
        assert_eq!(wishes[..2], used);
        assert_eq!(wishes[2..], [None, Some(Wish::Open(Some(Place::UP))), Some(Wish::Open(None)), None]);
    }

    #[test]
    fn the_cross_shows_each_thing_at_its_place() {
        let things = Things::new([vec![Some(7), Some(-1)], vec![None]]);
        let shown = shown(&things.tree);
        assert_eq!(shown[7], Some(vec![("count", 1_u32.into())]));
        assert_eq!(shown.iter().flatten().count(), 1);
    }
}
