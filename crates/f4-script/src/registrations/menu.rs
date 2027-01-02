//! Who wants to know of menus and of hints.

use f4_core::name::Name;

use super::{Listener, filtered::Filtered, object};
use crate::{Handle, Request, Value};

/// Scripts that are told when menus open and close, until they do not want it any more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menus {
    /// The names of menus with who wants to know of each.
    menus: Vec<(Name, Vec<Listener>)>,
    /// Who wants to know of the menu that changes faces. Somebody who has asked twice is told twice, as in the original.
    looks: Vec<Listener>,
}

impl Menus {
    /// Tells a script whenever a menu opens or closes. This is `RegisterForMenuOpenCloseEvent`.
    pub fn register(&mut self, listener: Listener, menu: Name) {
        match self.menus.iter_mut().find(|(other, _)| *other == menu) {
            Some((_, listeners)) if listeners.contains(&listener) => {}
            Some((_, listeners)) => listeners.push(listener),
            None => self.menus.push((menu, vec![listener])),
        }
    }

    /// Lets a script no longer know of a menu. This is `UnregisterForMenuOpenCloseEvent`.
    pub fn unregister(&mut self, listener: Listener, menu: Name) {
        for (_, listeners) in self.menus.iter_mut().filter(|(other, _)| *other == menu) {
            listeners.retain(|&other| other != listener);
        }
        self.menus.retain(|(_, listeners)| !listeners.is_empty());
    }

    /// Lets a script no longer know of any menu. This is `UnregisterForAllMenuOpenCloseEvents`.
    pub fn unregister_from_menus(&mut self, listener: Listener) {
        for (_, listeners) in &mut self.menus {
            listeners.retain(|&other| other != listener);
        }
        self.menus.retain(|(_, listeners)| !listeners.is_empty());
    }

    /// Tells a script whenever the player changes a face. This is `RegisterForLooksMenuEvent`.
    pub fn register_for_looks(&mut self, listener: Listener) {
        self.looks.push(listener);
    }

    /// Ends one call of [`register_for_looks`](Self::register_for_looks). This is `UnregisterForLooksMenuEvent`.
    pub fn unregister_for_looks(&mut self, listener: Listener) {
        if let Some(place) = self.looks.iter().position(|&other| other == listener) {
            self.looks.remove(place);
        }
    }

    pub(super) fn unregister_all(&mut self, listener: Listener) {
        self.unregister_from_menus(listener);
        self.unregister_for_looks(listener);
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.menus.iter_mut().flat_map(|(_, listeners)| listeners).chain(&mut self.looks)
    }

    /// Tells everybody who wants to know it that a menu opens or closes.
    pub fn tell(&self, menu: Name, is_opening: bool, requests: &mut Vec<Request>) {
        let listeners = self.menus.iter().filter(|(other, _)| *other == menu).flat_map(|(_, listeners)| listeners);
        requests.extend(listeners.map(|listener| {
            let arguments = vec![Value::Text(menu.to_string().into()), Value::Bool(is_opening)];
            listener.tell("OnMenuOpenCloseEvent", arguments)
        }));
    }

    /// Tells everybody who wants to know it what the player does in the menu that changes faces. What the numbers mean
    /// is in the script `ScriptObject`.
    pub fn tell_looks(&self, flavor: i32, requests: &mut Vec<Request>) {
        let tell = |listener: &Listener| listener.tell("OnLooksMenuEvent", vec![Value::Integer(flavor)]);
        requests.extend(self.looks.iter().map(tell));
    }
}

/// Scripts that are told once when the game has a reason to show a hint.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tutorials(Filtered<Name, ()>);

impl Tutorials {
    /// Tells a script once when something happens for which there could be a hint. This is `RegisterForTutorialEvent`.
    pub fn register(&mut self, listener: Listener, event: Name) {
        self.0.register(event, listener, ());
    }

    /// Lets a script no longer wait for it. This is `UnregisterForTutorialEvent`.
    pub fn unregister(&mut self, listener: Listener, event: Name) {
        self.0.unregister(&event, listener, &());
    }

    /// Lets a script no longer wait for any hint.
    pub fn unregister_all(&mut self, listener: Listener) {
        self.0.unregister_all(listener, None);
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.listeners_mut()
    }

    /// Tells everybody who waits for it that it happens, with the message that could be shown.
    pub fn tell(&mut self, event: Name, message: Option<Handle>, requests: &mut Vec<Request>) {
        for listener in self.0.take(&event, |()| true) {
            let arguments = vec![Value::Text(event.to_string().into()), object(message, "Message")];
            requests.push(listener.tell("OnTutorialEvent", arguments));
        }
    }
}
