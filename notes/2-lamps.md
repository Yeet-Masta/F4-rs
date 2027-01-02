# 2-lamps: which lamps light what, and how bright it is (R7)

No new dependency. Built on `claude/2-train5`, with the newest `main` merged in. No other branch is needed.

## Result

Nothing of it is called by `f4 view` or `f4 walk` yet: their files belong to others. "What others have to do" says where each piece goes.

| Type or function | What it answers |
|---|---|
| `f4_render::light::brightness::brightness_at`, `Lamp::brightness_at` | How bright lamps are at a place, by their distance, falloff and shape. This is what sneaking asks |
| `Ambient::brightness`, `Sun::brightness` | The same for light from all sides, and for the sun or what stands for it in a room |
| `f4_render::light::brightness::middle_of_light` | Where light seems to come from for somebody who looks somewhere, for blood on the screen |
| `f4_render::light::reach::lamps_on` | Which lamps a clear thing, an effect or water is drawn with, at most `MOST_ON_CLEAR`, `MOST_ON_EFFECTS` or `MOST_ON_WATER` |
| `Lamp::is_in_view` | Whether the camera sees anything of a lamp's light. Cones with shadows are compared as pyramids, as each costs an image |
| `Lamp::bound`, `Lamp::shadow_image_size` | The sphere around its light, and how large its images for shadows are |
| `f4_render::light::focus` | Sharper shadows of the sun for the player, and for up to four people in a talk: who gets one, the camera and the size of the image, and the box that it is for |
| `f4_scene::light::rooms::RoomLamps` | Which lamps light the things in which room, and in the passages between rooms |
| `f4_scene::light::flicker` | How lamps flicker and pulse: strength and place at each moment |

**How the original chooses, in short.** Solid things get every lamp that the camera sees anything of, pixel by pixel; there is no limit by number, and every lamp with a shadow in view has one. Only what is drawn clear gets a list for the whole thing: lamps without shadows whose radius reaches its sphere, of the room that it is in.

**Lamps that hang on things that move** need nothing of their own. The game has a flag for them, but all 44,425 lamps that are placed in `Fallout4.esm` have it. So: take `mesh::lamp_place` of the moved mesh, `Glow::on` if the lamp flickers, and `RoomLamps::place` again.

## What others have to do

1. **`shadow_pass::DISTANCE` is wrong for the running game.** It is 3,000, the value of `fShadowDistance`. But `BSShaderManager::SetInterior` sets 200,000 each time a room is entered or left, whatever it is told, and nothing sets it back. So lamps with shadows go out in our pictures 3,000 units away, and do not in the game. `reach::SHADOW_DISTANCE` has the right number, and the test lets the game set it. The same number goes to the shader in `light::lamp`. I did not change it, as `shadow_pass.rs` is not among my files.
2. **`shadow_pass.rs`: `Lamp::sphere`, `is_near` and `shadow_size` can go**, for `bound`, `is_in_view` and `shadow_image_size`. Their sphere around a cone is off by up to 3 % of its width.
3. **`layer::near_lamps` can go**, for `lamps_on`. It also takes lamps with shadows, which the game never does, sorts nothing, and clear things and effects have no limit.
4. **`LightPass::draw`** can leave out lamps that are not `is_in_view`. Today each lamp with a shadow near the camera costs its images, also behind it.
5. **Flicker:** keep a `Flicker` for each lamp with `Change::of`, and update it each frame. 11,193 of the placed lamps flicker and 63 pulse. Only lamps whose cell is loaded and whose room is visible do in the game.
6. **Sneaking:** `f4_ai::detection::light::Sample` gets `ambient`, `directional` and `points` from the three functions of brightness, at the place that `CalculateLOSLocation` gives. Leave out flashes of weapons, lamps that are off, and somebody's own torch if it is to be ignored. For the player, also leave out lamps with shadows that `sight::Light::reaches` says do not reach them.
7. **Rooms (slice 15):** `RoomLamps` wants to be told which passages a room has, and which rooms a lamp's sphere touches (`BSMultiBoundRoom::QIntersects`). `Space` says where a thing is, which follows from the node that it hangs on.

## Proof

`cargo test --workspace --test lamps -- --include-ignored`, 8 s in debug. Random tests have 3,000 cases.

| Test | The game's functions | What is the same |
|---|---|---|
| `places_are_as_bright` | `ShadowSceneNode::GetLuminanceAtPoint` with `BSLight::GetLuminanceAtPoint`, `SetDirectionalAmbientColors` | Up to four lamps of all shapes, light from all sides, the sun. Within 0.00001 |
| `light_seems_to_come_from_the_same_place` | `ComputeAverageLightPos` | The place, within 0.01 units |
| `clear_things_get_the_same_lamps` | `UpdateQueuedObjectLightingStart`, `CreateActiveLightList` | Which lamps, and their order |
| `cameras_see_the_same_lamps` | `BSLight::TestFrustumCull`, and `UpdateCamerasI` of both kinds of lamps with shadows | Whether a lamp is in view, and the size of its images |
| `lamps_with_shadows_end_at_the_same_distance` | `SetInterior`, `UpdateCamerasI` | Half a unit before and behind the end |
| `spheres_around_cones_are_the_same` | `BSShaderUtil::GenerateCone` | The sphere, for six cones |
| `lamps_flicker_alike` | `TESObjectLIGH::Update`, the constructor of `NiPointLight` | Angles to the bit over 20 frames, strength within 0.000001, place within 0.00001 units. The random numbers are the game's |
| `the_sun_has_the_same_sharper_shadows` | `BSShadowFrustumLight::UpdateCameraFocused` | Camera, size and box |
| `the_same_things_have_sharper_shadows` | `DrawWorld::SetSunShadowFocusTarget` | Who is on the list, with the limits of the game's settings |
| `rooms_have_the_same_lamps` | `ShadowSceneNode::UpdateQueuedLight` with what it calls | The lists of up to five rooms and their passages while four lamps move. Which rooms a lamp reaches is made up |
| `rooms_of_the_owner_are_lit_alike` | The first, third and fourth again | One of 20 rooms of `Fallout4.esm`: 1,742 lamps, 20 places and things in each room, and one camera. With the variable `F4_ALL_LAMPS`, all rooms: 37,665 lamps, of which 6,861 were in view and 1,132 have shadows, 6,843 places with light, and 522 things with as many lamps as they can have. That ran once in release, in 8 s, and passed |

What is taken from Rust in them: the sphere of a cone in `cameras_see_the_same_lamps`, which has its own test, and the sort of the C runtime, which the harness does not have. The test brings its own; it belongs into `imports.rs`.

The size of an image may be off by one pixel, as it is cut off after a power whose last bit differs.

### Planted errors

38, one at a time, with all tests each time. 36 are found.

- **Brightness:** another factor, the other half of a half ball, a box turned the wrong way, the whole angle of a cone, the side that faces up, a sun without its strength; lamps behind somebody, another limit for visible lamps, and for a bright sun.
- **Reach:** the nearest lamps first, distances that are not relative, another size for small things, lamps with shadows in the lists, shadows until 3,000, black lamps, the distance with the radius on the wrong side, a cone that does not move with its scale, edges of one pyramid only, a sphere for cones with shadows, lamps that always fade, all corners of a cone, cones of more than half a turn, and two numbers for the size of images.
- **Focus:** two numbers, nobody twice, and the box on the wrong side.
- **Flicker:** speeds, swapped angles, two limits, one turn, and a product of the place.
- **Rooms:** a lamp taken out without the last one in its place, and one added twice.
- **Missed at first:** the distance with the radius on the wrong side only matters within two units at 200,000. Now there is a test for it. That one ran in the first round too, where it looked found, because a wrong case of the test itself had failed: the game's camera does not see nearer than a part of 10,000 of how far it sees.
- **Missed, without effect:** diagonals instead of two edges at the far end, which lie in the same side, and a scale that a camera does not use.

The tests also found four mistakes of mine before that: lists that close the gap when a lamp goes, angles that are multiplied, a cone with 18 sides, and a last bit that narrow cones magnify. The last one only showed over all rooms.

## Decisions

- **Kept, and worth a thought of the owner:** of too many lamps, a small thing keeps those at whose edge it is, and not the nearest. It looks like a mistake in the order of a sort. With up to 15 lamps on clear things it hardly ever matters, but effects have room for only four. It is one line in `lamps_on`.
- **Kept:** a lamp is taken out of a passage if it does not reach the later one of its rooms, although it reaches the one before.
- **Light from all sides counts as on a surface that faces north** for sneaking. This is what the code does; why is not known.
- **The sphere around a cone leaves two corners out**, as the game's.
- **`/fp:fast`:** brightness is compared with a tolerance, as the original adds and takes roots in another order.

## Rows for `CHANGES.md`

Nothing behaves differently on purpose. Found and not repaired:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Clear things and effects that more lamps reach than they can be drawn with | Keep the lamps that reach them least, if they are smaller than 150 units | The same | Glass or smoke that is darker than what is around it | `small_things_keep_the_lamps_that_hardly_reach_them` in `crates/f4-render/src/light/reach.rs` |
| A clear thing in the passage between two rooms, if a lamp only reaches the one that comes first | Does not get its light | The same | The same | `a_later_room_out_of_reach_darkens_the_passage` in `crates/f4-scene/src/light/rooms.rs` |

## Ledger

69 rows with `cargo xtask mark -`, 68 in `bsshader` and one in `shared-tesforms`: 22 `ported` and 47 `dropped`.

- `ported`, with their tests: brightness, `lamps_on`, `is_in_view`, `Pyramid::meets`, `Focus`, `RoomLamps` and `Flicker`. Two are `untested`, and say why.
- `dropped`: what keeps the lists of lamps and things from frame to frame, and what passes lamps from thread to thread; looking up a lamp in a list; which class a lamp is of; two angles; and forgetting the list of the last frame.

`0x1403216b0` is in `shared-tesforms`, and is the flicker that the brief names.

Still open of this slice, on purpose:

- **Rooms seen from a lamp:** `UpdateRoomAndPortalVisibility`, `BuildSharedCompoundFrustum`, `UpdateQueuedLightHelper`, `UpdateOcclusionPlaneVisibility`, `SetPortalGraph`, `AddLightToRoomAndPortals`. They say which rooms a lamp with a shadow and the flag for portals shines into, and so what throws its shadows. They need `BSCompoundFrustum` of slice 15. 6,822 placed lamps have the flag, but it only counts for those with shadows.
- **Making lamps from records:** `AddLight` with its parameters, and `GenDynamic`. `f4_scene::light::lamp` has most of it.
- **The sun:** its own cameras and lists, `SetSunLight`, the sun of clouds, and that of a place inside another.
- **Beams through fog** (`Godray`) and decals that are in the same file. The latter are with `2-decals-draw`.

## Not tested, and open

- No picture was made, as nothing draws with this yet.
- How a lamp fades with the thing that it hangs on (`BSFadeNode`, slice 14). `Lamp::fade` is the place for it.
- The factor of the distance for a camera that looks through a scope (`fLODAdjust`) is taken as 1.
- `RoomLamps` with the owner's rooms: nothing says yet which room a thing is in. 86 cells of `Fallout4.esm` have rooms.
- That a thing counts as small below a radius of 150 was read in `BSFadeNode::OnVisible`; the test uses the same number.
- 39 placed lamps only change the light from all sides (bit 0x100000). `f4_scene::light::lamp` makes ordinary ones of them, and so they are too bright. The game draws them as volumes of ambient light, and leaves them out of brightness and of the lists for clear things.

## Slices that should follow

1. Points 1 to 5 above: one small task for whoever owns `shadow_pass.rs`, `layer.rs` and `crates/f4/src/view`.
2. Slice 15, rooms and passages, and then the rooms that a lamp shines into.
3. Lamps that only change the light from all sides.
