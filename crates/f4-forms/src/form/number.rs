//! The numbers that the original has for types of forms. Saves, conditions and scripts use them.

use f4_formats::plugin::Tag;

/// The types at the places of their numbers, also those that no form has, such as settings.
const TYPES: [&[u8; 4]; 159] = [
    b"NONE", b"TES4", b"GRUP", b"GMST", b"KYWD", b"LCRT", b"AACT", b"TRNS", b"CMPO", b"TXST", b"MICN", b"GLOB",
    b"DMGT", b"CLAS", b"FACT", b"HDPT", b"EYES", b"RACE", b"SOUN", b"ASPC", b"SKIL", b"MGEF", b"SCPT", b"LTEX",
    b"ENCH", b"SPEL", b"SCRL", b"ACTI", b"TACT", b"ARMO", b"BOOK", b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC",
    b"STAT", b"SCOL", b"MSTT", b"GRAS", b"TREE", b"FLOR", b"FURN", b"WEAP", b"AMMO", b"NPC_", b"LVLN", b"KEYM",
    b"ALCH", b"IDLM", b"NOTE", b"PROJ", b"HAZD", b"BNDS", b"SLGM", b"TERM", b"LVLI", b"WTHR", b"CLMT", b"SPGD",
    b"RFCT", b"REGN", b"NAVI", b"CELL", b"REFR", b"ACHR", b"PMIS", b"PARW", b"PGRE", b"PBEA", b"PFLA", b"PCON",
    b"PBAR", b"PHZD", b"WRLD", b"LAND", b"NAVM", b"TLOD", b"DIAL", b"INFO", b"QUST", b"IDLE", b"PACK", b"CSTY",
    b"LSCR", b"LVSP", b"ANIO", b"WATR", b"EFSH", b"TOFT", b"EXPL", b"DEBR", b"IMGS", b"IMAD", b"FLST", b"PERK",
    b"BPTD", b"ADDN", b"AVIF", b"CAMS", b"CPTH", b"VTYP", b"MATT", b"IPCT", b"IPDS", b"ARMA", b"ECZN", b"LCTN",
    b"MESG", b"RGDL", b"DOBJ", b"DFOB", b"LGTM", b"MUSC", b"FSTP", b"FSTS", b"SMBN", b"SMQN", b"SMEN", b"DLBR",
    b"MUST", b"DLVW", b"WOOP", b"SHOU", b"EQUP", b"RELA", b"SCEN", b"ASTP", b"OTFT", b"ARTO", b"MATO", b"MOVT",
    b"SNDR", b"DUAL", b"SNCT", b"SOPM", b"COLL", b"CLFM", b"REVB", b"PKIN", b"RFGP", b"AMDL", b"LAYR", b"COBJ",
    b"OMOD", b"MSWP", b"ZOOM", b"INNR", b"KSSM", b"AECH", b"SCCO", b"AORU", b"SCSN", b"STAG", b"NOCM", b"LENS",
    b"LSPR", b"GDRY", b"OVIS",
];

/// Stands for a number that no type has.
const NONE: &[u8; 4] = b"    ";

/// The types at the places of the other numbers that they have as objects.
const OBJECTS: [&[u8; 4]; 126] = [
    b"ACTI", b"ARMO", b"BOOK", b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC", b"STAT", b"GRAS", b"TREE", NONE, b"WEAP",
    b"NPC_", b"LVLN", b"SPEL", b"ENCH", b"ALCH", b"LVLI", b"KEYM", b"AMMO", b"FLOR", b"FURN", b"SOUN", b"LTEX",
    b"CSTY", b"LSCR", b"LVSP", b"ANIO", b"WATR", b"IDLM", b"EFSH", b"PROJ", b"TACT", b"EXPL", b"TXST", b"DEBR",
    b"MICN", b"FLST", b"PERK", b"BPTD", b"ADDN", b"MSTT", b"CAMS", b"IPCT", b"IPDS", b"QUST", b"PACK", b"VTYP",
    b"CLAS", b"RACE", b"EYES", b"HDPT", b"FACT", b"NOTE", b"WTHR", b"CLMT", b"ARMA", b"GLOB", b"IMGS", b"IMAD",
    b"ECZN", b"MESG", b"COBJ", b"ASPC", NONE, b"SCPT", b"MGEF", b"MUSC", b"SCOL", b"KYWD", b"LCTN", b"LCRT", b"FSTP",
    b"FSTS", b"MATT", b"AACT", b"MUST", b"WOOP", b"SHOU", b"RELA", b"EQUP", b"ASTP", b"OTFT", b"ARTO", b"MATO", NONE,
    b"LGTM", b"SPGD", b"RFCT", NONE, b"MOVT", b"HAZD", b"SMEN", b"SNDR", b"DUAL", b"SNCT", b"SLGM", b"SOPM", b"COLL",
    b"SCRL", b"CLFM", b"REVB", b"PKIN", b"RFGP", b"BNDS", NONE, b"DFOB", b"AMDL", b"CMPO", b"OMOD", b"MSWP", b"TRNS",
    b"ZOOM", b"INNR", b"KSSM", b"TERM", b"AECH", b"DMGT", b"AVIF", b"AORU", b"SCSN", b"STAG", b"LENS", NONE, b"GDRY",
];

/// The number of a type of record, or nothing if the original does not know it.
pub fn number(tag: Tag) -> Option<u8> {
    place(&TYPES, tag)
}

/// The type of record with this number.
pub fn tag(number: u8) -> Option<Tag> {
    TYPES.get(usize::from(number)).map(|&&tag| Tag(tag))
}

/// The other number that a type has as an object, by which conditions ask what something is (`GetIsObjectType`).
///
/// Types that the editor does not list among its objects have none.
pub fn object_number(tag: Tag) -> Option<u8> {
    place(&OBJECTS, tag).filter(|_| tag != Tag(*NONE))
}

fn place(tags: &[&[u8; 4]], tag: Tag) -> Option<u8> {
    tags.iter().position(|&&other| Tag(other) == tag).and_then(|place| place.try_into().ok())
}
