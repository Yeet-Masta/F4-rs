//! What the player has in their hands while building, and what the wishes of the menu change about that.
//!
//! [`Hands`] has a function for each wish. It gives [`Request`]s, in the order of the original, which the running game
//! fulfills. Where a held thing is, [`Placing`](super::Placing) says, and for wires [`Laying`].

use glam::Vec3;

use super::{
    Price,
    steps::{Handled, Step, build, put_back, put_down, take_up},
    wire::{Connections, Fixed, Fixing, Laying},
};
use crate::settlement::placement::WireLimits;

/// Something that the game has to do for the player who builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<T> {
    /// A step for a thing that is taken up, put down or built.
    Do(T, Step),
    /// Put the thing where it was before it was taken up.
    Return(T),
    /// Make something new, and say so with [`Hands::hold`]. If there is not enough for it, the hands stay empty.
    Create(Creation),
    /// Delete something that was made, but not built.
    Delete(T),
    /// A wire begins here: play the sound of that, show to what it can lead, and let it spark if the thing has power.
    BeginWire(Fixed<T>),
    /// Play the sound for something that cannot be put down.
    Refuse,
}

/// What is made for the player to put down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Creation {
    /// What is chosen in the menu.
    Chosen,
    /// A wire.
    Wire,
}

/// What is in the hands, or before them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hand<T> {
    #[default]
    Empty,
    /// The player looks at something that they could take up, or has made something new.
    Offered(T),
    /// Something that stood in the settlement.
    Taken(T),
}

/// The hands of a player who builds.
#[derive(Clone, Debug, PartialEq)]
pub struct Hands<T> {
    hand: Hand<T>,
    /// Whether the player builds something new, and does not move what is there.
    is_building: bool,
    /// Whether everything that touches the thing was taken up with it.
    is_group: bool,
    /// What a wire leads to, also before there is one.
    pub wire: Laying<T>,
}

impl<T> Default for Hands<T> {
    fn default() -> Self {
        Self { hand: Hand::Empty, is_building: false, is_group: false, wire: Laying::default() }
    }
}

impl<T: Copy + PartialEq> Hands<T> {
    /// Whether the player builds something new.
    pub fn is_building(&self) -> bool {
        self.is_building
    }

    /// What the player holds: something new, or something that they have taken up.
    pub fn held(&self) -> Option<T> {
        match self.hand {
            Hand::Taken(thing) => Some(thing),
            Hand::Offered(thing) if self.is_building => Some(thing),
            Hand::Offered(_) | Hand::Empty => None,
        }
    }

    /// What the menu is about: what the player holds, or looks at.
    pub fn thing(&self) -> Option<T> {
        match self.hand {
            Hand::Taken(thing) | Hand::Offered(thing) => Some(thing),
            Hand::Empty => None,
        }
    }

    /// Whether the player has taken up something that stood in the settlement.
    pub fn is_moving(&self) -> bool {
        matches!(self.hand, Hand::Taken(_))
    }

    /// Whether what was taken up is moved together with everything that touches it.
    pub fn is_group(&self) -> bool {
        self.is_group
    }

    /// Notes what the player [looks at](super::looking::look), which counts only while the hands are empty.
    pub fn look_at(&mut self, seen: Option<T>) {
        if !self.is_building && !self.is_moving() {
            self.hand = seen.map_or(Hand::Empty, Hand::Offered);
        }
    }

    /// Holds what was made for a [`Request::Create`].
    pub fn hold(&mut self, thing: T) {
        self.hand = Hand::Offered(thing);
    }

    /// Notes that everything that touches the thing [came along](super::expand).
    pub fn take_all(&mut self) {
        self.is_group = self.is_moving();
    }

    /// Forgets what the player holds or looks at.
    pub fn forget(&mut self) {
        self.hand = Hand::Empty;
    }

    /// Lets the next wire begin at what the player looks at.
    pub fn begin_wire(&mut self) {
        if let Some(thing) = self.thing() {
            self.wire.begin_at(thing);
        }
    }

    /// Begins to build what is chosen in the menu, or stops it.
    pub fn toggle_building(
        &mut self,
        about: impl Fn(T) -> Handled,
        power: &impl Connections<T>,
        limits: &WireLimits,
    ) -> Vec<Request<T>> {
        self.is_building = !self.is_building;
        let mut requests = self.put_back(&about, power, limits);
        if self.is_building {
            self.hand = Hand::Empty;
            requests.push(Request::Create(Creation::Chosen));
        } else {
            requests.extend(self.discard(about));
        }
        requests
    }

    /// Makes another one of what is chosen, or the next wire.
    pub fn hold_next(&mut self, creation: Creation, about: impl Fn(T) -> Handled) -> Vec<Request<T>> {
        let old = self.discard(about);
        old.into_iter().chain([Request::Create(creation)]).collect()
    }

    /// Lets go of something that was not built.
    fn discard(&mut self, about: impl Fn(T) -> Handled) -> Option<Request<T>> {
        let thing = self.thing()?;
        if about(thing).is_wire && self.wire.start().is_some() {
            self.wire = Laying::default();
        }
        self.hand = Hand::Empty;
        Some(Request::Delete(thing))
    }

    /// Puts what was taken up back to where it was. What is new stays in the hands.
    pub fn put_back(
        &mut self,
        about: impl Fn(T) -> Handled,
        power: &impl Connections<T>,
        limits: &WireLimits,
    ) -> Vec<Request<T>> {
        let Hand::Taken(thing) = self.hand else { return Vec::new() };
        let handled = about(thing);
        let mut requests = Vec::new();
        if handled.is_wire && !self.is_group {
            let fixing = self.wire.put_back(power, limits);
            requests = self.fixed(thing, &handled, fixing);
        } else if !self.is_group {
            requests.push(Request::Return(thing));
        }
        requests.extend(put_back(&handled, self.is_group).into_iter().map(|step| Request::Do(thing, step)));
        self.hand = Hand::Empty;
        self.is_group = false;
        requests
    }

    /// Takes up what the player looks at, or puts down what they have taken up.
    ///
    /// `with_all` is for a thing with which everything that touches it will [come along](Self::take_all), and `has_moved` is
    /// whether it is [somewhere else](super::Origin::has_moved) than before. For a wire, [`Laying::take_up`] says which end
    /// comes off. Putting a wire down only lets go of it: [`build`](Self::build) fixes it.
    pub fn take_or_put(&mut self, with_all: bool, has_moved: bool, about: impl Fn(T) -> Handled) -> Vec<Request<T>> {
        let (thing, steps) = match self.hand {
            Hand::Empty => return Vec::new(),
            Hand::Offered(thing) => {
                self.hand = Hand::Taken(thing);
                (thing, take_up(&about(thing), with_all))
            }
            Hand::Taken(thing) => {
                self.hand = Hand::Offered(thing);
                let is_group = std::mem::take(&mut self.is_group);
                (thing, put_down(&about(thing), is_group, has_moved))
            }
        };
        steps.into_iter().map(|step| Request::Do(thing, step)).collect()
    }

    /// Notes which end of a wire came off, if the player has taken one up. `ends` has the place of the thing at each.
    pub fn take_wire(&mut self, eyes: Vec3, ends: [(Fixed<T>, Vec3); 2]) {
        if self.is_moving() {
            self.wire = Laying::take_up(eyes, ends);
        }
    }

    /// Puts down something new, or fixes an end of a wire.
    ///
    /// `price` is what the thing [costs](super::Offer::price), or nothing if it [may not stand](super::Frame::fits) there or
    /// the player cannot have it. Wires cost nothing here: the menu looks for copper before.
    pub fn build(
        &mut self,
        price: Option<Price>,
        about: impl Fn(T) -> Handled,
        power: &impl Connections<T>,
        limits: &WireLimits,
    ) -> Vec<Request<T>> {
        let Some(thing) = self.thing() else { return Vec::new() };
        let handled = about(thing);
        if handled.is_wire {
            let fixing = self.wire.fix(power, limits);
            return self.fixed(thing, &handled, fixing);
        }
        match price {
            Some(price) => self.built(thing, &handled, price),
            None => vec![Request::Refuse],
        }
    }

    fn fixed(&mut self, wire: T, handled: &Handled, fixing: Fixing<T>) -> Vec<Request<T>> {
        match fixing {
            Fixing::Begun(end) => vec![Request::BeginWire(end)],
            Fixing::Done(_) => self.built(wire, handled, Price::Nothing),
            Fixing::Refused => vec![Request::Refuse],
        }
    }

    fn built(&mut self, thing: T, handled: &Handled, price: Price) -> Vec<Request<T>> {
        self.hand = Hand::Empty;
        self.is_group = false;
        build(handled, price, self.is_building).into_iter().map(|step| Request::Do(thing, step)).collect()
    }
}
