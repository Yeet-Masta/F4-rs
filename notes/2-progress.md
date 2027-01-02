# 2-progress: levels and perks of the player

No new kind of dependency: `f4-gameplay` uses `f4-core`, and `f4-oracle` uses `f4-gameplay` in its tests, as `2-magic` does too. No other branch is needed.

`f4_gameplay::progress` says how the player gets better. All of it was compared with the game's own functions, except where "Not tested" says otherwise.

| File | What it says |
|---|---|
| `level` | `Progress` is the level and the points for perks. Experience raises levels, each level gives a point, and `News` lists what others are told, in the original's order |
| `experience` | `Deed` and `Earnings`: what killing, locks, terminals, persuading, places, quests, building and crafting are worth, and what intelligence and perks make of it |
| `chain` | In this game each rank is a perk of its own, and the last one names the first. `Chain` finds the lowest, how many there are and which the player has |
| `chart` | `PerkChart` has the perks by attribute and row, which rank is shown, and whether the player could take it. `Progress::take_perk` takes one |
| `requirements` | The line above a perk's description, with what is missing in gray |
| `rank` | What begins and ends when a rank changes: abilities, quests, and changes where the game asks perks |
| `book`, `featured` | What a book teaches, once. Magazines and bobbleheads are shown, read and counted |
| `attribute`, `difficulty`, `reminder` | S.P.E.C.I.A.L., the chosen difficulty, and the message that points are left |

## What comes in from elsewhere

- `Player`, a trait: the rank of a perk, base and permanent values, the sex, whether a condition is true, and the number that a condition compares with. `2-ai-values` has ranks and values, `2-ai-package-rules` conditions.
- **Experience is an actor value**, so this does not keep it. Whoever changes it calls `Progress::experience_changed` with what it was, what was added and what it is now.
- `Progress::take_perk` only says which perk it is. Adding the next rank is the work of the values (`Perks::AddPerk`). That puts the perk into a queue, and `consequences` belongs to the moment when the queue is worked off: the new rank counts at once, its effects come later.
- After `News::LevelsDone` somebody has to take the damage off health, action points and the unused stamina, and work out the people and items whose level follows the player's.

## Decisions

- **`News` is one list**, in place of eight sources of events with listeners.
- **Which perk is "lowest" depends on where one starts:** it is the first after the perk that needs no higher level. For the nine perks that train an attribute, which all need level 0, it is the next one. The chart starts from the first perk in the order of the plugins, and the rank that the menu shows follows from that.
- **Nothing checks that a perk may be taken**, neither here nor in the original. Only the menu asks.
- `Requirements` names only the last actor value, and no other conditions, as in the original.

## Rows for `CHANGES.md`

Changed:

| What the original does | Here | Who could notice | Test |
|---|---|---|---|
| Never ends if settings make levels cost nothing | Level 65,535 is the last | Nobody: it hung | `levels_that_cost_nothing_end_at_the_highest` |
| Takes the spell of a book with the flags of a value and a spell for an actor value, and reads wrong memory | Teaches the spell | Mods with such a book | none: the owner's plugins have no such book |
| Cuts the line of requirements after 63 letters for each part, so that the tag for gray may stay open | The whole line | Mods with very long short names | none |
| `AddPerkPoints` with about two billion points overflows, and the player has fewer than before | 255 points | Nobody | `scripts_cannot_give_more_points_than_fit` |

Found and kept, for the owner to decide, as they are of the level "feel":

- More than 255 points for perks by rising in level begin at 0 again, so a player who saves up points can lose 256.
- Taking a perk without a point leaves 255 points. The game's own menu does not allow it, but another one could.
- `SetLevel` in the console adds too much if level and experience did not fit before, as it works out what is missing before it repairs that.
- Books that raise an actor value are never counted as such: the original looks whether the book teaches one after it has forgotten it.
- Perks that need level 128 or more count as if they needed a level below 0.

## Ledger

40 rows are `ported`. This was given to `cargo xtask mark -`:

```text
ported    f4_gameplay::progress::level::Progress::span crates/f4-oracle/tests/progress.rs::levels_are_done_in_the_same_parts    0x140ea18b0 0x140ea19d0
ported    f4_gameplay::progress::level::LevelSpan::share crates/f4-oracle/tests/progress.rs::levels_are_done_in_the_same_parts    0x140ea1910
ported    f4_gameplay::progress::level::Progress::missing_experience crates/f4-oracle/tests/progress.rs::levels_are_done_in_the_same_parts    0x140eabf20
ported    f4_gameplay::progress::level::Progress::rise crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140ea1a70 0x140ea1ca0
ported    f4_gameplay::progress::level::Progress::experience_changed crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140ec1f40
ported    f4_gameplay::progress::level::Progress::experience_for crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140ea1d60
ported    f4_gameplay::progress::level::Progress::set_perk_points crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140eb8ba0
ported    f4_gameplay::progress::chart::Progress::take_perk crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140e9eb70
ported    f4_gameplay::progress::experience::Earnings::earned crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140db90f0
ported    f4_gameplay::progress::experience::WorkshopBuilding::points crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x1401fc400
ported    f4_gameplay::progress::experience::Crafting::points crates/f4-oracle/tests/progress.rs::deeds_and_choices_lead_to_the_same_player    0x140b1a6f0
ported    f4_gameplay::progress::chain::circle crates/f4-oracle/tests/progress.rs::chains_have_the_same_ranks    0x140570610
ported    f4_gameplay::progress::chain::Chain::of crates/f4-oracle/tests/progress.rs::chains_have_the_same_ranks    0x140c33390
ported    f4_gameplay::progress::chart::PerkChart::new crates/f4-oracle/tests/progress.rs::players_choose_from_the_same_chart    0x140b39b20 0x140b3a440
ported    f4_gameplay::progress::chart::is_playable crates/f4-oracle/tests/progress.rs::players_choose_from_the_same_chart    0x140570ea0
ported    f4_gameplay::progress::chart::is_for_sex crates/f4-oracle/tests/progress.rs::players_choose_from_the_same_chart    0x140570ef0
ported    f4_gameplay::progress::chart::place crates/f4-oracle/tests/progress.rs::players_choose_from_the_same_chart    0x140571690
ported    f4_gameplay::progress::requirements::Requirements::line crates/f4-oracle/tests/progress.rs::requirements_read_the_same    0x140571290
ported    f4_gameplay::progress::attribute::Attribute::value crates/f4-oracle/tests/progress.rs::attributes_are_those_of_the_game    0x1412c14a0
ported    f4_gameplay::progress::attribute::Attribute::of crates/f4-oracle/tests/progress.rs::players_choose_from_the_same_chart    0x1412c1500
ported    f4_gameplay::progress::rank::consequences crates/f4-oracle/tests/progress.rs::ranks_begin_and_end_the_same    0x140571090
ported    f4_gameplay::progress::rank::consequences_of_losing crates/f4-oracle/tests/progress.rs::ranks_begin_and_end_the_same    0x140571190
ported    f4_gameplay::progress::rank::consequences_of_loading crates/f4-oracle/tests/progress.rs::ranks_begin_and_end_the_same    0x1405711f0
ported    f4_gameplay::progress::rank::gained crates/f4-oracle/tests/progress.rs::ranks_begin_and_end_the_same    0x14056f7b0 0x14056f9f0
ported    f4_gameplay::progress::rank::lost crates/f4-oracle/tests/progress.rs::ranks_begin_and_end_the_same    0x14056f830 0x14056fa50 0x140570300
ported    f4_gameplay::progress::book::Reading::new crates/f4-oracle/tests/progress.rs::books_teach_the_same    0x140336eb0 0x140338830
ported    f4_gameplay::progress::difficulty::chosen_difficulty crates/f4-oracle/tests/progress.rs::difficulties_change_the_same    0x140eb06b0 0x140eb07c0
ported    f4_gameplay::progress::difficulty::DifficultyChange::new crates/f4-oracle/tests/progress.rs::difficulties_change_the_same    0x140eb06e0
ported    f4_gameplay::progress::difficulty::DifficultyChange::for_new_game crates/f4-oracle/tests/progress.rs::difficulties_change_the_same    0x140eb0810
ported    f4_gameplay::progress::difficulty::LoadedDifficulty::new crates/f4-oracle/tests/progress.rs::difficulties_change_the_same    0x140eb0920
ported    f4_gameplay::progress::difficulty::survival_flag crates/f4-oracle/tests/progress.rs::difficulties_change_the_same    0x140eb0a20
ported    f4_gameplay::progress::reminder::Reminder::advance crates/f4-oracle/tests/progress.rs::players_are_reminded_at_the_same_time    0x140b3a570
```

Left open on purpose:

- `PlayerCharacter::FinishLevelUp`, 0x140ea1b80: `News::LevelsDone` tells of it, but what it does is the work of the values and of who appears.
- `PerkAccumulatorFunc::PopulateItem` and `CreatePerkObject`, `LevelUpMenu::PopulateGrid`, `SelectPerk` and `GetPerkDescByRank`: the rules in them are here and were compared, but nothing fills the movie yet.
- `BGSEntryPointPerkEntry::ApplyPerkEntry`, 0x140570280: also sets a variable of the behavior graph for some entries. `Consequence::Begin` has what that needs.
- `Game.AddPerkPoints`, `GetXPForLevel` and `RewardPlayerXP`: the functions for scripts have to call this module.
- `UIUtils::GetSPECIALActorValueInfoByFormID`, the rows of events (`RegisterSink`, `QEventSource`), and the rest of slice 59: quest targets, holotapes, radio, lights and lines that were said. None of these is about progress.

## Not tested

- **`featured` was only read**, in the C++ and the machine code of `AddInventoryItem` and `InspectFeaturedItem`. Its test is by hand. Running these needs an inventory in the game.
- The points for places and quests, and the places where perks change points for a kill (82) and a new place (120), are from the machine code. The functions around them need a world.
- The points for persuading were compared by an earlier test, and not again here.
- The queue between a new rank and its effects, the setting `bTEMPGridRowsByLevel:Pipboy` (rows by level, off by default), and the running game.
- Conditions of perks that ask about other things than values, sex and perks. No perk of the owner that players can take has one.

## Slices that should follow

1. The menu for perks and the one for S.P.E.C.I.A.L. (`game/interface`), on top of `PerkChart`.
2. Joining this with the values of actors once `2-ai-values` is in: `Player` for the real player, and the queue for perks.
3. Quest targets, holotapes, the Pip-Boy's light and lines that were said, which the map put into the same slice.
