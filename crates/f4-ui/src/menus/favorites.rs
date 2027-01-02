//! The cross with the player's [favorites].
//!
//! Time goes on while it is open. The player chooses a place with the mouse, with the keys for walking or with the ones
//! that opened it, and uses what is there.

use f4_platform::input::{
    controls::Context,
    layers::{Actions, LayerId, Layers, Sender},
};
use f4_world::{Message, MessageKind, Payload, ReferenceKey};

use crate::{
    favorites::{self, Favorites, PLACES, Place},
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

/// What the menu needs from the rest of the game.
pub trait Host: favorites::Host {
    /// What the game remembers of favorites.
    fn favorites(&mut self) -> &mut Favorites;

    /// What the player may do.
    fn layers(&mut self) -> &mut Layers;

    /// Whether the player uses a gamepad.
    fn uses_gamepad(&self) -> bool;

    /// Who the player is.
    fn player(&self) -> ReferenceKey;

    /// The colors of the game.
    fn colors(&self) -> GameColors;
}

/// Tells the menu that the player's things are different now.
pub fn things_changed(player: ReferenceKey) -> Message {
    Message {
        menu: GameMenu::Favorites.name(),
        kind: MessageKind::InventoryUpdate,
        payload: Payload::Reference(player),
    }
}

/// The game's half of `FavoritesMenu`.
#[derive(Debug, Default)]
pub struct FavoritesMenu {
    /// The menu in the movie.
    root: Option<Object>,
    /// The cross with its places as parts.
    cross: Option<Colored>,
    /// The colors that the cross has.
    colors: GameColors,
    /// Keeps the player from what does not go with the menu.
    layer: Option<LayerId>,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::SHOWS_ITEMS | Features::DRAWS_CURSOR;
    let functions = ["useQuickkey", "closeMenu", "PlaySound"];
    let name = GameMenu::Favorites.text();
    let mut kind =
        MenuKind::new(name, ROOT, Depth::Standard, features, functions, |_| Box::new(FavoritesMenu::default()));
    kind.behavior.keys = Some(Context::Menu);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl FavoritesMenu {
    /// What the cross is drawn with.
    pub fn cross(&self) -> Option<&Colored> {
        self.cross.as_ref()
    }

    fn open<E: Host>(&mut self, payload: &Payload, reach: &mut Reach<'_, E>) {
        self.allow_little(reach);
        self.root = reach.movie.variable(ROOT).object().cloned();
        let Some(root) = self.root.clone() else { return };

        self.colors = reach.engine.colors();
        let menu = Clip::new(reach.movie, root.clone());
        let mut cross = Colored::new(reach.movie, menu, &self.colors);
        cross.paint(reach.movie, Tint::Hud, 1.0, &self.colors);
        if let Value::Object(places) = reach.movie.member(&root, "Cross_mc") {
            for place in Place::all() {
                let number = Value::from(place.number() as u32);
                let clip = reach.invoke(self, &places, "GetEntryClip", &[number]);
                if let Value::Object(clip) = clip {
                    let clip = Clip::new(reach.movie, clip);
                    cross.parts.push(Colored::new(reach.movie, clip, &self.colors));
                }
            }
        }
        self.cross = Some(cross);
        self.show_things(reach);
        if let Payload::Unsigned(place) = payload {
            reach.movie.set_member(&root, "selectedIndex", (*place).into());
        }
        reach.engine.play("UIPipBoyFavoriteMenuUp");
    }

    /// Lets the player only walk, look around, jump and use menus. Walking and attacking are for the cross, if the player
    /// has no gamepad.
    fn allow_little<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        const ALLOWED: Actions = Actions::MOVEMENT
            .union(Actions::LOOKING)
            .union(Actions::MENU)
            .union(Actions::FIGHTING)
            .union(Actions::JUMPING);

        let uses_gamepad = reach.engine.uses_gamepad();
        reach.behavior.features.set(Features::WALKING_IS_DIRECTION, !uses_gamepad);
        let layers = reach.engine.layers();
        self.layer = layers.allocate("Favorites Menu Input Layer");
        let Some(layer) = self.layer else { return };
        layers.set_actions(layer, Actions::all(), false, Sender::Menu);
        layers.set_actions(layer, ALLOWED, true, Sender::Menu);
        if !uses_gamepad {
            layers.set_actions(layer, Actions::MOVEMENT | Actions::FIGHTING, false, Sender::Menu);
        }
    }

    /// Tells the movie what is at each place.
    fn show_things<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let Some(root) = &self.root else { return };
        let Value::Object(list) = reach.movie.create_array(&[const { Value::Undefined }; PLACES]) else { return };
        for (place, shown) in favorites::shown(reach.engine.tree()).into_iter().enumerate() {
            let Some(shown) = shown else { continue };
            let Value::Object(thing) = reach.movie.create_object(None) else { continue };
            for (name, value) in shown {
                reach.movie.set_member(&thing, name, value);
            }
            reach.movie.set_member(&list, &place.to_string(), thing.into());
        }
        reach.movie.set_member(root, "favInfoArray", list.into());
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.play("UIPipBoyFavoriteMenuDown");
        if let Some(layer) = self.layer.take() {
            reach.engine.layers().release(layer);
        }
    }
}

impl<E: Host> Menu<E> for FavoritesMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let hide = Message { menu: GameMenu::Favorites.name(), kind: MessageKind::Hide, payload: Payload::None };
        match (function, arguments) {
            ("useQuickkey", [Value::Unsigned(_) | Value::Integer(_) | Value::Number(_)]) => {
                if let Some(place) = Place::new(arguments[0].integer()) {
                    // The favorites need the rest of the game for this. They are back before the thing is used, as that
                    // can change keys.
                    let mut favorites = std::mem::take(reach.engine.favorites());
                    let stack = favorites.prepare(place, reach.engine);
                    *reach.engine.favorites() = favorites;
                    if let Some(stack) = stack {
                        favorites::toggle(stack, reach.engine);
                    }
                }
                reach.engine.send(hide);
            }
            ("closeMenu", _) => reach.engine.send(hide),
            ("PlaySound", [Value::Text(sound)]) => reach.engine.play(sound),
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(&message.payload, reach),
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach),
            MessageKind::InventoryUpdate => {
                if message.payload == Payload::Reference(reach.engine.player()) {
                    self.show_things(reach);
                }
            }
            MessageKind::Update | MessageKind::ShowAgain | MessageKind::InputDeviceChanged | MessageKind::Custom => {
                return Reaction::PassOn;
            }
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        // The menu itself keeps the player from attacking, as that is how they choose with the mouse.
        let is_allowed = !action.is_forbidden || action.name.eq_ignore_ascii_case("PrimaryAttack");
        is_allowed && (action.is_new() || action.is_released())
    }

    fn update(&mut self, _seconds: f32, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if let Some(cross) = self.cross.as_mut().filter(|_| colors != self.colors) {
            self.colors = colors;
            cross.recolor(reach.movie, &colors);
        }
    }
}
