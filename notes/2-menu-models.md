# 2-menu-models: things that menus show as models (U26)

Slice 26 of `2-map-interface.md`. No new package. The branch began at `claude/2-train14`.

## What is there

| Module | What it does |
|---|---|
| `f4_ui::models::stage` | `Stage`: a model in front of the picture with the image of a menu on it, and a thing beside it: its camera, lights, effect, background and depth. `Stages`: all of them, in the order in which they are drawn. This is the original's `Interface3D::Renderer` as plain data |
| `models::view` | `View`: the camera, the point behind a pixel, and the pixel of a point |
| `models::usual` | The stages of the game's own menus: HUD, flat glass, scope, the room behind menus, containers and trade, workbenches, Pip-Boy, terminal, lock, book, and what one can build. Also the lights of items and of the loading screen, and where items are |
| `models::showcase` | `Showcase`: the thing that the player turns, moves and brings nearer, which models it needs, and when they go. This is `Inventory3DManager` |
| `models::lock` | Where the lock and the pick are |
| `f4_scene::menus` | `exhibit`: which mesh stands for a form, with its changed materials and how its form wants to be shown. `extent`: how large it is. `scabbard`: what is taken off. `lights`: lights for the renderer |
| `f4_render::thing_pass` | `ThingPass` draws a thing into an image of its own, which is clear around it, and lets it shine |

`f4-ui` knows neither `f4-scene` nor `f4-render`. Who has all three joins them, as `tests/menu_models/pictures.rs` does in about 20 lines (`lamps` and `Picture::of`).

**In one frame**, for each of `Stages::drawn(false)`, then `drawn(true)` after edges were made smooth:

1. If `shows_thing` and there is a model: draw it with `ThingPass` at `Showcase::transform`, lit by `thing_lights`, and with a glow for `Effect::Chosen`, `Whole` and `WholeStill`.
2. Draw the menus over it.
3. Lay the image over the picture, on the `screen` of the `front`. `f4_render::menus::MenuPass` of `2-flash-draw` has the glass and the monitor for that.

**In a menu**: `Showcase::ask` says whether a model has to be loaded. `show` takes it once it is there, and gives back one that can go. Seven stay. `close` gives back the rest.

**People in menus**: the original has no scene of its own for them. Making a face, the barber and the surgeon look at the player in the world, with the camera of the game. So there is nothing for them here.

## What others have to give

| What | Who |
|---|---|
| Drawing the stages in the frame, as above | `crates/f4`, once `2-flash-draw` is in main |
| `Stage::is_on` of the HUD and the flat glass | On exactly while a menu with this `Surface` has something to draw (`FlatScreenModel::ProcessEvent`) |
| Parts of weapons and armor | Meshes that hang on connection points of others. Nobody has ported that. Until then a weapon with parts is shown without them, and some have nothing else |
| The part that shines | `Showcase::choose_part` has its number. `ThingPass` can let all of a thing shine, or nothing, until parts exist |
| Turning the lock | Its mesh has the animation `Rotate`, and `LockSettings::phase` says how far it is |
| Where a book is | `BookMenu` moves it from the world to the camera (slice 23) |
| What turns while the game loads | Which one it is, how it is turned and how near it can come are `LoadingMenu`'s (slice 7). Its lights and its room are here |
| The HUD and the Pip-Boy in power armor, which hang on the cockpit | `PowerArmorGeometry` (slice 27) |

`model` and `Found` in `f4_scene::model` are `pub(crate)` now, so that menus find models as the world does.

## Proof

`crates/f4-oracle/tests/menu_models/`, 24 tests in 12 seconds in debug on 8 threads, profiles `exe`, `plugins`, `base` and `meshes`. C1 unless it says something else.

| Tests | What is equal |
|---|---|
| `stages` (11) | The game sets up each stage with its own functions. Name, depth, flags, effect, background, size, opacity, brightness, files, triangles, lights and cameras are the same numbers as ours, also with made-up settings. Points behind pixels, the order of stages, where cones are aimed |
| `showcase` (4) | The game's own manager and ours get the same things, and then the same random moves of mouse, stick and wheel. Place, turn and size are equal after each step. Every `TRNS` of the owner is shown once |
| `meshes` (2) | The sphere around the owner's meshes as the game measures it, at random places, and weapons without their sheath |
| `choice` (2) | Which file the game asks for, for the owner's records, and what stands for magic and books |
| `lock` (1) | Places of lock and pick for random angles |
| `pictures` (4) | D: drawn with `llvmpipe`. What is covered is where the corners of the mesh are, glass is clear, the glow is green, and the light comes from the lamps |

`F4_ALL_ITEMS=1` takes all things in place of a sample. `F4_PICTURES=<folder>` writes the pictures. I have looked at one of each kind: an item in a container with and without its glow, armor, a box and a bottle at a workbench, the lock, a note, and a workbench as on the loading screen and as in the workshop menu. None is in the repository.

**No half with a movie.** The brief proposes the real movie in Scaleform. Nothing in this slice talks with a movie: the menus do, and they have their own slices.

**Where the game is not itself:** loading a file gives an empty node or a mesh that the test has read, and the player is not in a world.

**What reading alone had wrong**, and the tests corrected: containers let all of a thing shine, and do not look like the Pip-Boy; the sun of the workshop goes the other way; the thing in the middle forgets the side that its form names; the sensitivity of the mouse counts, but not that up and down can be turned around.

**32 errors were planted**, one at a time. 27 were found at once. Five were missed: glowing screens that count for the size, a skeleton that is not at the root, lamps without shine, glows from the wrong image, and another place for the Pip-Boy's screen in power armor. The first four have tests now that find them. The last one is still missed: see below.

## What was not tested

- The place of the Pip-Boy's screen in power armor, (-0.5, 325, -37). `PowerArmorGeometry::InitModels` sets it, which was read and not run.
- The numbers of the stages `scope` and `terminal` were read and not compared.
- The brightness of pictures was not compared with the game, as nobody has pictures of it here. The renderer's own tests compare its shaders. The last step turns light into colors with a power of 1/2.2.
- A thing with a chosen part, as parts do not exist yet.
- `Effect::GlassOverThing`, which no menu of the game sets.
- That a book multiplies its text with the paper. `BookMenu` asks for it (`eMenuBlend`), and `ImageSize::Paper` marks that stage.

## Decisions

- **The stage is data.** Who draws needs no callback, and tests compare numbers.
- **No transition.** `fInventory3DTransitionTime` moves a thing from a place to the same place in the original, so nothing is seen of it.
- **No light schemes.** `UI3DSceneManager` has lists of lights for menus that stay empty, and nothing draws its nodes. Two of its functions are in the list of what is to be looked at again, and stay open.
- **Kept as they are**: a thing turns at most 0.08 radians at a time, also when it takes over the turn of another one; the edges for moving look only at the middle of a thing; a weapon loses the palette color of its model; all three lights of the loading screen have the radius of the first.
- **Models go by age.** The original counts seven too, but removes them in an order that depends on its array.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A thing in a menu whose mesh has no triangles | Turns around the camera | Turns around itself | Nobody, as one sees nothing | `things_move_as_in_the_game` in `crates/f4-oracle/tests/menu_models/showcase.rs` |
| A thing whose mesh is turned in its file, if its form does not say how it is shown | Is beside the middle, as its middle is looked up before it is turned back | Is in the middle | Things of mods without a `TRNS` | `things_move_as_in_the_game` in `crates/f4-oracle/tests/menu_models/showcase.rs` |
| A thing that takes over the turn of one that is neither in the middle nor has a `TRNS` | Compares with an older thing | Compares with that one | Menus of mods | `things_move_as_in_the_game` in `crates/f4-oracle/tests/menu_models/showcase.rs` |

## Rows

166 are closed. These stay `todo`:

| Rows | Why |
|---|---|
| `RenderPrepassesAndMenus` 0x140ae8110, `RenderMain` 0x140ae8780, `DrawPostFX` 0x140ae8c10, drawing the front 0x140aea750, `SetViewport` 0x140ae6c80, `TransferCachedShaderFXQuadsForRenderer` 0x140ae7120 | The frame of the program has to join what is there, with `2-flash-draw` |
| `ProcessEvent` of both glasses 0x140a01f30 and 0x140a03020 | The same: whether something is on the glass |
| 0x140ae5f70, a shape that goes beyond the picture's safe area | The same. Containers and workbenches name one |
| `Offscreen_QPipboyEffectControl` 0x140ae6a40 | The flicker of the Pip-Boy, `PipboyManager` |
| 0x1409e5be0, what hangs in the room behind menus | Slice 7, which has the thing that turns |
| 0x14128ef00 and 0x14128fc50, models of parts | Connection points |
| `SetVatsEffectCamera` 0x1412b7170, `AttachLightsToNode` 0x1412b7610 | The owner's list of what is to be looked at again has them. Nothing calls them |

`GetHasOffscreen3D` 0x140ae5e20 is on that list too, and is `Stages::show_something`.

## Slices that should follow

1. **Parts of weapons, armor and robots**: connection points (`BSConnectPoint`), for menus and for the world. Most weapons need it.
2. **Stages in the frame**: join `Stages`, `ThingPass` and `MenuPass` in `crates/f4`.

## The `mark` commands

They have run. Each line is `status`, tab, path and proof, tab, addresses, for `cargo xtask mark -`.

```text
ported	f4_ui::models::usual::backdrop crates/f4-oracle/tests/menu_models/stages.rs::the_room_behind_menus_is_the_same	0x1409e5950 0x1409e5c90
ported	f4_ui::models::usual::menus crates/f4-oracle/tests/menu_models/stages.rs::glasses_are_set_up_the_same	0x140a01d00 0x140a01fb0
ported	f4_ui::models::usual::hud crates/f4-oracle/tests/menu_models/stages.rs::glasses_are_set_up_the_same	0x140a02df0 0x140a030a0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::the_room_behind_menus_is_the_same	0x1409e5b20 0x1409e5ba0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::stages_are_drawn_in_the_same_order	0x140ae5bc0 0x140ae5c10
ported	f4_ui::models::stage::Stages::set crates/f4-oracle/tests/menu_models/stages.rs::stages_are_drawn_in_the_same_order	0x140ae59b0 0x140ae8b60 0x140aeab40
ported	f4_ui::models::stage::Stages::remove crates/f4-oracle/tests/menu_models/stages.rs::stages_are_drawn_in_the_same_order	0x140ae5ad0
ported	f4_ui::models::stage::Stages::get crates/f4-oracle/tests/menu_models/stages.rs::stages_are_drawn_in_the_same_order	0x140ae5ca0
ported	f4_ui::models::stage::Stages crates/f4-ui/src/models/stage.rs::stages_are_drawn_from_the_back_to_the_front	0x140ae5bb0
ported	f4_ui::models::stage::Stages::drawn crates/f4-ui/src/models/stage.rs::stages_are_drawn_from_the_back_to_the_front	0x140ae7fb0 0x140ae6c60 0x140ae6c70
ported	f4_ui::models::stage::Stages::show_something crates/f4-oracle/tests/menu_models/stages.rs::stages_know_whether_they_show_something	0x140ae5e20
ported	f4_ui::models::stage::Stage::new crates/f4-oracle/tests/menu_models/stages.rs::cameras_see_the_same	0x140ae75a0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::the_room_behind_menus_is_the_same	0x140ae5eb0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::glasses_are_set_up_the_same	0x140ae5ec0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::the_pip_boy_is_set_up_the_same	0x140ae5f30
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/lock.rs::locks_and_picks_are_at_the_same_places	0x140ae5f80
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::the_room_behind_menus_is_the_same	0x140ae60d0
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/showcase.rs::things_have_the_same_lights	0x140ae6520
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::what_can_be_built_is_shown_the_same	0x140ae6670
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::glasses_are_set_up_the_same	0x140ae6350
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::glasses_are_set_up_the_same	0x140ae6420
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::containers_are_set_up_the_same	0x140ae63d0
ported	f4_ui::models::view::View::frustum crates/f4-oracle/tests/menu_models/stages.rs::cameras_see_the_same	0x140ae63e0 0x140ae6400 0x140ae9b20
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/stages.rs::benches_are_set_up_the_same	0x140ae6470
ported	f4_ui::models::stage::Stage crates/f4-oracle/tests/menu_models/showcase.rs::things_have_the_same_lights	0x140ae6480
ported	f4_ui::models::view::View::behind_pixel crates/f4-oracle/tests/menu_models/stages.rs::cameras_see_the_same	0x140ae6e60
ported	f4_ui::models::stage::Triangles::have crates/f4-ui/src/models/stage.rs::triangles_need_all_that_is_asked_for	0x140ae7310 0x140ae99b0
ported	f4_ui::models::stage::Light::cone crates/f4-oracle/tests/menu_models/stages.rs::cones_are_aimed_the_same	0x140ae9fb0
ported	f4_render::thing_pass::ThingPass::draw crates/f4-oracle/tests/menu_models/pictures.rs::items_are_drawn_where_they_are_shown	0x140ae9020 0x140ae97e0
ported	f4_ui::models::showcase::Showcase::new crates/f4-oracle/tests/menu_models/showcase.rs::every_form_is_shown_at_the_same_place	0x141289f80 0x14128a440
ported	f4_ui::models::showcase::Item crates/f4-oracle/tests/menu_models/showcase.rs::every_form_is_shown_at_the_same_place	0x141289c70 0x141289dc0
ported	f4_ui::models::showcase::Showcase::transform crates/f4-oracle/tests/menu_models/showcase.rs::every_form_is_shown_at_the_same_place	0x14128a520 0x141289e70 0x14128b480 0x14128b4f0 0x14128b5e0 0x1412952f0 0x1412953e0 0x141290610
ported	f4_ui::models::showcase::Showcase::close crates/f4-ui/src/models/showcase.rs::a_menu_waits_for_the_model_that_it_asked_for_last	0x14128a6a0
ported	f4_ui::models::showcase::Showcase::ask crates/f4-ui/src/models/showcase.rs::a_menu_waits_for_the_model_that_it_asked_for_last	0x14128a810 0x14128a920 0x14128c750
ported	f4_ui::models::showcase::Showcase::clear crates/f4-ui/src/models/showcase.rs::a_menu_waits_for_the_model_that_it_asked_for_last	0x14128af80 0x14128c6e0
ported	f4_ui::models::showcase::Showcase::shown crates/f4-ui/src/models/showcase.rs::a_menu_waits_for_the_model_that_it_asked_for_last	0x14128b450
ported	f4_ui::models::showcase::Showcase::show crates/f4-oracle/tests/menu_models/showcase.rs::every_form_is_shown_at_the_same_place	0x14128c8d0 0x14128cf00 0x14128d6b0 0x14128d950 0x141296290
ported	f4_ui::models::showcase::Showcase::pan crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128b2a0
ported	f4_ui::models::showcase::Showcase::zoom crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128b3d0
ported	f4_ui::models::showcase::Showcase::turn crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128bf60
ported	f4_ui::models::showcase::Showcase crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128b630
ported	f4_ui::models::showcase::Showcase crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128b660
ported	f4_ui::models::showcase::Showcase crates/f4-oracle/tests/menu_models/showcase.rs::every_form_is_shown_at_the_same_place	0x14128c410
ported	f4_ui::models::showcase::Showcase::reveal crates/f4-oracle/tests/menu_models/showcase.rs::what_somebody_hides_is_hidden	0x14128b670
ported	f4_ui::models::showcase::Showcase::hide crates/f4-oracle/tests/menu_models/showcase.rs::what_somebody_hides_is_hidden	0x14128b720
ported	f4_ui::models::showcase::Showcase::hide untested: the menu that stops the game hides each showcase by its own name	0x14128b7e0
ported	f4_ui::models::showcase::hand::Showcase::feel crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128b820 0x14128b830 0x14128b8b0 0x14128ba20 0x14128bb50
ported	f4_ui::models::showcase::hand::Showcase::listens_to crates/f4-ui/src/models/showcase.rs::a_gamepad_has_only_its_stick	0x14128b840
ported	f4_ui::models::showcase::Showcase::choose_part crates/f4-ui/src/models/showcase.rs::the_part_that_shines_belongs_to_one_thing	0x14128bc00
ported	f4_ui::models::showcase::Showcase::keep_place crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128be30
ported	f4_ui::models::showcase::Showcase::keep_turn crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x14128be80
ported	f4_ui::models::showcase::kept::Kept::arrive crates/f4-ui/src/models/showcase.rs::the_last_seven_models_stay	0x14128d350
ported	f4_ui::models::showcase::find crates/f4-oracle/tests/menu_models/showcase.rs::things_move_as_in_the_game	0x141290790 0x1412908f0 0x141290a50 0x141290bb0
ported	f4_scene::menus::looks::stand_in crates/f4-oracle/tests/menu_models/choice.rs::the_same_things_stand_for_others	0x14128c7d0
ported	f4_scene::menus::looks::exhibit crates/f4-oracle/tests/menu_models/choice.rs::the_same_meshes_are_loaded	0x14128db30
ported	f4_scene::menus::extent::extent crates/f4-oracle/tests/menu_models/meshes.rs::things_are_as_large	0x14128e9b0 0x14128ec60 0x14128f020 0x14128f200
ported	f4_ui::models::usual::loading_lights crates/f4-oracle/tests/menu_models/stages.rs::the_room_behind_menus_is_the_same	0x141298030
ported	f4_ui::models::usual::lock crates/f4-oracle/tests/menu_models/lock.rs::locks_and_picks_are_at_the_same_places	0x14129ccc0
ported	f4_ui::models::lock::LockSettings::pick crates/f4-oracle/tests/menu_models/lock.rs::locks_and_picks_are_at_the_same_places	0x14129e490
ported	f4_ui::models::lock::LockSettings::phase crates/f4-ui/src/models/lock.rs::the_pick_stays_in_the_hole_of_the_lock	0x14129ea50
generated		0x1409e5a10 0x1409e5b00 0x140a01e60 0x140a02f50 0x140ae7b70 0x14128a280 0x141289d20 0x14128e120 0x140aea570 0x140aeb090 0x140aeb380 0x140aeb440 0x140aeb4f0 0x141290e10 0x141291210 0x1412915a0 0x141291b30 0x141292470 0x141293140 0x1412931d0 0x141293590 0x141293850 0x1412938f0 0x141293e60 0x1412947a0 0x141294ab0 0x141294b80 0x141294ee0 0x141294f90 0x141294fb0 0x141294ff0 0x141295130 0x141295170 0x141295250 0x1412957a0 0x140aec560
dropped	sets up or frees a list that Rust owns	0x140ae57c0 0x140ae5890 0x140ae6290 0x140ae6960 0x140ae64f0 0x140ae9e10 0x140ae7d20
dropped	asks the loader of the original for files ahead; whoever loads a model here reads the materials that it names	0x14128e190 0x14128e4d0 0x14128e7d0
dropped	a picture for developers of the original	0x140ae6b50 0x140ae6b70 0x140ae6d60 0x140ae7560 0x140ae7570 0x140ae7580 0x140ae7590
dropped	numbers a target of the original renderer; images have owners here	0x140ae9d00 0x140aec4b0
dropped	its result is thrown away: the model is placed again when it is there	0x14128d460
dropped	light schemes of an older renderer: their list stays empty, and nothing draws what hangs on them, as a book has a stage of its own	0x1412b5fd0 0x1412b6090 0x1412b6330 0x1412b6710 0x1412b67e0 0x1412b6870 0x1412b6940 0x1412b6e90 0x1412b7400 0x1412b7560 0x1412b76a0
```
