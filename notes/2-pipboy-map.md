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

`crates/f4-oracle/tests/pipboy_map/`, C1, profiles `exe` and `plugins`, and `Fallout4 - Shaders.ba2` of `base` for the picture. 9 tests in 12 seconds in debug. `F4_MAP_ROUNDS` sets how long the two large ones run.

| Test | What is equal |
|---|---|
| `the_same_things_are_on_the_map` | The game's own `PipboyMapData` in its own manager and ours, over 60 series of 40 events: all 750,000 values, numbers and marks. The worlds are the owner's, with their parents, scales and places on other maps; what is in them is made up. Half of the series have other settings |
| `the_movie_shows_and_does_the_same` | The game's own `PipboyMapMenu` and ours, 150 series of 25 steps, each in front of a movie that only keeps what it gets: markers, lines, corners, names. Then four random functions of the movie with what comes of them, both sticks, which picture of the world is opened, and what the player is told at their first look |
| `the_player_is_at_the_same_place` | 4,000 times where the player is on the map: outside, in rooms, at doors, with a free camera, in worlds without a map |
| `the_camera_sees_the_same` | 3,000 maps that the game makes from its settings and a player, each moved and zoomed five times: place, axes, what the camera sees, corners |
| `the_same_squares_are_on_the_map`, `the_same_parts_of_cells_are_drawn`, `the_same_things_are_left_out` | What is drawn, in its order |
| `the_same_places_are_dark` | The darkness over 300 cells: corners, triangles, and how dark each is |
| `pictures_look_as_computed` | Not the game, but arithmetic: six pictures with the game's own shaders on `llvmpipe`. Roof and ground are where `Camera::corners` says, and each pixel is what the formula gives for its neighbors |

Bit for bit, but for turned maps: the game has a shorter way to sine and cosine, so these may differ by a tenth of a unit.

**46 errors were planted**, each alone. 36 were found at once. Of the ten that were missed:

- Six are found now, as the tests are stricter: a heading of exactly a whole circle, which of several doors a supply line leads to, from which end its way is looked up, survival mode and a map without places at the first look, and cells that scripts close for travel. Lines to settlements behind doors had come up ten times in the whole test, and now do often.
- Two showed that a question was asked twice: whether a marker threatens itself, and whether the world of the player lets them travel, which their cell asks too. Both are gone.
- Two change nothing that one sees: whether the image with the darkness counts as sRGB, and which of several markers of one location gets a line. The game chooses that by a hash.

**Where the game is not itself in these tests:** finding ways, texts of quests, locations of cells, Scaleform and the questions of `Traveler` are stand-ins with the same answers for both sides.

## What was not tested

- **`LocalMapRenderer::Render` itself did not run.** Its steps were read, and the picture is compared with the formula of its shader. Nobody has compared it with a picture of the game: that needs the game on a screen.
- No real movie, and no cells of the owner in a picture, as the meshes were not there.
- The height in the middle of a map without the player (`highest_at`, which `worlds.rs` compares). The movie does not show it.
- Supply lines while a marker at the end is hidden, as the original is wrong there (below). That is so in an eighth of the steps.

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

172 rows, given to `mark -` as one list, which is at the end: 118 `ported`, 9 `generated` and 45 `dropped`.

Left open, as they are not of the maps: four small functions of `MapMarkerData` that change or compare a marker (`0x1400de950`, `0x1400de990`, `0x1400de9f0`, `0x1400deab0`), two of `TESCameraState` (`0x1401e06c0`, `0x1401e06f0`), and four of the renderer that the linker put into the same file (`0x1401e09a0`, `0x1401e0c80`, `0x1401e0f60`, `0x1401e0f80`). `BSLightingShaderProperty::GetRenderPasses_LocalMap` (`0x1427cf290`) has the name, but the map does not come through it. `GetFormStringOrDefault` (`0x14008b8c0`), which reads the own name of a door, is a stand-in here.

## Slices that should follow

- Ways through doors: `BuildLowPath`, for `Guide` and for companions.
- `Guide`, `Traveler` and `Mapmaker` for the engine, with the picture as `LocalMap` for the movie.
- The Pip-Boy with its real movie, once scripts run there.

## The list for `cargo xtask mark -`

```
ported	f4_ui::pipboy::map::source::MapSource::fill crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c23490 0x140c239f0 0x140c25560 0x140c26c40 0x140c27150 0x140c279a0
ported	f4_ui::pipboy::map::source::MapSource::clear untested: it puts back a new source	0x140c23ff0 0x140c24200
ported	f4_ui::pipboy::map::source::MapSource::update crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c24730
ported	f4_ui::pipboy::map::source::MapSource::take crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c247a0 0x140c24820 0x140c24840 0x140c24870 0x140c24930 0x140c24a60
ported	f4_ui::pipboy::map::source::MapSource::take untested: the owner of the quests tells it as Change::Quests, like the other event of quests	0x140c247f0
ported	f4_ui::pipboy::map::source::MapSource::update_place crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c24390
ported	f4_ui::pipboy::map::source::MapSource::show_cleared crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c24950 0x140c28430
ported	f4_ui::pipboy::map::source::MapSource::add_place crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c24cf0 0x1400de9e0 0x1400dead0
ported	f4_ui::pipboy::map::source::is_visible crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x1400deaa0
ported	f4_ui::pipboy::map::source::settlement crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c28250 0x140c28560 0x140c2a250 0x140c2a430
ported	f4_ui::pipboy::map::source::MapSource::fill_places crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c25bb0
ported	f4_ui::pipboy::map::source::MapSource::fill_doors crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c25cf0 0x140c25e90
ported	f4_ui::pipboy::map::source::MapSource::show_doors crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c26200
ported	f4_ui::pipboy::map::source::MapSource::show_quests crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c25300 0x140c26440 0x140c26830 0x140c287e0 0x140c2b2a0 0x140c2d0e0
ported	f4_ui::pipboy::map::source::MapSource::show_quests_and_doors crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c269c0
ported	f4_ui::pipboy::map::source::MapSource::show_goals crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c26e70 0x140c27380
ported	f4_ui::pipboy::map::source::MapSource::move_player crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c257e0
ported	f4_ui::pipboy::map::source::MapSource::turn_player crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c25940
ported	f4_ui::pipboy::map::source::MapSource::show_names crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c25a50
ported	f4_ui::pipboy::map::source::show_at crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c27660
ported	f4_ui::pipboy::map::source::move_to crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c27740
ported	f4_ui::pipboy::map::source::MapSource::show_world_corners crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c27c90
ported	f4_ui::pipboy::map::source::MapSource::show_local_corners crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c27d40
ported	f4_ui::pipboy::map::source::Side::show_corners crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140c27de0
ported	f4_ui::pipboy::map::doors::around crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x1403badd0 0x14033ef30
ported	f4_ui::pipboy::map::doors::Known::place_name crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x1403f6b80 0x1400e0020
ported	f4_ui::pipboy::map::way::Goal::stand crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140af8790
ported	f4_ui::pipboy::map::way::shares_map crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x140af9300
ported	f4_ui::pipboy::map::way::Known::location_marker crates/f4-oracle/tests/pipboy_map/tree.rs::the_same_things_are_on_the_map	0x1403f7410
ported	f4_ui::pipboy::map::place::of_player crates/f4-oracle/tests/pipboy_map/place.rs::the_player_is_at_the_same_place	0x140af8bb0
dropped	Stand::Player says that a marker is where the player is, so nothing has to stand there	0x140af9200 0x140af92d0 0x142a82780
dropped	only the app on a phone, which is left out, gets this	0x140c2f790 0x140c2f820 0x140c2f8a0 0x140c2f910 0x140c30960 0x140c30970 0x140c30990 0x140c309b0 0x140c309d0
dropped	the enum Value says itself what it is	0x140c2e800 0x140c2e810 0x140c2e820
generated		0x140c299f0 0x140c29e60 0x140c2ae20 0x140c2af90 0x140c2c2e0 0x140c2e650
ported	f4_ui::pipboy::map::page::MapPage::new crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b85c30
ported	f4_ui::pipboy::map::page::MapPage::call crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b85d60 0x140b85e00 0x140b85f30 0x140b88100 0x140b94e10 0x140b97090
ported	f4_ui::pipboy::map::page::MapPage::call untested: tells the movie at once, as prepare_pictures promises that it finds both pictures	0x140b87b20
ported	f4_ui::pipboy::map::page::MapPage::travel crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b85e40
ported	f4_ui::pipboy::map::page::MapPage::show crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b86000
ported	f4_ui::pipboy::map::page::MapPage::show_markers crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b86620 0x140b87140 0x140b872d0 0x140b87410
ported	f4_ui::pipboy::map::page::show_places crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b86720
ported	f4_ui::pipboy::map::page::shown_place crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b89530
ported	f4_ui::pipboy::map::page::supply_lines crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b89950
ported	f4_ui::pipboy::map::page::show_doors crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b86ee0 0x140b89b70
ported	f4_ui::pipboy::map::page::show_quests crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b86fa0 0x140b89cd0
ported	f4_ui::pipboy::map::page::Shown::new crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b87550
ported	f4_ui::pipboy::map::page::MapPage::hear crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b878f0 0x140b88260 0x140b883b0
ported	f4_ui::pipboy::map::page::MapPage::center crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b87be0
ported	f4_ui::pipboy::map::page::MapPage::put_marker crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b88120
ported	f4_ui::pipboy::map::page::key_of crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140c236d0
ported	f4_ui::pipboy::map::page::member crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140c23640 0x140c23670 0x140c236a0
ported	f4_ui::pipboy::map::page::movie_value crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140c23780 0x140c23850 0x140c23920
ported	f4_ui::pipboy::map::page::number crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b8acf0
ported	f4_ui::pipboy::map::travel::survival_allows crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140b969b0
ported	f4_ui::pipboy::map::travel::obstacle crates/f4-oracle/tests/pipboy_map/page.rs::the_movie_shows_and_does_the_same	0x140e9c730
generated		0x140b85c80 0x140b8aa40 0x140b88eb0
dropped	nobody has to listen: Guide::changes has what happened	0x140b85a30 0x140b85a60 0x140b85ac0 0x140b85af0 0x140b88540 0x140b885e0
dropped	only the app on a phone, which is left out	0x140b85b50 0x140b85b80 0x140b88680 0x140b88dc0 0x140b89070 0x1401ddeb0 0x1401ded50 0x1401def90 0x1427f2f10
ported	f4_scene::local_map::Camera::new crates/f4-oracle/tests/pipboy_map/local_map.rs::the_camera_sees_the_same	0x1401dc830 0x1401dcb30 0x1401dcba0 0x1401dcd60 0x1401dcda0 0x140b88aa0 0x140b88c00 0x1429b2c50
ported	f4_scene::local_map::Camera::new untested: a new camera begins with the same zoom, and the map is made once for each opening	0x1401dcb10 0x1401de6c0 0x140b88bf0 0x140b88e30
ported	f4_scene::local_map::Camera::change crates/f4-oracle/tests/pipboy_map/local_map.rs::the_camera_sees_the_same	0x1401ddf10
ported	f4_scene::local_map::Camera::corners crates/f4-oracle/tests/pipboy_map/local_map.rs::the_camera_sees_the_same	0x140b88720
ported	f4_scene::local_map::Camera::squares crates/f4-oracle/tests/pipboy_map/local_map.rs::the_same_squares_are_on_the_map	0x1403afb80
ported	f4_scene::local_map::Camera::squares untested: goes through what is loaded of them, which the caller does	0x1401df1e0
ported	f4_scene::local_map::parts_of_cell crates/f4-oracle/tests/pipboy_map/local_map.rs::the_same_parts_of_cells_are_drawn	0x1401df940
ported	f4_scene::local_map::picture::is_on_map crates/f4-oracle/tests/pipboy_map/local_map.rs::the_same_things_are_left_out	0x14282d770
ported	f4_scene::local_map::Darkness::over crates/f4-oracle/tests/pipboy_map/local_map.rs::the_same_places_are_dark	0x1401dfa20
ported	f4_scene::local_map::picture::PicturePass::new crates/f4-oracle/tests/pipboy_map/picture.rs::pictures_look_as_computed	0x1401dcde0 0x1427f2d20
ported	f4_scene::local_map::picture::PicturePass::draw crates/f4-oracle/tests/pipboy_map/picture.rs::pictures_look_as_computed	0x1401dd040 0x1401ddc10 0x1401de700
ported	f4_scene::local_map::picture::PicturePass::draw untested: gives the picture to the movie, which the owner of both does	0x140b88f50
dropped	a pipeline of wgpu has these states itself	0x1401e0320 0x1401e05d0
dropped	returns at once, and does nothing	0x1401e0630 0x1401e0720 0x1401e0730 0x1401e0740 0x1401e0750 0x1401e0760 0x1401e0770 0x1401e0780 0x1401e0840 0x1401e0e00 0x1401e0e10 0x1401e1030
dropped	no picture has this color: both images are cleared with another one before	0x1429b2b40
```
