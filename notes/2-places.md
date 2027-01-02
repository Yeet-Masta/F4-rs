# 2-places: which place something is in

Dependencies: `f4-world` uses `bitflags` now (HANDOFF.md, section 4). So its `Cargo.toml` and `Cargo.lock` changed, which the brief does not name.

This is W1c. It builds on `2-extra-data`, which is in `main`, and on **`2-who-appears`, which is not**: that branch has the levels of areas, when enemies come back, and the state of an area in `f4-forms`, where people need them. So it is merged into this one, and there is one version of each.

## What there is

Everything is in `f4_world::places`.

| What | Where |
|---|---|
| To which location and area with enemies a cell, a world, a point or a reference belongs, now and at first | `Atlas` |
| What the level of a reference follows from | `Atlas::level_place`, which gives a `Place` of `f4_forms::levels` |
| What can own a reference by default: its area, its cell, and the area of that | `Atlas::around`, for `References::owner` |
| Locations inside of others, keywords, music and the faction for crimes that nobody reported | functions of `places::locations` |
| Cleared or not, numbers that scripts write down, roles of what the game made, how many cells are loaded | `LocationState`, in `Locations` |
| Who of the special objects is dead, disabled, destroyed or back, while their cells are not loaded | `Fates`, `Witness` |
| Locations that scripts linked | `LocationLinks` |
| When the player came to an area and left it, its level, when it was reset | `Zones` |
| Regions at a point: weather, music, sounds, borders, how things are drawn, and the name for the map and for saves | `places::regions` |
| The name that one sees on coming to a place, or that one found it | `References::arrive_at` |

`Places` has all that changes, by key. Nothing of it is in `Engine` yet, as `2-cells` has that file.

## How it is used

- **`Atlas::follow` has to be called after each plugin**, with the plugin and its data, right after `Forms::load`. See the first decision.
- **A level is decided when the player enters a world or a room** (`ZoneState::choose_level`, for the area of that world or room). It stays for the whole game, until a script resets the area. That everything comes back after some days does not change it.
- **The player's area changes** with `Places::change_zone`, and their location with `PlayerLocation::enter`. The latter gives what scripts (`OnLocationChange`) and quests hear of. For the player, the original does not look for the location again: it takes that one.
- **Quests and the story** ask `LocationState::check` (is it cleared), `available` (is there somebody with this role), `count_dead`, `locations::has_keyword`, `nearest_with`, `is_within`, `have_common_parent` and `LocationLinks`. Which references quests reserved comes in as a function.
- **`Witness` asks whether a dead actor in the world would come back now**, as that depends on what they are doing (`Actor::ShouldReset`).

## Result

All in `crates/f4-oracle/tests/places.rs`. The game reads the records itself and links them with its own `InitItemImpl`.

| What | How it was compared | Result |
|---|---|---|
| The owner's seven plugins: 487 locations, 362 areas, 62,394 cells, 13 worlds | Parent, area, music, and every keyword of the game for each location; location and area of each cell and world; the location of each square that has a cell, and of 200 points of any size in each world | The same |
| 5,000 references in random places of these plugins | Area, location now and at first, inside which location, faction for crimes, owner, rank, level, and the level with its variation, for random players and settings | The same |
| 10,000 points in cells of these plugins that have regions, half of them at corners of regions | Weather, music, sounds, borders, how precisely and how far things are drawn, the name for the map | The same |
| 200 made-up games of two plugins that change each other | The same as above | The same |
| 200 games of 25 steps each | About 20 kinds of changes to areas, locations, roles, links and objects, and after each everything that one can ask | The same, also what has to be saved |
| 4,000 walks to places on the map | What one sees, and what the map shows from then on | The same |

The owner's plugins have few regions with a name on the map, and only two references of the sample have an owner. Both are mostly tested with made-up plugins.

## Decisions

- **The atlas follows the plugins one by one.** If two records say something else about the same square of land, the later record counts, whichever locations they are about. `DLCRobot.esm` has such a case: it gives a square to a new location, and then takes it from an older one, so that it belongs to the world. `WorldLocation::cells` has no order between locations, so `Forms` alone cannot say it. **This belongs into `Forms::load`**, as for `World::cells`; then `Atlas` could be made at once. `f4_forms::territory::Territories` has the other order and gives the wrong location for that square.
- **The location of a cell is that of its area**, before the one that its record names. So a room in a house can be in the town for the game, if only the town has an area. That is what the original does.
- **Names of squares of land are never shown.** The original throws them away.
- **What is always there is in no cell** as long as the cell around it is not loaded (`Spot::World`). Its place in the world counts then, and not the cell for such things.
- **Bugs of the original that saves and scripts can see are kept:** that a location is *not* cleared any more is no reason to save it; taking a role takes only the first one, if something moved in between; and `forget_elsewhere` does not note a change.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Locations that are in each other | Never ends | Ends after as many steps as there are locations | Nobody: the game hangs | `a_location_in_itself_does_not_take_forever` in `crates/f4-world/src/places/locations.rs` |
| Regions for the map of which one has to count instead of others, but all such have the priority 0 | Crashes | The name of the world | Nobody | none. `made_up_regions_say_the_same` leaves it out |
| The order of all locations that are linked | That of a table of hashes | By number | A script that takes the first one | `links_lead_on_to_others` in `crates/f4-world/src/places/linked.rs` |

## What was not tested, and what is not here

- **Saves.** What areas, locations, fates and links write into a save, and read from it, is not ported: `SaveGame`, `LoadGame` and `Revert` of both, and the static ones of locations. It needs numbers of variable size (`2-save-forms`). `LocationChanges` has the bits.
- **`InitItemImpl` of locations** leaves out people and special references that do not exist or have no such role. The port keeps them, as PROGRESS.md says, and the row stays open.
- **Who calls all this**: loading of cells, death, entering, menus. `Actor::ShouldReset` and quests' reserved references are parameters.
- Experience for a place that was found (`Discovery::experience`, which perks change) is for whoever gives experience.
- How strong a region is near its border (`GetScaleBasedOnLocation`), which only the grass of regions uses, and no file has any. Mixing of other data of regions than names: nothing but the virtual table refers to it.
- A level in a world with levels to the west or the north of its first square: the original reads what is before its list.
- The order of names if regions overlap is that of the plugins; the test makes the list with the game's own function in that order.

## `2-cells` has a part of this too

It could not know this branch. `cells::reset` there has its own `ResetHours`, `ZoneTimes` and `Zones`, and `Zones::around` finds area and location of a cell. Whoever comes second should replace them by `f4_forms::zone_state`, `places::Zones` and `Atlas`. Two results can differ: that one leaves out deleted areas, and does not look for the location of a world's area.

`2-cells` also renames `Cells` to `CellStates`. `Places::reset_location` and `Atlas::around` use its `get` and `get_or_add`, which stay as they are.

PLANTED

## Slices that should follow

1. Saves of areas, locations, fates and links, once `2-save-forms` is merged.
2. `Places` and `Atlas` in `Engine`; the loader calls `follow`; `2-cells` uses both.
3. Functions of scripts for `Location` and `EncounterZone`, which are thin now.
4. Conditions about locations (in `TESConditionFunctions`), which only need what is here.

## Commands for the ledger

```text
cargo xtask mark - <<'END'
MARKS
END
```
