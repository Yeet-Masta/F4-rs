# 2-pipboy-quests: quests, settlements, radio and statistics in the Pip-Boy (U6c)

Slice 20 of `2-map-interface.md`. No new package. **Needs `2-ui-items`** (pull request 125), which is merged into this branch, and only for its tests: `item_cards/values.rs` has the movie that is a list of values. The code of this slice uses nothing of it.

## What is there

| Module of `f4_ui::pipboy` | What it does |
|---|---|
| `quests` | `Journal`: what the Pip-Boy has to know of quests. `Follow`: what the player decides. `News`: what is different since the last frame |
| `quests::source` | `Quests` fills `Quests`: each quest with its objectives and where they lead, and all small ones in one entry, "Miscellaneous" |
| `quests::page` | `QuestsPage`: the list, the objectives of the quest that one looks at, with "OR" and "FAILED", and following a quest |
| `workshops` | `Settlements`, `Workshops` and `WorkshopsPage`: people, food, water, power, safety, beds and happiness, and where something is missing |
| `radio` | `Stations`, `Radio` and `RadioPage`: stations, whether they can be heard, and which one plays |
| `radio::Tuner` | The dial, which goes from one station to the next with static. It is in `Pipboy::tuner`, as it goes on when the menu is closed |
| `log` | `Deeds`, `Log` and `LogPage`: five groups of numbers |
| `rows` | What the three pages with lists share. Private. `2-pipboy-person` has `create` and `replace_items` in `person.rs`, which do the same: one of them can go when both are in `main` |

Outside the files of the brief are only `rows.rs` and the lines in `pipboy.rs`.

## What others have to give

| What | Who |
|---|---|
| `quests::Journal`, `Follow` | `f4_gameplay::quests` has nearly all: `Journal::objectives`, `State` with its flags and `texts().instance()`, `objective_text`, `journal_text`, `State::targets` with `Journal::targets`, and `set_active`. `title` is the title of the record through `complete_text` |
| `Journal::marker` | `pipboy::map::way` of `2-pipboy-map`: `Goal::stand`, for the map that the argument names |
| `quests::News` | From the requests of `f4_gameplay::quests`: `ObjectiveChanged` is `Objective`, and so on. Each variant says what it is for |
| `workshops::Settlements` | Actor values of workbenches, and for `Needs` `f4_gameplay::settlement::resources`: `Supply::missing`, `has_enough_beds`, `PowerRating::balance` |
| `radio::Stations`, `Dial` | `f4_gameplay::radio::Radio`: `found_stations`, `is_player_in_range`, `tune_pip_boy`, `switch_pip_boy`; `Notice` gives the news. `show_needle` and `let_go_of_dial` are for the player's animation |
| `log::Deeds` | `f4_gameplay::statistics`: `numbers`, `Number::title`, and not `is_shown`, as the page decides by itself what it leaves out at 0 |
| `Tuner::update` | Once in a frame, by whoever calls `Arm::update` |

`Gesture` has no variant for leaving the dial (`ActionPipboyRadioOff`), and it is a shared type. So this is `Dial::let_go_of_dial`.

## Proof

`crates/f4-oracle/tests/pipboy_quests/`, C1, profiles `exe` and `plugins`, 9 tests in 12 seconds in debug. The game's own `PipboyDataManager` has the tree, and its own menus fill the movie.

| Test | What is equal |
|---|---|
| `made_up_quests_are_listed_the_same` | 250 series of 40 steps with 120 made-up quests, in which it is often enough to do one of several objectives: every value of the tree, its number and its mark, the list in the movie, and in each fourth step the objectives of every quest |
| `quests_of_the_owner_are_listed_the_same` | The same, 150 series, with all quests of `Fallout4.esm` that have objectives |
| `the_same_quests_are_followed` | The function that the movie calls for that, for 2,000 worlds |
| `objectives_lead_to_the_same` | Where one objective leads to, by the game's function for one target |
| `settlements_have_the_same` | 150 series of 25 steps with up to six settlements: tree and movie. Actor values can be anything, also no number. The game's own functions say how much there is of something and how good that is, but for the balance of power |
| `stations_are_listed_the_same` | 200 series of 25 steps: tree and movie |
| `the_dial_moves_the_same` | 300 series of 60 steps with the game's `PipboyMenu::Call`, `ToggleRadioMode`, `UpdateStationChase` and `SetRadioStation`: each thing that is done to the radio, the animation, sounds and holotapes, in its order, bit for bit. A third of them with other settings |
| `the_same_numbers_are_listed`, `categories_have_the_same_titles` | 150 series of 20 steps, and the table of titles |

With `F4_ALL_PAGES` there are 20 times as many series. All of that passed in release, in 30 s.

Each test checks that what it is about came up often enough. Six more tests are in the crate and need no game: the dial with numbers worked out by hand, where alternatives stand, and several news in one frame, which the original does not have.

**The C++ misleads in two places.** What it calls the editor ID of a quest in `GenerateStandardQuest` is the file of its animation (`SNAM`). And `Workshop::GetBeds` takes the base of the actor value like `GetPopulation`, unlike all others; only the machine code shows that.

**54 errors were planted**, one at a time, in all files of the slice. The tests against the game found all of them, and those in the crate eight of them too. None was missed.

**Where the game is not itself:** texts of quests, the list of targets that are shown, `MapMarker::GetTrackingRef`, names of actor values and places, `RadioManager`, the player's animation and sounds are replaced, with the same answers for both. Scaleform is a list of values.

## What was not tested

- **No real movie.** That needs all pages together.
- **Who sends the news, and that none is missing.**
- `onQuestSelection` without a menu as its third argument, which the original would call anyway.
- A station whose name becomes empty: the game marks it as changed when it has no name after an empty one. Nobody sees a difference.

## Decisions

- **Each subject has a trait of its own**, as in `2-pipboy-person`, so that an engine can give them one after the other.
- **News says what is different, and the state is read when it is taken over.** So an objective that is already listed is not added again when several come in one frame.
- **The state of an objective is `Progress` and `is_displayed`**, and not the six states of the original: everything here asks for one of the two.
- **`Needs` has numbers of the workbench, and the ratings are made here**, as the page is the only one that shows them.
- **Stations stand in the order in which they were found.** In the original, it is that of a hash table.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The order of stations, as the movie gets them | That of a hash table | That in which they were found | Nobody, if the movie sorts them, which was not looked up | `stations_are_listed_the_same` gives the game our order |
| The journal has more than `iMaxQuestObjectives` objectives | The Pip-Boy is told of the quest that is first afterwards, and takes that one out | It should be told of the one that is gone: `News::Dropped` | Who has 3,000 objectives | None, as it is up to who sends the news |

Found and not fixed:

| What | Effect |
|---|---|
| When a quest gets or loses its markers, all objectives in its entry lead to where the one does that it is about (`PipboyQuestData::UpdateQuestTarget`) | Above all among small quests, "show on map" can lead to another one until something becomes of the objective |
| If a small quest is taken out of the journal, the whole entry for small quests goes | It is back with the next news of a small quest |
| The dial moves by `fRadioStationChaseSpeed` in each frame, whatever time that took | It is faster with more frames |
| On the way to a station beyond the end of the scale (80 to 110), the dial stops there and never arrives, unless the station is within one step | The owner's plugins have senders from 0 to 1010. Whether the Pip-Boy can find any of those beyond the scale was not looked up |
| Who switches the radio off and on again at the page, and then off, lets the player reach for the dial when it goes off | The animation is the wrong one, and a holotape stops |
| A settlement counts as the player's at the start if the actor value is not 0, and later only if it is 1 or more | Only mods that use parts of a whole |
| `PipboyQuestData` knows a fourth kind of news about quests, which marks the entry for small ones as followed. Nobody sends it, so it is left out | None |

## Ledger

73 rows, all of the slice: 53 `ported`, 13 `generated`, 7 `dropped`. They were given to `cargo xtask mark -` as one list and can be read from the ledger. Of the dropped, four are the lists of who listens, as news comes with the frame, two are only for the app on a phone, and one does nothing.

`0x140c39a60` and `0x140c3a3c0` are in the list of functions that were picked again for plugins. Both are `ported` here, by a test that calls them.

Rows of other files whose work is done here as well, for who has them. They are not marked:

```
cargo xtask mark ported "f4_ui::pipboy::workshops::rating crates/f4-oracle/tests/pipboy_quests/workshops.rs::settlements_have_the_same" 0x1401eea40 0x1401eeb10 0x1401eeb70 0x1401eebd0 0x1401eec30
cargo xtask mark ported "f4_ui::pipboy::workshops::Listed::count crates/f4-oracle/tests/pipboy_quests/workshops.rs::settlements_have_the_same" 0x1401ee7d0 0x1401ee810 0x1401ee850 0x1401ee890 0x1401ee8d0 0x1401ee910 0x1401ee950
```

## Rules

Checked over the whole diff: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `coll`, `closure`, `test`, `unsafe`, `lint`, `anti`. Repaired: what a settlement needs was asked for once for each line, and is asked once now; `is_on`, `frequency`, `tune` and `switch` said too little beside the other traits of an engine and are `is_radio_on` and so on; each item was pushed into the movie by a call of its own, and a list goes there at once now. Left aside:

- `trait-default-methods`: the traits have no defaults, as an answer that somebody forgot would be shown to the player as true.
- `type-no-stringly`: values of the tree and members in the movie go by text, as movies of mods read them. Each name is a constant or in one table.
- `coll-map-choice`: quests, objectives and settlements are looked for one after the other. There are few, and their order is that of the page.
- `perf-collect-once`: `objectives`, `workbenches` and `statistics` give lists, so that an engine can make them from several parts.

## Slices that should follow

1. The traits for the engine, now that all groups of the Pip-Boy have a source and a page, and the lists of them for `menu::kind` and `Pipboy::begin_game`.
2. The real `PipboyMenu.swf` with all pages.
3. The owner decides about the targets of small quests and the speed of the dial.
