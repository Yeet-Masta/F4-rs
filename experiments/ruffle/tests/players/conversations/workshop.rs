//! Somebody builds in a settlement. This menu calls nothing and hears of no key: the game tells it all.

use f4_oracle::player::{Data, Opening};

use super::{Conversation, Move, call, dice::Dice, hold_all, set, whole};

const MENU: &str = "root1.WorkshopBase_mc";

/// What a thing needs to be built.
fn needs(dice: &mut Dice) -> Move {
    let count = dice.pick(&[0, 1, 2, 4, 9]);
    let items = (0..count).map(|_| {
        let name = dice.pick(&[
            "Steel",
            "<font color=\"#838383\">Wood</font>",
            "Nuclear Material of the best kind",
            "<font color=\"#838383\">Military Grade Circuit Board</font>",
        ]);
        Data::from([
            ("text", name.into()),
            ("counts", format!("{}/{}", dice.below(30), dice.below(20)).as_str().into()),
            ("taggedForSearch", dice.is_lucky().into()),
        ])
    });
    set("requirements", Data::List(items.collect()))
}

/// What a thing that is to be built gives and needs, or what it is that somebody is assigned to.
fn card(dice: &mut Dice) -> Move {
    let mut some = |most| whole(if dice.is_lucky() { dice.below(most) } else { 0 });
    let mut card = vec![
        ("powerRequired", some(9)),
        ("powerGenerated", some(100)),
        ("safetyCount", some(20)),
        ("waterCount", some(50)),
        ("foodCount", some(3)),
        ("happyCount", some(2)),
    ];
    for name in ["requiresWorker", "bpowerRequired", "showSafetyWarning"] {
        card.push((name, dice.is_lucky().into()));
    }
    if dice.below(3) == 0 {
        card.push(("assignedTo", dice.pick(&["Unassigned", "Food", "Safety", "VendorBar"]).into()));
    }
    set("showIconCard", Data::Object(card.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()))
}

fn perks(dice: &mut Dice) -> Move {
    let count = dice.below(3);
    let perks = (0..count).map(|_| {
        Data::from([
            ("perkName", dice.pick(&["Local Leader", "Science!", "Gun Nut"]).into()),
            ("perkID", whole(dice.pick(&[0x4_d88d, 0x26_4d9, 0x4_a0da, 0xff_ffff]))),
            ("perkRank", whole(dice.below(4))),
            ("perkLocked", dice.is_lucky().into()),
            ("swfName", dice.pick(&["", "Components/VaultBoys/Perks/PerkClip_4a0da.swf"]).into()),
        ])
    });
    set("perkData", Data::List(perks.collect()))
}

/// The numbers of the settlement, in the bar above.
fn settlement(dice: &mut Dice) -> Vec<Move> {
    const NUMBERS: [&str; 7] =
        ["peopleCount", "foodCount", "waterCount", "powerCount", "safetyCount", "bedsCount", "happyCount"];
    let mut moves = vec![set("happinessBarVisible", dice.below(4) > 0)];
    moves.extend(NUMBERS.map(|name| set(name, whole(dice.pick(&[0, 7, 23, 100, 999, 1000])))));
    moves.push(set("happyTarget", f64::from(dice.below(3)) - 1.0));
    moves.push(set("size", dice.between(0.0..1.2)));
    moves
}

fn buttons(dice: &mut Dice) -> Move {
    /// What is so: 22 truths, from whether something is placed to whether it can be tagged.
    const TRUTHS: usize = 22;
    // Few of them are true at once.
    let mut arguments: Vec<_> = (0..TRUTHS).map(|_| Data::Bool(dice.below(3) == 0)).collect();
    // The end of a wire.
    arguments.push(whole(dice.below(4)));
    Move::Call("SetButtonText".to_owned(), arguments)
}

fn workshop() -> Conversation {
    Conversation {
        menu: "WorkshopMenu",
        object: MENU,
        opening: Opening::default(),
        begin: vec![],
        game: vec![
            settlement,
            |dice| vec![buttons(dice)],
            // All that is told of a thing that is chosen.
            |dice| {
                let name = dice.pick(&["Wooden Chair", "Heavy Machinegun Turret with a name that is too long", ""]);
                let text = dice.pick(&["", "Gives power.", "What is told of it needs two lines, as it is so much."]);
                vec![
                    set("displayName", name),
                    set("displayPath", dice.pick(&["Furniture", "Power;Generators", "Defense;Turrets;More"])),
                    set("descriptionText", text),
                    set("requirementsText", dice.pick(&["$REQUIRES:", "$REPAIR REQUIRES:", ""])),
                    needs(dice),
                    card(dice),
                    perks(dice),
                    call("SetItemCount", [whole(dice.below(3) * 7)]),
                    call("SetItemIsNew", [whole(dice.below(10))]),
                    call("PositionItemCardInformation", []),
                ]
            },
            |dice| vec![card(dice), call("PositionItemCardInformation", [])],
            |dice| vec![perks(dice), call("PositionItemCardInformation", [])],
            |_| vec![call("HideRequirements", [])],
            |_| vec![call("ShowRequirements", [])],
            |_| vec![call("HideIconCard", []), call("HidePerkPanels", [])],
            |dice| vec![call("SetValidDirections", [(); 4].map(|()| dice.is_lucky().into()))],
            |dice| vec![set("filter", whole(dice.below(3)))],
            |dice| vec![call("Animate", [dice.is_lucky().into()])],
            |dice| vec![set("language", dice.pick(&["en", "ru", "PL"]))],
        ],
        actions: &[],
        keys: &[],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_settlement_is_built_in_the_same_way() {
    hold_all(&[workshop()], &[]);
}
