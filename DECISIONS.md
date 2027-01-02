# Decisions

What a later session needs to know and cannot see from the code. Newest last.

## Defaults from HANDOFF.md, section 4

Decided by the owner on 1 January 2027: Havok and Bethesda.net, see the end of this file. Still to be reached: Ruffle or a port of Scaleform (M8.1), Umbra (M4), audio and videos (M8.4).

**Linux** (the owner, 30 December 2026): the game should run on Linux without Proton in the end. So no code outside `f4-platform`, `f4-render` and `f4-audio` may need Windows, which holds so far: all tests run on
Linux. The owner also asked about Bevy; advice was against it, as its scene, entities and assets would replace what is ported here.

**Renderer** (the owner, 31 December 2026): `wgpu`, not Direct3D 11. The game's shaders are translated for it, see M4.

## M0, 30 December 2026

- **Crates are created with their first slice.** So far `f4-core` and `f4-oracle` exist. Empty crates would only be scaffolding.
- **`xtask` has no index.** Reading all of `build/units` and the JSON lists takes 0.4 s, so each run reads them anew and nothing can go stale.
- **`cargo xtask` always builds in release mode** (`.cargo/config.toml`), because of that reading.
- **`xtask class` uses Clang, not a parser of its own.** Definitions use inheritance, templates and size expressions. Clang reads the unmodified source for
  `x86_64-pc-windows-msvc`, with Linux system headers, `xtask/headers/` for types whose size differs, and empty files for headers that are missing.
  Measured on 1,500 random files: 425 of the source's 435 own size and offset assertions hold; the other 10 are in 5 files. Known causes of wrong offsets:
  - classes listed in `clang/layouts.json` (the tool warns);
  - members that are containers of the C++ standard library, held by value;
  - members of a Windows type that `xtask/headers/windows.h` does not have: Clang leaves them out.
- **Ledger files are one per folder of `src/`**, and per subfolder for `game`, `gamebryo`, `Havok`, `lib` and `shared` (98 files). All rows start as `todo`; no bulk rule has been used.
- **`rust_path` is the path where the item is defined**, such as `f4_core::formulas::combat::TargetScoring::initial_score`, not a re-export. `xtask ledger` looks it up in the code.
  It does not see items that a macro creates; name the macro's file or module for those.
- **Oracle objects** are in `private/oracle/`. The tests link the files listed in `crates/f4-oracle/units.txt`. They are built again when the submodule moves.
- **Compare floats bit for bit first, and hide settings from the optimizer.** With a constant exponent of 0.5, release builds replace `powf` with a square root, which differs from it in the last
  bit for some inputs. The game reads its settings at run time, so tests pass them through `std::hint::black_box`.
- **Miri is not in CI yet.** The only `unsafe` code calls C++, which Miri cannot run. Add it with the first shipped crate that has `unsafe`.
- **No `#![feature]` is in use.**

## M1

- **The game itself is the main oracle.** `f4_oracle::game` maps the owner's `Fallout4.exe` into the test process and calls its functions, so code, tables, constants and settings are
  the game's own. It runs the game's 24,634 start-up functions once, but not `WinMain`: there is no window, device, file or second thread. Imports go to stand-ins in
  `imports.rs`; one that is missing ends the test with its name and caller. The heap is ours, not the game's.
- **Tests that need the executable are `#[ignore]`d.** Run them with `cargo test -- --include-ignored`. They read `private/kit/game/Fallout4.exe`, or the file in `F4_EXE`. CI cannot run
  them, so each module also has a few plain tests with known values.
- **Maths functions such as `powf` and `sin` come from Rust in that process**, not from Microsoft's `msvcr110.dll`. Results that depend on them can differ from the real game in the last bit,
  and these tests cannot see it.
- `cargo peek <address> <kind>` prints values of the game's memory after its start.
- **Clang is pinned to 21** (`CLANG` in `xtask/src/main.rs`); CI uses `ubuntu-26.04`, which has it.
- **`crc32` is 20 lines of our own.** The `crc` crate takes slices, but the game folds case and replaces letters on the way, which an iterator does without a buffer.
- **`Name` never frees its text.** The game frees a name when its last user is gone, and the next user then sets the spelling anew. Here the first spelling stays until the program ends.
  Papyrus strings are also `BSFixedString` in the game: M9 has to decide whether they become `Name`s.
- **Names whose case matters** (`BSFixedStringCS`) become plain text, and there is no wide variant.
- **A planted error has to change results.** One in `Name` did not, as the hash kept the names apart that the comparison no longer did.

- **There is no table of all settings.** The game has 7,565. Code that needs some declares them with `settings!`: source, name, default, and what they do. Reasons: section 1 of HANDOFF.md
  forbids bulk tables, 1,096 of them are texts of the user interface, and 14 names each belong to two settings with different defaults.
- **`Game::settings::<T>(seed)` checks the names and defaults of a group against the game**, and gives both sides the same other values for a seed that is not 0. That shows errors that defaults such as
  0 or 1 hide. Each formula's test uses it.
- **Bulk rule in the ledger:** the 7,533 functions that only construct one setting and the 7,491 that only destroy one are `generated`. They were found by the virtual function table that they refer
  to, not by name.
- Loading settings from plugins comes with M3 and from INI files with M4. The game reads a missing INI number through `%f`, which rounds the default to 6 decimals; that changes 6 of the
  1,326 defaults.
- **The test of the target score no longer uses the decompiled C++**, but the game. `xtask oracle` stays for functions that cannot run there.

- **Bulk rule in the ledger: 93,401 functions are `dropped` because nothing in the executable refers to them.** The linker kept them although all their callers have the code inlined, or
  because the game stopped using them, such as leftovers of Skyrim. A function counts as used if it can be reached from the entry point or from data through any of these:
  - 32-bit relative addresses, at every byte of the code and not only in what looks like a call;
  - 8-bit jumps, also at every byte;
  - 64-bit addresses in data and in the relocation table, and 32-bit image-relative addresses in data, except the table of function sizes (`.pdata`).

  So the scan can only err by keeping too much. LLVM's disassembly of the whole code showed no reference from a used function to a dropped one, and a sample of 50 had only constructors, lambdas,
  container members and leftovers. When a caller's C++ names a dropped function, read it as the inlined code that it is.
- `CombatFormulas::GetInitialTargetValue`, the first slice, is one of those. It stays as the example that HANDOFF.md refers to.

- **Formulas are methods of the settings they use** (`f4_core::formulas`), with everything else as plain values. Where perks change a value in the middle of a formula, it takes a function that
  does it; where they change the result or an input, that is up to the caller. The tests put one stand-in perk into the game (`Game::set_perk`).
- **Formulas that take an actor, a weapon or a list of followers wait** as `todo` until these types exist, unless the actor only gives them numbers.
- **The C++ is not always exact**, so check constants against the game: it divides by 100 where the game multiplies by 0.01 (`perception`), and has a fixed 0.5 where the game reads
  `fBuildableScrapCountMultBase` (`items`). The tests found the first and reading the machine code the second.
- **Limits of random numbers in tests are exact binary numbers**, such as 0.125 instead of 0.1. With others, `proptest` rounds beyond the limit, and then a check of its own fails about once in ten million numbers, only in debug builds.
- **Tests of formulas use finite numbers only.** The original's compiler sorted undefined numbers into either branch of a comparison as it liked. Undefined results are compared.
- **`iMaxPlayerRunes` stays `todo`:** the game gives the bits of that whole number to perks as if they were a float. See what perks do with it when they are ported.
- `GetArrowWeaponSpeedMult` works out one factor once, from the settings at that time; `Bow` does so for each call.
- **Bulk rule: 9,610 functions that set up or free a constant from a header are `generated`.** Every source file has its own copy of these: angles (`DEG_…`), the scale between Havok's and the
  game's units (`bhkConvert…`), `Movement_Constants…`, `AnimationSpeedInformationConstants…`, `ISQRT_…`, names of scripts (`BSScript_Constants…`), `ScriptShared_sUserFlagConditional`, an empty
  identifier and the empty key of the streamer. Copies with the same name have the same size and code, and 60 random ones did nothing else.
- **Bulk rule: the 465 constructors and 465 destructors of default objects are `generated`.** They were found by the function they call. Default objects are forms that the code asks for by name;
  like settings, they are to be declared where they are used, once forms exist (M3).

- **`f4_core::maths` holds the game's conventions, `glam` the rest.** The game stores a rotation as three columns with a gap behind each, which is `glam`'s `Mat3A`; the decompiled C++ calls them rows.
  Angles turn clockwise, unlike in `glam`: use `rotation::from_angles`. The game's quaternion from angles is that function with order `Zyx` and the sign of y turned around; its callers pass 0 or `-y`.
- **Exact where the game approximates:** its `atan2` (off by up to 0.00002), reciprocal square roots (0.5 %; for quaternions up to 1.2 %) and tables of sines (512 steps) become the ordinary functions. The
  exception is `rotation::blend`, the game's fast `slerp`: every animation uses it and it differs from the exact one by up to 1°, so it is ported as it is.
- **Not the original's bug:** when the middle angle is exactly a quarter turn, the game's `ToEulerAngles…` give the angles of another rotation, except for `Xzy`. `to_angles` gives the right ones. No
  data depends on it as far as known; the owner agreed (`CHANGES.md`).
- Reading and writing vectors and matrices in files comes with the formats (M2). A matrix in a mesh file is stored row after row: `Mat3::from_cols_array(…).transpose()`.

- **Archives:** only `.ba2` is read. Version 1 is what the original takes; the owner's folder also has one of version 8, which is the same for textures. The original hashes letters outside ASCII with
  memory in front of a table, so it cannot find three voice files of its own archives. The port finds them.
- **Which file wins** (for the crate that will load files, `f4-platform`): archives register in the order of the settings `sResourceStartUpArchiveList`, `sResourceArchiveList`, `sResourceArchiveList2`,
  `sResourceIndexFileList`, `sResourceArchive2List`, then those of each plugin. After that, loose files of the folders in `sResourceDataDirsFinal` register, or with `bInvalidateOlderFiles` those of
  `sResourcePrefixList`. What is in no archive is looked for as a loose file. That a later registration replaces an earlier one is still to be tested.
- **The owner's files** are found through `private/data` (a link will do) or `F4_DATA`. Tests only read them. `ba2` is a second opinion in the tests and never part of a shipped crate.
- **Files are read with `f4_formats::reader::Reader`**, not `binrw` as HANDOFF.md suggests. It lends bytes without copying them and reports bytes that nothing read, which is how the tests find
  a wrong layout.
- **Text in files is UTF-8 if it is valid UTF-8, and Windows-1252 otherwise.** The original keeps the bytes and leaves it to the font.
- **`Fallout4.esm` says it has 80,196 more records than it has.** The number is only for the editor.
- **Meshes** (`f4_formats::nif`): `Block` has the class names of the files, and classes that store the same share a type. Two of the owner's files are of newer versions; the original refuses them too.
  Classes that the original could read but no file of the game has are not there yet, and their rows stay `todo`. So do the functions that save meshes: the original uses them for one console
  command and to copy animation keys in memory.
- **Scripts** (`f4_formats::script`): only version 3.9, which all of the game's files and the released compiler have. The original also reads 3.0 to 3.8. Arguments of instructions are checked as in the
  original. What it checks beyond that (two members of the same name, functions that do not fit their state) comes with the script machine (M8).
- **Materials** (`f4_formats::material`): binary version 2, and JSON, which five of the game's effects still are. Values that are missing in JSON are the original's.
- **Textures** (`f4_formats::texture`): an own reader for `.dds` in place of the crate `ddsfile`, as archives have no such header and both must come out the same. Pixels without alpha get one, because
  graphics cards do not take 24 bits.
- **Small formats**: `.tri` files with parts that no file of the game has (rectangles, labels, expressions that list vertices), lip movement before version 1, and emotions of version 1 are refused.
  The original reads them. The reader of sounds skips the byte that makes an odd part even; the original does not, but no file of the game has anything behind such a part.
- **Files that wait**: `.swf` and `.gfx` (M8, with the menus), `.lst` (M4, trees in the distance; both are empty) and
  `AnimTextData` (M6, as only the animation system knows what the lines mean). The test `no_kind_of_file_is_forgotten` lists every kind.
- **`f4`** is the program. So far it only has `f4 inspect <file> [<path in the archive>]`.
- **Bulk rule: 144 functions that turn link numbers into pointers (`…LinkObject`) of these classes are `ported` as `Nif::get`.** Of 60 random ones none did anything else.
- **Bulk rule: 233 functions of `bscore`'s memory heaps are `dropped`, and 70 of its locks, arrays and threads are `crate std`.** Of the heaps, 60 random ones were read.

## M3

- **Load order** (`f4_forms::load_order`): official add-ons in the game's fixed order, then the plugins of `Fallout4.ccc`, then masters, then the rest; within the last two first those of
  `Plugins.txt`, then others by the time of their last change. Masters then move in front of masters that build on them; other plugins stay where they are, even before one that they need.
- **What the original does not survive is an error**: plugins that build on each other in a circle (it never ends), and more than 254 plugins or 4096 small ones (it gives numbers twice).
- **Number 0 in a plugin becomes the plugin's own number 0**, as in the original. Code that reads a link must check for 0 first.
- **File lookup** (`f4_platform::files`): all archives and the loose files of the folders in the settings share one index, and what is added later wins. Loose textures always win. Without `bInvalidateOlderFiles`, a
  loose file counts only if its folder is in `sResourceDataDirsFinal`, also if no archive has it: the original sees that it is there, and cannot read it (`notes/2-start.md`, 1). Voices of add-ons are added last and so win over loose ones.
- **Names of loose files are compared without case** on every system, by searching the folder if the exact name is not there.
- **`in_folder` keeps a bug**: a path that begins with the folder's first letter but not with the folder is not searched for it, and `meshes/` with a slash does not count as `Meshes\`.

- **Forms** (`f4_forms`): `Form<T>` has what all types share, and `T` what one type has. A link is a number with the type that it should lead to; `Forms::get` looks the form up, as the original does once
  after loading. There is no pointer between forms.
- **A later record replaces the whole form**, except that a deleted form keeps its contents. Records that change only a part exist for worlds, quests and places, and wait for these.
- **Fields that nothing reads are kept in `Forms::problems`**, so a test can show that none was forgotten. Fields that only the editor uses are skipped by name.
- **A field that is too short leaves the rest of the form's values as they are.** The original fills them with zeros if the record was compressed; no code relies on that yet.
- **The game reads records in tests** (`f4_oracle::records`): `Game::load_form` makes a form, gives it a file in memory and calls its `Load`. Each type is compared for all records of the owner's plugins, the
  same with other numbers, with fields cut short, and without fields. Cut fields are left out for types where the original then shows what was in memory by chance, such as `RELA`.
- **Built-in actor values are a table in the source** (`actor_value::BUILT_IN`, 204 rows). The original has them in no data file: `ActorValue::RegisterActorValues` makes them one by one, with the names and
  flags written out in the C++, as settings are. So this is code, not a table that the owner's copy has. A test compares all rows with the executable.
- **What another record leaves of a form** is `FormType::again`. The original resets only what a class's `ClearData` and `InitializeData` do, which is nothing for globals, voices and attraction rules.
- **Conditions keep both readings of a parameter**, as a number and as a form's number. Only the function, which comes with the actors, knows which one is meant. For the same reason `has_old_actor_values` is kept:
  before version 0x4E, a parameter that is an actor value has its old number.
- **NaN equals every number in conditions** (`Comparison::holds`), as in the original, whose compiler left out the check for it.
- **A material swap with several patterns for one material** takes the first (`MaterialSwap::material`). The original goes through a table whose order comes from the addresses of the names, so it can differ each time.
- **`FormType::finish`** is for what a class's `Load` does after the last field, such as raising settings of rain and snow that are too small.
- **Room light is completed after loading** (`Fog::complete`): colors of fog that are 0 become those of the nearer or lower fog, and so does the border far away. So black fog cannot be asked for there.
- **All fields after the start of a stage of destruction belong to it** up to its end (`DSTF`), whatever they are, as in the original. A stage that there is no place for is ignored, and its fields then count for the form.
- **Wildcards keep the original's mistakes** (`f4_core::wildcard`): a `*` in the middle cannot stand for nothing at the end of the text, and a `?` goes on into the pattern, which follows the text in memory.
- **Land is not loaded at the start** (`Land`): `Forms` leaves out its 43,784 records with 1,089 points each. The original also only has what is near the player. What shows cells will read them when it needs them. The same goes for meshes to walk on (`Navigation`, 218 MB) and the 1,793,653 objects in cells (`Placed`).

## M4

- **The game's shaders are translated when the program runs** (`f4_render::shader`), from the owner's own copy: `Shaders011.fxp` has them only compiled, as `DXBC` for shader model 5. The result is WGSL and never goes
  into the repository. The SPIR-V of a ready translator would have been the other way, but `wgpu` only takes that unchecked and for Vulkan alone.
- **Registers are whole numbers**, as `DXBC` has no types: each operation reads the bits as what it needs. So nothing is lost when a shader moves bits around.
- **Shaders that divide triangles are left out**: `wgpu` has no such stages. That is 69 pairs, and 8 shaders for corners that only go before them. What they draw must be drawn without them.
- **`min`, `max` and `saturate` of what is no number**: Direct3D takes the other number, WGSL does not promise it. Functions that make sure of it changed no result, but made the shaders slow to compile, so there are none.
- **Level of detail** (`lod`, four shaders): WGSL cannot ask for it, so it is computed with the formula of Vulkan's specification.
- **Tests compare with `vkd3d-shader`**, the translator in Proton, which runs with `wine`. Both translations run on `llvmpipe`, so a shader that never ends cannot stop the screen. `wgpu` counts the bindings of a group
  from 0 on when it makes a pipeline for Vulkan; ready SPIR-V must use those numbers.
- **What the graphics card must be able to do** is `f4_render::NEEDED`. The image of normals has 16 bits for each value as in the game, which `wgpu` only allows with two features beyond the web's.
- **Constants are written by their numbers** (`f4_render::surface`): each of the game's shaders has a table that says where in its buffers it has which constant. So one function serves all shaders of a pass.
- **The images of the geometry pass are those of the game**, with the same formats, so that later passes can use the game's shaders without changes.
- **One triangle covers the screen** in the passes for light, made in a small shader of our own. The game draws a square with its own; for a picture with the same pixels there is no difference.
- **A lamp only lights what is inside its volume** (`Lamp::reach`), which is a cube that a matrix changes: for half a ball it is half of it, and for a cone its far end is wider. All of them are first marked in the stencil, while the game leaves that out for
  balls. The game's volumes are rounder, but shaders give no light between them and ours. There are two exceptions. One is a cone with more than half of all directions (two lamps in all rooms of the owner's game). The other is a ball with light left at its radius, which no lamp
  there has; the game would also light what is before it. An older version left the volumes out, and lamps with a cone, many of which do not get weaker at all until they end, lit cubes with straight edges.
- **A picture in front of a lamp** is a number in `Lights::masks`, so that lamps are plain numbers that tests can make up.
- **Light skips pixels where there is nothing**: the passes for light draw what is behind what is there (`depths::BEHIND`), and nothing is behind the farthest depth, which is 0 here. The game also draws at the same depth, with one just before the farthest. Graphics cards rounded that one up, and then the sun fell on empty pixels, which have no direction.
- **Groups of shaders are found by their place** in the package (`GeometryPass::new`, `LightPass::new`), as the game reads them one after the other. Those for depth have no name anywhere else; it is checked that they have the shaders that they should.
- **Lamps that take light away are not there** (`f4_scene::light::lamp`): the original has a flag for them, but none of the 1,065 lamps in the official plugins has it.
- **Things in cells are read when a cell is drawn** (`f4_scene::cell::things`), not with all other forms. The original also keeps them apart; all at once would need a lot of memory.
- **Shaders can read 256 bones**, as many as a vertex can name, although they say 60. 253 shapes in the owner's game have more than 60, the game sends them all, and graphics cards read them. In WGSL only what is declared may be read.
- **Factors for the size of bones are not there** (`f4_scene::mesh`): the game uses only those above 0.5, and all 16,449 shapes that have a list of them have zeros. They come back with bodies of different shapes.
- **No fog is fog with a power of 1** (`frame::Fog::default`): shaders for effects raise the thickness of the fog to its power. With 0 for both, `llvmpipe` got no number, and the whole effect was lost.
- **What a shader does not write stays as it was**: the game's shaders for mixed decals say nothing about movement. `wgpu` wants to know this beforehand, so the pass turns writing off for such images.
- **An influence of light above 1 counts as 1** (`effect_pass::Look::new`). The game keeps it in a byte, in which the 1.5 of two material files becomes 0.49.
- **At most six lamps for a surface that one can see through** (`forward_pass::pixel_geometry`): the game gives the shader six lamps, but tells it how many there are in all. With more, its shader would read numbers that belong to something else. The port says six then.
- **The color of shine is not set in the forward pass**: the game sets it (place 25), but none of its shaders for these surfaces has a place for it.
- **Drawing asks for things in a `Library`** (`f4::view::library`), which reads each file once and remembers what was not there.
- **`f4 view` writes `.bmp` files**, which need no further crate.
- **What is around things is black for now** (`light::LightPass`): the last shader wants pictures of the surroundings as cubes, which come with cells.
- **Light has no upper limit** in the images that things are drawn into, as in the game. `FinishPass` makes the colors for a screen from it.
- **Groups of the shaders for whole pictures have the order in which the game makes their objects** (`FinishPass::new`), which is not that of the numbers that it gives them. The number of constants and textures of each fits.
- **The weights for light that spreads are computed** (`finish_pass::spread`): the game has them in a table, which is a bell curve with six digits.
- **Some fields of `IMGS` have names for what shaders do with them**: `exposure` is what the game calls its white point and threshold, `toe` its radius for blur, and `average` how much the eye adapts.
- **Shadows have the values of a game without settings files** (`shadow_pass`, `Lamp::shader`): images with 2,048 pixels on each side, shadows up to 3,000 units away, two images for the sun of which the first ends 800 units away, and the smoothest edges. Settings can change them once there is a window.
- **Cones that never fade are on** (`Lamp::is_near`). In the game they are off, as its `BSShadowFrustumLight::UpdateCamerasI` takes them for ones that are too far away. Lamps that shine around do the opposite there. All three real ones shine on something that was meant to be lit.
- **A `Look` is what shaders need to know of a material**, not all that the material file has. The game's class for each kind of material became an enum, `Special`.
- **`half` makes numbers with 16 bits** (`f4_scene::land`): MIT or Apache-2.0, kept up to date, and `naga` has it anyway. Rust's own `f16` is not finished.
- **Land has its own kind of look**, `Special::Land`, and its own slots for textures. Whoever draws it adds the features that follow from its corners (`Features::fit_to`), as the game does while it draws.
- **Land has no mix with what is far away**: the game uses other shaders for that (`DISTANT_LAND_BLEND`) if the world has textures for land far away. They come with distant land.
- **The size of ground is fixed**: the game has a setting for it (`fLandTextureTilingMult`), which nobody needs to change.
- **A `Sky` has one weather**: the change from one to the next needs time to go on, so it comes later. `f4 view` shows the first weather of the climate, at noon if nobody asks for another hour.
- **The sun is not there yet in the moment in which it starts to appear** (`Sky::visible_sun`). In the game all of it is, as its comparisons leave out this moment.
- **Pixels of the sun are counted in an image** (`SkyPass::draw_visible_sun`): the game asks the graphics card how many there are. `wgpu` only promises to tell whether there are any, so they are drawn into an image of their own, which the processor reads. That costs less than 2 ms of each picture with a window, so the count of the frame before is not needed yet.
- **Windows and input come from `winit`** 0.30: Apache-2.0, kept up to date, and what most programs with `wgpu` use. It brings 72 packages on Linux and 14 on Windows, all with licences that `deny.toml` allows. It looks for Wayland and X11 when the program starts, so neither must be there to
  build it. Version 0.31 is not finished. Gamepads are not part of it; `gilrs` stays the likely crate for them.
- **The window is in the program for now** (`view/window.rs`): it has no code for one system only. `f4-platform` gets it when the game itself needs one.
- **What does not turn to the camera is prepared once** (`Canvas::prepare`): the game keeps the camera in a buffer that all shaders share, so nothing else of a thing depends on it.
- **Each thing with bones is drawn even if the camera does not see it**, because bones can move its corners anywhere. The game keeps a sphere for each bone; that comes with animations.
- **Water outside is one square for each cell** (`f4_scene::water::SQUARE`), as in the original, and is left out if all land of the cell is higher.
- **Particles are a list of their own, without nodes** (`f4_scene::particles`): a system is built from its mesh and a place, and keeps where its emitters and forces are. Once things move, it must be told where they are now.
- **Left out of the particles on purpose**: the factor that lowers how many there are if there are very many in the whole world (`fGlobalEmissionScaleS`), starting anew when time goes back, particles that are born from others that die (no file has them), and that the original looks at only some particles at a time for their bound.
- **The game loads whole meshes for tests** (`f4_oracle::scenes`): blocks that are not wanted are marked as ones that it may skip. It needs a stand-in for what gives triangles to the graphics card, and fails if a wanted class has no loader, although its message names another one.

## Plan for M6 and M8, 31 December 2026

A reader pointed out that the C++ is not portable and that calls into the executable would not carry M6 and M8. HANDOFF.md now says what is and is not done with both (its start, section 5 and section 7).

- **The first point is right**, and nothing may rest on building the C++ for these two. The oracle of built C++ is for small functions of numbers only.
- **The second was tried.** The game's own Havok and Scaleform start in the test process and do real work there: a ball falls onto a floor, and seven menus run. The old plan had not tried this, and some of it stays open:
  animation, behaviour graphs, characters, cloth, threads, drawing and sound.
- **M6 and M8 are split into steps.** The first of each brings the engine into `f4-oracle` and ports nothing.
- **Audio is no longer planned with XAudio2**, and Bink's DLL no longer as the way to videos: neither fits a Linux program without Proton.
- The code of the trial is in `private/tools/engines`: `trial.rs` and a patch for `imports.rs`. It is a sketch, not to be taken over as it is.

## Differences from the original, 31 December 2026

The owner does not want an exact copy: fixes and a faster program are welcome. HANDOFF.md, section 3, has the rules, and `CHANGES.md` lists the differences; older ones that are only in this file move there when somebody touches them. Porting still comes first, so that the
comparison with the game goes on catching mistakes.

## Corrections to HANDOFF.md

- Trap 4: `clang/names.json` gives names and addresses only. It does not say which inline bodies are wrong.
- `symbols` in `build/units` can give a list of addresses for one name (a string constant with several copies).
- Section 5: Clang 21.1.8 also builds the oracle objects.

## The skill `rust-port` (1 January 2027)

- **It joins two skills**, as the owner asked: `cpp-to-rust-port`, and the rules of `leonardomso/rust-skills` 1.7.0, updated from Rust 1.100 to the pinned nightly. What does not fit this project was left out: bridges with
  `cxx`, mixed builds, async, MSRV and metadata for publishing. `SKILL.md` lists where it departs from common advice.
- **It has a pin of its own** in `checks/rust-toolchain.toml`. Moving the project's pin means moving that one too; `checks/README.md` has the steps. `bash .claude/skills/rust-port/checks/check.sh` compiles the
  examples and fails if the dates differ. CI does not run it.
- **Versions of crates stand once**, in `[workspace.dependencies]` (`proj-workspace-deps`). Cargo reports those that nothing uses.
- **`unwrap`, `expect` and `panic!` are reported in crates of the program**, but not in tests (`err-no-unwrap-prod`). Public functions say when they fail (`doc-errors-section`).
- **The release build stays as Cargo has it.** One picture of Sanctuary took 6.5 to 7.9 seconds with and without link-time optimization, and building took 20 seconds, 31 with `thin` and 54 with `fat` (`perf-release-profile`). The files are 20 and 28 percent smaller with it.
- **`redundant_closure_for_method_calls` is off**: for functions of types with a lifetime, what it wants does not compile.
- **It was fitted to this repository** in a second step: how its code reads (`house-style.md`), where each kind of work goes (`recipes.md`), what the engine's types become (`cpp-patterns.md`), and how Rust and x86 differ for casts and floats
  (`perf-and-parity.md`, measured). Rules that need it have a part "In This Repository", which wins over the rest of the rule. The index of the rules moved out of `SKILL.md` into `references/rule-index.md`, as it was three quarters of what each session loads.
- **32 more rules were left out**, for these reasons: nothing is published (`api-non-exhaustive`, `api-sealed-trait`, `api-serde-optional`, `api-dont-leak-types`, `doc-crate-readme`, `doc-alias-suggestions`, `name-crate-no-rs`, `proj-feature-additive`,
  `test-utils-feature-gated`), there are no procedural macros (`macro-proc-two-crate`, `macro-proc-syn-quote`, `macro-proc-error-spans`, `macro-pin-impl-crate`), it is decided otherwise (`opt-lto-release`, `opt-codegen-units`, `opt-target-cpu`, `opt-pgo-profile`,
  `mem-global-allocator`, `proj-mod-rs-dir`, which `proj-module-files` replaces), snapshots of results could put content of the game into the repository (`test-snapshot-testing`), or nothing here is a case for them (`mem-compact-string`, `mem-thinvec`, `obs-instrument-spans`,
  `obs-no-sensitive-data`, `test-mockall-mocking`, `test-loom-concurrency`, `proj-bin-dir`, `proj-flat-small`, `proj-prelude-module`, `proj-workspace-large`, `serde-custom-with`, `serde-skip-empty`).

## Rules for work in parallel (1 January 2027)

- **Pull requests only** (the owner): several agents work at once, and the main agent checks and merges. `main` is protected on GitHub: it takes pull requests only, with both jobs of CI green and up to date with `main`.
- **Only text files** in this repository, as it is public and agents have the game's files beside it. `xtask tidy` checks that, and `.githooks/pre-push` also looks at each commit that is pushed. Tests make the binary files they need.
- **`ported` names its test** in the ledger's note. The 1,791 rows from before do not. `xtask ledger` lets no more than these go without, and the number in `xtask/src/ledger.rs` may only fall. It checks that the
  named function exists, not that it tests the right thing: that is for whoever reviews.
- **No Steam** (the owner): its library is C++, and none is to be linked. The 48 functions of `bssteam` that were `todo` are `dropped`. What the game asked Steam for and now needs another way: which add-ons are
  there (look for their files, as the game also does), and the language and the player's name, which should come with the settings. Achievements and Steam's overlay are gone.

## Decisions of the owner, 1 January 2027

- **Havok is ported**, as far as the owner's files and the game use it, behind a `Physics` trait.
- **The menus stay Flash, and a player runs them:** Ruffle with Scaleform's extensions, or a port, by what the experiment shows (M8.1, three sessions at most). Menus written in Rust with only the art of the `.swf` files were considered. The owner refused them, because mods with Flash menus of their own have to work. So the experiment counts such mods as much as the game's own menus.
  After the first session (`notes/1-ruffle.md`), Ruffle is what we build on: all 46 menus do the same in it. It needs a patch of our own, as Scaleform differs from Flash on purpose in about ten points. What is open is how its pictures look and get onto the screen, and mods that replace a whole menu.
  After the second one (`notes/1-ruffle-2.md`), nothing speaks against Ruffle any more, so the third is not needed: a mod that replaces three menus does the same in it, and its renderer draws with our `wgpu`. Our changes, one commit for each topic, are in a repository of their own since 2 January 2027, with the owner's yes: [Yeet-Masta/ruffle](https://github.com/Yeet-Masta/ruffle), branch `scaleform`.
- **Mods have to work**, and after the port also those that need F4SE, with its plugins: HANDOFF.md, section 7, M11. Running the original's code for plugins was considered, as it would answer every call at once. It was left out: that code would work on its own copy of
  the game's state, which the Rust program does not keep.
- **The Pip-Boy's app for phones is left out** (150 rows), and so are the 16 functions that tell Nvidia's driver about two cards in one computer, which `wgpu` has no use for.
- **Bethesda.net is dropped.** What the rest of the game asks of it (which add-ons are there, whether one is signed in) needs an answer where it is asked.
- **More is ported than the game needs.** The owner went through all that was `dropped` and wants five groups after all. Their 6,166 rows are `todo` again:
  - **Debris** (`bNVFlexEnable`, 242 rows), with a solver of our own in place of Nvidia's library.
  - **Tools for developers** (313): how long scripts take, pictures and messages for finding errors, and what describes things.
  - **Commands of the console that are empty** in the released game (202). There is no code to port, so they are written anew by what their names say.
  - **What nothing in the game calls but plugins of F4SE may** (605), see `notes/2-unreachable.md`.
  - **The rest of Havok**, and a few other formats that no file of the game has (4,804). **This comes last**, as M12: Havok as a whole moves into a repository of its own, which this one then takes in as a submodule.
- **This repository stays public.**
- **Crates may come before their first slice**, unlike in M0: agents that work at once would otherwise all change `Cargo.toml` and `Cargo.lock`.

## Tests of records and new crates (1 January 2027)

- **The tests of records are a file per type** (`crates/f4-oracle/tests/record_values/`), so that two agents that work on two types do not need the same one. Three tables had a row for each type with something special: how long a field is in a version, the
  first version that the port reads all of, and the shortest record that the original reads. Each module has its own rows now, in `SPECIAL`, and `main.rs` asks all of them. A new module needs a `mod` line and a line in the list; without the second the compiler warns.
- **A test that wants the size of a field asks `crate::size_in_version`**, not the table of its own module: the field may belong to another type.
- **Seven crates without code** wait for their first slice: f4-script, f4-animation, f4-physics, f4-navigation, f4-ui, f4-audio and f4-save. None is in `[workspace.dependencies]`, as Cargo reports entries that nothing uses. Whoever first depends on one adds its line.

## Boundaries between the parts of the game (1 January 2027)

Types and traits that came before the code behind them, so that several agents can build it at once. Nothing was ported for them. `slotmap` came with them, and the crates `f4-world`, `f4-gameplay` and `f4-game`; `f4` stays the program.

### Which crate is above which

`f4-physics` and `f4-save` know nothing of the world. `f4-world` is above `f4-save`; `f4-gameplay` above `f4-world`, `f4-physics` and `f4-script`; `f4-ui` above `f4-world`; `f4-game` above all of them.

- **`f4-save` is low, not high.** It has the traits and the numbers of files, and each crate says itself how its things are written. Only the order of loading needs everything, and that is up to `f4-game`.
- **`Message` (for menus) is in `f4-world`**, as actors, scripts and menus all send them, and all but the world are above each other.
- **`Engine` is in `f4-gameplay`**, as the functions for scripts take it and they belong there. What a crate above has cannot be a field of it. `Engine` has two lists instead, for scripts and for menus.

### Keys (`f4_world::references`)
- **Form numbers outside, keys inside.** Plugins, saves and scripts name a reference by number; the running game holds a key. Only `References` changes one into the other. So nothing saved has a key in it, and loading needs no second pass for pointers.
- **`ActorKey` is the same slot as the actor's `ReferenceKey`**, not one of a second map. The original's handles of both kinds are the same bits too. One can always go from actor to reference, and the other way only through `References::actor`.
- What only actors have goes into a `SecondaryMap<ActorKey, _>` of the crate that needs it.
- Bodies do not know what they belong to. Whoever adds them keeps a `SecondaryMap<BodyKey, ReferenceKey>`.

### Physics (`f4_physics`)
- **`Box<dyn Physics>` and not a type parameter**, which would be in the signature of everything in the world, AI and gameplay. A call through a table costs little next to a ray.
- **Questions take `&self`, changes `&mut self`.** The original has a queue for changes from several threads (`DeferPhysicsCommands`). Here a job collects `Change`s, and one thread makes them in a fixed order.
- **`System` is a description of our own**, not the bytes of the file and not a type of an engine. So H0b can fill it from files, tests and placed boxes by hand, and it can be built on other threads. A port that wants the tree that the file has for a mesh has to build it anew or add a field to `Mesh`.
- **Joints are limits on six axes.** All of the original's joints that hold bodies are a case of it, except for cones, which become two limits.
- **One step for each call.** The original tells listeners before and after each step; here that is code of whoever loops.
- **Events are a list**, not listeners. The original's listeners run on the threads of the engine.
- **Units are the game's**, as all callers have them. Only the engine knows its scale.

### The frame (`f4_game::stage`)
- **The order comes from the game's own tables of jobs** and `Main::OnIdle`, see the pull request. The tables are data in the executable, so the C++ does not have them.
- **14 stages instead of 11 lists and some code around them.** Where a list has a "signal" and a "sync" in it, what stands after the sync waits for what was before the signal. That splits one list into `Minds`, `Senses` and `Plans`.
- **The picture comes last** and nothing runs beside it. The original draws the last frame while it works on the next. That can come back when there are numbers; it needs a copy of what is drawn.
- `Stage` is not a list of jobs that crates add to. Who runs when is decided in one place, `Game::run`.

### Scripts (`f4_script`)
- **The Rust signature is the declaration.** Parameter types, result, and whether scripts wait for it follow from the function. The machine can compare them with the `.pex`, as the original does when it links.
- **A latent function returns `Option<Waiting<T>>`.** It ends with a request, so a script never goes on in the middle of something else. A wait is a `StackId`, which saves have.
- **`immediate` is the original's "callable from tasklets".** It decides how much a script gets done in one frame, so it is part of "what scripts do" (locked), also without threads.
- **Functions and events go by name.** What is added later replaces what was there. F4SE's functions can be in a crate of their own.
- **The table is generic over the game (`E`)**, so the machine can be tested without one. `E` owns its parts: with borrowed ones, each function would have a lifetime of its own in the table.
- Strings are `Arc<str>` and not `Name`, which never frees its text. DECISIONS.md leaves that question to M9, and this does not decide how the machine compares them.

### Menus (`f4_ui`)
- **Only names cross**: paths, members and functions. What is missing is `Undefined`, as movies of mods may have less.
- **Mods can register menus while the game runs**, as the functions of F4SE for scripts do. They call `Menus::add` with a `MenuKind`, whose texts are known from the start or made at run time (`Cow`). `open`, and the function of an `AddedFunction`, are closures that keep what they were registered with. They are `Send + Sync`, so that `Menus` is too.
- **`MenuKind::new` takes plain text and a plain closure**, so that the game's own menus stay short to write.
- **A movie calls back while it runs** and waits for the answer (`Calls`), which the original's menus rely on.
- **`Movie` need not be `Send`**: Ruffle's player is probably bound to a thread. So menus are one job.
- `Object` counts who holds it, and the player looks at that. So nobody has to release anything by hand.

### Saves (`f4_save`)
- **Forms are read-only; `Changed` is what differs.** `changes()` is the set of bits that the file has, and `revert` takes the record again.
- **The numbers of `Part` and the bits of `…Changes` are those of files.** Bits without a name are kept.
- **The list of form numbers counts from 1** (`FormNumbers`), as place 0 always means no form. `numbers()` is what the file has, so without place 0. A 0 in the list of a file, such as for a plugin that is gone, takes a place and is read as no form, but "no form" is always written as place 0. If a number is in the list twice, its last place is written, as in the original.
- `FormNumbers`, `Reader` and `Writer` really work, as the traits cannot be written without them. V1a can build on them.

### Left open on purpose

- **Keys:** what else a `Reference` has (W1).
- **Physics:** cloth; water; the spring with which the player carries things; wind; loading in the background; who makes a world, and when the player changes it.
- **Frame:** how long a frame is divided into steps of physics (the original: 1/60 to 1/30 s, at most 6), slow motion in V.A.T.S., the mode in which the console stops time.
- **Scripts:** the machine with its budget of time, registrations for events (they belong to whoever sends the event), writing into a script's array, and states of native functions.
- **Menus:** how the picture of a movie is drawn (M8.1 decides), pictures that the game gives to movies, the Pip-Boy's own screen.
- **Saves:** the header and the file itself (V1a), the bits of quests, people, cells and other forms, the first data of references that the game made, and the file of F4SE beside a save, which can use `Writer` and `Reader` too.

### For the next tasks

- **S1a** (`1-vm`): the machine takes `&Natives<E>`, `&mut E` and `Vec<Request>`, and gives `Vec<Finished>`. It looks for functions in parent classes itself (`Natives::get` does not) and casts arguments before the call. That nothing counts as an empty list (`Argument for Vec`) is a guess: compare it.
- **H0b** (`1-hkx`): fill `f4_physics::System` from the files. If its list has shapes or joints that do not fit, `Shape` and `Limit` are the places to change.
- **V1a** (`1-saves`): `Part` has the numbers of global data. What it finds in files beyond them should be added there.
- **N1a** (`1-paths`) needs nothing of this.

### Not tested

- None of this was compared with the game. The executable was only read for the tables of jobs.
- No real engine stands behind `Physics`: neither a port nor `rapier3d` was tried. The stand-in knows balls and level floors, and no characters, joints or ragdolls.
- No Flash player stands behind `Movie`, and no real menu is written against `Menu`.
- `Saved` and `Changed` are only implemented by made-up things in a test.
- `Game::frame` was run without a world of physics.

## What Bethesda.net did, and what answers instead (1 January 2027)

All of `src/bnet` is `dropped`: 4,673 rows that were `todo`, besides 1,823 that nothing refers to. **Bulk rule:** every function outside that calls into it belongs to Bethesda.net too. Those are 300 of `bsplatform`, a layer between it and the game, and 185 of its library that are filed under `bsscript`.
This was looked up by a scan of each byte of the code and again by disassembly, and 50 random rows were read. An address that is computed while the game runs would not be seen this way; the source shows none. Nothing was run: what the menus do was read in the C++.

Still to be dropped: `bsplatform`, `CryptLibrary`, and 434 rows of `bsscript` (`BSScriptObjectBindPolicy*`, 0x142674990 to 0x1426e1350, with 0x142b462b0 and 0x142b47140). The real `ObjectBindPolicy` of Papyrus is in the same files and begins after them.

### What the game wants

Every function here calls the layer in `bsplatform`. Its singleton is read by 72 functions of the game, and all of them are among the 92. Scripts (Papyrus) ask for nothing.

#### 1. Is one signed in, and sign in (main menu, mod menu, Creation Club menu)

- **Wants:** whether an account is signed in; to sign in by Steam or by name and password; to link the two, make a quick account, sign out, and show and accept the legal documents.
- **Where:** `LoginFunctions` in the main menu, and the same functions again in `ModManager` and `CreationClub`: `BeginLogin`, `DoStandardLogin`, `AttemptLogin`, `DoLinkedLogin`, `SteamAuthLoginCallback`, `SteamAuthLinkCallback`, `PopulateEULA`, `AcceptLegalDocument`, `CreateQuickAccount`, `ReturnToLoginAfterFailure`.
- **Instead:** never signed in, and nobody is asked to. With the default `bAutoSkipMainMenuLogin=1` the original already goes on without a login: `LoginFunctions::OnLoginFinished` calls `OnLoginSuccess` of the menu's movie, whatever the service says.
  The port does only that. The other calls that the movie can make (`attemptLogin`, `PopulateEULA`, `createQuickAccount`, `AcceptLegalDoc`) must exist and do nothing, as menus of mods may contain them.

#### 2. Message of the day and state of the service (main menu)

- **Wants:** the news text, and whether the Creation Club can be reached. Asked in `MainMenu::ShowMenu` and after the login.
- **Where the answer goes:** the movie is told by `SetCreationClubAccess`.
- **Instead:** no news, and `SetCreationClubAccess(false)` once. `GetShowCreationClubOption` always says yes in the original; the port should say no.

#### 3. The list of banned mods (main menu, at start)

- **Wants:** the IDs of mods that Bethesda has banned. The original then turns off their plugins in `Plugins.txt`, if a mod from Bethesda.net brought them, and says that the game has to start again (`StartMenuBase::InitialGetBlacklistCallback`).
- **Instead:** an empty list. So no plugin is ever turned off by a server. This is a row for CHANGES.md.

#### 4. The mod menu: finding and loading mods

- **Wants:** categories, search, details, pictures, subscribing, favourites, rating, reporting, and the download itself (a tar archive, `.ckm`, that is unpacked into the folder of the game).
- **Where:** most of `ModManager`, above all `PopulateModData`, `StartCategoryRefresh`, `SearchForMods`, `PopulateDetailedInfo`, `StartModDownload`, `LoadThumbnail` and `HandleAsyncCallbackResults`.
- **Instead:** nothing. All of it goes, and with it the PNG reader that both menus carry for the pictures, and `BTar::Extract`, which only these two menus call.

#### 5. The mod menu: mods that are on the disk. This has to stay

Nothing of this is in `src/bnet`, and only some of it asks `bsplatform` at all. It is in `game/interface/menus/MainMenu_ModManager*`, `shared/fileio/BGSPluginsFile*` and `bssystemutilities/BSGameDataSystemUtility.cpp`:

| What | Function | Without Bethesda.net |
|---|---|---|
| List the plugins in `Data` with size, place and whether they are on. Leaves out the main plugin, official add-ons and creations | `PopulateLibraryPluginList` | Works. The original fills the list before it tries to sign in |
| Turn a plugin on or off | `InstallMod_NonBNet`, `UninstallMod_NonBNet` | Works |
| Turn a whole mod on or off, by its manifest | `InstallMod_NoUpdate`, `UninstallMod_NoUpdate` | The menu gets a mod's title only from the service, and its entries start from that. Show the plugins by file name instead |
| Write `Plugins.txt`: the header, then a plugin per line, with a star in front if it is on. Leaves out add-ons and creations. Then load the order again | `SetLoadedPlugins`, `PluginsFile::WriteOut` | Works |
| Turn off plugins whose masters are gone | `FixModDependencies` | Works |
| Delete a mod | `DoDeleteModFromLibrary` | Works, and is the one place that takes another way when nobody is signed in: with a manifest it deletes all files that this lists, otherwise the plugin and its two archives |
| Turn off or delete all | `DisableAllMods`, `DoDeleteAllMods` | Works, but for cancelling downloads |

- **Manifests** are text files `Mods/<id>-<version>.manifest` (the folder is the setting `sModsDownloadDirectory`), with the paths one after the other, each with its length in front in two bytes. Mods that were downloaded with the original have them. Their plugins load from `Data` like any others, so they work without the manifest. It only says which files belong together when one deletes the mod.
- **Reading `Plugins.txt` and `Fallout4.ccc` is done** (`f4_forms::load_order`, `f4_platform`). So is writing `Plugins.txt` (`f4_platform::mods`).
- **The movie must get to the library without a login.** In the original the login screen comes first if nobody is signed in. Not tried: what the movie shows if it is told `OnLoginSuccess` and gets no categories. That needs the player of M8.
- `GetShowBethesdaNetOption` is the setting `bEnablePlatform:Bethesda.net`, by default on. It shows the entry "Mods", so the answer stays yes as long as that menu manages mods on the disk.

#### 6. The Creation Club menu

- **Wants:** the shop: categories, featured and bought creations, details, pictures, the balance of credits, buying (with Steam's overlay), downloads and updates.
- **Where:** `CreationClubMenu*`, 35 functions. It is a menu of its own, opened by `EnterCreationClub`.
- **Instead:** nothing. The menu is not offered (group 2). If something opens it all the same, it should close again.
- **Creations that are on the disk go on working.** The game loads the plugins that `Fallout4.ccc` lists if they exist, and asks nobody whether they were bought. Their manifests are in `Creations/` and only the shop reads them.
- `LooksMenuUtils::ResetLooksMenuUtilsOnModGameReset` is called when this menu is closed with changes, before the game starts again. It is not part of the shop.

#### 7. Which add-ons are there

- **Nobody asks Bethesda.net.** The layer can list what an account owns (`GetEntitlementsListAsync`, `RefreshSteamEntitlements`), but nothing in the game calls that.
- The main menu's list of add-ons asks `BSSystemUtility`, which asked Steam. The loader looks for the seven files itself (`BSWin32GameDataSystemUtility::EnumerateDLCPackages`). The port does the latter in both places, as DECISIONS.md says for Steam.
- Also by file name, and without any service: whether a plugin is an add-on or a creation (`IsDLCMasterOrCCFile`), for the ready-made faces of characters, for the workshop menu, which marks what is new, and for group 5.

#### 8. Events for statistics, and errors

- **Wants:** to report that a menu was opened (main, mods, Creation Club) and that something failed.
- **Instead:** nothing.

#### 9. The main loop

- **Wants:** to make the layer (`Main::StartUp`), let it work in each frame (`Main::OnIdle`), tell it that the window was suspended (`SystemUtilityEventNotificationCallback`) and take it down (`Main::Shutdown`). `MainMenu::ProcessMessage` starts it, and tells it when the user of a console changes.
- **Instead:** nothing. Nothing else hangs on these calls.

#### All 92 functions

`#` is the group that a function belongs to most; those marked `all` handle the answers to everything that their menu asked.

| Menu | # | Addresses |
|---|---|---|
| Main menu (17) | 1 | 0x1412a2dd0 0x1412a3040 0x1412a3140 0x1412a32e0 0x1412a3680 0x1412a3ac0 0x1412a3c00 0x1412a3e90 0x1412a4320 0x1412a47a0 0x1412a4a10 |
| | 2 | 0x1412a2b20 0x1412a35b0 |
| | 3, 9 | 0x1412a07e0 |
| | 8 | 0x1412a1020 0x1412a1d60 0x1412a27c0 |
| Mod menu (36) | 1 | 0x140b64fa0 0x140b653c0 0x140b65510 0x140b65760 0x140b6bac0 0x140b6bf60 0x140b6c020 0x140b6f350 0x140b6f470 0x140b6f770 |
| | 4 | 0x140b64dc0 0x140b65b70 0x140b678e0 0x140b67bc0 0x140b689c0 0x140b68be0 0x140b68e00 0x140b69020 0x140b69240 0x140b69670 0x140b698d0 0x140b6a720 0x140b6c2c0 0x140b6d0c0 0x140b6d420 0x140b6d750 0x140b6ddf0 0x140b6ef20 0x140b6f7e0 0x140b755a0 0x140b77180 0x140b771f0 0x140b79710 |
| | 5 | 0x140b6af60 0x140b745b0 |
| | all | 0x140b70390 |
| Creation Club (35) | 1 | 0x140b4b910 0x140b4ba30 0x140b4c0b0 0x140b4c570 0x140b4c6c0 0x140b4c8e0 0x140b4ec70 0x140b4f120 0x140b4f1e0 0x140b54e20 |
| | 6 | 0x140b4b860 0x140b4beb0 0x140b4c3e0 0x140b4ce90 0x140b4ea40 0x140b4f7d0 0x140b4fb70 0x140b500b0 0x140b50190 0x140b509d0 0x140b54f60 0x140b551f0 0x140b553f0 0x140b56cf0 0x140b58160 0x140b581b0 0x140b58330 0x140b5a520 0x140b5a740 0x140b5cbf0 0x140b5d0f0 0x140b5d140 0x142a859e0 |
| | all | 0x140b51f70 0x140b559b0 |
| Main loop (4) | 9 | 0x140d360a0 0x140d36e50 0x140d38e60 0x140d3fd60 |

### General code among it that others use

Nothing. Its strings, arrays, pointers, JSON, paths and threads are used by itself, by `bsplatform`, and by the part of its library that is filed under `bsscript`. 29 tables of virtual functions mix functions of `bnet` with others, and those others are all callbacks in `bsplatform`.

General code that others use lies **among** it in the folders that are still to be dropped. It must not go with them:

| What | Row in | Used by |
|---|---|---|
| zlib's `compress2`, 0x14259b3a0 | `bsplatform` | ActionScript's `ByteArray.compress` in Scaleform. `flate2` |
| SHA-1 and SHA-256, 0x142641e00 0x142641e60 0x142641f90 0x14263fdf0 | `bsplatform` | `CryptLibrary`, which only `bnet` calls: may go with it |
| AES in counter mode, such as 0x1426d3eb0 0x1426d4270 0x1426d4310 0x1426d4370 | `bsscript` | the same |

### jsoncpp is not Bethesda.net's, and stays

52 functions of the game that are not dropped call it, and none of `bnet`, `bsplatform` or `bsscript`. So all 439 rows that were `todo` stay so.

| Who | What for | State |
|---|---|---|
| `BSShaderData` (3) | Materials in JSON | ported, with `serde_json` |
| `BSGeometrySegmentData` (2), `BSGraphicsUtility` (2) | Segments of meshes (`.ssf`) | the first is ported |
| `TESRace` (2), `TESObjectARMA` (1), with a helper in `GlobalFunc` (1) | Regions of the face (`<race>FacialBoneRegions<sex>.txt`) and how bones scale with armour (`.sclp`) and the shape of the body | `todo` |
| Pip-Boy data, its phone app and `bscompanion` (35) | Messages to and from the app on a phone | The app is left out (the owner); the data are `todo` |
| `bsdiag/JSONMetaData` (5) | Describes types and ranges of values as JSON. What for was not looked into | `todo` |
| `facegen/lastError` (1) | Only `std::string::append`, whose one copy is filed under jsoncpp | |

`serde_json` can replace all of it. Whoever marks the rows as `crate` should first compare how lenient the two are with comments and trailing commas (HANDOFF.md, section 4) on the files of faces and bones, as mods may bring such files too.

## The game's own Havok in tests (1 January 2027)

`f4_oracle::havok` is what M6 compares its port with. What it can do is in HANDOFF.md, section 5.

### What M6.3 and M6.4 have to know

1. **A ray hits a triangle a little beyond its edges.** In a sample of 34,113 hits on meshes, 15 were more than 1 mm outside of the triangle; all but one of these by less than 1 cm. The one was 18 cm, and its cause was not looked for. A port that is exact at edges will differ there.
2. **Rays hit convex shapes at their sides moved out by the radius**, not at their stored corners.
3. At sharp edges these moved sides meet far away from the shape: 5.7 m for a part of a shotgun. Rays do not hit such spikes outside of the box stored for the part. The triangles that the game makes have them.
4. **For compressed meshes with convex shapes among them, and for scaled shapes, the game's triangles are not exactly what rays hit**, most often by less than 6 cm, in single cases by more than 1 m. Compare rays with rays there, and not with triangles. `Kind::MixedMesh` names these meshes.
5. **Shape queries take the ray in the space of the shape.** The place that `hknpShapeQueryInterface::castRay` gets is used for the hit only.
6. **Bodies have to be placed first and added second**, as the game does. Otherwise rays in the world miss them until the next step.
7. **The state that one can read is not all that the solver knows.** In flight, a step from a state that was read goes on as the first world did (positions and speeds equal, turns within 2e-4, as the game stores them with fewer bits).
   During contact it does not: speeds differed by up to 1.5 m/s at the first impact and up to 0.9 m/s after it, as the first world remembers its contacts. So give the port and the game the same state in a new world, and compare the one step. That is exact.
8. Havok uses instructions for approximate reciprocals (`rcpps`), whose last bits can differ between makers of processors. Numbers of the game should be made when the test runs, not stored in it.

### How it starts

- A first sketch gave its bodies the material number 0xffff, which is outside of Havok's list. The result was arbitrary: no friction, and not the same from run to run. Bodies are now made by the constructor of `hknpBodyCinfo`, which has material 0 with a friction of 0.5.
- `NiStream_RegisterLoader` need not be replaced. Two functions that set up what it needs are called first, if no scene was loaded before.
- Havok switches the processor to take numbers that are almost 0 for 0. The game then runs like that, but Rust's code must not. So this is switched on only within calls of Havok that do arithmetic.

### Not tested, or not possible yet

- **The game's own `bhkWorld`.** It is made for several threads, with a task queue, a collision filter, its own quality settings and modifiers. Here the world is a plain `hknpWorld` with Havok's defaults, the gravity of the game and no filter. Before M6.4 compares whole scenes, it should be tried whether a `bhkWorld` runs on one thread.
- Several threads. C1 cannot show them. If their results matter, that needs C2.
- Sweeps of shapes and closest points, constraints, ragdolls, characters, triggers, cloth. M6.3 needs the first two: the functions are `hknpWorld::castShape` and those of `hknpShapeQueryInterface`, and should work like rays.
- Since `2-animations` and `2-behavior-start`: `.hkx` files, animations and behaviour graphs work too.
- Whether the numbers are those of the running game. Nothing here was compared with it.
- That numbers almost 0 count as 0 during a step: no test notices if that is left out.
- Shapes and systems stay in memory until the process ends. How much a test needs that loads all meshes was not measured.
- The meshes of the add-ons.

### Tests that change the game

`Game::replace` lasts for as long as the process, so other tests in it get the changed function too. Where they may need the game's own, use `Game::with_replaced`, which puts it back. A test of materials did not, and the tests of `layers` crashed when they shared a process.

## Wave 2 (begun on 1 January 2027)

### Rules for many rows at once

- **Bulk rules for the AI (16,130 rows).** Instances of one template from the same source line are `merged` if their machine code is the same, apart from tables of virtual functions, static data and methods of the type that they are made for. Destructors that only free memory, start-up code that only makes empty things, factories and plain members of containers are `generated`. All of it was found in the machine code, with the names from the program database, and not by name alone.
- **Bulk rules for the engine below the game (4,812 rows).** As for the AI: instances of one template from the same source line are `merged` if their machine code is the same, and destructors that only free memory, start-up code that only makes empty things, factories and plain members of containers are `generated`. So is `GetRTTI`. New is `dropped` for virtual functions that nothing calls, here `IsEqual` and `GetImagespaceFXMacros`: every call through the same place in a table was looked up in the whole executable.
- **Bulk rules for the menus (5,596 rows).** The rules for the AI also hold for `game-interface`, `bsmenu` and `game-dialogue`, with the additions in `notes/2-map-interface.md`, section 5: `std::function` is `generated` but for running it, and factories only if the constructor is told no number. The shop of the Creation Club, finding and loading mods, and the PNG reader for their pictures are `dropped`.
- **Bulk rules for scripts (4,464 rows).** Instances of one template are `merged` if their machine code is the same, apart from tables of virtual functions and members of the same template for other types. Destructors that only free memory, start-up code that only makes empty things and names, what `std::function` and cached error texts need, factories and plain members of containers are `generated`. All of it was found in the machine code, with the names from the program database. Numbers that saves have stay open.
- **Bulk rules for forms and the world (7,475 rows).** As for the AI, with three more: functions that only dead code and unused tables refer to are `dropped`, and so are commands of the console that do nothing and functions whose whole code is a return. All of it was found in the machine code, with the names from the program database, and not by name alone.
- **Bulk rules for everything else (7,699 rows).** The rules for the AI hold for the other folders too. One is new: a function is `dropped` if nothing leads to it, where an address counts only if an instruction or data can hold it. Numbers for unwinding the stack and the middle of other instructions do not. The first rule of M1 counted both.
- **Bulk rules for Havok (14,126 rows).** What cannot be reached from the rest of the game is `dropped`, by following every call, address and table in the executable. Classes that no file of the game has count as unreachable, as do Havok's scripts, whose Lua state nothing makes, its other file formats, debug output, allocators and NvFlex.
- **The executable has 153,548 functions that the ledger does not have**, as the decompilation left them out: small members of templates and copies that nothing uses. Whoever asks who calls a function has to look at them too.
- **How that was checked:** each pair that is `merged` was compared a second time with a script of its own, and all have the same instructions. For each rule 50 rows were read at first, and 50 more after its last change.
- **`shared-extradata`:** 113 deleting destructors with the same machine code are `generated`, 193 members of containers are `crate std` (52 were read), and 13 functions of the list itself are `crate slotmap`.
- **`shared-magic`:** 48 destructors, 26 functions that set up or free globals, and 51 members of lists, sets and factories are `generated`.

### Settings

- **One `unsafe` call in `f4_platform::settings::folders`**, `SHGetFolderPathW`, as the player can have moved the documents, for example into OneDrive. CI does not build it for Windows.
- **No `rust-ini`:** the quirks of Windows matter, and a file has to keep its comments.
- **On Linux the files in Proton's prefix are used, and not a copy**, so that the original and this program share settings and saves.
- **A group has whole numbers and floats only.** The one preference that is a text, `sAntiAliasing:Display`, is never written, and its line stays.

### Distant land

- **The caller loads files.** `f4_scene::distant` only asks about them, so that it has no handles and a test can decide when a file is there.
- **Mistakes that we fix are repaired in the game too while a test runs**, so that the comparison goes on behind them.

### Devices

- **`gilrs` reads gamepads**, and `winit` keys and the mouse. `gilrs` needs the system's library `udev` on Linux. Each system has it, but not the files for building with it, so `.cargo/config.toml` tells the linker its name. Two of its packages have the licence ISC, which `deny.toml` allows for them.

### Checking and merging

- **Several pull requests are merged as one** (the owner). Each is reviewed by itself. Then they are joined, all tests with the whole game run over the result, and it is merged with one pull request.
