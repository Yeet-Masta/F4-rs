# 2-pipboy-person: status, perks and SPECIAL in the Pip-Boy (U6b)

Slice 18 of `2-map-interface.md`. No new package. **Needs `2-ui-items`** (pull request 125), which is merged into this branch: damage and resistance by kind are its `items::figures`, and the player's judgment is its `items::Judge`.

## What is there

| Module of `f4_ui::pipboy` | What it does |
|---|---|
| `person` | `Person`: what the Pip-Boy has to know of the player. `News`: what is different since the last frame. `Care`: what the page does in the game |
| `person::info` | `Info` fills `PlayerInfo`, `InfoPage` shows it: health, action points, load, caps, level, date, health that comes back, damage, resistance in all and for each place of the figure |
| `person::stats` | `Stats` and `StatsPage`: limbs, medicine, effects, and the buttons for stimpaks, RadAway and the sounds of perks |
| `person::effects` | `LastingEffect`, and the list of effects by what they come from, with strength, time and name |
| `person::ailments` | `Ailments`: the flags of the figure. `radiation_share`, for meters |
| `person::strength` | `strength`: how strong an effect is for the player after perks, difficulty and resistances, as all menus show it |
| `person::figure` | Which places of the figure armor covers, and which share each gets |
| `person::special` | `Special` and `SpecialPage`: the seven attributes |
| `perks` | `Perks` and `PerksPage`: all perks that players can have with their ranks, and the list of those that the player has |
| `status` | `Status`: `IsDataUnavailable` |

**Most of the original's status is for the phone.** Besides `IsDataUnavailable`, its 14 entries (dead, in dialogue, in V.A.T.S., the color, games on holotapes and so on) are read by `PipboyStatusData::IsReadOnly` and the app alone, and `IsReadOnly` only by commands of the app. That was looked up in all code of the executable. They are left out.

## What others have to give

| What | Who |
|---|---|
| `Person`, on top of `Judge` | Whoever has the whole game. Names of actor values, things and perks are links to forms |
| `Person::news` | The same: from `f4_ai::values::Consequence`, inventories, `f4_gameplay::progress::News`, magic and quests. Each variant says what it is for |
| `Judge::effect` | Should call `person::strength::strength`. `Changed` says what it needs of perks, difficulty and resistances |
| `Person::ranks` | `f4_gameplay::progress::Chain`, as the test does |
| `Person::health_gain` | `UIUtils::GetPlayerHPGain` and `GetEffectHPGain`, which the meter in the HUD needs too. Not ported yet |
| `Person::icon`, `magic_icon` | `PipboyInventoryData::GetItemIconID`, of the slice for things (19) |
| `LastingEffect::label` | `PipboyInventoryData::GetAbbrev`, the same slice |
| `Care` | Taking medicine, and the sound of a perk |

The parts are `InfoPage`, `StatsPage`, `SpecialPage` and `PerksPage`, and the sources `Info`, `Stats`, `Special`, `Perks` and `Status`. Nothing makes the lists of them for `menu::kind` and `Pipboy::begin_game` yet, as the groups of 19 to 21 are missing.

`Ailments`, `LastingEffect::is_listed`, `is_shown` and `radiation_share` are for the HUD as well, which shows the same.

## Proof

`crates/f4-oracle/tests/pipboy_person/`, C1, profiles `exe` and `plugins`, 8 tests in 8 seconds in debug. The game has the owner's weapons, armor and magic. Both sides have the same made-up player.

| Test | What is equal |
|---|---|
| `the_tree_and_the_movie_are_the_same_after_the_same_news` | 60 series of 40 frames, with news of all kinds but `Rank`: three groups of the game's own tree with each mark, and after every third frame all that the movie has. With `F4_ALL_NEWS`, 2,000 series, which were run in release: 23 seconds |
| `perks_are_listed_the_same` | 220 made-up perks with 1 to 5 ranks, in circles and alone, with other ranks of the player 240 times: the tree with its marks, and the list in the movie |
| `effects_are_as_strong` | The strength of each effect of food and spells, bit for bit, with 6 sets of flags, perks, difficulties and resistances |
| `the_buttons_do_the_same` | The four functions that the movie calls: what the player takes, and what is heard, for each perk and for other forms |
| `radiation_is_the_same_part_of_what_kills`, `what_has_no_picture_has_the_same_number` | Single functions |
| `two_weapons_are_listed_once`, `what_is_worn_counts_from_behind_another_stack` | Where ours differs, see below |

The big test checks at its end that each rare thing was shown: both hands empty, effects with their own name, in percent and without a time, all nine flags of the figure, health that comes back.

**What reading alone had wrong**, and the tests corrected: the highest number that a description is asked with stands for the effect's own strength; whether the player gets health back is decided only when an effect begins or ends, and not in each frame; `PlayPerkSound` gets the number of the perk, not that of a sound. The long run found another one: two worn stacks of one form count once.

**54 errors were planted**, one at a time. 52 were found at once, and two were missed: the number for a resistance without a picture, of which the owner has none, and a stimpak that works for ever. The tests are stricter now: the first has a test of its own on both sides, and the second is found.

**Where the game is not itself:** numbers of the player, the calendar, names of actor values in effects, pictures, how strong `Judge` finds things in the big test, and what listens to events are replaced, with the same answers for both. Scaleform is a list of values, as in `item_cards`, from which `loaded.rs`, `player.rs` and `values.rs` are used by their path.

## What was not tested

- **No real movie.** The next test should let the game's `PipboyMenu.swf` show the pages, once all groups are there.
- **The numbers of entries** are not compared. Only those of markers and items reach a movie.
- **`Status`** has a test by hand only. That the menu hands nothing over while the flag is set is in `pipboy/menu.rs`.
- **Who sends the news, and that none is missing.** That is the work of whoever implements `Person`.
- Names and descriptions are made-up texts, as the plugins only have their numbers.

## Decisions

- **News is a list for each frame**, in place of many sources of events with listeners. The sources read what is true when they are updated, and not what was true at the event.
- **Filled again whenever the original does it**, also if nothing in it is different, so that the marks are the same.
- **`Person` needs `Judge`**, so that things and effects are judged once for all menus.
- **Names for the movie are written in the code**, and not taken from the tree: a `Name` does not tell capital letters from small ones, and a movie does.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Test |
|---|---|---|---|
| Two weapons held at once, by a mod | Lists each kind of damage once more for every weapon, with 0 in all but one | Lists each kind once, with the sum | `two_weapons_are_listed_once` |
| Something worn that is not the first stack of its form | Protects nothing and does no damage on the page, as the game only looks whether the first stack is worn | Counts | `what_is_worn_counts_from_behind_another_stack` |
| The count of stimpaks when one is used | Counts one less before it is gone, and then again | Is counted when it is gone | the big test |

Found and not fixed:

| What | Effect |
|---|---|
| The date and hour are only taken over if the minute is another one | After waiting for whole hours, the Pip-Boy can show the old hour, for up to a minute of the calendar |
| The strength of an effect is that from when it began | Perks that the player takes later do not change what the page says about it |
| `UseRadaway` does not look whether there is any | Nothing is heard, unlike for stimpaks |

## Ledger

117 rows, all of the slice: 67 `ported`, 27 `generated`, 23 `dropped`. Of the dropped, 19 have the reason "only the app on a phone, which is left out, gets this", and 4 that whoever has the player gives the news. They were given to `cargo xtask mark -` as one list, as they are in the ledger now.

Two rows of slice 19 are ported here as well, and not marked:

```
cargo xtask mark ported "f4_ui::pipboy::person::figure::places crates/f4-oracle/tests/pipboy_person/news.rs::the_tree_and_the_movie_are_the_same_after_the_same_news" 0x140c0a7d0
cargo xtask mark ported "f4_ui::pipboy::person::figure::share crates/f4-oracle/tests/pipboy_person/news.rs::the_tree_and_the_movie_are_the_same_after_the_same_news" 0x140c0a960
```

## Rules

Checked over the whole diff: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `coll`, `test`, `unsafe`, `closure`, `anti`. Repaired: a function that did two things by a `bool`, names for the movie that came from `Name`, a test that only passed after another one. Left aside:

- `trait-default-methods`: `Person` has 21 functions and no defaults, as an answer that somebody forgot would be shown to the player as true.
- `perf-collect-once`: `worn` and `effects` give lists and not iterators, so that an engine can make them from several parts. They are short.

## Slices that should follow

1. The player's things (19), with `icon` and the short names of effects.
2. Health that comes back (`UIUtils::GetPlayerHPGain`), on top of `strength`, for the HUD too.
3. `Person` and `Care` for the engine, then the real movie.
