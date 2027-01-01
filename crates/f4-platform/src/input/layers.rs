//! What the player may do at the moment. Quests and menus forbid things in layers, so that they do not have to know
//! about each other: something is allowed if every layer allows it.

use std::{collections::BTreeMap, mem};

use bitflags::bitflags;
use f4_formats::{
    Result,
    reader::{Reader, text},
};

bitflags! {
    /// Groups of actions in the control map. Bits without a name are kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Actions: u32 {
        /// Walking and running.
        const MOVEMENT = 1;
        /// Turning the camera.
        const LOOKING = 1 << 1;
        /// Using what one looks at.
        const ACTIVATE = 1 << 2;
        /// Menus, also those that open with a single key.
        const MENU = 1 << 3;
        /// The console. What belongs only to this group is never forbidden.
        const CONSOLE = 1 << 4;
        /// Changing between first and third person.
        const POINT_OF_VIEW = 1 << 5;
        /// Attacks, drawing a weapon and V.A.T.S.
        const FIGHTING = 1 << 6;
        /// Sneaking.
        const SNEAKING = 1 << 7;
        /// The Pip-Boy and the keys for its pages.
        const PIPBOY = 1 << 8;
        /// Moving the camera with the mouse's wheel.
        const WHEEL_ZOOM = 1 << 9;
        /// Jumping.
        const JUMPING = 1 << 10;
        /// V.A.T.S. Nothing in the control map is in this group.
        const VATS = 1 << 11;

        const _ = !0;
    }

    /// Things that are not single actions. Bits without a name are kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Features: u32 {
        /// The pages of the journal.
        const JOURNAL = 1;
        /// Using what one looks at.
        const ACTIVATION = 1 << 1;
        /// Fast travel.
        const FAST_TRAVEL = 1 << 2;
        /// Changing between first and third person.
        const POINT_OF_VIEW = 1 << 3;
        /// V.A.T.S.
        const VATS = 1 << 4;
        /// Favorites.
        const FAVORITES = 1 << 5;
        /// The light of the Pip-Boy.
        const PIPBOY_LIGHT = 1 << 6;
        /// Holding the key for using things to carry one.
        const CARRYING = 1 << 7;
        /// Running.
        const RUNNING = 1 << 8;
        /// The pointer of menus.
        const CURSOR = 1 << 9;
        /// Sprinting.
        const SPRINTING = 1 << 10;

        const _ = !0;
    }
}

impl Actions {
    /// What the console calls those groups that have a name.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        const NAMES: [(Actions, &str); 12] = [
            (Actions::MOVEMENT, "Movement"),
            (Actions::LOOKING, "Looking"),
            (Actions::ACTIVATE, "Activate"),
            (Actions::MENU, "Menu"),
            (Actions::CONSOLE, "Console"),
            (Actions::POINT_OF_VIEW, "POV Switch"),
            (Actions::FIGHTING, "Fighting"),
            (Actions::SNEAKING, "Sneaking"),
            (Actions::PIPBOY, "Main Four Menu"),
            (Actions::WHEEL_ZOOM, "Wheel Zoom"),
            (Actions::JUMPING, "Jumping"),
            (Actions::VATS, "VATS"),
        ];
        NAMES.into_iter().filter(move |&(group, _)| self.contains(group)).map(|(_, name)| name)
    }
}

impl Features {
    /// What the console calls those that have a name.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        const NAMES: [(Features, &str); 11] = [
            (Features::JOURNAL, "Journal Tabs"),
            (Features::ACTIVATION, "Activation"),
            (Features::FAST_TRAVEL, "Fast Travel"),
            (Features::POINT_OF_VIEW, "POV Change"),
            (Features::VATS, "VATS"),
            (Features::FAVORITES, "Favorites"),
            (Features::PIPBOY_LIGHT, "Pipboy Light"),
            (Features::CARRYING, "Z Key"),
            (Features::RUNNING, "Running"),
            (Features::CURSOR, "Cursor"),
            (Features::SPRINTING, "Sprinting"),
        ];
        NAMES.into_iter().filter(move |&(feature, _)| self.contains(feature)).map(|(_, name)| name)
    }
}

/// A set of things that the player may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Allowed {
    /// The actions among them.
    pub actions: Actions,
    /// Everything else.
    pub features: Features,
}

impl Allowed {
    /// Everything.
    pub const ALL: Self = Self { actions: Actions::all(), features: Features::all() };
    /// Nothing.
    pub const NONE: Self = Self { actions: Actions::empty(), features: Features::empty() };
}

/// The number of a layer. Scripts and saves know layers by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId(pub u32);

/// Who changed what is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sender {
    /// Nobody in particular.
    Nobody,
    /// The game itself.
    Gameplay,
    /// A menu.
    Menu,
    /// A script.
    Script,
}

/// Something that others may want to know about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Other actions are allowed than before.
    Actions {
        /// What was allowed.
        before: Actions,
        /// What is allowed.
        now: Actions,
        /// Who did it.
        sender: Sender,
    },
    /// Other features are allowed than before.
    Features {
        /// What was allowed.
        before: Features,
        /// What is allowed.
        now: Features,
        /// Who did it.
        sender: Sender,
    },
    /// Nobody holds this layer any more.
    Freed(LayerId),
}

/// One layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// What it allows.
    pub allowed: Allowed,
    /// What it is for, to find out who forbids something.
    pub name: String,
    holders: u32,
}

impl Default for Layer {
    fn default() -> Self {
        Self { allowed: Allowed::ALL, name: String::new(), holders: 0 }
    }
}

/// All layers.
#[derive(Clone, Debug)]
pub struct Layers {
    /// Those that somebody holds, or that a save says something about. All others allow everything.
    layers: BTreeMap<LayerId, Layer>,
    /// How many layers there can be.
    count: u32,
    /// What every held layer allows.
    combined: Allowed,
    /// What is allowed whatever the layers say.
    forced: Allowed,
    /// Whether a game is saved or loaded, when nobody gets a new layer.
    pub is_locked: bool,
    changes: Vec<Change>,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            layers: BTreeMap::new(),
            count: Self::USUAL_COUNT,
            combined: Allowed::ALL,
            forced: Allowed::NONE,
            is_locked: false,
            changes: Vec::new(),
        }
    }
}

impl Layers {
    /// How many layers there are, unless a save has more.
    const USUAL_COUNT: u32 = 100;
    /// The only version of their part of a save.
    const VERSION: u16 = 1;

    /// Gives out the first layer that nobody holds. It allows everything so far.
    ///
    /// There is none if all are held, or while they are [locked](Self::is_locked).
    pub fn allocate(&mut self, name: &str) -> Option<LayerId> {
        if self.is_locked {
            return None;
        }
        let id = (0..self.count).map(LayerId).find(|&id| !self.is_held(id))?;
        self.layers.insert(id, Layer { name: name.into(), holders: 1, ..Layer::default() });
        Some(id)
    }

    /// Adds somebody who holds a layer, such as a script from a save. Returns whether there is such a layer.
    pub fn hold(&mut self, id: LayerId) -> bool {
        if id.0 >= self.count {
            return false;
        }
        self.layers.entry(id).or_default().holders += 1;
        self.combine(Sender::Nobody);
        true
    }

    /// Takes one holder away. Without any, the layer does not forbid anything any more, and can be given out again.
    pub fn release(&mut self, id: LayerId) {
        let Some(layer) = self.layers.get_mut(&id).filter(|layer| layer.holders > 0) else { return };
        layer.holders -= 1;
        if layer.holders == 0 {
            self.layers.remove(&id);
            self.combine(Sender::Nobody);
            self.changes.push(Change::Freed(id));
        }
    }

    /// Whether somebody holds this layer.
    pub fn is_held(&self, id: LayerId) -> bool {
        self.layers.get(&id).is_some_and(|layer| layer.holders > 0)
    }

    /// The layers that somebody holds.
    pub fn held(&self) -> impl Iterator<Item = (LayerId, &Layer)> {
        self.layers.iter().filter(|(_, layer)| layer.holders > 0).map(|(&id, layer)| (id, layer))
    }

    /// What one layer allows. That is nothing for a layer that cannot be.
    pub fn allowed_by(&self, id: LayerId) -> Allowed {
        if id.0 >= self.count {
            return Allowed::NONE;
        }
        self.layers.get(&id).map_or(Allowed::ALL, |layer| layer.allowed)
    }

    /// Lets a layer allow these actions, or not.
    pub fn set_actions(&mut self, id: LayerId, actions: Actions, is_allowed: bool, sender: Sender) {
        self.change(id, sender, |allowed| allowed.actions.set(actions, is_allowed));
    }

    /// Lets a layer allow these features, or not.
    pub fn set_features(&mut self, id: LayerId, features: Features, is_allowed: bool, sender: Sender) {
        self.change(id, sender, |allowed| allowed.features.set(features, is_allowed));
    }

    /// Lets a layer allow everything again.
    pub fn reset(&mut self, id: LayerId) {
        self.change(id, Sender::Nobody, |allowed| *allowed = Allowed::ALL);
    }

    /// Whether every layer allows all of these actions. One that is [forced](Self::force) is enough.
    pub fn allow_actions(&self, actions: Actions) -> bool {
        self.forced.actions.intersects(actions) || self.combined.actions.contains(actions)
    }

    /// Whether every layer allows all of these features. One that is [forced](Self::force) is enough.
    pub fn allow_features(&self, features: Features) -> bool {
        self.forced.features.intersects(features) || self.combined.features.contains(features)
    }

    /// Allows something whatever the layers say, or ends that.
    pub fn force(&mut self, allowed: Allowed, is_forced: bool) {
        self.forced.actions.set(allowed.actions, is_forced);
        self.forced.features.set(allowed.features, is_forced);
    }

    /// What is allowed whatever the layers say.
    pub fn forced(&self) -> Allowed {
        self.forced
    }

    /// What has changed since the last call.
    pub fn take_changes(&mut self) -> Vec<Change> {
        mem::take(&mut self.changes)
    }

    /// Lets every layer allow everything and ends what is [forced](Self::force), as before a game is loaded. Those who hold
    /// a layer keep it.
    pub fn revert(&mut self) {
        self.count = Self::USUAL_COUNT;
        self.layers.retain(|id, layer| id.0 < Self::USUAL_COUNT && layer.holders > 0);
        for layer in self.layers.values_mut() {
            *layer = Layer { holders: layer.holders, ..Layer::default() };
        }
        self.combined = Allowed::ALL;
        self.forced = Allowed::NONE;
    }

    /// Their part of a save.
    pub fn save(&self) -> Vec<u8> {
        let held: Vec<_> = self.held().collect();
        let mut data = Self::VERSION.to_le_bytes().to_vec();
        data.extend(held.last().map_or(0, |(id, _)| id.0).to_le_bytes());
        data.extend((held.len() as u32).to_le_bytes());
        for (id, layer) in held {
            data.extend(id.0.to_le_bytes());
            data.extend(layer.allowed.actions.bits().to_le_bytes());
            data.extend(layer.allowed.features.bits().to_le_bytes());
            let length = u16::try_from(layer.name.len()).unwrap_or(u16::MAX);
            data.extend(length.to_le_bytes());
            data.extend(&layer.name.as_bytes()[..usize::from(length)]);
        }
        data
    }

    /// Reads their part of a save. What it forbids counts as soon as somebody [holds](Self::hold) the layer, which those
    /// do who held it when the game was saved.
    ///
    /// # Errors
    ///
    /// If it is of another version, or is not as the game writes it. Nothing has changed then.
    pub fn load(&mut self, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let version: u16 = reader.read()?;
        if version > Self::VERSION {
            return Err(reader.invalid(format!("version {version} of the layers that forbid things")));
        }
        let last: u32 = reader.read()?;
        let count = self.count.max(last.saturating_add(1));
        let mut loaded = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            let id: u32 = reader.read()?;
            if id >= count {
                return Err(reader.invalid(format!("layer {id} of {count}")));
            }
            let actions = Actions::from_bits_retain(reader.read()?);
            let features = Features::from_bits_retain(reader.read()?);
            let length: u16 = reader.read()?;
            let name = text(reader.bytes(length.into())?).into_owned();
            loaded.push((LayerId(id), Allowed { actions, features }, name));
        }
        reader.finish()?;

        self.count = count;
        for (id, allowed, name) in loaded {
            let layer = self.layers.entry(id).or_default();
            *layer = Layer { allowed, name, holders: layer.holders };
        }
        self.combined = self.combination();
        Ok(())
    }

    fn change(&mut self, id: LayerId, sender: Sender, change: impl FnOnce(&mut Allowed)) {
        if id.0 < self.count {
            change(&mut self.layers.entry(id).or_default().allowed);
            self.combine(sender);
        }
    }

    fn combination(&self) -> Allowed {
        self.held().fold(Allowed::ALL, |all, (_, layer)| Allowed {
            actions: all.actions & layer.allowed.actions,
            features: all.features & layer.allowed.features,
        })
    }

    /// Finds out again what all layers allow, and notes what is new.
    fn combine(&mut self, sender: Sender) {
        let now = self.combination();
        let before = mem::replace(&mut self.combined, now);
        if before.actions != now.actions {
            self.changes.push(Change::Actions { before: before.actions, now: now.actions, sender });
        }
        if before.features != now.features {
            self.changes.push(Change::Features { before: before.features, now: now.features, sender });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Actions, Allowed, Change, Features, LayerId, Layers, Sender};

    #[test]
    fn everybody_has_to_allow_it() {
        let mut layers = Layers::default();
        let [first, second] = ["first", "second"].map(|name| layers.allocate(name).unwrap());
        assert_eq!((first, second), (LayerId(0), LayerId(1)));
        layers.set_actions(first, Actions::JUMPING, false, Sender::Script);
        layers.set_actions(second, Actions::JUMPING | Actions::MENU, false, Sender::Menu);
        layers.release(second);
        assert!(!layers.allow_actions(Actions::JUMPING));
        assert!(layers.allow_actions(Actions::MENU));
        layers.release(first);
        assert!(layers.allow_actions(Actions::JUMPING));

        let changes = layers.take_changes();
        let now = |change: &Change| match *change {
            Change::Actions { before, now, sender } => (before ^ now, sender),
            _ => (Actions::empty(), Sender::Nobody),
        };
        let jumping = Actions::JUMPING;
        let expected = [
            (jumping, Sender::Script),
            (Actions::MENU, Sender::Menu),
            (Actions::MENU, Sender::Nobody),
            (Actions::empty(), Sender::Nobody),
            (jumping, Sender::Nobody),
            (Actions::empty(), Sender::Nobody),
        ];
        assert_eq!(changes.iter().map(now).collect::<Vec<_>>(), expected);
        assert_eq!(changes[3], Change::Freed(second));
    }

    #[test]
    fn one_forced_action_is_enough() {
        let mut layers = Layers::default();
        let id = layers.allocate("").unwrap();
        layers.set_actions(id, Actions::all(), false, Sender::Nobody);
        layers.force(Allowed { actions: Actions::MENU, features: Features::empty() }, true);
        assert!(layers.allow_actions(Actions::MENU | Actions::MOVEMENT));
        assert!(!layers.allow_actions(Actions::MOVEMENT));
    }

    #[test]
    fn there_is_a_last_layer() {
        let mut layers = Layers::default();
        assert!((0..100).all(|id| layers.allocate("") == Some(LayerId(id))));
        assert_eq!(layers.allocate(""), None);
        layers.release(LayerId(42));
        assert_eq!(layers.allocate(""), Some(LayerId(42)));
        layers.release(LayerId(42));
        layers.is_locked = true;
        assert_eq!(layers.allocate(""), None);
    }

    #[test]
    fn a_save_has_its_bytes_in_this_order() {
        let mut layers = Layers::default();
        layers.allocate("");
        let id = layers.allocate("MQ101").unwrap();
        layers.release(LayerId(0));
        layers.set_actions(id, Actions::MOVEMENT, false, Sender::Script);
        layers.set_features(id, Features::VATS, false, Sender::Script);
        let expected = b"\x01\0\x01\0\0\0\x01\0\0\0\x01\0\0\0\xfe\xff\xff\xff\xef\xff\xff\xff\x05\0MQ101";
        assert_eq!(layers.save(), expected);
    }

    #[test]
    fn what_was_loaded_counts_once_it_is_held() {
        let data = b"\x01\0\xc8\0\0\0\x01\0\0\0\xc8\0\0\0\xfe\xff\xff\xff\xff\xff\xff\xff\0\0";
        let mut layers = Layers::default();
        layers.load(data).unwrap();
        assert!(layers.allow_actions(Actions::MOVEMENT));
        assert!(layers.hold(LayerId(200)) && !layers.hold(LayerId(201)));
        assert!(!layers.allow_actions(Actions::MOVEMENT));
        layers.revert();
        assert!(layers.allow_actions(Actions::MOVEMENT) && !layers.is_held(LayerId(200)));

        assert!(layers.load(&data[..20]).is_err());
        assert!(layers.load(b"\x02\0").is_err());
        assert!(layers.load(b"\x01\0\0\0\0\0\x01\0\0\0\x64\0\0\0\0\0\0\0\0\0\0\0\0\0").is_err(), "a layer too high");
    }
}
