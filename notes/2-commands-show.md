# 2-commands-show: commands about what one sees and hears (S3e)

No new dependency, and no `Cargo.toml` changed. Begun at `claude/2-train11`.

Outside of the brief's paths, two things changed: `Engine` has one more field, `display`, as `notes/2-commands.md` says for what `Running` has not. And `asking.rs` in the tests hands the game's commands the address of their parameters, as some read no arguments without it.

## What is there now

`f4_gameplay::commands::display` knows the 168 commands that do something and are in no other group of the console.

| File in `commands/display/` | What one types there |
|---|---|
| `../display.rs` | `Display`, which is what somebody has changed, and the list of commands |
| `parts.rs` | `Parts`: what can be on or off |
| `switches.rs` | 20 commands of one shape as a table, and those that change a setting |
| `sight.rs` | Fog, how far one sees, what is far away, how bright and colorful the picture is |
| `inner.rs` | The images that a picture is made from (`gbuffer`) |
| `time.rs` | Time that stands still, and cameras that fly (`tfc`, `tfxc`, `tgp`, `sof`) |
| `told.rs` | What others are to do once: `Wish`, and messages to menus |
| `fixed.rs` | Commands that only say a sentence, do nothing, or have no meaning here |

**This crate is below everything that draws, plays and moves.** So commands change `Engine::display`, a setting of the player, or send a menu a message, and others look there.

**A command never pretends.** Whoever looks at a part of `Display` adds it to `Display::followed`. Until then, the command says `ToggleSky is not there yet.`, changes nothing and fails. A command about a setting does the same as long as nobody has asked for that setting.

**In the running game, only those work today that need nobody else**: sentences, and messages to menus once the stack of menus runs. All others wait for the few lines below, in files that this task may not touch.

## What has to be connected

Each line is small. Whoever writes it adds the part to `engine.display.followed`, for example where `Game::new` makes the `Engine`, and the command works.

| Part | What to do | Where |
|---|---|---|
| `SKY` | No sky while it is off: `Moment::sky` is `None` | `crates/f4/src/view/viewer.rs` |
| `GRASS`, `FAR`, `FAR_WATER` | Leave out grass, and the kinds in `hidden_far` | `view/far.rs`, `Far::objects` |
| `TREES`, `WATER` | Leave out things whose base is a `TREE`, and water | `view/canvas.rs` |
| `MARKS` | Do not draw marks of hits | `view/canvas.rs`, `marks.draw` |
| `FINISH`, `LIGHT_OF_EYE` | Show the picture without the last pass; begin it anew for `Wish::ForgetLight` | `view/canvas.rs`, `finish.draw` |
| `PREPARED_SIGHT` | No `sight` while it is off. Set `is_sight_outdated` where the map of a room is not used | `viewer.rs`, `self.walls` |
| `FOG`, `FARTHEST`, `LOOK` | Use `fog`, `farthest` and `look` in place of those of the `Moment`, and put its `image_space` into `usual_look` for each place | `viewer.rs`, and who may change `Engine` |
| `INNER_IMAGES` | Show `inner_image` in place of the picture. Images that do not exist stay out | `canvas.rs`, `self.targets` |
| `PICTURES` | Keep the next picture for `Wish::TakePicture`, as `view/script.rs` does | `view/window.rs` |
| `COLLISION` | Fly and go through walls while it is off: `Footing::fly` | `crates/f4-game/src/footing.rs` |
| `PASSABLE` | Leave out bodies of things in `passable` | `crates/f4-game/src/solids.rs` |
| `TIME` | `is_frozen` stops the world like a menu; after a frame with `freezes_after_frame`, set `is_frozen` and take the other back | `Game::frame` |
| `LEAVING` | `Wish::Leave` sets `wants_to_leave` | `Game::frame` |
| `FLYING`, `ANIMATOR_CAMERA` | `Camera::toggle_free` when `flies` changes, with the controls for it; no seconds for the world with `flies_for_effects`; `ThirdPerson::is_for_animators` | who takes in `f4_gameplay::camera` |
| `SHOTS` | `Wish::PlayShot` calls `camera::dialogue::Dialogue::play` with the thing twice | the same |
| `SHAKING` | `f4_platform::input::rumble`: `Rumble::is_on`, and `shake` for both motors for `Wish::Shake` | `crates/f4-game/src/hands.rs` |
| `SCRIPTS` | `Scripts::freeze` and `thaw` | who runs scripts |
| `SOUNDS` | The volumes of a snapshot in `f4_audio::category` | who has the mixer |
| `MENUS` | Draw no menu | who draws menus |

These settings are read by a slice that exists, but not by the running game yet: `fDefaultWorldFOV` and `fDefault1stPersonFOV` (`fov`), `fFreeCamera...` (`sucsm`), `bLensFlare` (`lf`). `fBlockLevel...` (`slod`) are read by the distant land from the files, and have to come from `CurrentSettings` instead.

## Commands that wait for a slice

They say so, and their rows are `todo`.

**18 are finished and compared already.** Once the part is there, adding it to `followed`, or reading the setting, is all. Then these rows can be marked with the same test:

| Commands | What they wait for |
|---|---|
| `ToggleBorders` | lines in the world: nobody draws any |
| `ToggleWireframe`, `ToggleLiteBrite` | other ways to draw everything, in `f4-render` |
| `ToggleScreenSpaceSubsurfaceScattering` | light through skin |
| `Sunbeams`, `SetSSRIntensity`, `SetSSRAngleThreshold`, `SetSSREdgeFadeFactor`, `SetSSRRayStepScale` | beams around the sun, and reflections of what is in the picture |
| `ToggleBokehDof` | focus: `2-smooth-edges` |
| `ToggleMovement`, `ToggleAnimations` | people who move by themselves |
| `ToggleOcclusion` | questions to the graphics card about what is hidden |
| `ToggleDepthBias` | marks that are drawn nearer |
| `ToggleFogOfWar` | the map of the surroundings: `2-pipboy-map` |
| `ToggleMagicStats` | numbers over the picture |
| `SetImageSpaceModifiersEnable` | who runs effects (`IMAD`) |
| `SetAmbientParticlesEnabled` | rain and dust: `f4_world::weather::falling` has no one who draws it |

**The others are not written:**

| Commands | What they wait for |
|---|---|
| `ToggleScreenSpaceReflections`, `ToggleFXAA`, `ToggleTAA`, `ToggleAmbientOcclusion` | reflections, and `2-smooth-edges`. The last one is an older way to darken corners that the game never uses |
| `ToggleScalableAmbientOcclusion` | `2-dark-corners`, connected. In the original, `sao on` is a bug: it switches to the other state. So somebody has to decide that first |
| `CharacterLight`, `DynamicResolution`, `SetMeshLODLevel`, `AddOcclusionPlane`, `HideNonOccluders`, `IsolateRendering`, `ToggleDOQM`, `ToggleWaterRadius`, `ShowLightBounds` | passes of the renderer that do not exist, or have no such choice |
| `ToggleTrijuice` | nobody knows what it means. It is a switch next to that of the smoothing of edges |
| `RenderLocalMap` | `2-pipboy-map`, and who writes pictures into files |
| `TriggerPipboyEffect`, `SetBookViewPort`, `SetBookOffset`, `ShowGenericMenu` | the screen of the Pip-Boy over time, books in the hand, and the menu for messages |
| `RefreshShaders`, `ReloadFXP` | reading shaders again while the program runs |
| `DumpTexturePalette`, `DumpModelMap`, `RenderTestHere`, `GetBudgetCounts` | a list of what is on the graphics card, from the library of the viewer |
| `ReloadCurrentClimate`, `ReloadCurrentWeather`, `CloseFile`, `ForceCloseFiles`, `HotLoadPlugin`, `RegisterPrefix`, `RevertWorld` | reading plugins and files again while the program runs |
| `InstanceNamingRules` | a file to write into: `Files` only reads |
| `SetTree...` (8), `GenerateBendableSpline`, `PlayTerrainEffect`, `SetBloodParam`, `ClearScreenBlood`, `SetEmitterParticleMax`, `SetMPSParticleMax` | trees in the wind, cables, effects on the ground, blood on weapons and on the screen, and limits for particles |
| `ToggleCharControllerShape`, `SetPathSprinting`, `ForceRepath`, `ForcePathFailure`, `TestAim`, `PlaySyncAnim`, `TraceAnimationEvents`, `ReloadAnimationGraphs`, `Show1stPerson` | bodies of people that walk: M6.6, `2-path-follow`, `2-combat-aim` |
| `ModifyFaceGen`, `SetBoneTintRegion`, `ToggleSegmentVisibility` | faces and limbs of people in the running game |
| `SpeakSound`, `UpdateAwakeSound`, `GetHelloorGreeting`, `PrintAudioDeviceInfo` | voices, talk and the sound device in the running game |
| `LTGraph`, `RTGraph` | the curves for sticks, which `f4_gameplay::controls` has in another form |
| `DumpInputEnableLayers` | `f4_platform::input::layers` in the running game |
| `PlayVATSCameras` | V.A.T.S. |
| `PreloadExterior` | cells that are read before one is near |
| `ShowVars` | `2-commands-state`, as it prints objects of scripts |
| `UpdateFlexSettings` | `2-debris` |

**17 rows of slice 47 are commands of other groups**, which the console hands to `people.rs` and `world.rs`: `ToggleMotionBlur`, `AddDecal`, `CenterOnExterior`, `CenterOnWorld`, `SetVel`, `PlayExplosion`, `LoadGame`, `PassTime`, `SetHarvested`, `ScrapAll`, `CommandedActivate` belong to `2-commands-world`, and `PerformAction`, `SetInChargen`, `ChangeAnimArchetype`, `ChangeAnimFlavor`, `SwitchSkeleton`, `SetVoiceType`, `ToggleMotionDriven`, `ToggleControlsDriven` to `2-commands-people`. I left them alone. The map of slices puts them here only by their place in the original file.

## Proof

`crates/f4-oracle/tests/commands/display.rs`, four tests, all ignored, as they need the executable. They take 3 seconds in debug.

| Test | What it compares |
|---|---|
| `commands_change_the_same` | 56 commands. 40,000 times, one is chosen by chance with arguments by chance, and carried out by the game's own code and by ours. After each, all of this has to be the same: whether it worked, each printed line, 26 parts that are on or off, all numbers of `Display`, 13 settings, messages to menus, and what others are asked for. Also, which parts are on when the game starts, as far as its bytes say so |
| `sentences_are_the_same` | 24 commands that only say something, or nothing |
| `nothing_is_pretended` | If nobody looks at anything, no command of this group changes anything, and those that would say that they are not there yet |
| `gone_commands_fail` | Five commands of which the released game has only the name |

**How:** the game's objects are made up, each with room for what the code of a command looks at. What draws, loads or plays is cut off at 42 functions. Where such a function would change what one sees here, such as hiding a node, its stand-in does that. The code of the commands, of switching water, of culling before drawing, of what is far away, and of the free camera is the game's own.

### What the comparison found

- **In the tests of `2-commands`:** the game's commands got no address for their parameters, and some of them then read no arguments. All tests of commands that answer pass with it too.
- Two sentences begin with a tab.
- `tfxc` takes a text by the table of commands, but the original has no place for one: with a word behind it, the game writes anywhere.

### Planted errors

35, one at a time: wrong parts at the start, words, signs, limits, orders of numbers, messages, images and motors, and a command that changes what nobody looks at. All 35 were found at once.

## Decisions

- **`Display` is plain data in `Engine`.** The renderer, the camera, sounds and the window are above this crate, and the viewer already gets the `Engine` with each picture. So it can look there without another change of what it is given.
- **Nothing is pretended.** To print `Sky -> Off` while the sky stays would be worse than to say that it is not there yet. So whoever connects a part says so.
- **Rows are `ported` if the part exists in this repository**, although the running game may not use it yet: the command itself is finished and compared. Where the part does not exist, rows stay `todo`, as the brief says, also of the 18 commands that are finished.
- **Settings stay settings.** Commands that change one of the original's settings go through `Files`, so that `getini` shows it, and whoever reads it hears of it.
- **Nothing is done with Nvidia's dark corners** (`UpdateHBAOSettings`), as HANDOFF.md leaves out its libraries. Flex is different: `2-debris` makes a solver of our own, so that its command stays open.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A word behind `tfxc` | Writes anywhere, and mostly crashes | Ignores it | Nobody | None, for that reason |
| `FireAssert` with a 1 as second argument | Ends the game with an error, on purpose | Does nothing | Nobody | None |
| Commands about the memory, threads, files and graphics card of the original, Nvidia's dark corners and Bethesda.net | Change or print numbers about them | Say what they are about, and that is all | Whoever makes mods | `nothing_is_pretended` in `crates/f4-oracle/tests/commands/display.rs` |
| `pld` and `gcd` before `plg` and `gce` | Say nothing | Say `Invalid command`, as afterwards | Nobody | None |
| `tws` with `bUseWater` off | Says that the water is on, and fails | Switches it on | Nobody | None |
| `SetClipDist` | Also lets the fog stay where it is, and no longer follow the weather, until the usual distance is chosen | Only says how far one sees | Hardly anybody | None |

**Bugs that are kept:** `tll` hides the water far away every second time only; `slod` ignores its third distance; `tws` counts as failed when it has switched the water off; the first two numbers of `RumbleManager` are for the light motor, although the original calls them those of the left one; `tfxc` brings back a camera that flies already, and stops time anyway.

## Not tested

- The running game, as nothing looks at `Display` there yet. What it looks like is for whoever connects a part.
- Which bodies `COLLISION` stops. The original switches the collision of the player's world; only the switch was compared.
- Whether the original's numbers for the look of a place have effects (`IMAD`) in them already. That decides what goes into `Display::usual_look`.
- What `SetCameraFOV` is to do with numbers below 0: the original divides -1 by them.

## Slices that should follow

1. **`display-wire`**, small: the lines of "What has to be connected" in `crates/f4/src/view` and `crates/f4-game`. Best for who works on `2-wire`. After it, about 25 commands do in the game what they say.
2. **`sao`**: after dark corners are connected. Radius, bias and strength are settings of `CornerLook`, and `InnerImage` has the images already.
3. Small: a list of what is on the graphics card, for `DumpTexturePalette`, `DumpModelMap` and `GetBudgetCounts`.

## Marks

91 rows: 66 `ported`, 21 `dropped`, 4 `crate`. Columns separated by tabs, for `cargo xtask mark -`:

```text
ported	f4_gameplay::commands::display::switches::Switch::flip crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140517ff0 0x140518090 0x14051e3e0 0x140523030 0x140526280 0x140520e20 0x14051e370 0x14051f680 0x140518170
ported	f4_gameplay::commands::display::switches::toggle_water crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405257d0
ported	f4_gameplay::commands::display::switches::toggle_prepared_sight crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14052cac0
ported	f4_gameplay::commands::display::switches::switch_shaking crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405265c0
ported	f4_gameplay::commands::display::switches::toggle_setting crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051b130
ported	f4_gameplay::commands::display::switches::set_flying_speed crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405207e0
ported	f4_gameplay::commands::display::switches::set_field_of_view crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140523090
ported	f4_gameplay::commands::display::switches::set_far_distances crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051b9c0
ported	f4_gameplay::commands::display::sight::toggle_far crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140518310
ported	f4_gameplay::commands::display::sight::set_fog crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051d160
ported	f4_gameplay::commands::display::sight::set_farthest crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051d240
ported	f4_gameplay::commands::display::sight::set_colors crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405248f0
ported	f4_gameplay::commands::display::sight::set_tint crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405249a0
ported	f4_gameplay::commands::display::sight::set_light crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140524a80
ported	f4_gameplay::commands::display::sight::print_look crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140524bc0
ported	f4_gameplay::commands::display::inner::view crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051a9e0
ported	f4_gameplay::commands::display::time::toggle_pause crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140520530
ported	f4_gameplay::commands::display::time::pass_one_frame crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140520550
ported	f4_gameplay::commands::display::time::toggle_flying crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140520570
ported	f4_gameplay::commands::display::time::toggle_flying_for_effects crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405206d0
ported	f4_gameplay::commands::display::told::show_menu crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140526c00
ported	f4_gameplay::commands::display::told::hide_menu crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140526ca0
ported	f4_gameplay::commands::display::told::show_special crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x1405255a0
ported	f4_gameplay::commands::display::told::leave crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051fb20
ported	f4_gameplay::commands::display::told::take_picture crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14051fb50
ported	f4_gameplay::commands::display::told::forget_light crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140525b30
ported	f4_gameplay::commands::display::told::shake crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x140517ab0
ported	f4_gameplay::commands::display::told::push_sounds crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14052c970
ported	f4_gameplay::commands::display::told::remove_sounds crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14052ca10
ported	f4_gameplay::commands::display::told::play_shot crates/f4-oracle/tests/commands/display.rs::commands_change_the_same	0x14052bc70
ported	f4_gameplay::commands::display::fixed::line crates/f4-oracle/tests/commands/display.rs::sentences_are_the_same	0x14051eb70 0x14051ebf0 0x14051fa00 0x1405200c0 0x140525ce0 0x1405279f0 0x140527a20 0x14052b150 0x14052b760 0x14052b790 0x140532840 0x140532870 0x14052d6c0 0x14052d870 0x14052da00 0x14052dbb0
ported	f4_gameplay::commands::display::fixed::does_nothing crates/f4-oracle/tests/commands/display.rs::sentences_are_the_same	0x14052c7d0 0x14051d3b0 0x140526ba0 0x140529700 0x140529770 0x14052a2a0 0x140520880
dropped	a command about the memory of the original, which says so now	0x14051ec50 0x14051f4b0 0x14051f610 0x140525ad0 0x1405296a0
dropped	a command about the threads of the original, which says so now	0x140526a80 0x140526b00 0x14052d160 0x1405328a0
dropped	a command about how the original uses the graphics card, which says so now	0x14051b010 0x14052ccb0 0x140532660 0x14052f8d0 0x14051a830 0x14051b690
dropped	a command about what the original keeps of files, which says so now	0x140527970
dropped	a command that tunes a library of Nvidia that is left out, which says so now	0x1405319e0 0x140536740
dropped	a command about Bethesda.net, which says so now	0x14052f960 0x14052f980 0x14052f9b0
crate	std	0x1405492d0 0x14054d200 0x14054d270 0x140554600
ported	f4_script::console::table::command crates/f4-oracle/tests/commands/display.rs::gone_commands_fail	0x140529240 0x1405296f0 0x14052c950 0x14052caa0 0x14052f950
```

Among the rows that stay `todo` are seven that copy or move closures into objects. They belong to commands about scripts.
