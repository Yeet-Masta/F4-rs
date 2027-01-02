//! The machine: classes, objects, structs and arrays with their values, and stacks.

use bitflags::bitflags;

use super::{
    expect_version,
    stack::{Errand, Return, Stack, Suspended},
    texts::Texts,
    value::{ArrayNumber, ElementType, ObjectNumber, StructNumber, TextId, Thing, Value},
};
use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields, read_part, write_part},
};

/// The machine that runs scripts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    /// All names and texts.
    pub texts: Texts,
    /// The classes of all objects, with those that they extend.
    pub classes: Vec<Class>,
    /// The types of all structs.
    pub struct_types: Vec<StructType>,
    /// Scripts on things, and behind them those that are on nothing any more.
    pub objects: Vec<Object>,
    /// The structs.
    pub structs: Vec<Struct>,
    /// The arrays.
    pub arrays: Vec<Array>,
    /// The number that the next stack gets.
    pub next_stack: u32,
    /// All stacks that are not finished.
    pub stacks: Vec<Stack>,
    /// What stacks want the next update to do, in this order.
    pub errands: LongList<Errand>,
    /// Stacks that could not go on since the last update, or in it.
    pub waiting: LongList<Suspended>,
    /// Those that were left over when the last update ran out of time. They come after all in `waiting`.
    pub left_over: LongList<Suspended>,
    /// How many stacks were frozen in the middle of a function, and which was the last of them. Each
    /// [names](Stack::next_frozen) the one before it, and the last goes on first.
    pub frozen: Option<(u32, u32)>,
    /// Waits that ended while the stacks were frozen. The last one counts first.
    pub returns: LongList<Return>,
    /// Objects whose scripts are to begin anew.
    pub resets: LongList<ObjectNumber>,
    /// Objects that are to be taken off their things.
    pub unbindings: LongList<Unbinding>,
    /// Who wants to know about events of other things.
    pub relays: LongList<Relay>,
}

fields! {
    /// A class of scripts.
    pub struct Class {
        /// Its name.
        pub name: TextId,
        /// The class that it extends, or an empty name.
        pub parent: TextId,
        /// Its own variables, in the order in which objects have them. Those of parents come before.
        pub variables: LongList<Member>,
    }

    /// A type of struct.
    pub struct StructType {
        /// Its class and its own name, as `Class#Struct`.
        pub name: TextId,
        /// What it has, in this order.
        pub members: LongList<Member>,
    }

    /// A variable of a class or struct.
    pub struct Member {
        /// Its name.
        pub name: TextId,
        /// What scripts call its type.
        pub kind: TextId,
    }

    /// An object that is to be taken off its thing.
    pub struct Unbinding {
        /// The object.
        pub object: ObjectNumber,
        /// How many others may have it in the end.
        pub holders: u32,
    }

    /// Who wants to know about events of a thing.
    pub struct Relay {
        /// The thing.
        pub thing: Thing,
        /// The events.
        pub events: LongList<EventTargets>,
    }

    /// Who wants to know about an event.
    pub struct EventTargets {
        /// The name of the event, such as `OnActivate`.
        pub event: TextId,
        /// The scripts that are told.
        pub objects: LongList<ObjectNumber>,
    }

    /// What a script is on.
    pub struct Attached {
        /// The thing.
        pub thing: Thing,
        /// Whether the script comes from a plugin. Otherwise it came there while the game ran.
        pub is_from_plugin: bool,
    }
}

/// A script on something.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// How others name it.
    pub number: ObjectNumber,
    /// Its class.
    pub class: TextId,
    /// What it is on. Nothing if only a variable or a stack still has it.
    pub attached: Option<Attached>,
    /// What is known about it.
    pub flags: ObjectFlags,
    /// The state that it is in, or an empty name.
    pub state: TextId,
    /// How many of its properties did not get what the plugin says yet.
    pub properties_left: u32,
    /// The stack that is in it.
    pub inside: Option<u32>,
    /// Its variables, in the order of its class.
    pub variables: LongList<Value>,
}

/// Several values with names.
#[derive(Clone, Debug, PartialEq)]
pub struct Struct {
    /// How others name it.
    pub number: StructNumber,
    /// Its type, as `Class#Struct`.
    pub kind: TextId,
    /// What is known about it.
    pub flags: StructFlags,
    /// The values, in the order of its type.
    pub members: LongList<Value>,
}

/// Values of one type.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    /// How others name it.
    pub number: ArrayNumber,
    /// The type of the items.
    pub element: ElementType,
    /// The items.
    pub items: Vec<Value>,
}

bitflags! {
    /// What is known about an object.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct ObjectFlags: u8 {
        /// It has its variables.
        const CONSTRUCTED = 1;
        /// Its class can be used.
        const VALID = 1 << 1;
        /// It has had its `OnInit`.
        const INITIALIZED = 1 << 3;
        /// It is to begin anew, and nobody else gets in until then.
        const RESETTING = 1 << 4;
    }

    /// What is known about a struct.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct StructFlags: u8 {
        /// It has its members.
        const CONSTRUCTED = 1;
        /// Its type can be used.
        const VALID = 1 << 1;
    }
}

impl Machine {
    const VERSION: u16 = 3;

    /// Reads only the machine, without what [waits](super::Waiting) behind it in a save.
    ///
    /// # Errors
    ///
    /// If the data is broken, has another layout, or has something behind the machine.
    pub fn read(mut reader: Reader<'_>) -> f4_formats::Result<Self> {
        let machine = Field::read(&mut reader)?;
        reader.finish()?;
        Ok(machine)
    }

    /// Writes only the machine.
    pub fn write(&self, writer: &mut Writer<'_>) {
        Field::write(self, writer);
    }
}

/// The length of a list. No save has room for one that does not fit.
fn length<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}

/// Reads as many as `count` says. Nothing is reserved, as a broken number ends with the data.
fn list<T>(reader: &mut Reader<'_>, count: u32, mut read: impl FnMut(&mut Reader<'_>) -> Result<T>) -> Result<Vec<T>> {
    (0..count).map(|_| read(reader)).collect()
}

/// Reads the number of something whose place in a list was read before.
fn expect_number<T: Field + PartialEq + std::fmt::Debug>(reader: &mut Reader<'_>, number: &T) -> Result<()> {
    let found = T::read(reader)?;
    if found == *number { Ok(()) } else { Err(reader.invalid(format!("{found:?} in the place of {number:?}")).into()) }
}

/// The lists say first which objects, structs, arrays and stacks there are, and then what is in them, in the same order.
impl Field for Machine {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        expect_version(reader, "the machine for scripts", Self::VERSION)?;
        let texts = Field::read(reader)?;
        let [classes, struct_types] = reader.read()?;
        let classes = list(reader, classes, Field::read)?;
        let struct_types = list(reader, struct_types, Field::read)?;

        let attached = reader.read()?;
        let mut objects = list(reader, attached, |reader| Object::read_entry(reader, true))?;
        let detached = reader.read()?;
        objects.extend(list(reader, detached, |reader| Object::read_entry(reader, false))?);
        let count = reader.read()?;
        let mut structs = list(reader, count, Struct::read_entry)?;
        let count = reader.read()?;
        let mut arrays = list(reader, count, Array::read_entry)?;
        let [next_stack, count] = reader.read()?;
        let stacks: Vec<(u32, bool)> = list(reader, count, |reader| Ok((Field::read(reader)?, Field::read(reader)?)))?;

        objects.iter_mut().try_for_each(|object| object.read_contents(reader))?;
        structs.iter_mut().try_for_each(|structure| structure.read_contents(reader))?;
        for (array, count) in &mut arrays {
            expect_number(reader, &array.number)?;
            array.items = list(reader, *count, Field::read)?;
        }
        let stacks = stacks.into_iter().map(|(id, waits_for_game)| {
            expect_number(reader, &id)?;
            Stack::read(reader, id, waits_for_game)
        });
        let stacks = stacks.collect::<Result<_>>()?;

        Ok(Self {
            texts,
            classes,
            struct_types,
            objects,
            structs,
            arrays: arrays.into_iter().map(|(array, _)| array).collect(),
            next_stack,
            stacks,
            errands: Field::read(reader)?,
            waiting: Field::read(reader)?,
            left_over: Field::read(reader)?,
            frozen: {
                let count: u32 = reader.read()?;
                read_part(reader, count != 0)?.map(|last| (count, last))
            },
            returns: Field::read(reader)?,
            resets: Field::read(reader)?,
            unbindings: Field::read(reader)?,
            relays: Field::read(reader)?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        Self::VERSION.write(writer);
        self.texts.write(writer);
        [length(&self.classes), length(&self.struct_types)].write(writer);
        self.classes.iter().for_each(|class| class.write(writer));
        self.struct_types.iter().for_each(|kind| kind.write(writer));

        // Those on things come first, whatever the order is here.
        let (attached, detached): (Vec<_>, Vec<_>) = self.objects.iter().partition(|object| object.attached.is_some());
        for objects in [&attached, &detached] {
            length(objects).write(writer);
            objects.iter().for_each(|object| object.write_entry(writer));
        }
        length(&self.structs).write(writer);
        for structure in &self.structs {
            structure.number.write(writer);
            structure.kind.write(writer);
        }
        length(&self.arrays).write(writer);
        for array in &self.arrays {
            array.number.write(writer);
            array.element.write(writer);
            length(&array.items).write(writer);
        }
        [self.next_stack, length(&self.stacks)].write(writer);
        for stack in &self.stacks {
            stack.id.write(writer);
            stack.waits_for_game.write(writer);
        }

        attached.iter().chain(&detached).for_each(|object| object.write_contents(writer));
        for structure in &self.structs {
            structure.number.write(writer);
            structure.flags.bits().write(writer);
            structure.members.write(writer);
        }
        for array in &self.arrays {
            array.number.write(writer);
            array.items.iter().for_each(|item| item.write(writer));
        }
        for stack in &self.stacks {
            stack.id.write(writer);
            stack.write(writer);
        }

        self.errands.write(writer);
        self.waiting.write(writer);
        self.left_over.write(writer);
        match self.frozen {
            Some((count, last)) => [count, last].write(writer),
            None => 0_u32.write(writer),
        }
        self.returns.write(writer);
        self.resets.write(writer);
        self.unbindings.write(writer);
        self.relays.write(writer);
    }
}

impl Object {
    /// In the file, this bit says that the stack follows which is in the object.
    const HAS_STACK: u8 = 1 << 2;

    fn read_entry(reader: &mut Reader<'_>, is_attached: bool) -> Result<Self> {
        Ok(Self {
            number: Field::read(reader)?,
            class: Field::read(reader)?,
            attached: read_part(reader, is_attached)?,
            flags: ObjectFlags::empty(),
            state: TextId::default(),
            properties_left: 0,
            inside: None,
            variables: LongList::default(),
        })
    }

    fn write_entry(&self, writer: &mut Writer<'_>) {
        self.number.write(writer);
        self.class.write(writer);
        write_part(&self.attached, writer);
    }

    fn read_contents(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        expect_number(reader, &self.number)?;
        let flags: u8 = reader.read()?;
        self.flags = ObjectFlags::from_bits_retain(flags & !Self::HAS_STACK);
        self.state = Field::read(reader)?;
        self.properties_left = Field::read(reader)?;
        self.inside = read_part(reader, flags & Self::HAS_STACK != 0)?;
        self.variables = Field::read(reader)?;
        Ok(())
    }

    fn write_contents(&self, writer: &mut Writer<'_>) {
        self.number.write(writer);
        let has_stack = if self.inside.is_some() { Self::HAS_STACK } else { 0 };
        (self.flags.bits() & !Self::HAS_STACK | has_stack).write(writer);
        self.state.write(writer);
        self.properties_left.write(writer);
        write_part(&self.inside, writer);
        self.variables.write(writer);
    }
}

impl Struct {
    fn read_entry(reader: &mut Reader<'_>) -> Result<Self> {
        let (number, kind) = (Field::read(reader)?, Field::read(reader)?);
        Ok(Self { number, kind, flags: StructFlags::empty(), members: LongList::default() })
    }

    fn read_contents(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        expect_number(reader, &self.number)?;
        self.flags = StructFlags::from_bits_retain(reader.read()?);
        self.members = Field::read(reader)?;
        Ok(())
    }
}

impl Array {
    /// An array without its items, and how many there are.
    fn read_entry(reader: &mut Reader<'_>) -> Result<(Self, u32)> {
        let array = Self { number: Field::read(reader)?, element: Field::read(reader)?, items: Vec::new() };
        Ok((array, Field::read(reader)?))
    }
}
