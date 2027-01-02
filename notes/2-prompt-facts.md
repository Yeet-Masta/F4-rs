# 2-prompt-facts: what one looks at, as facts of the HUD

Joins `2-hud-rollover` and the choices of `2-menu-boxes` with `2-hud-whole`. **No new dependency.** Begun at `claude/2-train15`, which is not in `main` yet and has to be merged first.

## Result

| Where | What is new |
|---|---|
| `f4_ui::hud::facts::Facts` | Has the small list (`keeper`), the prompt (`finder`) and `remapped`. `aim` and `crime` are in `finder` now. `update` asks for the list, then for the prompt, then for all the rest |
| `Facts::look_again` | Lets the next `update` ask for both. Without a reason, nobody asks |
| `facts::Senses` | Five questions more: `picked`, `now`, `things`, `choices`, `sight` |
| `facts::Deed` | `List` and `Prompt`, which come before the others |
| `facts::Host` | `icons`, for the buttons of both. All other traits that they need are implemented |
| `hud::parts` | All 30 parts. No place of the movie is left |
| `f4_world::CommandKind` | The one type for what the player tells companions, in place of `rollover::command::Command` and `CommandKind` in `f4-ai`. The words are `Words::of_command` |

**What was there twice and is gone:** `sight::Choice` and `sight::Buttons` (now `choices::Choice` and `choices::Rollover`), and `Now::choices` beside `Situation::choices`. `Keeper::look` takes the choices as an argument and counts them.

## For who joins this with the game

- **`Sight` comes from `Senses` without what the facts know:** they fill in `buttons`, `choices`, `is_suppressed` and `shows_contents`.
- **Call `Facts::look_again`** when something changes that is in `Picked`, `Now`, `Choices` or `Sight`, after `Keeper::note_moved`, after each button for the list, and when a menu closes that stops the player. That the HUD opens, and that a mode or a menu hides both, the facts notice themselves. Calling it in every frame would work too, but then the movie shows the prompt anew in every frame.
- **Menus** still go to `facts.keeper.note_menu`.
- **Buttons** go to `facts.keeper.press` first and to `facts.finder.press` after it, both before `Facts::update`. What `Finder::press` gives is the number for `Choices::chosen`.
- `facts.settings.list` has `uQCInventorySortThreshold`, which whoever fills a `Shelf` needs. `Facts` cannot be asked during `update`, so copy it before.
- `facts.targets.look` is not filled from `finder.in_reach`, as only the world knows whether that is somebody.

## Proof

All C1, profiles `exe plugins base`.

| Test | What is equal |
|---|---|
| `hud_frame::the_hud_does_the_same` | The game's `HUDMenu` and ours now have all 30 parts. Prompts, lists, crimes and other buttons come between everything else, by chance and in a chosen series |
| `hud_frame::the_same_is_found_out_first` | The order of a frame: list, prompt, then the eleven others. Without news about what one looks at, the game leaves out the first two, and so do we |
| `hud_rollover::the_list_does_the_same` | New: modes come as the game's own event, so which of them hide the list is compared too |
| `hud_frame::a_list_comes_before_the_prompt`, `what_perks_offer_…`, `the_hud_opens_…` | Without the game: what arrives where, and when somebody looks again |

**Planted errors:** 20, one at a time, and all are found. Four got past at first: the choices did not reach the list, another part of the HUD decided when both are hidden, the prompt told its deeds before the list, and a crime was not red in `hud_frame`. For them the tests got a list beside two choices, power armor, and colors, without which a warning looks like everything else.

## Decisions

- **The facts do not guess whether something changed.** The original has eleven events for that. Here one function stands for all.
- **Two cases went from the tests, as the game cannot get there:** a third kind of buttons besides one and two, and choices that are there but not shown. `MultiActivateManager` only ever sends the numbers 0 and 1, and counts choices as shown as soon as there is one.
- The original looks only at the prompt again when only the extra data of a thing changed. Here the list is looked at too, which finds the same again.

## Rows for CHANGES.md

None.

## Ledger

```text
ported	f4_ui::hud::facts::Facts::update crates/f4-oracle/tests/hud_frame/whole.rs::the_same_is_found_out_first	0x140ab66a0
ported	f4_ui::hud::quick_container::keeper::Keeper::set_fitting crates/f4-oracle/tests/hud_rollover/container.rs::the_list_does_the_same	0x140a91600
ported	f4_ui::hud::rollover::command::Words::of_command crates/f4-oracle/tests/hud_rollover/commands.rs::companions_are_told_the_same	0x1412be630
ported	f4_ai::packages::choose::commands::ends_by_itself crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3b0f0
```

The first two were `todo`, the others have a new path. Still open are `PerformInputProcessing` 0x140a51c10 and the rows about buttons, commands and menus that `2-hud-rollover.md` lists, as they need the running game.

## What was not tested

- Nothing runs in the game: no engine implements `Senses`.
- Each of the eleven reasons to look again. Only the first was given to the game.
- FallUI's HUD with all 30 parts.
- No picture was compared, and nothing was drawn.

## Slices that should follow

1. `Senses` for the engine: `f4_gameplay::activate` for `Target::text`, `f4_gameplay::inventory` for `Inventory`, and who calls `look_again`.
2. Who offers choices: perks (`ActivateChoiceListener`), companions (`Commands`) and scripts, as one `Source`.
