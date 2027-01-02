# 2-menu-character: the chart of perks, S.P.E.C.I.A.L. and the menu for looks (U25)

Slice 25 of `2-map-interface.md`, on top of `2-train14`. No new package from outside. **`f4-ui` depends on `f4-formats` now**, for the file with the regions of faces, which is JSON.

## Wrong in a shared type

**`Movie::set_member` cannot reach the game.** In LooksMenu's movie, `menuMode`, `characterPresetCount` and others are not plain members but functions, which call the game at once: `SetSculptMode`, `SetFeatureMode`, `SetBumpersRepeat`, `SetHairHighlight`, `GetLastCharacterPreset`. `invoke` takes `game: &mut dyn Calls`, and `set_member` does not, so these calls get lost in the real player. Until that is changed, keys do not repeat while a region is changed, hair does not shine, and the movie begins with no number for the finished people. The test has a wrapper, `Talkative` in `stage.rs`, that answers the two questions from what it was told before, and hands over the other calls right after the member was set.

**`links::act` offers held keys to movies**, and the original's `IMenu` only what goes down or up. So that the movie does not hear them, this menu gets them by `looks::Host::take_held`.

Both are in files of others and were left as they are.

## What is there

| Module of `f4_ui::menus` | What it does |
|---|---|
| `level_up` | `LevelUpMenu`: fills the chart with what a perk needs, says what each rank does, takes ranks, zooms and moves by stick, wheel and keys, loads the four pictures, and saves afterwards |
| `level_up::invitation` | `Invitation`: when the chart can open, and with which music. `is_prompted`: when the player is asked to open it |
| `special` | `SpecialMenu`: name, points, sounds of attributes, and the questions. The book uses the Pip-Boy's page, which `2-pipboy-person` has |
| `looks` | `LooksMenu`: what the movie calls, what the cursor is on, undo, and what each frame does |
| `looks::choices` | `Choices`: what there is to choose from for a race, a sex and a `Mode`: finished people, hair, beards, eyes, colors, regions of the face with their changes, tints and details |
| `looks::editor` | `Editor`: a person's `Looks`, each thing that can change in them, and a list of `Redraw` that says what has to be made anew |
| `looks::undo`, `looks::waiting` | How the person was, and what has to wait while a head is made |
| `looks::axes`, `looks::regions` | The two files of a race for this menu: which axis of the movie is which of the face, and what belongs to a region |
| `looks::lists` | The lists and regions as the movie wants them |
| `looks::gaze`, `looks::body` | The point that the person looks at, the way of the camera around the body, and the triangle for thin, muscular and large |
| `looks::input`, `looks::repeat` | Mouse, wheel, sticks, and keys that count again |

Everything that changes goes out as a `Change` of the menu, one after the other. The brief also names a mixture of two parents. The game's menu has none: no function that the movie calls is for it, and no text in the executable. The two people at the beginning are a couple, of whom the player becomes one.

## What others have to give

| What | Who |
|---|---|
| `level_up::Host::chart`, `describe`, `perk_points`, `level` | `f4_gameplay::progress::PerkChart` and `progress` know all of it but the texts. `Choice` says for each rank whether one may take it, and the description says what is missing |
| `level_up::Change::Take` | `progress`. Nobody checks anything there, as the movie has done so |
| When to save | `Change::Save`. After the Pip-Boy, the save comes when the Pip-Boy closes |
| `special::Host`, and `Change::ShowKeyboard` | Names and attributes: whoever has the player. The keyboard of the system ends with `special::keyboard_closed` |
| `looks::Opening`, with an `Editor` for each person | Whoever has the forms: `Source` says what `Choices` needs. `read_regions` reads the regions, `Mapping::file` names the other file |
| `looks::Change::Show` | Gets the looks and a list of `Redraw`. `f4-scene` has heads, and its own `read_regions` for the bones, from the same file |
| `looks::Change::PickAt` and `Host::take_pick` | The renderer: what is under the cursor, and the shade of the picture with the regions of the face |
| `looks::Change::LookAt`, `Follow`, `MeetCamera`, `TurnCamera`, `Stand`, `Pose` | Behavior graphs and the camera |
| `looks::Change::Remark` and `Teach` | Scripts (`LooksMenuEvent`) and tutorials |
| `looks::opening` and `answered`, `special::reset_answered` | Whoever opens menus, and the message box |

The menu does not do these, and its host has to: how fast heads turn while it is open (`fLooksMenuLookAtHeadOnGain`), taking clothes off, the mirror's target, no motion blur, the textures of finished people, and how fast the cursor and the keys of a gamepad are. `Change::Finish` says what has to be put back.

Where the original asks whether a gamepad is connected, this asks whether the player uses one.

## Proof

`crates/f4-oracle/tests/menu_character/`, C1, profiles `exe`, `plugins`, `base` **and `meshes`**, as the files with regions are in `Fallout4 - Meshes.ba2`. 8 tests in 22 seconds in debug on several threads. The game's constructors open the game's movies in its Scaleform, beside ours in the same movies. Both get the same chances, also in `Math.random`.

| Test | What is equal |
|---|---|
| `looks::the_same_changes_give_the_same_face` | 24 times 90 steps with the owner's race of humans and the one of ghouls, in all four modes: after each step all looks of both people, the finished ones, answers, and what is wanted of the game. After every sixth, the regions and everything in the movie. At the end, who the player is and who looks like whom. All 39 functions are called |
| `level_up::both_menus_show_and_sell_the_same_perks` | 24 times 60 steps with made-up players: points, what is taken, sounds, messages, what is saved, and everything in the movie |
| `special::both_menus_lead_to_the_same_player` | 30 times 50 steps: name, attributes, questions, and everything in the movie. All four questions are asked, and somebody gets through |
| `invitation::the_chart_opens_at_the_same_times` | 224 situations: both functions |
| `level_up::the_pictures_have_the_names_of_the_game` | Names and files of the pictures, from the game's own code |
| `…_is_the_same_kind_of_menu` | What the three menus do to others, and where they are |

The steps for looks also have what random calls rarely reach: several changes while a head is made, with a point to go back to between them; a change of each kind that is taken back; two keys at once; and the camera and the build of the body.

Other beginnings were tried as well: 1,350 before the steps had all of that, which found errors that are repaired, and 570 with the steps as they are now, which found none.

**Where the game is not itself:** the player, perks, what is done to 3D, sounds, messages, the camera, the picture with the regions and the clock are replaced, with the same answers for both. Names come from a table, as the plugins only have numbers. In looks, `ChangeSex`, the textures of finished people, and the functions that build lists for textures are replaced, too.

**44 errors were planted**, one at a time, in all parts. In the first run, the tests against the game missed 15 of 42, and 8 of these were missed by the unit tests of `f4-ui`, too. The steps and data that were missing are there now, and each of them is found. One is found by a unit test alone: that keys do nothing while the player writes the name. The movie only begins that by a real click on the text.

## What was not tested

- How it looks: nothing is drawn.
- That `Change::Finish` changes collision filters (`0x140b43be0`): this was only read.
- The real player of movies (`f4_ui::movie`'s own): the test uses the game's Scaleform for both.
- Who implements the three `Host`s.
- `0x140b41440` (`LooksMenu::AddControl`): nobody calls it, and the row stays `todo`, as it is one of those that were picked for a brief of their own.

## Decisions

- **Looks are plain data**, `f4_forms::person::Looks`, changed at once. What has to be drawn anew is a list, in place of flags that a task of another thread reads.
- **What can be chosen is found once**, when the menu opens. The original looks at conditions then, too.
- **Places that do not exist change nothing.** The original reads what is behind the last one.
- **Kinds of parts of which a head has one** are written down in `looks::choices` a third time, as `f4-forms` and `f4-scene` keep their functions for it private. One of them should become public.
- **Undo keeps what it has in the original**, and not the whole person: otherwise a step back would also take back what another kind of work did.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Test |
|---|---|---|---|
| Choices that the sorted list does not have | Their order is that of a sort that mixes equal ones, so it changes with the number of choices | They stay in the order of the plugins | `looks::the_same_changes_give_the_same_face` only leaves out one color in five |
| A line of the file with axes that is too short | The axes that are missing are what was in the memory | They are as usual | `axes::tests::files_say_what_is_shown_the_other_way_round` |
| Colors, details and changes of a region that do not exist, asked for by the movie of a mod | Reads behind the list, and can crash | Nothing happens | `looks::tests` |
| An axis with a pair of changes that the region does not have | Crashes | Nothing happens | `looks::tests` |
| The hair shines while the player becomes the other one | It can go on with both people | The light goes along | - |
| The save after perks from the Pip-Boy | Is wanted when the menu is destroyed | When it closes | `level_up::both_menus_show_and_sell_the_same_perks` |

Found and not changed:

| What | Effect |
|---|---|
| A pair of changes that is moved twice before the face is shown | Only the second way is shown, until the head is made anew |
| Undo of tints | They can lose one percent of their strength, as it is turned into a number from 0 to 1 and back |
| Bumpers and triggers are still down for the menu after a region was changed | The next one only counts again after it went up |
| A detail that is tried out is known by its place alone | It counts in all groups at this place. The movie takes it off before it shows another group |
| `LevelUpMenu` does not know `ForceHide` | It only closes with `Hide` |
| `ChargenCharacterUpdateEvent` has listeners | Nothing ever sends it |

## Rules

Checked over the whole diff: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `coll`, `mem`, `closure`, `test`, `unsafe`, `lint`, `proj`, `anti`. Repaired:

- `num-cast-try-from`: a strength that an `i32` cannot hold became 255 percent, and is 0 in the game.
- A list of kinds that was written down twice in `looks`, two functions in the tests that were too long, and an `expect` of a lint that nothing set off.
- What `Change::Finish` has to do to collision filters was not said.

Left aside:

- `trait-default-methods`: the three `Host`s have no defaults, as an answer that somebody forgot would be shown to the player as true.
- `type-no-stringly`: `LooksMenu::call` and its helpers match the names of functions as texts. They are what movies call, also those of mods, and each is in one list.
- `own-borrow-over-clone`: a `Change::Show` has all looks of a person. It comes at most ten times a second, or each frame while a region is changed.

## Ledger

104 rows, all of slice 25: 74 `ported`, 21 `generated`, 7 `dropped`, 2 `merged`. None of the dropped ones is in the list of functions with a brief of their own.

The functions behind the menu, `BGSChargenUtils`, belong to slice 35 of `2-map-rest.md` and are not marked. The test for looks runs them, except for `ChangeSex` (`0x140cacb10`), the textures of finished people (`0x140cac810`, `0x140cac850`), lists for textures (`0x140cb0f60`), and the destructor (`0x140cab290`). Nothing is said here about `0x140cac870`, `0x140cb0f30` and `0x140cb1910`, which have to be read with the slice:

```
looks=f4_ui::menus::looks
test=crates/f4-oracle/tests/menu_character/looks.rs::the_same_changes_give_the_same_face
cargo xtask mark ported "$looks::choices::Choices::new $test" 0x140caaf70 0x140cab620 0x140cb1bb0 0x140cb1d90 0x140cb1ff0 0x140cb2280 0x140cb23d0
cargo xtask mark ported "$looks::editor::Editor::copy $test" 0x140cacd40
cargo xtask mark ported "$looks::host::Change::Finish $test" 0x140cacdb0 0x140cacdd0
cargo xtask mark ported "$looks::editor::Editor::set_weight $test" 0x140cace40 0x140cace60
cargo xtask mark ported "$looks::body::chosen_weights $test" 0x140cacea0
cargo xtask mark ported "$looks::body::point_of $test" 0x140cad1b0
cargo xtask mark ported "$looks::body::posture $test" 0x140cad300
cargo xtask mark ported "$looks::editor::Editor::hair_color $test" 0x140cad4e0
cargo xtask mark ported "$looks::editor::Editor::set_hair_color $test" 0x140cad540
cargo xtask mark ported "$looks::editor::Editor::part $test" 0x140cad760
cargo xtask mark ported "$looks::editor::Editor::set_part $test" 0x140cad7d0
cargo xtask mark ported "$looks::choices::Choices::region_of_part $test" 0x140cad8d0 0x140cad910
cargo xtask mark ported "$looks::axes::Mapping::remark $test" 0x140cad9a0
cargo xtask mark ported "$looks::axes::Mapping::region_of_shade $test" 0x140cada30
cargo xtask mark ported "$looks::editor::Editor::regions $test" 0x140cadd20 0x140cadd70 0x140caddd0
cargo xtask mark ported "$looks::editor::Editor::region $test" 0x140cade10
cargo xtask mark ported "$looks::editor::Editor::set_region $test" 0x140cae010
cargo xtask mark ported "$looks::editor::Editor::axes $test" 0x140cae210 0x140cae410
cargo xtask mark ported "$looks::editor::Editor::slider_amount $test" 0x140cae550
cargo xtask mark ported "$looks::editor::Editor::set_slider $test" 0x140cae6b0
cargo xtask mark ported "$looks::editor::Editor::shape_names $test" 0x140caea60 0x140caeb10
cargo xtask mark ported "$looks::editor::Editor::chosen_shape $test" 0x140caebe0
cargo xtask mark ported "$looks::editor::Editor::choose_shape $test" 0x140caed00
cargo xtask mark ported "$looks::editor::Editor::shapes_for_movie $test" 0x140caf1d0
cargo xtask mark ported "$looks::choices::Choices::shapes_of $test" 0x140caf370
cargo xtask mark ported "$looks::editor::Editor::skin_names $test" 0x140caf880 0x140caf8a0
cargo xtask mark ported "$looks::editor::Editor::skin $test" 0x140caf8d0
cargo xtask mark ported "$looks::editor::Editor::set_skin $test" 0x140caf980
cargo xtask mark ported "$looks::editor::Editor::names $test" 0x140cafbc0 0x140cafbf0 0x140cafc20
cargo xtask mark ported "$looks::choices::Choices::face_part_of $test" 0x140cafca0
cargo xtask mark ported "$looks::editor::Editor::face_part_strength $test" 0x140cafd70
cargo xtask mark ported "$looks::editor::Editor::set_face_part $test" 0x140cafe10
cargo xtask mark ported "$looks::editor::Editor::chosen_face_part $test" 0x140caff40
cargo xtask mark ported "$looks::editor::Editor::count $test" 0x140cb0060 0x140cb00a0
cargo xtask mark ported "$looks::editor::Editor::group_name $test" 0x140cb0070
cargo xtask mark ported "$looks::editor::Editor::names $test" 0x140cb0490
cargo xtask mark ported "$looks::editor::Editor::detail_strength $test" 0x140cb00d0
cargo xtask mark ported "$looks::editor::Editor::set_detail $test" 0x140cb0210
cargo xtask mark ported "$looks::editor::Editor::detail_colors $test" 0x140cb0440
cargo xtask mark ported "$looks::editor::Editor::detail_color $test" 0x140cb04e0
cargo xtask mark ported "$looks::editor::Editor::set_detail_color $test" 0x140cb0640
cargo xtask mark ported "$looks::editor::Editor::clear_details $test" 0x140cb07a0
cargo xtask mark ported "$looks::editor::Editor::end_trial $test" 0x140cb08b0
cargo xtask mark ported "$looks::editor::Editor::has_details $test" 0x140cb0980
cargo xtask mark ported "$looks::editor::Editor::take_redraws $test" 0x140cb0ac0
cargo xtask mark ported "$looks::editor::Editor::remember $test" 0x140cb0e80 0x140cb0ef0 0x140cb11a0
cargo xtask mark ported "$looks::editor::Editor::go_back $test" 0x140cb0ea0 0x140cb0f10 0x140cb1420
```

## Slices that should follow

1. `game` for `Movie::set_member`, with the two other things at the top of this note.
2. The three `Host`s in the engine, with `Opening` for a new game, a barber and a surgeon.
3. `BGSChargenUtils`, slice 35 of `2-map-rest.md`: what is left of it is `ChangeSex`, the textures of finished people, and the rows above.
