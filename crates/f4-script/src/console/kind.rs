//! What parameters of commands are, and what one may type for them.

use f4_formats::plugin::Tag;

/// What a parameter of a command is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Text, in quotes if it has more than one word.
    Text,
    /// A whole number, or a variable or global that holds a number.
    Whole,
    /// Any number, or a variable or global that holds one.
    Number,
    /// As [`Whole`](Self::Whole), but no command can read it: each that has one fails.
    Unreadable,
    /// A form.
    Form(&'static FormKind),
    /// `X`, `Y` or `Z`. What counts is the first letter.
    Axis,
    /// One of a few words.
    Word(&'static Words),
    /// The number of a crime.
    Crime,
    /// The name of a type of objects, such as `Weapon`.
    ObjectType,
    /// The name of a statistic of the player.
    Statistic,
    /// An alias of the quest that a script is on. What one types is on none.
    Alias,
    /// How somebody moves before an animation is chosen.
    MovementBefore,
    /// How somebody moves after it.
    MovementAfter,
    /// One that no command can have, by its number.
    Unknown(u32),
}

/// Which forms a parameter takes.
#[derive(Debug, PartialEq)]
pub struct FormKind {
    /// The number of the kind in the original's tables.
    number: u32,
    /// How the complaint about another form begins.
    pub(super) complaint: &'static str,
    /// What it has to be when somebody types it.
    pub(super) fits: Fits,
    /// What it has to be when the command reads it.
    pub(super) is_readable: Fits,
}

/// What a form has to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fits {
    /// Of one of these types.
    Types(&'static [&'static [u8; 4]]),
    /// Something in the world.
    Reference,
    /// Somebody in the world.
    Actor,
    /// Something in the world that has other things in it.
    Container,
    /// A marker on the map.
    MapMarker,
    /// A cell that is inside.
    Interior,
    /// Something that can be in the world, or also one of the types.
    ObjectOr(&'static [&'static [u8; 4]]),
    /// Anything that is not in the world itself.
    NoReference,
    /// Nothing does.
    Nothing,
}

/// Words that a parameter can be.
#[derive(Debug, PartialEq)]
pub struct Words {
    number: u32,
    words: &'static [&'static str],
    pub(super) complaint: Complaint,
    /// Whether each word is a bit of its own, and not its place in the list.
    are_bits: bool,
}

/// How to say that a word is none of the list.
#[derive(Debug, PartialEq)]
pub(super) enum Complaint {
    /// With the word, behind this.
    Invalid(&'static str),
    /// Without the word.
    Required(&'static str),
    /// There is no such animation group.
    NoGroup,
}

/// Things that can be carried.
const ITEMS: &[&[u8; 4]] = &[
    b"SCRL", b"ARMO", b"BOOK", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH", b"NOTE", b"SLGM",
    b"LVLI", b"COBJ",
];
const ITEMS_AND_LISTS: &[&[u8; 4]] = &[
    b"SCRL", b"ARMO", b"BOOK", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH", b"NOTE", b"SLGM",
    b"LVLI", b"COBJ", b"FLST",
];
/// Things that can be carried and are in the world, which recipes are not.
const SOLID_ITEMS: &[&[u8; 4]] = &[
    b"SCRL", b"ARMO", b"BOOK", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH", b"NOTE", b"SLGM", b"LVLI",
];
/// What the original can put into the world, or makes of the same class.
const OBJECTS: &[&[u8; 4]] = &[
    b"STAT", b"CMPO", b"TXST", b"SOUN", b"ASPC", b"ENCH", b"SPEL", b"SCRL", b"ACTI", b"TACT", b"ARMO", b"BOOK",
    b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC", b"SCOL", b"MSTT", b"GRAS", b"TREE", b"FLOR", b"FURN", b"WEAP",
    b"AMMO", b"NPC_", b"LVLN", b"KEYM", b"ALCH", b"IDLM", b"NOTE", b"PROJ", b"HAZD", b"BNDS", b"SLGM", b"TERM",
    b"LVLI", b"LVSP", b"EXPL", b"ADDN", b"ARMA", b"ARTO", b"DUAL",
];
/// What is in the world.
const REFERENCES: &[&[u8; 4]] =
    &[b"REFR", b"ACHR", b"PMIS", b"PARW", b"PGRE", b"PBEA", b"PFLA", b"PCON", b"PBAR", b"PHZD"];

/// A kind whose forms are the same when they are typed and when they are read.
const fn of(number: u32, complaint: &'static str, types: &'static [&'static [u8; 4]]) -> FormKind {
    FormKind { number, complaint, fits: Fits::Types(types), is_readable: Fits::Types(types) }
}

static FORM_KINDS: &[FormKind] = &[
    FormKind {
        number: 3,
        complaint: "inventory object ",
        fits: Fits::Types(ITEMS),
        is_readable: Fits::Types(SOLID_ITEMS),
    },
    FormKind { number: 4, complaint: "object reference ", fits: Fits::Reference, is_readable: Fits::Reference },
    of(5, "ActorValue ", &[b"AVIF"]),
    FormKind { number: 6, complaint: "actor ", fits: Fits::Actor, is_readable: Fits::Actor },
    FormKind {
        number: 7,
        complaint: "spell item ",
        fits: Fits::Types(&[b"SPEL", b"SCRL", b"BOOK"]),
        is_readable: Fits::Types(&[b"SPEL", b"SCRL"]),
    },
    FormKind { number: 9, complaint: "interior cell ", fits: Fits::Interior, is_readable: Fits::Types(&[b"CELL"]) },
    of(11, "magic item ", &[b"ENCH", b"SPEL", b"SCRL", b"INGR", b"ALCH"]),
    // Commands want the markers that older games had for sounds, and so always fail.
    FormKind { number: 12, complaint: "sound ", fits: Fits::Types(&[b"SNDR"]), is_readable: Fits::Types(&[b"SOUN"]) },
    of(13, "topic ", &[b"DIAL"]),
    // Quests, whatever the complaint says.
    of(14, "info ", &[b"QUST"]),
    of(15, "race ", &[b"RACE"]),
    of(16, "class ", &[b"CLAS"]),
    of(17, "faction ", &[b"FACT"]),
    of(19, "global ", &[b"GLOB"]),
    of(20, "furniture object/list ", &[b"FURN", b"TERM", b"FLST"]),
    FormKind { number: 21, complaint: "object ", fits: Fits::ObjectOr(&[]), is_readable: Fits::ObjectOr(&[]) },
    FormKind { number: 24, complaint: "map marker ", fits: Fits::MapMarker, is_readable: Fits::Reference },
    of(25, "actor base ", &[b"NPC_"]),
    FormKind { number: 26, complaint: "container reference ", fits: Fits::Container, is_readable: Fits::Reference },
    of(27, "worldspace or formlist ", &[b"WRLD", b"FLST"]),
    of(29, "package ", &[b"PACK"]),
    of(30, "combat style ", &[b"CSTY"]),
    of(31, "effect setting ", &[b"MGEF"]),
    of(33, "weather ", &[b"WTHR"]),
    of(34, "NPC ", &[b"NPC_"]),
    of(35, "owner ", &[b"FACT", b"NPC_"]),
    of(36, "Effect Shader ", &[b"EFSH"]),
    of(37, "form list ", &[b"FLST"]),
    of(38, "menu icon ", &[b"MICN"]),
    of(39, "perk ", &[b"PERK"]),
    of(40, "note ", &[b"NOTE"]),
    of(42, "Imagespace Modifier ", &[b"IMAD"]),
    of(43, "Imagespace ", &[b"IMGS"]),
    of(49, "VoiceType/FormList ", &[b"VTYP", b"FLST"]),
    of(50, "encounter zone ", &[b"ECZN"]),
    FormKind { number: 51, complaint: "Idle form", fits: Fits::Types(&[b"IDLE"]), is_readable: Fits::Nothing },
    of(52, "message ", &[b"MESG"]),
    of(53, "inventory object ", ITEMS_AND_LISTS),
    FormKind { number: 55, complaint: "EquipSlot ", fits: Fits::Types(&[b"EQUP"]), is_readable: Fits::Nothing },
    FormKind {
        number: 56,
        complaint: "object ",
        fits: Fits::ObjectOr(&[b"FLST"]),
        is_readable: Fits::ObjectOr(&[b"FLST"]),
    },
    of(57, "music type ", &[b"MUSC"]),
    // For the original, the other two are keywords as well, but only until a command reads them.
    FormKind {
        number: 59,
        complaint: "keyword ",
        fits: Fits::Types(&[b"KYWD", b"LCRT", b"AACT"]),
        is_readable: Fits::Types(&[b"KYWD"]),
    },
    of(60, "location ref type ", &[b"LCRT"]),
    of(61, "location ", &[b"LCTN"]),
    FormKind { number: 62, complaint: "form ", fits: Fits::NoReference, is_readable: Fits::NoReference },
    of(67, "BGSScene ", &[b"SCEN"]),
    of(69, "BGSAssociationType ", &[b"ASTP"]),
    of(75, "BGSReferenceEffect ", &[b"RFCT"]),
    of(77, "sound category type ", &[b"SNCT"]),
    FormKind { number: 78, complaint: "form ", fits: Fits::NoReference, is_readable: Fits::NoReference },
    of(79, "Region ", &[b"REGN"]),
    of(80, "BGSAction ", &[b"AACT"]),
    of(84, "Damage Type ", &[b"DMGT"]),
    of(86, "Keyword/FormList ", &[b"KYWD", b"FLST"]),
];

static WORDS: &[Words] = &[
    Words {
        number: 10,
        words: &["Idle", "DynamicIdle", "SpecialIdle"],
        complaint: Complaint::NoGroup,
        are_bits: false,
    },
    Words {
        number: 18,
        words: &["Male", "Female"],
        complaint: Complaint::Required("Sex (Male, Female)"),
        are_bits: false,
    },
    Words {
        number: 54,
        words: &["Good", "Neutral", "Evil", "VeryGood", "VeryEvil"],
        complaint: Complaint::Invalid("alignment"),
        are_bits: false,
    },
    Words {
        number: 58,
        words: &["None", "GooStart", "GooEnd", "DisintegrateStart", "DisintegrateEnd", "FreezeStart", "FreezeEnd"],
        complaint: Complaint::Invalid("CriticalStage"),
        are_bits: false,
    },
    Words {
        number: 66,
        words: &["Lover", "Ally", "Confidant", "Friend", "Acquaintance", "Rival", "Foe", "Enemy", "Archnemesis"],
        complaint: Complaint::Invalid("Relationship Rank"),
        are_bits: false,
    },
    Words {
        number: 68,
        words: &["Left", "Right", "Voice", "Instant"],
        complaint: Complaint::Invalid("Casting Source"),
        are_bits: false,
    },
    Words {
        number: 70,
        words: &["None", "Absorb", "Break"],
        complaint: Complaint::Invalid("Ward State"),
        are_bits: false,
    },
    Words {
        number: 87,
        words: &["Front", "Rear", "Right", "Left", "Other"],
        complaint: Complaint::Invalid("Furniture Entry Type"),
        are_bits: true,
    },
];

impl Kind {
    /// Whether variables and globals can stand for it.
    pub(super) fn is_value(self) -> bool {
        /// A number that a package has. No command can read it.
        const PACKAGE_NUMBER: u32 = 72;
        matches!(self, Self::Whole | Self::Number | Self::Unreadable | Self::Unknown(PACKAGE_NUMBER))
    }
}

impl FormKind {
    /// Whether a form of this type can be right, if it is not wrong for another reason: some want a cell that is inside,
    /// a marker on the map, or something with things in it.
    pub fn takes(&self, kind: Tag) -> bool {
        self.fits.takes(kind)
    }
}

impl Words {
    /// The words.
    pub fn iter(&self) -> impl Iterator<Item = &'static str> {
        self.words.iter().copied()
    }

    /// What a word means, if it is one of these.
    pub(super) fn number(&self, word: &str) -> Option<u16> {
        let place = self.words.iter().position(|it| it.eq_ignore_ascii_case(word))?;
        Some(if self.are_bits { 1 << place } else { place as u16 })
    }
}

impl Kind {
    /// The kind with this number in the original's tables.
    pub(super) fn new(number: u32) -> Self {
        match number {
            0 => Self::Text,
            1 | 23 => Self::Whole,
            2 => Self::Number,
            8 => Self::Axis,
            28 => Self::Crime,
            32 => Self::ObjectType,
            41 => Self::Statistic,
            63 => Self::Alias,
            81 => Self::MovementBefore,
            82 => Self::MovementAfter,
            85 => Self::Unreadable,
            _ => {
                let form = FORM_KINDS.iter().find(|kind| kind.number == number).map(Self::Form);
                let word = || WORDS.iter().find(|kind| kind.number == number).map(Self::Word);
                form.or_else(word).unwrap_or(Self::Unknown(number))
            }
        }
    }
}

impl Fits {
    /// Whether a form of this type can be right.
    pub(super) fn takes(self, kind: Tag) -> bool {
        let is_one_of = |types: &[&[u8; 4]]| types.contains(&&kind.0);
        match self {
            Self::Types(types) => is_one_of(types),
            Self::Reference | Self::Container | Self::MapMarker => is_reference(kind),
            Self::Actor => is_one_of(&[b"ACHR"]),
            Self::Interior => is_one_of(&[b"CELL"]),
            Self::ObjectOr(types) => is_one_of(OBJECTS) || is_one_of(types),
            Self::NoReference => !is_reference(kind),
            Self::Nothing => false,
        }
    }
}

/// Whether forms of this type are in the world.
pub(super) fn is_reference(kind: Tag) -> bool {
    REFERENCES.contains(&&kind.0)
}

/// What movement is called before and after an animation: how fast, and for what is no standing still, where to.
pub(super) fn movement(word: &str, is_after: bool) -> Option<[u32; 2]> {
    const SPEEDS: [&str; 3] = ["Standing", "Walking", "Running"];
    const BEFORE: &[&str] = &["FacingForward", "StrafingRight", "StrafingBackward", "StrafingLeft"];
    const AFTER: &[&str] = &[
        "FacingForward",
        "StrafingRight",
        "StrafingBackward",
        "StrafingLeft",
        "FacingRight",
        "FacingBackward",
        "FacingLeft",
    ];

    if word.eq_ignore_ascii_case(SPEEDS[0]) && !is_after {
        return Some([0, 0]);
    }
    let (speed, direction) = word.split_once('_')?;
    let speed = SPEEDS.iter().position(|it| it.eq_ignore_ascii_case(speed))?;
    let directions = if is_after { AFTER } else { BEFORE };
    let direction = directions.iter().position(|it| it.eq_ignore_ascii_case(direction))?;
    // Nobody strafes while they stand still, and who stood still looked nowhere.
    let is_possible = speed > 0 || is_after && !(1..=3).contains(&direction);
    is_possible.then_some([speed as u32, direction as u32])
}
