//! Runs the game's own code of commands that answer, and hands them their arguments.

use std::{cell::RefCell, ffi::c_void, fs, path::Path, sync::LazyLock};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_script::console::{Argument, Call, Command, CommandId, Commands, Found, Group};

/// The commands of the owner's executable, as the port finds them.
pub static COMMANDS: LazyLock<Commands> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe");
    Commands::find(&fs::read(path).unwrap()).unwrap()
});

/// A command that answers, with what the game's table says of it.
pub struct Asked {
    pub command: &'static Command,
    /// The numbers of the kinds of its parameters.
    pub kinds: Vec<u32>,
    /// Where the game has the code that carries it out, and the function for conditions, if there is one.
    code: usize,
    pub condition: usize,
    /// Where the game has its parameters. Some commands read no arguments without them.
    parameters: usize,
}

/// All commands that answer.
pub fn all(game: &Game) -> Vec<Asked> {
    in_group(game, Group::Answers)
}

/// All commands of a group.
pub fn in_group(game: &Game, group: Group) -> Vec<Asked> {
    let commands = COMMANDS.iter().filter(|command| command.group == group);
    commands.map(|command| Asked::read(game, command)).collect()
}

impl Asked {
    /// The command with this name, whatever it does.
    pub fn named(game: &Game, name: &str) -> Self {
        Self::read(game, COMMANDS.named(name).unwrap_or_else(|| panic!("no {name}")))
    }

    /// A command, with what the game's table says of it.
    pub fn read(game: &Game, command: &'static Command) -> Self {
        /// Where the tables are, and the number of the first command in each.
        const TABLES: [(u16, usize); 2] = [(0x1000, 0x1_436f_6dd0), (0x100, 0x1_4370_6dc0)];
        const SIZE: usize = 0x50;

        let CommandId(id) = command.id;
        let (first, table) = TABLES.into_iter().find(|(first, _)| id >= *first).unwrap();
        let place = table + usize::from(id - first) * SIZE;
        // SAFETY: the places are those of the table. Each parameter has its kind at 8.
        unsafe {
            let parameters = *game.global::<usize>(place + 0x28);
            let kind = |index: usize| *game.global::<u32>(parameters + index * 0x10 + 8);
            Self {
                command,
                kinds: (0..command.parameters.len()).map(kind).collect(),
                code: *game.global::<usize>(place + 0x30),
                condition: *game.global::<usize>(place + 0x40),
                parameters,
            }
        }
    }

    /// The number that conditions have for it, if scripts can use it.
    pub fn function(&self) -> Option<u16> {
        self.command.id.0.checked_sub(0x1000)
    }

    /// Arguments for it, each made by `make` for the number of its kind. Some that one can leave out are missing.
    pub fn arguments(&self, random: &mut Random, mut make: impl FnMut(&mut Random, u32) -> Typed) -> Vec<Typed> {
        let optional = self.command.parameters.iter().map(|parameter| parameter.is_optional);
        let mut given = Vec::new();
        for (&kind, is_optional) in self.kinds.iter().zip(optional) {
            if is_optional && random.below(3) == 0 {
                break;
            }
            given.push(make(random, kind));
        }
        given
    }

    /// Lets the game carry it out about something at an address. Gives back the value, or nothing if it failed.
    pub fn carry_out(&self, game: &Game, about: usize, given: &[Typed]) -> Option<f32> {
        // Some commands note there that they have to run again.
        let mut variables = [0_u64; 8];
        self.carry_out_in(game, variables.as_mut_ptr().expose_provenance(), about, given)
    }

    /// The same as [`carry_out`](Self::carry_out), in a script whose variables and events are at an address.
    pub fn carry_out_in(&self, game: &Game, locals: usize, about: usize, given: &[Typed]) -> Option<f32> {
        type Code = unsafe extern "win64" fn(usize, usize, usize, usize, usize, usize, *mut f32, *mut u32) -> bool;

        GIVEN.set(given.iter().map(|typed| typed.theirs.clone()).collect());
        let (mut value, mut offset) = (0.0, 0);
        // Only the number of the script is ever looked at, which is 0 here.
        let script = [0_u64; 8];
        let script = script.as_ptr().addr();
        // SAFETY: all commands have this signature. Their arguments come from the function below.
        let is_good = unsafe {
            let code = game.function::<Code>(self.code);
            code(self.parameters, 0, about, 0, script, locals, &raw mut value, &raw mut offset)
        };
        is_good.then_some(value)
    }

    /// The call that the port gets.
    pub fn call<'a>(&'a self, about: u32, arguments: &'a [Argument]) -> Call<'a> {
        Call { command: self.command, about: (about != 0).then_some(FormId(about)), arguments }
    }
}

/// Commands that the game reads arguments for, but that then fail or ask about something else than what was typed. Our
/// answer is that of the condition.
pub const BROKEN: [&str; 13] = [
    "GetStolenItemValueNoCrime",
    "GetStolenItemValue",
    "GetConcussed",
    "HasValidRumorTopic",
    "IsCloserToAThanB",
    "IsInScene",
    "GetPathingTargetSpeed",
    "GetMovementSpeed",
    "GetPathingCurrentSpeed",
    "IsWeaponSkillType",
    "IsWarningAbout",
    "IsCurrentSpell",
    "IsSeatOccupied",
];

/// The bytes of the arguments, as the parameters of a condition.
pub fn parameters(given: &[Typed]) -> [usize; 2] {
    [0, 1].map(|place| {
        let bytes = given.get(place).map_or(&[][..], |typed| &typed.theirs);
        bytes.iter().rev().fold(0, |number, &byte| number << 8 | usize::from(byte))
    })
}

/// An argument for both sides.
#[derive(Clone, Debug)]
pub struct Typed {
    /// The bytes that the command gets, or none if it keeps what it has.
    pub theirs: Vec<u8>,
    pub ours: Argument,
}

impl Typed {
    /// A `0` in place of a form.
    pub const NOTHING: Self = Self { theirs: Vec::new(), ours: Argument::Nothing };

    /// A form, which the game has at an address. Its type was compared when the line was compiled.
    pub fn form(address: usize, number: u32) -> Self {
        let found = Found { id: FormId(number), kind: Tag(*b"KYWD") };
        Self { theirs: address.to_le_bytes().to_vec(), ours: Argument::Form(found) }
    }

    pub fn whole(number: i32) -> Self {
        Self { theirs: number.to_le_bytes().to_vec(), ours: Argument::Whole(number) }
    }

    /// A whole number for which the command has only a byte.
    pub fn byte(number: u8) -> Self {
        Self { theirs: vec![number], ours: Argument::Whole(number.into()) }
    }

    pub fn number(number: f32) -> Self {
        Self { theirs: number.to_le_bytes().to_vec(), ours: Argument::Number(number) }
    }

    pub fn axis(random: &mut Random) -> Self {
        let letter = b'X' + random.below(3) as u8;
        Self { theirs: vec![letter], ours: Argument::Axis(letter.into()) }
    }

    pub fn text(text: &str) -> Self {
        Self { theirs: [text.as_bytes(), &[0]].concat(), ours: Argument::Text(text.to_owned()) }
    }
}

thread_local! {
    /// What the command that runs now gets for its parameters.
    static GIVEN: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Lets commands get their arguments from here.
pub fn replace_reader(game: &mut Game) {
    const PARSE: usize = 0x1_404e_37d0;
    // SAFETY: the function has the signature of the one that it stands in for, with the most arguments that it can have.
    unsafe { game.replace(PARSE, read_arguments as *const c_void) };
}

/// Stands in for the function that reads arguments of commands, and writes those that are there.
unsafe extern "win64" fn read_arguments(
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    a: *mut u8,
    b: *mut u8,
    c: *mut u8,
    d: *mut u8,
    e: *mut u8,
    f: *mut u8,
    g: *mut u8,
    h: *mut u8,
    i: *mut u8,
    j: *mut u8,
    k: *mut u8,
    l: *mut u8,
) -> bool {
    GIVEN.with_borrow(|given| {
        for (bytes, room) in given.iter().zip([a, b, c, d, e, f, g, h, i, j, k, l]) {
            // SAFETY: a command has a place for each of its parameters, with room for what its kind needs.
            unsafe { room.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
        }
    });
    true
}

/// The bits of an answer. All that are no numbers count as the same, and so do both zeros.
pub fn bits(answer: Option<f32>) -> Option<u32> {
    answer.map(|answer| if answer.is_nan() { u32::MAX } else { (answer + 0.0).to_bits() })
}
