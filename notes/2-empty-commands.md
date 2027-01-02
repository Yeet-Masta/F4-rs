# 2-empty-commands: commands of the console that are empty in the released game (T2)

No new dependency. Begun at `claude/2-train11`.

**Taken from `2-dev-tools`, which was not finished:** `crates/f4-core/src/debug.rs`, `crates/f4-physics/src/debug.rs` and `debug/messages.rs`, with their lines in `lib.rs` and `corners_of_triangles` in `hull.rs`, so that there is no second list of lines and triangles. They are the same files, but for one `..` in `of_ground`, as the ground has materials by now. Whoever joins both keeps that `..`. The whole branch could not be merged, as it conflicts with this train in the script machine.

## What is there now

The table of the executable has 203 such commands at 202 addresses. **55 do something, 79 wait for a part of the game and say for which, and 69 have no meaning here and say why.** The table at the end has each of them.

| File in `crates/f4-gameplay/src/commands/` | What is in it |
|---|---|
| `anew.rs` | Who does what, switches for pictures, and what prints something at once |
| `anew/fate.rs` | Those that wait, and those without a meaning, with the reason |
| `anew/tools.rs` | What is switched on, in `Engine::tools`. It is not in saves |
| `anew/pictures.rs` | `picture(&engine, &sights)`: lines and triangles in the world, and lines on the screen |
| `anew/panels.rs`, `anew/overlays.rs` | `panels(&engine, &sights)`: text, and the commands for it |
| `anew/places.rs` | Mines, projectiles, locations and ways |
| `anew/sights.rs` | The trait `Sights`: what pictures need that `Engine` does not have |

**To take over a command that waits:** take its name out of `waits_for` in `fate.rs`, and add a line with it to `tell`, or to the file that it fits.

## What others have to do, so that one sees it in the game

**Nothing draws the pictures and panels yet.** Until then, the commands that switch them only say `On` and `Off`. What prints or changes the world works at once in `Game::type_line`.

| What | Who |
|---|---|
| Call `picture` and `panels` in each frame, and draw what they give | `f4_game` and the renderer |
| `Sights`: `solid` (shape, materials and place of a body), `nodes` (of a model), `navigation_mesh`, `ways` (that people follow), `way` (from one thing to another) | `f4_game::solids`, the scene, `f4_navigation::PathBuilder`, `2-path-follow`. Without them there are boxes in place of shapes, straight red lines in place of ways, and no nodes, paths or navigation meshes |
| Call `Engine::tools.watch(frame, player)` in each frame | `f4_game`. Without it, `Timing` and `CheckPlayerDoors` have nothing to say |
| `Files::add_to_file` | `f4_game::typing`, once it is decided where such files go. Until then the three commands that write print their lines, and fail |
| Empty the movie of the console if `Tools::wants_empty_console`, and take that back | `console-menu` |

## Changes in files of others

Silent commands never reached the game, so these were needed:

- `f4_script::console::World` has `carry_out_empty`, which does nothing unless somebody writes it. So the comparison with the original's console still holds.
- `console/run.rs` reads the arguments of silent commands up to the first that is wrong. The line goes on, as in the original.
- `commands/running.rs`: `carry_out_empty`, `Files::add_to_file` (gives `false` unless somebody writes it), and two things open to the module above. `engine.rs`: the field `tools`. `commands.rs`: the line of the module.

## Decisions

- **The help is the specification.** Where there is none, the name is. What both leave open is decided here, and the table says how. Nobody knows what the number behind `TestPath` was for; it is taken and not used.
- **What waits fails, and what has no meaning does not.** The first is as `2-commands` has it. For the second, the lines behind it run as in the original.
- **Two words for one thing:** `TGO` and `TDT` both show or hide all panels, as debug text and overlays are the same here. `ShowScenegraph` is two commands with one name, and both open the same panel.
- **The 69 are `ported`**, as `Fate::of` took over and answers. None is `generated` or `crate`. The kinds of reasons: Bethesda.net (16), memory of the original (15), consoles of Microsoft and Sony (11), programs that only the studio had (7), joined weapon meshes (5), menus that are gone (4), things of older games (4), the editor (3), Steam (2), and how plugins are read (2).
- **Collision is shown within 4,096 units of the player**, in the colors that the plugins give layers and materials.
- **`KillAllProjectiles` and `DisableAllMines`** find what is a reference. What flies is nowhere in `Engine` yet.

## Proof

The original does nothing, so there is nothing to compare with.

| Test | What it checks |
|---|---|
| `every_empty_command_has_an_answer` | All 203 from the table of the executable, with what they need and with all that they take, made by the kinds in that table |
| `arguments_arrive`, `wrong_arguments_are_named` | Texts, whole and other numbers, variables and forms; what is wrong is said |
| `switches_go_on_and_off`, `things_are_marked_one_by_one`, `doors_and_times_are_noted_while_somebody_wants_it` | What is switched on, and what is drawn then |
| `comments_go_into_files_if_there_is_a_folder`, `mines_and_projectiles_go_away`, `people_can_be_invulnerable`, `locations_are_told_and_changed`, `questions_of_conditions_are_listed` | What each does, with forms of `Fallout4.esm` |
| `a_room_shows_its_triggers_and_markers`, `the_layer_of_stairs_is_31` | Pictures of Vault 111, counted by its records; a number that the code has is that of the plugin |
| 13 tests in `anew/tests.rs` | Pictures and panels of made-up worlds, without the game |


### Planted errors

29, one at a time, in `run.rs` and all files of `anew` but `sights.rs`, which has no code. 22 were found at once. Seven were missed: which flag makes somebody invulnerable, the slowest frame, how many doors are listed, the colors of triangles and of squares of the ground, the rough shape of a mesh, and the direction of a way. Each has a test now, and all seven are found.

One number was not worked out here: that bit 31 of a person's flags stands for invulnerable. The people of `Fallout4.esm` who have it fit: Liberty Prime, holograms, and everybody in the memories of Kellogg.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| 55 commands of the console that say nothing | Do nothing | Do what their help says, as the table in this note has it | Whoever types them, or has them in a batch file | `crates/f4-oracle/tests/empty_commands.rs` |
| 79 more | Do nothing, and the line goes on | Say what they wait for, and stop the line | The same | `every_empty_command_has_an_answer` |
| 69 more | Do nothing | Say in a line why they do nothing | The same | The same |

## Not tested

- How any of this looks, as nothing draws it yet.
- `Sights` with real models, shapes, meshes and paths: its answers are made up in the tests.
- `picture` in a large place outside. It goes through all references and navigation meshes in each frame while something is on, and its speed was not measured.
- Changes by `SetPersistLocation` and `SetLocationRefType` are not noted for saves.
- Names that players see, such as that of a location: the tests load no texts.

## A test of others that fails now and then

`game::tests::the_ground_of_cells_carries_the_player_until_they_fly` in `f4-game`, in release, if the other tests run beside it: 7 times in 40 here, and 22 times in 120 on `claude/2-train11` without this task. Alone it passed 40 times in 40. `f4_game::solids` reads the ground in another thread, and the test gives it 60 frames, which are over too soon in release: 20 of 100 bodies are there. It should wait for the thread instead. Left as it is, as the file is not of this task.

## Slices that should follow

1. **`tools-draw`**: lines, triangles and panels over the picture, and the calls in the table above. It makes 33 of these commands visible. `2-dev-tools` needs the same for its pictures.
2. Each part that one of the 79 waits for takes its commands out of `fate.rs`. The largest groups are switches of the renderer (20), animations (6), the HUD and quests (4 each).

## All commands

What they take is from the table of the executable: `ref.` needs something selected, and what is in brackets can be left out. The help is in my words, and `-` stands for none.

### Useful now: 55

| Command | Takes | Help | Here |
|---|---|---|---|
| `GetIsClassDefault` | class | - | asks the condition with its number, which says that it does not know the class yet |
| `GetClassDefaultMatch` |  | - | the same, and that is always 0, as in the original |
| `ShowWarning` | text | - | prints the text with its numbers, and keeps it for the panel `warnings` |
| `GetPlayerName` |  | - | prints the name |
| `DisableAllMines` |  | - | disables all mines in the world |
| `ToggleSafeZone` (`TSZ`) |  | shows the part of the screen that televisions show | a frame around 85 % of the screen |
| `ToggleCollisionGeometry` (`TCG`) |  | shows what things collide with | edges of all shapes near the player in the colors of their layers; a box where the shape is not known |
| `ToggleMaterialGeometry` (`TMG`) |  | shows materials | filled triangles in the colors of their materials |
| `ToggleStairsGeometry` (`TSG`) |  | shows stairs | the same as `tcg`, only for the layer of ramps over stairs |
| `ToggleHiResHeightfieldGeometry` (`THRHG`) |  | shows the fine ground | the same, only for the ground outside |
| `ToggleDebugText` (`TDT`) |  | shows numbers on the screen | shows or hides all panels |
| `TogglePrimitives` (`TPR`) |  | - | the shapes of triggers, from the records, in their colors |
| `ShowScenegraph` (`SSG`) | [whole] | a window with the nodes of all, or of what is selected | the panel `tree`: the nodes of what is selected, or all that is near |
| `ShowScenegraph` (`SFSG`) |  | a window with the nodes of all, or of what is selected | the panel `tree`: the nodes of what is selected, or all that is near |
| `ToggleNavMesh` (`TNM`) | [whole] | navigation meshes, and what is blocked | edges of the meshes: blue inside, green to other meshes, red where they end; with 1 also the triangles at doors |
| `TogglePathLine` (`TPL`) | [text] | paths | the paths of all, or of whom one names |
| `CalcPathToPoint` (`P2P`) | ref.  | - | the way from what is selected to the player |
| `BetaComment` (`BC`) | text | writes a comment about what is selected into a file | adds it to `BetaComments.txt`, with name and place |
| `GameComment` (`GC`) | text | writes a comment about the game into a database | adds it to `GameComments.txt` |
| `PrintAiList` (`pai`) |  | the lists of the AI | lists everybody in the world, who is near first |
| `VisualRefPosition` (`VRP`) | ref.  | puts axes at a thing | three arrows: x red, y green, z blue |
| `ShowPivot` (`SP`) | ref.  | a yellow cross at the pivot of a thing, for a time | the yellow cross, until one types it again |
| `SetDebugText` (`sdt`) | [text], [whole] | chooses the text on the screen | opens a panel by its name, or closes it with 0 |
| `GetDebugText` (`gdt`) | [text], [whole] | says which one | says whether it is open, or which are |
| `TogglePathingInfoFunction` (`TPI`) |  | tells about paths | the panel `paths`: who walks, corners and length |
| `ResetPerformanceTimers` (`rpt`) |  | counts times anew | the times of frames begin anew |
| `ToggleBoundVisGeom` (`tbvg`) |  | shows the bounds of a thing | the box of its base around what is selected, or around everything near |
| `ExportPerfTrackingData` (`EPTD`) |  | writes times into a file | adds the times to `Times.txt` |
| `ToggleGUIOverlay` (`TGO`) |  | the text over the game | shows or hides all panels |
| `ModifyGUIOverlay` (`MGO`) | text, [text], [whole], [whole] | changes a part of it | `<panel> on`, `off`, or `move <x> <y>` |
| `AddCustomOverlay` (`ACO`) | text, [text] | adds one | a panel with a title, about a form |
| `SetCustomOverlayForm` (`SetCOF`) | whole, [text] | says what it is about | another form for it, or none |
| `CloseCustomOverlay` (`CloseCO`) | whole | closes it | closes it by its number |
| `ClearConsole` (`clear`) |  | empties the console | empties it: `Tools::wants_empty_console` |
| `ToggleMarkers` (`TMK`) |  | shows markers | a green star and an arrow at each marker of the editor |
| `KillAllProjectiles` (`kap`) |  | takes projectiles away | takes all projectiles out of the world, also mines |
| `CellInfo` |  | tells about the cell | the panel `cell`: where the player is, and how many things of each type are near |
| `Timing` (`FPS`) |  | tells about times | the panel `timing` |
| `Actors` (`Actors`) |  | tells about people | the panel `actors`: how many are near, far and disabled |
| `ShowNodes` | ref. [text], [number] | shows nodes: all or none | axes at each node and lines to its parent; a name shows only that one, and the number is how long the axes are |
| `ShowBones` | ref. [text], [number] | shows bones: all or none | the same for bones |
| `SetWarning` | text, [whole] | switches a warning; without a number off | shows or hides warnings about `cells`, `forms`, or those that were `typed` |
| `ToggleNavmeshInfo` (`tni`) |  | the same, with what is known of navigation meshes | box, rough shape and neighbors of each mesh, without the view from above |
| `IsInvulnerable` (`isinv`) | ref.  | whether somebody cannot be hurt | 1 for ghosts and for those whose base says so |
| `CollisionMesh` (`colmesh`) |  | tells about collision | the panel `collision`: bodies by how they move and by layer |
| `HavokWorldStep` (`hkstep`) |  | tells about the steps of physics | the panel `physics`: who moves, who rests, and what the last steps did |
| `StartTrackPlayerDoors` (`StartTPD`) |  | - | notes each place that the player comes to through a door |
| `StopTrackPlayerDoors` (`StopTPD`) |  | - | ends that |
| `CheckPlayerDoors` (`CheckPD`) | [whole] | - | lists them, or only the last ones |
| `DumpConditionFunctions` (`DCF`) |  | - | lists the questions of conditions with number and parameters |
| `Warnings` |  | shows warnings | the panel `warnings` |
| `TestPath` (`tp`) | [text], [whole] | - | the way from the player to what one names; without a name, no more |
| `SetPersistLocation` | ref. location | - | the location that it belongs to |
| `SetLocationRefType` | ref. location, type of reference | - | what it is for there |
| `ShowLocData` (`sld`) | [location] | - | what is known of a location: the one that is typed, of what is selected, or of the player |

### Later: 79

| Command | Takes | Help | Here |
|---|---|---|---|
| `SkipAnim` | ref.  | - | waits for the animations of people in the running game |
| `IgnoreCrime` | ref. whole | - | waits for crimes in the running game |
| `ShowViewerStrings` (`svs`) | ref.  | - | waits for the models of things, which the renderer has |
| `TriggerHUDShudder` (`hudsh`) | [number], [number], [number], [number] | shakes the HUD, so hard and so long | waits for the HUD in the running game |
| `ShowChargenMenu` (`scgm`) |  | - | waits for the menu in the running game |
| `ShowChargenMenuParams` (`scgmp`) | whole, whole, whole | - | waits for the menu in the running game |
| `GetBroadcastState` | ref.  | - | waits for radio stations in the running game |
| `PipBoyRadioOff` |  | - | waits for radio stations in the running game |
| `AutoDisplayObjectives` | whole | - | waits for quests in the running game |
| `ForceRadioStationUpdate` (`FRSU`) |  | - | waits for radio stations in the running game |
| `KillQuestUpdates` (`KQU`) |  | - | waits for quests in the running game |
| `ShowAnim` (`SA`) | ref.  | the state of somebody and their animation | waits for the animations of people in the running game |
| `SetLightingPasses` (`SLP`) | text | four parts of light, each on or off | waits for a switch or a number in the renderer |
| `ToggleHandsCulled` (`cullhnd`) |  | - | waits for a switch or a number in the renderer |
| `ToggleGrassUpdate` (`TGU`) |  | - | waits for a switch for grass |
| `SetImageSpaceGlow` (`SISG`) | whole, number, number, number | - | waits for a switch or a number in the renderer |
| `ToggleFullHelp` (`TFH`) |  | long or short help | waits for the command Help |
| `DumpSoundMap` (`DSM`) |  | writes the sounds into the log | waits for sounds that tell what they do |
| `CreateGrassAt` (`cga`) | number, number | - | waits for a switch for grass |
| `HairTint` | whole, whole, whole | red, green and blue for hair | waits for changes to faces in the running game |
| `TestAllCells` (`TAC`) | whole, [whole], [whole], [whole], [text] | goes through all cells, all rooms, or this world | waits for a journey through all cells |
| `TestSeenData` (`tsd`) |  | shows what was seen of the map | waits for the local map in the running game |
| `TestLocalMap` (`tlm`) | whole | shows the local map, with or without what was not seen | waits for the local map in the running game |
| `ShowRenderPasses` (`srp`) |  | the passes of the next frame | waits for a switch or a number in the renderer |
| `ToggleHDRDebug` (`THD`) |  | shows pictures with bright light | waits for a switch or a number in the renderer |
| `ShowWhoDetectsPlayer` (`SWDP`) |  | who notices the player | waits for who notices whom in the running game |
| `ModWaterShader` (`mws`) | text, [number] | a setting of water | waits for a switch or a number in the renderer |
| `WaterColor` (`mwc`) | whole, number, number, number | a color of water | waits for a switch or a number in the renderer |
| `OutputLocalMapPictures` (`OLMP`) |  | writes the local map into files | waits for the local map in the running game |
| `SetGamma` (`sg`) | number | how bright the picture is | waits for a switch or a number in the renderer |
| `ToggleCastShadows` (`tsh`) | whole | - | waits for a switch or a number in the renderer |
| `SetHudGlowConstants` (`shgc`) | [number], [number], [number], [number] | how the HUD glows | waits for the HUD in the running game |
| `SetTreeMipmapBias` (`stmb`) | [number], [number] | how sharp far trees are | waits for a switch or a number in the renderer |
| `ToggleFullScreenMotionBlur` (`tfsmb`) |  | blurs all of the picture when it moves | waits for a switch or a number in the renderer |
| `ToggleDebugDecal` (`TDD`) | whole | shows how decals are made, in one of four ways | waits for pictures of how marks are made |
| `ToggleMultiboundCheck` (`mbc`) |  | whether boxes hide what is in them | waits for a switch or a number in the renderer |
| `OutputTextureUseMap` (`OTUM`) | [text] | writes which textures are used | waits for a switch or a number in the renderer |
| `IgnoreRenderPass` (`irp`) | [whole], [whole] | leaves a pass out | waits for a switch or a number in the renderer |
| `ToggleActorMover` (`tam`) |  | whether paths move people | waits for people who follow paths in the running game |
| `EvalActorTextures` (`EAT`) |  | - | waits for changes to faces in the running game |
| `CreateSaveData` (`createsaves`) | whole, whole | makes saves | waits for saving from the console |
| `StartAIControlledRobotTest` (`SPTP`) | text, text, [text] | lets the player walk by themselves, to test memory | waits for people who follow paths in the running game |
| `ToggleEventLog` (`TEL`) |  | what happened to one thing | waits for a log of what happens to each thing |
| `SetActionComplete` (`SAC`) | ref.  | ends what somebody does in a scene | waits for scenes in the running game |
| `Textures` (`tx`) |  | tells about textures | waits for a switch or a number in the renderer |
| `Polygons` (`Polys`) |  | tells about meshes that are drawn | waits for a switch or a number in the renderer |
| `Quest` (`Quest`) |  | tells about events of quests | waits for quests in the running game |
| `Particles` (`Particles`) |  | tells about particles | waits for a switch or a number in the renderer |
| `Memory` |  | tells about memory | waits for the size of the program, which only the system knows |
| `SaveDebugTextPages` (`SaveDTP`) |  | keeps which text is shown, in an INI file | waits for a place for settings that the original does not have |
| `ToggleAudioOverlay` (`TAO`) | [text], [text], [text] | tells about sounds | waits for sounds that tell what they do |
| `TogglePapyrusLog` (`TPLog`) |  | shows the log of scripts | waits for the log of scripts in the running game |
| `ToggleContextOverlay` (`TCO`) |  | shows which keys count now | waits for the keys of the running game |
| `TestFadeNodes` (`TestFN`) |  | - | waits for models that fade with the distance |
| `SetSubgraphToDebug` (`sgd`) | whole | the number of a part of a behavior graph | waits for the animations of people in the running game |
| `HavokVDBCapture` (`vdbcapture`) | text, [whole] | records for Havok's own viewer | waits for files for Havok's own tools |
| `ToggleMapCam` (`tmc`) |  | a view as on the map | waits for a camera that commands can move |
| `ExportInventoryItemInfo` (`eiii`) | whole | - | waits for the things that people carry in the running game |
| `ToggleWaterCurrentGeometry` (`twcg`) | whole | - | waits for the shapes of currents in water |
| `ToggleHUDOverlay` (`tho`) |  | tells about the HUD | waits for the HUD in the running game |
| `SetHUDOverlayMode` (`shom`) | [whole] | what it tells: nothing, what one looks at, ammo, or all | waits for the HUD in the running game |
| `ToggleWeaponOverlay` (`two`) |  | tells about the weapon | waits for the things that people carry in the running game |
| `ToggleAnimationOverlay` (`tano`) |  | tells about animations | waits for the animations of people in the running game |
| `SpawnTemplatedObject` (`sto`) | object, [whole], [keyword], [keyword], [keyword] | puts something with a template there, for a level and keywords | waits for the command PlaceAtMe |
| `ToggleControlsOverlay` (`tcon`) |  | tells about the controls | waits for the keys of the running game |
| `Refresh` | ref.  | - | waits for the models of things, which the renderer has |
| `TestLoadingMenu` |  | - | waits for the menu in the running game |
| `RecalcInstanceData` (`rid`) |  | - | waits for the things that people carry in the running game |
| `ToggleReferencePose` (`trp`) |  | - | waits for the animations of people in the running game |
| `ReserveLoc` (`rsv`) | location, whole | - | waits for quests in the running game |
| `CombineLoadedObjects` (`clo`) | [text] | joins the meshes of all that is loaded | waits for a switch for joined meshes |
| `ShowCombinedObjects` (`sco`) | whole | shows or hides joined meshes | waits for a switch for joined meshes |
| `ShowMeshLOD` (`smlod`) |  | colors meshes by how fine they are | waits for models that fade with the distance |
| `AuditionSoundDescriptor` (`ASD`) | [text], [text], [text], [text] | commands to try sounds | waits for sounds that tell what they do |
| `CaptureNextFrameGPU` (`gpucap`) | [whole], [whole] | records the next frame for a tool | waits for a switch or a number in the renderer |
| `RunMaterialsAnalysis` (`rma`) | ref.  | compares the materials of a thing | waits for the models of things, which the renderer has |
| `RainOcclusion` (`ro`) |  | whether roofs keep rain away | waits for a switch or a number in the renderer |
| `ToggleRainSplash` (`trs`) |  | splashes of rain | waits for a switch or a number in the renderer |
| `ToggleLookAtDebug` (`tLAD`) |  | shows where people look | waits for the animations of people in the running game |

### Without a meaning here: 69

| Command | Takes | Help | Here |
|---|---|---|---|
| `ShowClassMenu` |  | - | the game has no such menu any more |
| `ShowNameMenu` |  | - | the game has no such menu any more |
| `ShowSpellMaking` |  | - | the game has no such menu any more |
| `TrapUpdate` |  | - | only older games had what it is about |
| `EnableLinkedPathPoints` | ref.  | - | only older games had what it is about |
| `DisableLinkedPathPoints` | ref.  | - | only older games had what it is about |
| `AddAchievement` | whole | - | achievements belong to Steam, which is left out |
| `StartMasterFileSeekData` |  | - | plugins are read as a whole, without looking around |
| `DumpMasterFileSeekData` |  | - | plugins are read as a whole, without looking around |
| `ShowRepairMenu` (`srm`) |  | - | the game has no such menu any more |
| `MatlockCapture` (`matlock`) |  | makes a tool for graphics record | it is for programs that only the studio had |
| `ToggleCombinedWeapon` (`cmb`) | [text] | its words only | weapons are drawn from their parts, which are never joined |
| `ToggleMeshCombinerGPU` (`tcm`) |  | its short name only | weapons are drawn from their parts, which are never joined |
| `ToggleWeaponCombination` (`twc`) |  | its short name only | weapons are drawn from their parts, which are never joined |
| `ToggleWeaponCombinationBounds` (`twb`) |  | its short name only | weapons are drawn from their parts, which are never joined |
| `CombineObject` (`cmbobj`) | [text] | its words only | weapons are drawn from their parts, which are never joined |
| `ToggleShadowVolumes` (`TSV`) |  | - | only older games had what it is about |
| `TestCode` | text | - | it is for programs that only the studio had |
| `SetMemCheckPoint` (`smcp`) | whole, [text] | begins to count memory under a number | it is about the memory of the original, and Rust looks after ours |
| `GetMemCheckPoint` (`gmcp`) | [text] | that number | it is about the memory of the original, and Rust looks after ours |
| `IncMemCheckPoint` (`imcp`) | [text] | the next number | it is about the memory of the original, and Rust looks after ours |
| `OutputAllocations` (`outalloc`) | text, [text], [whole], [whole] | writes what memory is used for | it is about the memory of the original, and Rust looks after ours |
| `AddWatchAddress` (`awa`) | text, whole | watches a part of memory | it is about the memory of the original, and Rust looks after ours |
| `RemoveWatchAddress` (`rwa`) | text | no longer does | it is about the memory of the original, and Rust looks after ours |
| `RunMemoryPass` (`rmp`) | whole | cleans memory up | it is about the memory of the original, and Rust looks after ours |
| `BeginTrace` (`bt`) |  | makes a file with times, only on the Xbox | it is for the consoles of Microsoft and Sony |
| `SendSherlockDebugText` (`ssdt`) | [text] | - | it is for programs that only the studio had |
| `ForceFileCache` (`ffc`) |  | goes through the samples and streams of Miles | it is for the consoles of Microsoft and Sony |
| `DumpNiUpdates` (`dnu`) |  | writes what the next frame moves, only on the Xbox | it is for the consoles of Microsoft and Sony |
| `TestDegrade` | whole | makes textures worse until so much memory is free, only on the Xbox | it is for the consoles of Microsoft and Sony |
| `ToggleSPURenderBatch` (`tSPURB`) |  | the processors of the PlayStation 3 | it is for the consoles of Microsoft and Sony |
| `ToggleSPUTransformUpdate` (`tSPUTU`) |  | the same | it is for the consoles of Microsoft and Sony |
| `ToggleSPUCulling` (`tSPUC`) |  | the same | it is for the consoles of Microsoft and Sony |
| `ForceRSXCrash` (`fRSX`) |  | crashes the graphics of the PlayStation 3 | it is for the consoles of Microsoft and Sony |
| `CreateGameData` | text, [whole] | makes game data, as the PlayStation 3 has it | it is for the consoles of Microsoft and Sony |
| `ToggleHeapTracking` (`THT`) |  | follows memory | it is about the memory of the original, and Rust looks after ours |
| `TogglePoolTracking` (`TPT`) |  | the same | it is about the memory of the original, and Rust looks after ours |
| `InstallMemoryTracker` (`IMT`) | text | the same | it is about the memory of the original, and Rust looks after ours |
| `UninstallMemoryTracker` (`UMT`) |  | ends it | it is about the memory of the original, and Rust looks after ours |
| `CheckMemory` (`chkmem`) |  | looks for errors in memory | it is about the memory of the original, and Rust looks after ours |
| `SetStackDepth` (`SSD`) | whole | how much of the stack it remembers | it is about the memory of the original, and Rust looks after ours |
| `TestHandleManagerWarnAndKillSDM` (`THMWAKS`) |  | lists what was not taken away, and takes it away | it is about the memory of the original, and Rust looks after ours |
| `OutputFixedStringTable` (`OFST`) |  | writes all shared texts into a file | it is about the memory of the original, and Rust looks after ours |
| `ClearAchievement` | whole | - | achievements belong to Steam, which is left out |
| `PushCamera` (`pushcam`) | [whole] | gives the camera to the editor | it needs an editor that is connected with the game |
| `MoveToEditorCamera` (`movetocam`) |  | goes to the camera of the editor | it needs an editor that is connected with the game |
| `MoveToEditorSelection` (`movetosel`) |  | goes to what is selected in the editor | it needs an editor that is connected with the game |
| `PyConsole` (`py`) |  | a console for Python | it is for programs that only the studio had |
| `LuaConsole` (`lua`) |  | a console for Lua | it is for programs that only the studio had |
| `CaptureMessages` | text | sends messages of the program to a script in Lua | it is for programs that only the studio had |
| `SetGpuMemoryPriority` | whole | - | it is for the consoles of Microsoft and Sony |
| `CaptureMessage` | text | switches the recording of messages | it is for programs that only the studio had |
| `BNetLogout` (`logout`) |  | logs out | Bethesda.net is left out |
| `BNetCreateAccount` (`createaccount`) | text, [text] | makes an account | Bethesda.net is left out |
| `BNetLinkAccount` (`link`) |  | joins an account with that of a shop | Bethesda.net is left out |
| `BNetUnlinkAccount` (`unlink`) | text | parts them | Bethesda.net is left out |
| `RequestOTP` (`requestcode`) |  | asks for a code by mail | Bethesda.net is left out |
| `VerifyOTP` (`verifycode`) | text | checks it | Bethesda.net is left out |
| `GetLegalDocs` (`getlegaldocs`) |  | lists legal texts | Bethesda.net is left out |
| `AcceptLegalDoc` (`acceptlegaldoc`) | whole | accepts one | Bethesda.net is left out |
| `SubscribeUGC` (`subscribe`) | text | subscribes to a mod | Bethesda.net is left out |
| `UnsubscribeUGC` (`unsubscribe`) | text | ends that | Bethesda.net is left out |
| `GetSubscribedList` (`getsubscribed`) |  | lists those | Bethesda.net is left out |
| `FollowUGC` (`follow`) | text | follows a mod | Bethesda.net is left out |
| `UnfollowUGC` (`unfollow`) | text | ends that | Bethesda.net is left out |
| `GetFollowedList` (`getfollowed`) |  | lists those | Bethesda.net is left out |
| `GetUGCDetails` (`getdetails`) | text | tells about a mod | Bethesda.net is left out |
| `DownloadUGC` (`download`) | text | loads one down | Bethesda.net is left out |
| `GetOrbisModInfo` |  | - | it is for the consoles of Microsoft and Sony |

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::commands::anew::switch_picture crates/f4-oracle/tests/empty_commands.rs::switches_go_on_and_off	0x140517e20 0x140517ec0 0x140517ed0 0x140517ee0 0x140518080 0x14051c3e0 0x14051c3f0 0x1405207d0 0x140520e10 0x140526370 0x140527e70
ported	f4_gameplay::commands::anew::switch_picture_of_one crates/f4-oracle/tests/empty_commands.rs::things_are_marked_one_by_one	0x1404f56c0 0x140524d50 0x140524d60
ported	f4_gameplay::commands::anew::show_nodes crates/f4-oracle/tests/empty_commands.rs::arguments_arrive	0x140528200 0x140528210
ported	f4_gameplay::commands::anew::overlays::carry_out crates/f4-oracle/tests/empty_commands.rs::switches_go_on_and_off	0x140518280 0x1405207c0 0x1405278e0 0x1405278f0 0x140527910 0x140527940 0x140527a50 0x14052eb60 0x14052eb70
ported	f4_gameplay::commands::anew::overlays::carry_out crates/f4-oracle/tests/empty_commands.rs::doors_and_times_are_noted_while_somebody_wants_it	0x1405247b0 0x1405247c0 0x1405247d0 0x140526260
ported	f4_gameplay::commands::anew::overlays::carry_out crates/f4-oracle/tests/empty_commands.rs::comments_go_into_files_if_there_is_a_folder	0x1405211e0
ported	f4_gameplay::commands::anew::overlays::show_tree crates/f4-oracle/tests/empty_commands.rs::switches_go_on_and_off	0x1405182f0 0x140518300
ported	f4_gameplay::commands::anew::overlays::carry_out crates/f4-oracle/tests/empty_commands.rs::arguments_arrive	0x1405182a0 0x1405182b0 0x140527a70 0x140527a80 0x140527a90 0x140527aa0 0x1405296d0
ported	f4_gameplay::commands::anew::places::disable_mines crates/f4-oracle/tests/empty_commands.rs::mines_and_projectiles_go_away	0x140509f60
ported	f4_gameplay::commands::anew::places::kill_projectiles crates/f4-oracle/tests/empty_commands.rs::mines_and_projectiles_go_away	0x140527e80
ported	f4_gameplay::commands::anew::places::set_location crates/f4-oracle/tests/empty_commands.rs::locations_are_told_and_changed	0x14052bda0
ported	f4_gameplay::commands::anew::places::set_role crates/f4-oracle/tests/empty_commands.rs::locations_are_told_and_changed	0x14052bdb0
ported	f4_gameplay::commands::anew::places::show_location crates/f4-oracle/tests/empty_commands.rs::locations_are_told_and_changed	0x14052bdc0
ported	f4_gameplay::commands::anew::places::test_path crates/f4-oracle/tests/empty_commands.rs::things_are_marked_one_by_one	0x14052b140
ported	f4_gameplay::commands::anew::tell crates/f4-oracle/tests/empty_commands.rs::every_empty_command_has_an_answer	0x140500780 0x140500790 0x140508090
ported	f4_gameplay::commands::anew::tell crates/f4-oracle/tests/empty_commands.rs::people_can_be_invulnerable	0x1405299c0
ported	f4_gameplay::commands::anew::tell crates/f4-oracle/tests/empty_commands.rs::comments_go_into_files_if_there_is_a_folder	0x140527e60
ported	f4_gameplay::commands::anew::list_actors crates/f4-oracle/tests/empty_commands.rs::people_can_be_invulnerable	0x14051e760
ported	f4_gameplay::commands::anew::list_conditions crates/f4-oracle/tests/empty_commands.rs::questions_of_conditions_are_listed	0x14052f090
ported	f4_gameplay::commands::anew::warn crates/f4-oracle/tests/empty_commands.rs::arguments_arrive	0x140506c70
ported	f4_gameplay::commands::anew::comment crates/f4-oracle/tests/empty_commands.rs::comments_go_into_files_if_there_is_a_folder	0x140522e70 0x140522e80
ported	f4_gameplay::commands::anew::fate::Fate::of crates/f4-oracle/tests/empty_commands.rs::every_empty_command_has_an_answer	0x1405003d0 0x140500480 0x140500540 0x1405007a0 0x140501500 0x140502d80 0x140502d90 0x1405038f0 0x140503b10 0x140504640 0x140504650 0x140506010 0x140517a90 0x140517aa0 0x140517b70 0x140517b80 0x140517b90 0x140517ba0 0x1405182c0 0x14051afd0 0x14051afe0 0x14051aff0 0x14051b000 0x14051b0b0 0x14051d3a0 0x14051e740 0x14051e750 0x14051f5d0 0x14051f5e0 0x14051f5f0 0x14051f600 0x14051f9d0 0x14051f9e0 0x14051fc60 0x140526680 0x140526690 0x1405266a0 0x1405266b0 0x140526b90 0x140527020 0x14052bb70 0x14052bb80 0x14052cfe0 0x14052d5b0 0x14052d6a0 0x14052d6b0 0x14052eb80 0x14052f060 0x14052f070 0x14052f080 0x14052f850 0x14052f870 0x14052f9a0 0x14052f9d0 0x14052f9e0 0x14052f9f0 0x14052fa00 0x14052fa10 0x14052fa20 0x14052fa30 0x14052fa40 0x14052fa50 0x14052fa60 0x14052fa70 0x14052fa80 0x14052fa90 0x14052faa0 0x14052fab0 0x140532930
```
