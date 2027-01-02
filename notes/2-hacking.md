# 2-hacking: hacking, terminals and locks

Slice 22 of `2-map-interface.md`. No new package, and no file outside of the brief but `ledger/game-interface.csv`. The branch begins at `claude/2-train7`.

## Result

| Module | What it does |
|---|---|
| `f4_gameplay::hacking` | `Hacking`: one game of words. Where the player points, going on, brackets, duds, tries, likeness |
| `hacking::dictionary` | `Dictionary`: the words of `Interface/FalloutDict.txt`, and which of them go together |
| `hacking::board` | `Board`: the letters with the addresses in front, and where each letter is in the text |
| `hacking::pages` | Which text a terminal shows and what can be chosen, by its conditions and by what it is linked with |
| `f4_ui::menus::terminal` | `TerminalMenu`: pages, history, texts, pictures, answers, logging in, scripts, holotapes, and hacking as one sees it |
| `terminal::buttons` | `TerminalMenuButtons`, the second menu, which says what the keys do |
| `f4_ui::menus::lock` | `LockMenu`, and `Mechanism`: the angles of lock and pick, and when it breaks |
| `lock::bar` | `Bar`: the bar of a menu, for both. Other menus need the same, so it could move to `f4_ui::buttons` |

**How they get what is missing.** Both menus have a trait `Host`, which whoever joins them implements for the engine, with a sentence for each function. The most important:

| `Host` of | Needs | Who has it |
|---|---|---|
| Terminals | `first`, `place`, `access` | `f4_gameplay::activate` and `f4_world::lock` |
| | `header`, `welcome`, `body`, `entries` | `hacking::pages`, and the names and values that `f4_world::tags` puts into texts |
| | `run` | Scripts: `OnMenuItemRun`. Then the menu has to get `terminal::scripts_are_ready()`; after 5 seconds it goes on without |
| | The game of words | `Hacking`. Its `Answer` and `Direction` are there twice, as `f4-ui` does not know `f4-gameplay` |
| | `tape`, `insert_tape` and others | Slice 23, with the program of a holotape in front of the menu |
| | `open`, `close` | The screen of the terminal as a model, modes of the HUD, getting up |
| Locks | `job`, `risk`, `key_chance` | Perks (places 59, 63, 65, 86 and 90 of the game), `2-ai-detection` |
| | `show_models`, `animate`, `turn_lock`, `turn_pick` | Slice 26, models in menus |
| | `take_turns` | Sticks and the mouse. `Menu` hears only of buttons |

After `Answer::Accepted`, the host gives `Deed::Terminal`, unlocks, and tells scripts, quests and statistics.

## How it was compared (C1)

`crates/f4-oracle/tests/hacking.rs`, with the game's own `HackingGame`, `TerminalMenu`, `TerminalMenuButtons` and `LockpickingMenu`. What they call in Scaleform and in the rest of the game ends in stand-ins that write it down, and our menus have to write the same lines in the same order.

| Test | What is equal |
|---|---|
| `made_up_words_make_the_same_games`, `the_words_of_the_game_...` | 799 games each: the board, words and their places, each movement with keys and mouse, what is lit up, each answer, tries. For all lengths and 0 to 20 words |
| `every_terminal_has_the_same_pages` | The first page of all 1,069 terminals of the owner's plugins, with conditions that are all true and with others |
| `terminals_answer_the_same` | 1,999 visits of up to 80 steps, from real terminals to those that they lead to, with links, passwords, hacking, holotapes, scripts that take too long, and keys |
| `the_buttons_say_the_same` | The second menu |
| `locks_turn_and_picks_break_the_same` | 399 locks of up to 1,200 frames: each angle bit for bit, health of picks, sounds, rumble, animations, crimes, keys |
| `the_same_locks_can_be_picked` | All 16 cases of who can begin |
| `the_menu_is_like_the_game_s` (two), `words_are_those_of_the_game` | Features, depth, keys, names of functions, 18 texts and all settings |

It needs the profiles `exe`, `plugins` and, for the words and the English texts of the game, `base` (`Fallout4 - Interface.ba2`). Texts of add-ons are made up from their numbers, as `dlc` was not fetched.

### Planted errors

72 in all, in every module. In the end the tests catch 71.

- Four were missed at first and showed gaps in the tests, which are closed: a terminal that is linked twice, the border of the chance to find a key, half a second for the sound of the hard drive, and keys that the player may not use now.
- One changes nothing: whether the original asks again if somebody saw the player when the lock opens, after they were caught. The menu closes before that.

The comparison also found mistakes of the first version: the pick could be moved while the lock was turned, the order of some sounds, a holotape's entry where there is no place for one, and an entry for a text without a text.

## What was not tested

- No real movie, and no real menu in the stack: see `movies_hear_the_same` of `2-ui-stack` for the border.
- Where the mouse is on the screen of a terminal in space. The original changes the place in the event (`TerminalMenu::ProcessMessage`). `Menu::point` cannot change an event yet, so the mouse does not work there.
- What an entry does that has the flag for a text, but no text: the original leaves what was there if the field is missing, and shows an empty text if the field is empty. Ours leaves what was there for both, as `f4_forms` does not tell them apart.
- Letters that are not ASCII. They are replaced with `?` for both sides in the test of terminals.
- `LockMenu` takes buttons and sticks in the next `update`, and the original when they come. That is the same frame.
- Rumble and the sound of a strained pick are only calls.

## Decisions

- **How often words are looked for is counted, and not timed.** The original tries for a tenth of a second before it asks for less. We try 100 times, so that the same dice give the same board on each computer. With the words of the game, the first or second try was always enough, in some 790 games.
- **The address in front of the lines is the caller's.** In the original it is where the terminal is in memory.
- **What the player points at is looked up, not kept.** So there is no moment at which it is old.
- **Words and boards are bytes.** Files of mods have no known encoding, and a byte has the place of one letter in the original too. `f4_ui::movie::decode` makes text of them.
- **`f4-ui` does not get `f4-forms`.** What a terminal is, is up to the host: `Host::Terminal`.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Hacking with a dictionary that has too few words that go together | Stands still for up to some 10 seconds, and the board depends on the speed of the computer | Tries a fixed number of times | Mods with few words | `made_up_words_make_the_same_games` |
| Choosing or going on in the same frame as a movement | Works with what was pointed at before | Works with what is pointed at now | Nobody, as far as known | `corners_of_the_board_have_no_way_out` |
| The movie of a terminal on the Pip-Boy asks for the place for holotapes | Crashes if there is a holotape | Does nothing | Movies of mods | None: the original ends |
| The movie names a letter outside of the board | Points at memory behind it | Nothing | Movies of mods | `the_screen_has_addresses_in_front_of_lines` |

Found and not fixed:

| What | Effect |
|---|---|
| `fLockpickBrokenPicksMult` is never used: the sweet spot is chosen once, before a pick can break | Broken picks do not make a lock easier |
| Only the newest of the chosen words decides whether the next one goes with them, though all are compared | Boards have words that share no letter with most others |
| A negative number of tries from perks gives five | None of the game's perks does this |

## Ledger

111 rows of `menus/TerminalMenu` and `menus/LockpickingMenu` are closed with `cargo xtask mark -`: 79 `ported`, 23 `generated` (containers, factories, start-up code), 9 `dropped`. 14 stay open:

| Rows | Who should take them |
|---|---|
| `LockpickingMenu::Init3DElements`, `RotateLockpickModel`, `RotateLockModel` | Slice 26: models, light, and where the pick is for an angle |
| `TerminalMenu::InitMenu`, and the search for `Screen:0` and what hides it (0x140bce2b0) | Who draws menus on models. What it does with pages is done |
| `TerminalMenu::ProcessMessage` | The same, for the mouse. All else in it is done |
| `SwapMovies`, `PlayHolotapeMovie`, `StopHolotapeMovie` | Slice 23 |
| `GetTopLevel`, `GetCurrentHolotape`, and the lists of holotapes (0x140bce1a0, 0x140bce840, `HandleHolotapeSelection`) | Who implements `Host`, with slice 23 |

Not touched, as they are no rows of this slice: 9 of `BGSTerminal`, and `Terminal.ShowOnPipboy` for scripts.

## Slices that should follow

1. **Join them**: `Host` for the engine, in `f4-game`, once the stack of menus runs there.
2. **Sticks, and places on a model, for `Menu`**: a way to get a movement of a stick, and to change where the mouse is.
3. Slices 23 and 26, as above.
