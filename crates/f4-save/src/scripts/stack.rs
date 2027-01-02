//! Functions that ran when the game was saved, and what they waited for.

use super::{
    bytes,
    deed::Callback,
    function::Function,
    value::{ObjectNumber, TextId, Value},
};
use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields, read_part, write_part},
};

/// A script that runs or waits, with all functions that it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// Its number.
    pub id: u32,
    /// Whether a function of the game takes time, and ends the wait of this stack once it is done.
    pub waits_for_game: bool,
    /// What it does.
    pub state: StackState,
    /// Whether it was stopped for the save.
    pub freezing: Freezing,
    /// What the last function returned.
    pub returned: Value,
    /// What the whole stack is for.
    pub kind: StackKind,
    /// The one that was frozen before it. See [`Machine::frozen`](super::Machine::frozen).
    pub next_frozen: Option<u32>,
    /// Who wants to know what comes out.
    pub callback: Option<Callback>,
    /// The object that is taken off its thing once the stack is finished.
    pub unbinds: ObjectNumber,
    /// The functions, the innermost last.
    pub frames: LongList<Frame>,
    /// Why it goes on, if it has begun to run.
    pub resumption: Option<Resumption>,
}

bytes! {
    /// What a stack does.
    pub enum StackState {
        /// It goes on as soon as it has its turn.
        Running = 0,
        /// All functions are done.
        Finished = 1,
        /// There is no memory for the next function.
        Memory = 2,
        /// A function of the game takes time.
        Latent = 3,
        /// Another stack is in the object whose function it calls.
        ShutForCall = 4,
        /// Another stack is in the object that it goes back to.
        ShutForReturn = 5,
        /// The same, and the call that it goes back from never began.
        ShutForGivingUp = 6,
        /// It tries once more to go back from a call that never began.
        RetryGivingUp = 7,
        /// It tries its call once more.
        RetryCall = 8,
    }

    /// Whether a stack was stopped, so that the game could be saved.
    pub enum Freezing {
        /// It was not.
        No = 0,
        /// It was told to stop. Those that wait for something stay like this.
        Begun = 1,
        /// It has stopped in the middle of a function.
        Done = 2,
    }

    /// What a stack is for.
    pub enum StackKind {
        /// Any function.
        Normal = 0,
        /// Gives a property what the plugin says.
        Property = 1,
        /// The event `OnInit`.
        Init = 2,
    }

    /// Where the first instruction is that a stack goes on with.
    pub enum Resumption {
        /// It is in the middle of its turn, or was frozen.
        Running = 0,
        /// Where it was.
        Same = 1,
        /// At the beginning of its first function.
        Start = 2,
        /// Behind the call that is done now.
        Return = 3,
        /// Where it was, as it could not do that before.
        Retry = 4,
        /// At the beginning of a function that was called.
        Call = 5,
    }

    /// What a function is for.
    pub enum FunctionKind {
        /// To be called by its name.
        Normal = 0,
        /// Returns a property.
        Getter = 1,
        /// Changes a property.
        Setter = 2,
    }

    /// What is called.
    pub enum CallKind {
        /// A function of an object.
        Method = 0,
        /// A function that needs no object.
        Global = 1,
        /// What gives a property of an object.
        Get = 2,
        /// What changes a property of an object.
        Set = 3,
    }

    /// What a stack asks the machine to do in its next update.
    pub enum ErrandKind {
        /// Nothing. No machine writes this.
        Nothing = 0,
        /// To call a function.
        Call = 1,
        /// To go back from one.
        Return = 2,
    }
}

/// A function that runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The class of the object, or that of a function without one.
    pub class: TextId,
    /// The class that has the function in its script.
    pub owner: TextId,
    /// The name of the function, or of its property.
    pub name: TextId,
    /// What the function is for.
    pub kind: FunctionKind,
    /// The state that the function belongs to. Only functions of objects that are called by their name have one.
    pub state: Option<TextId>,
    /// Whether it can go on. It cannot if its function was already another one when the game was loaded.
    pub is_valid: bool,
    /// The function as it was.
    pub function: Function,
    /// The number of the instruction that comes next, or that waits.
    pub step: u32,
    /// What it runs on. Its type is the class that has the function.
    pub receiver: Value,
    /// Its variables, parameters first.
    pub variables: Vec<Value>,
}

fields! {
    /// A function that is to be called.
    pub struct Call {
        /// What it is.
        pub kind: CallKind,
        /// The class in which to look for it, or an empty name.
        pub class: TextId,
        /// The name of the function or property.
        pub name: TextId,
        /// The object.
        pub receiver: Value,
        /// What it is given.
        pub arguments: LongList<Value>,
    }

    /// Something that the next update does.
    pub struct Errand {
        /// What it is.
        pub kind: ErrandKind,
        /// For which stack.
        pub stack: u32,
        /// What to call.
        pub call: Option<Call>,
    }

    /// A stack that could not go on, and tries it again.
    pub struct Suspended {
        /// The stack.
        pub stack: u32,
        /// What it calls. Without this it goes back from a call.
        pub call: Option<Call>,
    }

    /// The end of a wait that came while the stacks were frozen.
    pub struct Return {
        /// The stack that waits.
        pub stack: u32,
        /// What the function of the game gives.
        pub value: Value,
    }
}

impl Stack {
    const HAS_NEXT: u8 = 1;
    const HAS_BEGUN: u8 = 2;

    /// Reads what follows the number, which the list of stacks has too.
    pub(super) fn read(reader: &mut Reader<'_>, id: u32, waits_for_game: bool) -> Result<Self> {
        let (state, freezing, returned) = (Field::read(reader)?, Field::read(reader)?, Field::read(reader)?);
        let flags: u8 = reader.read()?;
        Ok(Self {
            id,
            waits_for_game,
            state,
            freezing,
            returned,
            kind: Field::read(reader)?,
            next_frozen: read_part(reader, flags & Self::HAS_NEXT != 0)?,
            callback: Callback::read_optional(reader)?,
            unbinds: Field::read(reader)?,
            frames: Field::read(reader)?,
            resumption: read_part(reader, flags & Self::HAS_BEGUN != 0)?,
        })
    }

    pub(super) fn write(&self, writer: &mut Writer<'_>) {
        self.state.write(writer);
        self.freezing.write(writer);
        self.returned.write(writer);
        let has_next = if self.next_frozen.is_some() { Self::HAS_NEXT } else { 0 };
        let has_begun = if self.resumption.is_some() { Self::HAS_BEGUN } else { 0 };
        (has_next | has_begun).write(writer);
        self.kind.write(writer);
        write_part(&self.next_frozen, writer);
        Callback::write_optional(self.callback.as_ref(), writer);
        self.unbinds.write(writer);
        self.frames.write(writer);
        write_part(&self.resumption, writer);
    }
}

impl Frame {
    const GLOBAL: u8 = 1;
    const VALID: u8 = 2;
}

impl Field for Frame {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let count: u32 = reader.read()?;
        let flags: u8 = reader.read()?;
        let kind = Field::read(reader)?;
        let [class, owner, name] = Field::read(reader)?;
        let has_state = flags & Self::GLOBAL == 0 && kind == FunctionKind::Normal;
        let state = read_part(reader, has_state)?;
        let function = Function::read(reader)?;
        if function.is_global != (flags & Self::GLOBAL != 0) {
            return Err(reader.invalid("a function that needs an object and does not").into());
        }
        Ok(Self {
            class,
            owner,
            name,
            kind,
            state,
            is_valid: flags & Self::VALID != 0,
            function,
            step: Field::read(reader)?,
            receiver: Field::read(reader)?,
            // Nothing is reserved: a broken number ends with the data.
            variables: (0..count).map(|_| Value::read(reader)).collect::<Result<_>>()?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        u32::try_from(self.variables.len()).unwrap_or(u32::MAX).write(writer);
        let global = if self.function.is_global { Self::GLOBAL } else { 0 };
        let valid = if self.is_valid { Self::VALID } else { 0 };
        (global | valid).write(writer);
        self.kind.write(writer);
        [self.class, self.owner, self.name].write(writer);
        write_part(&self.state, writer);
        self.function.write(writer);
        self.step.write(writer);
        self.receiver.write(writer);
        self.variables.iter().for_each(|variable| variable.write(writer));
    }
}
