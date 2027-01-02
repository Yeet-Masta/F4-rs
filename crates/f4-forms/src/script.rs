//! The scripts of forms, and the values that their properties begin with.

use f4_core::name::Name;
use f4_formats::{plugin::Tag, reader::text};

use crate::{FormId, record::Field};

pub mod extra;

/// All that a form gives to scripts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scripts {
    /// The scripts that are on the form itself. No two have the same name.
    pub attached: Vec<Script>,
    /// Functions that run when something happens to a quest, a scene and the like.
    pub fragments: Option<Fragments>,
    /// The scripts of a quest's aliases.
    pub aliases: Vec<(Object, Vec<Script>)>,
}

/// A script on a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    /// The name of the script.
    pub name: Name,
    /// How it differs from the script of the same name on the form that this one is based on.
    pub change: Change,
    /// What its properties begin with. No two have the same name.
    pub properties: Vec<Property>,
}

/// What a property of a script, or a member of a struct, begins with.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// Its name.
    pub name: Name,
    /// How it differs from what the form has that this one is based on.
    pub change: Change,
    /// The value.
    pub value: Value,
}

/// How something differs from the same on the form that this one is based on, such as a person from the type of person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Nothing there is used.
    New,
    /// It takes the place of a part of it.
    Edited,
    /// It is the same.
    Inherited,
    /// It is not here.
    Removed,
}

/// The value of a property.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// None at all.
    None,
    /// A form or an alias of a quest.
    Object(Option<Object>),
    /// Text.
    Text(String),
    /// A whole number.
    Integer(i32),
    /// Any number.
    Number(f32),
    /// Yes or no.
    Bool(bool),
    /// Values with names. None of them is a struct.
    Struct(Vec<Property>),
    /// Values of the same type, at least one.
    List(Vec<Value>),
}

/// Something that scripts can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Object {
    /// The form, or the quest with the alias.
    pub form: FormId,
    /// The number of the alias in the quest.
    pub alias: Option<u16>,
}

/// Functions of a script that run when something happens to a form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fragments {
    /// The script with the functions.
    pub script: Option<Script>,
    /// The functions. No two are for the same event.
    pub functions: Vec<Fragment>,
}

/// A function that runs when something happens to a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Fragment {
    /// When it runs.
    pub event: Event,
    /// The name of the script.
    pub script: Name,
    /// The name of the function.
    pub function: Name,
}

/// What a [`Fragment`] waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// A quest comes to a stage.
    Stage {
        /// The number of the stage.
        stage: u32,
        /// Which of the stage's entries in the journal it belongs to.
        entry: u32,
    },
    /// A line, a scene or a package begins.
    Begin,
    /// A line, a scene or a package ends.
    End,
    /// A package takes the place of another one.
    Change,
    /// An action of a scene, by its number.
    Action(u32),
    /// A phase of a scene begins.
    PhaseBegin(u32),
    /// A phase of a scene ends.
    PhaseEnd(u32),
    /// Somebody chooses this entry of a perk.
    PerkEntry(u32),
    /// Somebody chooses this item in the menu of a terminal.
    MenuItem(u32),
}

impl Scripts {
    /// The first version of the editor's format whose records have scripts that the game reads.
    const FIRST: u16 = 0x12;
    /// The game ignores longer fields.
    const LONGEST: usize = 0x10_0000;

    /// Reads the field of a record that is called `tag`. Gives nothing if the field is broken. What comes before the
    /// problem is kept, as in the original, which then goes on with whatever comes next.
    pub(crate) fn read(&mut self, tag: Tag, field: &mut Field<'_>) -> Option<()> {
        if field.version < Self::FIRST || field.left() > Self::LONGEST {
            return None;
        }
        if field.left() == 0 {
            field.skip();
            return Some(());
        }
        let handles = read_scripts(field, &mut self.attached)?;
        if field.left() == 0 {
            return Some(());
        }
        let fragments = self.fragments.get_or_insert_default();
        match &tag.0 {
            b"QUST" => {
                fragments.read(tag, handles, field)?;
                for _ in 0..field.number::<u16>()? {
                    let alias = Object::read(handles, field)??;
                    let mut scripts = Vec::new();
                    let result = read_scripts(field, &mut scripts);
                    self.aliases.push((alias, scripts));
                    result?;
                }
            }
            b"INFO" | b"SCEN" | b"PACK" | b"PERK" | b"TERM" => fragments.read(tag, handles, field)?,
            _ => self.fragments = None,
        }
        Some(())
    }
}

/// Reads scripts, which take the place of those with the same names. Gives how the numbers of forms are written.
fn read_scripts(field: &mut Field<'_>, scripts: &mut Vec<Script>) -> Option<u16> {
    let version: u16 = field.number()?;
    if version < 5 {
        return None;
    }
    let handles = field.number()?;
    for _ in 0..field.number::<u16>()? {
        let mut script = None;
        let result = Script::read(handles, field, &mut script);
        if let Some(script) = script {
            replace(scripts, script, |script| script.name);
        }
        result?;
    }
    Some(handles)
}

/// Puts `new` in the place of the item with the same key, or at the end.
fn replace<T, K: PartialEq>(items: &mut Vec<T>, new: T, key: impl Fn(&T) -> K) {
    match items.iter_mut().find(|item| key(item) == key(&new)) {
        Some(old) => *old = new,
        None => items.push(new),
    }
}

/// Reads text with its length before it.
fn read_text(field: &mut Field<'_>) -> Option<String> {
    let length: u16 = field.number()?;
    Some(text(field.bytes(length.into())?).into_owned())
}

fn read_name(field: &mut Field<'_>) -> Option<Name> {
    read_text(field).map(|name| Name::new(&name))
}

impl Change {
    fn read(field: &mut Field<'_>) -> Option<Self> {
        Some(match field.number::<u8>()? {
            0 => Self::New,
            1 => Self::Edited,
            2 => Self::Inherited,
            3 => Self::Removed,
            _ => return None,
        })
    }
}

impl Script {
    /// Reads a script into `script`. There is none if its name is empty.
    fn read(handles: u16, field: &mut Field<'_>, script: &mut Option<Self>) -> Option<()> {
        let name = read_name(field)?;
        if name.is_empty() {
            return Some(());
        }
        let change = Change::read(field)?;
        let count: u16 = field.number()?;
        let script = script.insert(Self { name, change, properties: Vec::new() });
        for _ in 0..count {
            let property = Property::read(handles, field, false)?;
            replace(&mut script.properties, property, |property| property.name);
        }
        Some(())
    }
}

impl Property {
    fn read(handles: u16, field: &mut Field<'_>, is_member: bool) -> Option<Self> {
        let name = read_name(field)?;
        let kind: u8 = field.number()?;
        let change = Change::read(field)?;
        let value = match kind.checked_sub(10) {
            Some(kind @ 1..) => {
                let mut values = Vec::new();
                for _ in 0..field.number::<u32>()? {
                    values.push(Value::read(kind, handles, field, is_member)?);
                }
                // An empty list is none at all, as in the original.
                if values.is_empty() { Value::None } else { Value::List(values) }
            }
            _ => Value::read(kind, handles, field, is_member)?,
        };
        Some(Self { name, change, value })
    }
}

impl Value {
    fn read(kind: u8, handles: u16, field: &mut Field<'_>, is_member: bool) -> Option<Self> {
        Some(match kind {
            0 => Self::None,
            1 => Self::Object(Object::read(handles, field)?),
            2 => Self::Text(read_text(field)?),
            3 => Self::Integer(field.number()?),
            4 => Self::Number(field.number()?),
            5 => Self::Bool(field.number::<u8>()? != 0),
            // The language of the scripts has no structs in structs. The original reads them, as deep as they go.
            7 if !is_member => {
                let mut members = Vec::new();
                for _ in 0..field.number::<u32>()? {
                    replace(&mut members, Property::read(handles, field, true)?, |member| member.name);
                }
                Self::Struct(members)
            }
            _ => return None,
        })
    }
}

impl Object {
    /// The number that says that something is not an alias.
    const NO_ALIAS: u16 = u16::MAX;

    /// Reads an object, or that there is none.
    fn read(handles: u16, field: &mut Field<'_>) -> Option<Option<Self>> {
        let (form, alias) = if handles < 2 {
            // The original does not translate this old number of a form, which is right only for forms of the first
            // plugin.
            let form = FormId(field.number()?);
            let [alias, kind]: [u16; 2] = field.number()?;
            (form, (kind == 0).then_some(alias)?)
        } else {
            // The other kinds of objects exist only in the running game.
            let [kind, alias]: [u16; 2] = field.number()?;
            if kind != 0 || field.left() < 4 {
                return None;
            }
            (field.number_and_form().1, alias)
        };
        let alias = (alias != Self::NO_ALIAS).then_some(alias);
        Some((form != FormId(0) || alias.is_some()).then_some(Self { form, alias }))
    }
}

impl Fragments {
    fn read(&mut self, tag: Tag, handles: u16, field: &mut Field<'_>) -> Option<()> {
        let version: u8 = field.number()?;
        let is_terminal = tag.0 == *b"TERM";
        if version < 2 && !is_terminal {
            return None;
        }
        // For these, a number says how many functions there are. For others, its bits say which.
        let (count, flags) = match &tag.0 {
            b"QUST" => (field.number()?, 0),
            b"PERK" | b"TERM" => (0, 0),
            _ => (0, field.number::<u8>()?),
        };
        if version < 3 && !is_terminal {
            // The name of the script, which each function has too.
            read_text(field)?;
        } else {
            Script::read(handles, field, &mut self.script)?;
        }
        for (bit, event) in [Event::Begin, Event::End, Event::Change].into_iter().enumerate() {
            // Only packages have the third.
            if flags & 1 << bit != 0 && (event != Event::Change || tag.0 == *b"PACK") {
                self.read_function(event, field)?;
            }
        }
        let count: u16 = match &tag.0 {
            b"SCEN" | b"PERK" | b"TERM" => field.number()?,
            _ => count,
        };
        for _ in 0..count {
            let kind = if tag.0 == *b"SCEN" { field.number::<u8>()? } else { 0 };
            let number = field.number()?;
            let event = match (&tag.0, kind) {
                (b"QUST", _) => Event::Stage { stage: number, entry: field.number()? },
                (b"PERK", _) => Event::PerkEntry(number),
                (b"TERM", _) => Event::MenuItem(number),
                (_, 0) => Event::Action(number),
                (_, 1) => Event::PhaseBegin(number),
                (_, 2) => Event::PhaseEnd(number),
                _ => return None,
            };
            self.read_function(event, field)?;
        }
        Some(())
    }

    fn read_function(&mut self, event: Event, field: &mut Field<'_>) -> Option<()> {
        // The original ignores this byte, which is 1 everywhere.
        field.number::<u8>()?;
        let fragment = Fragment { event, script: read_name(field)?, function: read_name(field)? };
        replace(&mut self.functions, fragment, |fragment| fragment.event);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;

    use super::*;
    use crate::{
        load_order::{Plugin, Slot},
        record::Origin,
    };

    fn read(version: u16, data: &[u8]) -> (Scripts, Option<()>) {
        let plugin =
            Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(1), masters: Vec::new() };
        let tag = Tag(*b"VMAD");
        let mut scripts = Scripts::default();
        let result =
            scripts.read(Tag(*b"QUST"), &mut Field::new(tag, data, version, Origin { plugin: &plugin, texts: None }));
        (scripts, result)
    }

    #[test]
    fn broken_data_is_kept_up_to_the_problem() {
        let data = b"\x06\0\x02\0\x01\0\x03\0One\0\x02\0\x01\0a\x03\x01\x07\0\0\0\x01\0b\x05\x01\x01";
        let (whole, result) = read(131, data);
        assert_eq!(result, Some(()));
        let property = |name, value| Property { name: Name::new(name), change: Change::Edited, value };
        let mut expected = Script {
            name: Name::new("One"),
            change: Change::New,
            properties: vec![property("a", Value::Integer(7)), property("b", Value::Bool(true))],
        };
        assert_eq!(whole.attached, [expected.clone()]);

        let (part, result) = read(131, &data[..data.len() - 1]);
        assert_eq!(result, None);
        expected.properties.pop();
        assert_eq!(part.attached, [expected]);

        // Records from before the scripts of this game, and data from before the version 5.
        assert_eq!(read(0x11, data), (Scripts::default(), None));
        assert_eq!(read(131, b"\x04\0\x02\0\0\0"), (Scripts::default(), None));
        assert_eq!(read(131, b""), (Scripts::default(), Some(())));
    }

    #[test]
    fn structs_have_no_structs() {
        let member = b"\x01\0a\x07\x01\x01\0\0\0";
        let inner = b"\x01\0b\x07\x01\0\0\0\0";
        let start = b"\x06\0\x02\0\x01\0\x01\0S\0\x01\0";
        assert_eq!(read(131, &[&start[..], member, inner].concat()).1, None);
        let inner = b"\x01\0b\0\x01";
        assert_eq!(read(131, &[&start[..], member, inner].concat()).1, Some(()));
    }
}
