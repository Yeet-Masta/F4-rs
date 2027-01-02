# 1-ruffle-2: a mod that replaces whole menus, and pictures (U0c, M8.1, session 2)

Dependencies: none for the workspace. The experiment in `experiments/ruffle` now also builds Ruffle's renderer, and uses `f4-render` for what a device must be able to do.

## The answer

**Ruffle stays the recommendation, and nothing that was open speaks against it any more.** The third session that the brief allows is not needed.

- **FallUI - HUD**, which replaces three menus, does the same in both players: with and without F4SE, in all five layouts, with HUDFramework in it, and while the game fills it. Before this session, not one of its three movies ran in Ruffle.
- **The pictures look right.** HUD, main menu, Pip-Boy, container and loading screen were drawn without a window on software Vulkan.
- **One `wgpu`:** Ruffle's renderer runs with our 31.0.1, on a device that is set up as ours, after 110 added and 68 removed lines. The pictures are the same as with 30.0.2, byte for byte.
- **A mistake in a mod no longer ends the game:** functions that call themselves without end get an error.

What it costs is a larger patch: 903 lines added and 311 removed, in 11 files by topic.

## FallUI - HUD

It comes with `HUDMenu.swf`, `PromptMenu.swf` and `Workshop.swf`. Each was opened in both players in place of the game's own, ran for two seconds, and then got clicks everywhere, keys and names of actions.

**What it asks F4SE for.** It looks for the object `f4se` at the root of the movie.

| Function | When | For what |
|---|---|---|
| `GetDirectoryListing("Data/Interface/ItemSorter/", "*.xml")` | When the HUD or the workshop opens | Other mods that say how items are sorted |
| `GetDirectoryListing("Data/Interface/UI-Framework/HUDMenu", "*.swf")` | When the HUD opens | Movies to load into it |
| `CallGlobalFunctionNoWait("FallUI:FallUIHUD", "UpdateExplosiveCount")` | Only with an option that is off | By its name, the number of grenades |
| `AllowTextInput` | The search in the workshop | So that keys are letters |

**Without F4SE** it asks for the object again and again for a while, and then goes on without what it gives: no sorting by other mods, and no movies from that folder. Nothing else is missing. `PromptMenu` never gets the object, in the game neither: the class of its root takes no new variables.

**What else it needs of the game:**

- Its settings are files of MCM, which it loads from `Interface\..\MCM\Settings`, as text with two bytes for each letter. So paths with `..` have to work.
- It shows nothing until the game has set the color of the HUD, or for about 50 tries. The game does that on its own.
- `Date` and timers.

**Layouts.** All five that come with it give the same tree: "Vanilla HUD", the same without the offset for televisions, "Minimalistic", "Extra fancy" and "3D-Demo". **But the last would be drawn flat in Ruffle:** `rotationX`, `rotationY`, `rotationZ` and `z` only keep their numbers there. No other layout uses them, and none of the 349 movies of the game has one of these names in it. See "Still different".

**HUDFramework within it.** FallUI has code of its own for it, and loads `HUDFramework.swf` by itself. Messages go through to a movie that HUDFramework has loaded, and move a part of the HUD. So a player with FallUI does not need the changed `HUDMenu.swf` of HUDFramework, which we do not have.

Five scripts of FallUI end with an error when the HUD opens. They do so in the game too, and nothing comes of it.

**Immersive HUD** is not used any more. A small movie of our own (`Widget.as`) stands in the tests where it was, so that all tests run with what `mods` has.

## What was open in Ruffle

Patches are in `experiments/ruffle/patches`, one for each topic, and `get-ruffle.sh` applies them after `ruffle.patch`.

| Patch | What Scaleform does | Lines added |
|---|---|---:|
| `01-classes` | Takes classes in any order in the file, private names of the same spelling as one, and places for variables that clash. This is how obfuscated movies are made, and FallUI is one | 116 |
| `02-recursion` | Ends the 129th function within others with error 1023 | 43 |
| `03-stack-heights` | Runs code whose ways meet with stacks of different heights. Flash refuses the whole class | 111 |
| `04-missing-members` | Gives `undefined` for a variable that an object does not have, also if its class takes no new ones. **This is the variable called `null`** of `CreationClubMenu`, too | 12 |
| `05-colors` | Keeps the numbers of a color as they were set. Flash has steps of a 256th, and FallUI hides a sign of 1/1024 in one | 33 |
| `06-patterns` | `split` by a pattern leaves out what its groups found | 1 |
| `07-goto` | Says at once whether a clip plays after `gotoAndStop` in a script of a frame | 25 |
| `08-text-fields` | `setVerticalAlign`, `setVerticalAutoSize`, `setTextAutoSize`, and widths of letters, kerning and line spacing | 351 |
| `09-capitals` | Finds the symbol `bg` for the class `BG` | 19 |
| `10-wgpu` | Nothing. This moves the renderer to `wgpu` 31 | 110 |

**`FocusManager.findFocus` and `moveFocus`** needed no patch. They are ActionScript of ours, written by Scaleform's rules: what lies straight ahead by at least two pixels comes first, what is thinner than three is passed over, and the key Tab goes by rows. For 14 buttons, all six keys, with and without a loop and with numbers of their own, they find what the game's player finds.

**The text fields were the largest piece**, as expected. Names of things that one looks at stood 62 pixels too high, and bars of buttons were up to 6.5 pixels too wide. Now 252 combinations of text, side, wrapping and setting agree to a 20th of a pixel, but for the three points below. So the comparison of trees could become stricter: it let differences of several pixels through, and now only those up to one.

### Ruffle's own tests

Ruffle has 4,909 tests that run here. As it is, it passes all of them on this machine, those with pictures too. **With our changes, 310 fail, and they are the same 310 with either `wgpu`.** So the move to 31 breaks nothing that Ruffle tests. They were sorted by what their output says, and samples of each group were read:

| Tests | Why |
|---:|---|
| About 105 | `split` by a pattern with groups |
| 58 | Pictures. In those that I looked at, only letters differ, by a pixel. Filters and shapes are the same |
| 73 | Sizes and places of text |
| The other 74 | Surplus arguments, variables that are missing, places that are no numbers, and `gotoAndStop`: all changed on purpose |

This is a good net for the time when Ruffle is updated: the list of the tests that fail must not grow. I have not read each of the 310.

### Still different

- **3D** (`rotationX`, `rotationY`, `rotationZ`, `z`, `matrix3D`): only numbers, and nothing is drawn by them.
- A line that is wrapped and begins on the left is up to 5 pixels wider, by the space at its end. This moves nothing that we have seen.
- Text that shrinks to fit has heights that are rounded in another place, by less than a pixel.
- The format of a new field has 0 where the game has `null` for margins, indent and letter spacing.
- In `PromptMenu` and the workshop, FallUI looks for a file `CustomFonts.swf` in Ruffle and not in the game, as Scaleform finds the class of a font in a movie that nothing is imported from. Then both take the same font.
- The story of Grognak (`descriptionTxt`) has another height. The reason is not known.

## Pictures

`cargo run --release --example pictures <folder>` draws 26 pictures of 1280 × 720 without a window: the HUD with things in it, the same with FallUI, all 16 tabs of the Pip-Boy, the main menu with its saves, a container, and the loading screen. This machine has lavapipe, which needs no graphics card. A picture takes 20 to 30 milliseconds on the processor, which says nothing about a graphics card.

**What I compared them with.** The game's player draws nothing in our tests, so there is no picture of the game to lay beside them. Instead:

- With the tree of the game's player, by a test: each text of the HUD that it shows is drawn within the box where it has it, and a message that is gone leaves no pixel.
- With my knowledge of how these menus look, by eye. All of them look as I know them: fonts, icons, bars, Vault Boy, the fading names of tabs, and the curve of the radio. **The owner has to look at them beside the game once**, as I may overlook what is nearly right.
- With each other: `wgpu` 30 and 31, byte for byte.

Three things looked wrong and are not:

- The bar of health is full although the script says 64 percent. The bar of radiation lies over it, which that script never sets. Its numbers are the same in both players.
- "RADIO" stands 4 pixels higher than the other tabs. The fields have different heights, and their text is in the middle of each, in both players.
- The map and the picture of a save are black. They are pictures that the game gives to the movie, and the scripts of the tests have none.

The pictures are in `f4-private`, on the branch `claude/1-ruffle-2` in `pictures/1-ruffle-2`.

**Not drawn:** the color of the HUD, which the game gives with a shader, and the screen of the Pip-Boy.

### Ruffle's renderer or one of our own

**Move Ruffle's.** The changes are mechanical:

| | Ruffle's renderer on our `wgpu` | A `RenderBackend` of our own |
|---|---|---|
| Work now | 110 lines added, 68 removed: a new field in two descriptions, a number that can be missing, one kind of expression in `naga`, and 70 lines that stand in for `wgpu-profiler` | 11,300 lines of Rust and 1,000 of shaders in Ruffle's, of which we could leave out Stage3D and Pixel Bender. What is left is still shapes, gradients, masks, blend modes, filters and caches |
| Work later | With each new `wgpu` the same again, until Ruffle has done it itself. Ruffle was one version behind us | With each change of the trait, which has about 20 functions |
| Proof | Ruffle's tests with pictures | Ours to write |

`wgpu-profiler` has no version for 31 yet, which is why it was taken out. It only measures.

Ruffle gets our device (`Descriptors::new`) and draws into a texture that our renderer can use at once (`TextureTarget::get_texture`). No copy is needed. The test draws on a device with `f4_render::NEEDED` and no more.

## How it gets into the workspace

A plan. Nothing of it was done.

**Where the patches live.** A copy of Ruffle with one commit for each topic, as a repository of its own beside F4-rs, and a `git` dependency with a fixed `rev`. Cargo cannot apply patches by itself. The other ways are worse: a submodule with patches needs a script before each build, and a copy of the source here would be 40 times as large as what we change. The patches stay here until then, and make that repository: `get-ruffle.sh` does it. Updating is `git rebase` there, then Ruffle's tests against the list of the 310, then ours.
The owner has to make that repository. **Until then, nothing of Ruffle can go into the workspace.** It can be public: Ruffle's license is MIT or Apache-2.0, and no patch has anything of the game.

**What CI needs:**

- **Java**, version 8 or later. GitHub's machines for Ubuntu had it so far, which I did not check for 26.04. The owner's PC and each session need it too.
- **`deny.toml`:** the addresses at GitHub of our Ruffle, `flash-lso`, `h263-rs` and `regras3` under `allow-git`, and an exception for `simple_asn1` (ISC). I ran `cargo deny` over the experiment with our `deny.toml`, and these came up, too: seven crates of Ruffle need `publish = false`, as they name others by path only. And `chrono` counts as unmaintained since RUSTSEC-2026-0543, which has to be allowed with its reason until Ruffle leaves it. With these changes `cargo deny` is content.
- Time, see below. The cache of CI keeps it for the next run.

**Compiled classes in place of Java.** Ruffle compiles its own ActionScript to three files, which are 0.6 MB together. Our copy of Ruffle could have them in it, and then nobody needs Java. But each update of Ruffle and each patch that changes an `.as` file must make them anew, and nobody sees in a diff whether they fit their source. **I would not do it at first.** If Java is a burden on the owner's PC, CI of that repository could make them and check that they are the same. The same holds for the ActionScript of ours that goes into each movie (`scaleform.gfx`): it is compiled by the same compiler and would be a few kilobytes.

**How much longer a build takes.** On this machine with 4 cores, from nothing in release: 1 minute for `f4-render`, `f4-oracle` and what they need, and 1 minute 54 seconds more for Ruffle with its renderer. In debug, with dependencies optimized, all of it with the tests takes 4 minutes 17 seconds. CI builds three times (clippy, debug and release), so that I expect 5 to 6 minutes more without its cache, and next to nothing with it. After a change of our own code, Ruffle is not built again.

**Crates.** 153 more for Linux and 159 for Windows, of which 134 and 135 are in what ships. The others only build it.

**Native code.** No crate that is new compiles or links C or C++. I searched the sources of all of them for C, assembler and finished libraries, and for `links`, `cc`, `cmake`, `bindgen` and `pkg-config`:

| Crate | What it is |
|---|---|
| `khronos-egl` | New. Bindings for EGL, which it loads while the program runs if it is there. It comes from the default features of `wgpu` (OpenGL), which Ruffle turns on and we do not need. **It goes away** if our copy takes `wgpu` with our features |
| `wayland-sys` | We have it already, through `winit` |

**How `f4-ui` talks to it.** `f4-ui` keeps its traits `Movie`, `Stage` and `Calls` and knows nothing of Ruffle. A new crate has them for it. I would call it `f4-flash`, above `f4-ui` and beside `f4-render`, and `f4` puts it together with the rest.

- **The view of a movie is a thin thing around Ruffle's `UpdateContext`**, and not around `Player`. The reason is `Calls::call`: the game gets the movie in the middle of a call from it. At that time `Player` is in use, and asking it again would wait forever. `Player` only opens the context (`mutate_with_update_context`), and a call from the movie has one already (`ExternalInterfaceProvider::call_method`).
- **Objects** are entries of Ruffle's `dynamic_root`, in a table by number. `Object` of `f4-ui` has such a number and counts who has it. What nobody has any more is taken out at each `advance`.
- **Functions of the game** (`create_function`) are functions of Ruffle with the name within them. In the experiment, ActionScript does this.
- **Nothing is asked through ActionScript any more.** `Questions.as` was the quick way for a test. What stays is `scaleform.gfx`.
- **Threads:** a player stays on its thread. Each menu has one player, and all are on one thread. A frame of the HUD takes Ruffle 0.4 milliseconds without drawing, and 0.6 at most in 99 of 100. The game's player takes 0.14 and 0.2. Drawing needs the device, which threads can share.
- **Fonts** are read once from the movies in `FontConfig.txt` and given to each player. In the experiment each menu reads them anew, which is a part of the 80 to 110 milliseconds that it takes to open one. The game's player takes 6 to 23.

## Proof

29 tests in `experiments/ruffle/tests/players` need the game's files, 6 of them the mods, and one a driver for Vulkan. 11 more need nothing. New in this session:

| Test | What is the same |
|---|---|
| `its_menus_do_the_same_with_and_without_the_script_extender` | The three menus of FallUI: tree, calls, files and errors, when they open and after clicks, keys and actions |
| `its_layouts_look_the_same` | The tree with each of the five layouts |
| `the_game_can_fill_its_hud`, `it_passes_messages_on_to_hud_framework` | The HUD with things in it, and a message through HUDFramework |
| `scripts_can_do_what_flash_does_not_allow`, `colors_come_back_as_a_script_has_set_them`, `functions_cannot_call_themselves_without_end`, `the_clock_goes_on_in_both` | Rules of Scaleform one by one. What the game's player gives is written in the test too |
| `text_fields_are_laid_out_as_in_scaleform`, `room_between_letters_is_in_whole_pixels` | 252 fields with 20 numbers each, and 18 widths |
| `the_focus_moves_to_the_same_button` | 399 questions about the next button |
| `texts_of_the_hud_are_drawn_where_the_game_has_them` | See "Pictures" |

`mods_in_the_hud_do_the_same` has a movie of ours in place of Immersive HUD, and a class that differs from its symbol in a capital.

**Planted errors, in Ruffle.** Each patch was taken away alone:

| Without | Tests that fail |
|---|---|
| `01-classes` | The four of FallUI and two of `trials.rs` |
| `02-recursion` | The program ends with a stack that overflows |
| `03-stack-heights` | The four of FallUI |
| `04-missing-members` | The four of FallUI, `scripts_can_do_what_flash_does_not_allow`, and the one for 46 menus |
| `05-colors` | The four of FallUI, and the one for colors |
| `06-patterns` | The four of FallUI, and `scripts_can_do_what_flash_does_not_allow` |
| `07-goto` | Two of FallUI |
| `08-text-fields` | More than 14, among them all conversations |
| `09-capitals` | `mods_in_the_hud_do_the_same`, and the one for HUDFramework in FallUI |

`10-wgpu` has Ruffle's own tests and the pictures before and after.

**Planted errors, in the experiment.** 11, and all were found: rows of the key Tab, how much has to lie straight ahead, things that are too thin, a focus that finds nothing, a picture of nothing, a layout that is not chosen, no script extender, paths that are wrong, no HUDFramework, settings of text fields that are lost, and a clock that stands. For two of them the tests had to be extended first: no two buttons stood in one row, and nothing looked at `Date`.

**The game's player needed two more things**, which `both.rs` puts into its table of imports: the time of day and the time zone, for `Date`. Without them it stops.

**Run:** `cargo fmt --check` and clippy with `-D warnings` for the experiment; the 29 tests and the 11 small ones in debug (33 seconds, eight at once) and release (28 seconds, four at once); `movies_do_the_same` over all 349 movies; Ruffle's own 4,909 tests, without our changes and with them, and with them for both `wgpu`; `cargo deny`; `get-ruffle.sh` into a clean copy, which gives the same source that was tested; `cargo fmt --all --check`, `xtask tidy` and `xtask ledger` for the workspace, of which nothing was changed, so that its own tests were left to CI. Profiles: exe, base, dlc.

**Checked against the skill rust-port:** `test-`, `unsafe-`, `num-`, `err-`, `api-`, `name-`, `doc-`, `lint-`, `proj-` and `anti-`. Repaired: an `unsafe` block that held more than it had to, a comment that did not fit its number, a pair of values that hid which is which, and a test whose failure ended the whole program without a word. Left aside, as in session 1: `err-custom-type` and `err-no-unwrap-prod`, as the experiment is only for tests; `api-avoid-statics` for the clock, as the game's functions for it have no arguments; `test-integration-dir`, as tests in `f4-oracle` would bring Ruffle into every build; `unsafe-miri-ci`, as Miri cannot run the game; and the rule that only `f4-oracle` has `unsafe`, as that crate was not mine to change. The patches follow Ruffle's style and not ours.

## Not tested

- Pictures beside those of the real game. 3D, as it is not drawn.
- FallUI with the other mods of its maker, with sorters of items, or with MCM itself.
- The option of FallUI that counts grenades, and its search in the workshop, beyond that they are the same when somebody clicks there.
- Ruffle's renderer on a graphics card, on Windows, or while ours draws.
- Conversations with workshop, terminal, barter and crafting: `f4-oracle` has no scripts for them yet.

## Decisions

- **Ruffle's changes follow Scaleform also where it is only more lenient than Flash.** Mods are made with what the game lets through, and FallUI needs most of the patches above.
- **The limit for functions within each other is that of Scaleform, 128**, and not that of Flash, which goes by memory. Functions of the player itself do not count, as making an error takes some of them.
- **Patches by topic and not one patch**, so that each can go when Ruffle does the same.
- **The view of a movie is around `UpdateContext`**, see above. This should be settled before anybody begins M8.2.

## For other files

- HANDOFF.md, sections 4 and 9, and M8.1: done after two sessions. Ruffle runs the menus and draws them with our `wgpu`.
- DECISIONS.md: "After the second session (`notes/1-ruffle-2.md`): a mod that replaces whole menus works, and pictures look right. We use Ruffle's renderer on our `wgpu` and not one of our own. Ruffle becomes a repository of its own with our commits, which the owner has to make."
- DECISIONS.md, "crates with native code": none is new, if OpenGL is turned off in Ruffle's `wgpu`.
- PROGRESS.md, "The player for menus": finished as an experiment.
- CHANGES.md: no rows, as nothing is ported. No `mark` commands.
- `f4-oracle`: `_ftime64` and `GetTimeZoneInformation` should be among its imports, and a clock that tests can move. Its file opener should understand `..`. The game's player stops when it closes a movie in which a key has moved the focus. All of this is worked around in `both.rs`.

## What M8.2 has to do

**First, alone, and small:**

1. **The crate** (`flash-crate`). Needs the owner: a repository for Ruffle with our commits. Then `f4-flash` with the dependency, `deny.toml`, Java in CI, and a movie that opens and runs a frame. Everything after this can run side by side, as each slice has files of its own.

**Then, side by side:**

| Slice | What | Done when |
|---|---|---|
| 2. `flash-movie` | `Movie`, `Stage` and `Calls` of `f4-ui` around `UpdateContext`: values, objects by number, functions, input | The tests of `2-ui-objects` in `f4-oracle`, which ask only for the traits, pass with it. So do the conversations of this experiment |
| 3. `flash-files` | Files from archives and loose ones, pictures that the game gives (`img://`), the fonts of `FontConfig.txt` read once, translations | The same files are asked for as in the game, in all 46 menus. A second menu opens in less than 20 milliseconds |
| 4. `flash-draw` | A texture for each menu on our device, drawn into the frame, with the color of the HUD and the screen of the Pip-Boy | Pictures, which the owner looks at. The shaders against the game's |
| 5. `flash-3d` | `rotationX` and the like in Ruffle: numbers that turn things, and a renderer that draws them | The places of corners as in the game's player. "3D-Demo" of FallUI. **Can wait:** only this layout needs it |
| 6. `flash-scripts` | In `f4-oracle`: conversations with workshop, terminal, barter and crafting, which find more differences | Both players do the same. This one needs only the experiment, and can begin today |
| 7. `flash-sound` | Sounds that movies play, through `f4-audio` | The same sounds are asked for |

Slice 2 and M8.3 meet at the traits only, so that M8.3 can go on at the same time with the player of the tests.
