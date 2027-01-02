# 2-map-havok: a map of Havok, before anybody ports it

Nothing was ported, and there is no new dependency. The nine ledgers had 20,655 open rows. This note says what they are, cuts what is left into 30 slices, and has the rules by which 14,126 rows were closed.

| Ledger | Open before | `dropped` | `generated` | `merged` | Open now |
|---|---:|---:|---:|---:|---:|
| `Havok-behavior` | 6,390 | 4,320 | 543 | 7 | 1,520 |
| `Havok-common` | 4,657 | 3,426 | 121 | 0 | 1,110 |
| `Havok-physics` | 3,822 | 1,641 | 359 | 54 | 1,768 |
| `Havok-cloth` | 1,571 | 956 | 175 | 0 | 440 |
| `Havok-geometry` | 823 | 658 | 42 | 0 | 123 |
| `Havok-animation` | 884 | 528 | 65 | 0 | 291 |
| `bshavok` | 1,587 | 363 | 187 | 54 | 983 |
| `shared-havok` | 503 | 183 | 55 | 3 | 262 |
| `shared-nvflex` | 418 | 368 | 18 | 0 | 32 |
| **All** | 20,655 | 12,443 | 1,565 | 118 | 6,529 |

**The 6,529 that are left are about 4,200 functions with work to do**, 999 of a few bytes, and 1,346 that describe a class or that no rule could prove. 33 rows that a rule would have closed were left alone, as `2-shapes` and `2-animations` close them in another way.

All numbers here are from before `2-animations` was merged. It ported 54 rows more, nearly all of slice 23, and the ledger has 6,475 open rows with it.

What matters most for the plan:

- **60 % of the open rows are not used by the game.** They were found by following every call, address and table in the executable from the rest of the game (section 5). Nothing outside Havok reaches them, or only by way of a class that no file has.
- **Havok's scripts never run.** The state of its Lua is made by one function, `hkbCharacter::initializeLua` (0x14198c940), which nothing reaches. Every script call then returns at once (`hkbLuaBase::LuaOptions::isValid`, 0x1419f8330). That closes a whole language with compiler: 2,219 rows.
- **The game does not use `hkbWorld`.** No object of it is ever made. Bethesda's `BShkbAnimationGraph` steps each graph by itself, so the slices for graphs need no world of characters.
- **Of 30 kinds of operators on cloth, the files have seven.** Of shapes they have eight, and the game makes a few more itself: triangles, ground and masks. Vehicles, the Visual Debugger, planar solids (CSG), destruction, and quantized and predictive compression of animations are unreachable.
- **Shapes made of foreign meshes (`hknpExternMeshShape`) exist only in a debug snapshot.** `f4_physics` needs no such shape.
- **The solver never sorts bodies into a grid** (`hknpGridSpaceSplitter` has no caller): the world uses one cell or the dynamic splitter.
- `bshavok` has to be ported nearly whole: 983 rows are left, and `game-ai` calls it most.


## 1. Groups

Columns: **open** rows before this task; **marked** by it; **made** are left, but come from the compiler or describe a class; **small** have at most 24 bytes of code; **real** have work to do. Open = marked + made + small + real.

| Group | Slices | Open | Marked | Made | Small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---|---|
| Shapes and questions | 1, 2, 3, 4, 5 | 2,368 | 1,558 | 68 | 131 | 611 | Havok's own library; Files and descriptions; Bodies that move; The game's side of physics; `game-ai` | `shared-misc`; `shared-tesforms`; `game-ai`; The game's side of physics; Bodies that move |
| Bodies that move | 8, 9, 10, 11, 12, 13 | 1,853 | 755 | 72 | 200 | 826 | Havok's own library; Shapes and questions; The game's side of physics; `shared-tesforms`; `game-ai` | The game's side of physics; Ragdolls; Somebody who walks; `game-ai`; `shared-tesforms` |
| The game's side of physics | 6, 7, 14, 15, 16 | 1,257 | 534 | 105 | 113 | 505 | Bodies that move; `gamebryo-corelibs`; Shapes and questions; `shared-tesforms`; Havok's own library | `game-ai`; `shared-tesforms`; `shared-misc`; Somebody who walks; `game-misc` |
| Somebody who walks | 17, 18 | 626 | 230 | 48 | 79 | 269 | The game's side of physics; Bodies that move; Havok's own library; Shapes and questions; `shared-camera` | `game-ai`; The game's side of physics; `shared-tesforms`; `game-misc`; Ragdolls |
| Behavior graphs | 19, 20, 21, 22, 24 | 2,274 | 1,210 | 135 | 133 | 796 | Havok's own library; Poses and animations; `bsanimation`; Files and descriptions; Ragdolls | `bsanimation`; Ragdolls; `game-ai`; `shared-animation` |
| Poses and animations | 23 | 626 | 407 | 8 | 49 | 162 | Havok's own library | Behavior graphs; Ragdolls; `bsanimation`; Cloth; The game's side of physics |
| Ragdolls | 25 | 390 | 143 | 27 | 39 | 181 | Bodies that move; Havok's own library; Behavior graphs; Poses and animations; The game's side of physics | `game-ai`; The game's side of physics; `bsanimation`; Behavior graphs; `shared-tesforms` |
| Cloth | 26, 27, 28 | 1,112 | 697 | 28 | 75 | 312 | Havok's own library; `gamebryo-corelibs`; `bsgraphics`; `shared-misc`; `game-ai` | The game's side of physics; `game-ai`; Bodies that move; `shared-facegen`; `shared-tesforms` |
| Files and descriptions | 29 | 5,465 | 4,357 | 746 | 113 | 249 | Havok's own library | `bsanimation`; Shapes and questions; The game's side of physics; Behavior graphs; Ragdolls |
| Havok's own library | 30 | 1,392 | 990 | 72 | 67 | 263 | Shapes and questions; Havok's tools; The game's side of physics; Bodies that move | Behavior graphs; Bodies that move; Files and descriptions; Shapes and questions; `bsanimation` |
| Havok's scripts | 30 | 2,221 | 2,219 | 2 | 0 | 0 | nothing | nothing |
| Havok's tools | 30 | 653 | 640 | 9 | 0 | 4 | Bodies that move | Havok's own library; Cloth; Behavior graphs |
| Debris with NvFlex | 30 | 418 | 386 | 26 | 0 | 6 | `shared-tesforms` | `facegen`; `shared-tesforms`; `shared-facegen`; `game-interface`; `bsgraphics` |
| **All** | 1 to 30 | 20,655 | 14,126 | 1,346 | 999 | 4,184 | | |

Calls are direct ones in the machine code to and from rows that are left. Calls through tables of virtual functions are not seen. Names in code marks are ledgers. `jsoncpp` and `facegen` appear at NvFlex only because the linker kept one copy of a function of the C++ library there.

What each is for:

- **Shapes and questions.** What a thing looks like to physics, and rays and the like against it.
- **Bodies that move.** Falling, touching, pushing, hanging on a joint, coming to rest.
- **The game's side of physics.** Bethesda's `bhk` classes: they tie bodies to the scene and to cells, and add belts, traps and layers.
- **Somebody who walks.** Actors are no ordinary bodies: they climb stairs, do not tip over, and have states such as swimming.
- **Behavior graphs.** Which animation plays when, and how one goes over into the next. About a third of the classes are Bethesda's own (`BS...`).
- **Poses and animations.** Bones, and changing where they are.
- **Ragdolls.** Bodies for limbs, and the way between them and the pose.
- **Cloth.** Hair, coats, flags.
- **Files and descriptions.** Havok describes each of its classes to itself to load and save them. `f4_formats::hkx` has that.
- **Havok's own library.** Arrays, texts, files, threads, memory: its own standard library.
- **Havok's scripts.** Lua inside of behavior graphs, with compiler and debugger. Never runs.
- **Havok's tools.** The Visual Debugger, statistics, tracking of memory.
- **Debris with NvFlex.** Small pieces that Nvidia's library moves.

### How rows were sorted

A row belongs to the slice of its original file: the file in which its line is, if that is in the folder of its ledger, and otherwise the file that uses it. A list of patterns over paths does the rest, the first that fits counts. All 20,655 rows are in exactly one slice or closed group.

### What the game calls

Outside of these ledgers, few functions of Havok are called directly: `hkbBehaviorGraph` and `hkbStateMachine` (by `bsanimation`), `hknpWorld`, the shapes, and the collectors of questions. Actors, cells and effects go through `bshavok`.
What else is used gets in through tables: the loader makes an object of the class that a file names.


## 2. What is done already

Nothing here was marked. Each has to be looked at by whoever closes it.

| Rows | Ours | The test that would have to name it |
|---|---|---|
| 359 start-up functions `init_...Class` and `..._Members` that describe a class which `f4_formats::hkx` knows | `f4_formats::hkx::Class::all` | `crates/f4-oracle/tests/hkx.rs::classes_are_as_the_game_describes_them` compares name, parent, size, signature and members of each |
| `hkSerializeUtil::load` 0x141500810, `loadOnHeap` 0x141500d60 0x141501130, `detectFormat` 0x141501850, `loadPackfile` 0x141502580, `hkLoader::load` (8), `hkPackfileHeader::readPredicates` 0x1417f4c60 | `f4_formats::hkx::Packfile::read` | `hkx.rs::the_game_reads_the_same_files`. `detectFormat` only finds other formats, which ours refuses |
| `hkClass`, `hkClassMember`, `hkClassEnum`, `hkClassMemberAccessor`, the registries of classes and types | `f4_formats::hkx::Object::get` and the table behind it | `hkx.rs::the_game_reads_the_same_files` covers lookup by name. Writing and comparing signatures is not needed |
| `hkbClipGeneratorUtils::convertTrackPoseToBonePose` 0x1419ac9f0 | `f4_animation::animation::Animation::pose` | `animations.rs::tracks_move_the_same_bones` (`2-animations` asks for this mark) |
| `hkbClipGeneratorUtils::generateWeightedFloatSlots` 0x1419acdf0 | `f4_animation::animation::Animation::slots` | `animations.rs::tracks_change_the_same_numbers` (the same) |
| `hkbGeneratorOutputUtils::blendPose` 0x14188bcf0, `blendAdditivePose` 0x14188bfe0 | `f4_animation::pose::Pose::apply` | `animations.rs::poses_are_mixed_the_same_way` compares `hkaSkeletonUtils` (0x141885e10 and 0x141886090), not these two. Compare them before marking |
| `bhkCollisionFilter::IsCollisionEnabled` 0x141d88e60 | `f4_physics::layers::Layers::collide` | `havok/filters.rs::filters_decide_as_in_the_game` (`2-shapes` asks for this mark, and for 0x141d8b950, which `main` has as `dropped` already) |
| `hknpBSShapeCodec::decode` 0x141dd76e0 | `f4_scene::collision::shape` | Rays and sweeps of `2-shapes` meet the same surfaces. No test calls it alone |
| `bhkStream::LoadBinary` 0x141dba610 0x141dbaa10 | `f4_formats::nif::object::HavokSystem`, then `hkx::Packfile::read` | `hkx.rs::the_game_reads_the_same_collision` |
| Loading of `BSConnectPoint`, `bhkNPCollisionObject`, `BSClothExtraData` | `f4_formats::nif` | Closed by M2 already; what is left there is what the game does with them |
| `hkVector4f`, `hkMatrix3f`, `hkMatrix4f`, `hkQuaternionf`, `hkTransformf`, `hkQsTransformf`, `hkRotationf` (72) | `glam`, `f4_core::maths` | None. `crate glam` needs no test, but three approximations need a look: `hkQuaternionf::setSlerp`, `getAngleSr` and `hkMatrix3f::diagonalizeSymmetricApproximation` |
| Trees and distances in slices 1 to 3 (about 340 rows, by `2-shapes`) | `f4_physics::tree`, `distance`, `cast` | `havok/shapes.rs`, as the note of `2-shapes` says |

`f4_physics::character` and the rest of the trait `Physics` are boundaries without an engine: no row is done by them.


## 3. What nobody needs

Marked `dropped`. Each row has its reason in the ledger, so that a group can be opened again by searching for it.

| Reason in the ledger | Rows | What it is | Why all callers are gone or answered |
|---|---:|---|---|
| only functions that nothing reaches refer to it | 5,926 | Code that the linker kept: inlined elsewhere, or used by such code | No way leads there from the rest of the game, the start-up code or a table. DECISIONS.md already drops what nothing refers to; this goes on from there |
| works on a class of Havok that no file of the game has and that the game never makes | 3,990 | 592 registered classes of which no object can exist, such as `hkbParametricMotionGenerator`, `hkaQuantizedAnimation` and 23 kinds of operators on cloth | Only the table of all classes leads there. HANDOFF.md, M6.1, leaves these classes out of scope |
| scripts of Havok never run: nothing in the executable makes their Lua state | 998 | Havok Script | `hkbCharacter::deactivateInternal` still calls it, and gets nothing |
| reads or writes Havok's other file formats, which no file of the game has | 738 | Binary and XML tagfiles, XML packfiles, files of older versions | All 17,510 files and 278,098 blocks of the owner are packfiles of this version (`notes/1-hkx.md`), and `f4_formats::hkx` refuses others |
| the global allocator of Rust takes its place | 193 | `bhkMemorySystem`, `bhkThreadMemorySource`, pools and stacks of Havok | As for the heaps of `bscore` |
| messages, timers and checks for developers | 116 | Warnings, `hkMonitorStream`, lines drawn for debugging, `hknpThreadSafetyCheck`, `bhkVisualDebugger` (empty functions) | They change nothing. The checks for threads are what the borrow checker does |
| only a console command uses it, which saves a world for Havok's own tools | 56 | `bhkWorld::SaveSnapshot` | `SaveWorld` of the console is its only caller |
| NvFlex is not used: a Windows library with optional debris (HANDOFF.md, section 4) | 242 | Everything in `shared/nvflex` and what only that uses | HANDOFF.md says to run without it, as the game does if its setting `bNVFlexEnable` is off |
| does nothing | 184 | Functions whose whole code is a return | There is nothing to port |
| **All** | 12,443 | | |

**Mods.** Behavior files of mods can have a class that no file of the owner has. `f4_formats::hkx` keeps such an object by name, and a graph then misses a part. If a mod turns up that needs one, search the ledger for the second reason.

Left `todo` although probably nobody needs them, as a caller is still open:

- **Saving meshes** (`hkPackfileWriter`, `hkBinaryPackfileWriter`, `hkPlatformObjectWriter` and their streams, 63 rows): only `SaveBinary` of collisions, cloth and connect points leads there.
- **For the PlayStation 3**: `spuSupported`, `spuElfsSupported`, `getSpuDispatchId` in tables of cloth and animations.
- **Task queues, job queues and block streams** (slice 13): `rayon` and `Vec`, once the step is ported.
- **`hkMemoryResourceContainer`**: 13,174 files have one, and all are empty.
- **Descriptions of 239 classes that `f4_formats::hkx` does not have**: something that is left still refers to them, often only its neighbor in the file.


## 4. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real".

- Every slice has files of its own. Whoever starts first in B adds `engine.rs` with the `mod` lines of all slices of B, and whoever starts in F does so for `cloth.rs`.
- Crates are as in HANDOFF.md. `f4-physics` knows nothing of the scene or of actors: places, sizes and limits come in as numbers.
- **Can run at the same time:** 4 to 7, 26 and 29 at once. 8, 9 and 10 go one after another. E runs beside all of B, C and F, but for ragdolls.
- Slices 1 to 3 look large and are not: `2-shapes` answers most of their rows. One session may take all three.
- `contacts` (132 KB) and `contact-solver` (110 KB) may take two sessions each.

**About the proofs.** C1 is `f4_oracle::havok`: worlds, shapes, rays, single steps and behavior graphs run already. "Stand alone" means: the machine code calls nothing through a table but to free memory, and reaches at most ten functions, all of them in the executable. These can be called with made-up memory. They were found by reading the code, and **none was called for this map**. "D" is play side by side.


### A. Questions to things that stand still. `2-shapes` has done the larger part

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 1 | **Single shapes** (`shapes`) | 98 | 166 | 48 | `f4-physics: shape.rs`, `form.rs` | 2-shapes |
| 2 | **Meshes and compounds** (`meshes`) | 217 | 271 | 298 | `f4-physics: shape/built.rs`; otherwise check and mark | 2-shapes |
| 3 | **Trees and distances** (`questions`) | 126 | 141 | 214 | none, or `f4-physics: tree.rs`, `distance.rs` | 2-shapes |
| 4 | **Make solid shapes** (`solids`) | 117 | 139 | 106 | `f4-physics: hull.rs`, `mass.rs` | 2-shapes |
| 5 | **Ground** (`ground`) | 53 | 93 | 78 | `f4-physics: ground.rs`, `f4-scene: collision/land.rs` | 2-shapes |
| 6 | **Layers and questions of the game** (`asked`) | 78 | 101 | 32 | `f4-physics: layers.rs`, `f4-world: impact.rs` | 2-shapes |
| 7 | **Connect points and pistons** (`snap`) | 37 | 58 | 12 | `f4-scene: connect.rs` | nothing. Give it to `2-settlements` |

**1. Single shapes.** Ball, capsule, triangle, solid shape, stretched and masked shape: corners, sides, bounds, mass.
- Proof: C1: the same numbers for the owner's shapes. Most of it is in `f4_physics` already: compare what is left, mark it, and port only what nothing answers.
- 28 functions stand alone, such as `hknpConvexPolytopeShapeUtils::findFaceSupportAngle` 0x141656f30, `hknpConvexPolytopeShape::getSupportingFace` 0x141655620, `hknpCapsuleShape::init` 0x141658f90, `hknpScaledConvexShapeBase::getSupportingVertex` 0x1416df6c0, `hknpCapsuleShape::getSignedDistances` 0x1416586b0.
- Longest: `hknpScaledConvexShapeBase::castRayImpl` 9,105 bytes, `hknpConvexShape::castRayImpl` 5,213 bytes, `hknpConvexPolytopeShape::createFromVerticesInternal` 3,639 bytes.
- Original files, with rows left: collide/shape/decorator/scaled/hknpScaledConvexShape 30; collide/shape/hknpShape 25; collide/shape/decorator/hknpDecoratorShape 24; collide/shape/convex/hknpConvexShape 19; collide/shape/decorator/masked/hknpMaskedShape 18; dynamics/world/shapemanager/hknpShapeManager 13; collide/shape/convex/polytope/hknpConvexPolytopeShape 11; collide/shape/convex/capsule/hknpCapsuleShape 11; collide/shape/convex/triangle/hknpTriangleShape 7; collide/shape/convex/sphere/hknpSphereShape 5; collide/shape/tagcodec/null/hknpNullShapeTagCodec 1; collide/shape/convex/hknpConvexShapeUtil 1; custom/collide/shape/material/hknpBSMaterial 1.

**2. Meshes and compounds.** Compressed meshes and compounds: their own trees, masks for parts that are off, and making one while the game runs.
- Proof: C1, as `2-shapes`. Its tests already ask the same meshes. New is only the making: `bhkUtilFunctions::GenerateCombinedShape` joins shapes, and the result has to answer rays as the game's does.
- 40 functions stand alone, such as `hknpStaticCompoundShapeKeyMask::commitChanges` 0x141572640, `hknpCompressedMeshShape::computeRuntimeInfo` 0x14157ff90, `hknpShapeInstance::setTransform` 0x141659af0, `hknpShapeInstance::getFullTransformInverse` 0x141659c80, `hknpShapeInstance::setScale` 0x141659bc0.
- Longest: `hkcdStaticMeshTree` 15,374 bytes, `hkcdSimdTree::rayCast` 11,424 bytes, `hknpCompressedMeshShapeInternals::RayCastQuery` 9,595 bytes.
- Original files, with rows left: collide/shape/composite/mesh/compressed/hknpCompressedMeshShape 99; collide/shape/composite/compound/static/hknpStaticCompoundShape 54; collide/shape/composite/compound/dynamic/hknpDynamicCompoundShape 43; collide/shape/composite/compound/hknpCompoundShape 18; collide/shape/composite/compound/hknpcompoundshapeinternals 12; collide/shape/composite/mesh/compressed/hknpCompressedMeshShapeCinfo 9; collide/shape/composite/mesh/compressed/hknpcompressedmeshshapeinternalsqueries 7; collide/shape/composite/mesh/extern/hknpExternMeshShapeUtil 7; collide/shape/composite/compound/hknpShapeInstance 6; collide/shape/composite/mesh/compressed/hknpCompressedMeshShapeInternals 5; collide/shape/composite/mesh/extern/hknpExternMeshShape 5; collide/shape/composite/hknpCompositeShape 3; collide/shape/composite/compound/static/hknpStaticCompoundShapeInternals 2; collide/shape/composite/hknpSparseCompactMap 1.

**3. Trees and distances.** How trees are walked and how far two solid shapes are apart (`hkcdGsk`). One template counts many times.
- Proof: C1, as `2-shapes`, which has its own tree and its own GJK. Nearly all rows are `merged` with, or answered by, those. Little new code.
- 38 functions stand alone, such as `hkcdDistancePointConvex::_hkcdPointConvex` 0x14188ed70, `hkcdGsk_Vector4ShapeInterface::getSupportingVertices` 0x14151a9b0, `hkcdRayCastTriangle::safeUsingDynamicTolerance` 0x1417b85c0, `hkcdTriangleUtil::isDegenerate` 0x1416a2a20, `hkcdStaticMeshTreeBase::Connectivity::link` 0x14186f310.
- Longest: `hkcdGsk::getClosestPoint` 12,512 bytes, `hkcdGsk::getClosestPoint` 12,492 bytes, `hkcdSimdTree::rayCast` 11,620 bytes.
- Original files, with rows left: collide/query/dispatcher/hknpCollisionQueryDispatcher 59; datastructures/staticmeshtree/hkcdStaticMeshTree 9; datastructures/simdtree/hkcdSimdTree 7; collide/query/hknpQueryAabbNmpUtil 5; algorithms/gsk/hkcdGsk 5; algorithms/gsk/hkcdGskImpl 4; collide/query/collector/hknpAllHitsCollector 3; algorithms/raycast/hkcdRayCastTriangle 3; datastructures/statictree/hkcdStaticTree 3; types/hkcdWingedEdge 3; collide/algorithms/triangle/hkcdTriangleUtil 2; datastructures/simdtree/hkcdSimdTreeOutOfLine 2; algorithms/distance/hkcdDistancePointConvex 2; algorithms/gsk/hkcdConvexPenetrationUtil 2; collide/query/collector/hknpClosestHitCollector 1; collide/shape/composite/compound/dynamic/hknpDynamicCompoundShape/hkcdDynamicTree_Tree_processLeaf 1; collide/shape/composite/compound/dynamic/hknpDynamicCompoundShape/hkcdDynamicTree_Tree_processLeaf_4 1; collide/shape/composite/compound/dynamic/hknpDynamicCompoundShape/hkcdDynamicTree_Tree_processLeaf_5 1; and 28 files with 28.

**4. Make solid shapes.** The convex hull of points, its simplified form, and mass, center and inertia of a shape or triangles.
- Proof: C1: the same points into `hkgpConvexHull` and ours: the same solid within a stated distance, the same mass. Inertia: also by hand for a block and a ball.
- 45 functions stand alone, such as `hkGeometryProcessing::octahedronToNormal` 0x141805b00, `InternalInertiaTensorComputer::compProjectionIntegrals` 0x141768230, `InternalInertiaTensorComputer::compFaceIntegrals` 0x1417685c0, `InternalInertiaTensorComputer::compVolumeIntegrals` 0x141768910, `hkInertiaTensorComputer::computeGeometryVolumeMassProperties` 0x141767590.
- Longest: `IConvexOverlapImpl::distance` 8,804 bytes, `hkgpConvexHull::absoluteScale` 8,786 bytes, `hkgpConvexHull::collapseEdges` 6,512 bytes.
- Original files, with rows left: geometryprocessing/convexhull/hkgpConvexHull 59; geometryprocessing/convexhull/hkgpConvexHullInternals 18; geometryutilities/inertia/hkInertiaTensorComputer 15; collide/shape/hknpShapeUtil 11; geometryprocessing/hkGeometryProcessing 7; geometryutilities/misc/hkGeometryUtils 7; simplexsolver/hkSimplexSolver 7; geometryutilities/inertia/hkCompressedInertiaTensor 5; geometryprocessing/abstractmesh/hkgpabstractmesh 5; geometryprocessing/mesh/hkgpMesh 3; geometryprocessing/mesh/hkgpMesh/IConvexOverlapImpl_distance 1; convexhull/hkGeometryUtility 1.

**5. Ground.** The height field of a cell: rays, sweeps, closest points, its tree of lowest and highest points, and how a cell makes it.
- Proof: C1: rays and balls against the land of the owner's cells, in both.
- 14 functions stand alone, such as `hknpMinMaxQuadTree::updateRegion` 0x1417c3040, `hknpCompressedHeightFieldShape::getQuadInfoAt` 0x1414ff0a0, `hknpFlippedGetClosestPointsQueryCollector::addHit` 0x140067af0, `hknpHeightFieldShape::getCoarseMinMax` 0x1414e40d0, `TESWorldSpace::GetCellFromKey` 0x140066950.
- Longest: `hknpHeightFieldShape_getClosestPoints` 11,097 bytes, `hknpHeightFieldShape_getClosestPoints` 11,041 bytes, `hknpHeightFieldShape::castRayImpl` 4,560 bytes.
- Original files, with rows left: HeightFieldCaster 30; CellHfCollision 24; collide/shape/composite/heightfield/hknpHeightFieldShape 20; collide/shape/composite/heightfield/hknpheightfieldshapequeries 10; collide/shape/composite/heightfield/compressed/hknpCompressedHeightFieldShape 5; collide/shape/composite/heightfield/hknpMinMaxQuadTree 2; collide/shape/composite/heightfield/hknpHeightFieldShape/QuadTreeWalker_1_0_ctor 1; collide/shape/composite/heightfield/hknpHeightFieldShape/QuadTreeWalker_0_0_ctor 1.

**6. Layers and questions of the game.** What collides with what, questions that wait for the next step and their answers, collectors that count each body once, decals, and marks on bodies (thrown, held, telekinesis).
- Proof: C1 for layers and collectors. `bhkCollisionFilter::IsCollisionEnabled` is compared by `2-shapes`.
- 26 functions stand alone, such as `bhkCollisionFilter::IsCollisionEnabled` 0x141d88e60, `bhkCollisionQuery::CancelQuery` 0x141dbcde0, `bhkCollisionQueryResult::FillCollector` 0x141dbf580, `hknpUniqueBodyIdHitCollector::onBodyDestroyedSignal` 0x141db4b00, `bhkCollisionFilter::SetLayerCollision` 0x141d8b620.
- Longest: `bhkCollisionFilter::InitFlags` 9,128 bytes, `bhkCollisionQuery::Process` 7,538 bytes, `HitCaster::CastShape` 740 bytes.
- Original files, with rows left: TEShavokUtilities 33; bshavok/bhkCollisionQuery 28; bshavok/bhkCollisionFilter 18; bshavok/hknpUniqueBodyIdHitCollector 9; bshavok/hknpFixedClosestHitCollector 5; SpecificItemCollector 4; bshavok/DecalCaster 3; HitCaster 1.

**7. Connect points and pistons.** Points where parts of weapons and workshop objects snap together, and a piston that follows a body.
- Proof: C1: the same pairs and places for the owner's meshes. `f4_formats::nif` reads the points.
- 1 function stands alone.
- Longest: `BSConnectPoint::DoAttach` 1,345 bytes, `BSPistonController::UpdateWorldData` 1,012 bytes, `BSConnectPoint::Parent::FindOrCreateNode` 660 bytes.
- Original files, with rows left: bshavok/BSConnectPoint 52; bshavok/BSPistonController 6.


### B. Bodies that move (M6.4). Needs A, but not all of it

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 8 | **The world and its bodies** (`bodies`) | 237 | 279 | 91 | `f4-physics: engine.rs`, `engine/body.rs`, `engine/motion.rs` | shapes |
| 9 | **Who touches whom** (`contacts`) | 116 | 138 | 132 | `f4-physics: engine/broad.rs`, `engine/contact.rs` | bodies |
| 10 | **Push apart** (`contact-solver`) | 135 | 160 | 110 | `f4-physics: engine/solver.rs`, `engine/solver/contact.rs` | contacts |
| 11 | **Joints** (`joints`) | 144 | 253 | 73 | `f4-physics: engine/joint.rs`, `engine/joint/` | contact-solver |
| 12 | **Rest, triggers and other rules** (`sleep`) | 79 | 106 | 34 | `f4-physics: engine/sleep.rs`, `engine/rules.rs` | contact-solver |
| 13 | **The step as a whole** (`steps`) | 115 | 162 | 44 | `f4-physics: engine/step.rs` | sleep, joints |

**8. The world and its bodies.** Add, remove, move and change bodies; mass, speed, damping and highest speeds; materials; qualities; events to whoever listens.
- Proof: C1: a world of the game and one of ours get the same commands. The same state after each, without a step.
- 68 functions stand alone, such as `hknpMotion::buildEffMassMatrixAt` 0x14174f400, `hknpMotion::setFromMassProperties` 0x14174e900, `hknpMotion::setPointVelocity` 0x14174ef80, `hknpDynamicSpaceSplitter::getCellIdxImpl` 0x1417779c0, `hknpMotionManager::initializeMotion` 0x14175f280.
- Longest: `hknpWorld::hknpWorld` 6,092 bytes, `hknpWorld::detachBodies` 2,645 bytes, `hknpWorld::addBodies` 2,138 bytes.
- Original files, with rows left: dynamics/world/hknpWorld 68; dynamics/world/hknpWorldBodyCommands 38; dynamics/body/hknpBodyManager 32; dynamics/motion/hknpMotionManager 16; extensions/actions/hknpActionManager 12; dynamics/simulation/spacesplitter/hknpSpaceSplitter 11; dynamics/motion/hknpMotion 10; dynamics/world/events/hknpEventDispatcher 8; extensions/physicssystem/hknpPhysicsSystem 7; dynamics/world/modifiermanager/hknpModifierManager 7; dynamics/material/hknpMaterialLibrary 6; dynamics/body/hknpBody 6; dynamics/world/hknpWorldQueries 6; dynamics/motion/hknpMotionPropertiesLibrary 6; dynamics/motion/hknpMotionCinfo 5; dynamics/world/events/hknpEvents 5; dynamics/world/hknpWorldCinfo 4; dynamics/body/hknpBodyQualityLibrary 4; and 15 files with 28.

**9. Who touches whom.** Pairs whose boxes meet, then the contact points of two shapes, with a memory from step to step, and smooth edges between triangles.
- Proof: C1: one step from a random state: the same pairs (as sets) and contact points. Most machine code for its number of functions: 28 KB in `hknpCollision2DFastProcessUtil::collide` alone.
- 30 functions stand alone, such as `hknpHybridBroadPhaseUtils::removeFromLeaf` 0x141794990, `hknpManifoldCollisionCache::allocateProperty` 0x1418eb650, `hknpManifoldCollisionCache::setFrictionAndRestitution` 0x1418eb400, `hknpCompositeCollisionDetector::destructAndKillJacobian` 0x14176bc40, `hknpHybridBroadPhase::getExtents` 0x14178b5c0.
- Longest: `hknpCollision2DFastProcessUtil::collide` 27,867 bytes, `hknpConvexConvexShapeBaseInterfaceGetClosestPoint` 8,904 bytes, `hknpHybridBroadPhaseUtils::update` 7,863 bytes.
- Original files, with rows left: collide/broadphase/hybrid/hknpHybridBroadPhase 26; collide/broadphase/hybrid/hknpHybridAabbTree 18; collide/broadphase/hybrid/hknpHybridBroadPhaseUtils 13; collide/broadphase/hybrid/hknpHybridBroadPhaseTasks 12; dynamics/world/cachemanager/hknpCollisionCacheManager 7; collide/narrowphase/detector/convexconvex/hknpConvexConvexCollisionCache 7; collide/filter/disablecollision/hknpDisableCollisionFilter 7; bshavok/hknpBSBroadPhaseConfig 7; collide/narrowphase/detector/convexcomposite/hknpConvexCompositeCollisionDetector 5; collide/broadphase/hknpBroadPhaseConfig 4; collide/dispatcher/hknpCollisionDispatcher 4; collide/narrowphase/detector/hknpCollisionDetector 4; collide/narrowphase/detector/trigger/hknpTriggerCollisionDetector 3; collide/narrowphase/welding/hknpWeldingUtil 3; collide/narrowphase/detector/convexconvex/hknpConvexConvexCollisionDetector 2; collide/narrowphase/detector/hknpCollisionCache 2; collide/process/cvxhelper/hknpCvxCollisionProcessHelper 2; collide/narrowphase/detector/compositecomposite/hknpCompositeCompositeCollisionDetector/hknpCompositeCompositeCollisionDetector_collideWithChildren 1; and 11 files with 11.

**10. Push apart.** Turns contacts into impulses, with friction and bounce, and moves the bodies. Two kinds of solver: one with a memory and one for streams.
- Proof: C1: `World::step` from the same state (`f4_oracle::havok`), for many states. Order of contacts changes results: fix it first.
- 60 functions stand alone, such as `hknpMxContactJacobianUtil::calculateContactPointsPosition` 0x1419982e0, `hknpSolverUtil::calculateProjectedPointVelocitiesUsingIntegratedVelocities` 0x141895300, `hknpStreamContactJacobianUtil::calculateContactPointsPosition` 0x1416b3160, `hknpStreamContactJacobianUtil::setSurfaceVelocity` 0x1416b2e70, `hknpMxContactJacobianUtil::setSurfaceVelocity` 0x141998050.
- Longest: `hknpStreamContactSolver::solveJacobians` 11,452 bytes, `StreamContactSolver::buildContact` 11,352 bytes, `hknpMxContactSolver::solveJacobians` 6,745 bytes.
- Original files, with rows left: dynamics/solver/contact/stream/hknpStreamContactSolver 21; dynamics/solver/contact/hknpContactJacobianUtil 19; dynamics/solver/contact/mx/hknpMxContactSolver 17; dynamics/solver/contact/stream/hknpStreamContactJacobianUtil 15; dynamics/motion/hknpMotionUtil 10; dynamics/solver/event/hknpSolverEvents 9; dynamics/solver/hknpSolverData 9; dynamics/simulation/utils/hknpCacheSorter 8; dynamics/solver/scheduler/hknpSolverScheduler 8; dynamics/simulation/hknpSimulationContext 6; dynamics/simulation/hknpSimulationThreadContext 5; dynamics/solver/hknpSolverUtil 5; dynamics/solver/contact/mx/hknpMxContactJacobianUtil 5; dynamics/solver/hknpSolverInfo 4; dynamics/solver/integrator/hknpSolverIntegrator 4; dynamics/solver/cpu/hknpCpuSolverImpl 4; dynamics/solver/hknpConstraintSolver 3; dynamics/simulation/singlethreaded/hknpSingleThreadedSimulation 3; and 3 files with 5.

**11. Joints.** Ball, hinge, ragdoll, slider, fixed, spring, breakable. Each is a list of small steps ("atoms") that one solver works off.
- Proof: C1: two bodies with each kind of joint, one step. Eight kinds are in the files. Motors and limits as `2-shapes` read them.
- 94 functions stand alone, such as `hknpAtomSolverFunctions::computeInverseVirtualMass3D` 0x1417a2aa0, `hkpRagdollConstraintData::setInBodySpace` 0x14192fea0, `hkpRagdollLimitsData::isValid` 0x14192c8b0, `hkpWheelConstraintData::isValid` 0x14192e4a0, `hkpRagdollConstraintData::isValid` 0x1419303e0.
- Longest: `hknpSolverBuildJacobianFromAtomsNotContact` 20,040 bytes, `hknpConstraintAtomSolver::solveJacobiansImpl` 4,404 bytes, `hknpAtomSolverFunctions::solveDeformableAngConstraint` 3,007 bytes.
- Original files, with rows left: constraint/data/ragdoll/hkpRagdollConstraintData 22; constraint/data/hkpConstraintDataUtils 20; constraint/data/limitedhinge/hkpLimitedHingeConstraintData 17; constraint/data/ballandsocket/hkpBallAndSocketConstraintData 17; constraintsolver/solve/hkpsolverfunction 16; constraint/data/fixed/hkpFixedConstraintData 16; constraint/data/hinge/hkpHingeConstraintData 14; dynamics/solver/constraintatom/hknpConstraintAtomSolverSetup 11; constraint/data/hkpConstraintData 10; extensions/actions/easeconstraints/hknpEaseConstraintsAction 9; constraint/data/pointtopath/hkpPointToPathConstraintData 9; constraint/data/prismatic/hkpPrismaticConstraintData 8; dynamics/constraint/hknpConstraintManager 7; dynamics/solver/constraintatom/hknpConstraintAtomSolver 7; constraint/data/ragdolllimits/hkpRagdollLimitsData 7; constraint/data/wrapper/hkpWrappedConstraintData 7; constraint/data/deformablefixed/hkpDeformableFixedConstraintData 6; constraint/data/wheel/hkpWheelConstraintData 6; and 13 files with 44.

**12. Rest, triggers and other rules.** Groups that come to rest and wake up, bodies that only notice, soft contacts, belts that move what lies on them, back sides of triangles.
- Proof: C1: when a pile falls asleep and what wakes it; a trigger says enter and leave once.
- 22 functions stand alone, such as `hknpDeactivationState::checkMotionForDeactivation` 0x141771c80, `hknpTriangleWeldingModifier::postMeshCollideCallback` 0x14177ff80, `hknpLinearSurfaceVelocity::calcSurfaceVelocity` 0x1414b9c70, `hknpSoftContactModifier::manifoldCreatedCallback` 0x14177f4b0, `hknpSoftContactModifier::manifoldProcessCallback` 0x14177f5d0.
- Longest: `'anonymous namespace'::setupMotionWeldConfigBodyA` 3,216 bytes, `hknpDeactivationState::checkMotionForDeactivation` 1,895 bytes, `hknpDeactivationStepInfo::createDeactivatedIslands` 1,818 bytes.
- Original files, with rows left: dynamics/simulation/deactivation/hknpDeactivationManager 35; FOIslandActivationListener 12; collide/event/hknpCollideEvents 9; dynamics/modifier/trigger/hknpTriggerModifier 6; collide/modifier/manifoldeventcreator/hknpManifoldEventCreator 5; dynamics/modifier/softcontact/hknpSoftContactModifier 5; dynamics/modifier/surfacevelocity/hknpSurfaceVelocityModifier 5; dynamics/modifier/restitution/hknpRestitutionModifier 4; collide/modifier/welding/hknpWeldingModifier 4; bshavok/hknpBackfaceCollisionModifier 4; dynamics/modifier/surfacevelocity/linearsurfacevelocity/hknpLinearSurfaceVelocity 3; dynamics/modifier/eventcreators/contactimpulseclipped/hknpContactImpulseClippedEventCreator 3; dynamics/modifier/eventcreators/contactimpulse/hknpContactImpulseEventCreator 3; dynamics/modifier/eventcreators/constraintforce/hknpConstraintForceEventCreator 2; dynamics/modifier/eventcreators/constraintforceexceeded/hknpConstraintForceExceededEventCreator 2; dynamics/modifier/masschanger/hknpMassChangerModifier 2; dynamics/simulation/deactivation/hknpDeactivationState 2.

**13. The step as a whole.** The order of a step, and its split over threads. Havok's queues become `rayon`; what has to be kept is the order in which results are joined.
- Proof: Against our own engine on one thread: the same bits. Against the game: the one-thread world.
- 29 functions stand alone, such as `hknpNarrowPhaseWriters::init` 0x1418fbc80, `hkTaskScheduler::setDepthFirstExecOrderRec` 0x1418e5c40, `hknpMultithreadedSimulation::checkConsistencyOfCollisionCaches` 0x14177bab0, `hkTaskScheduler::calculateTaskDepthsRec` 0x1418e5b80, `hkPrimaryCommandDispatcher::registerDispatcher` 0x141769950.
- Longest: `hknpMultithreadedSimulation::collideStage1` 3,735 bytes, `hknpNarrowPhaseTask::process` 3,697 bytes, `hknpSolverTask::hknpSolverTask` 2,528 bytes.
- Original files, with rows left: thread/jobqueue/hkJobQueue 26; dynamics/simulation/multithreaded/hknpMultithreadedSimulation 15; bshavok/bhkMultithreadedSystem 14; container/blockstream/hkBlockStreamBaseIterators 13; thread/task/hkTaskQueue 13; container/blockstream/allocator/fixed/hkFixedBlockStreamAllocator 12; container/blockstream/hkBlockStreamBaseStream 10; thread/task/hkTaskScheduler 10; dynamics/simulation/multithreaded/hknpNarrowPhaseTask 8; container/commandstream/hkCommandStream 7; thread/semaphore/win32/hkWin32Semaphore 6; dynamics/simulation/multithreaded/hknpConstraintSetupTask 6; container/blockstream/allocator/hkThreadLocalBlockStreamAllocator 4; dynamics/simulation/multithreaded/hknpPrepare2ndRoundNarrowPhaseTask 4; multithreaded/hkbBehaviorJobQueueUtils 3; dynamics/simulation/multithreaded/hknpPrepareNarrowPhaseTask 3; dynamics/simulation/multithreaded/hknpSolverTask 3; job/operatorsequence/hclOperatorSequenceJobCpu 2; and 3 files with 3.


### C. The game's side of physics. Needs the engine, or a stand-in behind `Physics`

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 14 | **Bodies and the scene** (`objects`) | 163 | 226 | 55 | `f4-scene: collision/`, `f4-world: body.rs` | bodies |
| 15 | **The world of a cell** (`cell-physics`) | 120 | 180 | 35 | `f4-world: physics.rs` | objects, steps |
| 16 | **Traps, belts and areas** (`devices`) | 107 | 158 | 32 | `f4-gameplay: devices.rs`, `f4-world: loaded_area.rs` | cell-physics |

**14. Bodies and the scene.** The collision of a mesh becomes bodies and follows its node, or moves it. Scale, clone, join, take apart, set layer and mass.
- Proof: C1: `bhkPhysicsSystem::LoadBinary` runs in tests. The same bodies after scaling, joining and splitting.
- 19 functions stand alone, such as `hknpBSShapeCodec::decode` 0x141dd76e0, `bhkNPCollisionObject::IsBodyConstrainedToWorld` 0x141d80920, `bhkNPCollisionObject::IsBodyConstrainedChild` 0x141d80a50, `bhkNPCollisionObject::GetMassFromSystemData` 0x141d805c0, `bhkPhysicsSystem::ReleaseInstance` 0x141d83c60.
- Longest: `'anonymous namespace'::ScaleSystem` 5,124 bytes, `bhkPhysicsSystem::CreateUniqueSystem` 3,109 bytes, `'anonymous namespace'::CombinedData::AddShape` 2,756 bytes.
- Original files, with rows left: bshavok/bhkUtilFunctions 84; bshavok/bhkNPCollisionObject 78; bshavok/bhkPhysicsSystem 53; bshavok/bhkStream 5; bshavok/bhkMemory 4; bshavok/BSHavok 1; bshavok/hknpBSShapeCodec 1.

**15. The world of a cell.** `bhkWorld`: when it steps and how often, commands from other threads, who is told before and after, wind, where its center is, and the spring that holds what the player carries.
- Proof: First find out whether a `bhkWorld` runs on one thread in tests. Then C1, otherwise steps and order by reading.
- 17 functions stand alone, such as `bhkWorld::SetDeltaTime` 0x141d6ea00, `bhkWorld::UpdateGlobalWindValues` 0x141d728a0, `bhkWorldM::CalcNewCenter` 0x141db51e0, `BSClothJobs::Clear` 0x141d6e130, `bhkWorld::GetOrigin` 0x141d6e6f0.
- Longest: `bhkWorld::Update` 2,982 bytes, `bhkWorld::Init` 2,131 bytes, `hknpBSWorld::ProcessDeferredCommands` 1,673 bytes.
- Original files, with rows left: bshavok/bhkWorld 158; bshavok/hknpBSMouseSpringAction 9; bshavok/bhkWorldM 4; bshavok/bshavok 4; bshavok/hknpSafeEaseConstraintsAction 4; bshavok/bhkVisualDebugger 1.

**16. Traps, belts and areas.** Conveyor belts, motors, triggers of traps, zones, the edge of the loaded area that puts bodies back, and listeners for impacts.
- Proof: C1 for lists of who is inside. The rest D.
- 19 functions stand alone, such as `BGSZoneTargetListener::RemoveTarget` 0x14062faf0, `RagdollFurnitureModifier::manifoldProcessCallback` 0x14063af40, `LoadedAreaBound::KillSDM` 0x1406372c0, `BGSZoneTargetListener::RemoveTargetFromZone` 0x1406300a0, `ZoneEntry::RemoveTarget` 0x140630970.
- Longest: `LoadedAreaBound::Update` 2,709 bytes, `LoadedAreaBound::Create` 2,072 bytes, `LoadedAreaBound::WarpBody` 1,828 bytes.
- Original files, with rows left: TESTrapListener 36; BGSConveyorBelt 34; LoadedAreaBound 30; BGSMotorAction 16; HavokStream 15; BGSZoneTargetListener 12; FOCollisionListener 7; RagdollFurnitureListener 5; BGSConveyorBelt/BGSConveyorBelt_Add 1; HavokStreambufFactory 1; LoadedAreaBound/LoadedAreaBound_FindWarpLocation 1.


### D. Somebody who walks (M6.6)

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 17 | **A body that walks** (`walkers`) | 170 | 250 | 67 | `f4-physics: character.rs`, `engine/walker.rs` | contacts. The second kind also the solver |
| 18 | **How actors move** (`actor-movement`) | 99 | 146 | 51 | `f4-physics: character/state.rs`, `character/bound.rs` | walkers |

**17. A body that walks.** Two kinds: a shape that is pushed through the world by its own rules, and a real body. Steps, slopes, pushing others.
- Proof: Havok's characters were not run in tests yet: try that first. Then C1: both kinds on flat ground, stairs and slopes of real meshes, step by step.
- 24 functions stand alone, such as `hknpCharacterMovementUtil::calculateMovement` 0x141a8a090, `hknpBSCharacterProxy::setWorld` 0x141dc9100, `hknpCharacterProxy::removeListener` 0x141a8be80, `hknpCharacterStateManager::registerState` 0x1417210c0, `hknpCharacterRigidBody::setListener` 0x141a71f90.
- Longest: `bhkCharProxyController::processConstraintsCallback` 4,256 bytes, `hknpCharacterProxy::integrateWithCollectors` 3,781 bytes, `bhkCharRigidBodyController::PostCollide` 2,661 bytes.
- Original files, with rows left: bshavok/bhkCharProxyController 65; bshavok/bhkCharRigidBodyController 50; extensions/charactercontrol/proxy/hknpCharacterProxy 21; bshavok/bhkCharProxyManager 20; extensions/charactercontrol/rigidbody/hknpCharacterRigidBody 19; bshavok/bhkCharacterRigidBody 18; bshavok/bhkCharacterProxy 15; bshavok/bhkCharRigidBodyManager 12; extensions/charactercontrol/proxy/hknpCharacterProxy_Events 10; extensions/charactercontrol/proxy/hknpCharacterProxy_Manifold 8; extensions/charactercontrol/statemachine/hknpCharacterStateManager 4; extensions/charactercontrol/examples/firstperson/guns/hknpProjectileGun 4; extensions/charactercontrol/statemachine/hknpCharacterContext 3; extensions/charactercontrol/statemachine/utils/hknpCharacterMovementUtil 1.

**18. How actors move.** On the ground, jumping, in the air, flying, swimming; stairs, fall height, shape for each race, and tilting on slopes with two or four legs.
- Proof: C1: states and speeds from a made-up surface. Then "feel": D.
- 28 functions stand alone, such as `bhkCharacterController::CreateBoundFromAABB` 0x141d9cc10, `hknpBSMoveLimitModifier::manifoldProcessCallback` 0x141d96070, `bhkQuadOrientationController::AddToClosestSupportImpl` 0x141e169a0, `bhkCharacterController::SetVelocityModifier` 0x141d9a6c0, `bhkCharacterControllerCinfo::SetManager` 0x141d97b20.
- Longest: `bhkCharacterControllerCinfo::Init` 4,840 bytes, `bhkCharacterController::IsStep` 3,727 bytes, `bhkCharacterController::Move` 3,315 bytes.
- Original files, with rows left: bshavok/bhkCharacterController 90; bshavok/bhkQuadOrientationController 14; bshavok/bhkCharacterPointCollector 12; bshavok/bhkBipedOrientationController 8; bshavok/bhkCharacterStateInAir 4; bshavok/bhkCharacterStateJumping 4; bshavok/bhkCharacterStateOnGround 4; bshavok/bhkCharacterStateSwimming 4; bshavok/bhkCharacterStateFloating 3; bshavok/bhkCharacterStateClimbing 2; bshavok/bhkCharacterStateFlying 1.


### E. Animation and behavior (M6.5, ragdolls M6.6). Independent of B to D, but for ragdolls

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 19 | **States, events and transitions** (`graph`) | 238 | 299 | 94 | `f4-animation: graph.rs`, `graph/` | `2-animations`. **Runs: `2-behavior-graph`** |
| 20 | **Clips and blends** (`graph-clips`) | 206 | 273 | 95 | `f4-animation: graph/clip.rs`, `graph/blend.rs` | graph |
| 21 | **Modifiers that set variables** (`graph-rules`) | 118 | 159 | 30 | `f4-animation: graph/rule.rs`, `graph/expression.rs` | graph |
| 22 | **Layers and other blends** (`graph-layers`) | 71 | 106 | 34 | `f4-animation: graph/layer.rs` | graph-clips |
| 23 | **Tools for poses** (`poses`) | 162 | 219 | 71 | `f4-animation: mapping.rs`, `mirror.rs`, `reach.rs`, `feet.rs` | `2-animations`. **Runs: `2-pose-tools`** |
| 24 | **Look, aim, reach** (`graph-bones`) | 163 | 227 | 96 | `f4-animation: graph/aim.rs`, `graph/feet.rs` | graph-clips, poses |
| 25 | **Ragdolls** (`ragdolls`) | 181 | 247 | 75 | `f4-animation: ragdoll.rs`, `f4-physics: engine/drive.rs` | joints, poses, graph-clips |

**19. States, events and transitions.** The graph, its state machines, events, variables and bindings, and how a transition runs.
- Proof: C1: `f4_oracle::havok::behavior` asks the game's graph the same.
- 62 functions stand alone, such as `hkbUtils::alignLocalAxis` 0x141882510, `hkbStateMachine::initTransitionIntervals` 0x14189f530, `hkbStateMachine::canTransition` 0x14189c170, `hkbStateMachine::removeTransitionsToState` 0x14189f050, `hkbTransitionEffect::computeSelfTransitionMode` 0x1419bde80.
- Longest: `hkbBehaviorGraph::generateInternal` 3,432 bytes, `hkbStateMachine::findBestTransitions` 3,213 bytes, `hkbStateMachine::requestTransitions` 2,753 bytes.
- Original files, with rows left: behaviorgraph/hkbBehaviorGraph 75; statemachine/hkbStateMachine 70; character/hkbCharacter 21; variables/hkbVariableBindingSetUtils 10; transitioneffect/hkbTransitionEffect 10; utilities/utils/hkbBehaviorLinkingUtils 9; node/hkbNode 8; utils/hkbUtils 8; character/hkbCharacterSetup 7; context/hkbContext 6; variables/hkbVariableBindingSet 6; generator/hkbGenerator 5; node/hkbBindable 5; statemachine/hkbStateMachineInternalState 5; utils/hkbClosestLocalFrameCollector 5; character/hkbAnimationBindingSet 4; driver/charactercontroller/hkbCharacterControllerDriver 4; variables/hkbVariableValueSet 3; and 25 files with 38.

**20. Clips and blends.** Play an animation with speed, triggers and loops, blend by weight, keep steps in time with each other, choose by a variable, swap in the graph of a weapon.
- Proof: C1, as above, with poses. `2-animations` has sampling and mixing.
- 68 functions stand alone, such as `hkbGeneratorOutputUtils::normalizeTracks` 0x14188ad30, `hkbGeneratorOutputUtils::blendAdditivePose` 0x14188bfe0, `hkbClipGeneratorUtils::convertTrackPoseToBonePose` 0x1419ac9f0, `hkbGeneratorOutputUtils::subtractPose` 0x14188c3f0, `hkbGeneratorSyncInfo::computeLocalTimeFromOther` 0x1418bbe20.
- Longest: `hkbBlenderGeneratorUtils::generateInternal` 9,002 bytes, `hkbBlendingTransitionEffectUtils::generateInternal` 5,389 bytes, `hkbClipGeneratorUtils::generateInternal` 3,838 bytes.
- Original files, with rows left: generator/clip/hkbClipGenerator 37; generator/hkbGeneratorOutputUtils 31; transitioneffect/blending/hkbBlendingTransitionEffect 21; generator/blender/hkbBlenderGenerator 19; custom/generator/gamebryosequence/BGSGamebryoSequenceGenerator 15; generator/manualselector/hkbManualSelectorGenerator 15; custom/generator/bsistatetagging/BSiStateTaggingGenerator 14; custom/generator/bsbehaviorgraphswap/BSBehaviorGraphSwapGenerator 11; utils/hkbLodUtils 11; generator/hkbGeneratorSyncInfo 11; generator/behaviorreference/hkbBehaviorReferenceGenerator 10; generator/hkbGeneratorPartitionInfo 9; generator/modifier/hkbModifierGenerator 9; modifier/list/hkbModifierList 9; custom/generator/dynamicanimationtagginggenerator/dynamicanimationtagginggenerator 9; generator/referencepose/hkbReferencePoseGenerator 6; generator/clip/hkbClipGeneratorUtils 6; utils/hkbSyncUtils 6; and 11 files with 24.

**21. Modifiers that set variables.** 21 small classes: expressions, timers, events from ranges, random alarms, damping.
- Proof: C1: each class alone with random input, and expressions from the files.
- 24 functions stand alone, such as `hkbEvaluateExpressionModifier::setVariableValue` 0x141ed1ac0, `BSTweenerModifier::modify` 0x141f764b0, `BSAssignVariablesModifier::activate` 0x141f5cf90, `BSTweenerModifier::InterpolateRotation` 0x141f765f0, `hkbDampingModifierUtils::modifyInternal` 0x141fcb1d0.
- Longest: `hkbCompiledExpressionSet::evaluateExpression` 4,784 bytes, `hkbCompiledExpressionSet::addExpression` 3,494 bytes, `hkbEvaluateExpressionModifier::update` 974 bytes.
- Original files, with rows left: modifier/evaluateexpression/hkbEvaluateExpressionModifier 16; utils/hkbCompiledExpressionSet 14; modifier/eventdriven/hkbEventDrivenModifier 11; custom/modifier/bsmodifyonce/BSModifyOnceModifier 10; custom/modifier/bstweener/BSTweenerModifier 10; custom/modifier/bseventeverynevents/BSEventEveryNEventsModifier 7; custom/modifier/bsisactive/BSIsActiveModifier 7; custom/modifier/bsrandomalarm/BSRandomAlarmModifier 7; modifier/eventsfromrange/hkbEventsFromRangeModifier 6; custom/modifier/bsinterpvalue/BSInterpValueModifier 6; custom/modifier/bstimer/BSTimerModifier 6; modifier/hkbModifierUtils 5; modifier/damping/hkbDampingModifier 5; modifier/timer/hkbTimerModifier 5; custom/modifier/bseventondeactivate/BSEventOnDeactivateModifier 5; custom/modifier/bseventonfalsetotrue/BSEventOnFalseToTrueModifier 5; custom/modifier/bsassignvariables/BSAssignVariablesModifier 4; custom/modifier/bsgettimestep/BSGetTimeStepModifier 4; and 10 files with 26.

**22. Layers and other blends.** Layers with a weight for each bone, mirrored poses, cyclic blends, one animation for each part of the body.
- Proof: C1, as above: after this a person should give the same pose.
- 14 functions stand alone, such as `BSBoneSwitchGeneratorUtils::generateInternal` 0x1420052e0, `BSOffsetAnimationGeneratorUtils::generateInternal` 0x14200ce40, `hkbGeneratorTransitionEffect::activate` 0x1418d32a0, `hkbGeneratorTransitionEffect::SetTimeInTransition` 0x1418d3bb0, `BSCyclicBlendTransitionGenerator::handleEvent` 0x141f64310.
- Longest: `hkbLayerGeneratorUtils::generateInternal` 6,104 bytes, `hkaBlend::blendAdditive` 3,326 bytes, `hkbLayerGenerator::updateSync` 2,718 bytes.
- Original files, with rows left: generator/blender/layer/hkbLayerGenerator 17; custom/generator/bscyclicblendtransition/BSCyclicBlendTransitionGenerator 17; custom/generator/bsoffsetanimation/BSOffsetAnimationGenerator 17; transitioneffect/generator/hkbGeneratorTransitionEffect 16; custom/generator/bsboneswitch/BSBoneSwitchGenerator 11; modifier/mirror/hkbMirrorModifier 7; generator/blender/layer/hkbLayerGeneratorUtils 5; transitioneffect/generator/hkbGeneratorTransitionEffectInternalState 3; custom/generator/bsboneswitch/BSBoneSwitchGeneratorBoneData 3; generator/blender/layer/hkbLayerGeneratorInternalState 3; transitioneffect/generator/hkbGeneratorTransitionEffectUtils 2; generator/blender/layer/hkbLayer 2; modifier/mirror/hkbMirrorModifierUtils 1; custom/generator/bsboneswitch/BSBoneSwitchGeneratorUtils/BSBoneSwitchGeneratorUtils_generateInternal 1; custom/generator/bsoffsetanimation/BSOffsetAnimationGeneratorUtils 1.

**23. Tools for poses.** From one skeleton to another, mirrored, arms and legs that reach a place, feet on the ground, and the rest of animations.
- Proof: C1, as its brief says.
- 113 functions stand alone, such as `hkaTwoJointsIkSolver::solve` 0x1418be770, `hkaSampleAndCombineUtils::blendAdditive` 0x141889350, `hkaPose::accessBoneLocalSpace` 0x1418bce80, `hkaPose::accessBoneModelSpace` 0x1418bd380, `hkaSignedQuaternion::unpackSignedQuaternion32` 0x141fbf6d0.
- Longest: `hkaTwoJointsIkSolver::solve` 8,169 bytes, `hkaSkeletonMapper::mapPoseLocalSpaceInternal` 6,638 bytes, `hkaSkeletonMapper::mapPose` 3,376 bytes.
- Original files, with rows left: animation/splinecompressed/hkaSplineCompressedAnimation 41; playback/control/hkaAnimationControl 18; rig/hkaSkeletonUtils 16; animation/referencepose/hkaReferencePoseAnimation 16; mapper/hkaSkeletonMapper 15; animation/mirrored/hkaMirroredSkeleton 15; playback/control/default/hkaDefaultAnimationControl 13; rig/hkaPose 12; animation/hkaAnimation 11; animation/lossless/hkaLosslessAnimation 11; internal/compression/signedquaternion/hkaSignedQuaternion 10; ik/footplacement/hkaFootPlacementIkSolver 9; animation/splinecompressed/hkaSplineCompressedAnimationCtor 8; animation/util/hkaPartitionedAnimationUtility 7; rig/hkaPoseMatchingUtility 5; playback/utilities/hkaSampleAndCombineUtils 3; motion/default/hkaDefaultAnimatedReferenceFrame 3; mapper/hkaSkeletonMapperData 2; and 3 files with 4.

**24. Look, aim, reach.** Turn head and body towards something, twist the spine, hands and feet on surfaces, hair and tails that swing.
- Proof: C1 with a made-up target. In tests nobody owns the graph, so targets have to be set by hand.
- 70 functions stand alone, such as `BSReverseSpineTwistModifierUtils::modifyInternal` 0x14200dfa0, `hkbFootIkDriver::adjustGroundNormalUsingAlignFractions` 0x141727d00, `hkbTwistModifierUtils::modifyInternal` 0x141fd4690, `hkbFootIkDriver::adjustHipOrientation` 0x141726950, `BSRootTwistModifier::modify` 0x141f75580.
- Longest: `hkbFootIkDriver::doFootIk` 8,859 bytes, `BSReverseSpineTwistModifierUtils::modifyInternal` 6,470 bytes, `hkbJigglerModifier::predictiveModify` 4,208 bytes.
- Original files, with rows left: driver/footik/hkbFootIkDriver 26; custom/modifier/bslookat/BSLookAtModifierUtils 19; modifier/jiggler/hkbJigglerModifier 18; custom/modifier/bslookat/BSLookAtModifier 16; custom/modifier/bsdirectat/BSDirectAtModifierUtils 15; custom/modifier/bsreversespinetwist/BSReverseSpineTwistModifier 12; modifier/twist/hkbTwistModifier 10; driver/handik/hkbHandIkDriver 9; custom/modifier/bsdirectat/BSDirectAtModifier 9; custom/BSCustomUtils 9; modifier/gethandleonbone/hkbGetHandleOnBoneModifier 8; custom/modifier/bslimbcycle/BSLimbCycle 8; custom/modifier/bslookatcapturepose/BSLookAtCapturePoseModifier 8; modifier/footik/hkbFootIkControlsModifier 7; custom/modifier/bsdirectatcapturepose/BSDirectAtCapturePoseModifier 7; custom/modifier/bspassbytargettrigger/BSPassByTargetTriggerModifier 7; custom/modifier/bslookat/BSLookAtModifierBoneData 7; modifier/handik/hkbHandIkControlsModifier 6; and 15 files with 26.

**25. Ragdolls.** From pose to bodies and back, joints that pull towards a pose, being hit while walking, getting up, and limbs that got stuck in each other.
- Proof: No ragdoll ran in tests yet: try that first. Then C1: one of the owner's files, driven to a pose for one step. Falls: D, believable is enough.
- 32 functions stand alone, such as `hknpRagdoll::getPoseWorldSpace` 0x1418dc0e0, `hkbnpRagdollInterface::setSkeleton` 0x141736cd0, `hkbnpRagdollInterface::setRigidBodyDisabled` 0x141736ea0, `hkbPoseMatchingGenerator::deactivate` 0x1419bcb30, `hkbnpRagdollInterface::isRigidBodyDisabled` 0x141736fa0.
- Longest: `hkbRagdollDriver::driveToPose` 5,388 bytes, `hkbRagdollDriver::extractRagdollPoseInternal` 3,013 bytes, `hkbnpRagdollInterface::scalePhysicsData` 2,939 bytes.
- Original files, with rows left: physicsbridge/hkbnpPhysicsInterface 54; physicsbridge/ragdoll/hkbnpRagdollInterface 31; driver/ragdoll/hkbRagdollDriver 19; bshavok/bhkRagdollPenetrationUtil 17; generator/posematching/hkbPoseMatchingGenerator 12; physicsbridge/charactercontroller/rigidbody/hkbnpCharacterRigidBodyController 11; physicsbridge/charactercontroller/proxy/hkbnpCharacterProxyController 10; custom/modifier/bsragdollcontactlistener/BSRagdollContactListenerModifier 8; modifier/getup/hkbGetUpModifier 7; modifier/ragdoll/hkbKeyframeBonesModifier 7; modifier/ragdoll/hkbPoweredRagdollControlsModifier 6; physicsbridge/ragdoll/hknpRagdoll 6; physicsbridge/ragdollcontroller/powered/hkbnpRagdollPoweredConstraintController 5; modifier/ragdoll/hkbRigidBodyRagdollControlsModifier 5; physicsbridge/ragdollutils/hknpRagdollUtils 5; physicsbridge/ragdoll/controller/motor/hknpRagdollMotorController 5; physicsbridge/ragdoll/controller/keyframehierarchy/hknpRagdollKeyFrameHierarchyController 5; physicsbridge/penetration/hkaNpRagdollPenetrationDetector 5; and 9 files with 29.


### F. Cloth (M6.7). Nothing waits for it

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 26 | **Hair and clothes of an actor** (`cloth`) | 123 | 167 | 52 | `f4-physics: cloth.rs`, `f4-scene: cloth.rs` | nothing |
| 27 | **Let cloth fall** (`cloth-solver`) | 138 | 174 | 116 | `f4-physics: cloth/solver.rs` | cloth |
| 28 | **From bones to cloth** (`cloth-skin`) | 51 | 74 | 47 | `f4-physics: cloth/skin.rs` | cloth |

**26. Hair and clothes of an actor.** Makes cloth from a mesh, gives it the bones, moves it along when somebody is teleported, and puts the result into vertices.
- Proof: The game's own cloth was not run in tests yet: that comes first. Then C1: the state of a new cloth.
- 42 functions stand alone, such as `BSClothUtils::BSTransformSet::Teleport` 0x141dad380, `hclCharacterUtils::_calculateWorldDelta` 0x141dde820, `hclCharacterUtils::_teleport` 0x141ddef00, `hclSimClothInstance::updateAabbs` 0x141ddab90, `hclCharacterUtils::repositionPerInstanceCollidables` 0x141dde0d0.
- Longest: `BSClothUtils::BSTransformSet::BSTransformSet` 6,152 bytes, `BSClothUtils::BSTransformSet::notifyEndAccess` 4,096 bytes, `BSClothExtraData::TeleportToMatchBoneTransform` 2,657 bytes.
- Original files, with rows left: bshavok/BSClothUtils 53; bshavok/BSClothExtraData 30; world/hclWorld 19; cloth/hclClothInstance 11; simcloth/hclSimClothInstance 9; utilities/character/hclCharacterUtils 8; utilities/instantiation/hclInstantiationUtil 8; buffer/hclBufferDefinition 4; utilities/constraintstiffness/hclConstraintStiffnessModelUtil 3; cloth/hclClothData 3; buffer/hclBuffer 3; transformset/hclTransformSet 3; buffer/scratchbuffer/hclScratchBuffer 3; buffer/shadow/hclShadowBuffer 3; simcloth/hclSimClothData 2; state/hclClothState 1; container/hclClothContainer 1; buffer/scratchbuffer/hclScratchBufferDefinition 1; and 2 files with 2.

**27. Let cloth fall.** Particles with links that stretch, bend and stay near the skin, collisions with capsules, planes and the ground, and wind.
- Proof: C1: one step of each rule alone, then whole cloths. No other slice has so many functions that stand alone.
- 98 functions stand alone, such as `hclSimulateOperator::_updateNormalsCpu` 0x141ebe610, `hclTaperedCapsuleShape::getClosestPoint4` 0x141f8e660, `hclLandscapeUtil::releaseStuckParticles` 0x141fb8810, `hclSimulateOperator::_transferMotionTaskCpu` 0x141fb79d0, `hclTaperedCapsuleShape::getClosestPoint` 0x141f8e360.
- Longest: `_iterateCollidables` 18,640 bytes, `hclSimulateOperator::executeCpu` 3,033 bytes, `hclSimulateOperator::_updateNormalsCpu` 2,997 bytes.
- Original files, with rows left: constraint/localrange/hclLocalRangeConstraintSet 20; constraint/localrange/hclLocalRangeConstraintSetCpu 16; operator/simulate/hclSimulateOperatorCpu 14; utilities/landscape/hclLandscapeUtil 11; operator/simulate/collideandsolve/hclcollideandsolvetaskcollect 11; collide/shape/taperedcapsule/hclTaperedCapsuleShape 8; constraint/volume/hclVolumeConstraintMx 7; constraint/boneplanes/hclBonePlanesConstraintSetCpu 6; utilities/landscape/hcllandscapeutilcollidewithconvex 6; collide/shape/capsule/hclCapsuleShape 5; action/simplewind/hclSimpleWindAction 5; constraint/bendstiffness/hclBendStiffnessConstraintSet 5; constraint/volume/hclVolumeConstraintMxCpu 5; bshavok/hclBSClothParameterizedWindAction 5; collide/shape/plane/hclPlaneShape 4; collide/shape/sphere/hclSphereShape 4; constraint/hclConstraintSet 4; constraint/bendlink/hclBendLinkConstraintSet 4; and 18 files with 34.

**28. From bones to cloth.** The seven operators that the files have: skin to the bones, copy, gather, move fixed particles, and turn the mesh into bones. Most machine code is one loop, unrolled for many cases.
- Proof: C1: the same vertices for the owner's cloth in a random pose.
- 42 functions stand alone, such as `hclObjectSpaceDeformer::_buildCompositeMatricesSubsetCpu` 0x141fb4ca0, `hclObjectSpaceDeformer::_buildCompositeMatricesCpu` 0x141fb2c50, `hclGatherSomeVerticesOperator::_execute_float_PN` 0x141e26bf0, `hclGatherAllVerticesOperator::_execute_float_PN` 0x141e264f0, `hclCopyVerticesOperator::_execute_float_PN` 0x141e279a0.
- Longest: `hclObjectSpaceDeformer::_buildCompositeMatricesSubsetCpu` 8,517 bytes, `hclObjectSpaceDeformer::_buildCompositeMatricesCpu` 8,266 bytes, `hclObjectSpaceDeformer::_objectSpaceDeformCpu` 2,820 bytes.
- Original files, with rows left: operator/vertexgather/hclGatherAllVerticesOperatorCpu 8; operator/vertexgather/hclGatherSomeVerticesOperatorCpu 8; operator/vertexcopy/hclCopyVerticesOperatorCpu 8; operator/objectspaceskin/hclObjectSpaceSkinOperatorCpu 8; operator/deformer/objectspacedeformer/hclobjectspacedeformercpu 6; operator/moveparticles/hclMoveParticlesOperatorCpu 6; operator/hclOperator 6; operator/objectspaceskin/hclObjectSpaceSkinPNOperatorCpu 5; operator/meshbonedeform/hclSimpleMeshBoneDeformOperatorCpu 5; buffer/usage/hclBufferUsageTracker 5; operator/deformer/objectspacedeformer/hclObjectSpaceDeformer 4; transformset/usage/hclTransformSetUsageTracker 3; operator/hclOperatorDispatcherCpu 1; operator/meshbonedeform/hclSimpleMeshBoneDeformOperator 1.


### G. Close what needs no port

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 29 | **What the reader of files answers** (`close-files`) | 249 | 1,108 | 56 | none | nothing |
| 30 | **What the library answers** (`close-library`) | 273 | 449 | 53 | none | the slices that use it |

**29. What the reader of files answers.** Descriptions of classes, registries, and Havok's own loader. `f4_formats::hkx` does all that. Beside it the writer, which only saves meshes, and copying graphs.
- Proof: Section 2 has the rows with a proof. For the others decide about saving meshes first (see "Questions").
- 76 functions stand alone, such as `hkMemoryResourceContainer::destroyResource` 0x141ef88c0, `hkMemoryResourceContainer::destroyContainer` 0x141ef8b90, `hkClassMember::getAlignment` 0x1417c4860, `hkClass::retrieveMember` 0x1415002c0, `hkDataObjectNative::assign` 0x1417da760.
- Longest: `hkObjectCopier::saveExtras` 3,838 bytes, `hkObjectCopier::saveBody` 3,010 bytes, `hkBinaryPackfileWriter::writeAllObjects` 2,284 bytes.
- Original files, with rows left: serialize/data/native/hkDataObjectNative 94; serialize/resourcedatabase/hkResourceHandle 30; constraint/classes/reflections/hkpConstraintAtomReflection 30; reflection/hkClass 29; reflection/util/hkVariantDataUtil 27; serialize/packfile/hkPackfileWriter 17; serialize/util/hkSerializeUtil 16; classes/reflections/InternalhkcdDynamicTreeStoragesReflection 15; serialize/copier/hkObjectCopier 14; classes/reflections/hkbStateMachineReflection 12; reflection/hkClassMemberAccessor 12; classes/reflections/InternalhkcdStaticTreeStoragesReflection 12; reflection/hkClassMember 11; serialize/packfile/binary/hkBinaryPackfileWriter 10; classes/reflections/InternalhkcdDynamicTreeReflection 10; classes/reflections/hkbSequencedDataReflection 9; serialize/util/hkBuiltinTypeRegistry 9; serialize/util/hkLoader 9; and 355 files with 742.

**30. What the library answers.** Texts, matrices, sorting, streams, start of the system, and what is left of debug output and NvFlex.
- Proof: `std`, `glam`, or dropped. Do it last, when it is clear what is still called. The exception is `hkPseudoRandomGenerator`: random choices of graphs come from it, so it belongs to slice 19 or 21, whichever is first.
- 144 functions stand alone, such as `hkLineSegmentUtil::capsuleCapsuleManifold` 0x141890ac0, `hkQuaternionf::setFromEulerAngles` 0x14169a360, `hkQuaternionf::setSlerp` 0x14169b100, `hkMatrix3f::diagonalizeSymmetricWarmStart` 0x14169d380, `hkMatrix3f::diagonalizeSymmetric` 0x14169cf80.
- Longest: `hkMatrixfNm::invert` 2,407 bytes, `hkLineSegmentUtil::capsuleCapsuleManifold` 1,936 bytes, `hkMatrixDecompositionImpl` 1,889 bytes.
- Original files, with rows left: container/string/hkString 25; container/string/hkStringBuf 21; math/matrix/hkMatrix3f 20; nvflex/Debris 16; types/geometry/localframe/hkLocalFrame 15; container/string/hkStringPtr 13; system/io/oarchive/hkOArchive 13; system/io/platform/win32/hkWin32FileSystem 12; system/io/writer/buffered/hkBufferedStreamWriter 12; math/quaternion/hkQuaternionf 11; math/qstransform/hkQsTransformf 11; object/HkReferencedObject 10; container/array/hkarray 10; container/pointermap/hkMap 10; system/io/reader/buffered/hkBufferedStreamReader 10; system/io/writer/array/hkArrayStreamWriter 10; container/string/hkUtf8 10; system/io/platform/win32/hkWin32StreamWriter 10; and 70 files with 210.


## 5. Rules for the ledger

The first eight say who can reach a function, the others what its code does. All look at the machine code and the real names from the program database. They were applied in this order, each to what the ones before it left.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| unreached | `dropped` | 5,926 | Cannot be reached from any function outside of these ledgers that is not `dropped`, nor from start-up code. Ways are calls, jumps, addresses that code takes, and pointers in named data and tables. Start-up code that only describes a class counts only if the description is reached |
| registry | `dropped` | 3,990 | As above, but the table of all classes leads only to the 332 that `f4_formats::hkx` knows; and a method counts only if something that is reached makes an object of its class, or of one that extends it. "Makes" means: uses its table of virtual functions, outside of destructors |
| lua | `dropped` | 998 | As above, without the functions of `hkbInternal` and `hkbLuaBase` |
| snapshot | `dropped` | 56 | As above, without `SaveSnapshot` |
| formats | `dropped` | 738 | As above, without the readers and writers of tagfiles, XML and old versions |
| debug | `dropped` | 116 | As above, without these classes |
| memory | `dropped` | 193 | As above, without the allocators |
| flex | `dropped` | 242 | As above, without `NVFlex`, and the start and end of its variables |
| empty | `dropped` | 184 | The whole code is one return |
| destroy | `generated` | 550 | Destructors that only call others, free memory, count down references, and write zeros or tables of virtual functions into the object itself |
| describe | `generated` | 827 | The four functions that Havok has for each class it can load: fill its `TypeInfo`, find its table, make it ready after loading, destroy it. Only if they store nothing but tables and addresses |
| exit | `generated` | 46 | What is handed to `atexit`, with the conditions of `destroy`, but for globals |
| start | `generated` | 43 | Start-up code that makes only that, or calls the registration of a class, which keeps its row |
| container | `generated` | 99 | Members of arrays, hash tables, trees, arenas and smart pointers that add, remove, copy, grow or clear. Without functions of the caller, without reading a constant, storing no number but 0 and the mark of an empty `hkArray`, and calling nothing but the like |
| copy | `merged` | 118 | From the same line of the original source, or the same member of the same template, with the same instructions, registers and numbers, and the same code in all that it calls. Tables of virtual functions may differ |

A row that is `merged` names one that is still `todo`. `tools/checking/merged.py` finds the same instructions and numbers in all 118 pairs.

**What stays `todo` although it looks the same:**

- Destructors that do something, or that no rule could prove: 294, such as those of `bhkWorld`, `bhkNPCollisionObject` and `hknpWorld`, which change more than themselves.
- Constructors, as the numbers that they store may be written nowhere else. That includes start-up code for constants such as `fCosAngleToleranceG`.
- Functions that get an object ready after loading and store more than tables, often a number (125).
- Lists of listeners (`hkSignal`): who is told first is a design of ours to make. Only copies were merged.

### How the ways were checked

The graph has every function, 157,000 pieces of code that no list has (blocks for exceptions and ends of functions), and 209,000 pieces of named data.

- A first version did not have those pieces. It took 292 more rows for dead, as it missed calls from there. They are in now.
- A first version also took all start-up code for harmless. But Havok's singletons put themselves into a list, so only code that describes a class waits for its description now.
- **Against the graph:** all bytes of the executable were searched for the address of each of the 5,959 unreachable functions, as a pointer at any place, and as a distance from any place in the code. There is no pointer that the graph does not know. Five places looked like a call from living code by their first byte, but no instruction begins at any of them.
- For each later rule, every reference from living code into what it drops was listed and read, not only a sample: 59 rows for `registry`, 5 for `lua`, 1 for `snapshot`, 27 for `formats`, 85 for `debug`, 138 for `memory` and 10 for `flex`.

### How the rules were checked

For each rule 50 random rows were drawn and read. For the first eight that is who refers to the function, for the others all calls and every write to memory, and for copies each difference to the other function. Then another 50 were drawn from what the final rule covers. `exit` has 46 rows and `start` 43: all were read. **In the final samples, all rows were right.**

What the first ones, and reading all references, found:

| Rule | Found | Repaired by |
|---|---|---|
| container | 1 of 50: `hkMinHeap` of the task queue compares priorities, which is work | The type is out of the list |
| debug | None in the samples. Among all references, two functions of `hkOstream` (0x14174cd20, 0x14174ceb0) are also called where graphs are copied and meshes saved | Both are `todo` again |
| registry | None. `hknpGridSpaceSplitter::getCellIdxImpl` has three living callers and looked wrong, but no object of the class can exist: its only constructor has no caller | Names of tables that the linker joined are all looked at since |

**Limits.** Calls through a pointer are not followed to their target; a function that is in a table counts as reached if the table is. Whether the game ever calls it there was not asked, so some of what is left may be dead too. "No file has the class" is from `notes/1-hkx.md`, for the game and its six add-ons.
The sizes of samples were drawn before the 33 rows of other branches were taken out.

### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rule was final.

**unreached**, 5,926 rows

- first: 1402577d0 1414d2a20 1414ffcd0 141660980 14166cfe0 141701b80 1417390e0 14175ca10 1417c95e0 14187cc30 1418c5e50 1418da8b0 141918310 141948f90 14195d9a0 141963d30 141978440 1419d1190 1419f7210 1419fc380 141a10380 141a399c0 141a3b090 141a3eb90 141a41e90 141a4a910 141a60590 141a6bf60 141a740d0 141a86410 141a894f0 141aa9cc0 141ab8ea0 141ac35d0 141ac37c0 141da5810 141dbf9e0 141dbfc40 141e03ed0 141ec9ac0 141edd4c0 141ee9be0 141f42880 141f80f80 141f81280 141f94020 141faa390 141fc1740 142013490 142aea9c0
- final: 140273800 140639670 1414def60 1415448e0 1415d4f10 1416ce880 14177d500 1417d03e0 14180e430 14182d8f0 14187cc30 1418a8a60 1418b7230 1418ba770 1418e48f0 1418e7a80 1418f2130 1418f3560 141929320 1419768b0 1419b83b0 1419d9850 1419f8b60 1419fef20 141a16db0 141a39170 141a3fbe0 141a48430 141a4a6a0 141a77af0 141a8eff0 141a90e70 141a93b90 141aa11a0 141ab9cd0 141abcd00 141ac5700 141d92ff0 141da3020 141da8b90 141de20b0 141dfa880 141e521c0 141ec3100 141ec4010 141f4b680 141f60730 141f8ccd0 141fb2010 141fc1d90

**registry**, 3,990 rows

- first: 1417382f0 1418c3b50 1418ec320 1418ec9a0 1419b18a0 1419c5910 141a5eb50 141a5f810 141a663b0 141a7a450 141de46a0 141de55c0 141de7170 141debb00 141def7f0 141df5e90 141e03d60 141e06d70 141e12b70 141e12bf0 141e36c40 141e44900 141e499a0 141e6edd0 141e9f140 141eb3f60 141eb4db0 141ec08d0 141ed0150 141ed5770 141ed9190 141ef4df0 141f350e0 141f5d590 141f5ddb0 141f6acc0 141f7fa50 141f94cb0 141f9d330 141fd4500 1420169c0 142ae5970 142ae94d0 142b00be0 142b05570 142b05960 142b0c290 142b0cab0 142b0d6e0 142b10e10
- final: 14176aa40 14176ab90 1418ec9f0 1419410d0 1419f8920 141a5bfa0 141a5e8c0 141a66390 141a82c30 141a83030 141de3910 141de55c0 141de6040 141de60a0 141de9810 141deaa10 141dee640 141deea60 141df6560 141dfed50 141dff270 141e01560 141e04130 141eb8f80 141eb97b0 141ebac60 141ec08b0 141ecf460 141ef52a0 141f21430 141f51970 141f59ce0 141f5b4c0 141f6ad20 141f6c020 141f730b0 141f8cca0 141fa1390 141fac410 141fca110 142014200 142ae7af0 142afbc10 142b00b00 142b02310 142b03330 142b09840 142b09fe0 142b0d610 142b144d0

**lua**, 998 rows

- first: 141a03be0 141a04d70 141a076a0 141a08ae0 141a0ace0 141a0c240 141a0e390 141a0fe90 141a107a0 141a19960 141a1b080 141a1b390 141a20920 141a20e40 141a21f40 141a226f0 141a22850 141a22890 141a22950 141a23070 141a23160 141a23380 141a242c0 141a242e0 141a24630 141a251e0 141a25600 141a25b00 141a26ca0 141a29680 141a2aae0 141a2bf10 141a2c4b0 141a2c7c0 141a2edc0 141a36b40 141a42b50 141a4a1f0 141a4aba0 141a4aef0 141a57f70 141a582c0 141a583a0 141a588d0 141a590d0 141a597e0 141a59dc0 141a5a220 141a5aef0 141a5af60
- final: 141a02c90 141a05240 141a06510 141a07080 141a07250 141a075f0 141a080b0 141a0bea0 141a0bf30 141a0c0a0 141a0c660 141a1baa0 141a1c240 141a1e4f0 141a1fa50 141a20ae0 141a21180 141a21b40 141a22030 141a226f0 141a22790 141a23dd0 141a24a30 141a24ed0 141a25340 141a25350 141a25a10 141a281b0 141a29680 141a2bbe0 141a46500 141a489d0 141a49880 141a49a80 141a49f80 141a4a400 141a4ad60 141a4e9f0 141a4f2f0 141a4f3f0 141a54cb0 141a570f0 141a572d0 141a578f0 141a58710 141a59060 141a596d0 141a59cd0 141a5a220 141a5a8a0

**snapshot**, 56 rows

- first: 1414bc970 14165ddb0 14165e0a0 14165e2c0 14165e4e0 14165ec10 1416617b0 1416617c0 141661820 141661830 141661890 141663e40 1416665c0 141666740 1416730d0 141684850 141685aa0 141686000 1416866b0 141686b20 1416870e0 14168e440 14174cba0 141d71ff0 141dd7790 141dd7e40 141dd8240 141dd8290 141dd8ac0 141dd8e00 141dd8e60 141dd9060 141e05cd0 141e05d80 141e05de0 141e05df0 141e05e10 141e05e70 141e25510 141e25630 141e25670 141e25680 141e25830 141e25a70 141e25ad0 141e25ae0 142ae8400 142b12eb0 142b13210 142b136b0
- final: 1414bc970 14165ddb0 14165ddd0 14165e0a0 14165e2c0 14165e4e0 14165ec10 1416617b0 1416617c0 141661820 141661830 141661890 1416665c0 141666740 14166f750 141683e70 141684850 1416866b0 141686b20 1416870e0 14168e440 141d71ff0 141dd7790 141dd7e40 141dd8290 141dd8ac0 141dd8e00 141dd8e60 141dd9060 141e05cd0 141e05d80 141e05de0 141e05df0 141e05e10 141e05e70 141e25480 141e25510 141e25630 141e25670 141e25680 141e25830 141e25980 141e25a70 141e25ad0 141e25ae0 142ae8400 142b0e0d0 142b12eb0 142b13210 142b136b0

**formats**, 738 rows

- first: 1415013f0 1417ca6f0 1417cbad0 1417cd4e0 1417cf540 1417cf750 1417cf800 1417cfa10 1417d1b70 1417d1dc0 1417d2040 1417d22e0 1417d2da0 1417d3f40 1417d4160 1417d41d0 1417d47e0 1417d4cc0 1417d5260 1417d6430 1417d6750 1417d7070 1417d7670 1417d7680 1417d8080 1417d81d0 1417ddb60 1417e2b90 1417e8850 1417ea2f0 1417edaf0 1417ef7b0 1417f0e40 1417f1320 1417f2570 1417f7400 1417f88c0 1417facb0 141935b60 141935f20 141936050 141936170 141936920 14193b260 14193f120 14193f690 141940d00 1419437b0 141943f50 1419ec0e0
- final: 1417c9130 1417cf280 1417cfb20 1417cfcf0 1417cfdb0 1417d1a40 1417d1da0 1417d2190 1417d2510 1417d2680 1417d2a90 1417d3110 1417d35f0 1417d3f90 1417d3fb0 1417d4150 1417d41d0 1417d4460 1417d4760 1417d47c0 1417d4bc0 1417d4e00 1417d5b40 1417d5ee0 1417d7060 1417d7190 1417d7690 1417d7ba0 1417dd950 1417e9460 1417ec890 1417f31d0 1417f6430 1417f6ff0 1417f72f0 1417fae50 141935b80 1419368c0 1419368f0 1419381b0 141940d00 141941100 141941dc0 141941f10 141941f30 1419423a0 1419445b0 1419ebf90 142ae69d0 142ae6a90

**debug**, 116 rows

- first: 140635090 140635610 140635620 140635760 1406357d0 140635890 1406359b0 140635d30 140635da0 1414b2500 1414b28c0 1414b2a10 141699270 14174cb40 14174ceb0 14174d000 14174d0b0 14174d150 14174d1a0 14174d2c0 14174d320 14174d3a0 14174d620 14174d710 14174d820 14174da80 14174e080 14175afe0 141772910 141772a20 141773040 1418e2ac0 1418e2b20 1418e2fc0 1418e4b60 1418e4d50 1418e52a0 1418e7380 1418e9bb0 1419972b0 1419972e0 1419972f0 1419973e0 141997430 141997440 1419d1be0 1419d2140 141dc92c0 141dc93f0 141dc9400
- final: 140633bd0 140635760 1406357a0 140635890 1406359b0 140635d20 140635d30 140635d80 140635d90 1414b2a10 1414cf1a0 141699200 141699270 1416ddf70 1416ddfb0 1416de340 14174cd20 14174d000 14174d100 14174d260 14174d3a0 14174d620 14174d710 14174d820 14174df30 14174e0f0 14175afe0 14176fd80 141772a20 141773040 1418e2b20 1418e2bf0 1418e4b40 1418e4b60 1418e5010 1418e7410 1418e8340 1418e9bb0 141997280 1419973e0 141997440 1419d1870 1419d1eb0 1419d2140 141dc92b0 141dc9380 141dc9400 14200b020 14200b1a0 142ae19c0

**memory**, 193 rows

- first: 141504d90 141504dc0 141504e00 141504e50 141504ec0 1415050d0 141505350 1415053a0 141506b70 141506c30 141506d80 14174c9c0 14174cab0 1417fb130 1417fb1c0 141a7ea10 141a7ea70 141a7ea90 141dbc650 141dd6350 141dd63a0 141dd64c0 141dd67c0 141dd6b60 141dd6b80 141dd6b90 141dd6c70 141dd6cc0 141dd6cf0 141e20980 141e20c20 141e20ea0 141e20fc0 141e21170 141e21210 141e214c0 141e21570 141e21680 141e21b10 141e22330 141e22580 141e22760 141e22e20 141e230e0 141e237e0 141e23a60 141e23b80 141e23e30 141e24150 141e24850
- final: 140633590 1414ae8c0 1414ae8e0 141504e80 141504ec0 141504ff0 141505190 141505350 141505440 141506b70 141506d80 141506f20 1415077f0 14174c9a0 14174c9c0 14174cab0 1417fb150 141a7ead0 141a7eb10 141a7eb30 141a7eb80 141dbb070 141dbbd70 141dbbe20 141dbc0b0 141dbc650 141dbc880 141dd6350 141dd63a0 141dd6a50 141dd6bf0 141e20830 141e20900 141e20940 141e20ea0 141e20fc0 141e21040 141e21050 141e21d90 141e21e10 141e21f70 141e22330 141e22450 141e224c0 141e22590 141e225c0 141e23290 141e23e30 141e240e0 141e24550

**flex**, 242 rows

- first: 1402553c0 140255670 140257fb0 14025a620 14025ba00 14025bda0 14025c300 14025cae0 14025ce00 14025f0f0 14025fa40 140261300 140264090 1402648e0 1402650e0 1402655c0 140265650 1402660a0 140266330 140267a00 140268b40 140269db0 14026aa80 14026c040 140270450 140271510 140276fe0 140277800 140279e10 14027a0a0 14027c150 14027d1e0 14027e350 14027eab0 14027f690 14027f7d0 14169e520 1429bd1d0 1429bd480 1429bd4e0 1429bd5b0 1429bd760 1429bd9f0 1429bda80 1429bdaa0 1429bdbd0 1429be4e0 142b60fa0 142b61000 142b61750
- final: 140255670 1402578a0 14025a320 14025a4a0 14025a620 14025aa20 14025bc80 14025c5f0 14025c9c0 14025e360 140261300 140263af0 140263c60 140264110 1402645c0 1402654f0 1402660a0 1402667d0 1402680a0 140268430 140268d50 1402690d0 14026ad40 14026b220 14026c160 14026c370 14026c710 140274b10 140276fe0 14027bb30 14027f690 14027f930 1429bd190 1429bd1d0 1429bd1f0 1429bd3f0 1429bd4a0 1429bd4e0 1429bd6e0 1429bd9f0 1429bda60 1429bda80 1429bdaa0 1429bdac0 1429bdde0 1429bde20 142b60ec0 142b60f20 142b613e0 142b61530

**empty**, 184 rows

- first: 140259830 14026a8c0 14026a910 140630a10 140633430 140635490 140635980 140635b20 140635b30 140635b40 140635b50 1414d4610 14171d470 14171d480 14171d560 14171d5f0 14171d6c0 141720910 141720920 1417644f0 141769bc0 1417c2af0 1418a4eb0 1418d41d0 1418f9610 1418f9620 141938700 141938710 141938790 1419387a0 1419c82d0 1419c8330 1419c83a0 1419cedc0 141d7bd70 141d7bd80 141d9fa20 141d9fa30 141da5510 141db9720 141dc8c60 141dc8d80 141dc91a0 141dcc070 141dcde70 141dcdee0 141dd5f30 141e27360 141fbfdb0 142035240
- final: 14005b670 14005b680 140259890 14026a8b0 14026a910 140630850 140633430 140633ad0 140635ab0 1414d3290 1414d32a0 1414de1e0 141655e00 14165ae70 1416b87a0 1416b88e0 14171d530 14171d550 14171d570 14171d6b0 14171d6c0 1417644f0 141769bb0 1417744f0 141778da0 14179dba0 1417da9e0 141938740 141938760 141938780 141938790 1419c82b0 1419c8310 1419cede0 141d8bbc0 141d9fa20 141d9fa40 141db4520 141dc8d80 141dc9000 141dcde70 141dcde80 141dcdea0 141dcded0 141dd5e30 141dd5f30 141e16b60 141ebffe0 141f78340 141f8d6f0

**destroy**, 550 rows

- first: 140066350 140261600 1414b1c30 1414cf950 1414cff90 1414d6840 1414d8570 141505d30 141570e20 14171e510 14171ea90 141739890 1417c7d70 1418941d0 1418a22c0 1418a2320 1418a4790 1418afce0 1418ce380 1418ce3e0 1418d1610 1418d3130 1418de970 1418f60e0 14191c5d0 141963c50 14198b780 14198bb80 1419c0b10 141a73fc0 141db2020 141dc7250 141ddd870 141ddf7a0 141de17e0 141de77f0 141df41c0 141df9e80 141dfcd50 141e142b0 141e18b50 141e18b90 141ed4a00 141edee10 141ee8870 141ee8dc0 141eef870 141ef0c90 141f75ae0 141fd4c40
- final: 14005a8b0 140630630 140643840 1414b9f20 1414cf460 1414cf760 1414cf9f0 1414cffd0 1414d6710 1414d6750 1414e0e40 14151eca0 141570e20 1415d9420 1415d94f0 14171ca50 14171ea40 141749df0 141750920 14176a030 14176afb0 141877d70 141879c70 1418a4790 1418da120 1418dc000 1418fdb50 14192d0f0 141941660 141963c50 14198e3f0 1419b4fa0 1419beaa0 141a75100 141d93dc0 141d9fa00 141da1be0 141dcd540 141de54c0 141dfa5d0 141dfbbd0 141e17ed0 141ed25e0 141ee5850 141ee9f40 141eec130 141f66f40 141f672d0 141f8c690 141fadf40

**describe**, 827 rows

- first: 1414d8440 14174c710 1417b9d40 1417c2670 1418ba9d0 1418e1ce0 1418e2390 1418e23b0 1419b5880 1419b5d90 141a83ca0 141a97420 141a97720 141de1150 141de1de0 141de1e30 141de2a80 141de3400 141de3de0 141de40f0 141de5d20 141defc50 141defca0 141df00f0 141df0dd0 141df15e0 141df1890 141df2160 141df2bd0 141df3890 141df3920 141df3b30 141df4d60 141dfa310 141dfa3a0 141dfba60 141e040a0 141e070a0 141e12600 142ae1db0 142ae2d00 142ae57e0 142ae85e0 142af9630 142afb830 142b075f0 142b083a0 142b0d1b0 142b0f700 142b14260
- final: 1417c2670 1418b8d20 141986110 141996bc0 141996c60 1419b3bf0 1419b5f60 1419c8290 141a5fa00 141a6a440 141a83d20 141de3dd0 141de4c20 141de5320 141de56d0 141de72f0 141de73a0 141dea0a0 141dea200 141dea210 141dee310 141dee3d0 141df0080 141df0ad0 141df10b0 141df1100 141df1280 141df16d0 141df2a40 141df3310 141df3860 141df38d0 141df3b40 141dfb880 141dfbab0 141dfc020 141e000d0 141e00b70 141e04070 141e070b0 141e12850 142ae47c0 142ae9310 142af9630 142af9f10 142affae0 142b06c60 142b070a0 142b0bad0 142b13460

**exit**, 46 rows

- all: 142b529b0 142b529c0 142b529d0 142b52a00 142b52a50 142b60bf0 142b703f0 142b70510 142b70740 142b70750 142bfc050 142bfc060 142bfc070 142bfc080 142bfca70 142bfca80 142bfca90 142bfcaa0 142bfcab0 142bfcaf0 142bfcb20 142bfcb30 142bff9b0 142bff9c0 142bff9d0 142bff9e0 142bffb00 142bffb60 142bffe70 142bfff10 142bfffa0 142c00000 142c00110 142c00120 142c00430 142c00460 142c00470 142c00760 142c008f0 142c00900 142c00a20 142c00a30 142c00a40 142c00a50 142c00aa0 142c00ab0

**start**, 43 rows

- all: 1429a2a90 1429a2ac0 1429d9e10 1429d9ea0 142af7300 142af7330 142af7360 142af7390 142af73b0 142af73d0 142af7450 142af74e0 142af7510 142af7540 142af7570 142af7910 142af7930 142af7950 142af7970 142af7a10 142af7a30 142af7aa0 142af7ed0 142af7f00 142af7f70 142af83d0 142af8600 142af88c0 142af8c10 142af8c30 142af8c90 142af8cb0 142af9270 142af9330 142af9340 142b149e0 142b14a10 142b14a40 142b14a70 142b14ce0 142b14d50 142b14d70 142b14dd0

**container**, 99 rows

- first: 14005d030 140065150 140065230 140066ae0 140066b40 140259f10 140259f20 14025d170 14025d1d0 14025d440 140270660 140273450 140639f50 14063a5a0 140643320 141541d90 141577f50 1416dc970 1416e6080 1416e7c10 141739820 1417641c0 1417c8d30 1417c8d60 1417c8e20 1417e2910 1417e2940 1418e1f40 1418f09f0 141994a30 141d77fe0 141d780a0 141d78160 141d7b510 141d7b590 141d7b5e0 141d7c9c0 141d82a40 141da4480 141da91c0 141da9d20 141da9dd0 141daa0c0 141daa2e0 141daa8c0 141db2f70 141db7a60 141db8a50 141dc7ab0 141dd3580
- final: 140063590 140065150 140065230 140066ae0 140066df0 14025d170 14025d1d0 140260ee0 140270660 1402709b0 1402733d0 140273450 140643320 141541d60 141577f50 141577f80 1416dc770 1416dc970 1416e5da0 141739820 1417c90b0 141837dd0 1418e1ea0 1418e1f40 1418e7210 141984230 141d6b550 141d6b730 141d77fe0 141d78160 141d7b510 141d7b550 141d7b590 141d7bcb0 141d7c7d0 141d7c9c0 141d830e0 141d93840 141d94da0 141da1d50 141da4480 141da8150 141da9dd0 141daa2e0 141db2640 141db3000 141db7a60 141db8b20 141dc78f0 141dc8420

**copy**, 118 rows

- first: 14063ee00 1414c77a0 1414c7890 1414d29c0 1414d3890 1414d3a30 1414d3b10 1414d3cd0 1414d4560 1414d5db0 1414d6ec0 1414d6ee0 1414f88c0 141750400 141750b10 141750bd0 141750bf0 1418d8ce0 1418da790 1418dae00 141a6f4b0 141a736c0 141a73750 141a741b0 141a741c0 141a744b0 141a744d0 141d75750 141d76210 141d76320 141d7d1b0 141d7d1e0 141d7daf0 141d7db30 141d7db90 141d7dbb0 141d834b0 141da1060 141da4e30 141db4fc0 141db4fe0 141dcda40 141dce050 141dce310 141dd5990 141e1fb60 141e1fb70 141e1fec0 141e1fee0 141e1ff00
- final: 14063ee00 1414c7710 1414c7860 1414c7890 1414d36f0 1414d3890 1414d3a30 1414d3b10 1414d4560 1414d5e40 1414d6b70 1414d6ec0 1414d6f20 141571d30 141750400 141750520 1418d8fc0 1418da790 1418dae00 141a6f4b0 141a70cf0 141a73750 141a741a0 141a74490 141a744b0 141a744d0 141d75410 141d76290 141d7d1b0 141d7d1c0 141d7d1e0 141d7daf0 141d7db30 141d7db90 141da1060 141da4e30 141db4fe0 141dcce90 141dcda40 141dce050 141dd4b70 141dd4ce0 141dd55c0 141dd5830 141e1f0f0 141e1f180 141e1fb50 141e1fb70 141e1fec0 141e1fee0

### For `DECISIONS.md`

> **Bulk rules for Havok (14,126 rows).** What cannot be reached from the rest of the game is `dropped`, by following every call, address and table in the executable. Classes of Havok that no file of the game has count as unreachable, as do its scripts, whose Lua state nothing makes, its other file formats, debug output, allocators and NvFlex. Each row has its reason. Destructors, loaders of classes, start-up code and containers that do nothing else are `generated`, as for the AI.

The tools are in `f4-private`, branch `claude/2-map-havok`, `tools/reading/`: `graph.py`, `sweep.py`, `body.py`, `rules.py`, `digest.py` and `plain.py`. They fit other folders as well: `Sweep([...])` takes any ledgers.

## Records

- **Marked** with `cargo xtask mark -` from a list of 54 lines: one for each rule, and `merged <address> <copies>...` for 40 functions.
- **Row for `CHANGES.md`**: no debris with NvFlex. The original has it if `bNVFlexEnable` is on.
- **Files used**: `exe pdb`, LLVM's `llvm-pdbutil`, `llvm-undname` and `llvm-objdump`, and the Python package `iced-x86`, which is only needed for the tools.

## Not tested, and open

- No function of the executable was called. Which functions stand alone follows from their code.
- The numbers "real" and "left" follow from rules, not from reading. About 1,400 rows were looked at for the 30 samples, and few others.
- Nobody read each function of a slice: expect some in the wrong one, and let the first that needs a function take it.
- Whether a `bhkWorld` can run on one thread in tests is still open (slice 15).
- `2-shapes`, `2-behavior-graph` and `2-pose-tools` were read as they were on 1 January 2027, when none of them was merged.

Questions for whoever plans:

1. **Is a mesh ever saved?** If not, `SaveBinary` of collisions and cloth can go, and with it 63 rows, most of them in slice 29. DECISIONS.md knows one console command that saves meshes.
2. **Should the game's side wait for the solver?** Slices 9 to 13 are about 590 functions and 395 KB. Slices 14 to 16 mostly need the trait `Physics`, so they could begin with a stand-in behind it.

## Slices that should follow

**4 (solids) and 5 (ground)** need only `2-shapes`, and **26 (cloth)** needs nothing. Nobody has them. Then **8 (bodies)**, on which the rest of M6.4 waits. Of E, **20 (clips)** as soon as `2-behavior-graph` is in. Part of slice 29 can be closed at any time: its first 359 rows only need the `mark` command of section 2.

