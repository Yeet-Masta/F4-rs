//! Somebody has reached the next level and looks for a perk, with the mouse or a gamepad.

use f4_oracle::player::{Action, Answer, Answers, Controls, Data, Opening, Picture, Target};

use super::{Conversation, Move, call, dice::Dice, first, hold_all, set, whole};

const MENU: &str = "root1.Menu_mc";
/// Strength and the others, which the grid has a column for each, with ten perks below.
const ABILITIES: u32 = 7;
const PERKS: u32 = 10;
/// Perks that the movie has pictures of, by their form IDs, and one that it has none of.
const PICTURES: [u32; 6] = [0x1_dafe, 0x2_07d1, 0x4_a09f, 0x4_a0da, 0x4_d869, 0xff_ffff];

fn perk(dice: &mut Dice, place: u32) -> Data {
    let ranks = dice.pick(&[1, 3, 4, 5]);
    let rank = dice.below(ranks + 1);
    let description = dice.pick(&[
        "Level 2, <font color='#838383'>Strength 3</font>\nDo more damage with what you hold in your hands.",
        "You are hard to see.",
        "Strength 9\nNo more steps are needed for a description that is longer than the others, as this one is.",
    ]);
    Data::from([
        ("clipName", whole(PICTURES[place as usize % PICTURES.len()])),
        ("text", format!("Perk {place}").as_str().into()),
        ("description", description.into()),
        ("rank", whole(rank)),
        ("maxRank", whole(ranks)),
        ("displayRank", whole(rank)),
        ("displayMaxRank", whole(ranks)),
        ("available", dice.is_lucky().into()),
        ("owned", (rank > 0).into()),
        ("hasRequirements", dice.is_lucky().into()),
    ])
}

fn grid(dice: &mut Dice) -> Answers {
    let row = |row| Data::List((0..ABILITIES).map(|column| perk(dice, row * ABILITIES + column)).collect());
    let items = (0..PERKS).map(row).collect();
    Answers::always(
        "RegisterPerkGridComponents",
        vec![
            Action::Keep { object: Target::argument(0), name: "grid".to_owned() },
            Action::Fill { list: Target::argument(0).at("gridEntries"), items },
        ],
    )
}

fn level_up(controls: Controls) -> Conversation {
    let experience =
        Action::set(Target::argument(0), [("level", whole(12)), ("currXP", whole(70)), ("maxXP", whole(200))]);
    Conversation {
        menu: "LevelUpMenu",
        object: MENU,
        opening: Opening {
            controls,
            answers: vec![
                grid(&mut Dice::new(7)),
                Answers::always("GetXPInfo", Answer::from(vec![experience])),
                Answers::always("GetPerkInfoByRank", Data::from("Level 9\nWhat another rank of it does.")),
            ],
            // Two halves of the picture with all perks, and what lies over it.
            pictures: [("GridTop", 1322), ("GridBottom", 1726), ("OverlayTop", 1322), ("OverlayBottom", 1726)]
                .map(|(name, height)| Picture { name: name.to_owned(), size: [2048, height] })
                .into(),
            ..Opening::default()
        },
        begin: vec![
            f4_oracle::player::Step::Game(Action::set(Target::movie(MENU), [("perkCount", whole(2))])),
            first(&format!("{MENU}.GridView_mc"), "onTexturesRegistered", vec![]),
            f4_oracle::player::Step::Frames(10),
        ],
        game: vec![
            |dice| vec![set("perkCount", whole(dice.below(3)))],
            |dice| vec![Move::Answer(grid(dice)), call("InvalidateGrid", [])],
            |dice| vec![call("GridView_mc.ZoomGrid", [dice.between(-0.2..0.2).into()])],
            |dice| {
                let [x, y] = [(); 2].map(|()| dice.pick(&[-1.0, 0.0, 0.0, 0.5, 1.0]).into());
                vec![call("GridView_mc.onLeftStickInput", [x, y]), Move::Wait(4)]
            },
            |_| vec![call("GridView_mc.onLeftStickInput", [0.0.into(), 0.0.into()])],
        ],
        actions: &["Accept", "Activate", "Cancel", "PrevPerk", "NextPerk"],
        keys: &[13, 9, 37, 38, 39, 40, 17, 18],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn perks_are_chosen_in_the_same_way() {
    hold_all(&[level_up(Controls::MouseAndKeyboard), level_up(Controls::Gamepad)], &["PlayZoomSound"]);
}
