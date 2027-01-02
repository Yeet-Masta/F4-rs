//! All pages of the Pip-Boy.

use super::{press, whole};
use crate::player::{Action, Answers, Controls, Data, Input, Opening, Picture, Script, Step, Target};

/// The pages in their order, each with its tabs.
pub const PAGES: [(&str, &[&str]); 5] = [
    ("STAT", &["STATUS", "SPECIAL", "PERKS"]),
    ("INV", &["WEAPONS", "APPAREL", "AID", "MISC", "JUNK", "MODS", "AMMO"]),
    ("DATA", &["QUESTS", "WORKSHOPS", "STATS"]),
    ("MAP", &["WORLD MAP", "LOCAL MAP"]),
    ("RADIO", &[""]),
];

/// Which kinds of items the tabs of the inventory show, as bits.
const SHOWN_KINDS: [u32; 7] = [1 << 1, 1 << 2, 1 << 3, 1 << 9, 1 << 10, 1 << 11, 1 << 12];

/// The number of the only marker on both maps.
const MARKER: f64 = 11.0;

/// Somebody points at it on the map of the world, which the game has centered on it.
const MARKER_ON_SCREEN: Input = Input::MouseMove { x: 644.0, y: 399.0 };

/// Somebody opens the Pip-Boy and looks at every tab of every page.
pub fn pipboy(controls: Controls) -> Script {
    let menu = Target::movie("root1.Menu_mc");
    let (next_page, next_tab) = match controls {
        Controls::MouseAndKeyboard => ("Back", "StrafeRight"),
        Controls::Gamepad => ("RTrigger", "Right"),
    };
    let tabs = |page: usize| 0..PAGES[page].1.len();

    let mut open = vec![Action::Keep { object: Target::argument(0), name: "info".to_owned() }];
    open.extend(update(0, 0));
    let opening = Opening {
        controls,
        answers: vec![
            Answers::always("PopulatePipboyInfoObj", open),
            Answers::in_turn("onNewPage", (1..PAGES.len()).map(|page| update(page, 0).into())),
            Answers::in_turn(
                "onNewTab",
                (0..3).flat_map(|page| tabs(page).skip(1).map(move |tab| update(page, tab).into())),
            ),
            Answers::always("onSwitchBetweenWorldLocalMap", update(3, 1)),
            // The pictures of both maps are there already.
            Answers::always(
                "RegisterMap",
                vec![
                    Action::Keep { object: Target::argument(0), name: "map".to_owned() },
                    Action::call(Target::kept("map"), "onMapTexturesLoaded", vec![]),
                ],
            ),
            Answers::always(
                "CenterMarkerRequest",
                vec![Action::call(Target::kept("map"), "SetCenterMarker", vec![MARKER.into()])],
            ),
            Answers::always("onInvItemSelection", item_card()),
            Answers::always("onQuestSelection", objectives()),
            Answers::always("CheckHardcoreModeFastTravel", Data::Bool(true)),
        ],
        pictures: ["WorldMap", "LocalMap"].map(|name| Picture { name: name.to_owned(), size: [1024, 1024] }).into(),
        ..Opening::default()
    };

    let mut steps = vec![];
    for page in 0..PAGES.len() {
        if page > 0 {
            steps.extend(press(&menu, next_page));
        }
        for tab in tabs(page) {
            if tab > 0 {
                steps.extend(press(&menu, if page == 3 { "XButton" } else { next_tab }));
            }
            steps.push(Step::Frames(10));
            if (page, tab) == (3, 0) {
                // With a gamepad, the game moves the cursor on maps as well.
                steps.extend([Step::Input(MARKER_ON_SCREEN), Step::Frames(5)]);
            }
            steps.push(Step::Look);
        }
    }
    Script { menu: "PipboyMenu", opening, steps }
}

/// What the game does when a page or a tab is opened: it fills in everything anew and tells the menu.
fn update(page: usize, tab: usize) -> Vec<Action> {
    let kinds = if page == 1 { SHOWN_KINDS[tab] } else { SHOWN_KINDS[0] };
    let is_local = (page, tab) == (3, 1);
    let place = if is_local { "Sanctuary" } else { "Commonwealth" };
    let mut actions = vec![Action::set(
        info(),
        [
            ("CurrentPage", whole(page)),
            ("CurrentTab", whole(tab)),
            ("InvFilter", f64::from(kinds).into()),
            ("CurrLocationName", place.into()),
        ],
    )];
    actions.extend(player());
    actions.extend(abilities());
    actions.extend(inventory());
    actions.extend(quests_and_settlements());
    actions.extend(map(if is_local { "Local" } else { "World" }));
    actions.push(radio());
    actions.push(Action::call(Target::movie("root1.Menu_mc"), "InvalidateData", vec![]));
    actions
}

/// The object of the movie that the game fills.
fn info() -> Target {
    Target::kept("info")
}

fn fill(list: &str, items: Vec<Data>) -> Action {
    Action::Fill { list: info().at(list), items }
}

/// The state of the player.
fn player() -> [Action; 5] {
    /// What the game counts from: 23 October 2287.
    const DATE: [(&str, f64); 3] = [("DateMonth", 10.0), ("DateDay", 23.0), ("DateYear", 287.0)];
    /// In percent, besides health as a whole.
    const LIMBS: [(&str, f64); 6] = [
        ("HeadCondition", 100.0),
        ("TorsoCondition", 90.0),
        ("LArmCondition", 80.0),
        ("RArmCondition", 70.0),
        ("LLegCondition", 60.0),
        ("RLegCondition", 50.0),
    ];
    let numbers = |numbers: &[(&str, f64)]| Action::Set {
        object: info(),
        variables: numbers.iter().map(|(name, number)| ((*name).to_owned(), (*number).into())).collect(),
    };
    [
        Action::set(info(), [("PlayerName", "Nora".into())]),
        numbers(&DATE),
        numbers(&LIMBS),
        numbers(&[
            ("CurrHP", 77.0),
            ("MaxHP", 120.0),
            ("CurrentHPGain", 0.0),
            ("CurrAP", 65.0),
            ("MaxAP", 90.0),
            ("CurrWeight", 45.0),
            ("MaxWeight", 210.0),
            ("Caps", 321.0),
            ("PerkPoints", 2.0),
            ("XPLevel", 4.0),
            // A part of the way to the next level.
            ("XPProgressPct", 0.5),
            // In hours: half past nine.
            ("TimeHour", 9.5),
            ("StimpakCount", 6.0),
            ("RadawayCount", 3.0),
        ]),
        // Which limbs are hurt, and how the face looks, as bits.
        numbers(&[("HeadFlags", 0.0), ("BodyFlags", 0.0)]),
    ]
}

/// A number for a kind of damage.
fn typed(kind: f64, value: f64) -> Data {
    Data::from([("type", kind.into()), ("value", value.into())])
}

/// What the player can do and resist.
fn abilities() -> [Action; 5] {
    /// The form ID of the perk, which the movie finds its picture by.
    const GUN_NUT: u32 = 0x4_a0da;

    let special = ["Strength", "Perception", "Endurance", "Charisma", "Intelligence", "Agility", "Luck"];
    let special = special.iter().zip(1..).map(|(name, value)| {
        Data::from([
            ("text", (*name).into()),
            ("value", f64::from(value).into()),
            ("modifier", 0.0.into()),
            ("description", format!("What {name} does.").as_str().into()),
        ])
    });
    let health = Data::from([
        ("text", "HP".into()),
        ("value", 20.0.into()),
        ("showAsPercent", false.into()),
        ("usesCustomDesc", false.into()),
    ]);
    let drink = Data::from([("text", "Nuka-Cola".into()), ("type", 1.0.into()), ("effects", Data::List(vec![health]))]);
    let perk = Data::from([
        ("text", "Gun Nut".into()),
        ("clipName", f64::from(GUN_NUT).into()),
        ("SWFFile", "".into()),
        ("rank", 1.0.into()),
        ("maxRank", 4.0.into()),
        ("available", true.into()),
        ("descriptions", Data::List(vec!["Rank 1 weapon mods.".into(), "Rank 2 weapon mods.".into()])),
    ]);
    [
        fill("TotalDamages", vec![typed(1.0, 18.0)]),
        fill("TotalResists", vec![typed(1.0, 25.0), typed(4.0, 10.0)]),
        fill("ActiveEffects", vec![drink]),
        fill("SPECIALList", special.collect()),
        fill("PerksList", vec![perk]),
    ]
}

/// Something in the inventory.
struct Item {
    name: &'static str,
    count: u32,
    /// The tab that shows it.
    tab: usize,
}

const ITEMS: [Item; 8] = [
    Item { name: "10mm Pistol", count: 1, tab: 0 },
    Item { name: "Baseball Bat", count: 1, tab: 0 },
    Item { name: "Vault Suit", count: 1, tab: 1 },
    Item { name: "Stimpak", count: 6, tab: 2 },
    Item { name: "Bobby Pin", count: 12, tab: 3 },
    Item { name: "Wrench", count: 2, tab: 4 },
    Item { name: "Short Barrel", count: 1, tab: 5 },
    Item { name: "10mm Round", count: 87, tab: 6 },
];

fn inventory() -> [Action; 6] {
    /// Places in the cross of favorites.
    const FAVORITES: usize = 12;
    /// Head, arms, chest and legs, and what is worn below.
    const BODY_PARTS: usize = 7;

    let items = ITEMS.iter().enumerate().map(|(index, item)| {
        Data::from([
            ("formID", whole(0x2_0000 + index)),
            ("nodeID", whole(100 + index)),
            ("text", item.name.into()),
            ("count", f64::from(item.count).into()),
            ("filterFlag", f64::from(SHOWN_KINDS[item.tab]).into()),
            ("equipState", 0.0.into()),
            ("canFavorite", (item.tab < 3).into()),
            ("isLegendary", false.into()),
            ("taggedForSearch", false.into()),
        ])
    });
    let owner = Data::from([("text", "Wrench".into()), ("count", 1.0.into())]);
    let steel = Data::from([
        ("text", "Steel".into()),
        ("count", 7.0.into()),
        ("formID", whole(0x1_0000)),
        ("taggedForSearch", false.into()),
        ("componentOwners", Data::List(vec![owner])),
    ]);
    [
        Action::set(
            info(),
            [("UnderwearType", 0.0.into()), ("HolotapePlaying", false.into()), ("SortMode", 0.0.into())],
        ),
        fill("InvItems", items.collect()),
        fill("InvSelectedItems", vec![0.0.into(); SHOWN_KINDS.len()]),
        fill("InvComponents", vec![steel]),
        fill("FavoritesList", vec![Data::Null; FAVORITES]),
        fill("SlotResists", vec![Data::List(vec![typed(1.0, 5.0)]); BODY_PARTS]),
    ]
}

/// The card of an item beside the list.
fn item_card() -> Vec<Action> {
    let line = |text: &str, value: f64| {
        Data::from([
            ("text", text.into()),
            ("value", value.into()),
            ("difference", 0.0.into()),
            ("diffRating", 0.0.into()),
        ])
    };
    vec![
        Action::Fill { list: Target::argument(1), items: vec![line("$wt", 3.5), line("$val", 50.0)] },
        // What it resists, if it is worn.
        Action::Fill { list: Target::argument(2), items: vec![] },
        Action::call(Target::argument(3), "onListSelectionChangeCallback", vec![]),
    ]
}

fn quests_and_settlements() -> [Action; 3] {
    let quest = Data::from([
        ("text", "Out of Time".into()),
        ("swfFile", "".into()),
        ("formID", whole(0x1_e9b0)),
        ("instance", 0.0.into()),
        ("active", true.into()),
        ("enabled", true.into()),
        ("type", 1.0.into()),
        ("sortval", 1.0.into()),
        ("description", "Look around at home.".into()),
    ]);
    let needs = ["People", "Food", "Water", "Power", "Safety", "Beds", "Happiness"];
    let needs = needs.iter().zip(31..).map(|(name, value)| {
        Data::from([("text", (*name).into()), ("value", f64::from(value).into()), ("rating", 0.0.into())])
    });
    let settlement = Data::from([
        ("text", "Sanctuary".into()),
        ("mapMarkerID", MARKER.into()),
        ("rating", 0.0.into()),
        ("raider", false.into()),
        ("workshopData", Data::List(needs.collect())),
    ]);
    let found = Data::from([("text", "Locations Discovered".into()), ("value", 17.0.into())]);
    let general = Data::from([("text", "General".into()), ("statArray", Data::List(vec![found]))]);
    [fill("QuestsList", vec![quest]), fill("WorkshopsList", vec![settlement]), fill("GeneralStatsList", vec![general])]
}

/// What is still to be done for a quest.
fn objectives() -> Vec<Action> {
    let objective = Data::from([
        ("enabled", true.into()),
        ("completed", false.into()),
        ("failed", false.into()),
        ("text", "Talk to Codsworth".into()),
    ]);
    vec![
        Action::Fill { list: Target::argument(0), items: vec![objective] },
        Action::call(Target::argument(2), "onObjectivesReady", vec![]),
    ]
}

/// The map of the world or of the surroundings, by the start of its names: 8000 units wide and high, with one marker.
fn map(which: &str) -> [Action; 5] {
    let corner = |name: &str, x: f64, y: f64| {
        Action::set(info().at(&format!("{which}Map{name}Corner")), [("x", x.into()), ("y", y.into())])
    };
    let marker = Data::from([
        ("arrayIndex", MARKER.into()),
        ("name", "Sanctuary Hills".into()),
        // An encampment.
        ("type", 3.0.into()),
        ("x", (-1000.0).into()),
        ("y", 2000.0.into()),
        ("undiscovered", false.into()),
    ]);
    [
        Action::set(info(), [("WorldMapTextureName", r"Textures\Interface\Pip-Boy\WorldMap_d.dds".into())]),
        fill(&format!("{which}MapMarkers"), vec![marker]),
        corner("NW", -4000.0, 4000.0),
        corner("NE", 4000.0, 4000.0),
        corner("SW", -4000.0, -4000.0),
    ]
}

fn radio() -> Action {
    let station = |name: &str, frequency: f64, is_on: bool, is_near: bool| {
        Data::from([
            ("text", name.into()),
            ("frequency", frequency.into()),
            ("active", is_on.into()),
            ("enabled", is_near.into()),
        ])
    };
    fill(
        "RadioList",
        vec![station("Diamond City Radio", 98.5, true, true), station("Classical Radio", 92.1, false, false)],
    )
}
