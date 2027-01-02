//! Made-up forms, and what commands do with them, for the game and for the port alike.

use std::{
    collections::BTreeMap,
    ffi::CStr,
    sync::{LazyLock, OnceLock},
};

use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_script::console::{self, Answer, Call, Forms, Found};

pub const PLAYER: u32 = 0x14;
pub const MAP_MARKER: u32 = 0x10;
/// The global with the name `TestGLOB`.
pub const TEST_GLOBAL: u32 = 0x1007;
/// The only statistic that there is.
pub const STATISTIC: &str = "Locks Picked";
/// What all messages say.
pub const MESSAGE: &str = "%.0f of 100%% in %.2f";
pub const MESSAGE_ENDED: &CStr = c"%.0f of 100%% in %.2f";

/// A made-up form.
#[derive(Debug)]
pub struct MadeUp {
    pub id: u32,
    pub kind: Tag,
    pub name: String,
    /// Whether a cell is inside, and whether a reference is a marker on the map and has things in it.
    pub is_special: bool,
}

/// All types of forms.
const KINDS: &str = "KYWD LCRT AACT TRNS CMPO TXST MICN GLOB DMGT CLAS FACT HDPT EYES RACE SOUN ASPC MGEF SCPT LTEX ENCH SPEL SCRL ACTI TACT ARMO BOOK CONT DOOR INGR LIGH MISC STAT SCOL MSTT GRAS TREE FLOR FURN WEAP AMMO NPC_ LVLN KEYM ALCH IDLM NOTE PROJ HAZD BNDS SLGM TERM LVLI WTHR CLMT SPGD RFCT REGN CELL REFR ACHR PMIS PGRE PHZD WRLD LAND NAVM DIAL INFO QUST IDLE PACK CSTY LSCR LVSP ANIO WATR EFSH EXPL DEBR IMGS IMAD FLST PERK BPTD ADDN AVIF CAMS CPTH VTYP MATT IPCT IPDS ARMA ECZN LCTN MESG LGTM MUSC FSTP FSTS SMBN SMQN SMEN DLBR MUST WOOP SHOU EQUP RELA SCEN ASTP OTFT ARTO MATO MOVT SNDR DUAL SNCT SOPM COLL CLFM REVB PKIN RFGP AMDL COBJ OMOD MSWP ZOOM INNR KSSM AECH AORU SCSN STAG LENS GDRY";

/// What the game calls the types of objects, and their numbers.
pub static TYPES: OnceLock<Vec<(String, u8)>> = OnceLock::new();

impl MadeUp {
    fn found(&self) -> Found {
        Found { id: FormId(self.id), kind: self.kind }
    }
}

fn is_special(form: FormId) -> bool {
    self::form(form.0).is_some_and(|form| form.is_special)
}

/// Whether something has things in it: all people, and what is special.
pub fn has_container(id: u32) -> bool {
    form(id).is_some_and(|form| form.kind == Tag(*b"ACHR") || form.is_special)
}

pub static FORMS: LazyLock<Vec<MadeUp>> = LazyLock::new(|| {
    let form = |id, kind: &str, name: &str, is_special| MadeUp {
        id,
        kind: Tag(kind.as_bytes().try_into().unwrap()),
        name: name.to_owned(),
        is_special,
    };
    let mut forms = vec![
        form(MAP_MARKER, "STAT", "MapMarker", false),
        form(PLAYER, "ACHR", "PlayerRef", false),
        form(0xf, "MISC", "Caps001", false),
        form(0xabc, "WEAP", "Gun", false),
        // The name is also a number, and the number another form.
        form(0xbad, "ARMO", "abc", false),
        // A setting, which counts less than a form with this number.
        form(0xace, "GMST", "bad", false),
        form(0xacf, "GMST", "fSetting", false),
        // Names of a command, of an instruction, and with more than letters.
        form(0x801, "GLOB", "GetAV", false),
        form(0x802, "GLOB", "Return", false),
        form(0x803, "GLOB", "My_Global-1", false),
        form(0x804, "GLOB", "1Global", false),
        form(0x805, "ACHR", "Some Body", false),
        form(0x806, "CELL", "Inside", true),
        form(0x807, "REFR", "MarkerRef", true),
        form(0x808, "KYWD", "Keyword100%", false),
        form(0xff00_0801, "REFR", "", false),
    ];
    forms.extend(
        KINDS
            .split(' ')
            .enumerate()
            .map(|(index, kind)| form(0x1000 + index as u32, kind, &format!("Test{kind}"), false)),
    );
    forms
});

pub fn form(id: u32) -> Option<&'static MadeUp> {
    FORMS.iter().find(|form| form.id == id)
}

/// What a command gets for a parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    Nothing,
    Text(String),
    Whole(i32),
    Number(f32),
    Form(u32),
}

/// What happened when a text ran.
#[derive(Debug, Default, PartialEq)]
pub struct Log {
    pub lines: Vec<String>,
    /// Which command, about which reference, and its arguments. None if they do not fit.
    pub commands: Vec<(u16, u32, Option<Vec<Argument>>)>,
    /// The values of globals.
    pub globals: BTreeMap<u32, f32>,
}

#[derive(Debug)]
pub struct World {
    pub log: Log,
    /// The references around the player.
    pub around: Vec<u32>,
    /// What every batch file has.
    pub batch: Option<String>,
}

impl World {
    pub fn new() -> Self {
        let globals = FORMS.iter().filter(|form| form.kind == Tag(*b"GLOB"));
        let globals = globals.map(|form| (form.id, (form.id % 7) as f32 - 2.5)).collect();
        Self { log: Log { globals, ..Log::default() }, around: Vec::new(), batch: None }
    }

    /// What a command answers, or nothing if it fails.
    pub fn carry_out(&mut self, command: u16, reference: u32, arguments: Option<Vec<Argument>>) -> Option<f32> {
        const SELECTED: u16 = 0x125;
        /// One of so many commands fails.
        const FAILING: u16 = 11;

        /// What is below is a block.
        const FIRST: u16 = 0x100;

        let fits = arguments.is_some();
        self.log.commands.push((command, reference, arguments));
        if command < FIRST {
            return fits.then(|| f32::from(command % 2));
        }
        let is_good = fits && command % FAILING != 5;
        let answer = if command == SELECTED { f32::from_bits(reference) } else { f32::from(command % 5) - 1.5 };
        is_good.then_some(answer)
    }
}

/// The same for the port.
pub struct Ours<'a>(pub &'a mut World);

impl Forms for Ours<'_> {
    fn named(&self, name: &str) -> Option<Found> {
        FORMS.iter().find(|form| form.name.eq_ignore_ascii_case(name)).map(MadeUp::found)
    }

    fn numbered(&self, id: FormId) -> Option<Found> {
        form(id.0).map(MadeUp::found)
    }

    fn player(&self) -> Option<FormId> {
        Some(FormId(PLAYER))
    }

    fn name_of(&self, _: FormId) -> String {
        // Nothing has a name in the released game, but for a few types.
        String::new()
    }

    fn is_interior(&self, cell: FormId) -> bool {
        is_special(cell)
    }

    fn is_map_marker(&self, reference: FormId) -> bool {
        is_special(reference)
    }

    fn has_container(&self, reference: FormId) -> bool {
        has_container(reference.0)
    }

    fn message(&self, _: FormId) -> String {
        MESSAGE.to_owned()
    }

    fn statistic(&self, name: &str) -> Option<String> {
        STATISTIC.eq_ignore_ascii_case(name).then(|| STATISTIC.to_owned())
    }

    fn object_type(&self, name: &str) -> Option<u8> {
        TYPES.get()?.iter().find(|(it, _)| it.eq_ignore_ascii_case(name)).map(|(_, number)| *number)
    }
}

impl console::World for Ours<'_> {
    fn print(&mut self, line: &str) {
        self.0.log.lines.push(line.to_owned());
    }

    fn global(&self, global: FormId) -> f32 {
        self.0.log.globals[&global.0]
    }

    fn set_global(&mut self, global: FormId, value: f32) {
        self.0.log.globals.insert(global.0, value);
    }

    fn answer(&mut self, call: &Call<'_>) -> Option<Answer> {
        self.note(call).map(Answer::from)
    }

    fn change_people(&mut self, call: &Call<'_>) -> Option<f32> {
        self.note(call)
    }

    fn change_world(&mut self, call: &Call<'_>) -> Option<f32> {
        self.note(call)
    }

    fn change_scripts(&mut self, call: &Call<'_>) -> Option<f32> {
        self.note(call)
    }

    fn change_state(&mut self, call: &Call<'_>) -> Option<f32> {
        self.note(call)
    }

    fn change_display(&mut self, call: &Call<'_>) -> Option<f32> {
        self.note(call)
    }

    fn references_around(&self) -> Vec<FormId> {
        self.0.around.iter().map(|id| FormId(*id)).collect()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        self.0.batch.take()
    }

    fn is_time_for(&mut self, block: &Call<'_>) -> bool {
        self.note(block).is_some_and(|answer| answer != 0.0)
    }
}

impl Ours<'_> {
    fn note(&mut self, call: &Call<'_>) -> Option<f32> {
        let arguments = call.arguments.iter().map(|argument| match argument {
            console::Argument::Nothing => Argument::Nothing,
            console::Argument::Text(text) => Argument::Text(text.clone()),
            console::Argument::Whole(number) => Argument::Whole(*number),
            console::Argument::Number(number) => Argument::Number(*number),
            console::Argument::Form(form) => Argument::Form(form.id.0),
            console::Argument::Axis(letter) => Argument::Whole(u32::from(*letter) as i32),
            console::Argument::Movement(_) => unreachable!("no command that runs has one"),
        });
        let arguments = arguments.collect();
        self.0.carry_out(call.command.id.0, call.about.unwrap_or_default().0, Some(arguments))
    }
}
