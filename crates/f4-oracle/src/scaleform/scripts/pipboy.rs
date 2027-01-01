//! All pages of the Pip-Boy.

use super::press;
use crate::player::{Action, Answers, Controls, Data, Opening, Picture, Script, Step, Target};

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
            Answers::always("RegisterMap", vec![Action::call(Target::argument(0), "onMapTexturesLoaded", vec![])]),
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
            steps.extend([Step::Frames(10), Step::Look]);
        }
    }
    Script { menu: "PipboyMenu", opening, steps }
}

/// What the game does when a page or a tab is opened: it fills in everything anew and tells the menu.
fn update(page: usize, tab: usize) -> Vec<Action> {
    let info = || Target::kept("info");
    let fill = |list: &str, items: Vec<Data>| Action::Fill { list: info().at(list), items };
    let corner = |name: &str, x: f64, y: f64| Action::set(info().at(name), [("x", x.into()), ("y", y.into())]);
    let map = ["World", "Local"][if page == 3 { tab } else { 0 }];
    let mut actions = vec![Action::set(
        info(),
        [
            ("CurrentPage", super::whole(page)),
            ("CurrentTab", super::whole(tab)),
            ("InvFilter", f64::from(SHOWN_KINDS[if page == 1 { tab } else { 0 }]).into()),
        ],
    )];
    actions.push(Action::set(
        info(),
        [
            ("PlayerName", "Nora".into()),
            ("CurrHP", 77.0.into()),
            ("MaxHP", 120.0.into()),
            ("CurrAP", 65.0.into()),
            ("MaxAP", 90.0.into()),
            ("CurrWeight", 45.0.into()),
            ("MaxWeight", 210.0.into()),
            ("Caps", 321.0.into()),
            ("PerkPoints", 2.0.into()),
            ("XPLevel", 4.0.into()),
            ("XPProgressPct", 0.5.into()),
            ("DateMonth", 10.0.into()),
            ("DateDay", 23.0.into()),
            ("DateYear", 287.0.into()),
            ("TimeHour", 9.5.into()),
            ("CurrentHPGain", 0.0.into()),
            ("StimpakCount", 6.0.into()),
            ("RadawayCount", 3.0.into()),
            ("HeadCondition", 100.0.into()),
            ("TorsoCondition", 90.0.into()),
            ("LArmCondition", 80.0.into()),
            ("RArmCondition", 70.0.into()),
            ("LLegCondition", 60.0.into()),
            ("RLegCondition", 50.0.into()),
            ("HeadFlags", 0.0.into()),
            ("BodyFlags", 0.0.into()),
            ("UnderwearType", 0.0.into()),
            ("HolotapePlaying", false.into()),
            ("SortMode", 0.0.into()),
            ("CurrLocationName", ["Commonwealth", "Sanctuary"][usize::from(map == "Local")].into()),
            ("WorldMapTextureName", r"Textures\Interface\Pip-Boy\WorldMap_d.dds".into()),
        ],
    ));
    let typed = |kind: f64, value: f64| Data::from([("type", kind.into()), ("value", value.into())]);
    let counted = |text: &str, count: f64| Data::from([("text", text.into()), ("count", count.into())]);
    actions.extend([
        fill("TotalDamages", vec![typed(1.0, 18.0)]),
        fill("TotalResists", vec![typed(1.0, 25.0), typed(4.0, 10.0)]),
        // For head, arms, chest and legs, and what is worn below.
        fill("SlotResists", vec![Data::List(vec![typed(1.0, 5.0)]); 7]),
        fill(
            "ActiveEffects",
            vec![Data::from([
                ("text", "Nuka-Cola".into()),
                ("type", 1.0.into()),
                (
                    "effects",
                    Data::List(vec![Data::from([
                        ("text", "HP".into()),
                        ("value", 20.0.into()),
                        ("showAsPercent", false.into()),
                        ("usesCustomDesc", false.into()),
                    ])]),
                ),
            ])],
        ),
        fill(
            "SPECIALList",
            ["Strength", "Perception", "Endurance", "Charisma", "Intelligence", "Agility", "Luck"]
                .iter()
                .zip(1..)
                .map(|(name, value)| {
                    Data::from([
                        ("text", (*name).into()),
                        ("value", f64::from(value).into()),
                        ("modifier", 0.0.into()),
                        ("description", format!("What {name} does.").as_str().into()),
                    ])
                })
                .collect(),
        ),
        fill(
            "PerksList",
            vec![Data::from([
                ("text", "Gun Nut".into()),
                ("clipName", f64::from(0x4_a0da).into()),
                ("SWFFile", "".into()),
                ("rank", 1.0.into()),
                ("maxRank", 4.0.into()),
                ("available", true.into()),
                ("descriptions", Data::List(vec!["Rank 1 weapon mods.".into(), "Rank 2 weapon mods.".into()])),
            ])],
        ),
        fill("InvItems", ITEMS.iter().map(Item::data).collect()),
        fill("InvSelectedItems", vec![0.0.into(); SHOWN_KINDS.len()]),
        fill("FavoritesList", vec![Data::Null; 12]),
        fill(
            "InvComponents",
            vec![Data::from([
                ("text", "Steel".into()),
                ("count", 7.0.into()),
                ("formID", f64::from(0x1_0000).into()),
                ("taggedForSearch", false.into()),
                ("componentOwners", Data::List(vec![counted("Wrench", 1.0)])),
            ])],
        ),
        fill(
            "QuestsList",
            vec![Data::from([
                ("text", "Out of Time".into()),
                ("swfFile", "".into()),
                ("formID", f64::from(0x1_e9b0).into()),
                ("instance", 0.0.into()),
                ("active", true.into()),
                ("enabled", true.into()),
                ("type", 1.0.into()),
                ("sortval", 1.0.into()),
                ("description", "Look around at home.".into()),
            ])],
        ),
        fill(
            "WorkshopsList",
            vec![Data::from([
                ("text", "Sanctuary".into()),
                ("mapMarkerID", 11.0.into()),
                ("rating", 0.0.into()),
                ("raider", false.into()),
                (
                    "workshopData",
                    Data::List(
                        ["People", "Food", "Water", "Power", "Safety", "Beds", "Happiness"]
                            .iter()
                            .zip(31..)
                            .map(|(name, value)| {
                                Data::from([
                                    ("text", (*name).into()),
                                    ("value", f64::from(value).into()),
                                    ("rating", 0.0.into()),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ])],
        ),
        fill(
            "GeneralStatsList",
            vec![Data::from([
                ("text", "General".into()),
                (
                    "statArray",
                    Data::List(vec![Data::from([("text", "Locations Discovered".into()), ("value", 17.0.into())])]),
                ),
            ])],
        ),
        fill(
            "RadioList",
            vec![
                Data::from([
                    ("text", "Diamond City Radio".into()),
                    ("frequency", 98.5.into()),
                    ("active", true.into()),
                    ("enabled", true.into()),
                ]),
                Data::from([
                    ("text", "Classical Radio".into()),
                    ("frequency", 92.1.into()),
                    ("active", false.into()),
                    ("enabled", false.into()),
                ]),
            ],
        ),
        fill(
            &format!("{map}MapMarkers"),
            vec![Data::from([
                ("arrayIndex", 11.0.into()),
                ("name", "Sanctuary Hills".into()),
                ("type", 3.0.into()),
                ("x", (-1000.0).into()),
                ("y", 2000.0.into()),
                ("undiscovered", false.into()),
            ])],
        ),
        corner(&format!("{map}MapNWCorner"), -4000.0, 4000.0),
        corner(&format!("{map}MapNECorner"), 4000.0, 4000.0),
        corner(&format!("{map}MapSWCorner"), -4000.0, -4000.0),
        Action::call(Target::movie("root1.Menu_mc"), "InvalidateData", vec![]),
    ]);
    actions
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

impl Item {
    fn data(&self) -> Data {
        Data::from([
            ("formID", f64::from(0x2_0000).into()),
            ("count", f64::from(self.count).into()),
            ("equipState", 0.0.into()),
            ("filterFlag", f64::from(SHOWN_KINDS[self.tab]).into()),
            ("canFavorite", (self.tab < 3).into()),
            ("isLegendary", false.into()),
            ("taggedForSearch", false.into()),
            ("text", self.name.into()),
            ("nodeID", super::whole(100 + self.tab).into()),
        ])
    }
}

/// The card of an item beside the list.
fn item_card() -> Vec<Action> {
    let line = |text: &str, value: Data| {
        Data::from([("text", text.into()), ("value", value), ("difference", 0.0.into()), ("diffRating", 0.0.into())])
    };
    vec![
        Action::Fill { list: Target::argument(1), items: vec![line("$wt", 3.5.into()), line("$val", 50.0.into())] },
        Action::Fill { list: Target::argument(2), items: vec![] },
        Action::call(Target::argument(3), "onListSelectionChangeCallback", vec![]),
    ]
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
