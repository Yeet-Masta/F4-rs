//! Which action a button stands for. That depends on what is on the screen, and the player can change it.

use std::array;

use f4_core::name::Name;
use f4_formats::{Error, Result, reader::Reader};

use super::{
    buttons::{Button, Device},
    event::{Meaning, Signal},
    layers::{Actions, Features, Layers},
    tables::{fields, hexadecimal, is_empty},
};

macro_rules! contexts {
    ($($(#[doc = $about:literal])* $name:ident,)*) => {
        /// What the player is doing, as far as it matters for what buttons mean.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Context {
            $($(#[doc = $about])* $name,)*
        }

        impl Context {
            /// All of them, in the order of the blocks in the control map.
            pub const ALL: [Self; 33] = [$(Self::$name,)*];
        }
    };
}
contexts! {
    /// Walking around in the world.
    Gameplay,
    /// Most menus: accept, cancel, and four directions.
    Menu,
    /// Menus that use the sticks.
    Sticks,
    /// Menus that use the other buttons of a gamepad.
    VirtualController,
    /// A pointer that the right stick moves.
    Cursor,
    /// A pointer that the left stick moves.
    LeftStickCursor,
    /// The console.
    Console,
    /// Text for developers.
    DebugText,
    /// Reading a book.
    Book,
    /// Pictures for developers.
    DebugOverlay,
    /// The free camera.
    FreeCamera,
    /// A map for developers.
    DebugMap,
    /// Picking a lock.
    Lockpicking,
    /// Choosing targets in V.A.T.S.
    Vats,
    /// Watching what was chosen in V.A.T.S.
    VatsPlayback,
    /// Something that can be used in several ways.
    MultiActivate,
    /// Building in a workshop.
    Workshop,
    /// Looking through a scope.
    Scope,
    /// Sitting, where one can wait.
    Sitting,
    /// Changing one's face and body.
    Looks,
    /// What a workshop has in addition.
    WorkshopAddition,
    /// The menu of a paused game.
    Pause,
    /// Choosing perks.
    LevelUp,
    /// Going from perk to perk.
    LevelUpPerks,
    /// The main menu.
    Main,
    /// The list of what is in a container that one looks at.
    QuickContainer,
    /// Looking at something with a special action.
    SpecialActivate,
    /// Looking at something with two actions.
    SecondActivate,
    /// The list of a container when a perk adds an action.
    QuickContainerPerk,
    /// Flying in a vertibird.
    Vertibird,
    /// Watching a video.
    Video,
    /// What the menu for robots has in addition.
    RobotAddition,
    /// The Creation Club.
    CreationClub,
}

/// That a button stands for an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// The name of the action.
    pub action: Name,
    /// The button, or [`Button::NONE`] if the player can give it one.
    pub button: Button,
    /// Which line of its context it comes from, counted from 0. The player's own controls are stored with it, and menus
    /// show actions in this order.
    pub line: u8,
    /// Whether the player can change the button.
    pub is_remappable: bool,
    /// Whether it always has the same button as an action of [`Context::Gameplay`].
    pub is_linked: bool,
    /// What has to be allowed for it. All groups together mean that it is always allowed.
    pub group: Actions,
}

impl Mapping {
    /// Stands for the button of a linked mapping until the other action's button is known.
    const UNRESOLVED: Button = Button(i32::MAX);
}

/// That an action always has the same button as another one in [`Context::Gameplay`].
#[derive(Clone, Copy, Debug)]
struct Link {
    context: Context,
    device: Device,
    action: Name,
    same_as: Name,
}

/// The mappings of one context, by [`Device`]. Each list is sorted by button.
type Lists = [Vec<Mapping>; Device::ALL.len()];

/// The control map, and what it depends on.
#[derive(Clone, Debug)]
pub struct Controls {
    /// By [`Context`].
    contexts: [Lists; Context::ALL.len()],
    /// As `contexts` was before the player changed anything.
    original: [Lists; Context::ALL.len()],
    /// In the order of the control map.
    links: Vec<Link>,
    /// The last one counts first.
    stack: Vec<Context>,
    /// How many places there are where the player types text. The keyboard has no other meaning then.
    text_fields: u32,
    /// Whether only the gamepad counts.
    pub uses_gamepad: bool,
    /// Whether the player cannot use things, whatever the layers say.
    pub forbids_activation: bool,
}

impl Controls {
    /// How many contexts there can be at once.
    const MOST_CONTEXTS: usize = 16;

    /// Reads a control map. It has a block of lines for each [`Context`], with an empty line between them.
    ///
    /// The columns of a line are the action, the buttons of each [`Device`], whether the player can change each of
    /// them, and the [groups](Actions). A device can have several buttons with commas between them. One that begins
    /// with `!` is the action whose button it is.
    ///
    /// # Errors
    ///
    /// If a line has too few columns.
    pub fn parse(map: &str) -> Result<Self> {
        let mut contexts: [Lists; Context::ALL.len()] = array::from_fn(|_| Lists::default());
        let mut links = Vec::new();
        let lines: Vec<_> = map.split('\n').collect();
        for (context, block) in Context::ALL.into_iter().zip(lines.split(|line| is_empty(line))) {
            for (line, text) in block.iter().filter(|line| !line.starts_with("//")).enumerate() {
                read_line(&mut contexts[context as usize], &mut links, context, line as u8, text)?;
            }
        }
        resolve(&mut contexts, &links);
        Ok(Self {
            original: contexts.clone(),
            contexts,
            links,
            stack: Vec::new(),
            text_fields: 0,
            uses_gamepad: false,
            forbids_activation: false,
        })
    }

    /// What `signal` means at the moment.
    pub fn meaning(&self, signal: &Signal, layers: &Layers) -> Meaning {
        let Some((device, button)) = signal.source() else { return Meaning::Nothing };
        let mut lists = self.stack.iter().rev().map(|&context| self.mappings(context, device));
        let Some(mapping) = lists.find_map(|list| find(list, button).ok().map(|index| &list[index])) else {
            return Meaning::Nothing;
        };
        if self.is_allowed(mapping, device, layers) {
            Meaning::Action(mapping.action)
        } else {
            Meaning::Forbidden(mapping.action)
        }
    }

    fn is_allowed(&self, mapping: &Mapping, device: Device, layers: &Layers) -> bool {
        let Mapping { group, .. } = *mapping;
        let is_always_allowed = group == Actions::all();
        if mapping.action == Name::new("Cursor") {
            layers.allow_features(Features::CURSOR)
        } else if Actions::CONSOLE.contains(group) {
            true
        } else if self.forbids_activation && group.contains(Actions::ACTIVATE) {
            false
        } else if self.uses_gamepad && device != Device::Gamepad {
            is_always_allowed
        } else {
            let is_typing = self.text_fields > 0 && device == Device::Keyboard;
            !is_typing && (is_always_allowed || layers.allow_actions(group))
        }
    }

    /// The mappings of a context, sorted by button.
    pub fn mappings(&self, context: Context, device: Device) -> &[Mapping] {
        &self.contexts[context as usize][device as usize]
    }

    /// The button of `device` for an action, in `context` if it has one there, otherwise in the first one that has it.
    pub fn button(&self, action: Name, device: Device, context: Option<Context>) -> Option<Button> {
        context.into_iter().chain(Context::ALL).find_map(|context| {
            let mapping = self.mappings(context, device).iter().find(|mapping| mapping.action == action)?;
            Some(mapping.button).filter(|&button| button != Button::NONE)
        })
    }

    /// Whether any button can mean this action at the moment.
    pub fn is_defined(&self, action: Name) -> bool {
        let mut lists = self.stack.iter().flat_map(|&context| &self.contexts[context as usize]);
        lists.any(|list| list.iter().any(|mapping| mapping.action == action))
    }

    /// Adds a context that counts before the others. But nothing goes on top of the console, and [`Context::Gameplay`]
    /// goes below everything.
    pub fn push(&mut self, context: Context) {
        if self.stack.len() >= Self::MOST_CONTEXTS {
            return;
        }
        let place = match self.stack.last() {
            Some(_) if context == Context::Gameplay => 0,
            Some(Context::Console) => self.stack.len() - 1,
            _ => self.stack.len(),
        };
        self.stack.insert(place, context);
    }

    /// Removes the context that was added last among those of this kind. Returns whether there was one.
    pub fn pop(&mut self, context: Context) -> bool {
        let place = self.stack.iter().rposition(|&other| other == context);
        place.map(|place| self.stack.remove(place)).is_some()
    }

    /// The contexts that count at the moment. The last one counts first.
    pub fn contexts(&self) -> &[Context] {
        &self.stack
    }

    /// Says that the player types text somewhere. Each call needs its own [`Self::end_text`].
    pub fn begin_text(&mut self) {
        self.text_fields += 1;
    }

    /// Ends what one call of [`Self::begin_text`] began.
    pub fn end_text(&mut self) {
        self.text_fields = self.text_fields.saturating_sub(1);
    }

    /// Gives an action another button. The action that had this button gets the old one in exchange.
    ///
    /// Keyboard and mouse belong together: what gets a key loses its button of the mouse, and the other way around.
    /// Returns whether both may be changed.
    pub fn remap(&mut self, action: Name, device: Device, button: Button) -> bool {
        let Some(mut exchange) = self.exchange(action, device, button) else { return false };
        let other = match device {
            Device::Keyboard => Some(Device::Mouse),
            Device::Mouse => Some(Device::Keyboard),
            Device::Gamepad => None,
        };
        if let Some(other) = other {
            // An action without a button there, such as `Quickkeys`, hands on the one of `device`, which does nothing.
            if let Some(unbound) = self.exchange(action, other, Button::NONE) {
                exchange.button = unbound.button;
            }
            if let Some(partner) = exchange.partner
                && exchange.button != Button::NONE
            {
                self.exchange(partner, other, exchange.button);
            }
        }
        resolve(&mut self.contexts, &self.links);
        true
    }

    /// Gives `action` the button, in the first context that has it, and the old one to the action that had it.
    fn exchange(&mut self, action: Name, device: Device, button: Button) -> Option<Exchange> {
        let mut lists = self.contexts.iter_mut().map(|lists| &mut lists[device as usize]);
        let (list, index) = lists.find_map(|list| {
            let index = list.iter().position(|mapping| mapping.action == action)?;
            Some((list, index))
        })?;
        let partner = if button == Button::NONE { None } else { find(list, button).ok() };
        let may_change = match partner {
            // The mouse itself and the right stick can move to another action, although the map says otherwise.
            Some(partner) if list[partner].action == Name::new("Look") => true,
            Some(partner) => list[index].is_remappable && list[partner].is_remappable,
            None => list[index].is_remappable,
        };
        if !may_change {
            return None;
        }
        let old = list[index].button;
        if let Some(partner) = partner {
            list[partner].button = old;
        }
        list[index].button = button;
        let partner = partner.map(|partner| list[partner].action);
        sort(list);
        Some(Exchange { partner, button: old })
    }

    /// Undoes everything that the player changed.
    pub fn reset(&mut self) {
        self.contexts = self.original.clone();
    }

    /// The player's own controls, as `ControlMap_Custom.txt` has them: a part for each [`Device`], in which each mapping
    /// that the player can change has its line and its button.
    pub fn custom(&self) -> Vec<u8> {
        let mut data = Vec::new();
        for list in &self.contexts[Context::Gameplay as usize] {
            let remappable: Vec<_> = list.iter().filter(|mapping| mapping.is_remappable).collect();
            data.push(CUSTOM_VERSION);
            // The original has 27 such actions, and there is room for 13,000.
            data.extend(((CUSTOM_HEADER + CUSTOM_ENTRY * remappable.len()) as u16).to_be_bytes());
            for mapping in remappable {
                data.push(mapping.line);
                data.extend(mapping.button.0.to_be_bytes());
            }
        }
        data
    }

    /// Takes over the player's own controls from the contents of `ControlMap_Custom.txt`. What is not in it stays.
    ///
    /// # Errors
    ///
    /// If the file ends too early. Nothing has changed then.
    pub fn apply_custom(&mut self, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let mut parts = [&[][..]; Device::ALL.len()];
        for part in &mut parts {
            let version: u8 = reader.read()?;
            let size = usize::from(u16::from_be_bytes(reader.read()?));
            let size = size.checked_sub(CUSTOM_HEADER).ok_or_else(|| reader.invalid("a part without a size"))?;
            let entries = reader.bytes(size)?;
            if version == CUSTOM_VERSION {
                *part = entries;
            }
        }
        for (list, entries) in self.contexts[Context::Gameplay as usize].iter_mut().zip(parts) {
            for &[line, ref button @ ..] in entries.as_chunks::<CUSTOM_ENTRY>().0 {
                if let Some(mapping) = list.iter_mut().find(|mapping| mapping.line == line)
                    && mapping.is_remappable
                {
                    mapping.button = Button(i32::from_be_bytes(*button));
                }
            }
            sort(list);
        }
        resolve(&mut self.contexts, &self.links);
        Ok(())
    }
}

/// The version of the parts of `ControlMap_Custom.txt`. Parts of other versions are ignored.
const CUSTOM_VERSION: u8 = 5;
/// The bytes of the version and the size of a part. The size counts them as well.
const CUSTOM_HEADER: usize = 3;
/// The bytes of a line's number and its button.
const CUSTOM_ENTRY: usize = 5;

/// What an action gave away for a button.
struct Exchange {
    /// The action that had the button before.
    partner: Option<Name>,
    /// The button that it got for it.
    button: Button,
}

/// Adds the mappings and links of a line of the control map.
fn read_line(lists: &mut Lists, links: &mut Vec<Link>, context: Context, line: u8, text: &str) -> Result<()> {
    let mut fields = fields(text);
    let mut next = || {
        let problem = || format!("a line of the control map with too few columns: {text:?}");
        fields.next().ok_or_else(|| Error::Invalid { position: 0, problem: problem() })
    };
    let action = Name::new(next()?);
    let buttons = [next()?, next()?, next()?];
    let is_remappable = [next()?, next()?, next()?].map(|column| !column.starts_with('0'));
    let group = next()
        .ok()
        .and_then(hexadecimal)
        .map_or(Actions::all(), |group| Actions::from_bits_retain(group.cast_unsigned()));

    for (device, (buttons, is_remappable)) in Device::ALL.into_iter().zip(buttons.into_iter().zip(is_remappable)) {
        let list = &mut lists[device as usize];
        let is_linked = buttons.starts_with('!');
        for button in buttons.split(',') {
            let button = if is_linked {
                let same_as = Name::new(button.strip_prefix('!').unwrap_or_default());
                links.push(Link { context, device, action, same_as });
                Mapping::UNRESOLVED
            } else {
                hexadecimal(button).map_or(Button::NONE, Button)
            };
            if button != Button::NONE || is_remappable {
                let (Ok(place) | Err(place)) = find(list, button);
                list.insert(place, Mapping { action, button, line, is_remappable, is_linked, group });
            }
        }
    }
    Ok(())
}

/// Gives linked mappings the button that the other action has now.
///
/// The lists are sorted after each, and not once at the end, as that decides about the order of equal buttons.
fn resolve(contexts: &mut [Lists; Context::ALL.len()], links: &[Link]) {
    for mapping in contexts.iter_mut().flatten().flatten().filter(|mapping| mapping.is_linked) {
        mapping.button = Mapping::UNRESOLVED;
    }
    for &Link { context, device, action, same_as } in links {
        let sources = &contexts[Context::Gameplay as usize][device as usize];
        let Some(button) = sources.iter().find(|source| source.action == same_as).map(|source| source.button) else {
            continue;
        };
        let list = &mut contexts[context as usize][device as usize];
        let is_open = |mapping: &&mut Mapping| mapping.action == action && mapping.button == Mapping::UNRESOLVED;
        if let Some(mapping) = list.iter_mut().find(is_open) {
            mapping.button = button;
            sort(list);
        }
    }
}

/// The place of a mapping with this button in a sorted list, or the place where one would belong.
///
/// Which one it is if there are several decides what the button does, so this looks at them in the order of the original,
/// which [`slice::binary_search`] does not promise.
fn find(list: &[Mapping], button: Button) -> Result<usize, usize> {
    let mut range = 0..list.len();
    while !range.is_empty() {
        let middle = range.start + (range.len() - 1) / 2;
        match button.cmp(&list[middle].button) {
            std::cmp::Ordering::Less => range.end = middle,
            std::cmp::Ordering::Greater => range.start = middle + 1,
            std::cmp::Ordering::Equal => return Ok(middle),
        }
    }
    Err(range.start)
}

/// Sorts by button. Mappings with the same button end up in the order that the original gives them, for the reason that
/// [`find`] has.
fn sort(list: &mut [Mapping]) {
    if list.len() < 2 {
        return;
    }
    let (mut low, mut high) = (0, list.len() - 1);
    while low < high {
        while low < high && list[high].button > list[0].button {
            high -= 1;
        }
        while low < high && list[low].button <= list[0].button {
            low += 1;
        }
        list.swap(low, high);
    }
    list.swap(0, high);
    let (before, rest) = list.split_at_mut(high);
    sort(before);
    sort(&mut rest[1..]);
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Context, Controls};
    use crate::input::{
        buttons::{Button, Device},
        event::{Meaning, Press, Signal},
        layers::{Actions, Layers, Sender},
    };

    const MAP: &str = "\
Forward\t\t0x57\t0xff\t0xff\t1\t1\t0\t0x1
Look\t0xff\t0xa00\t0x000c\t0\t0\t0\t0x2
// a comment
Activate\t0x45\t0xff\t0x1000\t1\t1\t1\t0x04
Attack\t0xff\t0x0\t0x000a\t1\t1\t1\t0x40
Save\t0x74\t0xff\t0xff\t1\t0\t0

Accept\t0x0d,0x45\t0xff\t0x1000\t0\t0\t0\t0x8
Take\t!Activate\t!Activate\t!Activate\t0\t0\t0\t0xC
";

    fn controls() -> Controls {
        let mut controls = Controls::parse(MAP).unwrap();
        controls.push(Context::Gameplay);
        controls
    }

    fn meaning(controls: &Controls, layers: &Layers, device: Device, button: i32) -> Meaning {
        let press = Press { device, button: Button(button), value: 1.0, held: 0.0 };
        controls.meaning(&Signal::Button(press), layers)
    }

    fn keys(controls: &Controls, device: Device) -> Vec<(&str, i32)> {
        let list = controls.mappings(Context::Gameplay, device).iter();
        list.map(|mapping| (&*mapping.action as &str, mapping.button.0)).collect()
    }

    fn action(name: &str) -> Meaning {
        Meaning::Action(Name::new(name))
    }

    #[test]
    fn lines_become_mappings() {
        let controls = controls();
        let expected = [("Activate", 0x45), ("Forward", 0x57), ("Save", 0x74), ("Attack", 0xff)];
        assert_eq!(keys(&controls, Device::Keyboard), expected);
        let save = &controls.mappings(Context::Gameplay, Device::Keyboard)[2];
        assert_eq!((save.line, save.is_remappable, save.group), (4, true, Actions::all()));
        assert!(Controls::parse("Forward\t0x57\t0xff\n").is_err());
    }

    #[test]
    fn the_last_context_counts_first() {
        let layers = Layers::default();
        let mut controls = controls();
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x45), action("Activate"));
        controls.push(Context::Menu);
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x57), action("Forward"));
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x0d), action("Accept"));
        assert_ne!(meaning(&controls, &layers, Device::Keyboard, 0x45), action("Activate"));
        assert!(controls.pop(Context::Menu) && !controls.pop(Context::Menu));
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x0d), Meaning::Nothing);
    }

    #[test]
    fn nothing_goes_on_top_of_the_console() {
        let mut controls = controls();
        for context in [Context::Console, Context::Menu, Context::Gameplay] {
            controls.push(context);
        }
        let expected = [Context::Gameplay, Context::Gameplay, Context::Menu, Context::Console];
        assert_eq!(controls.contexts(), expected);
    }

    #[test]
    fn what_is_forbidden_keeps_its_name() {
        let mut layers = Layers::default();
        let layer = layers.allocate("").unwrap();
        layers.set_actions(layer, Actions::MOVEMENT, false, Sender::Nobody);
        let mut controls = controls();
        let forward = Meaning::Forbidden(Name::new("Forward"));
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x57), forward);
        controls.uses_gamepad = true;
        let activate = Meaning::Forbidden(Name::new("Activate"));
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x45), activate);
        assert_eq!(meaning(&controls, &layers, Device::Gamepad, 0x1000), action("Activate"));
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x74), action("Save"));
        controls.uses_gamepad = false;
        controls.begin_text();
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x45), activate);
        controls.end_text();
        assert_eq!(meaning(&controls, &layers, Device::Keyboard, 0x45), action("Activate"));
    }

    #[test]
    fn a_new_button_is_exchanged_for_the_old_one() {
        let mut controls = controls();
        // `Activate` gets the left mouse button, and `Attack` the key that it had.
        assert!(controls.remap(Name::new("Activate"), Device::Mouse, Button(0)));
        let expected = [("Attack", 0x45), ("Forward", 0x57), ("Save", 0x74), ("Activate", 0xff)];
        assert_eq!(keys(&controls, Device::Keyboard), expected);
        assert_eq!(controls.button(Name::new("Activate"), Device::Mouse, None), Some(Button(0)));
        assert_eq!(controls.button(Name::new("Attack"), Device::Mouse, None), None);
        assert_eq!(controls.button(Name::new("Take"), Device::Mouse, None), Some(Button(0)), "it follows `Activate`");
        controls.reset();
        assert_eq!(controls.button(Name::new("Take"), Device::Keyboard, None), Some(Button(0x45)));
    }

    #[test]
    fn what_the_player_changed_is_stored_by_line() {
        let mut controls = controls();
        assert!(controls.remap(Name::new("Forward"), Device::Keyboard, Button(0x26)));
        let custom = controls.custom();
        let keyboard = b"\x05\0\x17\0\0\0\0\x26\x02\0\0\0\x45\x04\0\0\0\x74\x03\0\0\0\xff";
        assert_eq!(custom[..keyboard.len()], *keyboard);

        let mut again = super::tests::controls();
        again.apply_custom(&custom).unwrap();
        assert_eq!(keys(&again, Device::Keyboard), keys(&controls, Device::Keyboard));
        assert!(again.apply_custom(&custom[..30]).is_err());
        assert!(again.apply_custom(b"\x05\0\x02").is_err());
        again.apply_custom(b"\x04\0\x08\x02\0\0\0\x01\x05\0\x03\x05\0\x03").unwrap();
        assert_eq!(keys(&again, Device::Keyboard), keys(&controls, Device::Keyboard), "another version");
    }
}
