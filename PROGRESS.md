# Progress

| Milestone | State |
|---|---|
| **M0** Repository, tools, ledger, first slice | Done. The first run of CI on GitHub built and tested everything, but refused two licenses, which `deny.toml` allows now |
| **M1** `f4-core` | Done but for what needs types of later milestones, see below |
| **M2** `f4-formats` | Done but for formats that wait for later milestones, see `DECISIONS.md` |
| **M3** `f4-forms` | Begun: load order, the store of all forms, conditions, and all 133 types of records that the owner's files have and the game can read. File lookup (`f4-platform`) is there too |
| **M4** Window, scene, renderer | Begun: `f4 view` draws a room, or a place outside at any hour with its land, water and sky, into a picture with the game's shaders and materials, with effects and fog, lit by the sun and lamps with their shadows, and with the brightness and colors that the records ask for. `f4 walk` shows the same in a window on Linux, where one moves around and time goes on. Smoke, steam and dust are drawn. What a room's walls hide can be asked, and the viewer does not ask yet |
| **M5** Scripts | Begun: scripts are linked, and the machine runs functions on one stack, as in the game. Several stacks, time and the game's own functions are missing |
| **M6** Animation and physics | Begun: Havok's files are read, and its worlds run in tests |
| **M7** Actors | Begun: what leveled lists give and people take from templates, and ways on navigation meshes |
| **M8** Menus and sound | Begun: the game's own player of menus answers in tests, and all sounds are decoded |
| **M9** Saves | Begun: whole saves are read, and written with the same bytes |

`cargo xtask ledger` prints the numbers per subsystem.

## Work in parallel

Since 1 January 2027, several agents build different parts at once, each in a pull request of its own. What they share came first: the tests of records are a file per type, all crates exist, and the boundaries between the parts are types and traits that compile (the end of `DECISIONS.md`).

Each slice leaves a note in `notes/` with what it found, decided and did not test. Notes that later slices still build on stay there as they are: those whose names begin with `1-` or `2-`. "Done" below says in short what they are about.

## Next slice

Slices are given out in parallel, so there is no single next one. This is what is known to be left.

**What is left is cut into slices by maps**, which list the original files, the rows and how each can be proven: `notes/2-ai-map.md` (the AI), `2-map-engine.md` (the engine below the game), `2-map-interface.md` (menus), `2-map-script.md` (scripts and the game). Each has a list of what should come first.

Particles are drawn, and effects change with time (`notes/2-particles-rest.md`). Left of them:

Not ported yet: particles that take over the speed of their mesh (`BSPSysInheritVelocityModifier`, 0x141c5cbb0; needs things that move), and a first angle that depends on the camera (flag 2 of `aspect_flags`, in 0x141c786b0; the lightning of radiation storms has it).
Of the 374 systems in the meshes that are placed, 242 wait for an animation to turn them on (`NiBlend*Interpolator`), which comes with M6.

Notes on the functions of the original, the list of meshes with particles and the script that runs the test are in `private/tools/particles`.

Left of the geometry pass: combined meshes and copies, and cube maps. Which grass grows and what is there of the land far away is known (`notes/2-grass.md`, `2-distant-land.md`), but neither is drawn yet.

Left of **M3**: what parts do to an object and how it is named then, then what the game does with objects after it has read them (`InitItem`).

Helper scripts are in `private/tools`, which is not in the repository: `reading` shows functions, classes and loaders of the original (`lo.sh`, `src.py`, `pdbtype.py`), `checking` has all checks at once (`gate.sh`), the
fields that records have (`cs.py`) and planted errors (`plantf.sh`). They run from the root of this repository.

Still `todo` from M1's folders, because they need types of later milestones:

- `src/shared/formulas`: what takes weapons, actors, followers or perks (M7).
- `src/gamebryo/corelibs/nimain`: reading and writing files (M2), scene objects (M4), `NiQuatTransform` in `nianimation` (M6), and boxes fitted to points (`EigenSolveSymmetric`), whose users are not
  looked at yet.

## Done

### M0

- Repository with submodule, porting skill, pinned nightly, CI file, `deny.toml`.
- `cargo xtask where`, `class`, `oracle`, `ledger`, `tidy`.
- Ledger with one row for each of the 269,826 functions.
- First slice: how combat AI scores a target (`f4_core::formulas::combat`). It matches the C++ bit for bit for 20,000 ordinary inputs and 20,000 of any kind
  (negative, infinite, NaN), in debug and release. The test failed for each of
  four planted errors: `abs` for `max`, a swapped setting, a changed constant, a dropped term.

### M1

- `crc`: equal to the game for text in all case modes, text with a replacement table, bytes and numbers.
- `random`: equal to the game over sequences of 1,500 mixed draws from 40 seeds.
- `name`: the same names are equal and have the same spelling as in the game.
- `text`: white space and trimming.
- `settings`: `settings!` declares groups of them. Names, types and defaults are checked against the game where a group is used.
- `formulas`: all of `src/shared/formulas` that depends on numbers and settings only: combat, movement, locks, experience, difficulty, trade, stealing, persuasion, detection, daily routines,
  derived values, effects and spells. Each is equal to the game, bit for bit, for 10,000 random inputs and settings, and for 100,000 in release mode (`PROPTEST_CASES=100000`).
- `maths`: headings, rotations from and to angles, transforms, planes, spheres and what a camera sees. Equal to the game bit for bit, or within a tolerance that the test states where `glam` uses another
  method, for 200,000 random inputs each in release mode. The tests caught 36 of 39 planted errors; the other 3 change results by rounding at most.

Each of these tests failed for at least one planted error, the formulas for 70 of 71. The one that passed (`>=` for `>` in `Barter::price`) only matters when both results are the same price.

### M2

Tests read every such file of the owner's game, and nothing in them is left unread.

- `archive`: 504,015 files in all archives unpack to their size. Hashes of paths are equal to the game's for 100,000 random paths, and `ba2` agrees on every 40th file.
- `plugin` and `strings`: 7 plugins with about 2.19 million records, and 225 string tables in 11 languages.
- `nif`: 235,115 meshes. Each block uses exactly its size, and links, triangles and bones refer to something that is there. The test caught 6 of 7 planted errors; the seventh changes only
  what no file has, and a unit test covers it.
- `script`: 10,271 compiled scripts. The arguments of all 47 operations are equal to the table in the game.
- `material`: 9,028 materials, five of them JSON.
- `texture`: 41,595 textures have exactly the bytes that their size and format call for.
- `combined`: 69,869 shapes in six `.csg` files, without a gap between them. All 1,755,163 uses of them in meshes agree on vertices, triangles and layout. 2,328,992 entries of `.cdx`
  files: every shape exists; 90 other files that they name are not in the archives.
- `voice`, `sound`: 158,065 spoken lines and 12,364 sounds. Nothing decodes the packed samples yet.
- `face`, `body`, `terrain`: 79 face shapes, 301 emotions, 714 lists of segments, 68 of bone scales, 6 of distant terrain.
- `f4 inspect` shows what is in any of these files.

### M3, begun

- `load_order`: sorting by masters and the conversion of form numbers are equal to the game's for random plugins. The owner's seven load in the expected order. The rest of the order (times of files,
  `Plugins.txt`, `Fallout4.ccc`) follows the original's code and has unit tests only. The tests caught 6 of 6 planted errors.
- `files`: 502,020 files of the owner's archives are found; for 1,880 that add-ons replace, the contents are the last add-on's. Which copy wins, and loose files, are tested with small made-up archives.
  Tests caught 7 of 7 planted errors.

- `store`: settings (`GMST`) and `GLOB`, `KYWD`, `LCRT`, `AACT`, `AORU`, `FLST`, `OTFT`, `RELA`, `TRNS`, `VTYP`. All 11,037 forms of these ten types load from the owner's seven plugins, with no field unread,
  and are those of the last plugin that has them. For seven of the types the values are equal to what the game's own `Load` makes of the same records and changed ones, 22,633 in all. Of 13 planted
  errors the tests at first missed five; they catch all of them now.

- Actor values, with the 204 that the game itself defines; conditions; and `ASTP`, `CLAS`, `CLFM`, `CMPO`, `COLL`, `DMGT`, `EQUP`, `FACT`, `MATT`, `MOVT`. All load from the owner's plugins with no field
  unread. The game's own `Load` agrees for all their records and for changed ones, both for a new form and for one that had another record: 12,303 for these types. It agrees too for all 99,139
  different conditions in the owner's plugins, and for every way to join up to five conditions with "and" and "or". This comparison found four mistakes in the port. All of 17 planted errors are caught;
  one was missed until the test also had fields that none of the owner's records have.

- Models, and `ADDN`, `ARTO`, `DEBR`, `EXPL`, `HAZD`, `IPCT`, `IPDS`, `MSWP`, `RFCT`, `SPGD`, `TXST`. All load from the owner's plugins with no field unread. For all but `IPDS`, the game's own `Load` agrees for
  all records and for changed ones. So do wildcards, and what material swaps make of 151,004 materials. The comparison found that the port did not raise too small settings of rain and snow, among others. Of 15 planted
  errors, the tests at first missed three; they catch all of them now.

- What breaks (`destructible`), and `CAMS`, `CPTH`, `EFSH`, `GDRY`, `IMAD`, `IMGS`, `LENS`, `LGTM`, `PROJ`. All load from the owner's plugins with no field unread. The game's own `Load` agrees for all records and
  for changed ones, 11,138 in all, and for the 205 different ways to break in nine types of records, which were read as projectiles for this. The comparison found that the original fills in colors and a border of
  fog that are 0, and several values that it gives new forms or keeps in old ones. Of 19 planted errors, the tests at first missed one; they catch all of them now.

- Sounds: `SNCT`, `SNDR`, `SOPM`. All load from the owner's plugins with no field unread, and the game's own `Load` agrees for all records and for changed ones, 32,120 in all. Of 10 planted errors, the
  tests at first missed one; they catch all of them now.
- Scripts of forms (`VMAD`), with their properties, fragments and the scripts of quests' aliases. The game's own reader agrees for all 20,175 records of the owner's plugins with scripts and for 20,000 made-up
  ones. All 12 planted errors are caught.
- Items, doors, containers and movable statics: `BOOK`, `CONT`, `DOOR`, `KEYM`, `MISC`, `MSTT`, `NOTE`. All load with no field unread, and the game's own `Load` agrees for all records and for changed ones, 25,636
  in all. All 12 planted errors are caught.
- Navigation meshes (`NVNM`) and `STAT`. The game's own `Load` agrees for all statics and for changed ones, 94,312 in all, and for 599 meshes of cells, also when they are written as older versions had them. All 12
  planted errors are caught, two of them only after more cases were added. The game keeps the mesh of an object if a later plugin replaces the object without one, and so does the port.
- `ACTI`, `FLOR`, `FURN` and `TERM`, with the object templates (`OBTE`) and sound tags (`STCP`) that all objects can have. The game's own `Load` agrees for 8,784, 832, 3,132 and 4,296 records, real and changed
  ones; for the templates of 1,002 weapons, armor pieces and people, also when read as older versions; and for made-up furniture and menu entries that the owner does not have. All 16 planted errors were caught,
  one of them only after adding a case.
- `WEAP`, `ARMO` and `ARMA`. The game's own `Load` agrees for 1,936, 4,084 and 4,260 records, real and changed ones, and for 2,000 made-up weapons of all versions since 0x4E. The comparison of all types now also uses the
  versions right before and after each change of a field's length. Of 23 planted errors, 9 were missed at first; all are caught now but one that changes nothing.
- `OMOD`, `AMMO`, `INNR` and `COBJ`. The game's own `Load` agrees for 15,956, 742, 680 and 16,608 records, real and changed ones, for all parts written as older versions have them with places in groups, and for made-up
  naming rules. The labels of attach points are now compared for furniture, weapons and armor too. Of 19 planted errors, 3 were missed at first; all are caught now.
- `MGEF`, `SPEL`, `ENCH`, `ALCH` and `INGR`. The game's own `Load` agrees for 3,328, 1,720, 1,664, 1,416 and 604 records, real and changed ones, and for made-up ones: records without fields, effects that end several others,
  several sounds for one event, and more than 255 effects. All 20 planted errors are caught.
- `PERK`, with all kinds of entries. The game's own `Load` agrees for 2,624 records, real and changed ones, and for 4,000 made-up perks of six versions with up to eleven entries, whose order it also checks. All 20 planted
  errors are caught.
- `LVLI`, `LVLN` and `LVSP`. The game's own `Load` agrees for 11,084 lists of items and 1,500 of people, real and changed ones, and for 2,000 made-up ones of five versions, also read as lists of spells, which the owner does not
  have. The original counts entries in a byte and forgets all of them at the 256th. The port keeps them; real lists have at most 131. Of 16 planted errors, one was missed at first; all are caught now.
- `NPC_`. The game's own `Load` agrees for 17,476 records, real and changed ones, and for 3,000 made-up people with repeated spells, factions, attacks, sounds and tints. The port also treats broken numbers as the original does.
  The oracle now tells the game that it is loading, so that forms keep the numbers of others. All 20 planted errors are caught.
- `RACE`. The game's own `Load` agrees for 770 records, real and changed ones, and for 3,000 made-up races with everything in any order and twice. The test takes the place of the game's list of animations and compares what
  the game wants to put there. Like the original, a race that replaces another one keeps its sliders, hair colors and the files with the body's textures. Of 20 planted errors, one was missed at first; all are caught now.
- `SOUN`, `KSSM`, `STAG`, `FSTP`, `FSTS`, `DLBR`, `ECZN`, `ZOOM`, `ANIO` and `DFOB`. The game's own `Load` agrees for 11,712 records, real and changed ones, and for a few made-up ones with labels and names that are
  there twice and with versions right before and after a change. Three of 20 planted errors showed that these were missing at first; all 20 are caught now. All real ones load with nothing unread. The quests of `DLBR`
  are not compared: the game looks for the form at once, and the test has none.
- `AMDL`, `BNDS`, `SCSN`, `REVB`, `ASPC`, `AECH`, `CLMT`, `LTEX`, `GRAS`, `TREE`, `MATO`, `IDLM`, `HDPT` and `MESG`. The game's own `Load` agrees for 17,591 records, real and changed ones, and for 11,000 made-up ones. For
  `CLMT`, the test gives the game a weather and a global to find. Of 24 planted errors, three were missed at first; a case that was added for one of them showed a wrong default of trees. One showed that code did
  nothing, which is gone. All real ones load with nothing unread, also `RFGP`, of which the game only reads the name.
- `LIGH`, `SCOL`, `LSCR`, `CSTY`, `MUSC`, `MUST` and `TACT`. The game's own `Load` agrees for 25,279 records, real and changed ones, and for 8,000 made-up ones, among them lights with broken numbers, music with
  wrong counts of conditions, and objects that a collection has twice. Of 22 planted errors, one was missed at first; all are caught now. All real ones load with nothing unread, also `PKIN`, of which the game
  only reads the name. The test now resets forms as the game does with those of files; before, some kept too much.
- `SMBN`, `SMQN`, `SMEN`, `IDLE`, `WATR`, `BPTD` and `DOBJ`. The game's own `Load` agrees for 19,932 records, real and changed ones, and for 4,300 made-up ones. All comparisons with made-up records now also replace each
  one with an empty record, which showed that lights without numbers had a wrong angle. Of 19 planted errors, one was missed at first; all are caught now. All real ones load with nothing unread.
- `WTHR`, `REGN` and `LCTN`. The game's own `Load` agrees for 3,824 records, real and changed ones, and for the made-up ones of each type. For regions, those have borders that cross or touch, which the game
  leaves out. For locations, the test gives the game people, kinds of references, worlds and references to find, compares the maps that all locations share, and also what the game finds as persistent references
  after other plugins changed them. Records that change only a part of a form (`LoadPartial`) work for locations, of which the add-ons have 14. Of 28 planted errors, one was missed at first; all are caught now.
  All real ones load with nothing unread.
- `WRLD` and `DIAL`. The game's own `Load` agrees for 186,374 records, real and changed ones, and for 2,014 made-up ones, also for records that change only a part of a world. How high the game says that the highest thing
  at a place is agrees for 18,000 places. Of 18 planted errors, two were missed at first; all are caught now. All real ones load with nothing unread.
- The test program may use 6 GB at most (`limit_memory` in `f4-oracle`). With made-up numbers in fields by which the game makes room (`TIFC`, `VNAM` of `INNR`, `ITMC`), it took so much that the system ended other
  programs. The tests leave these three as they are.
- `INFO` and `SCEN`. The game's own `Load` agrees for 409,856 answers and 19,112 scenes, real and changed ones, and for some made-up ones. With all plugins loaded, the 102,433 answers are in the same order in their
  46,373 topics; add-ons change 31 of them. Of 44 planted errors, 11 were missed at first; all are caught now. All real ones load with nothing unread.
- `QUST`, with stages, objectives and the three kinds of aliases. The game's own `Load` agrees for 7,664 real and changed quests and for 20 made-up ones, also for records that change only a part of a quest: they leave the quest
  itself as it is. All real ones load with nothing unread. Of 29 planted errors, four
  were missed at first; all are caught now. The new cases also showed a mistake: an alias for a place has another number than one for a reference if the record does not say what of the event it is.
- Records can have a second number of conditions (`CITC`). The game adds to the list then, except for music, but the port started over for the nodes of the story manager as well. No real record is like that.
- `PACK`, with inputs, steps and the 37 procedures. The game's own `Load` agrees for 19,560 real and changed packages and for 132 made-up ones. All real ones load with nothing unread.
  Of 31 planted errors, eight were missed at first; all are caught now. Real packages showed that a procedure can have fewer inputs than it needs, and the new cases showed two mistakes in what an unfinished list of inputs means.
- `CELL`, with light, heights, owners, regions, water that flows, and the lists of visible and combined objects. The game's own `Load` agrees for 86,639 real and changed cells: all real ones, and three changes for each eighth. It also agrees for 40 made-up ones. All real ones load with nothing unread, and each is in its world at its place.
  Of 32 planted errors, three were missed at first. Two are caught now, and the third was a line that did nothing, which is gone.
- `LAND`, with heights, normals, colors and layers of ground. The game's own `Load` agrees for 60,143 real and changed records and for nine made-up ones, except for heights that are no numbers, which the test leaves out. All real ones load with nothing unread. All 18 planted errors are caught.
- `NAVM` and `NAVI`, meshes to walk on and the map of all of them. The game's own `Load` agrees for all 12,565 real meshes, for all seven real maps with 12,567 meshes, 7,518 borders and 1,372 ways, and for nine made-up records. All real ones load with nothing unread. Random changes were not tested, because the original reads past the end of such records.
  Of 17 planted errors, two were missed at first. All are caught now.
- `REFR`, `ACHR`, `PGRE`, `PMIS` and `PHZD`, what is in cells. The game's own `Load` agrees for all 1,780,315 real things, each read over another one, and every sixteenth also for a new form. It also agrees for 118,592 real and changed records of all five types, and for about 45 made-up ones. All real ones load with nothing unread. The comparison leaves out their scripts, which another test compares for other types.
  Of 34 planted errors, two were missed at first. One is caught now, and the other was in a line that nothing needed. The game takes the weight in `XHTW` for the cost in `XFVC` too, because of a missing `break`. The port does not.
- The game's shaders. The package with all 3,932 can be read. All 2,013 different ones for corners, pixels and computing are translated and pass `naga`'s checks, but for eight that only go to a stage that divides triangles.
  1,989 of them ran with two sets of made-up data on `llvmpipe`, translated here and by `vkd3d-shader`. With positive numbers all results are the same but for the last digits. With negative numbers 49 differ, all of them
  where a logarithm or a root gives no number; on an Nvidia card those 49 are the same too, and so are the four with the level of detail, which `llvmpipe` estimates in its own way. 57 made-up shaders that try each
  operation with awkward numbers also agree.
  Of 31 planted errors, four were missed at first. Three are caught now; the fourth is in what a shader for corners gives to the next stage, see below.
- The geometry pass, which draws color, normals, material, own light and movement of solid things. Compared with the game's own functions: the features that all material files give, the choice of the shader for 20,000 random
  surfaces, the camera, all 47 vectors that shaders know about a frame, and what they know about 5,000 random surfaces and about each material file. That showed two wrong guesses: the game does not look at the switches for
  light from behind and for reflections of the screen. On `llvmpipe`, made-up squares have the computed color, normal, light and movement, cover each other, and are not seen from behind. All 1,135,735 shapes in the owner's
  meshes need 78 combinations of shaders and vertices; 40 of them can be drawn. The others are moved by bones, but for a few that lack what their shader reads. Some real objects, drawn on an Nvidia card, looked right.
  Of 23 planted errors, two were missed. One was in a line for land, which is not drawn yet, so it is gone; the other is in what only matters for values that do not change within a triangle, which no shader of this pass has.
- Depth first: things that stand still are drawn twice as in the game (`DoZPrePass`), first only how far away they are, with holes cut out, then their colors. On both kinds of drivers holes show what is behind them.
- Bones: meshes stand in the pose of their own file. The matrices of bones agree with the game's `CalculateBoneMatrices` for 5,000 random skeletons, and a square moved by bones looks like one that was moved before. All 78 kinds of surfaces in the
  1,135,735 shapes of the owner's game have their shaders now, but for 6 whose vertices lack what these read.
- Materials without a texture, or with one that is not there, get the pixel that the game has for this.
- Effects (`f4_render::effect_pass`): glass, beams of light, mist and glowing parts are drawn into the finished picture, first those that hide what is behind them, then the others from far to near. For 5,000 random effects each, the choice
  of the shader agrees with the game's `DetermineTechniqueID` and the functions for the shaders' numbers, and what shaders know agrees with its `SetupMaterial` and `SetupGeometry`; so does the look that the game's reader makes of all 698 material
  files. That showed three mistakes: texture coordinates, falloff and soft edges were written to the wrong places, colors for palettes were not converted, and two files have an influence of light above 1, which wraps around in the game. On `llvmpipe`, effects in front of a
  glowing wall have the computed colors: two over each other, added, multiplied, solid, with soft edges, and lit by a lamp, but not one behind the wall. Of 16 planted errors, one was missed at first, and the test shows it now.
- Fog of rooms, from the room or its template. The numbers for shaders were compared before; which bits stand for the template was read in the game's getters.
- Decals, which are labels, stains, rust and so on: the geometry pass draws them after all else, and mixes them with what they are on. For 20,000 random surfaces, the choice of the shader and what counts as a decal agree with the game's `GetRenderPasses`,
  and the numbers for shaders agree with its `SetupGeometry`. The alpha of all material files is what the game's reader makes of it. On `llvmpipe`, decals in the plane of a tilted wall have the computed colors: two over each other, solid, multiplied, but not one behind the wall. All of 11 planted errors are caught, one of them only
  since the test has two over each other. All 1,087 parts that were missing in the three rooms for this reason are drawn now.
- Surfaces that one can see through and that are on nothing else, such as the glass of spectacles: `f4_render::forward_pass` draws them over the finished picture, sorted together with effects, and their shader computes their light. For 5,000 random surfaces each, the
  choice of the shader agrees with the game's `GetRenderPasses_Forward` and the functions for the shaders' numbers, and what shaders know agrees with its `SetupMaterial` and `SetupGeometry`. On `llvmpipe`, they have the computed colors in front of a glowing wall: over
  and under an effect, lit by the sun, and by a lamp that only reaches their edge, but not one behind the wall. All 21 kinds of such surfaces in the owner's meshes have shaders that work. Of 16 planted errors, one was missed at first, and the test shows it now.
  `f4 view` draws them in five rooms that have some. In vaults, they are the game's invisible stand-ins (`VltNULLforSWAP`), which rightly change nothing in four pictures; in Hubris Comics, the lenses of a pair of glasses are there.
- Effects on the surface of something else: they change the color of that surface before lights fall on it, so the geometry pass draws them, after all solid things and solid decals. For 5,000 random effects, the technique, whether they are on a surface and when they are drawn agree with the
  game's `GetRenderPasses`; the test stands in for its list of passes. On `llvmpipe`, effects in the plane of a tilted wall have the computed colors (mixed, solid, multiplied, but not one behind the wall) and change nothing else of the wall. That showed that a solid one was drawn before its wall.
  All 111 parts that were missing in Vault 114 and the Third Rail are drawn.
- Surfaces that fade leave out pixels in a pattern of 4 by 4, which is computed and the same as the game's. On `llvmpipe`, each pixel of a faint square is right, with the pattern turned around too. Of 12 planted errors in this and the effects on surfaces, three were missed at first, and the tests show them now.
- Rooms: `f4-scene` finds what is in a cell in all plugins, whether it is there when a game starts, where it is, its model with other materials, its lamps, and the light of the room or its template. How things are turned and how large
  they are agrees with the game's `GetOrientation` and `GetScale`, and the direction of a room's light with the game's rotations, for 5,000 random values each. Tests with small plugins and meshes cover the rest.
- `f4 view <Data folder> <cell> <picture.bmp>`: draws a room of the owner's game, and says what it could not draw. Three rooms were looked at (Vault 111, the Dugout Inn, the Institute's concourse), and they are easy to recognize.
- `f4 walk <Data folder> <cell>`: a window in which one moves through a cell (`view/window.rs`). It ran in a desktop without a screen of its own (`kwin_wayland --virtual`), with Wayland and with X11, and there did what it should for made-up keys and
  a made-up mouse: walking, looking around, time that goes on until the evening, and the two ways out. Passes, images and all that does not turn to the camera stay from one picture to the next, and what the camera does not see is left out. A picture of Sanctuary took 1.2 s before, and
  takes 8 to 10 ms now with its 10,900 things on an Nvidia RTX 3080, with the wait for the graphics card; four pictures of `f4 view` have the same bytes as before.
- Eyes that get used to light: how fast agrees with the game's `ImageSpaceEffectHDR::UpdateParams` for random speeds and times, and on `llvmpipe` the game's shader for it gives the computed brightness after each step. All 11 errors planted for this, the window's clock, the camera's way and what it sees were found.
- Light: the sun without shadows and lamps, light from all sides, and the last pass that puts the images together. What the shaders know agrees with the game's `SetupGeometry` of both passes and with its
  `SetDirectionalAmbientColors` for 5,000 random suns, lamps, colors, views and shaders. On `llvmpipe`, a smooth square has the computed light from the front, from behind and where it mirrors the sun, with that of a lamp above it but not of one too far away, and the finished image is the
  computed sum. Each pixel in the reach of a lamp has the computed light, from four sides and with the camera in its reach. That showed that the world was drawn with wrong depths: it has those from 0.01 to 1, what players see
  of themselves has the others. A real object looked right on an Nvidia card. Of 22 planted errors, one is missed: it turns the triangle that covers the screen upside down, which covers the same pixels.
- Lamps with a cone, half a ball or a box that somebody placed, with pictures in front of them, and with what they make shine: what the shaders know, the picture's matrix and the volume agree with the game's `SetupGeometry` and `UpdateGoboProjection`
  for 5,000 random lamps. On `llvmpipe`, each pixel of a wall has the computed light for 15 lamps. Of 29 planted errors, one was missed at first (marks that one lamp leaves for the next), and the test shows it now. In the owner's rooms, 3,177 of 49,571 lamps
  are cones, 2,561 have a box, 13 are half balls, and 5,133 have a picture. Before, no lamp made anything shine, although 32,172 of them should. In ten rooms that were looked at, the straight edges are gone, and metal shines.
- Shadows of lamps with a cone, half a ball or a whole one, with holes and bones in what throws them (`shadow_pass`): what the shaders know agrees with the game's `SetupGeometry` and `ComputeProjection` for 5,000 random lamps. On `llvmpipe`,
  each pixel of a wall is dark where the line from the lamp goes through one of 24 squares, and else has the computed light, for 22 pairs of lamps and squares near the camera, and again far away, where the images for shadows are smaller. That showed that holes
  threw shadows too, as these shaders have another number for where pictures are. All 71 ways in which the owner's meshes throw shadows and all 25 kinds of lamps have their shaders. All 20 planted errors were found. In ten rooms that were looked at, most changes are small;
  in Vault 81, a railing has its shadow on the wall.
- Parts that turn to the camera, such as the glow around lamps (6,253 parts in 333 of the owner's rooms): all six ways to turn agree with the game's `NiBillboardNode::RotateToCamera` for 5,000 random places and cameras. Of 12 planted errors,
  none was missed. In three of ten rooms, lamps that had no glow have one now. No material file of anything in the rooms asks to bend what is behind it, so that can wait.
- Finished pictures: how bright a picture is on average, light that spreads from bright places, the curve that makes colors from light, and the tables that exchange colors, with the game's shaders. The numbers for the curve and for spreading agree with the game's
  `UpdateParams` of both for random looks and sizes (256 each), and the tables with its `Create3DTextureFrom2D` and `InitImagespaceLUT`. On `llvmpipe`, each pixel of a picture has the color that the test computes on its own from the light. Of 21 planted errors, four were missed at first.
  Two of them change nothing; for the other two, the picture of the test became less regular. Ten rooms were looked at: dark ones stay dark, and bright ones do not glare any more.
- Land: the triangles, corners and sorts of ground of a cell agree byte for byte with the game's `CreateGeometry` and `InitSDM` for 300 random lands and for all 43,784 in the owner's files. Its look agrees with what `SetLandscapeTextureSet`
  makes of random sorts of ground, and its numbers for shaders with `SetupGeometry`. On `llvmpipe`, four stripes with up to four sorts of ground have the computed mix of colors, directions and shine.
- Light outside: the direction and color of the sun, how visible its glare is, the light from all sides and all numbers of the fog agree with the game's `Sun::Update`, `UpdateColors` and `UpdateFog` for 5,000 random weathers, climates and hours. Of 18 planted errors in both, one was missed at first: the random
  climates had too few sunsets close to midnight. Another, rarer case was wrong until a later run met it: if day and twilight last 24 hours, the sun has no direction before sunrise.
  Five places outside were looked at: Sanctuary, Lake Quannapowitt, Finch Farm, Bunker Hill and Lynn Woods.
- Shadows of the sun: where the two images are, which pixels of them are used, and what the shader knows about them agree with the game's `UpdateCamerasI`, `ComputeProjection` and `SetupGeometry` for 2,000 random cameras and suns. In less than 1 of
  100 images, all is one pixel next to it, as the last digits decide how places are rounded. On `llvmpipe`, each pixel of a wall is dark where the line to the sun goes through one of 24 squares, and else has the computed light: in the first image, where both mix, in the second one, where shadows
  end, and for squares so far up that they are behind the image's camera. At first, shadows moved with the camera, as places in the images were taken for going from -1 to 1. Of 17 planted errors, two were missed at first: no square was far enough up, and too few random cameras had
  small pixels. Sanctuary was looked at from three heights, and three other places.
- Sky: the three colors of the sky itself, the sun and its place, the strength of the glare, the colors, alpha and movement of 16 layers of clouds, and the stars and how they are turned agree with the game's `Update` of each for 5,000 random weathers, climates, hours and days. What the shaders know agrees with
  `BSSkyShader::SetupGeometry` for 5,000 random things in the sky, and which shader, depth test and mix each gets with `GetRenderPasses` and `SetupTechnique`. On `llvmpipe`, all have the computed color over the sky, a wall hides all but the glare, and as many pixels of the sun are counted as there are, with and without
  the wall over half of it. All 14 planted errors were found. Sanctuary was looked at around noon, in the evening and at night.
- Water, in rooms and outside (`water_pass`, `f4_scene::water`): the game marks what is under it, gives that the water's color, draws the surface with what it reflects, and adds what it reflects of up to six lamps. What the shaders know about 2,000 random records agrees with what the
  game's `SetupMaterial` writes for a material that its own form has filled, with waves that its own function has moved. So do places and lamps with its `SetupGeometry`, sun and picture with its `SetupTechnique`, and which shaders, depth test and mix each step gets with that and `GetRenderPasses`. The
  comparison found three wrong guesses: the surface does not write its depth, what is under it gets its color in a step of its own, and waves of rivers follow the mesh by another bit than I had read. On `llvmpipe`, still water over a floor and over nothing has the computed colors without lamps, with one
  and with two and one that does not shine on water; what waves bend comes from the computed place, but not from things in front of the water. All 14 planted errors were found. Sanctuary's river and two rooms were looked at.
- Land: the game gives the first normal of a quarter a length of 1 once for each of its points, which can move its last digit. The port did so once, which a run with made-up land noticed by chance. It now does the same, and a test has such normals.
- The brightness of the sun: until now it was without the factor that the record for the look of the whole image has (`IMGS`), in rooms and outside.
- Particles (`f4_scene::particles`): how they are born, age, move, turn, change their color, size and frame, are pulled, slowed down, blown away and bounce off things. The game itself loads each mesh of the owner's files that has particles (`f4_oracle::scenes`) and runs it beside the port for 7 seconds with the same
  random numbers, once without wind near the camera and once with wind far away. In all 361 systems that could be compared, both have the same number of particles at each of 220 times, and at least nine of ten are in the same place with the same look; the others bounce or swirl, which makes the last digits grow.
  That showed two wrong guesses: wind changes the speed and not the place, and at most 15 particles are born at once. All 9 planted errors were found.

### Wave 1 of 1 January 2027

Each has a note of the same name in `notes/`, with the tests, the planted errors and what was not tested.

- **Saves** (`1-saves`): `f4_formats::save` reads a whole `.fos` file and writes the same bytes again, for all four saves of the owner. The game's own functions find the same in them. `f4 inspect` shows them.
- **Havok's files** (`1-hkx`): `f4_formats::hkx` reads 17,510 `.hkx` files and 278,098 blocks in meshes without an unread byte, and the game's own reader says the same. No damaged file makes it panic: 45.7 million were tried.
- **Particles drawn** (`1-particles-draw`): smoke, steam and dust in `f4 view` and `f4 walk`, with the game's shaders. Corners, looks and the numbers for shaders agree with the game.
- **Visibility** (`1-umbra`): `f4_formats::visibility` reads all 1,422 `.uvd` files, and `f4_render::visibility` says what a camera can see. The game never saw anything that we do not.
- **Scripts** (`1-vm`): `f4-script` links all 10,271 scripts of the owner and runs their functions. 54,026 calls gave what the game's own machine gives.
- **Ways** (`1-paths`): `f4-navigation` finds the same triangles and the same lines as the game, to the last bit.
- **Leveled lists and templates** (`1-templates`): `f4_forms::draw` and `f4_forms::inheritance`, with the same dice as the game: 7.5 million draws and 3.8 million choices.
- **Sounds** (`1-sound`): `f4-audio` decodes all 166,959 sounds of the owner. They agree with `ffmpeg` to 0.00001.
- **Menus in tests** (`1-scaleform-start`): the game's own player opens 345 of 349 movies, and is asked what they show and call.

### Wave 2, begun on 1 January 2027

Each has a note of the same name in `notes/`, as in wave 1.

- **Settings and mods on the disk** (`2-settings`, `1-drops2`): `f4_platform::settings` reads and writes the player's `.ini` files as the game does, all 2,348 settings of them, also in Proton's prefix. `f4_platform::mods` and `f4_forms::load_order::Library` know which mods are there and turn them on and off.
- **Controls** (`2-input`): `f4_platform::input` turns keys, mouse and gamepad into actions, with changed controls, what quests forbid, and shaking.
- **What things carry with them** (`2-extra-data`): `f4_world::References` holds all 1,792,842 references of the official plugins, with locks, owners, doors and links.
- **What a save says about forms** (`2-save-forms`): all 26,622 objects and 14,840 actors of the four saves are read to the last byte and give the same bytes again. Forms move with their plugins when the load order changes.
- **Magic** (`2-magic`): `f4_gameplay::magic` says what an effect does, how strong it is, what it costs, and how it is described.
- **Grass and distant land** (`2-grass`, `2-distant-land`): `f4_scene` chooses the same plants and the same blocks as the game.
- **Scripts at once** (`2-stacks`): many stacks that wait, share their time and run out of memory as in the game's own machine.
- **Animations** (`2-animations`): `f4-animation` reads all 16,147 animations and 884 skeletons and gives the same poses.
- **The game's graphs and menus in tests** (`2-behavior-start`, `2-scaleform-answers`): the game's own behavior graphs run, and its menus get answers from a made-up game.
- **The rest of particles** (`2-particles-rest`): looks that change with time, 17,123 effects without a file of their own, and four mistakes of the original fixed.
- **Packages: where and who** (`2-ai-package-places`): `f4_ai::packages` turns the place or the target of a package into an area or a reference.
- **Shapes of combat** (`2-ai-shapes`): distance and overlap of 441 pairs of shapes, equal to the bit, in four rules.
- **People who look around** (`2-ai-faces`): `f4_ai` lets eyes dart, lids blink, faces feel, and heads turn to whom they notice, as the game does. Nothing shows it yet.
- **Packages: when and whether** (`2-ai-package-rules`): which of somebody's packages runs, by its hours, its conditions and what it is for. 4,890 packages of the owner mean the same.
- **Numbers of combat** (`2-ai-formulas`): `f4_ai::combat::formulas` has 119 formulas, such as how long somebody hides, shoots and waits, equal to the bit.
- **Shapes and questions to them** (`2-shapes`): `f4_physics::World` answers rays, moving shapes and what is near, for all shapes in the owner's meshes, as Havok does.
- **Tools for poses** (`2-pose-tools`): from a skeleton to its ragdoll and back, mirrored poses, arms that reach, heads that look, and feet on the ground.
- **Levels and perks** (`2-progress`): experience, levels, points, perks with what they need, books and magazines.
- **Statistics** (`2-statistics`): all 99 numbers about the player, and scripts that wait for one.
- **Real devices** (`2-hardware`): `f4 walk` listens to keyboard, mouse and gamepad by the player's own settings. Nobody has tried it with real ones yet: `notes/2-hardware.md` says how.
- **The rest of a save** (`2-save-people`): all 50,698 changed forms and 136 parts of the four saves are read to the last byte, and give the same bytes again. Five parts stay bytes.
- **The player for menus** (`1-ruffle`, in `experiments/ruffle`): all 46 menus do the same in Ruffle as in the game's own player. After the second session (`1-ruffle-2`), FallUI - HUD does too, pictures look right, and its renderer runs on our device.
- **Loading and resetting places** (`2-cells`): `f4_world::cells` keeps the cells around the player, and makes rooms and areas new after some days.
- **The start** (`2-start`): files, plugins, settings and texts are found in the order of the game, and what is missing or broken is left out and named.
- **Limbs** (`2-dismember`): which limbs a hit breaks or cuts off, and what of a mesh is then shown.
- **Steps of packages** (`2-ai-procedures`): in which order people do the steps of their packages, for all packages of the owner and made-up ones.
- **Impacts** (`2-impacts`): sounds, effects and marks of shots, blows and steps, also on skin.
- **Parts of weapons and armor** (`2-weapons-made`): objects get the same parts, and the same numbers from them.
- **Who notices whom** (`2-ai-detection`): sight, sound, and what people remember of it.
- **Inventories** (`2-inventory`): stacks, taking, giving, wearing, prices, and containers that fill themselves.
- **Scripts on things** (`2-script-events`): things get their scripts and properties, and scripts hear what happens. `2-script-bridge`: all 876 functions of the game get and give the same values. `2-script-linking`: the rest of loading scripts, the same answers to 6,949,046 questions about all scripts.
- **Heads** (`2-heads`): people in `f4 view` have their heads, as the game's own finished ones.
- **People who move** (`2-view-animations`): `f4 view` shows somebody with any animation.
- **Values, and the tree of combat** (`2-ai-values`, `2-ai-tree`): health, points and perks of people, what delays recovery, and the machine that runs fights with all its trees as data.
- **Grass and distance, drawn** (`2-far-draw`): `f4 view` draws both.
- **What happens in the world** (`2-ref-events`): `f4_world::events` tells who listens, in the order of the original.
- **Sound** (`2-mixer`): `f4-audio` mixes 128 sounds with places, echoes and categories, and plays them.
- **Dialogue and scenes** (`2-dialogue`), **settlements** (`2-settlements`: power, food, water, happiness, rules for building), **crime** (`2-ai-crime`: factions, owners, witnesses, bounties) and **who appears** (`2-who-appears`: levels, health, looks and legendary enemies) in `f4_gameplay` and `f4_forms`: the rules, compared with the game. Nothing calls them yet.
- **Places** (`2-places`): locations, areas with enemies and regions of all 62,394 cells.
- **What nothing reaches** (`2-unreachable`): 3,911 more functions that the program cannot reach are closed.
- **Crafting** (`2-crafting`): what one can make, what it costs, which junk is taken apart for it, and parts of weapons and armor at workbenches.
- **Menus** (`2-ui-stack`, `2-ui-objects`): `f4_ui` keeps the menus that are open in their order, tells their movies what happens, translates their text, colors them, and shows the bar of buttons. No Flash player is behind it yet.
- **The radio** (`2-radio`): which stations one hears where, how well, and what they play.
- **Conditions about people** (`2-conditions-people`): the 250 of 479 functions of conditions that ask about somebody.
- **Everything that flies** (`2-projectiles`): bullets, arrows, missiles, grenades, mines, flames, beams and cones.
- **Behavior graphs** (`2-behavior-graph`), **clips and speeds** (`2-clips`): `f4_animation` runs all graphs of the owner as the game does, still without bones, and knows which file is for whom and how fast it walks.
- **The camera** (`2-camera`): in first and third person, in dialogue, in furniture, and for V.A.T.S.
- **Using things** (`2-ref-actions`): doors, containers, locks, terminals, furniture, levers, and what things say when one looks at them.
- **Saves into the world and back** (`2-save-load`): references, people, cells, the player's place and inventories of the four saves.
- **The rest of races, and what perks do** (`2-races`).
- **The running game** (`2-wire`): `f4 walk` runs `f4_game::Game::frame`, and cells come and go with the player. They stand on the ground, stop at walls and climb stairs (G flies), walls of rooms hide what is behind them, the weather is the game's own, and what is hit gets a mark. `f4 walk --save <file>` goes on from a save. `notes/2-wire.md` lists what has a caller and what has none yet.
- **Meshes that move by themselves** (`2-node-animations`): doors, machines, lamps and signs. `f4 view` shows them as they are before anybody used them.
- **Cloth** (`2-cloth`): what belongs to hair and clothes is read and hangs on the bones. The solver and the skin are the next slices.
- **Whole paths** (`2-path-builder`): through doors, over several cells, around hazards, and as curves.
- **Quests** (`2-quests`): beginning, stages, objectives, aliases, the journal, and the stories that start quests, compared with the game. Nobody does in the world yet what they ask for.
- **Worlds** (`2-worlds`): what a world takes from its parent, its map, and which parts of the local map one has seen.
- **Heads that follow somebody** (`2-head-tracking`): whom people look at, and how eyes, head and body turn.
- **Scripts in a frame** (`2-script-frame`): when scripts run, what is put off for them, their logs, and the functions of `Debug`. The running game does not call it yet.
- **Lamps** (`2-lamps`): which lamps light what, how bright a place is, flickering, and sharper shadows of the sun for people. What draws the picture does not use it yet.
- **Solid shapes** (`2-solids`): solids around points, blocks, and how heavy and how hard to turn any shape is.
- **Inputs of packages** (`2-ai-package-data`): what a package gives its procedures, the packages that the game makes itself, and both in saves.
- **Timers and registrations** (`2-script-timers`): what scripts ask to be told later: timers, who sees whom, distances, hits, items, menus. The running game does not call it yet.
- **The world of bodies** (`2-bodies`): `f4_physics::Engine`, a port of the original's engine: bodies come, go, move, change and are weighed. No time passes in it yet; slices 9 to 13 of Havok add that.
- **Saves as the player sees them** (`2-save-manager`): names, slots, quicksaves and autosaves, whose saves they are, what is in the way of saving, and the order of all steps of saving and loading. The running game does not call it yet.
- **All 479 functions of conditions** are there now: `2-conditions-world` has the 229 about quests, places, scripts, items, time and weather. Who builds the world has to answer what they ask.
- **Scripts and things** (`2-script-things`): the 52 functions with which scripts ask and change references: locks, doors, links, keywords, items, values.
- **The console** (`2-console`): takes lines apart and runs them, with the table of all 1,339 commands from the owner's executable, macros, loops and batch files. What the commands do to the world is not there yet.
- **From bones to cloth** (`2-cloth-skin`): all steps of hair and clothes but the falling itself, which is `2-cloth-solver`.
- **Names, modes, markers and keys of menus** (`2-ui-names`): which parts of the HUD are shown when, the markers of the compass, who gets a key, and changing the keys. Nobody carries out yet what a key asks for.
- **From a direction to a speed** (`2-walk-speeds`): how people, the player and what flies get faster, slow down and turn, when an animation takes over, and how it is corrected. Nobody is moved by it yet.
- **The Pip-Boy's frame** (`2-ui-pipboy`): the tree of values that its movie shows, pages and tabs, raising and turning the arm, and the functions that the movie calls. Its pages (status, items, data, radio, map) come next.
- **Hacking, terminals and locks** (`2-hacking`): both menus and the game of words, without the models that they show.
- **The frame of combat** (`2-combat-frame`): what one fighter and all fights keep in mind, when a fight begins and ends, what is said and the music. Groups, aims, weapons and areas come next, and make fighters of actors.
- **Idles and furniture** (`2-idles`): which idle somebody plays, where one gets in and out of furniture, and when animations of things end. Which clip a graph plays after an event is not read yet (`AnimTextData`).
- **Falling cloth** (`2-cloth-solver`): all rules, colliders and wind, compared with all 183 pieces of cloth. With `2-cloth-skin`, whoever has an actor can let hair and clothes swing.
- **Lips** (`2-lips`): the movement of a face that says a line, from its file and the place in its sound. Talking itself joins them later.
- **Poses out of behavior graphs** (`2-graph-clips`): what 214 graphs make of bones and movement in each step. Looking, aiming and feet on the ground are not there yet.
- **Items in menus** (`2-ui-items`): cards, lists, sorting, and the menu of containers.
- **Small classes that scripts call** (`2-script-classes`): 87 functions of 20 classes, such as `Math`, `Utility`, `FormList` and the leveled lists. The running game does not answer their traits yet.
- **Rules in behavior graphs** (`2-graph-rules`): all kinds of modifiers that set variables and send events, each alone against the game, and how vertibirds are carried when they land.
- **Helpers of movement** (`2-ai-agents`): walking around others, sprinting, stairs, bumping into somebody, and getting away from where one is stuck. The controller that runs them is next.
- **What people do now** (`2-ai-choose`): which package somebody has at an hour, what interrupts it, orders to companions, and what they did while nobody looked.
- **Clouds near the ground**: the first thing that the owner saw when they walked through the game. They are models of the sky that one only sees from afar, and are left out near the player now.
- **The console** (`2-commands`): all 470 commands that answer ask the running game, and say so if nobody knows the answer yet. Of the others, those for settings, time and global variables work. The rest comes group by group.
- **Dark corners, flares and screens** (`2-dark-corners`): shadows where surfaces meet, flares of a lens, looks of places that turn into others, and how the Pip-Boy, V.A.T.S. and menus on glass are laid over the picture. Nothing calls them yet: `notes/2-dark-corners.md` says in which order to connect them.
- **Small questions about forms** (`2-form-basics`): keywords, names, sizes, parts, slots, needed objects and numbers for what is made while playing.
- **Scripts in saves** (`2-script-saves`): the machine of the scripts is read from the four saves and written back, with all that waits and runs.
- **Limbs that come off** (`2-cut-limbs`): with `--lost` in `f4 view`. Nobody loses one by themselves yet.
- **Life and death** (`2-ai-life`): who is down, dies, bleeds, swims, sits or is commanded, who vanishes when, and when bodies are taken away.
- **Who casts magic** (`2-casters`): from aiming to the effects on somebody, rows of effects, drugs and addictions. What each kind of effect does comes next.
- **The person in the Pip-Boy** (`2-pipboy-person`): health, limbs, effects, special and perks as its movie gets them.
- **The HUD** (`2-ui-hud`): which parts there are and when each shows itself. What is in the meters, the messages and the compass comes next. `iMapMarkerFadeStartDistance` and `iMapMarkerFullAlphaDistance` do work in the original, other than `2-ui-names` says, so `hud::markers` has to read them yet.
- **Where bodies touch** (`2-contacts`): shapes against shapes, and the points between two bodies over time. The solver comes next.
- **The Pip-Boy's map** (`2-pipboy-map`): markers, goals, supply lines and doors of the world and of a place, fast travel, and the picture of the local map. Nobody compared that picture with the game on a screen yet.
- **Who fights together** (`2-combat-groups`): what a group knows of its targets, how it searches, clusters, and how strong both sides are. Targets and places come next.
- **What plugins ask of forms, scripts and menus** (`2-plugin-forms`): 153 of 202 functions that the script extender's plugins call; 35 wait for other tasks.
- **Things in the Pip-Boy** (`2-pipboy-items`): the list with its stacks and order, cards with differences to what is worn, components, favorites, and what one does with a thing.
- **Where fighters aim and look** (`2-combat-aim`): places to aim at with their ranks, leading a moving target, missing on purpose, where the eyes go, the cone and the kick of a weapon, and which animation fits a movement.
- **Events of animations** (`2-anim-events`): which clip comes after which event, where it leads somebody and when their feet touch the ground, and which animations belong together for two people.
- **Things with bodies** (`2-objects`): which objects of a mesh have which bodies, one following the other, joining, taking apart and holding them, limbs that come off, sizes, and bodies in saves.
- **Following a path** (`2-path-follow`): corners, shortcuts, arcs, arriving, flying, and travelling unseen.
- **Scenes** (`2-scenes`): people who talk, lines and choices, and scenes with their phases and actions. The menu for it, and who chats with whom, come next.
- **Choosing a weapon** (`2-combat-weapons`): what fighters have, how good each is at a distance, and when they change it.
- **Quests, settlements, radio and statistics in the Pip-Boy** (`2-pipboy-quests`). All its pages have their numbers now; the real movie with all of them comes with Ruffle.
- **Tools for who makes mods or looks for errors** (`2-dev-tools`): measuring scripts, descriptions of packages, quests and the story, pictures of shapes, bones and openings, and messages of Havok. 59 functions wait, mostly Havok's writer of files.
- **Debris that flies off walls** (`2-debris`), without Nvidia's library, on every system. Nobody draws it yet.
- **Bones that turn and move** (`2-graph-bones`): people look at things, aim, twist, stand on uneven ground and hold their weapon with both hands. Connecting it waits for actors.
- **Clouds that stand in the world, and light from outside** (`2-sky-models`): banks of clouds on the horizon, and windows that follow the hour. The view does not call it yet.
- **Commands about what one sees and hears** (`2-commands-show`). About 25 of them only do something once the view and the game read `Engine::display`.
- **Commands that are empty in the released game** (`2-empty-commands`): 55 do what their help says, 79 say what they wait for, and 69 why they do nothing. Pictures over the game, which 33 of them need, wait for the view.
- **Smooth edges, focus, blur, and what bends the picture** (`2-smooth-edges`): TAA and FXAA, depth of field, double vision, heat, glass and the Stealth Boy. The view does not call it yet.
- **Commands that show scripts, quests, forms and settings** (`2-commands-state`). The console of the running game still has to lend them its quests, scripts and settings.
- **What fighters keep away from** (`2-combat-threats`): threats such as grenades, and the questions that fighters ask about each other.
- **Commands that change people, things, places, weather and time** (`2-commands-people`, `2-commands-world`): 146 and 53 do what they do in the game. Much of the rest waits for values, spells and an inventory of each actor in `Engine`.
- **Flash** (`2-flash-crate`): `f4-flash` opens all 46 menus with our Ruffle and runs their frames, without a picture yet. Building needs Java.
- **Fine depths** (`2-fine-depth`): signs no longer fight with their walls.
- **What plugins ask of the scene** (`2-plugin-scene`): sequences, meshes, materials and textures. 75 functions wait for types that are not there.
- **Lightning, ropes, fading and wind** (`2-lightning`): bolts, cables, groups of triangles that fade far away, and trees in the wind. The view does not call it yet.
- **What plugins may ask of people, references and cameras** (`2-plugin-world`): 120 functions that nothing in the game calls. 64 wait for parts that are not there yet.
- **Meters of the HUD** (`2-hud-meters`): health, action points, critical hits, experience, fatigue, the health of an enemy, radiation, ammunition and effects. Nobody calls them in the program yet.
- **Solver** (`2-solver`, slice 10 of `notes/2-map-havok.md`): things fall, hit each other, slide, bounce and lie, as in the game. Joints hold nothing yet, and nothing comes to rest.
- **Compass, crosshair, hits and scopes** (`2-hud-compass`): markers on the compass and in the world, also in power armor, the crosshair with its spread, and the view through a scope. Nobody calls them in the program yet.
- **Keeping out of each other's way** (`2-avoid`): people slow down, go around others and edges, open doors, and give up if they cannot get through. The controller that puts all of it together comes next.
- **Constants that stay** (`2-constants`): no picture makes or drops a buffer any more, if the things in it are those of the one before. That was why walking was choppy. Without a graphics card, the processor needs less than half of the time for a picture; it is not measured with one yet.
- **What the HUD tells** (`2-hud-messages`): messages in the corner, news of quests, places, experience and perks, help, and subtitles. With `2-hud-meters` and `2-hud-compass`, all parts of the HUD are there but for what one looks at. A HUD with all of them comes next.
- **How closely somebody is looked at** (`2-ai-levels`): who thinks in which frame, by where they are; the lists of those close and far away, who is near the player, and effects that end by themselves. Nobody has it think about real people yet.
- **Particles that follow** (`2-particle-forces`): animations that change particles, skins that let them go, things that move and take them along, and flames that many places share. `f4 view` does not draw these yet.
- **JSON as the game reads it** (`2-json`): with comments, loose numbers and names that come twice, for materials, segments of meshes and bones of bodies. Their readers still use `serde_json` alone.
- **One frame** (`2-one-frame`): the stages of a frame are in the order of the game, by a whole frame of its own with 114 calls. What the original puts off for the main thread is done at once here, in the same order.
- **Rows of Havok that the reader of its files answers** (`2-havok-closed`): 852 rows are closed. 45 rows that only save files are closed as `dropped`; M12 opens them again for `SaveWorld` and the cloth of meshes ("only saves files of Havok" in the ledger).
- **Whom to fight, and from where** (`2-combat-targets`): choosing a target, the rings of places around one, and areas that somebody holds or stays in, with their parts of saves.
- **Parts of things, and what workbenches do** (`2-workbench`): weapons and armor in the world have their parts and names, and building, cooking, repairing and taking apart change what the player and the containers have. Scripts can change parts too. Nothing calls it yet, and the menus come later.
- **How people spend their time** (`2-procedures-live`): sitting, sleeping, eating, idle markers, and sandboxes, in which people choose among all of it, with their parts of saves. Nobody in the running game does it yet.
- **Keeping away and keeping watch** (`2-procedures-guard`): fleeing, staying away, guarding, keeping an eye on somebody, hovering, circling and grabbing from the air, with their parts of saves.
- **What the files know of solid things** (`2-solid-data`): the corners of the sides of solids, and which triangles of a mesh are one piece or lie inside of a surface, come with each shape from the files, so contacts do not have to find them.
- **What people in a fight do with their hands** (`2-combat-attacks`): which attack they choose and when, shooting in bursts, blows, blocking, bashing and throwing. It waits for the slice that makes a fighter of an actor.
- **Magic and potions in a fight** (`2-combat-magic`): which magic, chems and stimpaks people choose, when they take them, and casting, holding and letting go.
- **Files, pictures, fonts and words for movies** (`2-flash-files`): menus get all that they ask for from the owner's files and mods, with the fonts and the language of the game.
- **How magic looks** (`2-magic-looks`): glows, models, rain and other effects on people and things begin, change and end as in the original, and are saved. They say what has to be drawn; drawing it comes next.
- **Rules of building in settlements** (`2-build-rules`): the building menu with its rows, storing, scrapping, repairing, wires and power, doors with terminals, and what belongs to a settlement. It says what has to be done, and the world that does it comes next.
- **Doing something with an object** (`2-procedures-use`): people use, lock, find and take things, play idles, cast, shoot and look at something, as their packages say, with their parts of saves.
- **Menus drawn into the picture** (`2-flash-draw`): on the screen, on glass with its backdrops, and on the old monitors of terminals and the Pip-Boy, with their lines and flicker. `f4 view` does not show them yet.
- **The HUD as a whole** (`2-hud-whole`): all 28 parts run together from one set of facts, which is found out once in each frame. What the game has to answer for it is one trait, for the task that wires the game together.
- **What one looks at, and the small list of a container** (`2-hud-rollover`): prompts with their buttons, words for companions, which things come first, taking them, and which fusion core goes into a frame. Which buttons perks and scripts add is still missing.
- **Bodies that walk** (`2-walkers`): a shape that looks where it can go, and a real body that the solver moves, with steps, slopes, pushing others and ground that moves. Nobody walks with it in the program yet: how actors stand, jump, fall and swim comes next.
- **Placing things in a settlement** (`2-build-place`): what is picked up and what goes with it, where it is held, the ground below it, snapping, whether it may stand there and why not, putting it down, and what falls when its support goes. The menu for it comes next.
- **Joints** (`2-joints`): balls, hinges, limbs, sliders, welds and rods with limits, friction and motors, and joints that break, all in the step of the physics. Two capsules touch as in the original. Ragdolls can build on it.
- **Rest, and surfaces with rules of their own** (`2-rest`): things come to rest and wake in groups, also those that a joint holds. Belts, soft and heavy surfaces, a highest push, and triangles that one can go through from behind.
- **Each kind of magic** (`2-magic-kinds`): what every effect does when it starts, as time goes by and when it ends, such as light, disguises, cloaks, wards, jetpacks, summoned people, telekinesis and paralysis, with all that saves keep of them. What they ask of the world comes from a trait, and the game does not call them yet.
- **Bones that swing, with the files of all add-ons** (`2-bones-dlc`): the swarm of Nuka-World moves as in the game now, as its weight and its springs follow variables too. Creatures turn with the ground like in the game. Nothing is left out of these tests any more.
- **People go along** (`2-procedures-walk`): follow somebody, bring others somewhere and wait for them, patrol from marker to marker, wander, pursue, and companions who are put beside the player. Who carries out their orders in the world comes next.
- **Menus for talking and trade** (`2-menu-people`): answers and how hard they are, who talks with whom and who is interrupted, and trade with its basket, prices and investments. People, scenes and inventories are not connected to them yet.
- **Forms when all plugins are read** (`2-after-reading`): `Forms::finish` takes out of all lists what does not exist, and gives each form what it gets from others, such as armor, scrap, answers, scenes and templates. It was compared with about 266,000 forms of 106 types. The places that load plugins do not call it yet.
- **Favorites, books and holotapes** (`2-menu-favorites`): the cross of favorites and what each key does, books and notes with their pages and pictures, and programs on holotapes with what they save. The model of a book comes with the models of menus.
- **Models in menus** (`2-menu-models`): the thing that one turns and brings nearer, its lights and background, and the cameras of the HUD, the Pip-Boy, terminals, locks, books and workbenches. Weapons and armor are shown without their parts for now.
- **What only the player keeps** (`2-player-story`): all that saves have of the player, byte by byte, sleeping and waiting, holotapes with a voice, the light of the Pip-Boy, terminals that lock one out, containers that glow, and how little health looks and sounds. Before that part of a save comes what actors think, which is next.
- **The main menu, and the menu that stops the game** (`2-menu-start`): saving, loading and deleting, all settings of the three pages, changing keys, characters, survival, help, the first picture and the credits. Whoever runs the game gives them saves, settings and videos.
- **How fast and how large people are** (`2-body-speeds`): speeds by race, load, wounds and weapon, sprinting, turning, where eyes and feet are, jumps, and what a fall costs. Nobody in the running game calls it yet.
- **What a hit does to a body** (`2-wounds`): falling, lying and getting up, staggering, cries, being bumped into, lost limbs, blood, and turning to ash or goo. It tells others what to do, and the hits themselves come next.
- **Boxes, waiting, fading and loading** (`2-menu-boxes`): questions with buttons, the line with a key, the four actions around a thing, commands for companions, sleeping and waiting, black and white pictures, help, skipping videos, and the loading screen with its hint and model.
- **The menus for a character** (`2-menu-character`): the chart of perks, S.P.E.C.I.A.L., and the menu for looks with faces, bodies, hair, colors and undo. In the original's movies a member that is set can call the game at once; `Movie::set_member` cannot do that yet.
- **How magic is drawn** (`2-effects-draw`): glows, models and sparks on bodies, lights, rain and snow that stop at roofs, and changes of the whole picture. `f4 view` does not call it yet.
- **Kinds of projectiles** (`2-projectile-kinds`): beams, flames, grenades, missiles, cones, arrows that stick, walls, flashes, and all of them in saves.
- **Ways through a fight** (`2-combat-ways`): the search for a place to shoot from, to flee to, or to get behind somebody, with danger, areas and cover. Cover itself and the paths of a fighter come next.
- **People who talk** (`2-talk`): greetings in passing, remarks, chats between two people, going to each other, talks with the player and how they are interrupted, and the steps of packages for it. The running game does not call it yet.
- **V.A.T.S.** (`2-vats`): who can be chosen, the chance for each part, the queue of shots and what it costs, critical hits, the commands, the cameras, kills in the middle of a fight, and how time goes. The menu and the frame have to call it.
- **Somebody who fights** (`2-fighter`): who is an enemy and why, how a fight begins and ends, calling for help, and all parts of a fighter in one struct with their order in a frame.
- **Packages that the game makes itself** (`2-made-packages`): alarms, fleeing, guarding, warning, watching fights, following and escorting, in saves too. Travelling and following in sight, and the lists of followers, are still missing.
- **The world of physics for a cell** (`2-cell-physics`): `f4_world::physics::CellPhysics` with its steps, listeners, winds, springs for what is carried, and what happens when a thing wakes or rests. The game's own `bhkWorld` runs in tests now.
- **The parts of somebody who walks** (`2-walker-parts`): one controller with its 30 parts, the 17 sets of them, the order in a frame, messages, and saves. All 5,039 controllers of real saves come back with the same bytes.
- **Going somewhere** (`2-actor-travel`): the request for a path, flying, landing and crashing, doors, leaps, and a safe place for who is lost. The frame of an actor, which joins all of it with a body, is still missing.
- **What people wear and hold** (`2-equipment`): putting on and taking off with all rules and slots, changes that wait, the best weapon and ammunition, outfits, dropping, losing and picking up, protection and weight. Spells in the hands, changing animations and the queue in saves are still missing.
- **Hits, explosions and hazards** (`2-explosions`): the record of a hit from blow, shot, trap, fall or explosion with everything that changes its damage, explosions with what they reach and push, chains from one person to the next, and fire, gas and radiation that stay. What a hit then does to somebody is still missing.
- **Merchants** (`2-trade`): who sells what and when, what they offer from chests, shop and pockets, prices in both directions, and deals that really move things and caps. All 121 factions of the owner that sell trade the same.
- **Ragdolls** (`2-ragdolls`): poses into bodies and back, bodies that are held, pulled or pushed towards an animation, finding how somebody lies, and getting up, for all 26 creatures of the base game that have one. Putting them into the world, and limbs that are stuck in a wall, are still missing.
- **What one looks at, as facts of the HUD** (`2-prompt-facts`): the prompt, the small list of a container and the choices are in `hud::facts::Facts` with everything else, so all 30 parts of the HUD do the same as in the game. An engine has to implement `facts::Senses`.
- **Debris that is drawn** (`2-debris-draw`): all pieces of a model in one call, with the game's own shaders, and `f4_game::debris::Debris`, which makes what a surface is made of fly off where a bullet hits. Off until the viewer joins it.
- **The menus for building a settlement** (`2-menu-build`): the tree with its rows of models, what a thing needs, the bar about the settlement, all keys, and choosing a settlement for a supply line.
- **People in the running game** (`2-real-people`): `Engine::people` and the inventories beside it: who somebody becomes by chance and level, values, perks, life, recovery, commands and conditions that ask them, and what saves say of them. Magic, scripts and crimes do not ask them yet.
- **The menu for mods** (`2-menu-mods`): the game's own page with the plugins on the disk, without signing in anywhere: turning on and off, moving, deleting with each file named first, and what is wrong with a plugin. `f4_platform::mods::ModFolder` is the only thing that deletes files of mods, and only in `Data`.
- **Looking at somebody, more exactly** (`2-look-exact`): what differed was no estimate of a root, but the sign of numbers that are 0 but for rounding. Both sides have one rule for that now in the tests, and the tolerances are 3 to 10 times smaller. 3 of 3,800 runs still differ, as a bone arrives one step sooner.
- **Maps** (`2-ai-map`, `2-map-engine`, `2-map-forms`, `2-map-havok`, `2-map-interface`, `2-map-rest`, `2-map-script`): nothing is ported by these. They closed about 60,000 rows that nothing uses, that are copies, or that come from the compiler, and cut all the rest into slices. Each folder of the original has a map now.

### M6, before porting

- The game's own Havok runs in tests: worlds, bodies, the owner's shapes, rays and single steps. 12 tests compare it with what is worked out by hand and with the meshes that one sees. Nothing is ported yet.

### Without Bethesda.net

- Its 4,673 functions are dropped, and `DECISIONS.md` lists what the game asked of it, with an answer for each. Mods on the disk do not depend on it.

## Not tested

- Shaders: what a shader for corners gets from a mesh and gives to the next stage (the place, and the distance from a plane that cuts off what is behind it, in 15 shaders), and 24 shaders for pixels that only write depth or leave pixels out. They are translated and checked by `naga`, but not compared.
- The geometry pass: pictures of the game itself were not compared yet. Fog, wetness and hair are only tested as numbers for shaders. The test leaves out features that need textures or numbers
  which the port does not have yet (see "Next slice"). For a material's hair color and the values of its lower layer there is no place yet. Which samplers and states the game sets was read, not compared.
- Decals: in which order they are drawn, how much closer they are brought and what they do not write was read, not compared. The game's own decals from shots and blood are something else and not there.
- Surfaces that one can see through: that they are sorted together with effects, their blending and their samplers were read, not compared. Their shine is only tested as numbers for shaders. Shadows on them, hair, plants that move with the wind and screens are not
  drawn in this pass. Of the game's functions, `GetRenderPasses_Forward`, `SetupMaterial` and `SetupGeometry` stay `todo` in the ledger, as parts of them are missing.
- Particles: 196 meshes were not compared, as the test does not know how to let the game load their root or one of the steps. Nor were systems whose name is there twice, or that do what is not ported.
- Effects: particles, effects that cover a body, screens of devices, effects with soft edges on the surface of something else, and those that bend what is behind them are not there yet. In which order they are drawn, how they are mixed (`GetAlphaBlendMode`) and which textures and samplers they get was
  read, not compared. The fog's distances do not depend on how far one can see, as they do in the game where there is no distant land.
- Bones: nothing moves yet, so only the pose of the file is drawn, and nothing gets bones from a skeleton in another file as people do. Which texture stands in for which was read, not compared.
- Rooms: no picture was compared with the game itself. The radius and strength of placed lamps, which parts of a mesh are hidden, what depends on other things, and which colors a room takes from its template were read, not compared, as were which shape, picture and features a lamp gets from its record. Things that a later plugin moves to
  another cell show up in both, things that depend on one in another cell are taken for being there. Combined meshes are not used; their parts are drawn one by one.
- Outside: no picture was compared with the game itself. Which cells around one are there (two in each direction), which weather there is at first, that things of the whole world are there if they stand in these cells, that a world can take its land and climate
  from another, and that hidden quarters are left out was read, not compared. The look of the picture at dawn and dusk is that of the nearer time, where the game mixes two. A change of the weather, wind, rain, distant land, trees and buildings far away, and grass
  are not there. What is around things is black, so shiny things are darker than they should be.
- Finished pictures: in which order the passes run and how they read images was read, not compared. What makes the picture fade, blur or change for a while (`IMAD`), smooth edges, dark corners (ambient occlusion) and blur of
  what is far away are not there. Rooms where one sees the sky take their look from the weather in the game, here from their own record.
- Water: no picture was compared with the game itself. Which water a cell, a world and a placed thing have, how high it is, in which cells it is drawn, which lamps are its first six, which images and samplers it gets, and that it is drawn after the sky and before what is clear was read, not compared.
  Missing are reflections of the picture itself, which the original has unless its settings say otherwise, rings and waves around what moves in it, the look from under water, and water in rooms where one sees the sky. So the game's functions for water stay `todo`
  in the ledger.
- Sky: no picture was compared with the game itself. In the evening, the glare makes the whole picture orange: its shader leaves out how clear its texture is, so this follows from the code, but it may look different in the game. The game compares the number of pixels of the sun with 1,500 whatever the size of the picture,
  and takes up to a fourth of a second to get there. That the glare is drawn after the sky and before what is clear was read, not compared. Moons, the flares of a lens, and the sky in rooms where one sees it are not there. In `f4 walk`, no day ends for the stars, and the weather stays the same.
- Windows: `f4 walk` ran on Linux only, and nobody has used it with a real mouse and keyboard yet. It shows the cells around its start and loads no others when one leaves them. How fast it is on other graphics cards was not measured.
- Where the camera of `f4 view` stands follows the game's markers, but not its doors.
- Light: which images and states the game sets was read, not compared. Rough surfaces, light from behind and through things only ran in the game's shaders, without computed results. Clear surfaces and effects take each lamp for a ball without a picture. What `NO_RIM` changes is not tested. For shadows of lamps, how the size of their images and the distance where they end follow from the lamp's place, their depth's bias and what throws them were read, not compared; they do not move with plants in the wind, and lamps do not fade in with their models. For shadows of the sun, what throws them, their depth's bias, and in which rooms and worlds they are was read, not compared. Those of things above or below what the camera sees are found in another way than in the game, which could leave out others. The game also moves them only a few times while the sun goes on, and draws the player and others near the camera sharper; neither is there yet. Lights that come from all
  sides on their own (`bAmbientLight`), light for characters, reflections of the surroundings, decals, wet surfaces and light in tiles are not there yet.
- What older answers had (`DATA`, `TRDT`): the port does not read it. The owner has none.
- The kind of face in an answer (`TRDA`): the original does not turn its number into one of the load order, so it finds the label only in the first plugin. The port turns it. All real ones are from there.
- Scenes with a template: the original takes over phases and actions of it in a later step that is not ported yet (`InitItemImpl`). 548 records of scenes name one. Fields that do not belong into a scene, or an action of an
  unknown kind, end that action or the whole record in the original.
- The group of old topics whose `DATA` says 0: the original looks it up by the occasion, in a table of 125 that the port does not have yet. 1,103 real records are like that.
- Fields of worlds behind the first `WLEV` if the second one is missing: the original then skips one. Levels that are longer than they should be: it loses the last one. The owner has neither.
- The game has no type for `LAYR`, `DLVW`, `NOCM`, `OVIS` and `SCCO`: it cannot make such forms. It does not make one for `NAVI` in the usual way either.
- Objects and grass of regions (`RDOT`, `RDGS`), which only the editor has: the port reports such fields if they are not empty. The owner has none that are not.
- Packages of older kinds, which had a place, a target or numbers in fields such as `PLDT`, `PTDT` or `PKE2` of their own, and records from before version 0x15. The port reports those fields. The owner has none. The original would
  crash with topics in `TNAM` and `TPIC`, because it takes their numbers for places in memory.
- Fields of cells for things that real cells do not have, such as locks or teleport doors: the original reads all extra fields of placed objects for cells too. They come with those objects. The port reports them until then.
- The setting `bAllowPluginPreCalcDataWipe`. The port does what the game does with it on, which is the default. If it is off, plugins that are not masters cannot change what the editor found out about visibility.
- The original loads squares of land when somebody gets near. The port loads all at the start, without the objects in them.
- What the original does with land whose ground is missing or that has too many layers (`AdjustTextureArrays`). No real land has too many. Whether ground is missing needs all forms.
- The shapes for collisions in land (`MPCD`) are kept as bytes, for the physics engine.
- What the original does with objects in cells after it has read them: it looks for what they are linked to, and leaves out what is not there. It never places things whose `NAME` it does not know; the port only has the link.
- Fields of objects that no real one has: `XACR`, `XCGD`, `XCHG`, `XGLB`, `XHOR`, `XLOD`, `XLRL`, `XLTW`, `XPSC`, `XPSL`, `XPSN`, `XPWR`, `XRTM`, `XSED`, `XTIM`, `XWEM`, and those for cells that the original would also take for objects. The port reports them.
- `PARW`, `PBAR`, `PBEA`, `PCON` and `PFLA` have a type (`Placed`), but were not compared: the owner has none.
- What the original does with a mesh to walk on that the map of all meshes does not know (`UpdateNavMeshInfo`), and with meshes that a plugin deletes.
- What the game does with quests after it has read them, for example finding the forms that aliases name (`InitItemImpl`, `InitItem` of the aliases). The test looks at how an alias is chosen, but the reference of
  a forced one (`ALFR`) is not compared, because the game looks for it at once and the test has none.
- Journal texts of quests against the game, which only keeps where they are. The four letters of events are compared as they are in the record: the game turns them into places in lists of events, which the port does not have yet.
- Records of quests with fields in an order that the editor does not write, such as an objective without a text, or a stage behind a target.
- Locations with people or kinds of references that do not exist: the original leaves them out, the port keeps them. What another plugin takes away by the number of a reference can then be another entry.
- `IPDS` against the game: it looks for the other forms while it reads them, and the test has none. For labels (`Keywords`) the test has stand-ins.
- `IPCT` records from before version 10, which had the decal in `DATA`. The port does not read that field, and reports it. The owner has none.
- `PROJ` and `EFSH` records from before version 0x3E, which had their numbers in `DATA`. The port does not read that field, and reports it. The owner has none.
- Image modifiers whose first field has other counts of keys than the fields after it. The original goes by the counts, the port by the sizes. The owner has none.
- `SOPM` records with the older field `ANAM` for how loud a sound is far away. The port does not read it, and reports it. The owner has none.
- The original also keeps a set of the numbers of all sounds that can stand in for each other. That is not ported yet.
- How the scripts of a form are combined with those of the form that it is based on, and with those of the same form in an earlier plugin (`AddBoundInfo`, `GetBoundInfoImpl`). Not ported yet.
- What the game makes of broken script data: it goes on with whatever comes next. The port keeps what comes before the problem and reports the field.
- For the seven types of items and the like: the fields `ICON` and `MICO`, which the port reports as unread; books from before version 0x4E in `DATA`; texts of books against the game, which only
  keeps where they are. If a container has more items than it says, the original puts the others in front; the port keeps them in order.
- Weapons from before version 0x4E, parts from before 0x3F and ammunition from before 0x3E, whose numbers have another order: the port reports those fields. The fields `ICON`, `MICO`, `ICO2` and `MIC2` of weapons and armor, also reported. The models with other faces that
  the game looks for next to those of `ARMA` (`_faceBones.nif`). The owner has none of the first two.
- Effects of magic (`DATA`) from before version 0x4E and the strength of effects (`EFIT`) from before 22, whose numbers mean something else: reported too. An `EFID` without an `EFIT` right after it, or for an effect that does not
  exist: the original then gives the conditions that follow to another effect. What an effect costs, how many effects are hostile, and that an object can have only one effect of one kind (`MagicItem::AddEffect`) are not ported yet.
- What perks do in the game (the 158 places that ask them), and perks with broken entries: the original refuses the whole perk, the port reports the field and keeps the rest.
- New combat styles get the numbers of the game's default one, if there is one already (`TESCombatStyle::InitializeData`). Not ported yet; the test has none. A palette of music with more than three layers: the
  original writes behind them, the port reports the field. More conditions of music than there are: the original reads what comes next as conditions. The owner has none of these two.
- The look of water from before version 120, whose numbers have another order, and body parts from before 0x4E: the port reports those fields. Default objects (`DOBJ`) without letters, which the original goes by
  place for, and body parts that end too early, for which it refuses the whole record: the port reports the first and keeps the second. The owner has none of these.
- Footsteps (`FSTS`) that count more than there are: the original reads what is before them in memory, the port stops. The default objects that the game has without a file (`BGSDefaultObject`'s constructor) and which
  labels lead to which sounds of weapons (`GetSortedKeywordArray`) are not ported yet.
- Climates with more than ten weathers, where the original may have those with the same chance in another order. Head parts whose shapes have a number above 2: reported, the original writes behind its form. An echo without
  numbers (`REVB` without `DATA`), which the original does not take: the port has its default values. What the files in `MATO` say (`LoadPropertiesFromFileData`) is not ported yet.
- Races from before version 0x4e, whose parts of the body have numbers instead of forms (`RBPC`): reported. The values that races get without a `PRPS`, which no file leaves out. Fields of tints in an order in which the
  original would never end are reported too. What the game does with the folders of animations, and the regions of the face that are in files of their own (`ReadFacialBoneRegions`), are not ported yet.
- People from before version 0x47 (`ACBS`, `DNAM`, `AIDT`), whose numbers have another order, and the fields `NAM0` to `NAM3` and `MWXT` of people: reported. The values that people get without a `PRPS`, which no file leaves out.
  With the game's own faces (`bUseFaceGenPreprocessedHeads`), the original leaves out the tints of most people; the port always keeps them.
- Furniture whose field `ENAM` asks for more than 65,535 markers: the port rejects it, the original takes all memory. The original only keeps labels of the right kind
  for attach points and the like; the port keeps all, as it does not know their kinds yet when it reads them. Labels in templates that are links to other plugins, and what templates do to an object, which comes with weapons.
- Meshes of more than 64 KiB against the game, and those of cells as forms (`NAVM`): the game loads them only with their cell, so they wait for cells.
- The list of all camera paths, which the original keeps while it loads them, is not ported yet. The test takes it out of the game's `Load`.
- What a class has if its record has no actor values: the original gives it 0 for each skill, the port nothing. All of the owner's classes have them.
- `AVIF` records from before version 0x4F, whose names begin with `AV`: the original takes that off. The owner has none.
- Against the game: what `KYWD`, `LCRT`, `AACT` and `GMST` mean, as the game keeps that outside the form. Resolving links and replacing forms are not compared with the game either.
- Load order and file lookup against a running game, or with the owner's mods: there are none.

- CI on GitHub. The same commands pass here with Clang 21.1.8.
- What the numbers in a mesh mean: names of fields come from the original's code, and nothing draws them yet.
- Functions that need `msvcr110.dll` for their maths: see DECISIONS.md, M1.

## Questions for the owner

1. Answered on 1 January 2027: Havok is ported as far as the game uses it, Bethesda.net is dropped, a Flash player runs the menus so that those of mods work (Ruffle or a port, by M8.1), and this repository stays public. See DECISIONS.md.
2. Answered on 31 December 2026: the right angles for objects that point straight up or down stay. See `CHANGES.md`.
3. Answered on 31 December 2026: an influence of light above 1 counts as 1. See `CHANGES.md`.

## Open questions about the C++

None so far.
