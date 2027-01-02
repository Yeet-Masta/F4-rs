# 2-map-engine: a map of the engine below the game

Nothing was ported, and there is no new dependency. The seven ledgers `gamebryo-corelibs`, `bsmain`, `bsshader`, `bsgraphics`, `bsanimation`, `shared-animation` and `shared-facegen` had 14,467 open rows in `main` of 1 January 2027, with the slice for grass. This note says what they are, which of them look done already, what nobody seems to need, and cuts the rest into 44 slices. It follows `notes/2-ai-map.md` in its rules, its columns and its way of checking.

| | Rows |
|---|---:|
| Open before | 14,467 |
| `merged`: copies of another instance of the same template | 643 |
| `generated`: destructors, start-up code, factories, containers, names of classes | 3,725 |
| `dropped`: virtual functions that nothing calls | 444 |
| Open now | 9,655 |

**The 9,655 that are left are 5,838 different functions with work to do, and only about 4,000 of them have to be ported.** 958 are answered by Rust, `wgpu` or our own loading (slices 35 to 41), and 837 probably nobody needs (slices 42 to 44).

## What one would see missing

What the original draws and `f4 view` and `f4 walk` do not. "On" is the value in the executable, without any settings file; the launcher of the original may write other ones. That our crates do not have it was looked up in the code of `f4-render`, `f4-scene` and `f4`.

| What | In the original | Slice |
|---|---|---:|
| **People, doors, machines: everything that moves.** All is still, in the pose of its file | Always | 7 to 10, 28 |
| **Dark corners** (ambient occlusion) | On: `bSAOEnable` | 22 |
| **Smooth edges over several frames** | On: `sAntiAliasing` is `TAA` | 23 |
| **Reflections of the picture itself**, on wet and smooth things | On: `bScreenSpaceReflections` | 25 |
| Surroundings as cubes: what is around a shiny thing is black | Always | 20 |
| Ropes, cables and power lines | Always | 12 |
| Lightning between two points | Always | 12 |
| Leaves and plants that sway | Always | 14, 20 |
| Things that fade far away, and simpler shapes there | Always | 14 |
| Grass, land and buildings far away | Always | given out: `2-far-draw` |
| Marks of shots, blood, dirt | On: `bDecals` | 21, and `2-impacts` |
| Wet ground and skin | On: `bEnableWetnessMaterials` | 18, 20 |
| Hair with its own shine, and light through skin | On: `bScreenSpaceSubsurfaceScattering` | 20, 25 |
| Flares of a lens | On: `bLensFlare` | 22 |
| Blur of movement, and of what is out of focus | On: `bMBEnable`, `bDoDepthOfField`, `bScreenSpaceBokeh` | 23 |
| Heat, stealth and shields that bend or cover a picture | When something has them | 20, 21, 23 |
| Beams of light through fog | On: `bVolumetricLightingEnable`, but by a library of Nvidia | 22 |
| Water: reflections, rings, the look from below | Always | 21 |
| The player's own hands and weapon, Pip-Boy, glass of the helmet | Always | 19, 24 |

Off in the executable, and so last: Nvidia's own ambient occlusion and debris (`bEnable:NVHBAO`, `bNVFlexEnable`), splashes of rain (`bRainSplash`), sunbeams (`bUseSunbeams`), a picture in changing sizes (`bUseAutoDynamicResolution`), brightness by compute shaders (`bHDRinCS`).

Not seen but heard of by others: how bright it is where somebody stands (`ShadowSceneNode::GetLuminanceAtPoint`, slice 17) is what `AIProcess::CalculateLightValue` asks, and so sneaking.


## 1. Groups

Columns: **open** rows before this task; **marked** by it; **made** are left, but still come from the compiler, containers or start-up code, or copy or register a class (`CreateClone`, `LinkObject`, `InitSDM`), and need only a look; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once. Open = marked + made + small + the rows behind "real".

| Group | Slices | Open | Marked | Made | Small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---|---|
| A. The scene and its meshes | 1 to 6 | 1,734 | 578 | 261 | 162 | 725 | Probably nobody needs; Answered by Rust, `wgpu` or our own loading; `shared-nvflex`; `shared-misc` | `shared-tesforms`; `game-ai`; `shared-misc`; `shared-tempeffects` |
| B. Meshes that move by themselves | 7 to 10 | 1,194 | 329 | 152 | 258 | 455 | The scene and its meshes; `crt`; Bodies and their graphs; `shared-misc` | Probably nobody needs; `shared-tesforms`; Particles and lightning; `shared-formcomponents` |
| C. Particles and lightning | 11 to 12 | 726 | 347 | 109 | 49 | 221 | The scene and its meshes; Meshes that move by themselves; `bscore`; `shared-nvflex` | Probably nobody needs; `shared-tesforms`; `bspathfinding`; `shared-extradata` |
| D. What is there, and what is drawn of it | 13 to 18 | 1,530 | 541 | 207 | 141 | 637 | The scene and its meshes; Answered by Rust, `wgpu` or our own loading; `Umbra`; From the scene to a picture | From the scene to a picture; `shared-tesforms`; `shared-misc`; `game-ai` |
| E. From the scene to a picture | 19 to 21 | 1,195 | 303 | 103 | 227 | 554 | Answered by Rust, `wgpu` or our own loading; What is there, and what is drawn of it; The scene and its meshes; The finished picture | The finished picture; `game-misc`; `shared-misc`; What is there, and what is drawn of it |
| F. The finished picture | 22 to 25 | 1,015 | 436 | 46 | 94 | 439 | Answered by Rust, `wgpu` or our own loading; From the scene to a picture; `shared-misc`; The scene and its meshes | From the scene to a picture; `shared-misc`; `shared-tesforms`; `game-interface` |
| G. Bodies and their graphs | 26 to 32 | 2,544 | 1,150 | 301 | 249 | 791 | `Havok-behavior`; `Havok-common`; The scene and its meshes; `bshavok` | `game-ai`; `shared-tesforms`; `game-interface`; `shared-misc` |
| H. Faces | 33 to 34 | 506 | 161 | 70 | 46 | 221 | `shared-tesforms`; The scene and its meshes; Answered by Rust, `wgpu` or our own loading; `bsresource` | `game-ai`; `shared-fileio`; `shared-tesforms`; `game-misc` |
| I. Answered by Rust, `wgpu` or our own loading | 35 to 41 | 1,894 | 448 | 129 | 198 | 958 | `bsresource`; The scene and its meshes; `bsdevices`; `shared-fileio` | From the scene to a picture; The finished picture; `shared-tesforms`; `game-interface` |
| J. Probably nobody needs | 42 to 44 | 2,129 | 519 | 257 | 516 | 837 | The scene and its meshes; Meshes that move by themselves; Particles and lightning; `shared-ai` | The scene and its meshes; `bshavok`; Meshes that move by themselves; Particles and lightning |
| **All** | 1 to 44 | 14,467 | 4,812 | 1,635 | 1,940 | 5,838 | | |

Calls are direct ones in the machine code, from functions with work to do. Calls through tables of virtual functions are not seen, nor are containers, strings and memory. Names in code marks are ledgers.

What each is for:

- **The scene and its meshes.** Gamebryo's tree of nodes, and what hangs in it: triangles, skins, parts of bodies, extra data.
- **Meshes that move by themselves.** Animations inside `.nif` files: doors, machines, signs, lamps that flicker.
- **Particles and lightning.** Smoke and sparks, bolts, and ropes.
- **What is there, and what is drawn of it.** Joined meshes, fading, rooms, visibility, and which lamp reaches what.
- **From the scene to a picture.** The order of a frame, and what shaders get told for each thing.
- **The finished picture.** What is done to the whole image at the end.
- **Bodies and their graphs.** Bethesda's side of Havok's behavior graphs: loading, putting together, asking, saving.
- **Faces.** Heads from parts, and faces that speak.
- **Answered by Rust, `wgpu` or our own loading.** Files, threads, textures in the background, Direct3D.
- **Probably nobody needs.** Writing meshes, blocks of older games, Gamebryo's own collision.

### How rows were sorted

A row belongs to the slice of its file in the decompilation, with three exceptions that go by the real name: what writes meshes (`SaveBinary`, `SaveToStream`, `RegisterStreamables`, `NiStream::Save...` and the like) is slice 42 wherever it is; the stores for files (`BSResource::...`, `BSQueuedResourceCollection`, `QueuedFile`) are slice 35; and 85 classes of blocks that no mesh has are slice 43. The list "Original files" of each slice is complete but for these, so every row is in exactly one slice. Nobody read each function: expect some in the wrong slice, and let the first one that needs a function take it.


## 2. What looks done

Functions that are still `todo`, although one of our tests compares them with the game already, or calls them and compares what comes out. They were found by looking for each address in `crates/f4-oracle` that is open in these ledgers. **Nothing of this was marked.** Whoever closes one has to check that the test covers all of it; where a part is known to be missing, the last column says so, mostly from PROGRESS.md.

| Function | Ours | Test | Missing |
|---|---|---|---|
| `BSDFPrePassShader::SetupGeometry` 0x142863c20 | `f4_render::surface::vertex_geometry`, `pixel_geometry` | `surfaces.rs::constants_match` | Hair color, lower layers, wetness of weather |
| `BSLightingShaderProperty::GetRenderPasses` 0x1427cd790 | `geometry_pass::technique::Technique::new` | `techniques.rs::techniques_match` | Passes for shadows, local map, V.A.T.S. |
| `BSLightingShaderProperty::MakeValidForRendering` 0x1427ccb70 | `Features::fit_to` | `techniques.rs::impossible_features_are_left_out` | |
| `BSShaderData::SetupDataLightingShader` 0x1427be6f0 | `surface::Look::new` | `surfaces.rs::material_files_give_the_same_look` | |
| `BSLightingShaderProperty::GetRenderPasses_Forward` 0x1427ce4e0 | `f4_render::forward_pass` | `layers/surfaces.rs::techniques_match` | Shadows on clear things, hair, plants, screens |
| `BSLightingShader::SetupMaterial` 0x14289d410, `SetupGeometry` 0x14289dd10 | `f4_render::forward_pass` | `layers/surfaces.rs::constants_match` | As above |
| `BSEffectShaderProperty::GetRenderPasses` 0x1427cae10 | `effect_pass::technique` | `layers/effects.rs::techniques_match` | Effects over a body, soft edges on surfaces |
| `BSEffectShader::SetupMaterial` 0x142885b20, `SetupGeometry` 0x142886600 | `effect_pass::look::material`, `vertex_geometry`, `pixel_geometry` | `layers/effects.rs::constants_match` | As above |
| `BSEffectShaderProperty::SetupGeometry` 0x1427cab60, `DetermineTechniqueID` 0x1427cb800 | `f4_render::effect_pass` | `layers/effects.rs`, the tests for particles | |
| `BSSkyShader::SetupGeometry` 0x14287b130 | `sky_pass::constants` | `layers/sky.rs::constants_match` | |
| `BSSkyShaderProperty::GetRenderPasses` 0x14287c400, `BSSkyShader::SetupTechnique` 0x14287add0 | `sky_pass::SkyPass` | `layers/sky.rs::shaders_and_their_states_match` | |
| `BSWaterShader::SetupMaterial` 0x14288c850, `SetupGeometry` 0x14288d100, `SetupTechnique` 0x14288c020 | `water_pass::material`, `geometry`, `technique` | `layers/water.rs::materials_match`, `places_and_lamps_match`, `techniques_match` | Reflections of the picture, rings, from below |
| `BSWaterShaderProperty::GetRenderPasses` 0x142831b10 | `water_pass::Technique` | `layers/water.rs::shaders_match` | As above |
| `BSDFLightShader::SetupGeometry` 0x1428c0780 | `f4_render::light::sun`, `light/lamps.rs`, `light/sun_shadows.rs` | `lights/main.rs::constants_match`, `lights/sun.rs::shadows_of_the_sun_are_the_same` | Light without a place, characters' light |
| `BSDFCompositeShader::SetupGeometry` 0x1428770a0 | `light::composite` | `lights/main.rs::constants_match` | Surroundings |
| `BSShaderManager::SetDirectionalAmbientColors` 0x1427d64e0 | `light::Ambient` | `lights/main.rs::constants_match` | |
| `ImageSpaceEffectHDR::UpdateParams` 0x142869a60 | `finish_pass::curve`, `adaptation` | `finish.rs::light_becomes_colors` | |
| `ImageSpaceEffectBlur::UpdateParams` 0x142897b10 | `finish_pass::bloom` | `finish.rs::bright_light_spreads` | Other kinds of blur |
| A lambda of `BSGraphics::Utility::CalculateBoneMatrices`, 0x141d2cf80 | `surface::bone_matrices` | `scene.rs::bones_have_the_games_matrices` | |

Also answered, but by something that no test compares:

- **Reading blocks.** 160 `LoadBinary` are open, and only two are of classes that `f4_formats::nif::Block` has: `BSValueNode` and `BSPSysMultiTargetEmitterCtlr`. 99 are of slices 43 and 44. The others are parts of blocks (points, colors, bounds), base classes, `AnimTextData` (slices 26 and 27), and classes that the game only makes itself.
- **Particles.** `particles_move_as_in_the_game` runs whole systems in the game, and with them constructors, `NiPSysBoundUpdateModifier::Update` (0x141c6b950), and what starts them. Births, forces and colliders are `ported` already. What is left of a modifier that we have is mostly its factory, its copy and its links.
- **Stores and queues** of files, slices 35 to 38: `f4::view::Library`, `f4_platform::files`, `wgpu`.


## 3. What nobody needs

**Marked `dropped`, 444 rows.** Both are closed in themselves: the only callers are functions of the same kind.

- **Are two objects equal?** `IsEqual` of 267 classes and `Equal` of 22 kinds of keys. `IsEqual` is at place 0xf8 in the table of each class of `NiObject`. All calls through that place in the executable, also those that first load the address into a register, were looked up, but for those in Havok's and Scaleform's own code, which does not know that class. None outside of an `IsEqual` is on a scene object. 63 functions were read: they ask the manager of textures, the state of an actor, a camera's test of a ball, the script machine, menus and effects. The other 79 hand a value to the script machine, and all of them make a name for it right before the call. `Equal` is reached by a table (`ms_equals`) that only `IsEqual` reads.
- **Macros for the source of a shader.** `GetImagespaceFXMacros` of 155 classes, at place 0x88. No code of `bsshader`, `bsmain` or `bsgraphics`, which are the ones that know these shaders, calls that place on one: the calls there are on meshes, materials and Direct3D. The game reads compiled shaders.

**Not marked, as somebody has to decide first:**

| What | Rows | Why probably not | What is in the way |
|---|---:|---|---|
| Saving meshes (slice 42) | 622 | `NiStream::Save` is called by `NiObject::CreateDeepCopy`, and by `BSStream::Save`. The second has one caller that is left: the console function `Script::SetTargetRefractionFire` (0x140520230), which joins four shapes and writes `Data\Meshes\TestSave.nif`. The first is called by `GetSequenceData` of six kinds of keys, and that by `GetSequenceInterpolator` (place 0x1b0), for which no call on an interpolator was found | The console function is a row of `shared-tesforms`. Dropping it closes all of this |
| Blocks that no mesh has (slice 43) | 735 | 85 classes. None is in the owner's 235,115 meshes, no function of the game makes one, and no class that is there builds on them | **Mods.** The original would read a `NiTriShape` of an older game. Look at the meshes of well-known mods first. A reader that skips such a block and says so may be enough |
| Gamebryo's collision (slice 44) | 253 | It needs a `NiCollisionData` in a mesh, which no mesh has. Only its test of a line against triangles may be used by `NiPick` | As above, and slice 3 |
| Nvidia's libraries: `NVFlex` debris 50, `NVGodrays` 11, `NVHBAO` 2 | 63 | HANDOFF.md, section 4: run without them. The first and the last are off | Beams of light are on in the original. Does the owner want a pass of our own? |
| `DirectXTex` (slice 39) | 196 | Three functions of `BSGraphics` use it, for loose files, screenshots and faces | Faces (`2-heads`), and a screenshot of our own |
| DualShock by USB (slice 41) | 41 | A crate for gamepads does it | `2-hardware` |
| Getters for an editor: `GetKeyCount`, `GetKeyStride` and five more | 60 | They tell a tool about keys | Not looked up who calls them |
| Debug output: meshes of wires, `GenerateDebugGeometry`, `GetDebugInfo`, `DumpContents`, names of techniques (`GetTechniqueName`) | 24 | Nothing of it is seen in a game | The console can ask for some: not looked up |


## 4. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real", which says more about the effort than the number of functions.

- **Ten groups, and little order between them.** Slices of different groups can run at the same time, if what they need is there; the first line of each group says which of its own can.
- **Best to begin with**, as nobody has them, one sees them, and they need nothing: **22 (dark corners)**, **23 (smooth edges)**, **12 (ropes and lightning)**, **17 (lamps)**, and **1 (the tree)**, which the most others wait for.
- Files are in `src` of the crate that is named. New ones get their `mod` line first, so that slices do not collide in `lib.rs`.
- **Given out** names the brief that has the slice, or a part, already. Then this is a list of what belongs to it.
- Slices 3, 12, 18 and 22 are below 60 functions on purpose: each is a topic of its own, and 22 is mostly work with shaders. Slices 19 and 38 are long: 19 takes two sessions.

**About the proofs.** "Stand alone" means: the machine code calls nothing through a table, and reaches at most ten functions, all of them in the executable. These are the candidates for C1 with made-up memory. They were found by reading the code and **none was called yet**. "D" is play side by side.


### A. The scene and its meshes

Needs only what is there. 1, 2 and 6 can run at once; 3 and 4 follow 1, and 5 follows 4.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 1 | **Nodes, places and names** (`scene-tree`) | 225 | 371 | 45 | f4-scene: `tree.rs`, `tree/` | f4_scene::model, mesh |
| 2 | **Triangles made and changed while the game runs** (`triangles`) | 224 | 318 | 92 | f4-scene: `shape.rs`, `shape/` | f4_scene::mesh |
| 3 | **Which triangle a line hits** (`picking`) | 42 | 48 | 9 | f4-scene: `pick.rs` | scene-tree |
| 4 | **Skins and bones** (`skin`) | 56 | 94 | 13 | f4-scene: `skin.rs` | scene-tree |
| 5 | **Parts of a body** (`limbs`) | 56 | 83 | 12 | f4-scene: `limbs.rs` | skin |
| 6 | **What is left of reading meshes** (`reading-rest`) | 122 | 242 | 20 | f4-formats: `nif` | - |

**1. Nodes, places and names.** Nodes with children, a place under a parent and in the world, bounds that grow with what is below, switches that show one child, names, extra data by name, and a copy of a whole tree. Today `f4-scene` reads a mesh and flattens it at once (`model`), which is right for what stands still. Everything that moves, opens, breaks or is held needs a tree that stays. It is an arena with keys, as HANDOFF.md says. It also has lag bones (`BSLagBoneController`), nodes that blow apart and nodes for stages of damage.
- Proof: C1: the game loads a mesh (`Game::load_scene`), both move the same nodes, and all places and bounds are the same. Parts that turn to the camera are done (`facing`).
- 48 functions stand alone, such as `BSLagBoneController::Update` 0x141cfed40, `NiCamera::ScreenSpaceBoundBound` 0x141bace50, `NiCamera::WorldToCameraMatrix` 0x141badc90, `NiCamera::ScreenSpaceBoundBoundNoClip` 0x141bad300, `NiLight::UpdateWorldBound` 0x141bb5c30.
- Longest: `BSLagBoneController::Update` 1,440 bytes, `NiCamera::ScreenSpaceBoundBound` 1,179 bytes, `NiCamera::WorldToCameraMatrix` 1,150 bytes.
- Original files, with rows left: NiAVObject 34; NiNode 33; NiString 25; NiObjectNET 23; NiObject 19; NiSwitchNode 18; NiTexture 17; NiCamera 16; NiDefaultAVObjectPalette 12; NiTimeController 10; NiBackToFrontAccumulator 10; NiAlphaAccumulator 9; BSCombinedNode 9; NiTPointerAllocator 8; NiCullingProcess 7; NiAccumulator 7; BSRangeNode 7; BSLagBoneController 7; NiObjectGarbage 6; NiDirectionalLight 6; BSSceneGraph 6; BSOrderedNode 6; NiStaticDataManager 5; NiBillboardNode 5; NiMainSDM 5; BSNiNode 5; 27 more with 56.

**2. Triangles made and changed while the game runs.** Corners packed and unpacked, directions of a surface worked out, meshes made by hand (balls, cones, boxes, lines), joined, colored, and baked in a pose. Looked-for nodes by name (`BSUtilities::GetObjectByName`, which 115 places outside call), and rotations towards a direction. Most of `BSShapeConstructor` draws shapes for debugging: look at its callers first, and drop those.
- Proof: C1: packed corners bit for bit for random ones, and the same triangles for each shape.
- 51 functions stand alone, such as `BSGraphics::Utility::PackVertexData` 0x141d23c10, `getBestFitPlane` 0x141cd3920, `BSGeometryConstructor::TransformVertices` 0x141ce3ed0, `SinglePrecision::Eigen::QLAlgorithm` 0x141cd4150, `NiPoint3::UnitizeVectors` 0x141bc5580.
- Longest: `BSGraphics::Utility::FindIntersectionsTriShapeFastPath` 4,852 bytes, `BSGraphics::Utility::PackVertexData` 3,761 bytes, `NiGeometry::FixNormals` 2,660 bytes.
- Original files, with rows left: BSGraphicsUtility 55; BSGeometry 28; NiGeometryData 27; BSUtilities 24; NiGeometry 22; BSDynamicTriShape 19; BSShapeConstructor 18; BSGeometryConstructor 14; NiParticlesData 13; BSMultiIndexTriShape 11; BSMultiIndexTriShapeUtils 10; NiParticles 9; BSDynamicLines 9; BSTriShape 8; BSMeshLODTriShape 8; NiTriBasedGeom 7; BSLines 7; NiTriBasedGeomData 6; BSNiTriShapeConstructor 5; BSLODMultiIndexTriShape 5; BSBestFitPlane 4; BSNiLinesConstructor 4; NiTriShapeData 2; NiPoint3_Win32 1; BSDynPosData 1; BSTestObjects 1.

**3. Which triangle a line hits.** `NiPick`, with the fast way for `BSTriShape`. Only menus and the console use it, and the choice of a part of the face: a click on a thing. Shots and the player's aim use Havok. The functions for two meshes that touch (`TestCollisions`, `HandleCollisions`) are in the same file, and only the old collision of Gamebryo uses them: see section 3.
- Proof: C1: the same hits for random lines through real meshes. Small, and may go to whoever does the console or the menus.
- 3 functions stand alone, such as `NiPick::Results::FindClosest` 0x141bdba60, `NiPick::Results::SortResults` 0x141bdb990, `NiCollisionConvert::ConvertToSphereBV_Fast` 0x141bf32b0.
- Longest: `NiCollisionTraversals::TestPropagateCollisions` 567 bytes, `NiCollisionTraversals::FindIntersections` 530 bytes, `NiCollisionTraversals::FindIntersectionsNode` 478 bytes.
- Original files, with rows left: NiCollisionTraversals 36; NiPick 8; NiCollision 4.

**4. Skins and bones.** A skin finds its bones by name in another tree, gets matrices, a bound that follows the pose, and scales of bones. `BSFlattenedBoneTree` keeps the bones of a person as a list, and makes a node only for what somebody asks for. `BSMTAManager` only spreads the work over threads, and `rayon` or one loop takes its place.
- **Given out:** Brief `2-view-animations` has most of it.
- Proof: C1: matrices exist as a test (`bones_have_the_games_matrices`). Add the bound, and bones from another file.
- 12 functions stand alone, such as `BSSkin::Instance::UpdateModelBound` 0x141bb3090, `BSFlattenedBoneTree::UpdateBoneArray` 0x141ba2090, `BSSkin::Instance::NeedClone` 0x141bb3c10, `BSSkin::Instance::Instance` 0x141bb2eb0, `BSMTAManager::Reset` 0x142860ec0.
- Longest: `BSFlattenedBoneTree::ConvertNodeTree` 2,235 bytes, `BSSkin::Instance::PostCopy` 846 bytes, `BSSkin::Instance::UpdateModelBound` 765 bytes.
- Original files, with rows left: BSFlattenedBoneTree 30; BSSkinInstance 30; BSMTAManager 20; BSBoneLODExtraData 6; BSBoneMap 3; BSSkinnedDecalCompute 3; NiSkinInstance 2.

**5. Parts of a body.** Segments of a skinned mesh, which bone belongs to which, and what is drawn if some are off: lists of triangles that are joined where they touch.
- **Given out:** Brief `2-dismember`.
- Proof: C1: the same ranges of triangles for random segments of real bodies.
- 27 functions stand alone, such as `BSGeometrySegmentData::AdjustSegmentData` 0x141b9c940, `BSGeometrySegmentData::EnableSegment` 0x141b9d370, `BSGeometrySegmentData::AddRangeToDrawData` 0x141b9df50, `BSGeometrySegmentData::IsValid` 0x141b9cba0, `BSGeometrySegmentData::SetAllSegmentsEmpty` 0x141b9d1b0.
- Longest: `BSGeometrySegmentSharedData::LoadBinary` 1,449 bytes, `BSGeometrySegmentData::Init` 695 bytes, `BSGeometrySegmentData::RemoveEmptySubSegments` 683 bytes.
- Original files, with rows left: BSGeometrySegmentData 57; BSSubIndexTriShape 14; BSSegmentedTriShape 4; BSShaderDismembermentData 4; BSDismemberCompute 3; BSSegmentDataStorage 1.

**6. What is left of reading meshes.** Mostly done in M2. Open are the post-processing of `BSStream` (shaders' textures, names of furniture, and the bits of `BSXFlags`, which say whether a mesh moves, has collision or is a marker), strings of `NiStream`, and files on the disk, which `f4-platform` has.
- Proof: Mark what `f4_formats::nif` and `f4_platform::files` answer. C1 for `BSXFlags::Find` and `BSFurnitureMarker`.
- 13 functions stand alone, such as `BSAttachTechniques::GetTechnique` 0x141cc0cd0, `NiStream::UnregisterPostProcessFunction` 0x141bba410, `NiMemStream::NiMemStream` 0x141b40260, `NiFile::NiFile` 0x141b3eca0, `InvMarkerData::SetYRot` 0x141cfc6b0.
- Longest: `BSPositionData::CreateFromVertexIndexData` 880 bytes, `BSStream::InitLoaders` 685 bytes, `BSStream::ObjectRefRec` 674 bytes.
- Original files, with rows left: NiStream 40; NiExtraData 17; BSStream 17; NiFile_Win32 14; BSResourceNiBinaryStream 11; BSIOStream 10; NiMemStream 9; NiFile 9; NiFogProperty 9; BSFurnitureMarker 8; BSPositionData 7; BSValueNode 7; BSReference 7; NiIntegersExtraData 6; NiShadeProperty 6; BSXFlags 6; BSAttachTechniques 6; NiPath 5; NiBinaryStream 5; NiFloatsExtraData 5; NiStringsExtraData 5; BSBound 5; NiPath_Win32 4; NiSearchPath 4; NiAlphaProperty 4; NiFilename 3; 7 more with 13.

### B. Meshes that move by themselves

Keys first, then the others in order. One brief has all four now: if it gets too long, cut it here.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 7 | **Keys** (`keys`) | 160 | 263 | 37 | f4-scene: `moving/keys.rs` | f4_formats::nif::animation |
| 8 | **What a key moves** (`curves`) | 73 | 204 | 16 | f4-scene: `moving/curves.rs` | keys |
| 9 | **Sequences and mixing** (`mixing`) | 126 | 211 | 42 | f4-scene: `moving/sequences.rs` | curves |
| 10 | **What is moved** (`controllers`) | 96 | 187 | 12 | f4-scene: `moving/controllers.rs` | mixing |

**7. Keys.** Numbers, places, colors, turns and yes or no at times, and what is between two: linear, with handles, with tension, in steps, and turns around three axes one by one. One generic type and an enum. The original has a class for each pair, with 13 tables of functions. Adding a key (`Insert`, one for each class) only serves to cut a sequence short; cutting a part out of a list (`GetSequenceData`, `CopySequence`) seems to have no caller (section 3).
- **Given out:** Brief `2-node-animations`.
- Proof: C1, the best case of this map. The same value for random keys and times, bit for bit, also before the first and after the last key, and with two keys at the same time.
- 53 functions stand alone, such as `NiQuatTransform::HierApply` 0x141c1bd40, `NiTCBPosKey::FillDerivedVals` 0x141c53a20, `NiTCBPosKey::CalculateDVals` 0x141c53cb0, `NiRotKey::FillDerivedVals` 0x141c2de90, `NiBezPosKey::ComputeMaxCurvature` 0x141c4bf10.
- Longest: `NiAnimationSDM::Init` 1,280 bytes, `NiBezPosKey::Insert` 1,238 bytes, `NiTCBRotKey::CalculateDVals` 1,089 bytes.
- Original files, with rows left: NiPosKey 16; NiBoolKey 13; NiTCBPosKey 13; NiBezPosKey 12; NiLinPosKey 12; NiStepPosKey 12; NiColorKey 11; NiRotKey 11; NiEulerRotKey 11; NiTCBFloatKey 10; NiTCBRotKey 10; NiFloatKey 9; NiBezRotKey 9; NiLinRotKey 9; NiStepFloatKey 9; NiStepRotKey 9; NiTransformData 8; NiBezFloatKey 8; NiLinColorKey 8; NiLinFloatKey 8; NiStepBoolKey 8; NiStepColorKey 8; NiQuatTransform 6; NiColorData 6; NiFloatData 5; NiPosData 5; 6 more with 17.

**8. What a key moves.** Interpolators: a place from keys, from a path, or from looking at something, or one fixed value. Half of their rows are getters for an editor (`GetKeyCount`, `GetKeyStride`).
- **Given out:** Brief `2-node-animations`.
- Proof: C1: as `keys`. `NiPathInterpolator::CalcRefFrame` and `NiLookAtInterpolator::Update` are where errors are likely.
- 29 functions stand alone, such as `NiPathInterpolator::NiPathInterpolator` 0x141c21a00, `NiTransformInterpolator::NiTransformInterpolator` 0x141c200d0, `NiTransformInterpolator::NiTransformInterpolator` 0x141c20190, `NiPoint3Interpolator::NiPoint3Interpolator` 0x141c42cf0, `NiQuatTransform::operator!=` 0x141c20d60.
- Longest: `NiPathInterpolator::CalcRefFrame` 2,806 bytes, `NiLookAtInterpolator::Update` 2,238 bytes, `NiTransformInterpolator::Collapse` 1,107 bytes.
- Original files, with rows left: NiPathInterpolator 33; NiColorInterpolator 24; NiTransformInterpolator 23; NiBoolInterpolator 23; NiFloatInterpolator 22; NiInterpolator 22; NiLookAtInterpolator 22; NiPoint3Interpolator 22; NiBoolTimelineInterpolator 8; NiKeyBasedInterpolator 5.

**9. Sequences and mixing.** A manager has named sequences (`Open`, `Close`), starts one, fades to another, holds one at its phase, and mixes what several say about one node by weight and priority. 40 places outside ask for the manager of a thing: doors, traps, magic, furniture. What converts sequences of older files is not needed for the owner's.
- **Given out:** Brief `2-node-animations`.
- Proof: C1: each of the owner's meshes with a manager, at random times and while two sequences mix.
- 15 functions stand alone, such as `NiBlendAccumTransformInterpolator::BlendValues` 0x141c28360, `NiBlendInterpolator::ComputeNormalizedWeights` 0x141c2a4c0, `NiBlendInterpolator::ComputeNormalizedWeightsFor2` 0x141c2ad10, `NiControllerManager::SetSumWeight` 0x141c0f030, `NiBlendAccumTransformInterpolator::ClearAccumulatedTransform` 0x141c10d40.
- Longest: `NiBlendAccumTransformInterpolator::CalculateValue` 2,177 bytes, `NiControllerSequence::ResolveTransformInterpolators` 1,890 bytes, `NiBlendAccumTransformInterpolator::BlendValues` 1,636 bytes.
- Original files, with rows left: NiControllerSequence 54; NiControllerManager 43; NiBlendAccumTransformInterpolator 17; NiBlendTransformInterpolator 16; NiBlendColorInterpolator 16; NiBlendInterpolator 14; NiBlendFloatInterpolator 13; BSBlendTreadTransfInterpolator 13; NiBlendPoint3Interpolator 13; NiBlendBoolInterpolator 12.

**10. What is moved.** Time (loop, back and forth, stop at the end), and the target: a node, whether something is shown, color, brightness and reach of a lamp, a camera's angle, values of materials, treads of tanks. Notes at times that start sounds (`NiTextKeyExtraData`).
- **Given out:** Brief `2-node-animations`, and colors of effects in `2-particles-rest`.
- Proof: C1: as `mixing`.
- 30 functions stand alone, such as `NiBlendAccumTransformInterpolator::AccumArrayItem::ClearValues` 0x141c26b80, `NiBlendAccumTransformInterpolator::AccumArrayItem::AccumArrayItem` 0x141c26890, `BSMultiTargetTreadTransfController::GetInterpolatorIndex` 0x141c1af60, `NiMultiTargetTransformController::GetInterpolatorIndex` 0x141c1c800, `BSMultiTargetTreadTransfController::AddInterpolatorTarget` 0x141c1abc0.
- Longest: `BSMultiTargetTreadTransfController::Update` 685 bytes, `NiMultiTargetTransformController::Update` 460 bytes, `BSMultiTargetTreadTransfController::AllocateStorage` 408 bytes.
- Original files, with rows left: BSMultiTargetTreadTransfController 26; NiMultiTargetTransformController 21; NiTransformController 18; NiSingleInterpController 12; NiExtraDataController 10; BSLightingShaderPropertyColorController 7; NiBoolInterpController 6; NiPoint3InterpController 6; NiFloatInterpController 6; NiFloatController 6; BSLightingShaderPropertyFloatController 6; BSLightingShaderPropertyUShortController 6; BSEffectShaderPropertyFloatController 6; BSEffectShaderPropertyColorController 6; NiInterpController 5; BSAnimNoteListener 5; NiLightColorController 5; NiLightDimmerController 5; NiLightRadiusController 5; BSAnimNote 5; BSFrustumFOVController 5; BSNiAlphaPropertyTestRefController 5; NiVisController 4; NiFloatExtraDataController 1.

### C. Particles and lightning

Both at once. Particles are mostly done.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 11 | **What is left of particles** (`particle-forces`) | 176 | 311 | 39 | f4-scene: `particles/` | scene-tree |
| 12 | **Lightning, ropes and curves** (`lightning`) | 45 | 68 | 21 | f4-scene: `lightning.rs`, `ropes.rs` | - |

**11. What is left of particles.** Births, forces and colliders are done, and the modifiers of them are still open rows: see section 2. Missing are births on the surface of a skinned body (fire and electricity on people), births at several places at once (`BSPSysMultiTargetEmitterCtlr`), master systems that share one budget, and the bound of what flies. `BSCurrent`, which is beside them, is the push of flowing water on bodies: give it to physics.
- **Given out:** Brief `2-particles-rest`.
- Proof: C1: `particles_move_as_in_the_game`, with the systems that it leaves out now. `BSCurrent` has plain functions that stand alone.
- 35 functions stand alone, such as `NiPSysMeshEmitter::TransformIntoCoordinateSpace` 0x141c599c0, `BSCurrent::ActionArray::Do` 0x141ca9f20, `NiPSysSphericalCollider::NiPSysSphericalCollider` 0x141c79e50, `BSCurrent::Action::CapsuleVsPoint` 0x141ca9400, `BSCurrent::Action::PlaneVsPoint` 0x141ca9600.
- Longest: `NiPSysMeshEmitter::RecomputeCDFs` 2,683 bytes, `PackParticleStripUtil_GetVerts` 1,977 bytes, `BSPSysRecycleBoundModifier::Update` 1,251 bytes.
- Original files, with rows left: BSParticleSystemManager 27; NiPSysEmitterCtlr 25; NiPSysMeshEmitter 17; BSMasterParticleSystem 17; BSCurrent 15; NiParticleSystem 14; NiPSysModifierCtlr 9; BSPSysInheritVelocityModifier 7; NiPSysModifier 7; NiPSysModifierFloatCtlr 7; NiPSysModifierBoolCtlr 7; NiPSysBoundUpdateModifier 6; NiPSysFieldModifier 6; BSPSysMultiTargetEmitterCtlr 6; NiPSysCylinderEmitter 5; NiPSysEmitterDeclinationCtlr 5; NiPSysEmitterDeclinationVarCtlr 5; NiPSysEmitterInitialRadiusCtlr 5; NiPSysEmitterLifeSpanCtlr 5; NiPSysEmitterPlanarAngleCtlr 5; NiPSysInitialRotSpeedCtlr 5; NiPSysInitialRotSpeedVarCtlr 5; NiPSysPlanarCollider 5; BSParentVelocityModifier 5; BSPSysSimpleColorModifier 5; NiPSysEmitter 4; 28 more with 82.

**12. Lightning, ropes and curves.** Bolts with branches that are made anew all the time, ropes and cables that hang between two points and sway in the wind (`BendableSpline`), and a curve through points, which flying things follow too. **None of it is drawn today.** Cables of settlements and power lines are the most visible.
- Proof: C1: with the same random numbers, the same corners. `BSBezierCurve` stands alone.
- 12 functions stand alone, such as `BSNoise1D::Noise` 0x141cd3650, `BSProceduralLightningController::BSProceduralLightningController` 0x141cf5700, `BSProceduralGeometry::BendableSpline::GetMidpoint` 0x141cda910, `BSProceduralLightningTasklet::BSProceduralLightningTasklet` 0x141cf68e0, `BSBezierCurve::GetTangentAtDistance` 0x141cf7e00.
- Longest: `BSProceduralGeometry::BendableSpline::CreateInstance` 5,219 bytes, `BSProceduralGeometry::Lightning::Process` 2,530 bytes, `BSProceduralGeometry::BendableSpline::AddSegment` 2,212 bytes.
- Original files, with rows left: BSProceduralLightningController 34; BSProceduralGeometry 17; BSBezierCurve 13; BSTableCurve 3; BSNoise1D 1.

### D. What is there, and what is drawn of it

All can run at the same time, as each has files of its own; 14 follows 1. What 17 says about rooms comes after 15.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 13 | **Shapes that many cells share** (`combined-meshes`) | 113 | 181 | 55 | f4-scene: `combined.rs`; f4-render: `batch.rs` | f4_formats::combined |
| 14 | **Nodes that fade, swap and sway** (`instances`) | 83 | 144 | 22 | f4-scene: `fade.rs`, `wind.rs`; f4-render: `features` | scene-tree |
| 15 | **Rooms, doors between them, and what is in view** (`rooms`) | 186 | 271 | 60 | f4-scene: `rooms.rs`; f4-render: `frustum.rs` | f4_render::camera |
| 16 | **What walls hide, and doors that open** (`hidden`) | 98 | 159 | 33 | f4-render: `visibility` | 1-umbra |
| 17 | **Lamps and what they reach** (`lamps`) | 110 | 160 | 55 | f4-scene: `light/reach.rs`; f4-render: `light/` | - |
| 18 | **Materials shared by many** (`material-store`) | 47 | 74 | 13 | f4-scene: `mesh`, f4-render: `surface` | - |

**13. Shapes that many cells share.** The editor joined the meshes of a cell, and the game joins more while it runs: shapes with the same material become one, and many copies one draw. `f4 view` draws the parts one by one. What one sees is the same but for speed, and but for objects in the `.csg` files that the combined mesh has and a mod took out. `BGSCombinedCellGeometryDB` in `shared-fileio` decides when they may not be used. Of `BSMeshCombiner` only the result matters.
- Proof: B: each combined mesh against its parts: the same triangles at the same places. Numbers for draws and time before and after.
- 16 functions stand alone, such as `BSCombinedTriShape::UpdateCPUWorldBuffer` 0x141d008c0, `BSCombinedTriShape::CheckModelBounds` 0x141d00520, `BSPackedCombinedGeomDataExtra::CalculateBestIndexAlignment` 0x142845600, `BSBTreeFile::PGFSEDL::Search` 0x141c8cd40, `BSBTreeFile::BPTree::CursorGoto` 0x141c899f0.
- Longest: `BSMeshCombiner::CombineSameFormat` 7,438 bytes, `BSPackedCombinedGeomDataExtra::BuildTriShapeData` 4,154 bytes, `BSMeshCombiner::CombineSameFormatGPU` 3,845 bytes.
- Original files, with rows left: BSStaticTriShapeDB 70; BSPackedCombinedGeomDataExtra 26; BSCombinedTriShape 23; BSMeshCombiner 16; BSMergeInstancedTriShape 13; BSDistantObjectInstanceRenderer 12; BSInstanceGroup 8; BSMeshCombinerUtility 6; BSMeshCombinerComputeShader 6; BSDistantObjectInstanceDataBlock 1.

**14. Nodes that fade, swap and sway.** `BSFadeNode` lets things fade out far away, by size and kind (objects, items, actors), and takes the simpler triangles of a mesh at two distances. `BSLeafAnimNode` and `BSTreeNode` let leaves sway, and less so far away. `f4 view` draws everything in full and still. `BSMultiStreamInstanceTriShape` is the store for grass: brief `2-far-draw`. The `NVFlex` part (50 rows) is debris that an Nvidia library throws, off by default: see section 3.
- Proof: C1: level and fading for random distances, sizes and settings (`ComputeFadeAmount`, `DetermineMeshLODLevel`, `GetMeshLODFadeDistances`). Shaders for leaves need the constants of `BSLightingShader`.
- 10 functions stand alone, such as `BSFadeNode::SetupSettings` 0x1427d2240, `BSFadeNode::ComputeFadeAmount` 0x1427d2710, `BSFadeNode::MergeWorldBounds` 0x1427d2950, `BSFadeNode::Init` 0x1427d0ab0, `NVFlex::DebrisInstanceNode::CachePreviousWorldTransform` 0x142834ed0.
- Longest: `BSFadeNode::BSFadeNode` 1,169 bytes, `BSFadeNode::OnVisible` 1,113 bytes, `BSMultiStreamInstanceTriShape::AddGroupQueued` 870 bytes.
- Original files, with rows left: DebrisInstanceGroup 40; BSFadeNode 38; BSMultiStreamInstanceTriShape 23; BSTreeNode 10; DebrisInstanceNode 10; DebrisInstanceData 9; BSLeafAnimNode 7; BSFadeNodeCuller 2; NVFlex_DebrisInstanceNode_CachePreviousWorldTransform 1; NVFlex_DebrisInstanceNode_CacheWorldTransform 1; NVFlex_DebrisInstanceGroup_CullInstances 1; NVFlex_DebrisInstanceGroupPass_Render 1; std_Func_impl_Do_call 1.

**15. Rooms, doors between them, and what is in view.** Rooms and portals that a level designer placed, shapes that bound them, planes and boxes that hide what is behind (`OcclusionPlane`), and a view cut by several of them. `f4 view` asks neither. Without it the picture is only slower. But lamps use rooms too (`BSLight::AddLightToRoomAndPortals`), and a lamp that should stay in its room and does not is visible.
- Proof: C1: the same things in view for random cameras in cells with portals.
- 60 functions stand alone, such as `BSOcclusionShape::TestQuadVisible` 0x141cbf290, `BSOcclusionBox::UpdateForViewPlanes` 0x141cc91a0, `BSCuller::ProcessCompoundFrustum` 0x141ccc190, `BSCullingGroup::SetClipPlanes` 0x141ccc7e0, `CullingJob::BatchCull::BatchCullP1Arena` 0x141cd0ce0.
- Longest: `BSOcclusionShape::TestQuadVisible` 2,141 bytes, `CullingJob::BatchCull::EndBatch` 1,968 bytes, `BSOcclusionBox::UpdateForViewPlanes` 1,711 bytes.
- Original files, with rows left: BSCullingProcess 68; BSPortalGraph 34; BSCompoundFrustum 29; BSOcclusionPlane 20; BSMultiBoundAABB 15; BSMultiBoundRoom 14; BSMultiBoundSphere 13; BSOcclusionBox 13; BSMultiBoundNode 13; BSMultiBoundOBB 12; BSParabolicCullingProcess 11; BSOcclusionShape 9; BSMultiBoundShape 7; BSGeometryListCullingProcess 5; BSMultiBound 4; BSPortal 4.

**16. What walls hide, and doors that open.** The reader and the question are done for rooms. Left is how cells outside are joined, doors, things that move (`RegisterDynamicObject`), and the lists for the sun's shadows and for rain, which come from the same maps.
- **Given out:** Brief `2-view-visibility`.
- Proof: C1: as `nothing_that_the_game_sees_is_missing`.
- 14 functions stand alone, such as `~Umbra_Transformer_frustumTestBoundsFully_caller` 0x1428a6340, `~TestBoundsAgainstActivePlanes` 0x1428a67b0, `BSPrecomputedVisibility::SetupUmbraCameraTransform` 0x1427b0630, `BSDynamicObjectQueryManager::DeferredTasks::Reset` 0x142870bf0, `BSPrecomputedVisibility::MultiCellVisibilityData::IsPointInBounds` 0x1427ae1a0.
- Longest: `~queryShadowCullerInternal@QueryExt@Umbra` 4,298 bytes, `BSPrecomputedVisibility::MultiCellVisibilityData::DoQuery` 2,951 bytes, `BSPrecomputedVisibility::MultiCellVisibilityData::Update` 1,213 bytes.
- Original files, with rows left: BSPrecomputedVisibility 72; BSPreCulledObjects 43; BSDynamicObjectQueryManager 27; BSVisDB 11; BSEyeCenterExtraData 6.

**17. Lamps and what they reach.** Which lamps shine on which thing, which throw a shadow (the nearest, by a limit), how a lamp fades in and out, lamps of a room, the sun of a cell, sharper shadows around the player (`iMaxFocusShadows`), and how bright it is at a place: **`GetLuminanceAtPoint` is what sneaking asks**. Shaders and shadow images are done.
- Proof: C1: the light at random points with made-up lamps, and the choice of those with a shadow. The list of lamps per thing by distance and bound.
- 21 functions stand alone, such as `BSLight::FrustumFrustumIntersection` 0x14285da50, `DirectX::XMMatrixTransformation` 0x1428cd280, `ShadowSceneNode::ComputeAverageLightPos` 0x142812cc0, `BSShadowDirectionalLight::ComputeCullingPlanesFromHull` 0x1428ccda0, `BSShadowLight::ShadowMapData::ShadowMapData` 0x1428c9390.
- Longest: ``anonymous namespace'::UpdateQueuedLightHelper` 4,149 bytes, `BSLight::FrustumFrustumIntersection` 3,341 bytes, `ShadowSceneNode::UpdateRoomAndPortalVisibility` 2,176 bytes.
- Original files, with rows left: ShadowSceneNode 61; BSLight 35; BSShadowLight 21; BSShaderPropertyLightData 12; BSShadowDirectionalLight 11; BSShadowFrustumLight 9; BSShadowParabolicLight 9; UpdateQueuedLightHelper_AddToAccumArray 1; BSShadowDirectionalLight_Compute 1.

**18. Materials shared by many.** Mostly answered by `f4_formats::material`, `Look` and `Library`. To do: a material that replaces another while the game runs, and how skin and clothes get wet (`ApplyWetnessMaterialData`).
- Proof: C1 exists for both readers of looks. Add wetness: plain numbers.
- 8 functions stand alone, such as `BSShaderData::SetupAlphaProperty` 0x1427c43c0, `BSShaderData::ApplyWetnessMaterialData` 0x1427c4750, `BSStreamer::BaseT::operator_` 0x1427c9e60, `BSShaderData::SetupWaterShaderFlags` 0x1427be450, `BSShaderMaterial::BSShaderMaterial` 0x14283ab50.
- Longest: `BSShaderData::CopyTemplateData` 1,397 bytes, `BSShaderData::SetupDataLightingShader` 1,318 bytes, `BSMaterialManager::RegisterMaterial` 1,177 bytes.
- Original files, with rows left: BSShaderData 23; BSMaterialDB 21; BSShaderTextureSet 14; BSShaderMaterial 12; BSMaterialManager 4.

### E. From the scene to a picture

19 first, as it owns the order; then the others at once.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 19 | **Order of a frame** (`draw-order`) | 237 | 407 | 114 | f4-render: `frame`, `passes.rs` (new); f4: `view/` | - |
| 20 | **Solid surfaces that are missing** (`surface-shaders`) | 198 | 306 | 98 | f4-render: `geometry_pass/`, `forward_pass/`, `shadow_pass` | draw-order |
| 21 | **Effects, sky, water and light that are missing** (`layer-shaders`) | 119 | 179 | 76 | f4-render: `effect_pass/`, `water_pass`, `light/` | draw-order |

**19. Order of a frame.** Which lists are drawn, in which order, with which images: depth first, solid, decals, light, sky, clear things, water, things bent by heat, the player's own hands and weapon with another angle and depth, and the targets for V.A.T.S., local map and Pip-Boy. `f4 view` has an order that was read and not compared. `DrawWorld::DeferredLightsImpl` alone has 13 KB. Batches and command buffers of `BSBatchRenderer` are what `wgpu` does.
- Proof: C1: stand-ins for the passes, which write down their names: the same list for a made-up scene in a room, outside, in first person and with V.A.T.S. This needs start-up of `BSShaderManager`, which was not tried. Take two sessions: world, then the player's hands and the other views.
- 50 functions stand alone, such as `BSCullingGroup::SetCompoundFrustum` 0x142859b60, `BSShaderUtil::GenerateWorldSpaceProjectionFromWorldSpaceVector` 0x14281cea0, `BSShaderManager::SetDirectionalAmbientColors` 0x1427d64e0, `BSShaderManager::SetLocalDirectionalAmbientColors` 0x1427d69c0, `BSShaderManager::GetDirectionalAmbientColors` 0x1427d67b0.
- Longest: `DrawWorld::DeferredLightsImpl` 13,455 bytes, `BSShaderUtil::RenderSceneDeferred` 6,048 bytes, `DrawWorld::BuildSceneLists` 3,982 bytes.
- Original files, with rows left: DrawWorld 119; BSShaderUtil 61; BSShaderAccumulator 51; BSBatchRenderer 50; BSShaderProperty 43; BSShaderManager 42; BSShader 23; BSRenderPass 13; BSShaderSDM 3; BSShaderRenderTargets 2.

**20. Solid surfaces that are missing.** What the done passes leave out: wet ground and skin, hair with its two kinds of shine, a body's color and tattoos (`BSFaceCustomizationShader`), blood on the screen, plants in the wind, lower layers of a material, surroundings as cubes (`BSCubeMapCamera` makes them), things bent by heat, invisibility. The functions for the shaders' numbers are compared already and still open, see section 2.
- **Given out:** Grass and distant trees: brief `2-far-draw`.
- Proof: C1: as `constants_match`, with the features that it leaves out now. Then a made-up square on `llvmpipe` for each.
- 61 functions stand alone, such as `~Umbra_DepthFirstRegionFinder_execute_helper_2` 0x14290f570, `BSLightingShader::MaterialSetupMultiTextureLandscapeTextures` 0x1428a0650, `BSDFPrePassShader::SetupMaterialSecondary` 0x142863920, `BSBloodSplatterShader::ComputeScreenSpaceLightLoc` 0x1428334b0, `BSUtilityShader::RestoreGeometry` 0x1428bc630.
- Longest: `BSDFPrePassShader::SetupGeometry` 10,693 bytes, `NVGodrays::RenderVolume` 5,219 bytes, `BSDFPrePassShader::CreateCommandBuffer` 4,442 bytes.
- Original files, with rows left: BSLightingShaderMaterial 124; BSLightingShaderProperty 35; BSLightingShader 23; BSDFPrePassShader 18; BSUtilityShaderCommon 14; BSGrassShaderProperty 11; BSUtilityShader 11; NVGodrays 10; BSBloodSplatterShader 9; BSBloodSplatterShaderProperty 8; BSFaceCustomizationShader 8; BSDistantTreeShaderProperty 8; BSDistantTreeShader 7; BSCubeMapCamera 6; BSDFPrePassShaderCommon 5; BSFaceCustomizationShaderCommon 3; BSLightingShaderCommon 2; BSBloodSplatterShaderCommon 2; BSDistantTreeShaderCommon 2.

**21. Effects, sky, water and light that are missing.** Effects over a whole body (shields, stealth), screens of devices, soft edges on surfaces, water with reflections of the picture and rings, and the look from below. Decals that are boxes (`BSDFDecal`), for bullet holes and blood. Light in tiles (`BSDFTiledLighting`) is only for speed.
- Proof: C1: as the tests in `layers`, for the features that they leave out.
- 45 functions stand alone, such as `BSWaterShaderMaterial::DoIsCopy` 0x14288a650, `BSEffectShaderMacros::Get` 0x1428df5b0, `BSWaterShader::RestoreTechnique` 0x14288bcd0, `BSDFCompositeShader::RestoreTechnique` 0x1428763d0, `BSEffectShader::RestoreGeometry` 0x142887ca0.
- Longest: `BSDFLightShader::SetupGeometry` 10,770 bytes, `BSEffectShader::SetupGeometry` 5,777 bytes, `BSWaterShader::SetupGeometry` 5,327 bytes.
- Original files, with rows left: BSEffectShaderProperty 20; BSWaterShaderProperty 14; BSEffectShader 12; BSParticleShaderEmitter 11; BSWaterShader 11; BSDFCompositeShader 10; BSEffectShaderMaterial 10; BSDFLightShader 10; BSSkyShaderProperty 9; BSWaterShaderMaterial 8; BSParticleShader 8; BSDFCompositeShaderEnvmapAccumulator 7; BSSkyShader 6; BSComputeShader 6; BSDecalStructuredBufferManager 6; BSParticleShaderCommon 6; BSDFLightShaderCommon 5; BSDFDecals_Compute 3; BSDFTiledLighting 3; BSFogProperty 3; BSDFCompositeShaderCommon 3; BSWaterShaderCommon 3; BSSkyShaderCommon 2; BSEffectShaderCommon 2; BSImagespaceComputeShader 1.

### F. The finished picture

All four at once, if the first of them makes `finish_pass` a list of steps with a file for each.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 22 | **Dark corners, flares and beams** (`dark-corners`) | 43 | 58 | 30 | f4-render: `finish_pass/corners.rs`, `flares.rs` | - |
| 23 | **Edges, movement and focus** (`smooth-edges`) | 77 | 115 | 45 | f4-render: `finish_pass/smooth.rs`, `focus.rs` | - |
| 24 | **Frames around the picture** (`screens`) | 80 | 116 | 23 | f4-render: `finish_pass/screens.rs` | - |
| 25 | **The list of 160 shaders for whole pictures** (`screen-list`) | 239 | 290 | 155 | f4-render: `finish_pass` | screens |

**22. Dark corners, flares and beams.** **Ambient occlusion**: corners and contacts are darker. On by default, in every picture of the original, and the largest difference that is left. Then the flares of a lens around the sun and lamps (on by default). Beams of light through fog come from an Nvidia library (`NVGodrays` in `surface-shaders`), which HANDOFF.md leaves out: a pass of our own could take its place. `VLS` and `Sunbeams` are off or for consoles.
- Proof: C1: constants of `UpdateParams`, as in `finish.rs`. On `llvmpipe`, a made-up corner gets the computed darkness.
- 10 functions stand alone, such as `BSImagespaceShaderLensFlare::SetupVisLightData` 0x142818b80, `ImageSpaceEffectScalableAmbientObscuranceCS::UpdateParams` 0x14286c140, `ImageSpaceEffectScalableAmbientObscurance::UpdateParams` 0x142872da0, `ImageSpaceEffectSunbeams::UpdateParams` 0x142871280, `ImageSpaceEffectScalableAmbientObscuranceCS::ImageSpaceEffectScalableAmbientObscuranceCS` 0x14286b020.
- Longest: `ImageSpaceEffectScalableAmbientObscurance::Setup` 4,386 bytes, `ImageSpaceEffectScalableAmbientObscuranceCS::Setup` 3,605 bytes, `ImageSpaceEffectAmbientOcclusion::Setup` 1,919 bytes.
- Original files, with rows left: BSImagespaceShaderLensFlare 16; ImageSpaceEffectScalableAmbientObscuranceCS 11; ImageSpaceEffectVLS 11; ImageSpaceEffectAmbientOcclusion 7; ImageSpaceEffectScalableAmbientObscurance 7; ImageSpaceEffectSunbeams 6.

**23. Edges, movement and focus.** **Smooth edges over several frames (TAA)**, on by default: without it edges crawl. It needs the movement of each pixel, which the geometry pass writes already, and a camera that shakes by part of a pixel. Blur of movement and of what is out of focus, blur from the middle, things bent by heat, marks when one is hit. The brightness is done (`ImageSpaceEffectHDR`, `...Blur`).
- Proof: C1: constants of `UpdateParams`. On `llvmpipe`: a still picture stays the same, and an edge becomes the computed mean.
- 34 functions stand alone, such as `ImageSpaceEffectTemporalAA::UpdateParams` 0x1428742e0, `ImageSpaceEffectDepthOfFieldSplitScreen::IsActive` 0x1428d1f80, `ImageSpaceEffectRadialBlur::GetBoundParams` 0x14289a0b0, `ImageSpaceEffectDepthOfFieldSplitScreen::BorrowTextures` 0x1428d2bd0, `ImageSpaceEffectFullScreenBlur::CheckCamera` 0x1428992d0.
- Longest: `ImageSpaceEffectHDRCS::Render` 3,074 bytes, `ImageSpaceEffectTemporalAA::Setup` 2,650 bytes, `ImageSpaceEffectHDR::Render` 2,296 bytes.
- Original files, with rows left: ImageSpaceEffectBlur 17; ImageSpaceEffectWaterDisplacement 10; ImageSpaceEffectDepthOfFieldSplitScreen 10; ImageSpaceEffectBlurCS 9; ImageSpaceEffectHDR 8; ImageSpaceEffectRefraction 8; ImageSpaceEffectGetHit 7; ImageSpaceEffectDepthOfField 7; ImageSpaceEffectTemporalAA 6; ImageSpaceEffectBokehDepthOfField 6; ImageSpaceEffectRadialBlur 6; ImageSpaceEffectHDRCS 6; ImageSpaceEffectUpsampleDynamicResolution 6; ImageSpaceEffectMotionBlur 5; ImageSpaceEffectRainSplash 4.

**24. Frames around the picture.** Pip-Boy, menus for mods, glass of the helmet and its display, noise, a map, V.A.T.S. targets, full-screen colors. And which values of `IMGS` and `IMAD` hold at a moment, which fade one into the other (`ImageSpaceData`).
- Proof: C1: mixing of `ImageSpaceBaseData` for random pairs.
- 40 functions stand alone, such as `ImageSpaceData::ApplyBaseModifier` 0x14284cd30, `ImageSpaceBaseData::Blend` 0x14284c8d0, `ImageSpaceBaseData::WeightedAdd` 0x14284c700, `ImageSpaceEffectNoise::ImageSpaceEffectNoise` 0x1428d50c0, `ImageSpaceEffectHUDGlass::UpdateParams` 0x1428d6e60.
- Longest: `ImageSpaceEffectModMenu::Setup` 1,231 bytes, `BSImagespaceShader::SetupGeometry` 1,003 bytes, `ImageSpaceEffectVatsTarget::Setup` 979 bytes.
- Original files, with rows left: ImageSpaceEffect 18; BSImagespaceShader 16; ImageSpaceTexture 15; ImageSpaceEffectHUDGlass 11; ImageSpaceShaderParam 9; ImageSpaceEffectVatsTarget 9; ImageSpaceData 9; ImageSpaceEffectNoise 9; ImageSpaceEffectModMenu 5; ImageSpaceEffectPipboyScreen 5; ImageSpaceEffectFullScreenColor 5; ImageSpaceEffectMap 5.

**25. The list of 160 shaders for whole pictures.** One class for each shader, whose constructor says which images it reads, how, and how many numbers it has: 130 KB of code, with the function that makes them all, that is one table. Write a row when a pass is ported. Among them are **reflections of the picture itself (`SSLR`)** and **light that goes through skin (`SSSSS`)**, both on by default and without a pass of ours: port these two first.
- Proof: C1: let the game make each object, and read the numbers of images and constants out of it, as `FinishPass::new` checks some now.
- 20 functions stand alone, such as `BSShadowLight::QClipPlanes` 0x1428040e0, `BSImagespaceShaderSSLRPrepass::RestoreTechnique` 0x142805a50, `BSImagespaceShaderSSLRRaytracing::RestoreTechnique` 0x142805b20, `BSImagespaceShaderCopyShadowMapToArray::RestoreTechnique` 0x1428056a0, `BSImagespaceShaderCopyStencil::RestoreTechnique` 0x142805740.
- Longest: `ImageSpaceManager::InitEffects` 22,937 bytes, `BSImagespaceShaderVLSScatterAccum::SetupGeometry` 2,420 bytes, `BSImagespaceShaderVLSSliceScatterRay::SetupGeometry` 2,415 bytes.
- Original files, with rows left: ImageSpaceManager 290.

### G. Bodies and their graphs

26 and 27 need only files. 28 to 32 need the graph of Havok (brief `2-behavior-graph`).

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 26 | **Which animation file is for whom** (`clips`) | 154 | 264 | 48 | f4-animation: `library.rs` | f4_formats::hkx |
| 27 | **How fast an animation walks** (`speeds`) | 66 | 126 | 19 | f4-animation: `speeds.rs` | clips |
| 28 | **A graph that runs for somebody** (`graph-of-actor`) | 111 | 257 | 62 | f4-animation: `character.rs` | 2-behavior-graph |
| 29 | **Graphs put together** (`graph-pieces`) | 92 | 171 | 30 | f4-animation: `character/parts.rs` | graph-of-actor |
| 30 | **Questions to a graph, and graphs in saves** (`graph-questions`) | 110 | 140 | 55 | f4-animation: `character/ask.rs`, `save.rs` | graph-of-actor, V1b |
| 31 | **Who has a graph** (`graph-owners`) | 154 | 272 | 42 | f4-animation: `owner.rs` | graph-of-actor |
| 32 | **Two bodies in one animation, feet and ragdolls** (`actors-in-step`) | 104 | 164 | 36 | f4-animation: `together.rs`, `feet.rs` | graph-owners |

**26. Which animation file is for whom.** `AnimTextData`: for each behavior project, which clips it has, how long they are, which events and movement they have, and lists of idles that change with the weapon. The text files wait for this (DECISIONS.md, M2). Loading and counting users of files needs no port.
- Proof: B: each file read completely. C1: the same clip for a project, a weapon and a name.
- 25 functions stand alone, such as `BSLinearInterpolate` 0x141612f60, `BShkbHkxDB::ProjectDBData::ProjectDBData` 0x1414a61d0, `SubgraphClipData::SubgraphClipData` 0x1416161c0, `AnimationClipDataSingleton::AnimationClipData::GetEventTime` 0x14160e890, `CompareArraysIgnoreOrder` 0x1400335e0.
- Longest: ``anonymous namespace'::ReadBoundAnimDataPlainText` 2,011 bytes, ``anonymous namespace'::ReadBoundAnimDataBinary` 1,879 bytes, `AnimationClipDataSingleton::ReadSubgraphDataHelper` 1,745 bytes.
- Original files, with rows left: BShkbHkxDB 59; AnimationClipDataSingleton 55; BGSAnimationSubGraphDataSingleton 49; AnimationFileManagerSingleton 39; DynamicIdleDataSingleton 32; AnimationFileLookupSingleton 15; AnimationSystemFileLoadUtils 5; BSSubGraphDataTypes 4; BSLoadedBehavior 3; ReadClipGeneratorDataIntoHashBinary 1; ReadClipGeneratorDataIntoHashPlainText 1; GetIndexForLoadedAnimGraph 1.

**27. How fast an animation walks.** For a wanted speed and direction, the speed that the legs have at it, from samples; and where the weapon is and the eye in each stance, for aiming behind cover.
- Proof: C1: the same speed for random requests against the owner's files.
- 11 functions stand alone, such as `AnimationStanceNodeLocationData::Init` 0x1416b1940, `AnimationStanceDataUtils::ConvertTransformData` 0x1416adec0, `AnimationStanceDataUtils::TransformData` 0x1416ae1d0, `AnimationStanceNodeLocationData::GenerateData` 0x1416b11a0, `ArrayPartitionRecursive` 0x1416ec720.
- Longest: `CollectionAnimationSpeedContour::GetGraphSpeedForRequestedSpeedAndDirectionForDirectionContourHelper` 1,606 bytes, ``anonymous namespace'::ComputeSpeedForDirection` 1,079 bytes, `CollectionAnimationSpeedContour::CreateDirectionalMinAndMaxArraysImpl` 1,070 bytes.
- Original files, with rows left: AnimationSpeedInformationConcreteClasses 30; AnimationStanceData 28; AnimationSpeedInformation 27; AnimationStanceDataSingleton 18; AnimationSpeedInformationSingleton 15; AnimationSpeedInformationUtils 2; BSSpeedSampleData 2; AnimationStanceNodeLocationData_NiPoint3_GenerateData 1; AnimationStanceFireLocationData_NiPoint3_Init 1; SaveStringHelper_BSStaticStringT_260 1; CollectionAnimationSpeedContour_GetGraphSpeedForRequestedSpeedAndDirectionForDirectionCont 1.

**28. A graph that runs for somebody.** `BShkbAnimationGraph`: one step of the graph, events in and out, variables, the pose into the bones, movement of the root, feet on the ground, mixing with the ragdoll. What a graph is and does is Havok's; this is how the game drives it.
- **Given out:** Brief `2-behavior-graph` has a part.
- Proof: C1: real graphs run in tests (`notes/2-behavior-start.md`): the same events, variables and pose for hundreds of frames.
- 15 functions stand alone, such as `BShkbAnimationGraph::GetBoneLOD` 0x14161d570, `hkQsTransformf::setMulMulInverse` 0x14164aaf0, `BShkbAnimationGraph::SyncFromTargetImpl` 0x141622190, `BShkbAnimationGraph::ReceiveChannelsImpl` 0x1416215a0, ``anonymous namespace'::GraphPhysicsStepListener::GraphPhysicsStepListener` 0x1416335b0.
- Longest: `BShkbAnimationGraph::LoadImpl` 10,184 bytes, `BShkbAnimationGraph::InitImpl` 8,153 bytes, `BShkbAnimationGraph::SaveImpl` 7,340 bytes.
- Original files, with rows left: BShkbAnimationGraph 216; BSRagdollUtils 33; BShkNonTransformController 4; BShkVisibilityController 3; BShkFloatController 1.

**29. Graphs put together.** A person's graph takes another part in when the weapon changes, without a jump: which part is for which weapon, how the old one ends, and states that other graphs wait for.
- Proof: C1: change parts while a graph runs, and compare states and events.
- 11 functions stand alone, such as ``anonymous namespace'::SymbolMapCollection::SymbolMapCollection` 0x1416f8320, `SharedBehaviorGraphData::SharedBehaviorGraphData` 0x141710800, `BSStateMachineCallbackSingleton::BSStateMachineCallbackSingleton` 0x141710380, `BSBehaviorGraphSwapUtils::IsCharacterInReferencePoseState` 0x1416fccd0, `BSBehaviorGraphSwapUtils::ConvertFromSubGraphIDToHandle` 0x1416fcde0.
- Longest: ``anonymous namespace'::LoadAppropriateDataFunctor::operator()` 2,367 bytes, `BSSubBehaviorGraphSingletonData::OnLoadFinished` 1,493 bytes, ``anonymous namespace'::CopyCachedGlobalTransitionDataIntoCurrent` 1,388 bytes.
- Original files, with rows left: BSBehaviorGraphSwapSingleton 75; BSSubBehaviorGraphSingleton 35; BSUniqueBehaviorServer 22; BSBehaviorGraphSwapUtils 12; BSAnimationSystemUtils 11; BSSubBehaviorUtils 5; BSiStateTaggingListenerSingleton 4; BSStateMachineCallbackSingleton 4; BSiStateTaggingUtils 3.

**30. Questions to a graph, and graphs in saves.** Will this event change a state, how long until an event, is it in a transition. And what of a running graph is in a save: states, weights and times of each node by its name (`CollectSaveInformation`, 8.8 KB), which is a file format and so locked.
- Proof: B: the owner's saves without an unread byte. C1: collect, load into a new graph, and the next frames are the same.
- 15 functions stand alone, such as `BShkbUtils::SyncSceneGraphs` 0x141704940, `BShkbUtils::GetTimeUntilEvent` 0x141705910, ``anonymous namespace'::GetInformationFromTransitionInfoHelper` 0x1417088a0, `ArrayPartitionRecursive` 0x1417091c0, ``anonymous namespace'::GetMachineAndIDFromTransitionInfo` 0x141708c60.
- Longest: `BShkbUtils::CollectSaveInformation` 8,813 bytes, ``anonymous namespace'::GraphInspectionHelper` 4,532 bytes, ``anonymous namespace'::SaveDataRestoreFunctor::operator()` 2,324 bytes.
- Original files, with rows left: BShkbUtils 80; BShkbSaveLoadUtils 30; BShkbGraphInspection 14; BSAnimationGraphVariableCache 13; BSAnimationGraphVisitation 3.

**31. Who has a graph.** Actors, weapons, doors and other things with graphs: send an event, set a variable (57 places outside), wait for loading, several graphs that go together, and names of events. One trait in Rust, or a key into a store.
- Proof: C1 for names and for the order in which several graphs get an event. Most are short.
- 16 functions stand alone, such as `AnimationSystemUtils::GetAnimationTimeForDistance` 0x140801450, `AnimationSystemUtils::GetAnimationTranslation` 0x140800520, `AnimationSystemUtils::GetVelocityFromClipData` 0x140800fc0, `AnimationSystemUtils::GetTranslationFromClipData` 0x140800dc0, `AnimationSystemUtils::GetTimesForClipDataFromEvent` 0x1407fff40.
- Longest: `AnimationSystemUtils::GetDeltaTransform` 1,654 bytes, `AnimationSystemUtils::GetAnimationTimeForDistance` 1,274 bytes, `BSAnimationGraphManager::RegisterChannelsHelper` 1,274 bytes.
- Original files, with rows left: AnimationSystemUtils 86; IAnimationGraphManagerHolder 74; BSAnimationGraphManager 44; AnimationEventLookupSingleton 32; SimpleAnimationGraphManagerHolder 15; WeaponAnimationGraphManagerHolder 11; BGSGamebryoSequenceGeneratorHolderSingleton 8; BSTGlobalEvent_EventSource_AnimationDataSetupEvent_ctor 1; hkArrayBase_BGSGamebryoSequenceTrigger_pushBack 1.

**32. Two bodies in one animation, feet and ragdolls.** Two actors in one scene: who has which part, where each has to stand, when all are ready, and what happens if one leaves. Rays that feet ask for, and a ragdoll that gets its start from a pose.
- **Given out:** Feet: brief `2-pose-tools`.
- Proof: C1: places of two made-up actors for the owner's paired animations. Leaving early: D.
- 7 functions stand alone, such as `bhkPickData::bhkPickData` 0x1408093b0, `BGSSynchronizedAnimationManager::ClearAllSyncAnimData` 0x140812790, ``anonymous namespace'::QueryFootIKGraphVarFunctor::operator()` 0x140809ce0, `SyncData::ContainsEvent` 0x140819940, `IsSyncEvent` 0x140813cc0.
- Longest: `BGSSynchronizedAnimationInstance::CalcDesiredWorldSpacePosition` 3,059 bytes, `ReadSyncAnimDataForSubgraph` 1,953 bytes, `BGSSynchronizedAnimationInstance::AddCharacter` 1,892 bytes.
- Original files, with rows left: BGSSynchronizedAnimationManager 75; BGSFootIkRaycastInterfaceDB 31; BGSRetargetOnDeleteExtraData 30; RagdollSystemUtils 18; BSLimbIKModifierUtility 5; BGSSynchronizedAnimationInstance_AddCharacter 1; BGSSynchronizedAnimationInstance_MoveActors 1; BGSSynchronizedAnimationInstance_CalcDesiredWorldSpacePosition 1; BGSSynchronizedAnimationInstance_PlayerSwitchedBehaviorGraphs 1; ClipTimeVisitor_Visit 1.

### H. Faces

Both at once.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 33 | **Shapes of a face, by name** (`face-files`) | 62 | 128 | 19 | f4-formats: `face`; f4-scene: `head/morphs.rs` | f4_formats::face |
| 34 | **Heads and expressions** (`faces`) | 159 | 217 | 52 | f4-scene: `head/`, `face.rs` | face-files |

**33. Shapes of a face, by name.** Files with shapes of a mouth, an eyelid and a wrinkle, and how much of each is added to a head. Loading and counting users is answered by `Library`.
- **Given out:** Brief `2-heads`.
- Proof: C1: the same corners for random weights. Wrinkles are a change of the texture of directions.
- 10 functions stand alone, such as ``anonymous namespace'::ApplyDifferentialMorph` 0x140682a90, ``anonymous namespace'::ApplyStatisticalMorphToBase` 0x1406827a0, ``anonymous namespace'::ApplyWrinkleWeightsToGeometry` 0x140682f50, ``anonymous namespace'::ApplyStatisticalMorphToGeometry` 0x1406826b0, `BSFaceGenMorphDataHead::GetDynamicMorph` 0x140684010.
- Longest: ``anonymous namespace'::ApplyDifferentialMorph` 1,205 bytes, `BSFaceGenMorphDataHead::LoadMorphWrinkleData` 1,180 bytes, `BSFaceGenModel::LoadModelMesh` 959 bytes.
- Original files, with rows left: BSFaceGenMorphData 42; BSFaceGenDB 40; BSFaceGenBinaryFile 18; BSFaceGenModel 15; BSFaceGenModelMap 7; BSFaceGenMorph 6.

**34. Heads and expressions.** A head from parts, color of skin and hair, and layers of make-up, which is `2-heads`. Then a face that moves: lids, 54 shapes for sounds of speech and emotions, which fade into each other (`BSFaceGenAnimationData`, `BGShkPhonemeController`). **Nobody has this last part yet.** The editor for faces (`PickFaceRegion`, tints of bones) belongs to the menu.
- **Given out:** Brief `2-heads` has heads, `2-ai-faces` the eyes.
- Proof: C1: the 54 weights after each step for a real lip file.
- 24 functions stand alone, such as `BSFaceGenUtils::GenerateMipmapLevels` 0x140689440, `BSFaceGenAnimationData::UpdateBlinking` 0x140668170, ``anonymous namespace'::BlendInLipFile` 0x1406696a0, `FR2MatrixVTC::lengthSqr` 0x140694af0, `TESDataHandler::ForEachFormOfType` 0x140691c20.
- Longest: `BSFaceGenUtils::PickFaceRegion` 3,933 bytes, `BSFaceGenUtils::StartFaceCustomizationGenerationForNPC` 3,752 bytes, `BSFaceGenManager::UpdatePendingCustomizationTextures` 1,687 bytes.
- Original files, with rows left: BSFaceGenUtils 97; BSFaceGenManager 59; BSFaceGenAnimationData 30; BSFaceGenNiNode 21; BGShkPhonemeController 10.

### I. Answered by Rust, `wgpu` or our own loading

Nothing to port: each is one session that reads the functions and marks them, with what answers.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 35 | **Loading in the background** (`background`) | 96 | 259 | 19 | `f4-platform` | Library |
| 36 | **Jobs for files, logs and settings** (`frame-work`) | 98 | 141 | 24 | `f4-platform` | 2-settings |
| 37 | **Textures in parts** (`texture-pool`) | 152 | 259 | 47 | `f4-render` | background |
| 38 | **Direct3D 11** (`device`) | 374 | 521 | 108 | `f4-render` | - |
| 39 | **Microsoft's library for textures** (`texture-tools`) | 184 | 196 | 133 | none | - |
| 40 | **Gamebryo's memory and start** (`old-memory`) | 20 | 29 | 3 | none | - |
| 41 | **A library for PlayStation gamepads** (`dual-shock`) | 34 | 41 | 14 | none | 2-hardware |

**35. Loading in the background.** Each kind of file has a store that counts users, loads on other threads and throws away: `BSResource::EntryDB`, once for each of 16 kinds. Here that is one generic cache, which `f4::view::Library` begins. To keep: what is loaded first, and that a thing appears only when all of its parts are there.
- Proof: `crate std`, or the function of the cache once it can load in the background (brief `2-far-draw`).
- Original files, with rows left: BSFaceGenDB 73; BShkbHkxDB 24; BSStaticTriShapeDB 24; BSMaterialDB 23; BSVisDB 20; BSTextureDB 17; QueuedFiles 16; BSModelDB 15; BSQueuedResourceCollection 14; BSFaceGenManager 12; BSResourceNiBinaryStream 5; BSTextureStreamer 4; AnimationEventLookupSingleton 2; DynamicIdleDataSingleton 1; BSFaceGenModel 1; BSFaceGenUtils 1; BGSSynchronizedAnimationManager 1; AnimationClipDataSingleton 1; AnimationFileManagerSingleton 1; AnimationFileLookupSingleton 1; BShkbUtils 1; BSSubBehaviorGraphSingleton 1; ImageSpaceManager 1.

**36. Jobs for files, logs and settings.** `IOManager` and its queue, the log file, reading `.ini` files, and reloading of changed shaders and textures for developers.
- **Given out:** Settings: brief `2-settings`.
- Proof: Settings by C1 in `2-settings`. The rest is `std` or dropped.
- Original files, with rows left: IOManager 61; BSModelDB 26; BSLog 21; Setting 7; BSResourceReloadManager 5; BSDirectoryMonitor 5; XINISetting 3; XRegSetting 3; BSResourceStreamParser 3; QueuedFiles 2; INISettingCollection_WriteSetting 1; INISettingCollection_ReadSetting 1; INISettingCollection_MainKey 1; BSQueuedResourceCollection 1; RegSettingCollection_ReadSetting 1.

**37. Textures in parts.** `BSTextureStreamer` loads the large levels of a texture only if they are needed and room is left. `BSTextureArray` puts many textures into one, so that one draw can use them. To keep: a budget of memory and what goes first when it is used up, as a card with 4 GB cannot hold all. That is **free** (HANDOFF.md, section 3), so design it by measuring.
- Proof: No comparison with the game. A test that the budget holds, and numbers.
- Original files, with rows left: BSTextureStreamer 132; BSTextureArray 90; BSTextureDB 37.

**38. Direct3D 11.** `wgpu` answers it. Two parts have meaning: the list of images (`RenderTargetManager`: sizes and formats, which our passes already have one by one), and the states for blending, depth and sides (`f4_render::blend`).
- Proof: C1 for the tables of formats and states: read them from the game's memory after `State` is made, and compare with ours.
- Original files, with rows left: BSGraphicsRenderer 276; BSD3DResourceCreator 64; BSShaderResourceManager 64; BSGraphicsRenderTargetManager 63; BSGraphicsRenderer_Resources 26; BSGraphicsState 16; BSGraphicsRenderer_Common 7; BSGraphicsRenderer_StateObjects 5.

**39. Microsoft's library for textures.** `DirectXTex`: packing BC1 to BC7, TGA and WIC files, smaller levels. Three functions of the game reach it: a texture from a loose file, a screenshot, and copying textures for faces. Ours: `f4_formats::texture` reads, and the graphics card unpacks. To find out: faces are packed again when they are made (`CopyTexturesOffline`); we can leave them unpacked.
- Proof: After `2-heads`: `dropped`, with that reason.
- Original files, with rows left: BC6HBC7 42; DirectXTexConvert 23; DirectXTexWIC 17; BC4BC5 15; DirectXTexMipmaps 13; DirectXTexUtil 12; DirectXTexImage 12; DirectXTexDDS 11; DirectXTexTGA 9; DirectXTexD3D11 7; DirectXTexCompress 7; BC 6; DirectXTexMisc 3; DirectX_LoadFromDDSFile 1; DirectX_LoadFromTGAFile 1; DirectX_SaveToTGAMemory 1; DirectX_SaveToTGAFile 1; DirectX_LoadScanline 1; DirectX_StoreScanline 1; DirectX_ConvertScanline 1; DirectX_GenerateMipMaps3D 1; DirectX_Setup3DMips 1; DirectX_D3DXDecodeBC2 1; DirectX_D3DXDecodeBC3 1; DirectX_DecodeBC1 1; DirectX_OptimizeAlpha_0 1; 6 more with 6.

**40. Gamebryo's memory and start.** Allocators, a search path, a message box, and the order in which static data starts.
- Proof: `dropped` when `MemoryManager::RegisterMemoryManager` of `bscore` is, which calls it.
- Original files, with rows left: BSNiAllocator 10; NiStandardAllocator 10; NiSmallObjectAllocator 7; NiMemManager 2.

**41. A library for PlayStation gamepads.** Lies in the file `NiMemoryDefines.cpp` only because the linker put it there: threads that read a DualShock pad by USB, beside `malloc` and `free` of Gamebryo.
- **Given out:** Brief `2-hardware`.
- Proof: `crate gilrs`, or whatever `2-hardware` chooses, together with the rest in `bsdevices`.
- Original files, with rows left: NiMemoryDefines 41.

### J. Probably nobody needs

Wait for an answer of the owner, see section 3.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 42 | **Saving meshes** (`mesh-saving`) | 324 | 622 | 52 | none | - |
| 43 | **Blocks that none of the owner's meshes has** (`other-blocks`) | 308 | 735 | 76 | f4-formats: `nif/old.rs`, if at all | - |
| 44 | **Gamebryo's own collision** (`old-collision`) | 205 | 253 | 154 | none | - |

**42. Saving meshes.** `SaveBinary` and `RegisterStreamables` of each class, and the half of `NiStream` and `BSStream` that writes.
- Proof: See section 3.
- Original files, with rows left: NiStream 17; BSLightingShaderMaterial 9; NiObject 6; BSStream 5; NiExtraData 4; BSSkinInstance 4; NiAdditionalGeometryData 4; BSAnimNote 4; BSReference 4; BSShaderTextureSet 4; BSPackedCombinedGeomDataExtra 4; BSGeometrySegmentData 3; NiColor 3; NiSkinPartition 3; NiTriStripsData 3; NiBlendInterpolator 3; BSInvMarker 3; NiObjectNET 2; NiNode 2; NiAVObject 2; NiTimeController 2; NiSwitchNode 2; NiPointLight 2; NiStringExtraData 2; BSPositionData 2; NiProperty 2; 279 more with 521.

**43. Blocks that none of the owner's meshes has.** 85 classes of Gamebryo, such as `NiTriShape` and `NiSkinInstance` of Oblivion to Skyrim, B-splines, and fields for particles.
- Proof: See section 3.
- Original files, with rows left: NiQuaternionInterpolator 22; NiBSplineColorInterpolator 20; NiBSplineFloatInterpolator 19; NiBSplinePoint3Interpolator 19; BSTreadTransfInterpolator 19; NiBSplineTransformInterpolator 18; NiPathController 15; BSPSysArrayEmitter 15; NiBlendQuaternionInterpolator 14; NiMeshPSysData 13; BSStripPSysData 13; NiBSplineCompColorInterpolator 12; BSPSysHavokUpdateModifier 12; NiMeshParticleSystem 12; NiSkinData 11; NiBSplineCompFloatInterpolator 11; NiBSplineCompPoint3Interpolator 11; NiBSplineCompTransformInterpolator 11; NiFloatsExtraDataPoint3Controller 11; NiBSplineInterpolator 11; NiPSysMeshUpdateModifier 11; BSMultiBoundCapsule 11; NiSkinInstance 10; NiParticleMeshes 10; NiFloatExtraDataController 10; NiFloatsExtraDataController 10; 64 more with 384.

**44. Gamebryo's own collision.** Boxes, balls, capsules and trees of boxes, each against each. Havok does this for the game.
- Proof: See section 3.
- Original files, with rows left: NiTriIntersect 42; NiCollisionData 26; NiBoxBV 21; NiHalfSpaceBV 18; NiUnionBV 18; NiCapsuleBV 16; NiSphereBV 15; NiOBBNode 14; NiOBBLeaf 11; NiCollisionUtils 8; NiBoundingVolume 7; NiIntersector 7; NiOBBRoot 5; NiDistSegBox 5; NiOBBox 5; NiCollisionSDM 3; NiBox 3; NiBoxCapsuleIntersector 3; NiCapsuleTriIntersector 3; NiSphereTriIntersector 3; NiBoxSphereIntersector 2; NiCapsuleCapsuleIntersector 2; NiCapsuleSphereIntersector 2; NiSphere 2; NiSegment 2; NiDistPntBox 1; 9 more with 9.


## 5. Rules for the ledger

Every rule looks at the machine code, together with the real name from the program database. A name alone never closes a row. A function of which not all bytes could be read as instructions (a table of a `switch` in between) is never taken. What a register holds (zero, the object itself, a number, a table) is followed along all ways through the function, and counts only where all ways agree.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| delete | `generated` | 851 | "Deleting destructors": call destructors, free memory, count down references, write tables and zeros into the object, or set the pointer to a singleton to nothing. Nothing else |
| destroy | `generated` | 319 | Destructors with the same conditions. Containers may also mark entries as empty, and arenas write back the size of a page |
| exit | `generated` | 208 | What start-up code hands to `atexit`, with the same conditions; globals may be set to zero. And what takes one setting out of its collection, as an earlier rule does for 7,432 others |
| start | `generated` | 456 | Start-up code, from the linker's own table, that only makes an empty list, a lock, a name or the description of a class (`NiRTTI`) |
| type | `generated` | 292 | `GetRTTI`: two instructions that give the address of that description. Here it is a variant of an enum |
| create | `generated` | 315 | `CreateObject` and `Create`: allocate, then call one constructor and write zeros, or only jump to such a function. Who stores a number that is not zero stays open, as it may be a default |
| container | `generated` | 1,284 | Members of arrays, hash tables, trees, queues, arenas and smart pointers that add, remove, look up, copy, grow or clear. Without functions given by the caller, without storing any number that is not zero, and calling nothing but the like |
| copy | `merged` | 643 | From the same line of the original source (or, without a line, the same member of the same template) as another open function, with the same instructions, registers, numbers and data, as deep as calls go. Allowed to differ: tables of virtual functions, static data with the same name, and a call to the method with the same name of another class, which keeps its own row |
| unused | `dropped` | 444 | See section 3 |

A row that is `merged` names one that is still `todo`. Whoever ports that one ports all its copies. The script `merged.py` of the private repository compared all 643 pairs: the same instructions in each.

**What stays `todo` although it looks the same:** destructors that tell others (`BSLight`, `BSPrecomputedVisibility`), give back buffers of the graphics card or cancel loading; start-up code that registers a name of a file format (`registerBShkbAnimationGraphLoadScrapper`, `hkClass`); every walk with a function of the caller; `CreateClone`, `CopyMembers` and `LinkObject`, which say what belongs to a class.

### How the rules were checked

For each rule 50 random rows were drawn and read: all calls, all data that is touched and every write to memory, and for copies each difference to the other function. Then another 50 were drawn from what the final rule covers. **In the final samples, all 450 rows were right.**

Before the first sample, drafts of the rules were read against what they left out, and repaired: a count that goes down was taken for a release only if the object is then deleted, and `rep ret` is no copy of memory. What the first samples showed:

| Rule | Found | Repaired by |
|---|---|---|
| container | No row was wrong. But a number can also come by way of a register, which the rule did not see | Registers that hold a number are followed too. Two rows fewer |
| destroy | No row was wrong. Two counted something down that was not plainly a user of an object (0x140678780, 0x1427b40c0) | Read: both delete it at zero. All rows of all rules were then checked for a count without such a test: there is none |
| the others | None | |

**Limits.** "The same line" relies on the lines in the decompilation. `delete`, `destroy` and `create` say nothing about the destructors and constructors that they call: those have rows of their own. That nothing calls a function (`unused`) was looked up in the executable of version 1.10.163; a plugin of F4SE could still do it.

### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rule was final.

**delete**, 851 rows

- first: 14002dee0 140039800 14067d620 14067d800 14067fbe0 140684bc0 1414aacd0 14164bba0 1416b0230 1416f2160 1416f9c40 141bc18e0 141bc9c10 141bcf6c0 141bd1560 141bd22b0 141bd3ff0 141bf2e40 141c10800 141c3c7f0 141c4a660 141c6d060 141c6dfb0 141c71bb0 141c88370 141c9f390 141ca6410 141cb3a64 141cb3c90 141ccb4b0 141ce4a90 141ce4d90 1427b4500 1427fdea0 1427fe320 1427fe920 1427ff1c0 1427ff830 142800850 142800910 142801630 142817040 14282f8a0 142838680 142875fa0 1428783f0 14287c690 1428829b0 1428bcca0 1428c9d00
- final: 14067d750 14067fb80 1407ff650 140822b60 14163bc50 14163bf90 1416fd250 141735810 141b3f2f0 141b40520 141b95610 141b99f60 141b99fd0 141ba56c0 141bc49b0 141bd22b0 141bd52e0 141bee290 141c195b0 141c38490 141c3cce0 141c42580 141c5ce90 141c5e850 141c636c0 141c679d0 141c6d810 141c726d0 141c88430 141c9a050 141caea40 141cc2df0 141cf6e60 141cfcfc0 141cfd490 141cff460 141d4d630 1427fdfc0 1427fe5c0 1427fee00 1427ff770 1427ff7d0 1428003d0 142800fd0 1428011b0 142801450 142832a80 1428389a0 1428cd1d0 1428cfbf0

**destroy**, 319 rows

- first: 14002d870 1400301a0 140039000 1406670f0 14066c580 14066fe60 140817690 14160c310 1416163a0 141616400 141616cf0 141634b10 141635090 141638b60 1416ea290 1416ebae0 1416ef4f0 1416f1cc0 141713b50 141713cf0 141718eb0 141b9fcd0 141baec60 141bca470 141bd30b0 141c27c80 141c35150 141c4a220 141c91ef0 141c95d50 141ca4d80 141cbdfe0 141ccb180 141cd0210 141ce1f70 141cf08a0 141cf9550 141d01850 141d094f0 141d3aed0 141d48890 1427acfe0 1427b3d50 14280c4a0 142828260 14282abf0 142830f50 142840490 142893a80 1428d91c0
- final: 1400391f0 14066c580 140678780 140686d70 1414aa130 14160c0b0 141635330 141637030 1416370d0 141637240 141637550 1416379b0 141637e20 141638450 1416ea350 141713cf0 141719090 141b40310 141b96670 141bb0ca0 141bfbc90 141c2a070 141c2c9d0 141c56b00 141c5e800 141c642b0 141c64950 141c874b0 141c91ef0 141ca5f20 141ca7c70 141cbdf20 141ccb180 141cd0180 141ce87c0 141cf08a0 141d018d0 141d02f40 1427ad340 1427b3f20 1427b40c0 1427d3af0 1427d84a0 14280c3e0 142816a60 1428285e0 1428345d0 14287cdf0 142893b40 1428cd910

**exit**, 208 rows

- first: 142b52590 142b525d0 142b52600 142b52610 142b52620 142bb74d0 142bc29a0 142bc2bb0 142bfbf20 142bfc0c0 142bfc7d0 142bfc7f0 142bfc8a0 142bfc9c0 142bfdfd0 142bfe090 142bfe100 142bfe4e0 142bfe5e0 142bfebb0 142bff6d0 142bff740 142c08a10 142c08a80 142c08b20 142c08bc0 142c08df0 142c08e10 142c08ee0 142c09010 142c09150 142c09a20 142c09c80 142c09ce0 142c09e10 142c0a230 142c0a470 142c0b0d0 142c0b150 142c0b1d0 142c0b460 142c0b4b0 142c0b6d0 142c0b880 142c0b930 142c0b970 142c0b9b0 142c0ba90 142c0bb30 142c0bb80
- final: 142b52610 142b52620 142b52640 142bb7430 142bc2830 142bc2920 142bfc0c0 142bfc450 142bfc480 142bfc490 142bfc4c0 142bfc530 142bfc5a0 142bfc7e0 142bfdfd0 142bfdfe0 142bfe060 142bfe100 142bfe560 142bfe5e0 142bfe700 142bfec40 142bfec50 142bff510 142bff6d0 142bff7a0 142c08a10 142c08a80 142c08b70 142c08e80 142c094a0 142c094e0 142c09560 142c099a0 142c09ca0 142c09d20 142c09fd0 142c0a470 142c0b090 142c0b290 142c0b2d0 142c0b360 142c0b670 142c0b730 142c0b770 142c0b810 142c0b970 142c0ba30 142c0baa0 142c0bb30

**start**, 456 rows

- first: 1429a2340 1429a23d0 142a51ab0 142a53a90 142a53ab0 142a540b0 142a6cb20 142ae0be0 142ae0e30 142aeea10 142aeed30 142aefdc0 142aefe70 142aeff20 142aeffe0 142af0440 142af08c0 142af1590 142af1d50 142af1d70 142af1e40 142af2790 142af2c00 142af2d50 142af2f10 142af2ff0 142af3470 142af37f0 142af39b0 142af40e0 142af4640 142af4840 142af4940 142af4bf0 142af4d80 142af5910 142af5940 142af6de0 142b49920 142b4adb0 142b4ae00 142b4bca0 142b4bcd0 142b4bd70 142b4bda0 142b4c5a0 142b4c9e0 142b4e330 142b4f690 142b51400
- final: 142a53830 142a53ab0 142a54110 142a6c450 142ae07d0 142ae0a30 142aeed40 142aef190 142aef250 142aef330 142aef3b0 142aef510 142aefe30 142af0050 142af0130 142af0360 142af09b0 142af14a0 142af15b0 142af1610 142af1ad0 142af1b60 142af1cd0 142af1d50 142af22d0 142af2790 142af2b90 142af2ea0 142af3320 142af3b70 142af3cc0 142af4070 142af4660 142af48a0 142af4a60 142af4d60 142af5840 142af5a80 142af6740 142b4ade0 142b4b2d0 142b4c9f0 142b4cb10 142b4e330 142b4f950 142b4fb60 142b4fbe0 142b4fc00 142b50040 142b51470

**type**, 292 rows

- first: 140669cf0 140684f60 141ba3490 141ba5790 141ba7160 141ba82a0 141bc4050 141bd1260 141bd2380 141bd3a10 141bd7d90 141bd8300 141c11180 141c34740 141c351c0 141c3a260 141c3bd00 141c3cd60 141c3d1c0 141c42670 141c43310 141c43fb0 141c48bf0 141c558e0 141c62c80 141c64de0 141c67a30 141c6c6c0 141c709c0 141c71fd0 141c7acf0 141c7bab0 141c7fc60 141cc0a20 141cc2e70 141ccb000 141cd26c0 141cd7520 141cd83d0 141ce19f0 141cfccc0 141d02210 1427d0140 1427d4ce0 14282f9e0 14288bb50 1428bee50 1428c6b00 1428c7b00 142977ae0
- final: 141ba4a90 141ba7160 141baac20 141bb73d0 141bcfab0 141bd05a0 141c1a150 141c25d00 141c26160 141c26c60 141c2bc50 141c2cf60 141c31930 141c334a0 141c3a9d0 141c43310 141c44590 141c47c70 141c483e0 141c56110 141c5cf30 141c681f0 141c6d0c0 141c6ef40 141c73f30 141c74a30 141c74de0 141c75190 141c77f80 141c7acf0 141c80800 141caaa00 141cc0790 141cc2e70 141cc99f0 141cd5880 141cd7520 141ce5ba0 141cf9870 141d02e10 1427d3c90 142817800 142832580 142832af0 142838d60 14287c700 142889350 14289a640 1428c4e90 1428dcc10

**create**, 315 rows

- first: 1416acc40 141bab3d0 141bcab50 141bcdf40 141bcf470 141bcfc10 141c0c860 141c24760 141c258e0 141c25bf0 141c2bbe0 141c2f2d0 141c33420 141c3cca0 141c44410 141c45570 141c46330 141c465e0 141c47c00 141c480d0 141c482c0 141c5aeb0 141c60e60 141c67d60 141c68610 141c6d3d0 141c700a0 141c70ce0 141c73810 141c73c40 141c74420 141c78c30 141c79a40 141c7e110 141caa950 141cae2c0 141cbbc30 141cc08a0 141cd79a0 141cf9230 141cfbc30 141cfcbe0 141cfd780 141d02c40 142825610 14282a660 14282acd0 14287c120 1428c5110 1428c6a20
- final: 141bccdf0 141bcf470 141bd1460 141bd8a10 141c1e750 141c20c00 141c33750 141c38460 141c38af0 141c395f0 141c39ea0 141c3a940 141c3b450 141c3c6f0 141c44840 141c480d0 141c489b0 141c57610 141c582f0 141c61980 141c6b380 141c6d730 141c6eec0 141c71610 141c71b90 141c71d70 141c71f40 141c726b0 141c73810 141c747d0 141c74d50 141c77f00 141c79a40 141c7d530 141cadf30 141cae2c0 141cc0970 141cc7a60 141cfcfb0 141cfd9a0 141cfde40 141cfe420 141cffdc0 141d01030 141d02d00 1428272e0 1428324f0 1428bd3d0 1428c52b0 1428c6840

**container**, 1,284 rows

- first: 14002e5c0 14002f900 140036a00 140036a90 140039980 14003a330 14003a580 14003ada0 140687510 1414ab9d0 1414af510 141609e40 141614740 141615310 141619610 14163ffd0 141643a10 141644530 1416458d0 1416461c0 141646f80 1416471c0 141648ca0 1416b09f0 1416eb080 1416fc760 14170dfa0 1417171b0 141735cf0 141bc2180 141bc2270 141bdf4b0 141c8ca30 141ca5860 141cb1660 141cb8210 141cbe850 141cc1220 141cdcb90 141cf6d60 141d20310 141d2f7c0 141d2fab0 1427b5e70 1427d93e0 14280d3e0 142814460 142840d60 142861a00 142894930
- final: 1400382a0 14003a230 140667bb0 1406817f0 14081abd0 14081bb30 141619650 14162df40 14162faf0 141631b90 14163a980 14163db80 14163e1f0 14163e490 14163f1f0 141643e10 1416471c0 14164c4f0 1416ae830 1416ecbf0 141711830 141717630 14171ae10 141b96ea0 141ba6040 141bb4f60 141bb51a0 141bbe180 141bbf0e0 141bc2270 141c10e40 141c8c020 141ca6970 141cb13e0 141cbea50 141cbeaf0 141ce5000 141d34b10 141d4bd70 141d4c060 141d4c920 1427b5920 1427b5ba0 14280ae00 142817f50 142824880 14284baa0 142870410 1428942c0 142894930

**copy**, 643 rows

- first: 14002f4c0 140037f20 140670800 140672500 1406737d0 140673de0 140804cb0 140821e10 1414a8100 1414a85e0 1414ac970 1414ad7b0 141614000 1416fcf70 1417181b0 14171a340 14171aff0 141721930 141bb5e40 141bb5f00 141bbda90 141c3bd60 141c5be70 141c8aa80 141c8ce40 141c98c00 141c9b030 141c9da50 141ca6a30 141cab350 141cbda30 141d1e880 141d37e20 141d3ead0 141d48860 141d4ebb0 141d540c0 1427b7380 1427b9b20 1427d7860 142814230 142823110 142823cd0 142839500 14283a6a0 1428479d0 14284b540 14286f520 142892810 1428bcc70
- final: 140671a80 140672e90 140677e80 1407ff2b0 14081f4c0 14081ffd0 1416185a0 141648210 14164b210 1416aac10 1416b0c50 1416e9830 1416ecc90 1416ed060 1416f8640 141718b30 141bb5f00 141bbdc70 141c3ba50 141c5c4e0 141c90970 141c98cb0 141c9a4f0 141c9f8d0 141ca05f0 141ca0600 141ca0620 141ca06d0 141ca1330 141ca6d30 141cd6ae0 141ce7770 141d1e720 141d38800 141d3ea70 141d4ea30 141d4ebb0 1427b8e00 1428233e0 14282b4c0 14282b530 142833870 1428393e0 142839440 14283eae0 142857d90 1428852c0 142892990 1428a27d0 1428b9e30

**unused**, 444 rows

- first: 141b964e0 141b9c3d0 141baaf30 141bac250 141bae950 141bb0bb0 141bca970 141bd41e0 141bd5e00 141bdb0a0 141c1d3f0 141c38790 141c39e90 141c3b440 141c3d4a0 141c3f990 141c47440 141c49d80 141c58cc0 141c71250 141c71600 141c724c0 141c7af80 141c7fe60 141c80930 141cabb20 141cadd70 141ccb670 141cf8f80 141cfc030 1427d41c0 142801fe0 142802130 142802330 1428025b0 142802830 142802c50 142802c60 1428030d0 1428031f0 1428033c0 142803420 142803700 142803710 142803720 142803730 1428038d0 1428039e0 1428431c0 1428c4920
- final: 141bab180 141bae950 141bb5630 141bc6df0 141bd1440 141bd2ea0 141c1dd90 141c29f70 141c2bd10 141c2c9c0 141c2d7e0 141c2e680 141c38dd0 141c3e3e0 141c3fe50 141c46570 141c4a840 141c55b80 141c5c940 141c60760 141c6cc00 141c6dbd0 141c703b0 141c71250 141c73630 141c7af80 141c7f6d0 141caaa70 141cc2c00 141cfd730 141cfeba0 141cff680 141d02c30 1427d39a0 142802010 1428021f0 142802490 1428027e0 142802b80 142802e90 142803010 1428033f0 142803510 142803a10 142803a80 1428431c0 1428c5100 1428c6310 1428c7dd0 1428c8ff0

### For `DECISIONS.md`

> **Bulk rules for the engine below the game (4,812 rows).** As for the AI: instances of one template from the same source line are `merged` if their machine code is the same, and destructors that only free memory, start-up code that only makes empty things, factories and plain members of containers are `generated`. So is `GetRTTI`. New is `dropped` for virtual functions that nothing calls, here `IsEqual` and `GetImagespaceFXMacros`: every call through the same place in a table was looked up in the whole executable.

## Records

- **Marked** with `cargo xtask mark -`, from a list with 171 lines: one `generated` with 3,725 addresses, two `dropped` with 289 and 155, and `merged <address> <copies>...` for 168 functions. The ledgers have the result, row by row.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`.
- **Tools**, in `tools/reading` on the branch `claude/2-map-engine` of the private repository: `mapdb.py` (names, lines, instructions), `bulk.py` (the rules, for any ledgers), `sample.py` (draws a sample to read), `cut_engine.py` (which slice a row belongs to). The first three should serve the other maps as they are.

## Not tested, and open

- No function of the executable was called, and `f4 view` was not run. What is missing in the picture follows from the code, the settings and PROGRESS.md.
- The numbers "real" and "left" follow from rules, not from reading. About 900 rows were read for the samples, and few others.
- Calls through tables are missing from "calls" and "is called by".
- That no mesh of the owner has the 85 classes of slice 43 follows from `f4_formats::nif`, which reads all of them and does not know these classes. The meshes were not read again.
- Several running tasks have parts of these slices. Their branches that were not in `main` were not looked at in detail, only their briefs.

Questions for whoever plans:

1. **May the console function that writes `TestSave.nif` go?** With it, 622 rows can be closed at once.
2. **Should meshes with blocks of older games be read?** It decides over 735 rows, and 253 more.
3. **Beams of light through fog:** leave them out, as HANDOFF.md says of the library, or write a pass of our own?
4. **Who owns the order of a frame?** Slice 19 changes what `2-far-draw`, `2-view-visibility` and `2-view-animations` also touch in `crates/f4/src/view`. Give it out when those are merged.

## Slices that should follow

22, 23, 12, 17 and 1, in any order.
