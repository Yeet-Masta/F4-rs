# 2-player-story: what else the player keeps (slice 59, AI59)

No new dependency. Needs `claude/2-train14`, where the branch begins.

## Result: `f4_gameplay::player`

| Module | What it says |
|---|---|
| `saved` | `SavedPlayer`: all that only the player has in a save, in the order of the file. Its `Default` is what the original's constructor gives the player, number by number |
| `resting` | `Situation::obstacle`: why the player may not sleep or wait, with the setting of the message. `Resting`: what begins and ends with a rest, what scripts are told, and when the game saves |
| `holotape` | `TapePlayer`: play, pause and end a holotape with a voice, and the radio that is silent meanwhile. Gives orders in their order |
| `light` | `PipBoyLight`: which light is made, what glows, and its color |
| `lockouts` | `Lockouts`: terminals that locked the player out |
| `radar` | `Radar`: containers that glow with a perk, as they have what the player looks for |
| `senses` | `Senses`: the picture beats with little health, and blurs with a hurt head |

**Was there already:** targets, objectives with several texts and the journal (`quests::Journal`), lines that are said once, rumors and persuading (`dialogue::Memory`), levels (`progress`), how time goes by while resting (`calendar::Rest`), what was seen of the map (`f4_world::seen`).

## What others have to give

| What | Who |
|---|---|
| Where the player's part begins in a save: behind what every actor has. `f4_save::actor::OnlyActor::Thinking` still ends with bytes, as nobody can read what actors think. Then call `SavedPlayer::read` with the same reader | The slice about `AIProcess::SaveGame` |
| `Situation`, `RestingPlace`, `Claim` | Cell, actor, `f4_ai`, effects. `menus::wait::Host::can_rest` and `can_wait_in` of `2-menu-boxes` are `obstacle(..).is_none()` |
| `TapeScene` | `f4_gameplay::scenes`. `Order::MarkResumed` is a flag of the scene whose meaning in the scene was not looked up |
| `Wearer` | Equipment, and the model for a lamp that is part of it |
| Who calls `go_on`, `update` and the rest each frame | `PlayerCharacter::Update` and `UpdateTimers`, which nobody has yet |

`SavedPlayer` belongs beside the other layouts in `f4_save`, but that crate is not among the files of this task. So `player/saved/stored.rs` repeats 150 lines of `f4_save::fields`, which is private. Moving it is mechanical: `stored!` is `fields!` with start values.

`SavedPlayer` is plain data. Nothing takes it over into `Resting`, `Lockouts`, `Journal`, `Camera` and so on yet: `Rest` and `Memory` have no way in from outside, and keys of references are only known to whoever loads the world.

## Proof

`crates/f4-oracle/tests/player_story/`, 11 tests, all ignored, 2 seconds in debug. Profiles `exe` and `saves`. 7 plain tests are in the crate.

| Test | What is equal |
|---|---|
| `players_are_read_and_written_again` (B) | The same bytes for the players of the four saves. As the place where they begin is not known, every place is tried, and exactly one fits |
| `a_new_player_is_the_same` (C1) | Every start value, with the game's constructors of the player, the camera and its views |
| `made_up_players_are_loaded_and_saved_the_same`, `the_game_loads_and_saves_real_players_the_same` (C1) | 400 made-up players and the four real ones go through the game's `LoadGame` and `SaveGame`: as many bytes, and every field is the same afterwards |
| `the_player_may_rest_in_the_same_situations` (C1) | 20,000 situations: yes or no, and the message |
| `resting_begins_and_ends_the_same` (C1) | 20,000 steps of sleeping, waiting, waking and getting up |
| `holotapes_play_the_same`, `the_light_is_switched_the_same`, `terminals_lock_the_player_out_the_same`, `containers_glow_from_the_same_distance` (C1) | 20,000 steps each, with the orders in their order, and the color of the light bit for bit |
| `the_picture_shows_wounds_the_same` (C1) | 30,000 steps of `UpdateTimers`, bit for bit |

**Found by C1 and not by real saves:** the view of animations stands behind that of somebody who is down. My first version had it earlier, and wrote the same bytes, as both are alike in all four saves.

**Where the game is not itself:** forms are made up and only handed on. Loading and saving of what every actor has, tasks, sounds, events and everything about other people are replaced.

**29 errors were planted**, one at a time, in all files of the module. The tests against the game found 28 of them at once. One was missed: a blur that begins one frame late if its time is over to the point. The test uses times now that often end so, and finds it.

**A test that failed now and then** came up with that: what loading leaves outside of the player (how the camera shakes, what a talk forbids, a list for magic) stayed for the next test. `Original::new` puts it back. Afterwards all tests passed 80 times in one process in any order, and each alone.

## Not tested

- Fields that loading leaves to others were given to the game by the test: both races, sex, whether the body is seen, and the light. The marker on the map was compared where the game hands it on. Paint on the face was only counted, as it needs a race with colors; `2-save-people` compared its layout.
- **Ammunition** (`SavedPlayer::ammo`) is empty in all saves and in the test. Its layout is that of other inventories, and a plain test has it by hand. Ammunition with data of its own is an error.
- What `Radar::update` does when something comes and goes is only read, and has a plain test.
- Layouts before 67. The running game.
- Meanings that are only read from the C++ and not certain: `Action::seconds`, `FreeView::rotation`, `creation`, `magic_crosshairs`.

## Rows for CHANGES.md

Changed: nothing on purpose.

Found and not fixed:

| What | Effect |
|---|---|
| The original does not end an empty text when it reads the bone that a view follows (`BGSLoadGameBuffer::LoadStringA`), and takes what lies in memory | A view could follow any bone after loading. Ours has no such problem, as an empty text is empty |
| A terminal is only forgotten once all that locked the player out before it are (`Lockouts::is_locked`) | If a perk makes the time shorter in between, the later one waits for the earlier. Kept |
| A bed of somebody who is too far away counts as owned by somebody alive, but that of a faction nobody of which is near is free (`Claim`) | Kept |
| The strength of the heartbeat follows the settings that were there at its first time | Ours follows them always. Nobody changes them while playing |

## Ledger

124 rows were given to `cargo xtask mark -` and can be read from the ledger: 33 `ported`, 11 `generated`, 80 `dropped`.

- 76 of the dropped are the sources of the player's events and who signs up for them. Who calls each was looked up. Statistics are counted by `Statistics::count`, quests write into `Quests::requests`, and the rest is given back as a value. Nobody ever signs up for seven of them.
- Four rows of quests were done by `2-quests`. Its test runs the game's own functions, which was checked with a debugger for the ones marked here.
- Resting, terminals and the parts of a save are from slices 32, 58 and 62, or had no slice.

Rows of other files whose work is done here as well, for who has them. They are not marked:

```
cargo xtask mark ported "f4_gameplay::player::saved::views::Views crates/f4-oracle/tests/player_story/saves.rs::made_up_players_are_loaded_and_saved_the_same" 0x1412441e0 0x141244330 0x141252820 0x1412529a0 0x1412458c0 0x141245a00 0x1412478b0 0x141247990 0x14083b3f0 0x14083b450 0x141246cd0 0x141246ce0
cargo xtask mark ported "f4_gameplay::player::saved::things::HeldItem crates/f4-oracle/tests/player_story/saves.rs::made_up_players_are_loaded_and_saved_the_same" 0x140e6e810 0x140e6e8c0 0x140e6f6e0 0x140e6f770 0x140e6f8b0
cargo xtask mark ported "f4_gameplay::player::saved::JournalObjective crates/f4-oracle/tests/player_story/saves.rs::made_up_players_are_loaded_and_saved_the_same" 0x140568540 0x1405685f0
```

Left open on purpose, all `todo`:

- `SaveGame` 0x140ea75b0 and `LoadGame` 0x140ea9650 of the player: the layout is done, but they also collect from the running game and change it. `PlayerCamera::SaveGame` and `LoadGame` in the same way.
- **The arc of a grenade** with its perk: 0x140ec4430, 0x140ec4930, 0x140ec4a10, 0x140ec7bc0, 0x140ec7d10, 0x140ec7e60. It needs rays, curves and a model that is made for it.
- **Lights on the player** other than that of the Pip-Boy: 0x140eb0eb0, 0x140eb0f60, 0x140eb1070, 0x140eb1280, 0x140eb12e0, 0x140eb3dd0, 0x140ebabb0, 0x140ebaca0, 0x140ebad30, and what glows on models: 0x140ec1450, 0x140ec7280, 0x140ecefb0. They belong to the scene.
- Which references the radar asks: 0x140ec76a0, 0x140ec7850, 0x140ec79f0, 0x140ece640, 0x140ecf480, 0x140ed03f0, 0x140ed0610.
- Quest markers when somebody moves (0x140ea4b10), the marker and the list of markers of the map, and the way to them (0x140eb76e0 and its neighbors of slice 58).
- Small ones with work of others: `FinishLevelUp`, `SetLevel`, god mode, messages about charges, effects and notes, and the meter for critical hits, which `2-vats` has.
- All rows of slices 55 to 58, 60 and 61 in `PlayerCharacter` that are not about resting. Fast travel, moving the player and followers are the largest.

## Slices that should follow

1. **What actors think in a save** (`AIProcess::SaveGame`). Then the player is read from beginning to end.
2. **Loading the player**: from `SavedPlayer` into the modules, and back. `Camera`, `Memory` and `Rest` need a way in.
3. **The player's frame** (`Update`, `UpdateTimers`), which calls what is here.
4. **Fast travel and moving the player**, slice 58 without resting.
5. The arc of a grenade.

## Review against the skill

Checked over the whole diff: `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `trait-`, `conv-`, `doc-`, `num-`, `coll-`, `closure-`, `macro-`, `mem-`, `test-`, `unsafe-`, `lint-` and `anti-`. Repaired: a struct for two distances that nobody needed, a name for a sound that borrowed from the light for no reason, and the comparison with a share of health that is no number. Left aside:

- `macro-prefer-functions`: `stored!` declares structs with their order in the file and their start values, so that reading, writing and the default cannot differ.
- `api-newtype-safety`: times and distances are plain numbers with their unit in the documentation, as everywhere here.
- `coll-map-choice`: what glows and which terminals are locked are short lists, looked through one after the other.
- `type-enum-states`: kinds of actions, weapons and holding stay numbers, as their meanings are not known.
