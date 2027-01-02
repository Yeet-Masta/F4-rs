//! `GetGameSetting` of the game and ours.

use f4_formats::plugin::Header;
use f4_forms::Forms;
use f4_forms::load_order::{Plugin, Slot};
use f4_gameplay::commands::answers::answer;
use f4_oracle::game::game;
use f4_script::console::Argument;

use super::{
    asking::{self, Typed},
    running::Stage,
};

/// A plugin that gives settings the values that the code of the game begins with.
fn forms(settings: &[(&str, [u8; 4])]) -> Forms {
    let field = |tag: &[u8; 4], data: &[u8]| [tag, &(data.len() as u16).to_le_bytes()[..], data].concat();
    let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
        let head = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
        [tag, head.as_flattened(), data].concat()
    };
    let records = settings.iter().zip(0x800..).map(|((name, bits), id)| {
        record(b"GMST", id, &[field(b"EDID", &[name.as_bytes(), &[0]].concat()), field(b"DATA", bits)].concat())
    });
    let records: Vec<u8> = records.flatten().collect();
    let head = [records.len() as u32 + 24, u32::from_le_bytes(*b"GMST"), 0, 0, 0].map(u32::to_le_bytes);
    let data = [&record(b"TES4", 0, &[])[..], b"GRUP", head.as_flattened(), &records].concat();
    let plugin = Plugin {
        name: "made up.esm".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    forms
}

#[test]
#[ignore = "needs the game's executable"]
fn settings_have_the_same_numbers() {
    let whole = |number: i32| number.to_le_bytes();
    let number = |number: f32| number.to_le_bytes();
    let settings = [
        ("iLockLevelMaxEasy", whole(25), 25.0),
        ("iLockLevelMaxImpossible", whole(255), 255.0),
        ("fLeveledActorMultEasy", number(0.25), 0.25),
        ("fLeveledLockMult", number(1.5), 1.5),
    ];
    let mut game = game();
    asking::replace_reader(&mut game);
    let commands = asking::all(&game);
    let asked = commands.iter().find(|asked| asked.command.name == "GetGameSetting").unwrap();
    let mut stage = Stage::new(forms(&settings.map(|(name, bits, _)| (name, bits))));
    for (name, _, expected) in settings {
        let typed = [Typed::text(name)];
        let theirs = asked.carry_out(&game, 0, &typed);
        let arguments = [Argument::Text(name.to_owned())];
        let ours = answer(&mut stage.running(), &asked.call(0, &arguments)).unwrap();
        assert_eq!((theirs, ours.value), (Some(expected), expected), "{name}");
        let shown = if name.starts_with('i') { format!("{expected}") } else { format!("{expected:.2}") };
        assert_eq!(ours.line, Some(format!("GameSetting {name} >> {shown}")));
    }
}
