# 2-pipboy-map: the maps of the Pip-Boy (U6d)

Slice 21 of `2-map-interface.md`. **`f4-scene` now names `wgpu` in its `Cargo.toml` and in `Cargo.lock`**, which HANDOFF names and `f4-render` uses already. No other package.

## What is there

| Module | What it does |
|---|---|
| `f4_ui::pipboy::map::source` | `MapSource` fills `Group::Map` of the tree with both maps: places, doors, the targets of quests, the player, their marker and power armor, corners and names |
| `f4_ui::pipboy::map::page` | `MapPage` hands that to the movie, with the supply lines, and does what the movie asks for |
| `f4_ui::pipboy::map::way` | What a marker stands at if its goal is behind doors |
| `f4_ui::pipboy::map::place` | Where something is on a map, and where the map shows the player |
| `f4_ui::pipboy::map::doors` | The doors of the local map, and where they lead to |
| `f4_ui::pipboy::map::travel` | `obstacle`: why one cannot travel. `survival_allows`: where one can in survival mode |
| `f4_scene::local_map` | `Camera`, `Darkness` over what the player has not seen, and which squares and which parts of a cell are drawn |
| `f4_scene::local_map::picture` | `PicturePass` makes the picture, and `is_on_map` leaves things out |

## What the local map is

It looks like a drawing because it is none of the colors of the world. What was read in the machine code:

1. The camera looks down without perspective. The geometry pass draws land and what does not move as always, into two of its images: the colors and **where surfaces face**.
2. The image with the colors is then emptied, and only used for how dark it is.
3. The shader `ISLocalMap` (group 96 of the package) computes the picture from the second image: a gray that says how much a surface faces to the right and up, and light lines where that changes. How solid a pixel is depends on how bright it is, how much the player has seen there, and how near it is to the edge.

So water, colors and light have no effect on the map. The game draws water for it, into the image that is emptied then.

To draw one: `Camera::new` when the menu opens, `GeometryPass::draw` with `Camera::view` and what `squares`, `parts_of_cell` and `is_on_map` name, then `PicturePass::draw` with the second image of `Targets` and a `Darkness` for each cell that is loaded. The game does it once for each opening, `uiLocalMapRenderDelay` frames later. The movie zooms and moves the finished picture.

## What others have to give

All three traits are for whoever has the whole game. Each function says what it wants.

| Trait | For |
|---|---|
| `map::Guide` | `Known` (records, references, locations, what was seen), the player, **`changes`: what happened since the last frame**, markers of the world, contents of cells, objectives with their ways, ways through doors, actor values and keywords of workbenches, the corners of the local map |
| `travel::Traveler` | What keeps the player from traveling: fights, crimes, wounds, load, scripts, mounts, survival mode |
| `page::Mapmaker` | To say why one cannot travel, to put and take away the player's marker, to have both pictures ready, and the time of a frame |

- **`way_out`, `way_between` and the ways of `Goal`** come from `Pathing::BuildLowPath` and its relatives, which nobody has made yet.
- **The movie is told at once that its pictures are there** (`onMapTexturesLoaded`), when it registers its map. In the game that comes some frames later, as they are loaded by then. `menu::Part` has no function for each frame. `Mapmaker::prepare_pictures` therefore promises that the movie finds both, of which the local one may be empty at first.
- **Secret things**: a material can say that the local map must not show it yet (`HIDE_SECRET`). The game then draws only its depth, which makes a black spot. `GeometryPass` cannot do that from outside. None of the 6,616 materials in `Fallout4 - Materials.ba2` does it. Those of the DLCs were not there.

## Proof

`crates/f4-oracle/tests/pipboy_map/`, C1, profiles `exe` and `plugins`, and `Fallout4 - Shaders.ba2` of `base` for the picture. 10 tests. `F4_MAP_ROUNDS` sets how long the two large ones run.

| Test | What is equal |
|---|---|
| `the_same_things_are_on_the_map` | The game's own `PipboyMapData` in its own manager and ours, over 60 series of 40 events: all 800,000 values, numbers and marks. The worlds are the owner's, with their parents, scales and places on other maps; what is in them is made up. Half of the series have other settings |
| `the_movie_shows_and_does_the_same` | The game's own `PipboyMapMenu` and ours, 150 series of 25 steps, each in front of a movie that only keeps what it gets: markers, lines, corners, names. Then four random functions of the movie with what comes of them, both sticks, and which picture of the world is opened |
| `the_player_is_at_the_same_place` | 4,000 times where the player is on the map: outside, in rooms, at doors, with a free camera, in worlds without a map |
| `the_camera_sees_the_same` | 3,000 maps that the game makes from its settings and a player, each moved and zoomed five times: place, axes, what the camera sees, corners |
| `the_same_squares_are_on_the_map`, `the_same_parts_of_cells_are_drawn`, `the_same_things_are_left_out` | What is drawn, in its order |
| `the_same_places_are_dark` | The darkness over 300 cells: corners, triangles, and how dark each is |
| `pictures_look_as_computed` | Not the game, but arithmetic: six pictures with the game's own shaders on `llvmpipe`. Roof and ground are where `Camera::corners` says, and each pixel is what the formula gives for its neighbors |

Bit for bit, but for turned maps: the game has a shorter way to sine and cosine, so these may differ by a tenth of a unit.

PLANTED

**Where the game is not itself in these tests:** finding ways, texts of quests, locations of cells, Scaleform and the questions of `Traveler` are stand-ins with the same answers for both sides.

## What was not tested

- **`LocalMapRenderer::Render` itself did not run.** Its steps were read, and the picture is compared with the formula of its shader. Nobody has compared it with a picture of the game: that needs the game on a screen.
- No real movie, and no cells of the owner in a picture, as the meshes were not there.
- The height in the middle of a map without the player (`highest_at`, which `worlds.rs` compares). The movie does not show it.
- Supply lines while a marker at the end is hidden, as the original is wrong there (below). That is so in about a fifth of the steps.
- `Event::Entered`, which tells the player at their first look why they cannot travel: read, not run. What it tells is compared.

## Decisions

- **`f4-ui` does not know `f4-gameplay`.** What only that knows comes through the traits.
- **What the phone app alone reads is left out**: its own camera, its picture, the order of its cells.
- **The player's place is no reference.** The original puts an invisible marker where the map shows the player, so that goals can point to it. `Stand::Player` says the same.
- **Changes come as a list**, where the original listens to eight kinds of events.
- **`ScreenPass` of `f4-render` is private**, so `picture` has a small pass of its own. If `f4-render` opens it, a third of `picture` can go.
- **`MapPage` keeps which quest or settlement to show in the middle**, and quests come first, as in the original.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Test |
|---|---|---|---|
| A supply line to a settlement behind a door whose marker is hidden | Leads to the next marker that is shown | There is no line | `has_hidden_doors` in `stage.rs` leaves it out |
| A door that leads to a random place and has no name of its own | Crashes when the local map opens | Has no name | `tree.rs` leaves it out |
| Worlds that are parents of each other | The game hangs | The search ends | none: no plugin has them |
| A goal in a room that nothing else leads to, in the first frame after loading | The marker is missing for one frame | It is there | `tree.rs` makes the original's stand-in first |

Found and not fixed:

| What | Effect |
|---|---|
| A marker that the player puts on the local map of a world that is moved on the map | It is not where they pointed, as only the map of the world takes the move back |
| How many people a settlement has is their number without changes at first, and with changes after the next event | The number can jump |
| `fMapLocalHeight` does not change how far the camera sees, which is fixed before settings are read | None that one sees |
| The camera of the local map can be moved and zoomed, but nothing does it | `Camera::change` has it, for a better map |

## Ledger

LEDGER

Left open, as they are not of the maps: four small functions of `MapMarkerData` that change or compare a marker (`0x1400de950`, `0x1400de990`, `0x1400de9f0`, `0x1400deab0`), two of `TESCameraState` (`0x1401e06c0`, `0x1401e06f0`), and four of the renderer that the linker put into the same file (`0x1401e09a0`, `0x1401e0c80`, `0x1401e0f60`, `0x1401e0f80`). `BSLightingShaderProperty::GetRenderPasses_LocalMap` (`0x1427cf290`) has the name, but the map does not come through it. `GetFormStringOrDefault` (`0x14008b8c0`), which reads the own name of a door, is a stand-in here.

## Slices that should follow

- Ways through doors: `BuildLowPath`, for `Guide` and for companions.
- `Guide`, `Traveler` and `Mapmaker` for the engine, with the picture as `LocalMap` for the movie.
- The Pip-Boy with its real movie, once scripts run there.
