# 2-map-forms: a map of forms and the world, before anybody ports them

Nothing was ported, and there is no new dependency. `shared-tesforms`, `shared-formcomponents` and `shared-misc` had 17,450 open rows. This note says what they are, cuts what is left into 51 slices, says what earlier slices have done already without a mark, and has the rules by which 7,475 rows were closed.

| | `shared-tesforms` | `shared-formcomponents` | `shared-misc` | All |
|---|---:|---:|---:|---:|
| Open before | 12,861 | 1,065 | 3,524 | 17,450 |
| `merged`: copies of another instance of the same template | 1,380 | 24 | 230 | 1,634 |
| `generated`: destructors, start-up code, factories, containers | 2,676 | 201 | 1,250 | 4,127 |
| `dropped`: only functions and tables that nothing uses refer to it | 1,115 | 134 | 248 | 1,497 |
| `dropped`: commands of the console that do nothing, and empty functions | 211 | 1 | 5 | 217 |
| Open now | 7,479 | 705 | 1,791 | 9,975 |

**The 9,975 that are left are about 7,664 different functions with work to do.** The others have at most 24 bytes, or are things of the compiler that no rule could prove.

What matters most for the plan:

- **Loading is done, what comes after it is not.** `f4_forms` reads the records and matches the game's `Load`. The game then runs `InitItem` on each form. 70 of these functions only turn numbers into pointers, which `Link<T>` makes needless, or do nothing. Another 94 also do more: they limit values, fill gaps and put lists in order. Nobody has compared those. They are slice 1, and it can start at once.
- **A fifth of what is left is conditions and the console.** It looks worse than it is: 432 commands only print what a condition answers, and share a few shapes.
- **Conditions come before most of the rest.** Packages, perks, talk, quests, idles and magic all ask them, and each needs a few getters of references and actors.
- **The AI calls references more than anything else does** (1,648 calls from `game-ai`). So the slices of references should run before or beside those of the AI, and not after.
- **82 kinds of events have a function each to send, to register and to unregister.** One enum and one queue replace these 248 functions.


## 1. Groups

Columns: **open** rows before this task; **closed** by it; **made** are left, but still come from the compiler, containers or start-up code, and need only a look; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once. Open = closed + made + small + the rows behind "real".

| Group | Slices | Open | Closed | Made | Small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---|---|
| Forms and their parts | 1 to 5 | 2,731 | 1,108 | 91 | 609 | 923 | `shared-fileio`; `bsaudio`; `shared-extradata`; `shared-ai`; References | `game-ai`; Items; `game-interface`; `shared-formulas`; References |
| References | 6 to 12 | 1,611 | 449 | 9 | 135 | 1,018 | `shared-extradata`; Items; `game-ai`; Forms and their parts; `shared-ai` | `game-ai`; `game-script`; `game-interface`; `shared-ai`; Workshops |
| Cells and worlds | 13 to 18 | 1,281 | 301 | 40 | 117 | 823 | References; `shared-extradata`; `shared-fileio`; Forms and their parts; `bsmain` | `shared-fileio`; `game-ai`; References; Conditions, commands, statistics; Workshops |
| Quests and talk | 19 to 23 | 1,284 | 416 | 31 | 126 | 711 | `shared-ai`; `game-ai`; `game-savegame`; Forms and their parts; References | `game-ai`; Conditions, commands, statistics; `game-script`; `shared-ai`; `shared-radiant-story` |
| People as forms | 24 to 26 | 934 | 300 | 27 | 155 | 452 | Forms and their parts; `game-ai`; `jsoncpp`; `game-savegame`; `shared-magic` | `game-ai`; `game-misc`; `shared-facegen`; Conditions, commands, statistics; `game-interface` |
| Items | 27 to 33 | 1,668 | 489 | 52 | 254 | 873 | Forms and their parts; References; `shared-extradata`; `game-ai`; `shared-ai` | `game-ai`; `game-interface`; References; Conditions, commands, statistics; `game-misc` |
| Workshops | 34 to 37 | 885 | 260 | 67 | 19 | 539 | References; `shared-ai`; `shared-extradata`; `bshavok`; `shared-magic` | `game-interface`; `game-script`; `game-misc`; References; Conditions, commands, statistics |
| Effects of the world | 38 to 39 | 764 | 514 | 15 | 46 | 189 | `bsshader`; `gamebryo-corelibs`; `game-savegame`; `bsmain`; `bsgraphics` | `game-interface`; `game-ai`; `game-misc`; Workshops; `game-magic` |
| Conditions, commands, statistics | 40 to 49 | 2,680 | 750 | 57 | 74 | 1,799 | `game-interface`; `game-ai`; `shared-ai`; References; `shared-extradata` | `game-misc`; `game-interface`; `game-ai`; `game-magic`; `game-script` |
| Kept here by the linker | 50 to 51 | 3,611 | 2,887 | 279 | 108 | 337 | `shared-fileio`; `shared-ai`; Cells and worlds; `bsmain`; `gamebryo-corelibs` | `game-script`; `bsscript`; Cells and worlds; `game-ai`; Workshops |
| **All** | 1 to 51 | 17,449 | 7,474 | 668 | 1,643 | 7,664 | | |

One closed row is missing in the sums, as its object file holds nothing else. Calls are direct ones in the machine code, from functions with work to do. Calls through tables of virtual functions are not seen, nor are containers, strings, memory and files of resources. Names in code marks are ledgers.

What each is for:

- **Forms and their parts.** The records themselves once they are in memory, and the 50 parts that they are put together from. Most is getters, and what is done after reading.
- **References.** Everything that stands or walks in the world: place, model, inventory, extra data, events, and what one can do with it. `TESObjectREFR` is the largest class of the three folders, and the AI calls it most.
- **Cells and worlds.** What is loaded around the player, rooms with portals, land, locations and zones, and meshes that were joined ahead of time.
- **Quests and talk.** Stages, objectives, aliases, scenes, topics, and the trees of idle animations.
- **People as forms.** People, races, factions, perks and faces as records, with what a save changes in them.
- **Items.** Stacks in inventories, weapons and armor with their parts, recipes, doors, furniture and lamps.
- **Workshops.** One file of 15,000 lines: what a settlement produces, its power, and building in it.
- **Effects of the world.** Decals, particles that hang on meshes, splatter, outlines in V.A.T.S.
- **Conditions, commands, statistics.** What records may ask, and what one can type into the console. Conditions are needed early, as packages, perks, talk and quests all ask them.
- **Kept here by the linker.** Members of templates from other folders, which the linker happened to keep in these. They are closed with the maps of their folders.

### How rows were sorted

Each row has the object file that it was compiled into, from the program database, and that names the original file: 283 of them are left. A slice takes whole object files. Ten large ones were cut by what a function is about, by words in its real name: `TESObjectREFR`, `TESObjectCELL`, `Workshop`, `TESQuest`, `TESNPC`, `TESObjectWEAP`, `TESObjectREFR_Sync`, and the three with functions for conditions and commands. Lambdas and templates went with the function that calls them, and the rest with the function beside it in the file. The appendix lists the rows of the cut files.

Slice 1 takes its functions by name from all files but those of references, cells, land, worlds, workshops, scenes and quests. The last two slices take what lies in headers of other folders, as the linker only kept the copy here.

All open rows are in exactly one slice. The cut of the large files is by name, and nobody read each function: expect some in the wrong slice, and let the first one that needs a function take it.


## 2. What is done already

Candidates only: **nothing here was marked**, as no test names these functions. Rows are counted in the ledgers as they are now.

| What the original does | Open rows | Ours | The test that would have to name it |
|---|---:|---|---|
| `InitItem`, `InitItemImpl`, `InitComponent` that only turn numbers into pointers: add the plugin's number, look the form up, check its class | 64 | `f4_forms::store::Forms::get` with `Link<T>`, which gives nothing for a form of another type | New in `record_values`: the game's `InitItem` for a form that exists, one that does not, and one of another type. Then one bulk rule closes them, as `Nif::get` did for meshes |
| The same, where the function is empty | 6 | Nothing to do | None: read the code |
| `InitializeData`, `InitializeDataComponent`: what a form begins with | 51 | `Default` of each type in `f4_forms` | `record_values` compares new forms after `Load`: it has to say for which types all fields are compared |
| `ClearData`, `ClearDataComponent`, `CopyComponent`: what a later record leaves | 99 | `FormType::again` | `record_values` loads a record over another one, which runs `ClearData`. `CopyComponent` is for copies that the game makes while it runs, and is not covered |
| `Load` of movable statics and of parts (`BGSMovableStatic::Load` 0x1402f0da0, `BGSMod::Attachment::Mod::Load` 0x1402f23b0) | 2 | `f4_forms::furnishing::MovableStatic`, `f4_forms::part::Part` | `record_values`: `furnishings.rs` and `parts.rs` compare them. Look why the rows were left |
| `Load` of soul gems, shouts, words of power, menu icons, eyes and old scripts | 7 | Nobody: the owner's plugins have no such records | Made-up records, if a mod is found that has them |
| Numbers of form types (`ConcreteFormFactory::GetFormID`, `GetObjectType`, `GetObjectCategory`) | 243 | `FormType::TAG` and the list in `f4_forms::store` name types by tag, and not by the game's number | A table of tag and number, compared with the game's factories. Saves and scripts need the numbers, so this is a small piece of slice 1 |
| Conditions joined with "and" and "or", and comparisons | in `shared-ai` | `Conditions::hold`, `Comparison::holds` | `record_values/conditions.rs` does. What is missing is the value of each condition: slices 40 and 41 |
| Leveled lists and templates of people | few left | `f4_forms::draw`, `f4_forms::inheritance` | `draws.rs`, `templates.rs`. Left are changes by scripts (`TESLeveledList`) and saves |
| Light, fog and image space of a room, with its template | 23 getters of `TESObjectCELL` in slice 14 | `f4_scene::light::room`, `fog`, `f4_scene::image::space` | A test that calls each getter (`GetDataFogNearPlane` and the like) for the owner's rooms |
| Height and textures of land | several of `TESObjectLAND` in slice 17 | `f4_forms::land::Land`, `f4_scene::land` | `GetLandHeight` 0x1403a37e0 at random points |
| Grass | 84 of slice 17, before its next pull request | `f4_scene::grass` (`notes/2-grass.md`) | `grass.rs`. Left is when it is made and let go |
| Joined meshes: names and keys of their files | few of slice 16 | `f4_formats::combined` | `combined.rs` |

Found by comparing the real names of all open functions with the 424 public functions of our crates, and then by topic. Names agree seldom, as ours are named for the game, so there will be more.


## 3. What nobody needs

Marked, as the machine code proves it:

| What | Rows | Why |
|---|---:|---|
| Functions that only dead code refers to | 1,497 | Nothing that runs can reach them: see the rule "unreached" in section 4. They are copies whose callers have the code inlined, and members of containers that nobody calls |
| Commands of the console that do nothing | 202 | In the released game, their whole code says "done". Their names stay in the table of commands, which is data |
| Empty functions | 15 | They return at once, and only calls by name reach them. Two are `BGSDecalGroup::SaveDecalGroup` and `LoadDecalGroup`: the game keeps no groups of decals in a save |

**Not marked**, as something still calls them or as the owner has to say so. The slice that has them closes them with its reason:

| What | Open rows | Why it may go |
|---|---:|---|
| Queues, caches and handles for files (`BSResource::...`, slice 50) | 156 | `f4-platform` reads files, and a cache of `f4-scene` keeps them. But loading in the background is not designed yet, and these say which file comes first |
| `InitSDM`, `KillSDM`: make and delete a singleton | 37 | Fields of `Game`. Read each one first: some register for events |
| `GetRTTI` | 20 | Enums |
| Groups of a plugin that is written (`CreateGroupData`, `BelongsInGroup`, `GetGroup...`) | 22 | Only an editor writes plugins. Tables of virtual functions still hold them |
| Editor names (`Get`, `Set` and length) | 40 | Our forms keep the name as a field |
| Members of `std::function` and other parts of Microsoft's library | 92 | Closures |
| `BSClonePool`, `BSQueuedResourceCollection` and threads that unpack joined meshes | in slices 16, 31, 50 and 51 | Memory and threads are "free" in HANDOFF.md, section 3 |
| Commands for graphics that we do not have (`UpdateFlexSettings` 3,686 bytes, `UpdateHBAOSettings` 2,935, `UpdateGodraySettings` 4,263, `ToggleESRAM`) | few, but 11 KB | They tune libraries of NVIDIA, and memory of the Xbox One |
| Commands that show or print something for developers | most of slice 47 | **For the owner to say**: which commands are to be kept? |


## 4. Rules for the ledger

The rules follow section 4 of `notes/2-ai-map.md`, with the same limits. They were written anew, as its scripts are gone; `rules.py` and its like are on the branch `claude/2-map-forms` of the private repository. Every rule looks at the machine code, together with the real name from the program database. A name alone never closes a row. The first rule that fits wins, in this order:

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| unreached | `dropped` | 1,497 | Nothing that runs can reach it. Like the rule of `DECISIONS.md` for functions that nothing refers to, with two changes: a table of virtual functions counts only if something that is reached uses the table, and references are read from instructions and not at every byte. Starting points are the entry, the tables of start-up code, thread-local callbacks, every function whose offset lies in read-only data, and all bytes of code that belong to no function |
| delete | `generated` | 696 | "Deleting destructors": call destructors, free memory. Factories of forms also take themselves out of the list of factories, which is a table of ours |
| destroy | `generated` | 258 | Destructors that only call others, free memory, count down references, and set zeros or a table of virtual functions in the object itself |
| exit | `generated` | 851 | What is handed to `atexit`, with the same conditions. Globals may be written, as the program ends |
| start | `generated` | 702 | Start-up code that only makes an empty list, a lock or a name, or calls a registration, which keeps its row |
| create | `generated` | 80 | Factories: allocate, then call a constructor without a number, or write zeros |
| empty | `dropped` | 15 | The whole code is a return, it gives nothing back, no table holds it and nobody takes its address |
| mute | `dropped` | 202 | Commands of the console whose whole code is `mov al, 1; ret` |
| container | `generated` | 1,540 | Members of arrays, hash tables, trees, arenas and smart pointers that add, remove, copy, grow or clear. They call nothing but the like, memory and constructors or destructors, which keep their rows. A number that is not zero may be stored only if the same member stores it for at least five types, such as 8 for the first size of a table |
| copy | `merged` | 1,634 | From the same line of the original source (or, without a line, the same member of the same template) as another open function, and the same instructions with the same numbers. Allowed to differ: tables of virtual functions, static data with the same name, and a call to the method with the same name of another class. That method keeps its own row |

A `merged` row names one that is still `todo`. `tools/checking/merged.py` compared all 1,634 pairs: the instructions are the same in each, apart from addresses.

**What stays `todo` although it looks the same:**

- Factories that write numbers, 51 of them: the constructor of the form is inlined there, with its defaults.
- Destructors that call `ClearData` or anything else with a name of its own: 211, and 98 that also free the memory.
- Walks with a function of the caller (`ForEach`, `Traverse`), 468 rows: the function is often inlined, and is the work.
- Start-up code that copies a setting or a number, 66 rows.
- Empty functions that a table holds, 142 rows: a class may be empty where its parent is not, and that is behaviour.
- 20 rows that open pull requests change already.

### How the rules were checked

For each rule 50 random rows were drawn and read: all calls and every write to memory that is not the stack, and for copies each difference to the other function. Another 50 were drawn from what the final rule covers. **In the final samples, all rows were right.** What was found on the way:

| Rule | Found | Repaired by |
|---|---|---|
| unreached | None wrong by its first sample, but 46 of 50 had no caller at all, although the older rule had kept them. The reason: 153,548 functions are in the executable, but not in the decompilation and the ledger, and these may be callers | They take part as callers now, and code outside of any function counts at every byte. 56 rows fewer, and a new first sample. Beyond that, every place in reached code whose four bytes would give the address of an unreached function was looked at: 377, none of them a reference |
| copy | Outside of the samples, when all pairs were compared: 10 rows named functions that are `ported`, for records of another type. One was the reader of shouts, which nobody has ported | Copies name open rows only. Seven of the 10 are copies of two others among them now, and three are open. Hence a third sample |
| start, exit | None, but both left out the factories of forms and critical sections | Registrations may be given a number |
| create | None, but the rule did not look whether a constructor is given a number | It does now |

**Limits.** That two functions come "from the same line" relies on the lines in the decompilation. `delete`, `destroy`, `exit` and `create` say nothing about the constructors and destructors that they call: those have rows of their own. Names that `start` closes, among them 202 of bones, variables and events of animations (`FixedStrings`) and 197 of statistics (`TESTrackedEvents`), are constants to write where they are used. `empty` has only 15 rows, and `create` 80: all 15 were read, and of the 80 both samples together have most.

### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rule was final.

**unreached**, 1,497 rows

- first: 14004c710 1400547d0 140141c90 140144220 140146190 1401461e0 14014a690 140169ee0 14019ced0 1401ad980 1401c96a0 1401e2ab0 1402cc6c0 1402d17e0 1402d7650 1402d97d0 1402e0e60 1402e26c0 1402e4500 140300fb0 14030c280 14032c2e0 1403544a0 14037ce80 1403cd0c0 1403ced00 1403d9980 14041a110 140427280 14042cff0 14043ae60 140446d20 140486510 140499510 1404addf0 1404b4370 1404b46c0 1405138c0 1405382c0 140546fe0 14055db90 140571bc0 140587e40 1405c7510 1405c87e0 1405e7a50 1405f5760 140609db0 14062ada0 14062b340
- final: 140142410 140144f70 14014e010 1401634c0 140180530 140194880 1401e4170 140229040 140236050 14023e9f0 140241a40 140248c60 14024c790 14024f900 1402cdc60 1402e26c0 1402e7160 1402fb670 14030e090 140340e10 1403550d0 14035b6b0 1403933c0 1403936f0 1403984b0 1403c83f0 1403ce760 1403dd090 140416a40 14041b230 140425b40 14043a5a0 14043ae60 14048b5e0 1404bacb0 1404c42a0 1404c4720 1404db4f0 140513480 140538fb0 140550a90 1405515f0 1405694b0 140587c00 140587d20 1405abc10 1405e4590 1405e5c90 1405efc90 14062af80

**delete**, 696 rows

- first: 140048910 140053ed0 140147160 14014e110 140157be0 140157ca0 140174950 1401ec790 14023d720 14023d9c0 14023e0f0 1402ca968 1402e9ee0 1402f5cd0 1402f9380 1402fb8d0 140303530 140306a40 140309110 140309250 14031ae08 14031d7b0 14032daa0 140346e70 1403797e0 14039c090 14039c150 1403d7880 14048ee20 1404a1360 1404a7d30 1404a96f0 1404ac4d0 1404af040 1404b4ae0 1404b9dd0 1404bdf70 1404c12b0 14054c9f0 14054ce50 14054d430 14054d5f0 14055adf0 140567420 140573100 1405a16a0 1405a76b0 1405cdd20 1405ce000 140629af0
- final: 14014b710 1401508b0 14015af10 140174710 1401d1a40 1401e0100 1402caaf0 1402d8160 1402dd8d0 1402e0ff0 1402e3a70 1402e5100 1402e6470 1402e72e0 1402f5ef0 140309110 14030a0a0 14031919c 14031d890 1403428d0 140347c80 14035bd90 14038de20 1403903d0 140390440 140390570 140399210 14039c0f0 140428b60 14048ed50 1404a13d0 1404a7c58 1404ac460 1404ac4d0 1404b7cd0 1404c45c0 1404df4f0 1404df560 1404e5fe0 14054c634 14054c950 14054cf40 140559560 1405635f0 1405682c0 140572fb0 140573090 1405a7438 14060dd60 14061d900

**destroy**, 258 rows

- first: 140049940 140138110 140140ee0 140140f30 140142110 140169a50 140185d50 14018b680 1401a04f0 1401a09d0 1401ec1e0 1401ec4d0 1401ec530 1402385f0 140238fa0 140239180 1402e3700 14030afc0 140323590 140347bf0 1403583e0 1403659e0 14037a020 1403901f0 1403c5c00 1403d40b0 14044b120 14044b300 14044b760 14044bb20 14044bda0 14044c480 14044ca20 14044cc00 14044d060 14044d100 14044d6a0 14044d740 14044d7e0 14044db00 14044dd80 14044e280 140489cd0 1404be970 1405157d0 14059ed90 1405a0e60 14060cb90 14060cc30 140628500
- final: 140140ee0 140140f30 140145a50 14018dfe0 1401a07f0 1401b2210 1401c7680 1401c7780 1401c7810 1401cb800 1401cdb60 1401ec110 1401f67e0 1402385f0 140238dc0 140239040 14023af30 1402d5400 1402e3700 140302200 140302270 140302b10 140308e60 140311170 1403420b0 140346420 1403583e0 14037a020 1403c5c00 1403d40b0 140426ce0 14044b120 14044b3a0 14044b6c0 14044bb20 14044c020 14044c520 14044c700 14044cde0 14044d060 14044db00 14044dc40 14044e000 14044e140 14044e320 140489cd0 1404a1dd0 140567ab0 1405a0e60 140628500

**exit**, 851 rows

- first: 142b572a0 142b57560 142b586d0 142b587e0 142b58810 142b58830 142b59d00 142b59f00 142b59f80 142b5a080 142b5a190 142b5a660 142b5a6d0 142b5a730 142b5a7a0 142b5a7c0 142b5a7e0 142b5dc20 142b5dcd0 142b5e020 142b5e1e0 142b5ef00 142b5f580 142b5f610 142b62710 142b62d10 142b62df0 142b63800 142b63c30 142b65010 142b67ec0 142b68340 142b69ce0 142b6a560 142b6a620 142b6a720 142b6a8a0 142b6a9b0 142b6bfb0 142b6c080 142b6caf0 142b6d140 142b6d560 142b6dc80 142b6ddb0 142b6ef10 142b6ef40 142b6efd0 142b6f0e0 142b6fd50
- final: 142b586b0 142b587c0 142b58840 142b59be0 142b59df0 142b59e60 142b5a140 142b5a2b0 142b5a310 142b5a360 142b5a3a0 142b5a3d0 142b5a3e0 142b5a430 142b5a620 142b5a750 142b5a7a0 142b5a8a0 142b5dc70 142b5df00 142b5dfb0 142b5e010 142b5e250 142b5e260 142b5e290 142b5e8e0 142b5ec00 142b5f5b0 142b62450 142b626a0 142b62d10 142b63cf0 142b67b00 142b68030 142b68170 142b682c0 142b68840 142b698d0 142b6a540 142b6a6a0 142b6a840 142b6a850 142b6adb0 142b6bf40 142b6bff0 142b6c320 142b6d560 142b6da60 142b6f500 142b6f930

**start**, 702 rows

- first: 1429a2a60 1429aafd0 1429ad170 1429ad240 1429ad3d0 1429ad4c0 1429afd30 1429b0330 1429b0450 1429b04b0 1429b07b0 1429b0ae0 1429b1500 1429b1980 1429b1ad0 1429b1b60 1429b1bf0 1429b1d40 1429b1da0 1429b1e00 1429b7830 1429b7a40 1429b7ec0 1429b8430 1429b8970 1429b9c00 1429bcf50 1429c0cd0 1429c2170 1429c2c00 1429c3dd0 1429c41a0 1429c4d60 1429c5510 1429c64b0 1429caca0 1429cb6e0 1429cc960 1429cfd70 1429d0870 1429d15c0 1429d1ab0 1429d2aa0 1429d46b0 1429d4c80 1429d60c0 1429d7120 1429d7950 1429d7ea0 1429d89a0
- final: 1429ad1e0 1429ad2a0 1429ae0c0 1429afbe0 1429b0150 1429b02a0 1429b0b40 1429b0f90 1429b10b0 1429b11a0 1429b1260 1429b12f0 1429b1320 1429b1440 1429b1a10 1429b1da0 1429b1e90 1429b38a0 1429b7aa0 1429b8250 1429b8460 1429b8580 1429b8c40 1429b8c70 1429b92a0 1429b9810 1429bc470 1429c0dd0 1429c1a00 1429c2e50 1429c3820 1429c4c60 1429c4d60 1429c66e0 1429cccb0 1429cdf10 1429ce220 1429ce9f0 1429cfc10 1429cfc40 1429d0be0 1429d1fa0 1429d4070 1429d46d0 1429d4b70 1429d4b80 1429d63e0 1429d8560 1429d8970 1429d89e0

**create**, 80 rows

- first: 1402ccad0 1402cdf40 1402d5a90 1402e1130 1402e3ee0 1402e69f0 1402ef690 1402f1460 1402f6260 1402fbab0 140309730 14030e6f0 140313020 140319950 14031b5e0 1403230c0 14032bf50 14032dc20 140330540 140338050 14033ab40 140342c60 140345b80 140346ed0 1403593d0 140374390 1403993f0 14039c1d0 1403d9c50 14048b960 14049c7e0 1404a6160 1404ab5f0 1404b2ca0 1404b4050 1404b6510 1404b8d10 1404b9ed0 1404be0b0 1404c2bb0 1404e6790 1405596f0 14055b730 140560120 140573630 140595170 1405a3b60 1405a4240 1405a78f0 14061dfd0
- final: 1402cdf40 1402d0510 1402ddc00 1402e5160 1402e69f0 1402ea160 1402ee2b0 1402f6260 1402fbab0 140313020 140314090 140319950 14031af80 14031b5e0 1403230c0 14032bf50 14032dc20 140330540 14033ab40 140342c60 140345b80 140346ed0 140374390 1403899d0 1403993f0 140399fa0 1403aa5f0 14048b960 14048f030 1404a8020 1404ab5f0 1404b2ca0 1404b4050 1404b6510 1404b7f70 1404b8d10 1404b9ed0 1404be0b0 1405596f0 14055b730 140560120 1405683a0 14056da90 14056f120 140573630 1405a3b60 1405a4240 1405cf0d0 1405f3420 14060ee90

**mute**, 202 rows

- first: 1404f0bb0 1404f2ca0 1405003d0 140500480 140500540 140504640 1405089d0 140509f60 140517aa0 140517ba0 14051b0c0 14051c3f0 14051c4b0 14051d150 14051d3a0 14051eb60 14051f5f0 14051f9f0 140520930 1405245c0 140525700 140525860 140526260 140526370 140526680 1405266a0 140526b80 140526b90 1405278e0 140527910 140527950 140527a50 140527e80 140529250 1405296c0 1405299d0 14052bb40 14052bb80 14052bdc0 14052c5a0 14052cfd0 14052e160 14052eb60 14052f070 14052f9d0 14052fa10 14052fa20 14052fa50 14052fa60 14052faa0
- final: 140500480 140500540 140500790 1405038f0 140507010 140508090 140517ba0 140518080 140518290 1405182a0 1405182b0 1405182c0 1405182f0 14051c3e0 14051d3a0 14051d4f0 14051e760 14051f5f0 1405207b0 140520930 1405211e0 1405247e0 140524d40 140524d60 140525700 140525870 140526370 140526680 1405266b0 140526b80 140527900 140527a70 140527a90 140527aa0 140527e70 140529260 1405296e0 140529a00 14052bb80 14052bdb0 14052c5a0 14052cfd0 14052cfe0 14052d6b0 14052eb60 14052f850 14052f9f0 14052fa00 14052fa30 14052fa90

**container**, 1,540 rows

- first: 1400493a0 140056720 14014bb10 14014c0b0 14014c4f0 14014c800 140156910 14017a7c0 14018eb50 140196520 1401a1d50 1401b7140 14024cd50 1402aafc0 1402c2270 1402cc800 1402d0590 1402d0820 1402d5af0 1402e4630 140301390 14032aa30 140360e40 140386890 1403d8b50 1403d8db0 1403db900 140422bd0 14042dc60 140433af0 14046fa70 14046fd70 140470550 140470f10 140499b00 14049d630 14049d640 1404c14d0 140551010 140573560 140580c40 1405873f0 14059da60 1405e6930 1405ec410 14060af00 14060f630 140614730 140625db0 140626ad0
- final: 14014bc50 14014c280 140159230 140170aa0 140184160 14018d460 1401b73e0 1401d2500 1401e1dc0 1401eccf0 1401ed240 14021eaa0 14021ecb0 14022a800 1402a4050 1402d0800 1402d7780 1402e04b0 140304100 140345e40 140360d70 14036bae0 14038c590 14038cb40 140394c20 1403cd540 1403d89f0 1403db980 140422bd0 14042ba30 14046f8f0 14046f950 140470850 14049e2d0 1404a9d10 1404ad590 1404af860 1404b8070 140566f40 140579270 1405798d0 1405855d0 1405968d0 14059ab10 1405d0a70 1405f66b0 1405f80a0 14060b5f0 140625c30 14062bdd0

**copy**, 1,634 rows

- first: 1400541c0 140164640 1401953b0 1401b0bb0 1401c6b80 1401c6de0 1401cd900 1402262b0 140249210 14024e390 14024f910 1402d87e0 140334210 1403357b0 14033abd0 140343520 140346c00 140364e60 14036bd70 1403e55e0 1404415b0 140444210 1404443f0 140459020 140465620 140468460 140469540 14046b040 14046bdc0 140472be0 140475fe0 140477840 1404779e0 1404a9d70 1404b4d00 1404be120 1404e68e0 14053f4e0 14054eb60 140553b40 140553d80 140579a80 140582dd0 1405ad740 1405c4c40 1405f3f00 1405f4e10 1405f6030 1405fa820 140628880
- final: 140176400 14017cb40 1401d0a50 1401debf0 140226380 1402265f0 1402cfc20 1402e7480 1402e74a0 1402ef6f0 14031b0b0 140345d30 140346f40 140355d50 1403684e0 14036c120 14039a020 140443450 140457b20 140458a20 14045b720 140466cc0 140471d40 140472220 140472a40 140472d80 1404735a0 1404a6240 1404b4270 1404b65b0 1404bb1b0 1404bc4a0 140538210 14053f2d0 14053f4e0 14053ffb0 140545b50 140546080 140552b10 140553170 140553510 140565e80 1405a3bc0 1405a6910 1405a7ab0 1405d0330 1405ec190 140614150 140615e80 140624960

**empty**, 15 rows, all read

- 1401395b0 1401838d0 1401838e0 14019bfd0 1401bc2a0 1401d0ef0 140321690 14035de00 1403a7ff0 1403a8010 1403eef00 140403460 1405a1010 1405b5cb0 1405b5cc0

### For `DECISIONS.md`

> **Bulk rules for forms and the world (7,475 rows).** As for the AI, with three more: functions that only dead code and unused tables refer to are `dropped`, and so are commands of the console and functions whose whole code is a return. All of it was found in the machine code, with the names from the program database, and not by name alone.
>
> **The executable has 153,548 functions that the ledger does not have**, as the decompilation left them out: small members of templates and copies that nothing uses. Whoever asks who calls a function has to look at them too.

The rule "unreached" would close about 8,000 more rows in the other ledgers. That was not done, as they belong to other tasks.


## 5. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real", which says more about the effort than the number of functions.

- Every slice has files of its own. `f4-forms`, `f4-world`, `f4-gameplay`, `f4-scene` and `f4-save` exist. Slices of one crate meet only in `lib.rs`.
- "Brief" names a task that is planned or runs already. Where it says "is this slice", the numbers here are its size, and it only has to take the rows from the appendix.
- Slices 9, 32, 38, 45 and 49 are below 60 on purpose: saves of references follow a format, things to use and statistics have briefs, decals need the renderer, and the console shows scripts only once several run.
- Slice 42 is the largest by number and the smallest by work: 432 of its functions are one.

**About the proofs.** "Stand alone" means: the machine code calls nothing through a table, and reaches at most ten functions, all of them in the executable. These are the candidates for C1 with made-up memory. They were found by reading the code and **none was called yet**. "D" is play side by side, "B" the owner's files.

### Which can run at the same time

| Wave | Slices | Because |
|---|---|---|
| 1 | 1 `after-reading`, 2 `form-basics`, 4 `looks`, 6 `ref-events`, 29 `part-numbers`, 48 `old-scripts`, 5 `sound-forms`, 26 `races` | They need only records, settings and maths. `after-reading` changes files of types in `f4-forms`: it should not run together with `races`, or leave races to it |
| 2 | 3 `components`, 7 `ref-extra`, 27 `inventory`, 30 `parts`, 24 `people`, 18 `places`, 13 `cells`, 14 `cell-facts`, 23 `idles`, 49 `statistics` | They need wave 1 or `notes/2-extra-data.md`. All are in files of their own |
| 3 | 40 `conditions-people`, 41 `conditions-world`, 8 `ref-inventory`, 9 `ref-save`, 10 `ref-place`, 17 `worlds`, 16 `combined`, 32 `items`, 28 `weapons`, 19 `quests`, 22 `topics` | Conditions first, if not all can run: quests and topics ask them |
| 4 | 20 `aliases`, 21 `scenes`, 12 `ref-actions`, 33 `furnishings`, 34 `settlement`, 25 `faces-made`, 42 `commands-answers`, 11 `ref-model`, 15 `cell-scene` | They need quests, conditions or places |
| 5 | 35 `workshop-store`, 36 `workshop-look`, 37 `workshop-move`, 31 `worn-models`, 38 `decals`, 39 `attached`, 43 `commands-people`, 44 `commands-world`, 45 `console-scripts`, 46 `console-data`, 47 `console-show` | They need shapes and rays (M6.3), the renderer, or what they command |

50 `resource-copies`, 51 `library-copies` are not slices to port: they go with the maps of their folders.


### A. Forms and their parts

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 1 | **What the game does after it has read a record** (`after-reading`) | 219 | 563 | 78 | `f4-forms`: the file of each type, and `finish.rs` | Nothing |
| 2 | **What every form has** (`form-basics`) | 239 | 335 | 60 | `f4-forms`: `form.rs`, `list.rs`, `keyword.rs`, `made_up.rs` | Nothing |
| 3 | **What parts of forms do** (`components`) | 164 | 250 | 31 | `f4-forms`: `component.rs`, `equipment.rs` | form-basics |
| 4 | **Records of looks and light** (`looks`) | 172 | 259 | 51 | `f4-forms`: `material.rs`, `image.rs`, `camera.rs`; `f4-scene`: `image_space.rs` | form-basics |
| 5 | **Sounds and music as forms** (`sound-forms`) | 129 | 216 | 24 | `f4-audio`: `descriptors.rs`, `music.rs`, `categories.rs` | `f4_forms::sound`, `music`, `acoustics`; brief 2-mixer |

**1. What the game does after it has read a record.** Turn numbers into links, and then: fill what was missing, put lists in order, limit values, tell others. Also what a form and its parts begin with, and what another record leaves of them. Most of it does nothing more than `f4_forms` does already: section 2 says which.
- Proof: C1, as in `record_values`: the game's own `InitItem` after its own `Load`, then the same comparison. Forms that are linked have to be made first, as the tests of templates do.
- 9 functions stand alone, such as `WaterShaderData::LoadFrom` 0x1404885d0, `OLD_PART_DATA::LoadFrom` 0x14055ea30, `BGSLensFlareSpriteData::LoadFrom` 0x1402f0290, `BGSKeyword::ClearData` 0x140568830, `BGSImpactDataSet::ClearData` 0x1404ac980.
- Longest: `TESRace::InitItemImpl` 7,976 bytes, `WaterShaderData::LoadFrom` 5,575 bytes, `BGSRefAlias::InitItem` 3,346 bytes.
- Original files, with rows left: TESForm 10; BGSPerk 10; BGSCharacterTint 8; BGSDebris 7; TESScript 7; BGSPreviewTransform 6; BGSDefaultObject 6; BGSNativeTerminalForm 5; BGSAttractionRule 5; BGSMovableStatic 5; BGSTalkingActivator 5; TESSoulGem 5; BGSShaderParticleGeometryData 5; BGSEntryPointFunction 5; BGSKeyword 5; BGSAttachParentArray 4; BGSCraftingUseSound 4; BGSFeaturedItemMessage 4; BGSForcedLocRefType 4; BGSInstanceNamingRulesForm 4; BGSPropertySheet 4; BGSBipedObjectForm 4; BGSBlockBashData 4; BGSEquipType 4; BGSMenuDisplayObject 4; BGSPickupPutdownSounds 4; TESBipedModelForm 4; TESContainer 4; TESEnchantableForm 4; TESImageSpaceModifiableForm 4; TESProduceForm 4; TESReactionForm 4; BGSAddonNode 4; BGSConstructibleObject 4; BGSMod_Object 4; BGSOutfit 4; BGSStaticCollection 4; BGSZoomData 4; TESAmmo 4; TESObjectBOOK 4; TESObjectCONT 4; TESObjectDOOR 4; TESObjectMISC 4; TESObjectSTAT 4; BGSEncounterZone 4; parts of TESObjectWEAP 3, TESNPC 3; and others.

**2. What every form has.** Numbers, editor names and flags of a form, its plugin, forms that the game makes while it runs, lists, keywords, names and descriptions with their language, and the objects that the code asks for by name.
- Proof: C1: lists, keywords and names of forms that the game loaded from the owner's plugins. Numbers of made-up forms against a table worked out by hand.
- 32 functions stand alone, such as `BGSListForm::GetItemIndex` 0x1404b07c0, `TESFileContainer::GetMaster` 0x140151420, `BGSKeyword::GetAttractionRuleForKeyword` 0x140568f70, `BGSKeyword::GetIndexForTypedKeyword` 0x140568ff0, `BGSConstructFormsInAllFilesMap::BGSConstructFormsInAllFilesMap` 0x140178be0.
- Longest: `TESBoundObject::CloneLoadedGraphics` 4,927 bytes, `BGSConstructFormsInFileMap::ConstructForms` 3,108 bytes, `TESBoundObject::CalcBoundingBoxRecursive` 1,488 bytes.
- Original files, with rows left: TESForm 110; TESObject 57; BGSConstructFormsInAllFilesMap 27; BGSLocalizedString 25; BGSDynamicPersistenceManager 22; BGSListForm 16; BGSKeyword 13; BGSKeywordForm 11; TESFileContainer 9; TESFullName 6; BGSDefaultObject 6; TESGlobal 6; TESDescription 5; BGSKeywordFunc 5; BGSVersion 3; NiFormArray 3; BGSFormStreamer 3; BGSDefaultObjectManager 3; none 2; BGSAction 2; HandleManager 1.

**3. What parts of forms do.** The 50 parts that forms are put together from: value, weight, sounds, skins, spells, outfits, perks, packages. Nearly all only read, copy and reset, which `f4_forms` does already; what is left are getters and a few rules.
- Proof: C1: every getter for the forms of the owner's plugins that have the part.
- 13 functions stand alone, such as `BGSOverridePackCollection::ValidPackListForQuestFilter` 0x140145fb0, `BGSOverridePackCollection::ValidateDataForQuest` 0x140146090, `TESAIForm::GetConfidenceLevel` 0x14014cb50, `TESSpellList::RemoveSpell` 0x140167930, `FindGroupForParent` 0x140047980.
- Longest: `FormComponentCollection::InitFormComponentArray` 1,497 bytes, `TESProduceForm::HandleActivate` 1,488 bytes, `TESSpellList::LoadGame` 958 bytes.
- Original files, with rows left: TESAIForm 20; TESContainer 18; TESReactionForm 14; BGSModelMaterialSwap 13; TESLeveledList 12; BGSAttachParentArray 11; TESModel 11; TESProduceForm 10; TESLevSpell 9; TESSpellList 8; BGSEquipType 7; BGSIdleCollection 7; TESBipedModelForm 7; TESTexture 7; BGSPerkRankArray 6; FormComponentCollection 6; TESValueForm 6; TESLevCharacter 6; TESLevItem 6; BGSPropertySheet 5; BGSSoundTagComponent 5; BGSMessageIcon 5; BGSBipedObjectForm 4; BGSBlockBashData 4; TESEnchantableForm 4; BGSOverridePackCollection 3; BGSPickupPutdownSounds 3; BGSComponent 3; BGSCraftingUseSound 2; BGSFeaturedItemMessage 2; BGSForcedLocRefType 2; BGSInstanceNamingRulesForm 2; BGSNativeTerminalForm 2; BGSPreviewTransform 2; BGSAttackDataForm 2; BGSMenuDisplayObject 2; TESIcon 2; TESRaceForm 2; TESWeightForm 2; BGSOutfit 2; BGSBehaviorGraphModel 1; BGSSkinForm 1; BGSTextureModel 1; TESHealthForm 1; TESImageSpaceModifiableForm 1; and others.

**4. Records of looks and light.** What the game asks of texture sets, material swaps, art, addon nodes, debris, effect shaders and cameras as records, and of weather, climate, water and light templates; image space modifiers that run and end.
- Proof: C1: `ImageSpaceModifierInstance` after the same steps of time, and every getter for the owner's records.
- 36 functions stand alone, such as `AnimateValueT<>` 0x140312b10, `ImageSpaceModifierInstanceRB::ImageSpaceModifierInstanceRB` 0x1403979a0, `TESEffectShader::AnimateValue` 0x140312360, `AverageDataColors` 0x14048dde0, `TESWeatherList::GetRandomWeather` 0x14048f660.
- Longest: `BGSCameraShot::Update` 4,479 bytes, `BGSShaderParticleGeometryData::CreateShaderGeometry` 2,969 bytes, `TESImageSpaceModifier::Apply` 1,920 bytes.
- Original files, with rows left: ImageSpaceModifierInstance 33; BGSLightingTemplate 31; BGSCameraShot 21; BGSTextureSet 18; BGSAddonNode 16; BGSCameraPath 16; TESImageSpaceModifier 13; TESWeather 11; BGSArtObject 10; TESWaterForm 10; BGSDebris 9; TESEffectShader 9; BGSCameraPathManager 8; TESLandTexture 6; TESWeatherList 6; TESLoadScreen 6; TESImageSpace 5; BGSMaterialObject 5; TESObjectANIO 4; BGSShaderParticleGeometryData 4; BGSCollisionLayer 4; BGSMaterialSwap 2; BGSTransform 2; BGSLensFlareSprite 2; TESClimate 2; BGSMenuIcon 2; BGSLensFlare 1; BGSGodRays 1; BGSColorForm 1; DecalData 1.

**5. Sounds and music as forms.** Which sound a descriptor gives now, how loud by category and distance, sounds for automatic weapons, music types with their tracks and what follows what, echo of a room, and sounds that belong to an animation.
- Proof: C1: attenuation curves and volumes are plain numbers. The choice of a track or a file with the same random numbers.
- 20 functions stand alone, such as `BGSSoundOutput::DoGetSpeakerBias` 0x1404c08a0, `BGSSoundCategory::GetCategoryAttenuation` 0x1404bd670, `BGSSoundCategorySnapshot::GetCategoryMult` 0x1402d8ed0, `SetupDoubleFade` 0x1404c0ac0, `FindClosestCuePoint` 0x1404b9800.
- Longest: `BGSAnimSoundStateManager::ProcessEvent` 2,111 bytes, `PlayAnimSound` 1,187 bytes, `BGSSoundOutput::DynamicAttenuationCharacteristics::GetAttenCurve` 895 bytes.
- Original files, with rows left: BGSSoundOutput 24; BGSAnimAudioStateManager 18; BGSSoundCategory 18; BGSSoundDescriptorForm 16; BGSCompoundSoundDef 13; BGSMusicType 13; BGSStandardSoundDef 13; BGSMusicTrackFormWrapper 12; BGSReverbParameters 12; BGSMusicSingleTrack 11; BGSAutoWeaponSoundDef 10; BGSMusicPaletteTrack 8; BGSMusicSilenceTrack 7; BGSAudioEffectChain 6; BGSSoundKeywordMapping 6; TESSound 5; BGSVoiceType 5; BGSSoundCategorySnapshot 4; CreatureSounds 4; BGSAcousticSpace 3; BGSSoundTagSet 2; BGSFootstepSet 2; BGSMusicTrack 2; BGSFootstep 1; BGSSoundDescriptor 1.


### B. References

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 6 | **What happens to references** (`ref-events`) | 259 | 260 | 15 | `f4-world`: `events.rs` | Nothing. Do it early: many others send events |
| 7 | **What a reference carries** (`ref-extra`) | 159 | 179 | 40 | `f4-world`: `reference.rs`, `extra/` | Brief 2-extra-data, which has closed some of it |
| 8 | **A reference with an inventory** (`ref-inventory`) | 133 | 151 | 45 | `f4-gameplay`: `inventory/reference.rs` | inventory, ref-events |
| 9 | **Save, load and reset references** (`ref-save`) | 42 | 46 | 22 | `f4-save`: `reference.rs`; `f4-world`: `reset.rs` | Brief 2-save-forms, ref-extra |
| 10 | **Where a reference is** (`ref-place`) | 105 | 115 | 29 | `f4-world`: `place.rs` | Brief 2-cells, ref-extra |
| 11 | **The model of a reference** (`ref-model`) | 159 | 190 | 55 | `f4-scene`: `reference.rs` | ref-place, M6.4 for bodies |
| 12 | **What one can do with a reference** (`ref-actions`) | 161 | 221 | 35 | `f4-gameplay`: `activate.rs` | ref-events, ref-extra |

**6. What happens to references.** Some 80 events (activated, hit, died, picked up, opened, entered a trigger) with who sends and who may listen, and callbacks that are saved until an object is loaded. In Rust: one enum, one queue.
- Proof: C1: register, send and unregister in the game with made-up sinks: order of calls, and what happens if one leaves while it is called. Bytes of a saved callback.
- One function stands alone: `TESHitEvent::GetProjectileFormID` 0x140434740.
- Longest: `REFREventCallbacks::IEventCallback::LoadAndCreate` 359 bytes, `TESObjectREFR_Events::SendHit` 290 bytes, `REFREventCallbacks::IEventCallback::Save` 268 bytes.
- Original files, with rows left: TESObjectREFR_Events 260.

**7. What a reference carries.** Locks, teleports, owners, enable parents, linked references, charge, health, radio, markers of furniture and other extra data, asked and changed on the reference.
- Proof: C1: the game's own list of extra data on a made-up reference, as `notes/2-extra-data.md` does.
- 6 functions stand alone, such as `DoorLock::IsAnOwner` 0x14030abb0, `BGSOpenCloseForm::IsOpenCloseEvent` 0x140143470, `BSAutoCloseController::BSAutoCloseController` 0x1401449f0, `DoorLock::DoorLock` 0x14030a330, `TESObjectREFR::IsPerch` 0x14047c9d0.
- Longest: `AttachRef3DToParent3D` 1,821 bytes, `CreateAttachRefController` 1,496 bytes, `TESObjectREFR::CheckActivateParentLoop` 1,351 bytes.
- Original files, with rows left: TESObjectREFR_ExtraData 140; BGSOpenCloseForm 25; DoorLock 14.

**8. A reference with an inventory.** Add, remove, drop, pick up, count and find items of a reference, leveled items and outfits that are put in when needed, gold, best weapon and armor, and events for changed containers.
- Proof: C1: a made-up container with the owner's forms, the same steps in both, then lists compared.
- One function stands alone: `TESObjectREFR::IsObjectStackEquippedFunctor::operator` 0x1404010b0.
- Longest: `TESObjectREFR::AddInventoryItem` 3,102 bytes, `TESObjectREFR::RemoveItem` 2,678 bytes, `TESObjectREFR::InitItemImpl` 2,017 bytes.
- Original files, with rows left: parts of TESObjectREFR 151.

**9. Save, load and reset references.** What of a reference is in a save, in which order, what a reset brings back, and how physics and animation of it are kept.
- Proof: B: the owner's saves without an unread byte, and C1: the bytes that the game writes for a made-up reference.
- 2 functions stand alone, such as `TESObjectREFR::GetRefSavedFormTypeForBaseObject` 0x1403f3790, `TESObjectREFR::GetPreviousDynamicIdleCRCS` 0x1403f33f0.
- Longest: `TESObjectREFR::LoadHavokData` 4,992 bytes, `TESObjectREFR::MoveHavokSaveData` 1,943 bytes, `TESObjectREFR::SaveHavokData` 1,774 bytes.
- Original files, with rows left: RagDollData 11; TESObjectREFR_Sync 11; parts of TESObjectREFR 24.

**10. Where a reference is.** Place, angle, scale, cell and world of a reference; move, enable, disable, delete; distance and bounds; its location and editor place; which door is nearer.
- Proof: C1: distances, bounds and angles are plain numbers. Moving between made-up cells, with lists of both cells compared.
- 15 functions stand alone, such as `TESObjectREFR::GetOrientation` 0x140408790, `BGSWorldLocation::GetCell` 0x140390c70, `TESObjectREFR::GetRefRespawns` 0x14040ec60, `TESObjectREFR::GetDistanceSqFromPoint` 0x14040f5b0, `BGSWorldLocation::GetModifiedDistance` 0x140390ea0.
- Longest: `TESObjectREFR::MoveRefToNewSpace` 2,322 bytes, `TESObjectREFR::TransChangeCallback` 1,913 bytes, `TESObjectREFR::Enable` 1,558 bytes.
- Original files, with rows left: BGSWorldLocation 10; BGSReferenceGroup 1; parts of TESObjectREFR 104.

**11. The model of a reference.** When the model of a reference is loaded, attached, replaced and let go; its lights, addon nodes, sounds, physics body, triggers and water; fading.
- Proof: D for what one sees. C1: which model and which lights a reference asks for, for the owner's references.
- 6 functions stand alone, such as `BGSLoadedReferenceCollection::BGSLoadedReferenceCollection` 0x140379e30, `BGSDecalGroup::BGSDecalGroup` 0x1404255e0, `TESObjectREFR::Get3D` 0x140405e50, `TESObjectREFR::IsDecalRef` 0x1403f4160, `TESObjectREFR::IsSkyStaticRef` 0x1404116f0.
- Longest: `TESObjectREFR::Load3D` 3,749 bytes, `TESObjectREFR::Set3D` 3,287 bytes, `TESObjectREFR::RebuildBendableSpline` 2,498 bytes.
- Original files, with rows left: BGSLoadedReferenceCollection 25; parts of TESObjectREFR 165.

**12. What one can do with a reference.** Activate it, with the text that one sees; damage, actor values of objects, keywords, speaking objects, quests and scenes that hold it, sounds.
- Proof: C1: the text for the owner's forms in each state, and who may activate whom.
- 6 functions stand alone, such as `TESTopic::GetSceneforTopic` 0x14042b5a0, `TESObjectREFR::GetFullLODRef` 0x1403f3b80, `TESObjectREFR::IsDead` 0x14040f520, `TESObjectREFR::GetShieldObject` 0x1403f5f00, `TESObjectREFR::GetPipboyObject` 0x1403f5f30.
- Longest: `TESObjectREFR::ActivateRef` 1,955 bytes, `TESObjectREFR::UpdateInDialogue` 1,677 bytes, `TESObjectREFR::VoiceSoundFunction` 1,393 bytes.
- Original files, with rows left: BGSReferenceEffect 2; TESWordOfPower 1; parts of TESObjectREFR 218.


### C. Cells and worlds

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 13 | **Cells that come and go** (`cells`) | 229 | 254 | 87 | `f4-world`: `cells.rs`, `cells/` | Brief 2-cells is this slice |
| 14 | **What one may ask of a cell** (`cell-facts`) | 117 | 134 | 30 | `f4-world`: `cell.rs`, `seen.rs` | `f4_forms::cell`, `f4_forms::land` |
| 15 | **A cell as a scene** (`cell-scene`) | 133 | 162 | 45 | `f4-scene`: `cell.rs`, `rooms.rs`; `f4-game`: `stage.rs` | cells, M6.4 |
| 16 | **Meshes that were joined before** (`combined`) | 89 | 105 | 34 | `f4-scene`: `combined.rs` | cells; `f4_formats::combined` |
| 17 | **Worlds and land** (`worlds`) | 173 | 237 | 69 | `f4-world`: `world.rs`; `f4-scene`: `land.rs` | cells |
| 18 | **Locations and zones** (`places`) | 82 | 88 | 18 | `f4-world`: `places.rs`, `places/` | Brief 2-places is this slice |

**13. Cells that come and go.** Load, attach, detach and forget a cell with its references; grids around the player; tasks that read in the background; cells that share references; reset.
- Proof: C1: `GridCellArray` and the order of lists for made-up worlds. B: all cells of the owner.
- 23 functions stand alone, such as `TESObjectCELL::CreateGroupData` 0x1403ae580, `BGSLargeRefData::RemoveOverlapDataForRef` 0x140374be0, `TESObjectCELL::RemoveDecalRef` 0x1403e2520, `TESObjectCELL::DecQueuedDistantRefCount` 0x1403c2310, `TESObjectCELL::RemoveMovingRef` 0x1403e3ad0.
- Longest: `TESObjectCELL::Load3D` 3,995 bytes, `TESObjectCELL::AttachReference3D` 3,940 bytes, `TESObjectCELL::BuildCollectedObjectsForRefs` 3,504 bytes.
- Original files, with rows left: TESObjectCELL_Reference 63; ExteriorCellLoader 28; GridCell 26; BGSLargeRefData 17; BSAttachRefController 7; GridArray 6; parts of TESObjectCELL 107.

**14. What one may ask of a cell.** Owner, rank, light, fog, music, height of water and land, north, editor name, encounter zone, parts that were seen for the map, places to arrive, doors out of it.
- Proof: C1: every getter for all cells of the owner, with light templates mixed in. Heights at random points.
- 30 functions stand alone, such as `TESObjectCELL::GetDataDirectionalAmbientColors` 0x1403b11a0, `TESObjectCELL::GetDistanceFromPoint` 0x1403bc8e0, `TESObjectCELL::GetMaxHeightAtPoint` 0x1403b6930, `TESObjectCELL::CheckOwnership` 0x1403af940, `TESObjectCELL::IsPointInCellExterior` 0x1403bce30.
- Longest: `LocalMapRenderer::Render` 3,007 bytes, `LocalMapCamera::DefaultState::Update` 1,960 bytes, `BuildOverlayFunctor::operator` 1,674 bytes.
- Original files, with rows left: LocalMap 27; parts of TESObjectCELL 107.

**15. A cell as a scene.** Rooms and portals, which room a reference is in, lists of what is drawn, moved and animated in each frame, physics of a cell, combined meshes with their references, trees, lights, decals that wait for their wall.
- Proof: C1: which room a point belongs to. The rest D, and the lists for the owner's cells.
- 7 functions stand alone, such as `LOADED_CELL_DATA::LOADED_CELL_DATA` 0x1403c5a20, `BGSObjectVisibilityManager::CalculateVisibilityCount` 0x1401b9100, `TESObjectCELL::IsFormCellChild` 0x1403bcf20, `TESObjectCELL::HasPrecomputedVisibilityData` 0x1403c2d60, `TESObjectCELL::GetPortalGraph` 0x1403c2980.
- Longest: `TESObjectCELL::AttachCombinedObjectArt` 1,721 bytes, `TESObjectCELL::UpdateManagedNodes` 1,600 bytes, `TESObjectCELL::RenderTestCell` 1,303 bytes.
- Original files, with rows left: BGSObjectVisibilityManager 12; parts of TESObjectCELL 150.

**16. Meshes that were joined before.** Which joined mesh replaces which references, when it may be used, what breaks it, and reading it in the background.
- Proof: B: `f4_formats::combined` reads all files. C1: the choice for made-up changes of a cell.
- 2 functions stand alone, such as `BGSCombinedCellGeometryDB::CDXInfoKey::CDXInfoKey` 0x140363e40, `BGSCombinedCellGeometryDB::ModelDB::DBTraits::ArgsType::ArgsType` 0x14035c070.
- Longest: `BGSCombinedCellGeometryDB::CDX::PreloadGrid` 2,739 bytes, `BGSStaticCollection::Build3D` 1,977 bytes, `BGSCombinedCellGeometryDB::ModelDB::QueuedHandles::AddRequest` 1,644 bytes.
- Original files, with rows left: BGSCombinedCellGeometryDB 72; BGSStaticCollection 33.

**17. Worlds and land.** A world with its parents, cells by place, large references, fixed and moving persistent ones, map data, height of land and its materials; land that is loaded, its physics and its textures; what is left of grass, and trees.
- Proof: C1: cell of a point, height and material at random points of the owner's land.
- 45 functions stand alone, such as `TESObjectLAND::GetCoordData` 0x1403a2390, `TESWorldSpace::CalcCurrentVisitableDims` 0x140496df0, `TESObjectLAND::GetMinMaxLandHeight` 0x1403a3b70, `TESObjectLAND::GetLandHeight` 0x1403a37e0, `TESObjectLAND::SetNewDefaultTexture` 0x14039e290.
- Longest: `TESObjectLAND::LoadVerticesIntoArrays` 3,730 bytes, `TESObjectLAND::DrawLandBorder` 3,564 bytes, `TESObjectLAND::GetLandData` 3,051 bytes.
- Original files, with rows left: TESWorldSpace 108; TESLand 66; TESGrass 26; BGSGrassManager 20; TESObjectTREE 9; TESFlora 6; BGSNavmeshableObject 2.

**18. Locations and zones.** To which location a place belongs, with parents; cleared, loaded and special references in it; level of a zone and when it is fixed.
- Proof: C1: parents, keywords and level for all locations and zones of the owner.
- 6 functions stand alone, such as `BGSLocation::AreLocationsLinked` 0x140381530, `BGSEncounterZone::GetCalcedZoneLevel` 0x140372d70, `BGSLocation::GetPluginLocData` 0x140381030, `QueuedPromoteLocationReferencesTask::QueuedPromoteLocationReferencesTask` 0x140387ae0, `BGSEncounterZone::ShouldReset` 0x140372e30.
- Longest: `BGSLocation::LoadGameStaticData` 1,019 bytes, `BGSLocation::AddLocationLink` 622 bytes, `BGSLocation::CollectLinkedLocations` 615 bytes.
- Original files, with rows left: BGSLocation 72; BGSEncounterZone 12; BGSLocationRefType 4.


### D. Quests and talk

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 19 | **Quests** (`quests`) | 142 | 167 | 38 | `f4-gameplay`: `quests.rs`, `quests/` | Brief 2-quests is this slice and the next |
| 20 | **Aliases** (`aliases`) | 143 | 170 | 51 | `f4-gameplay`: `quests/aliases.rs` | quests, places |
| 21 | **Scenes** (`scenes`) | 183 | 232 | 53 | `f4-gameplay`: `scenes.rs`, `scenes/` | quests, topics |
| 22 | **Topics and lines** (`topics`) | 116 | 141 | 31 | `f4-gameplay`: `dialogue.rs`, `dialogue/` | Brief 2-dialogue |
| 23 | **Idles, and animation of objects** (`idles`) | 127 | 158 | 43 | `f4-animation`: `objects.rs`, `idles.rs`; `f4-world`: `furniture.rs` | `f4_forms::idle`, conditions, brief 2-behavior-graph |

**19. Quests.** Start, stop, stages, objectives and their targets, log, what runs at each step, and what is saved of it.
- Proof: C1: a quest from the owner's plugins in the game's memory: the same stages set in both, then state and requests compared. Bytes of saves.
- 19 functions stand alone, such as `TESQuest::GetStageIndexForStageItem` 0x1405d6dc0, `TESQuest::IsStageDone` 0x1405d7370, `TESQuest::HasJournalEntry` 0x1405dd640, `TESQuest::GetObjective` 0x1405d5fc0, `TESQuest::GetStage` 0x1405d7f80.
- Longest: `TESQuest::LoadGame` 2,797 bytes, `TESQuest::StartUp` 1,279 bytes, `DeferredBuildPathToTarget` 1,234 bytes.
- Original files, with rows left: BGSQuestInstanceText 22; BGSQuestObjective 13; TESQuestStage 13; TESQuestTarget 10; BGSInstancedQuestObjective 7; parts of TESQuest 102.

**20. Aliases.** How each kind of alias is filled (fixed, by condition, near, from a location, created), what it gives to who is in it, reserved references, and aliases linked to each other.
- Proof: C1: fill aliases of the owner's quests from the same made-up lists of references.
- 19 functions stand alone, such as `BGSLocation::ForEachSpecialRef<>` 0x1405ea9a0, `TESQuest::IsFormReserved` 0x1405dbd90, `TESQuest::GetTopicArray` 0x1405dfe60, `TESQuest::ForEachTopicArray<>` 0x1405eae60, `TESQuest::ForEachTopicArray<>` 0x1405eaf20.
- Longest: `TESQuest::FindRefsForAlias` 8,524 bytes, `TESQuest::FinishedLoadingQuestReferences` 3,481 bytes, `TESQuest::FillAliases` 2,324 bytes.
- Original files, with rows left: BGSRefAlias 21; BGSRefCollectionAlias 10; BGSLocAlias 8; parts of TESQuest 131.

**21. Scenes.** Phases and actions of a scene: dialogue, packages, timers, radio, other scenes; who waits for whom, and when a scene pauses or ends.
- Proof: C1: a scene of the owner step by step, where actors answer from a table.
- 24 functions stand alone, such as `BGSScene::GetSceneProgressionType` 0x14058c6c0, `BGSScene::GetSceneActorFlagValue` 0x14058c7a0, `BGSScene::GetQuestStages` 0x14058cbf0, `BGSScenePhase::GetQuestStages` 0x14059f1d0, `BGSSceneActionTimer::GetQuestStage` 0x14059cfe0.
- Longest: `BGSSceneActionPlayerDialogue::UpdateAction` 3,381 bytes, `BGSSceneActionDialogue::StartAction` 2,211 bytes, `BGSSceneActionDialogue::UpdateAction` 2,167 bytes.
- Original files, with rows left: BGSScene 95; BGSSceneAction 17; BGSSceneActionDialogue 17; BGSSceneActionPlayerDialogue 16; BGSSceneActionTimer 16; BGSScenePhase 15; BGSSceneActionConversationBase 13; BGSSceneActionPackage 12; BGSSceneActionNPCResponseDialogue 11; BGSSceneActionStartScene 11; BGSSceneActionRadio 9.

**22. Topics and lines.** Branches, topics, infos and answers: which may be said, say once, hours until it may be said again, challenges of speech, subtypes, shared lines, sounds and idles of an answer; lips that move to a voice.
- Proof: C1: the same info for the same state, for all topics of the owner with conditions from a table. Lips: `LipSynchAnim::GetPhonemesForTime` for the owner's files.
- 12 functions stand alone, such as `LipSynchAnim::GetPhonemesForTime` 0x1401d5ba0, `LipSynchUtility::TranslateFrameFromOldLipToNewMorphs` 0x1401d7370, `LipSynchUtility::TranslateFrameFromOldLipModifierToNewMorphs` 0x1401d74d0, `TESTopicInfo::GetSoundOutputModel` 0x140622bf0, `LipSynchAnim::Gather` 0x1401d66f0.
- Longest: `TESTopic::GetMatchingInfoHelper` 2,468 bytes, `LipSynchAnim::GetPhonemesForTime` 1,562 bytes, `PADataVisitor::VisitEachPlayerAddress` 1,361 bytes.
- Original files, with rows left: TESTopicInfo 52; TESTopic 34; LipSynchAnim 25; TESResponse 16; BGSTopicSubtypeUnion 9; BGSDialogueBranch 5.

**23. Idles, and animation of objects.** Which behavior graph or file an object has, when it is updated and how a save keeps it. The trees of idle animations: which one fits an action, with conditions and the graph of who plays it; idles of furniture, with entry and exit points and where they lead.
- Proof: C1: for all actions and the owner's idles, with conditions from a table.
- 9 functions stand alone, such as `NiTransform::operator*` 0x1401a0d00, `TESIdleManager::FindActionForRootIdle` 0x1405aa5e0, `TESIdleForm::ContainsChild` 0x1405a9780, `TESIdleManager::IsRootIdle` 0x1405aa550, `BGSBehaviorRootData::BGSBehaviorRootData` 0x140431bf0.
- Longest: `CollectMarkerDataFunctor::operator` 3,485 bytes, `InteractionUtils::SelectGetUpIdle` 2,264 bytes, `InteractionUtils::SphereCast` 1,740 bytes.
- Original files, with rows left: TESObjectREFR_Animation 44; BGSInteractionUtils 41; TESIdleManager 35; TESIdleForm 18; BGSAnimationSequencer 6; BGSActionData 4; TESActorUtils 4; BSBipNode 3; BGSIdleMarker 3.


### E. People as forms

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 24 | **A person as a record** (`people`) | 153 | 256 | 43 | `f4-forms`: `person.rs`, `inheritance.rs`, `relationship.rs`, `faction.rs` | Brief 2-who-appears |
| 25 | **A face from records** (`faces-made`) | 144 | 170 | 47 | `f4-scene`: `head.rs`, `head/` | Brief 2-heads |
| 26 | **Races, bodies and perks** (`races`) | 155 | 208 | 28 | `f4-forms`: `race.rs`, `body.rs`, `perk.rs`, `movement.rs` | form-basics |

**24. A person as a record.** Level, class, skills, experience, spells, template parts, outfit, relationships, who is unique, numbers of combat styles, and what scripts change and saves keep.
- Proof: C1: for all people of the owner.
- 28 functions stand alone, such as `TESActorBaseData::GetFactionReaction` 0x140149910, `TESActorBaseData::ShouldCalcLegendary` 0x140148b50, `BGSRelationship::GetRelationship` 0x1405891a0, `NPCAutoCalc::Initialize` 0x1405c17c0, `TESActorBaseData::IsActorBaseInTemplateHierarchy` 0x1401495d0.
- Longest: `TESNPC::LoadGame` 4,135 bytes, `TESNPC::Activate` 3,806 bytes, `TESNPC::LoadSharedPlayerData` 2,532 bytes.
- Original files, with rows left: TESCombatStyle 44; TESActorBaseData 39; TESFaction 31; BGSRelationship 17; TESActorBase 14; TESClass 5; BGSAttractionRule 4; BGSAssociationType 3; parts of TESNPC 99.

**25. A face from records.** Parts of the head, morphs, sliders and bones of the face, colors and tints of skin, body weight, presets, and when the finished head in the archives is used.
- Proof: C1: values of sliders, tints and bones for the owner's people. Pictures: D.
- 33 functions stand alone, such as `TESNPC::GetWeight` 0x1405ba7a0, `BGSCharacterMorph::TransformMinMax::CalcWeightedTransform` 0x1402a3300, `TESNPC::CalcFacialBoneTransform` 0x1405b4ad0, `BGSCharacterTint::Template::Palette::RemoveNullColorValues` 0x1402a6570, `TESNPC::QUsingAlternateHeadPartList` 0x1405c0110.
- Longest: `TESNPC::InitMorphRegionDefinitions` 7,708 bytes, `TESNPC::FillBoneScaleMap` 1,345 bytes, `TESNPC::MorphFaceBone` 1,330 bytes.
- Original files, with rows left: BGSCharacterTint 50; BGSCharacterMorph 8; BGSHeadPart 8; TESEyes 1; parts of TESNPC 103.

**26. Races, bodies and perks.** What a race gives (bones, biped slots, movement types, voices, chatter, attack data), body parts and how they come off, equip slots, and entries of perks with what they compute.
- Proof: C1: entry points of all perks of the owner with the same numbers; body parts by node; speeds of movement types.
- 38 functions stand alone, such as `TESRace::FaceRelatedData::ValidateData` 0x140607920, `OLD_PART_DATA::CopyTo` 0x14055e6f0, `BGSEquipSlot::InitEquipSlots` 0x140563aa0, `TESRace::CalcFacialBoneTransform` 0x140604cd0, `TESRace::GetMorphPreset` 0x140606590.
- Longest: `TESRace::ReadFacialBoneRegions` 2,470 bytes, `TESRace::ImportBodyMorphBoneModifiers` 1,248 bytes, `BGSPerk::BuildDescriptionString` 1,014 bytes.
- Original files, with rows left: TESRace 73; BGSPerk 42; BGSEntryPointFunction 33; BGSEquipSlot 23; BGSBodyPart 14; BGSBodyPartData 7; TESShout 6; BGSEntryPoint 4; BGSMovementType 4; BGSEquipIndex 2.


### F. Items

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 27 | **Inventory** (`inventory`) | 152 | 177 | 27 | `f4-gameplay`: `inventory.rs`, `inventory/` | Brief 2-extra-data |
| 28 | **Weapons and what they hit** (`weapons`) | 76 | 107 | 18 | `f4-gameplay`: `weapons.rs` | part-numbers |
| 29 | **What parts change** (`part-numbers`) | 129 | 214 | 15 | `f4-forms`: `instance.rs`, `instance/` | Brief 2-weapons-made is this slice and the next |
| 30 | **Parts and names** (`parts`) | 183 | 234 | 49 | `f4-forms`: `template.rs`, `naming.rs`, `equipment.rs` | part-numbers |
| 31 | **What a body wears** (`worn-models`) | 87 | 123 | 35 | `f4-scene`: `worn.rs`, `worn/` | parts, faces-made, M6.2 |
| 32 | **Things to use** (`items`) | 59 | 80 | 11 | `f4-gameplay`: `crafting.rs`, `items.rs` | Brief 2-crafting, inventory |
| 33 | **Things that stand there** (`furnishings`) | 187 | 244 | 60 | `f4-gameplay`: `furnishings.rs`; `f4-scene`: `lamps.rs` | ref-events, ref-actions |

**27. Inventory.** Stacks of items with their extra data: add, merge, split, remove, count, weight, favorites, what is equipped in which slot, and how menus see it.
- Proof: C1, a good case: the game constructs a `BGSInventoryList`, both do the same random steps, then all stacks are compared.
- 9 functions stand alone, such as `BGSRefAlias::QDisplayName` 0x1401b0ec0, `BGSInventoryItem::Stack::Stack` 0x1401a5680, `BGSInventoryItem::GetEquippedCount` 0x1401a6c60, `BGSInventoryItem::IsEquipped` 0x1401a6c20, `BGSInventoryItem::IsAnyStackFlagged` 0x1401a7c00.
- Longest: `BGSInventoryList::LoadGame` 1,822 bytes, `BGSInventoryList::AddItem` 1,427 bytes, `BGSInventoryList::AddItem_PostLock` 778 bytes.
- Original files, with rows left: BGSInventoryItem 83; BGSInventoryList 60; BGSInventoryInterface 34.

**28. Weapons and what they hit.** Fire a weapon: node, projectile, shells, sound, rumble, recoil; damage, speed, sights, sounds by keyword, and what a weapon is good for; what its projectile, explosion and impact are as records.
- Proof: C1: every number for all weapons of the owner with and without parts. Firing: requests compared.
- 18 functions stand alone, such as `TESObjectWEAP::GetShotsPerSecond` 0x14034d0b0, `BGSImpactData::CalculateOrientationVector` 0x1404ac180, `TESObjectWEAP::GetCombatWeaponType` 0x14034ce10, `BGSProjectile::GetPreCloneCount` 0x1402fb1a0, `BGSImpactDataSet::GetImpactData` 0x1404acde0.
- Longest: `TESObjectWEAP::Fire` 2,356 bytes, `TESObjectWEAP::Data::Init` 1,286 bytes, `TESObjectWEAP::EjectShellCasing` 1,248 bytes.
- Original files, with rows left: TESAmmo 17; BGSProjectile 13; BGSImpactDataSet 8; BGSMaterialType 7; BGSExplosion 6; BGSAimModel 4; BGSZoomData 4; BGSImpactData 4; BGSHazard 3; parts of TESObjectWEAP 41.

**29. What parts change.** The 90 properties of a weapon that a part can set, add to or multiply, those of armor and people, and in which order. A table and three functions: the original has two or three functions for each property.
- Proof: C1: `BGSMod::Property::Bridge` for each property, with the owner's parts and with made-up numbers.
- 61 functions stand alone, such as `BGSMod::Property::Mod::StepValue` 0x1402fbcc0, `BGSMod::Property::Mod::StepValue` 0x1402fbc50, `WeaponProperties::GetZDCameraOffsetX` 0x14034ecc0, `WeaponProperties::GetZDCameraOffsetY` 0x14034edd0, `WeaponProperties::GetZDCameraOffsetZ` 0x14034eee0.
- Longest: `SetRangedData<>` 257 bytes, `SetRangedData<>` 257 bytes, `SetRangedData<>` 257 bytes.
- Original files, with rows left: BGSMod_Bridge 17; BGSMod_Property 5; parts of TESObjectWEAP 192.

**30. Parts and names.** Which part fits where, filters by keyword, templates and combinations, chance and level of parts, what one object is with its parts, and names that follow from them; armor and its pieces for each race.
- Proof: C1: the game's own instance and name for all templates of the owner.
- 23 functions stand alone, such as `BGSMod::Template::Item::PassesFilter` 0x140050810, `BGSMod::Template::Item::CheckLevel` 0x140050ae0, `BGSMod::Attachment::Mod::GetFilterChance` 0x1402f1ce0, `TESLeveledList::HasObject` 0x140359dc0, `BGSMod::Template::Item::HasNameKeyword` 0x1400529a0.
- Longest: `BGSMod::CollectModsFromModInstance` 2,011 bytes, `TESObjectWEAP::InstanceData::operator=` 1,910 bytes, `BGSMod::Container::MakeInstance` 1,833 bytes.
- Original files, with rows left: TESObjectARMO 62; BGSMod_Object 32; BGSMod_Template 20; BGSInstanceNamingRules 18; BGSMod_Container 13; BGSMod_Filter 12; TESObjectARMA 11; BGSObjectInstance 9; parts of TESObjectWEAP 57.

**31. What a body wears.** Models for each slot of the body: which armor hides what, weapons in hand and on the back, skin, missing bones, parts attached to points, and the pieces of power armor.
- Proof: D. C1: which models each of the owner's armors gives for a race and sex.
- 3 functions stand alone, such as `BipedAnim::GetGearedUpWeaponCount` 0x1401c08e0, `BipedAnim::GetBipedObject` 0x1401c2dd0, `BipedAnim::GetBipedObjectEquipIndex` 0x1401c2e20.
- Longest: `BipedAnim::LoadBipedParts` 3,461 bytes, `BipedAnim::AttachSkinnedObject` 1,779 bytes, `BipedAnim::AttachToParent` 1,759 bytes.
- Original files, with rows left: BipedAnim 83; PowerArmor_Shared 26; BSClonePool 11; JetpackUtils 3.

**32. Things to use.** Books, notes, holotapes, keys, soul gems and junk: text, take, read; recipes with what they need and give; what is left when something is destroyed.
- Proof: C1: requirements and yields of all recipes, and activation text of all items of the owner.
- 17 functions stand alone, such as `BGSConstructibleObject::FindRecipe` 0x1402e8480, `TESDataHandler::ForEachFormOfType<>` 0x1402e9220, `TESObjectMISC::GetDefaultMod` 0x140344dd0, `OBJ_BOOK::SetFlag` 0x140338870, `TESObjectBOOK::SetActorValueToAdvance` 0x140336940.
- Longest: `TESObjectBOOK::Activate` 757 bytes, `BGSMessage::GetConvertedDescription` 748 bytes, `TESObjectBOOK::Read` 640 bytes.
- Original files, with rows left: TESObjectBOOK 21; BGSConstructibleObject 15; TESObjectMISC 10; BGSNote 8; BGSMovableStatic 5; TESObjectSTAT 5; TESKey 4; TESSoulGem 4; BGSMessage 4; BGSDamageType 3; BGSPackIn 1.

**33. Things that stand there.** Doors, furniture, containers, terminals, lights and activators: open and close, lock, fade, flicker, sit, text; stages in which something breaks.
- Proof: C1: flicker of lights and stages of damage are numbers. Doors: state after the same events.
- 13 functions stand alone, such as `BGSDestructibleObjectForm::CalculateDangerousExplosionTerminalTime` 0x14013cd60, `BGSDestructibleObjectForm::SortStages` 0x140139f90, `GetComponentsTESObjectLIGH` 0x140322280, `BGSDestructibleObjectForm::CalculateDangerousExplosionDamage` 0x14013ccc0, `GetComponentsTESObjectACTI` 0x1403299b0.
- Longest: `BGSDestructibleObjectForm::DamageObject` 4,714 bytes, `TESObjectDOOR::Activate` 4,424 bytes, `TESObjectLIGH::GenDynamic` 2,730 bytes.
- Original files, with rows left: TESFurniture 47; BGSDestructibleObjectForm 46; TESObjectDOOR 39; BGSPrimitive 27; TESLight 23; BGSTalkingActivator 21; TESObjectACTI 16; BGSTerminal 15; TESObjectCONT 10.


### G. Workshops

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 34 | **Settlements** (`settlement`) | 164 | 179 | 56 | `f4-gameplay`: `settlement.rs`, `settlement/` | Brief 2-settlements; ref-extra |
| 35 | **Build, scrap and store** (`workshop-store`) | 110 | 116 | 26 | `f4-gameplay`: `settlement/build.rs`, `settlement/scrap.rs` | settlement, items |
| 36 | **What fits where** (`workshop-look`) | 90 | 111 | 38 | `f4-gameplay`: `settlement/fit.rs`, `settlement/snap.rs` | workshop-store, M6.3 |
| 37 | **Move and place** (`workshop-move`) | 175 | 219 | 89 | `f4-gameplay`: `settlement/place.rs` | workshop-look |

**34. Settlements.** What belongs to a settlement, food, water, beds, safety, happiness, who works where, power and the grid of wires, how much may be built, and what a save keeps.
- Proof: C1: made-up grids of power with random links added and removed; sums for made-up lists of objects.
- 8 functions stand alone, such as `Workshop::WorkshopMenuNode::FindLocation` 0x1401f8c20, `Workshop::GroundInfo::CorrectZLocation` 0x1402419b0, `PowerUtils::PowerGrid::PowerGrid` 0x140236490, `SplineUtils::GetSplineSlack` 0x1401fff50, `Workshop::GetBudgetFraction` 0x1401ee770.
- Longest: `PowerUtils::PowerGrid::GatherPowered` 3,900 bytes, `Workshop::CheckBed` 2,836 bytes, `Workshop::ExportPowerGrid` 2,502 bytes.
- Original files, with rows left: parts of Workshop 179.

**35. Build, scrap and store.** Recipes and the tree of the menu, what may be selected, stored, repaired or scrapped and what that gives, shared containers, and events for scripts.
- Proof: C1: what each of the owner's objects gives when scrapped, and the tree of the menu.
- 10 functions stand alone, such as `Workshop::GetSelectedWorkshopMenuNode` 0x1401f8cd0, `Workshop::WorkshopMenuNode::FindAndSetSelectedNode` 0x1401f8b50, `Workshop::WorkshopMenuNode::RenumberWorkshopNodes` 0x1401f89e0, `Workshop::ItemHasScrapComponents` 0x14020e260, `Workshop::WorkshopMenuNode::WorkshopMenuNode` 0x1402367f0.
- Longest: `Workshop::ScrapReference` 1,478 bytes, `Workshop::FinishDestroyItem` 1,387 bytes, `Workshop::RequestRepairItem` 1,097 bytes.
- Original files, with rows left: parts of Workshop 116.

**36. What fits where.** What one looks at, what may be picked, whether there is room, ground and a roof, and which points of two parts fit together.
- Proof: C1: snapping is a function of two sets of connection points. Room and ground: rays and shapes (M6.3) in a made-up world.
- 11 functions stand alone, such as `Workshop::GroundInfo::ClampToGround` 0x140240360, `Workshop::hknpWorkshopCastCollector::hknpWorkshopCastCollector` 0x140237c20, `Workshop::CheckBuildRadiusCollector::CheckBuildRadiusCollector` 0x140235ba0, `Workshop::GroundIntersectCollector::GroundIntersectCollector` 0x140235ee0, `hknpUniqueBodyIdHitCollector::hknpUniqueBodyIdHitCollector` 0x140237b50.
- Longest: `Workshop::CastSelection` 6,227 bytes, `Workshop::GetGroundInfo` 5,023 bytes, `BuildMagPoints` 1,168 bytes.
- Original files, with rows left: parts of Workshop 111.

**37. Move and place.** Hold, turn, pan and place an object or a whole stack, put it back, and let fall what stood on it.
- Proof: C1: positions after the same steps of input. Rest: D.
- One function stands alone: `Workshop::UpdatePlacementItemTransl` 0x14020a7d0.
- Longest: `Workshop::Update` 14,136 bytes, `CreateDropProxy` 5,204 bytes, `Workshop::UpdateActiveEdit` 4,720 bytes.
- Original files, with rows left: parts of Workshop 219.


### H. Effects of the world

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 38 | **Decals** (`decals`) | 56 | 99 | 21 | `f4-scene`: `decals.rs`, `decals/` | M4 shaders, M6.3 |
| 39 | **Effects that hang on things** (`attached`) | 133 | 151 | 34 | `f4-scene`: `attached.rs`, `splatter.rs` | ref-model |

**38. Decals.** Blood, holes and scorch marks: made from an impact on walls and on skin, how many at most, fading, and which ones a cell keeps.
- Proof: C1: limits and the order in which old ones go. Looks: D.
- 3 functions stand alone, such as `DirectX::XMMatrixDecompose` 0x1401894b0, `DECAL_CREATION_DATA::DECAL_CREATION_DATA` 0x140185a20, `BSTempEffectScreenSpaceDecal::Update` 0x1401893d0.
- Longest: `BGSDecalManager::InitializeNonSkinnedDecal` 3,368 bytes, `BGSDecalEmitter::Update` 2,596 bytes, `BSTempEffectScreenSpaceDecal::LoadGame` 1,386 bytes.
- Original files, with rows left: BGSDecalManager 86; BGSDecalNode 13.

**39. Effects that hang on things.** Particles and lights that a mesh asks to attach by name, shaders of magic on a body, splatter on the screen, outlines in V.A.T.S.
- Proof: B: names in the owner's meshes. D.
- 7 functions stand alone, such as `BoundInFrustum` 0x1401cf540, `OldScreenEffectControl::OldScreenEffectControl` 0x1401e24d0, `VatsEffectControl::RestoreOriginalSegments` 0x1401e9c00, `VatsEffectTarget::CreateOcclusionQueries` 0x1401e7f50, `PointInFrustum` 0x1401cf680.
- Longest: `ScreenSplatter::CreateGeometry` 3,812 bytes, `VatsEffectControl::RenderQueriesAndMask` 2,179 bytes, `VatsEffectControl::RenderMask` 1,376 bytes.
- Original files, with rows left: BGSAttachTechniques 42; GlobalFunc 38; VatsEffectControl 38; BSMagicShaderParticles 17; ScreenSplatter 14; OldScreenEffectControl 2.


### I. Conditions, commands, statistics

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 40 | **Conditions about people** (`conditions-people`) | 245 | 257 | 40 | `f4-gameplay`: `conditions/people.rs` | values and life of an actor (slices of the AI) |
| 41 | **Conditions about the world** (`conditions-world`) | 239 | 247 | 36 | `f4-gameplay`: `conditions/world.rs` | ref-extra, quests, places |
| 42 | **Commands that answer** (`commands-answers`) | 455 | 455 | 49 | `f4-gameplay`: `commands.rs`, `commands/answers.rs` | conditions-people, conditions-world |
| 43 | **Commands about people** (`commands-people`) | 173 | 173 | 45 | `f4-gameplay`: `commands/people.rs` | commands-answers; single commands need their slice |
| 44 | **Commands about the world** (`commands-world`) | 173 | 186 | 44 | `f4-gameplay`: `commands/world.rs` | commands-answers; single commands need their slice |
| 45 | **The console and scripts** (`console-scripts`) | 37 | 43 | 24 | `f4-ui`: `console/scripts.rs` | commands-answers, M5 |
| 46 | **The console and the game's data** (`console-data`) | 139 | 168 | 40 | `f4-ui`: `console.rs`, `console/data.rs` | commands-answers |
| 47 | **The console and the picture** (`console-show`) | 221 | 262 | 69 | `f4-ui`: `console/show.rs` | console-scripts; what they show |
| 48 | **The language of the console** (`old-scripts`) | 98 | 113 | 53 | `f4-gameplay`: `commands/parse.rs` | Nothing |
| 49 | **Statistics** (`statistics`) | 19 | 26 | 5 | `f4-gameplay`: `statistics.rs`; `f4-core`: date | Brief 2-statistics is this slice, but for the date |

**40. Conditions about people.** 471 functions that a record may ask, here those about actors: a table from number to function, each a question to the world.
- Proof: C1: call the game's condition with a made-up actor for each parameter, or the getter below it. The number of each condition from the game's own table.
- 16 functions stand alone, such as `Script::GetMovementIdleMatchesConditionFunction` 0x1404d8420, `PlayerCamera::GetVATSReturnsTo1stPerson` 0x1404de2c0, `Script::GetTimeDeadConditionFunction` 0x1404cfc40, `Script::IsAttackTypeConditionFunction` 0x1404d6d70, `Script::LevelMinusPCLevelConditionFunction` 0x1404d7390.
- Longest: `Script::GetPlayerControlsDisabledConditionFunction` 873 bytes, `Script::GetCurrentAIPackageConditionFunction` 604 bytes, `Script::GetPathingTargetSpeedAngleConditionFunction` 523 bytes.
- Original files, with rows left: parts of TESConditionFunctions 257.

**41. Conditions about the world.** The others: items, places, quests, aliases, time, weather, talk, scripts.
- Proof: As above, with references that the game makes from the owner's records.
- 18 functions stand alone, such as `Sky::IsRaining` 0x1404de550, `Sky::IsSnowing` 0x1404de670, `Script::GetLastHitCriticalConditionFunction` 0x1404d0c90, `Script::GetHitLocationConditionFunction` 0x1404cfde0, `Script::EPIsDamageTypeConditionFunction` 0x1404d6b80.
- Longest: `FindPapyrusObjectOnRef` 1,018 bytes, `Script::GetCurrentAIProcedureConditionFunction` 928 bytes, `Script::GetPathingCurrentSpeedAngleConditionFunction` 576 bytes.
- Original files, with rows left: parts of TESConditionFunctions 247.

**42. Commands that answer.** Commands of the console and of old scripts that only print what a condition answers. 432 of them have one shape, so that one function and the table of names close them.
- Proof: C1: name, short name and parameters from the game's table of commands; for 20 of them the printed text.
- 3 functions stand alone, such as `Script::GetButtonPressedFunction` 0x1404ef510, `Script::IsHorseStolenFunction` 0x140501fa0, `Script::GetPlayerSleepHours` 0x1404fec80.
- Longest: `Script::GetINISettingFunction` 640 bytes, `Script::GetGameSettingFunction` 571 bytes, `Script::IsAnimPlayingFunction` 375 bytes.
- Original files, with rows left: parts of TESScriptFunctions 455.

**43. Commands about people.** Actor values, packages, factions, crime, items, magic, weapons, talk and quests: what one types into the console to change somebody.
- Proof: C1: requests that come out, for a made-up reference. Many only call a function of another slice.
- 4 functions stand alone, such as `Script::ScriptEffectFinishFunction` 0x1404f6360, `Script::ScriptEffectUpdateFunction` 0x1404f63a0, `Script::ScriptEffectStartFunction` 0x1404f6320, `Script::ScriptEffectElapsedTimeFunction` 0x1404f63e0.
- Longest: `Script::SayFunction` 1,323 bytes, `Script::RemoveItemFunction` 1,248 bytes, `DisplayInventoryFunctor::operator` 1,020 bytes.
- Original files, with rows left: parts of TESScriptFunctions 173.

**44. Commands about the world.** Place, move, enable, lock and open things, cells, weather, time, pictures, sounds, travel, globals and markers on the map.
- Proof: As above.
- One function stands alone: `Script::GameModeFunction` 0x1404f62e0.
- Longest: `Script::CalcLowPathToPointFunction` 2,929 bytes, `ScriptUtil::PlaceAtMeFunctionBase` 2,827 bytes, `Script::AttachAshPileFunction` 1,398 bytes.
- Original files, with rows left: parts of TESScriptFunctions 186.

**45. The console and scripts.** What the console prints and changes of scripts: stacks, objects, properties, variables, aliases and what they wait for; starting a function from a line.
- Proof: C1: the printed lines, with the machine of `f4-script` and the game's own in the same state.
- Longest: `PrintPapyrusObject<>` 1,977 bytes, `PrintPapyrusObject<>` 1,949 bytes, `PrintPapyrusObject<>` 1,834 bytes.
- Original files, with rows left: parts of TESScriptFunctions_Console 43.

**46. The console and the game's data.** Help and search, and what it prints and changes of quests, scenes, topics, forms, people, items and references; batch files.
- Proof: C1: the printed lines for forms of the owner.
- Longest: `Script::UpdateGodraySettings` 4,263 bytes, `Script::HelpFunction` 2,200 bytes, `Script::GetActorValueInfoFunction` 1,050 bytes.
- Original files, with rows left: parts of TESScriptFunctions_Console 168.

**47. The console and the picture.** Show, hide, toggle and tune: lights, shadows, water, trees, effects, collision, paths, menus, free camera, speed of time, statistics. Many only developers need: see section 3.
- Proof: C1: the setting that a command changes. Looks: D.
- Longest: `Script::UpdateFlexSettings` 3,686 bytes, `Script::UpdateHBAOSettings` 2,935 bytes, `Script::ReloadShaders` 2,405 bytes.
- Original files, with rows left: parts of TESScriptFunctions_Console 262.

**48. The language of the console.** Reads a line: names, arguments by type, references, expressions, variables. Records with scripts of the old kind do not occur in the owner's plugins; the console uses the same reader.
- Proof: C1, a good case: compile the same lines in both, and compare the bytes and the errors.
- 17 functions stand alone, such as `CExpression::GetNextToken` 0x1404c4d40, `CExpression::InfixToPostfix` 0x1404c4a30, `ScriptLocals::GetVariable` 0x1404e0fd0, `ScriptLocals::SetActionFlag` 0x1404e07a0, `ScriptLocals::SetVariable` 0x1404e0f40.
- Longest: `ScriptCompiler::StandardCompile` 12,388 bytes, `ScriptCompiler::CompileLine` 3,000 bytes, `CExpression::Eval` 2,984 bytes.
- Original files, with rows left: TESScript 57; TESScriptCompiler 34; TESScriptRunManager 9; Expression 6; FOScriptFunctions 4; TESScriptVariable 3.

**49. Statistics.** Numbers that the Pip-Boy shows, with names, categories and events; the date of the game.
- Proof: C1: date after hours and days, also over leap years; statistics after the same events.
- 8 functions stand alone, such as `Date::CalculateFullDate` 0x1401ce920, `MiscStatManager::SetVal` 0x1401e11e0, `Date::Date` 0x1401ce310, `MiscStatManager::QueryStat` 0x1401e1440, `MiscStatManager::GetValue` 0x1401e1600.
- Longest: `TESTrackedEvents::InstallStats` 3,010 bytes, `AddStatPriv` 451 bytes, `MiscStatManager::Increment` 184 bytes.
- Original files, with rows left: MiscStats 14; Date 11; TESTrackedStats 1.


### J. Kept here by the linker

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 50 | **Queues for files** (`resource-copies`) | 128 | 156 | 32 | None | `2-map-rest`, slice for `bsresource` |
| 51 | **Copies of libraries** (`library-copies`) | 209 | 568 | 47 | None | `2-map-havok`, `2-map-engine` |

**50. Queues for files.** Members of the resource system that the compiler made for models, textures, lips and sounds: queues, caches, handles. Our files are loaded by `f4-platform` and a cache of `f4-scene`.
- Proof: None of its own: close them with the slice for loading in the map of the rest (`bsresource`).
- 33 functions stand alone, such as `BSBTreeFile::PGFSEDL<>::BalancedInsert` 0x140367d80, `BSBTreeFile::PageBasics<>::TryOverflowLeft` 0x1403719a0, `BSBTreeFile::PageBasics<>::TryOverflowRight` 0x140371c60, `BSBTreeFile::BPTree<>::CursorNext` 0x140369ab0, `BSBTreeFile::PageBasics<>::InsertSplit` 0x14036b4c0.
- Longest: `BSResource::Streamer<>::Reschedule` 997 bytes, `BSResource::Streamer<>::Reschedule` 993 bytes, `BSResource::Streamer<>::Reschedule` 987 bytes.
- Original files, with rows left: BGSCombinedCellGeometryDB 69; BGSGrassManager 33; LipSynchAnim 25; BGSArtObject 9; TESObjectREFR_Events 7; BGSModelMaterialSwap 2; BipedAnim 2; BGSStaticCollection 1; BGSFormStreamer 1; TESQuestStage 1; parts of TESScriptFunctions_Console 4, TESObjectCELL 1, TESObjectREFR 1.

**51. Copies of libraries.** Members of containers, shapes of Havok, Microsoft's library and the scene graph that no rule could prove: each either has numbers of its own, or belongs to a function of the caller.
- Proof: With the slice that uses them, or with the maps of Havok and of the engine.
- 57 functions stand alone, such as `hknpConvexShape::getSupportingVertex` 0x1401a2d90, `DirectX::XMMatrixInverse` 0x140189a20, `bhkPickData::bhkPickData` 0x140426080, `BSStringT<>::operator+=` 0x14054c2f0, `BSStringT<>::operator+=` 0x14054c480.
- Longest: `hknpCastShapeFuncs::castShapeConvex` 3,003 bytes, `unwrapLodShapeShapeCastFunc<>` 894 bytes, `unwrapScaledConvexShapeShapeCastFunc<>` 829 bytes.
- Original files, with rows left: BGSDecalManager 22; BGSCombinedCellGeometryDB 18; GlobalFunc 16; LocalMap 14; BGSInteractionUtils 13; BGSStaticCollection 11; BipedAnim 10; TESObjectCELL_Reference 10; TESLand 8; TESIdleManager 8; BGSInstanceNamingRules 7; BGSTerminal 7; BGSLocation 7; BGSScene 7; BGSDestructibleObjectForm 6; BGSAttachTechniques 6; BGSKeywordFunc 6; VatsEffectControl 6; BGSInventoryList 5; TESForm 4; BGSConstructFormsInAllFilesMap 4; BGSDynamicPersistenceManager 4; LipSynchAnim 4; TESEffectShader 4; BGSLargeRefData 4; BGSLoadedReferenceCollection 4; BGSPerk 4; BGSMod_Container 3; BGSModelMaterialSwap 3; BGSSoundTagComponent 3; BGSOpenCloseForm 3; TESProduceForm 3; BGSAnimAudioStateManager 3; BGSDecalNode 3; BGSGrassManager 3; BGSObjectVisibilityManager 3; BGSPrimitive 3; BGSAudioEffectChain 3; BGSCompoundSoundDef 3; BGSAddonNode 3; TESImageSpaceModifier 3; TESObjectREFR_Events 3; BGSCameraShot 3; BGSMusicPaletteTrack 3; BGSMusicType 3; parts of Workshop 71, TESScriptFunctions_Console 53, TESObjectREFR 22, TESQuest 22, TESObjectCELL 21, TESNPC 15, TESConditionFunctions 7, TESObjectWEAP 4, TESScriptFunctions 1; and others.


## Records

- **Marked** with `cargo xtask mark -`, from lists with 7,478 rows at first: `dropped` with its reason, `generated`, and `merged <address> <copies>...` for 244 functions. Ten rows were opened again, and seven of them merged into open ones. The ledger has the result, row by row.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`.
- **Tools**, on the branch `claude/2-map-forms` of the private repository, in `tools/reading/`. All run in less than a minute: `names.py` (real name, object file and line of each function), `codedb.py` (all machine code, 423,374 functions), `reach.py` (what is reached), `rules.py` (the rules; it takes any ledger), `brief.py` (a function in one paragraph, and samples), `slices.py` with `plan_forms.py` (measures a cut into slices). They need `capstone`.

## Not tested, and open

- No function of the executable was called. Which functions stand alone follows from their code.
- The numbers "real" and "left" follow from rules, not from reading. About 1,100 rows were read for the samples, and few others.
- Section 2 lists candidates. Nobody has compared them line by line with ours.
- Calls through tables of virtual functions are missing from "calls" and "is called by". Much of forms and references is called that way.
- The sizes of slices are estimates. The large files were cut by names.

Questions for whoever plans:

1. **Which commands of the console should stay?** Slices 42 to 47 are about 1,300 rows. The owner could name what players and mods use, and the rest is `dropped`.
2. **Who owns loading in the background?** Slices 13, 16 and 50 each have queues of their own in the original. One design should come first.
3. **Records that the owner's plugins do not have** (shouts, words of power, soul gems, old scripts): are they to be read for mods?

## Slices that should follow

`after-reading`, `ref-events` and `conditions-people` first: most others need them. Then the briefs that exist already for cells, places, quests, talk, settlements and crafting, with the rows from here.

## Appendix: rows of the large files

Rows that are left, by slice, without the leading `0x14`. Whole addresses where they begin otherwise.


### `TESObjectREFR`

- **8 ref-inventory** (151): 03ed0f0 03f0390 03f0400 03f5de0 03f9380 03f9750 03f9830 03fa2b0 03fa580 03fa8d0 03fa9c0 03faaa0 03fac60 03fadc0 03faf50 03faf60 03faf70 03fb100 03fb380 03fb3f0 03fb430 03fb460 03fb480 03fb4e0 03fb5f0 03fb640 03fb6f0 03fb8b0 03fb990 03fb9f0 03fbb00 03fc730 03fc750 03fc990 03fc9f0 03fca00 03fcb00 03fcbb0 03fcc20 03fd140 03fd150 03fd5a0 03fd7c0 03fdac0 03fdb80 03fdc80 03fded0 03fdef0 03fdf20 03fdf40 03fdf70 03fdfc0 03fe040 03fe0e0 03fe140 03fe2f0 03fe3f0 03fe4f0 03fe540 03fe5f0 03fe600 03fe6b0 03fe6d0 03fe8d0 03ff2d0 03ff5c0 03ff8a0 03ffbd0 03ffea0 0400050 0400080 04002c0 0400370 0400470 0400590 0400c00 0400fb0 0401050 04010b0 0401180 04011f0 0401210 04012a0 0401b90 0409f20 040a190 040a370 040a430 040cf00 040e690 040ecd0 0411c00 041c830 041e040 041e0f0 041e1a0 041e260 041e2f0 041e3a0 041e450 041e520 041e660 041e7e0 041e950 041eae0 041ec10 041ecb0 041edc0 041ee60 041efe0 041f080 041f160 041f340 041f5b0 041f920 041fa30 041fb30 041fbd0 041fc80 041fd20 041fdc0 04204e0 0421390 0421500 0421760 0421870 0421930 0421a10 0421d80 0424370 04279d0 0427d40 0427e30 04284d0 04287b0 0428930 04289e0 0428ae0 04298a0 042a050 042ab00 042ab80 042ac00 042ba40 042bb80 042bba0 042bbe0 042bc00 042bd80 042efa0 042f280
- **9 ref-save** (24): 03ef360 03ef430 03ef5b0 03ef8a0 03ef9b0 03eff60 03f04f0 03f05d0 03f0cd0 03f2060 03f2e80 03f2f60 03f33f0 03f3770 03f3790 03f7790 03fa4a0 03fb740 0405b90 040b4b0 040eed0 0413180 0427e60 042e620
- **10 ref-place** (104): 03eb220 03eb410 03eb770 03eb950 03ebd10 03ebdb0 03ec0c0 03ed8e0 03ed9e0 03edab0 03edd80 03ee070 03ee090 03ee210 03f2c70 03f3570 03f38d0 03f3900 03f3cb0 03f3cf0 03f4a10 03f4a50 03f4c60 03f4c90 03f4cc0 03f4ce0 03f4d40 03f4d70 03f4da0 03f4db0 03f4dc0 03f4df0 03f4e00 03f4ee0 03f5060 03f5240 03f5360 03f5e90 03f6b80 03f7410 03f7520 03f8540 03f85b0 03f8760 03f8790 03f87c0 03f88e0 0401940 0401df0 0402360 04070d0 0408390 04083b0 04083d0 0408700 0408790 0408850 04088a0 04088f0 04089d0 0408ab0 0408bd0 0408de0 040b510 040b5b0 040bc80 040bcb0 040bd40 040bd70 040be70 040bf00 040bf90 040c060 040c190 040c270 040c4c0 040d170 040da90 040e0b0 040ec60 040ee00 040ef00 040eff0 040f080 040f1d0 040f290 040f2d0 040f310 040f560 040f5b0 040f620 040f6f0 040f7e0 040f910 040f940 040f9c0 0410b80 0410d00 0411410 04115c0 0411810 0412510 0427950 042b9c0
- **11 ref-model** (165): 03eb360 03ebd00 03edd20 03edee0 03edf10 03f3420 03f39f0 03f3a90 03f3ff0 03f4050 03f4070 03f40e0 03f4160 03f41d0 03f4250 03f4d10 03f4d20 03f59c0 03f5b20 03f5bf0 03f5fa0 03f62f0 03f6440 03f6520 03f6640 03f67c0 03f6880 03f68b0 03f6940 03f6960 03f6c70 03f6ce0 03f6d20 03f73a0 03f73d0 03f8390 03f8b20 03f8b40 03f8b90 03f8c40 03f8d10 03f8d60 03f8de0 03f8eb0 03f9030 03fecb0 03ff2b0 0400450 0400460 04011c0 04011e0 0401550 0401640 0401810 0401970 0402520 0402680 0402cb0 0402d50 04032a0 04033c0 0403470 0404320 0404410 04044f0 0404600 0404710 0404b30 0405810 0405a70 0405c50 0405c60 0405e50 0405ea0 0405ec0 0405ee0 04064a0 0406b50 04076a0 0407d80 04081d0 0408270 0408360 0408430 0408550 0408580 0408660 0409470 0409480 04095a0 04097b0 0409880 04098c0 04098d0 04098e0 0409990 04099d0 0409a20 0409a60 0409b10 0409b40 0409cf0 040a4c0 040a860 040b230 040c4f0 040e9e0 040ee40 0410430 04106d0 0410740 0410980 04109b0 0410af0 0410bc0 04114c0 0411610 04116d0 04116f0 0411730 0411890 0412130 0412240 0412770 0412cb0 04153f0 0415660 0415770 04159b0 0415bd0 04163c0 04185f0 041dba0 041dd70 041de40 0422ed0 0422fc0 0423250 0423330 04234b0 0423580 0423650 04238b0 0423b20 0423cf0 0423db0 0423e80 0423f60 04241e0 04255e0 04256f0 04271f0 0428090 042a600 042ad90 042b040 042b0a0 042b270 042b280 042b9e0 042bb60 042ccb0 042d1b0 042f2b0 2b69a10
- **12 ref-actions** (218): 03edba0 03edf30 03ee040 03ee420 03ee470 03ee9f0 03eebb0 03ef150 03ef240 03ef280 03ef2d0 03ef2e0 03f2800 03f3850 03f3890 03f3ae0 03f3b30 03f3b80 03f3bc0 03f3c90 03f4a80 03f4b40 03f4c10 03f51d0 03f53d0 03f5910 03f5d50 03f5d70 03f5f00 03f5f30 03f6710 03f6b30 03f6d40 03f6db0 03f6e00 03f6e40 03f7040 03f70e0 03f71a0 03f7280 03f72a0 03f7380 03f7400 03f74a0 03f74d0 03f7650 03f7830 03f7890 03f7930 03f7960 03f7980 03f79a0 03f7a40 03f7a80 03f7b20 03f81c0 03f81f0 03f8220 03f8480 03f84e0 03f8980 03f9150 03f9170 03f91b0 03f9230 03f92b0 03f9360 03fb0e0 03fb0f0 03fb1a0 03fb720 03fda00 03fdc40 04005a0 0400640 04006e0 04007a0 0400830 04008e0 04009d0 0400aa0 0400bc0 0401320 0401f90 04020f0 0402270 0402290 0402350 04023f0 0403340 0405c30 0407d60 04082e0 0408d20 04090b0 0409ab0 0409ce0 040b440 040b730 040b760 040baa0 040bb30 040bbf0 040bc60 040c5f0 040c6d0 040c750 040ee80 040eec0 040f230 040f520 0410140 04106a0 04108a0 0410c50 0410c60 0410c80 0410fc0 04120b0 04122e0 0412400 0412d00 0412fe0 0413120 04150e0 0415390 0415510 0415890 0415a30 0415c60 0415e80 0416090 0416140 0416590 0416710 04167b0 0416810 0416a70 0416b50 0416d10 0417000 0417320 0417af0 0417ff0 0418060 0418140 0418290 0418490 04186c0 0418db0 0418f70 0419010 04190b0 04191e0 0419310 0419760 0419810 0419920 0419be0 0419cb0 0419dc0 041a500 041b2f0 041b710 041b930 041bb20 041bc10 041bd90 041be80 041c010 041c120 041c1e0 041c2b0 041c3a0 041ff00 0422180 04228a0 0425ef0 0428100 04281f0 0428e80 0429060 04292c0 0429ba0 042a0b0 042a6f0 042aac0 042ada0 042b030 042b2a0 042b2b0 042b370 042b390 042b4d0 042b5a0 042b6b0 042ba10 042ba20 042bb20 042bb30 042bb40 042bb50 042be50 042be60 042cc00 042ce50 042d1e0 042e5d0 042e820 042e840 042ed60 042ee10 042ef20 042ef90 042f130 042f2c0 042f2d0 042f750
- **50 resource-copies** (1): 0427400
- **51 library-copies** (22): 041a300 041a410 041c6f0 041c980 041cb90 041d3f0 041d460 041d550 041d660 041d820 04246e0 0424750 0426080 04269d0 0426b10 042a760 042e3f0 042e5f0 042e700 042f620 042f980 042fca0

### `TESObjectCELL`

- **13 cells** (107): 03ac500 03add10 03add60 03ae440 03ae580 03ae720 03ae7b0 03ae840 03ae860 03aef00 03af4b0 03af540 03af760 03b1af0 03b2140 03b3110 03b32c0 03b32d0 03b3820 03b3890 03b38d0 03b39a0 03b3b70 03b42e0 03b4610 03b4680 03b5480 03b5b00 03b6300 03b6420 03b6850 03b6cb0 03b7b30 03b85e0 03b8620 03b8800 03b88d0 03b8fb0 03b95f0 03b99d0 03b9f60 03ba0d0 03ba3c0 03ba850 03bb660 03bb8f0 03bb970 03bbb30 03bc4e0 03bd030 03bd140 03bd5f0 03bd6a0 03bd910 03bdd10 03be460 03be470 03be530 03be5f0 03be700 03be790 03be920 03bf7f0 03bfe60 03c0990 03c0a00 03c0ae0 03c0d10 03c0dd0 03c2010 03c20f0 03c2110 03c2150 03c2170 03c21b0 03c21f0 03c2210 03c2290 03c2310 03c2da0 03c2f70 03c2fc0 03c31d0 03c32d0 03c33d0 03c39b0 03c3ed0 03c4720 03c47c0 03c47f0 03c4ce0 03c5280 03c5670 03c5840 03c7ae0 03c7e30 03c80b0 03c8230 03c95c0 03cee80 03cf570 03cf660 03cff60 03d0810 03d3970 03d6d10 2b69460
- **14 cell-facts** (107): 03af3f0 03af440 03af4d0 03af7b0 03af860 03af8e0 03af940 03afa20 03b00d0 03b01c0 03b0270 03b02e0 03b0640 03b0660 03b0b00 03b0b40 03b0b70 03b0bb0 03b0be0 03b0c50 03b0cc0 03b0d30 03b0da0 03b0de0 03b0e10 03b0e80 03b0ef0 03b1040 03b1060 03b1080 03b10b0 03b10d0 03b10f0 03b1120 03b1160 03b11a0 03b14b0 03b1530 03b3220 03b3290 03b32a0 03b33d0 03b3400 03b3420 03b4aa0 03b4b60 03b4bb0 03b4c90 03b4d40 03b4d90 03b50f0 03b5240 03b5260 03b5280 03b5300 03b5390 03b53d0 03b5540 03b5560 03b5590 03b55c0 03b55f0 03b5690 03b56f0 03b5740 03b58e0 03b6930 03b6a10 03b6c80 03b81d0 03b8680 03b8990 03b8b50 03b8b80 03b8dc0 03b8e00 03b9210 03b93a0 03b9cb0 03baab0 03bac30 03badd0 03bafb0 03bb0b0 03bba00 03bba90 03bc8e0 03bc9d0 03bce30 03bd270 03bd370 03bd4b0 03bd5e0 03bfbc0 03bfc70 03bfdd0 03c0960 03c0ef0 03c10f0 03c13f0 03c19d0 03c1b20 03c2c10 03c3010 03d6950 03d6c50 03daf20
- **15 cell-scene** (150): 03ac350 03ac3c0 03ac480 03ac5d0 03ac9c0 03acae0 03acd40 03ad0d0 03ae880 03af060 03afb80 03b15f0 03b1690 03b16a0 03b1730 03b1930 03b1a00 03b1e80 03b30f0 03b34c0 03b3590 03b3600 03b3870 03b3c20 03b46b0 03b4830 03b49a0 03b49c0 03b4a50 03b5230 03b5270 03b5660 03b5780 03b5990 03b6160 03b6400 03b7b20 03b8210 03b8330 03b8440 03b8510 03b8bb0 03b8d40 03b8e10 03b8ee0 03b9530 03b98c0 03b9e00 03bb610 03bb640 03bc430 03bced0 03bcee0 03bcf00 03bcf20 03bcf70 03bcfc0 03be750 03bea10 03bef30 03bf170 03bf430 03bf440 03bfd20 03c0770 03c1ff0 03c2470 03c2730 03c2980 03c29c0 03c2a00 03c2b40 03c2c40 03c2d00 03c2d20 03c2d60 03c3070 03c30b0 03c3160 03c4120 03c4460 03c5080 03c51b0 03c55d0 03c5a20 03c78f0 03c79e0 03c7b90 03c7be0 03c7d00 03c7da0 03c8140 03c8330 03c84b0 03c8550 03c8600 03c8650 03c86f0 03c8920 03c8a90 03c8c20 03c8e70 03c92a0 03c93b0 03c9730 03c9b10 03c9db0 03c9fb0 03ca1d0 03ca2c0 03ca6b0 03ca960 03cae20 03cc300 03cc3e0 03cc480 03cc5c0 03cca00 03cda80 03ce6b0 03ce800 03ce8d0 03ce980 03ceab0 03ceb50 03ced20 03cefd0 03cf060 03cf160 03cf750 03cf810 03cfa30 03cfb70 03cfcb0 03cfd50 03d0db0 03d0ee0 03d20c0 03d2190 03d5980 03d6de0 03d7330 03d75f0 03d78e0 03d7990 03dbac0 03de740 29cc330 29cc6c0 2b692e0
- **50 resource-copies** (1): 03d5f70
- **51 library-copies** (21): 03cdf00 03ce530 03cf4e0 03d0890 03d25c0 03d35c0 03d44d0 03d45f0 03d4730 03d48b0 03d4c50 03d5120 03d52c0 03d5390 03d9870 03d9ca0 03ddd80 03de4c0 03de9e0 03def60 03df2a0

### `Workshop`

- **34 settlement** (179): 01ee3e0 01ee5a0 01ee670 01ee770 01ee7d0 01ee810 01ee850 01ee890 01ee8d0 01ee910 01ee950 01ee9d0 01eea40 01eeab0 01eeb10 01eeb70 01eebd0 01eec30 01ef130 01f2f60 01f3000 01f30f0 01f3180 01f3ca0 01f3fb0 01f3fe0 01f4010 01f4040 01f4070 01f40a0 01f4250 01f47c0 01f4960 01f5610 01f56c0 01f5820 01f5c70 01f5cf0 01f5d40 01f6170 01f6490 01f6510 01f6540 01f6890 01f69c0 01f6e20 01f7440 01f77d0 01f7840 01f7950 01f79f0 01f7a90 01f7bf0 01f7d20 01f7d70 01f7dc0 01f7e50 01f7ef0 01f8020 01f8300 01f8350 01f84f0 01f8550 01f8c20 01fb7d0 01fb870 01fbf00 01fc140 01fc230 01fc2e0 01fc320 01fc360 01fff50 01fffc0 0200030 0200080 02003e0 02009a0 0200a90 0200b50 0200d30 0200e50 0200f50 0201090 02010c0 0201150 02011b0 0201210 0201250 0201290 02013c0 0201570 0201610 0201930 0201a60 0201b10 02038f0 0203c80 0204d90 0205040 02050f0 0205250 0206c80 0207a20 0208430 0208b30 0208c20 0208cc0 020d930 020da30 020e320 020e390 020f9b0 02101a0 0210240 0210d50 0211870 0214e10 0218320 0218740 0219120 021b010 021f130 0223970 0223ad0 0223ba0 0223ce0 0225a90 0225b60 0225f70 0226860 0226970 0227300 0227430 0227500 02276a0 0227770 0227a60 0228490 022ae40 022af40 0236490 023a900 023c8e0 023cac0 023cb70 023cc30 023d2f0 023f150 023fc00 02401c0 0241670 0241910 02419b0 0242040 0242160 0242290 0242360 0243690 0244150 02443d0 0244aa0 0244dc0 0244f90 0245490 024a7f0 024b620 024cf40 024ea10 29b97c0 29b97d0 29b9ac0 29b9c30 29bc360 29bc390 29bc3a0 29bc3b0 29bc3e0 29bc480
- **35 workshop-store** (116): 01ee170 01ee6f0 01eed60 01ef1d0 01ef200 01f2d20 01f2e80 01f3dd0 01f3e30 01f3e60 01f3e90 01f3ec0 01f3ef0 01f3f50 01f40d0 01f4100 01f4130 01f4160 01f4190 01f41c0 01f41f0 01f4220 01f44d0 01f45f0 01f4780 01f4a60 01f4bd0 01f4d50 01f5330 01f53c0 01f54f0 01f5540 01f58e0 01f5900 01f5a40 01f5b80 01f5ba0 01f5be0 01f65f0 01f6720 01f8940 01f89e0 01f8a70 01f8b50 01f8cd0 01f8dc0 01f9060 01f9090 01fb000 01fb730 0204070 0206e10 0206fa0 0207b10 0207eb0 02084c0 020a3a0 020b0a0 020b410 020b490 020b4b0 020b4f0 020b530 020b580 020cce0 020e150 020e1f0 020e260 0210160 02122e0 0212650 02126e0 0212fb0 02130f0 0213170 0213350 0213720 02139a0 0217620 0217bf0 0217d30 021af60 0222660 0222910 02231e0 0223f10 0224790 0224820 0225990 02280c0 02293a0 0229450 0229510 0229630 02296d0 02297d0 02298f0 0229980 0229e40 022b8b0 02365f0 0236640 02366d0 02367f0 023cd40 023d050 0247bd0 0247f00 0247f40 0247f60 0247fe0 0248020 02480d0 024d650 29b9ad0 2b60a20
- **36 workshop-look** (111): 01eec50 01eecf0 01f2ce0 01f2e00 01f2ee0 01f2f30 01f3100 01f3b70 01f3be0 01f49d0 01f4c00 01f4dd0 01f5770 01f5800 01f5860 01f6290 01f6570 01f9300 01fb040 01fb0f0 01fb180 01fc4e0 01fc910 01fe3e0 01fe710 01fec90 01fee00 01ff360 01ff400 01ff510 0204390 0204400 02054b0 0205540 0205610 02058d0 02077d0 0209520 02098c0 0209c20 020b690 020b6c0 020cc70 020d7f0 020e4d0 020eaa0 020fb20 02100f0 02107a0 0213240 0214030 0214120 0215210 02152a0 0216e90 0217150 0217400 021ab90 021af80 0221670 0224130 02316e0 0231f10 0232700 0232f90 0233880 0235ba0 0235e80 0235ee0 0236160 0236a60 0236b90 0236ca0 0237840 0237b50 0237c20 0237d40 023acf0 023c9f0 023de20 023de60 023dea0 023e250 023e290 023e2f0 023e340 023e390 023e3f0 023e440 023e480 023e510 023e560 023e5a0 0240360 0243780 0243fc0 0244c30 0244ce0 024c9c0 0251230 0251290 02512e0 0251390 0251440 02515c0 02519d0 0251c50 0253f00 02546d0 0254790 29bc3f0
- **37 workshop-move** (219): 01eef60 01eef80 01ef270 01ef280 01ef2d0 01ef4e0 01f2c20 01f3b50 01f3c00 01f3e00 01f3f20 01f3f80 01f4e50 01f6580 01f65e0 01f8830 01fb210 01fb390 01fc400 01fc580 01fc6f0 01fc7d0 01fcdd0 01fce50 01fe530 01fe920 01ff200 01ff750 01ff910 01ffdb0 02001f0 0200590 02008c0 0202050 0202360 02024d0 0202550 02027b0 02029c0 0202b50 0202d30 0202e30 0202fc0 02030e0 0203400 02034a0 0203630 0203ec0 0203f90 0203fe0 02040e0 0204610 0204b30 0204c10 0204f70 02071b0 0207a30 020a7b0 020a7d0 020aae0 020b290 020b310 020b370 020b3d0 020b6e0 020b9e0 020cda0 020d990 020e5d0 020e870 020eb00 020eb30 020ecf0 020efd0 020f640 020f8a0 020fc00 02103f0 0210480 0210680 0210840 0210950 0210b60 0210c50 02118e0 0211bf0 0211cf0 0211ef0 0212850 0212a90 0212e10 0212f10 02138c0 0213e10 0213ee0 0214220 02142b0 0214fa0 0215050 0216b10 0216b80 0216f00 02172b0 02175a0 0217720 0217df0 0218210 0218fd0 02195a0 0219cf0 0219d00 021a970 021aaa0 021b0a0 021b150 021b2a0 021b3e0 021b620 021b6a0 021b750 021b820 021ba50 021bb50 021bde0 021c060 021c1e0 021c9c0 021ce00 021d200 021d440 021d520 021d600 021d6e0 021d8b0 021dc10 021ed80 021f2b0 0221c10 0221e20 0221fc0 0222380 02226e0 0222830 0222a90 0222b30 0222d20 0223000 02230e0 02235a0 0224d00 0224e50 0224fd0 02250a0 02252f0 02253e0 02254e0 0225810 02258a0 0225900 0226a40 0226b60 0226c20 0226cb0 0226df0 0226f00 0226fc0 0227110 0227b40 0227be0 0227ca0 0227de0 0227f40 0227fb0 022b290 022b520 022b600 022b970 022bfd0 022e3b0 0236410 0236510 023a820 023df80 0241160 024b8a0 024eba0 024eca0 024ef70 024f080 024f5d0 024f6d0 024f800 024f9a0 024faa0 024fd70 024fe80 024ff70 024ff80 024ff90 024ffa0 024ffc0 024ffe0 024fff0 0250000 0250010 0250020 29b9530 29b9660 29b9670 29b96b0 29b9740 29b9900 29b9ba0 29bc370 29bc380 29bc3c0 29bc3d0 2b5ee00 2b609c0
- **51 library-copies** (71): 01f93a0 01f93b0 01f93c0 01f93d0 01f9d40 01f9d60 01f9d80 01f9da0 01f9dc0 01f9de0 01f9e00 01f9e20 01fa3c0 01fa430 021ee30 021ef30 021f030 021f080 021f4c0 021f580 021f650 021f9b0 0221570 02219c0 0221a40 0221ad0 0228800 022a640 022e1e0 022e370 022e550 022e910 022ea90 022ec10 022f210 022f390 022fcb0 0230790 0230a60 0230d90 0231060 0231360 02319f0 0231c80 0232190 0232440 02329b0 0232c70 0233250 0233540 0239720 0239840 0239b10 0239ef0 0240330 0243ab0 0243b90 0250090 02501d0 0250370 02518d0 0252d80 0252e40 0254200 0254290 02542e0 02542f0 0254400 0254410 0254420 0254780

### `TESQuest`

- **19 quests** (102): 05d4100 05d4130 05d4190 05d41c0 05d4a70 05d4b30 05d5760 05d5770 05d57f0 05d5cc0 05d5cd0 05d5d30 05d5e60 05d5f30 05d5fc0 05d6060 05d6110 05d61a0 05d6230 05d6400 05d65c0 05d6600 05d6690 05d6780 05d67d0 05d69b0 05d6aa0 05d6ac0 05d6dc0 05d6e90 05d6ef0 05d6fa0 05d70c0 05d71e0 05d7370 05d7420 05d76d0 05d76e0 05d7af0 05d7b20 05d7e40 05d7e60 05d7e90 05d7ec0 05d7f80 05d8020 05d8480 05d8f80 05d9090 05d9420 05d9430 05d94d0 05d9520 05d9620 05d9650 05d96c0 05d97a0 05d9b50 05da060 05dd5a0 05dd5f0 05dd640 05dd970 05ddde0 05de200 05de450 05de630 05dffa0 05e0740 05e07d0 05e2d30 05e2f30 05e2fd0 05e32d0 05e3930 05e3a70 05e3b80 05e3cd0 05e3f70 05e4390 05e4930 05ee570 05efde0 05f01c0 05f02a0 05f0440 05f0450 05f0680 05f0740 05f08a0 05f0bd0 05f39c0 05f3dd0 05f3ea0 05f3ec0 05f3ef0 05f40b0 05f5630 05f58e0 05f7160 05f71d0 05f7c10
- **20 aliases** (131): 05d4500 05d6490 05d6510 05d6b10 05d6d10 05d7a20 05d7b40 05d7b70 05d7d30 05d7db0 05d9880 05d98e0 05d9930 05d9980 05d9ab0 05da140 05daa60 05dadd0 05daf40 05dafe0 05db0b0 05db200 05db3c0 05db480 05db540 05db5b0 05db690 05db770 05db890 05dbba0 05dbc10 05dbcf0 05dbd90 05dbe80 05dbf30 05dc1e0 05dca50 05dce70 05dcf60 05dcfd0 05dd0a0 05dd160 05dd1d0 05dd290 05dd3f0 05dd490 05dd6f0 05dd770 05dd7e0 05dd850 05ddba0 05de950 05df6f0 05df8a0 05dfa80 05dfbe0 05dfd10 05dfe60 05dffc0 05e0280 05e0950 05e2ab0 05e2af0 05e2ba0 05e2c50 05e3070 05e36d0 05e3780 05e3890 05e57e0 05e59a0 05e7150 05e77c0 05e7880 05e7940 05e7ca0 05e7d90 05e7eb0 05e7fa0 05e8080 05e8140 05e81e0 05e8320 05e83e0 05e8be0 05e8d10 05e8e30 05e8ef0 05e8fc0 05e9120 05e9220 05e9440 05e9650 05e9750 05e98a0 05e99e0 05e9c20 05ea3c0 05ea560 05ea620 05ea740 05ea860 05ea9a0 05eaaa0 05eae60 05eaf20 05eafe0 05eb0c0 05eb320 05eca90 05ecbe0 05ecd30 05ecf10 05ee2e0 05f1a20 05f1b00 05f2130 05f3070 05f3840 05f4950 05f49d0 05f5410 05f5770 05f58c0 05f5960 05f5d90 05f81a0 05f8580 29d7130 29d7260 29d7310
- **51 library-copies** (22): 05e5790 05e58d0 05e7280 05e75b0 05e76a0 05e8590 05e8670 05e8a00 05e8af0 05e9d10 05e9fe0 05ea0e0 05ea1a0 05ea260 05ebd30 05ec3a0 05eea10 05eeb20 05f28a0 05f42c0 05f4480 05f4640

### `TESNPC`

- **1 after-reading** (3): 05b76b0 05cfe10 05d0180
- **24 people** (99): 05ae620 05ae730 05ae800 05b2a10 05b2a20 05b2a90 05b2ac0 05b2ad0 05b2b60 05b2c00 05b2c10 05b2ca0 05b2d40 05b2e00 05b2e90 05b2fa0 05b3000 05b3240 05b3270 05b37d0 05b3830 05b3890 05b38f0 05b3950 05b3970 05b3990 05b3ac0 05b3b20 05b3b80 05b3c40 05b3d00 05b3da0 05b3e30 05b3f00 05b4000 05b40b0 05b4ec0 05b4ee0 05b4f00 05b4f30 05b6050 05b6f40 05b6fe0 05b74a0 05b75e0 05b8d30 05b8d90 05b91a0 05ba130 05ba140 05ba160 05ba6f0 05bad60 05badf0 05bb060 05bb160 05bb1b0 05bb310 05bb9c0 05bc9f0 05bd020 05bda10 05bda90 05bdac0 05c00e0 05c0690 05c07a0 05c17c0 05c1880 05c1fa0 05c21b0 05c24f0 05c2740 05c2980 05c2a80 05c2b50 05c2dd0 05c2e40 05c2ee0 05c3020 05c3260 05c33f0 05c3ea0 05c3f70 05cb600 05cb880 05cd410 05ce410 05cf4e0 05cfd70 05cfdb0 05cfe30 05d01e0 05d0200 05d02c0 05d03e0 05d24f0 05d3580 05d3640
- **25 faces-made** (103): 05ae640 05aea20 05b1810 05b1850 05b1900 05b1e50 05b2250 05b2380 05b26d0 05b2990 05b2d50 05b2ee0 05b36e0 05b3770 05b4270 05b43e0 05b4470 05b4500 05b46f0 05b4790 05b4890 05b4ad0 05b4da0 05b4e40 05b4f50 05b4fb0 05b5040 05b5140 05b52e0 05b5560 05b5730 05b57f0 05b58e0 05b5bb0 05b5cd0 05b5dc0 05b80d0 05b8af0 05b8d20 05b8f90 05b9050 05b93f0 05b97c0 05b98c0 05b9ae0 05b9b30 05b9e50 05ba1b0 05ba2e0 05ba4f0 05ba7a0 05bac40 05bac70 05bad50 05bdb50 05bdd00 05bde40 05bde80 05bdf80 05bfdb0 05c0110 05c0230 05c02e0 05c0390 05c0700 05c09b0 05c11b0 05c11c0 05c14b0 05c14c0 05c14d0 05c1550 05c1570 05c15f0 05c1610 05c1740 05c19f0 05c4710 05c4d10 05c4e80 05c61b0 05c63a0 05c6450 05c65b0 05c6650 05c67e0 05c6a90 05c6b60 05c6c20 05c70a0 05c7220 05c73b0 05c7700 05c7a40 05c8360 05c9200 05c9320 05cc760 05cc9f0 05cdcb0 05cdee0 05cea10 05d0880
- **51 library-copies** (15): 05c48d0 05c4b70 05c5420 05c54c0 05c5b40 05c5bd0 05c6cc0 05c6de0 05c9bc0 05caa30 05cbec0 05cc0f0 05cf910 05d3470 29d5e30

### `TESObjectWEAP`

- **1 after-reading** (3): 034c0b0 0359880 0359950
- **28 weapons** (41): 034a2c0 034a410 034a970 034a990 034a9b0 034a9d0 034aec0 034b0c0 034c250 034c3d0 034c600 034c620 034c6e0 034c870 034c8d0 034c910 034ca00 034caa0 034cab0 034ccc0 034cdd0 034ce10 034cee0 034cf40 034d040 034d070 034d0b0 034d470 034d490 034ddd0 034de00 034de90 034e010 0358dc0 0359760 03597c0 03597e0 0359800 0359960 03599b0 29c6770
- **29 part-numbers** (192): 034e890 034e8a0 034e8d0 034e8f0 034e960 034e980 034e990 034e9a0 034ea00 034eb20 034ec10 034ecc0 034ed20 034edd0 034ee30 034eee0 034ef40 034ef70 034efd0 034f010 034f050 034f060 034f070 034f160 034f200 034f240 034f2d0 034f2f0 034f380 034f3a0 034f430 034f450 034f4e0 034f500 034f590 034f5b0 034f640 034f710 034f7a0 034f7c0 034f850 034f870 034f900 034f920 034f940 034f960 034f9f0 034fa10 034faa0 034fac0 034fb50 034fb70 034fb90 034fbb0 034fc00 034fc20 034fc70 034fd00 034fd50 034fd70 034fdc0 034fde0 034fe30 034fe50 034fea0 034ffa0 034fff0 0350010 0350060 0350080 03500d0 03500f0 0350140 0350160 03501b0 0350240 0350290 03502b0 0350300 0350320 0350370 0350400 0350450 0350470 0350500 0350520 03505b0 03505d0 0350660 0350680 03506b0 0350770 03507d0 0350890 03508f0 03509b0 0350a10 0350ad0 0350b30 0350bf0 0350c50 0350d10 0350d70 0350e30 0350e90 0350f50 0350fb0 0351070 03510d0 0351190 03511f0 03512b0 0351310 03513d0 0351430 03514f0 0351550 0351610 0351670 0351730 0351790 0351850 03518b0 03518e0 0351980 03519e0 0351a30 0351a50 0351b10 0351b50 0351c10 0351c50 0351d10 0351d40 0351d60 0351d90 0351db0 0351de0 0351e00 0351e30 0351e50 0351e80 0351ea0 0351ed0 0351ef0 0351f20 0351f40 0351f70 0351f90 0351fc0 0351fe0 0352010 0352030 0352060 0352080 03520b0 03520d0 0352100 0352120 0352150 0352170 0352190 0352220 0352240 03522d0 03523a0 0352430 0352450 03524e0 0352500 0352590 03525b0 0352600 0352620 0352670 0352690 03526b0 03526d0 0352760 0357150 0357260 0357360 0357470 0357580 0357680 0357790 0357890 0357990 0357aa0 0359200 0359a00 0359ac0
- **30 parts** (57): 0347fc0 0348000 0348550 0349070 03492e0 03492f0 0349370 03493b0 03493c0 0349430 0349460 0349470 0349500 03495a0 03495b0 0349640 03496e0 03496f0 0349700 0349710 0349740 034a920 034c570 034e070 034e150 034e270 034e460 0352780 0352b60 03530f0 0353490 03537c0 03538e0 03539d0 0354300 03543d0 0355150 0355210 0355360 0355450 0355610 03558a0 03559b0 0355a60 0355b10 0355e40 0355ed0 0356380 03564d0 0357bb0 0358bf0 0358e80 0359520 0359720 0359dc0 0359f00 29ca390
- **51 library-copies** (4): 0354dc0 0356900 0358590 035af70

### `TESConditionFunctions`

- **40 conditions-people** (257): 04c7090 04c7160 04c7320 04c7e20 04c7ed0 04c7f60 04c8050 04c8490 04c8520 04c8630 04c8750 04c8800 04c88d0 04c88f0 04c8910 04c8930 04c8a30 04c8ac0 04c9020 04c9140 04c9200 04c92c0 04c93c0 04c94e0 04c9600 04c98e0 04c9ae0 04c9c20 04ca0b0 04ca190 04ca240 04ca300 04ca510 04ca600 04ca700 04caa60 04cab00 04cac00 04cac90 04cad70 04cb040 04cb2c0 04cb440 04cb4d0 04cb5d0 04cba90 04cbb20 04cbbc0 04cbd20 04cbf90 04cc030 04cc0c0 04cc190 04cc2c0 04cc390 04cc680 04cc6e0 04cc7b0 04cc8b0 04ccd70 04ccf50 04cd1b0 04cd320 04cd3a0 04cd4c0 04cd5e0 04cd6c0 04cd880 04cd8f0 04cd960 04cd9e0 04cdac0 04cdbc0 04cdc70 04cdd00 04cdd70 04cddf0 04cdf70 04cdfd0 04ce060 04ce1e0 04ce270 04ce3b0 04ce450 04ce460 04ce4e0 04ce8d0 04ce980 04ceeb0 04ceec0 04cefa0 04cf100 04cf1f0 04cf3b0 04cf520 04cf530 04cf660 04cf6f0 04cf7d0 04cf880 04cf8d0 04cf9f0 04cfb20 04cfb80 04cfbe0 04cfc10 04cfc40 04cfcc0 04cfd00 04cfd80 04cfe50 04cffa0 04cfff0 04d0220 04d03d0 04d0500 04d0650 04d06f0 04d0780 04d0810 04d0890 04d0900 04d0b50 04d0d10 04d0db0 04d0e30 04d0eb0 04d0f40 04d0fd0 04d1050 04d10d0 04d1190 04d1210 04d1290 04d1310 04d13b0 04d1440 04d14c0 04d1550 04d1560 04d15e0 04d1650 04d16c0 04d1750 04d19c0 04d1a40 04d2a30 04d2ba0 04d2d10 04d2dc0 04d2e70 04d3030 04d3130 04d3480 04d3850 04d39d0 04d3b50 04d3ea0 04d3fd0 04d4080 04d44d0 04d45d0 04d47a0 04d4860 04d4940 04d4a00 04d4b60 04d4c50 04d4d30 04d4e30 04d4ea0 04d4f20 04d4fc0 04d5120 04d52d0 04d53e0 04d5950 04d59d0 04d5a60 04d5ab0 04d5bd0 04d5c60 04d5cf0 04d6080 04d6180 04d6240 04d6300 04d63c0 04d6530 04d6580 04d65e0 04d6640 04d66a0 04d6780 04d6970 04d69c0 04d6a40 04d6bf0 04d6c70 04d6cf0 04d6d70 04d6eb0 04d7030 04d7140 04d7200 04d7390 04d73f0 04d7470 04d7570 04d75c0 04d76d0 04d77b0 04d7850 04d79d0 04d7b20 04d7ba0 04d7c20 04d7cf0 04d7d70 04d7df0 04d8040 04d80b0 04d8140 04d81c0 04d82c0 04d83f0 04d8420 04d86c0 04d8780 04d8db0 04d8fe0 04d9070 04d90c0 04d9150 04d9220 04d9390 04d9420 04d94b0 04d9540 04d9630 04d98f0 04d9cd0 04d9e00 04d9ea0 04d9f20 04da2a0 04da360 04dc570 04dc750 04ddf90 04ddfa0 04de2c0 04de3d0 04de5e0 04dec20 04dedc0 04dee70
- **41 conditions-world** (247): 04c6dc0 04c6e70 04c6f10 04c6ff0 04c7290 04c72a0 04c73b0 04c7480 04c75b0 04c7630 04c76c0 04c7770 04c7810 04c78b0 04c7960 04c7a10 04c7b80 04c7c20 04c7c90 04c7d10 04c7da0 04c8100 04c8170 04c82a0 04c83d0 04c85b0 04c8b50 04c8d40 04c8e30 04c8f20 04c9090 04c9680 04c9810 04c9890 04c9970 04c99e0 04c9a60 04c9cc0 04c9d70 04c9e20 04c9ea0 04c9f20 04c9fa0 04ca010 04ca3f0 04ca470 04ca5a0 04ca7a0 04ca840 04ca8e0 04ca9b0 04caba0 04cae60 04caf60 04cb0c0 04cb190 04cb230 04cb360 04cb3d0 04cb550 04cb940 04cbe10 04cbed0 04cc600 04cc830 04cc930 04cc9c0 04cce40 04ccec0 04ccfe0 04cd070 04cd130 04cd2b0 04cd420 04cd550 04cd750 04cd7c0 04cda50 04cdb70 04cdfb0 04cdfc0 04ce140 04ce320 04ce590 04ce640 04ce6f0 04ce760 04ce840 04cea30 04ceab0 04ceb30 04cebb0 04cec30 04cecb0 04ced30 04cedb0 04cee30 04cf050 04cf2e0 04cf480 04cf830 04cf920 04cf9c0 04cfa60 04cfac0 04cfde0 04cfed0 04cff00 04d0090 04d0150 04d0260 04d0450 04d0480 04d04a0 04d0560 04d05b0 04d09a0 04d0a90 04d0b40 04d0c90 04d1570 04d17e0 04d18a0 04d1940 04d1ac0 04d1b60 04d1be0 04d1c80 04d1d20 04d1da0 04d1e20 04d1eb0 04d1f30 04d1fb0 04d20a0 04d2150 04d2210 04d22c0 04d2330 04d24b0 04d2520 04d26a0 04d2740 04d27d0 04d2860 04d28e0 04d2980 04d2f00 04d2fa0 04d3210 04d32e0 04d33c0 04d3510 04d35a0 04d3650 04d36c0 04d3750 04d37c0 04d3910 04d3d20 04d3da0 04d3e20 04d41c0 04d4270 04d4320 04d43d0 04d46f0 04d4ac0 04d5600 04d5700 04d5b40 04d5d90 04d5ea0 04d5f40 04d5fe0 04d6480 04d64e0 04d67e0 04d6840 04d68a0 04d6920 04d6ad0 04d6b10 04d6b80 04d6de0 04d72b0 04d74f0 04d7a60 04d7e40 04d7f20 04d7fc0 04d8240 04d8350 04d83a0 04d8500 04d8540 04d8580 04d85d0 04d8620 04d8680 04d8800 04d8890 04d8970 04d8a40 04d8ac0 04d8b50 04d8c40 04d8cc0 04d8ea0 04d8f10 04d9300 04d9720 04d97c0 04d9860 04d9a80 04d9b10 04d9ba0 04d9d70 04d9fc0 04da040 04da0f0 04da150 04da1a0 04da420 04da460 04da4e0 04da5c0 04da810 04da9a0 04dae10 04db040 04db0e0 04db890 04dbb50 04dc0c0 04dc1b0 04dc4a0 04dc970 04dca80 04dcb10 04dd0c0 04dd760 04de550 04de670 04dec70 04ded10 04ded70
- **51 library-copies** (7): 04dd4d0 04ddc50 04ddc80 04de1a0 04de9c0 04dea00 04deb70

### `TESScriptFunctions`

- **42 commands-answers** (455): 04ef510 04ef590 04ef5d0 04ef670 04ef720 04f0910 04f0c90 04f0cd0 04f0d10 04f0db0 04f0e50 04f0ef0 04f16b0 04f1d10 04f2cb0 04f2cf0 04f2d30 04f2d70 04f2db0 04f2e80 04f3160 04f3380 04f3410 04f34a0 04f3540 04f3f20 04f3f60 04f45c0 04f4750 04f4f40 04f4fe0 04f5080 04f5120 04f5280 04f6250 04f67b0 04f67f0 04f6830 04f6870 04f69e0 04f6b30 04f7830 04f7870 04f78b0 04f7950 04f79f0 04f7a90 04f7ae0 04f7b30 04f7b80 04f7c20 04f7c60 04f7ca0 04f7d40 04f7de0 04f7f20 04f7f60 04f7fa0 04f7fe0 04f8020 04f80c0 04f8200 04f8240 04f82d0 04f8370 04f8410 04f8450 04f8510 04f8550 04f85e0 04f8670 04f86b0 04f86f0 04f8790 04f8c30 04f8cd0 04f8d10 04f8d50 04f8d90 04f8dd0 04f8e10 04f8e50 04f8e90 04f8f30 04f8f70 04f8fb0 04f9050 04f90f0 04f9190 04f9230 04f92d0 04f93f0 04f9490 04f9530 04f95d0 04f9660 04f96f0 04f9730 04f97d0 04f9870 04f98b0 04f9950 04f99e0 04f9a80 04f9b20 04f9d50 04f9fd0 04fa070 04fa0b0 04fa0f0 04fa130 04fb240 04fb2e0 04fb3c0 04fc920 04fca80 04fcb30 04fcb80 04fcdd0 04fce20 04fce70 04fcec0 04fcf10 04fcf60 04fcfb0 04fd000 04fd050 04fd0f0 04fd140 04fd190 04fd1e0 04fd230 04fd270 04fd580 04fd660 04fd770 04fd7c0 04fd800 04fd840 04fd890 04fd8e0 04fd930 04fd980 04fd9d0 04fda20 04fdc20 04fe220 04fe3a0 04fe3e0 04fe8e0 04fec30 04fec80 04fed30 04fede0 04fef30 04ff060 04ff190 04ff2c0 04ff390 04ff430 04ff4d0 04ff550 04ff640 04ff730 04ff810 04ff8c0 04ff9b0 04ffb70 04ffd70 04ffe10 04ffeb0 04fff50 04fff90 04fffd0 0500010 05000f0 0500680 05006c0 0500700 0500740 0500880 0501150 0501250 05013a0 05014c0 05018f0 0501a70 0501bb0 0501bf0 0501c30 0501c70 0501cb0 0501cf0 0501d30 0501d70 0501db0 0501df0 0501e30 0501fa0 05021a0 05021e0 0502220 0502260 05022a0 05022e0 0502320 0502c00 0502da0 0502f30 0503130 05033e0 0503420 0503460 05034a0 05034e0 0503520 0503790 0503820 05038b0 0503a20 0503d00 0503e30 0504660 05046e0 0504760 0504800 0504910 0504950 0504a50 0504ca0 05051c0 0505240 05052c0 0505570 05055b0 0505650 0505a90 0505b30 0505bd0 0505c70 0505cf0 0505ec0 0505f40 0506360 0506400 0506440 0506480 0506750 0506820 05068f0 05069d0 0506af0 05070b0 0507150 05071e0 0507290 05073e0 0507420 0507590 05075d0 05076a0 0507b10 0507c40 0507ca0 0507ce0 0507ec0 0507ff0 05082f0 0508330 0508530 05085e0 0508680 0508810 0508950 0508990 05089e0 0508a20 0508aa0 0508b40 0508be0 0508c80 0508d20 0508dc0 0508e60 0508f00 0508fa0 0509040 05090e0 0509180 0509220 05092c0 0509360 0509a20 0509ca0 050a780 050a950 050aa00 050aac0 050ab40 050abf0 050aca0 050ad40 050ade0 050ae80 050afa0 050b0f0 050b1a0 050b4f0 050b530 050b5b0 050b5f0 050b630 050b670 050b9a0 050b9e0 050ba20 050ba60 050baa0 050bae0 050bb90 050bc30 050bcd0 050bd70 050c290 050c370 050c410 050c4b0 050c530 050c5c0 050c650 050c6d0 050c760 050c7e0 050c870 050c980 050ca50 050cc50 050ccf0 050cdb0 050cdf0 050ce30 050cec0 050cf50 050d1a0 050d230 050d2e0 050d320 050d360 050d3a0 050d530 050d9e0 050da80 050db10 050dba0 050dc30 050dcc0 050dd50 050de40 050dfb0 050e4b0 050e660 050e760 050e800 050e890 050e9c0 050ea40 050ea80 050eac0 050eb00 050eea0 050eee0 050ef80 050efc0 050f000 050f040 050f130 050f170 050f1b0 050f1f0 050f230 050f270 050f2b0 050f2f0 050f330 050f370 050f3b0 050f470 050f4b0 050f4f0 050f530 050f570 050f5b0 050f5f0 050f690 050f730 050f770 050f7b0 050f850 050f8d0 050f950 050f9e0 050fac0 050fba0 050fe60 050ffa0 05100e0 0510180 0510260 0510300 05103a0 0510440 0510520 05105c0 0510660 0510700 0510790 0510820 05108b0 0510950 05109f0 0510a90 0510b30 0510bd0 0510c70 0510d10 0510e50 0510fb0 0511050 05110e0 0511170 05111b0 05111f0 0511230 05112d0 0511420 0511460 05114a0 0511530 05115c0 0511bc0 0511c50 0511c90 0511d30 0511d70 0511db0 0511df0 0511e90 0511ed0 0511f10 0511fb0 0511ff0 0512030 05120d0 0516b70 0516cc0
- **43 commands-people** (173): 04ef7c0 04efb60 04f0050 04f0410 04f0670 04f0bd0 04f0f90 04f1180 04f1270 04f15c0 04f2400 04f2640 04f2730 04f2830 04f2b90 04f2ec0 04f4220 04f44c0 04f4540 04f47f0 04f49f0 04f4b20 04f4cc0 04f4ef0 04f51d0 04f6320 04f6360 04f63a0 04f63e0 04f68b0 04f7560 04f8490 04f8590 04f8830 04f88c0 04f8940 04f8ab0 04f9bc0 04f9c80 04f9e90 04f9f30 04fa370 04fa590 04fa600 04fab40 04faeb0 04faf70 04fb320 04fb400 04fb560 04fb710 04fbc20 04fbc70 04fbd20 04fbdd0 04fbed0 04fc240 04fc2f0 04fc3a0 04fc4a0 04fc550 04fc740 04fcc20 04fccd0 04fd2b0 04fe2d0 04fe420 04fe4e0 04fe600 04fe980 04fea80 04fecc0 04fefd0 04ff100 04ff230 04ffd30 05003e0 05007b0 05008c0 0500c40 0500eb0 0500f30 0501010 0501190 0501290 0501680 0501730 05017b0 05019c0 0501b10 0501f10 0502090 05023c0 05024e0 0502610 05027c0 05028b0 0502a10 0502a70 0502e60 0503170 0503990 0503ab0 0503b20 0503ba0 0503ec0 0504100 05041f0 05044e0 05049e0 0504af0 0504c10 0504d40 0504e30 0504fa0 0505050 0505340 0505460 05054a0 0505d70 0505fe0 05061e0 05064c0 05065b0 0506680 0506a10 0506a80 0506f10 0507020 0507340 0507460 05074f0 0507560 0507740 0507d70 0507e20 05080a0 0508220 0508460 0508570 0509980 0509ab0 0509d80 0509f70 050a180 050a2c0 050a600 050b4b0 050be10 050bf60 050c1b0 050c8b0 050ca10 050cbd0 050d3e0 050d470 050d5d0 050d790 050e120 050e380 050e570 050e6b0 050e930 050eba0 050ec20 050ed70 0511880 0511ab0 05147f0 0514d30 0514e50 0515f60 05165f0
- **44 commands-world** (186): 04eebb0 04eebc0 04ef080 04ef090 04ef3b0 04f01a0 04f0320 04f04d0 04f0580 04f05d0 04f0620 04f0720 04f0770 04f09f0 04f0c40 04f0c60 04f10d0 04f1900 04f1fa0 04f2910 04f2df0 04f2f90 04f31f0 04f3290 04f35d0 04f3670 04f3760 04f3c30 04f3d70 04f3e90 04f3ec0 04f3f10 04f3fa0 04f41a0 04f4600 04f4690 04f4e00 04f5320 04f53f0 04f5530 04f5590 04f55f0 04f56d0 04f62e0 04f6410 04f65f0 04f6bd0 04f6d30 04f7010 04f7430 04f7460 04f74a0 04f7790 04f7e80 04f8160 04f9370 04fa1d0 04faf10 04fb160 04fb660 04fb7c0 04fb870 04fb920 04fb9d0 04fbac0 04fbb70 04fbe80 04fbf80 04fc030 04fc0e0 04fc190 04fc450 04fd320 04fd480 04fda70 04fdb70 04fdc70 04fdd60 04fe300 04fe780 04fed70 04fee80 04ff300 04ffa50 04ffc10 0500180 05002d0 0500490 0500550 0500bf0 05013e0 05014a0 0501510 0501830 0501fe0 0502b80 0502de0 0503000 0503060 05030d0 0503340 05035b0 0503690 0503750 0503900 0503cd0 0503da0 0504590 0504880 0504f20 05050e0 0505690 0505740 05057c0 0505840 05058b0 0505930 05059d0 0505a30 0506020 05061b0 0506b80 0506bf0 0506c80 0506ce0 0506dd0 0506fb0 0507090 0507a60 0507c80 0507f60 05083d0 0508720 0508850 05088b0 0509400 0509ce0 050a500 050a820 050a8e0 050af20 050b040 050b250 050b310 050b3e0 050b570 050b6b0 050b900 050c0d0 050c340 050ca90 050cd30 050cfe0 050d8e0 050d960 050fc60 050fce0 050fdc0 0510040 05101c0 05104e0 0510db0 0510ef0 0511650 0511770 0512070 05121d0 05123e0 0512fc0 0513190 05132c0 0513400 0513be0 0513fb0 0514510 0514950 05149f0 0514ac0 0515f40 0516490 05172f0 05173e0 05174b0 0517500 0517580 2b6c7f0
- **51 library-copies** (1): 0516d70

### `TESScriptFunctions_Console`

- **45 console-scripts** (43): 05193a0 0521eb0 05220c0 05278d0 0528220 0528520 05288f0 0528cd0 0529270 0529290 05292b0 05292d0 05292f0 05294c0 052c8a0 052e170 052e260 052e350 052e460 052e570 052e710 052e8b0 052e990 0532e60 0532fa0 0533290 0533770 0533d20 05408c0 05411a0 0541330 0541520 05416b0 05419a0 0541f20 05426e0 0542e80 0544480 05449d0 0544c40 0545120 054af30 054bd20
- **46 console-data** (168): 0517bb0 0517c70 0517cd0 0517d60 0517dc0 0517ef0 05195c0 051b230 051b410 051b4b0 051b550 051bb40 051c400 051c4c0 051c6f0 051c9b0 051cae0 051cbe0 051cce0 051d020 051d0c0 051d400 051d480 051da80 051dba0 051de20 051df50 051dfe0 051e050 051e0c0 051e130 051e470 051e6e0 051e770 051e790 051fb80 051fca0 051fdb0 051ff60 0520060 0520230 05204a0 05204c0 0520cb0 05211f0 0521410 0521ad0 0521b50 0521dd0 05222e0 0522350 0522420 05227a0 0522ad0 0522cf0 0522d40 0522e90 05247f0 0524d70 0524f10 0525010 0525180 05252f0 05253f0 0525880 05258f0 0525980 0525e10 0525fe0 0526080 05263a0 0526430 0526d70 0527ac0 0527bb0 0527fe0 0528130 05281a0 0529080 0529090 0529230 05297d0 0529960 0529e20 052a130 052a520 052a630 052a780 052a970 052ab00 052aba0 052ad70 052adf0 052af90 052b850 052bb90 052bd00 052c190 052c270 052c5b0 052c650 052ccf0 052ce50 052cf10 052d0e0 052d3f0 052d5c0 052eb90 052f590 052f710 052fac0 0532570 0532580 05326c0 0532bc0 0532d60 0533420 0534610 05346c0 0535000 0535660 0535690 05357f0 0535810 0535860 0535910 053d9d0 053f1f0 053f5d0 053f6a0 053f760 053f800 053f8e0 05400d0 05402d0 05403c0 05404a0 0540610 0540e60 0545610 0545700 0545e30 054baf0 054bbd0 054c120 054c1a0 054f280 05515b0 05543c0 05543d0 05543e0 05543f0 0554400 0554410 0554420 0554430 0554440 0554450 0554460 0554470 0554480 0554490 05544a0 05544b0 05544c0 05544d0 05544e0 05544f0
- **47 console-show** (262): 0517ab0 0517d00 0517e30 0517f60 0517ff0 0518090 0518170 0518200 05182d0 0518310 05186b0 0518e10 05198e0 0519c30 051a1b0 051a380 051a440 051a490 051a5c0 051a830 051a9e0 051b010 051b0d0 051b130 051b190 051b2d0 051b370 051b5f0 051b690 051b6f0 051b7b0 051b9c0 051d160 051d240 051d3b0 051d500 051dd40 051ddb0 051e1a0 051e370 051e3e0 051e8f0 051ea30 051eb70 051eba0 051ebf0 051ec50 051f4b0 051f610 051f680 051f6c0 051fa00 051fb20 051fb50 051fc70 05200c0 0520150 0520530 0520550 0520570 05206d0 05207e0 0520880 0520940 0520e20 0520e40 0521830 0521e30 0522490 0522610 0522be0 0523030 0523090 0523210 0523b80 0523c40 0524370 05245d0 0524850 05248f0 05249a0 0524a80 0524bc0 0524f30 05255a0 05255e0 0525670 0525710 05257d0 0525830 0525a40 0525ad0 0525b30 0525b80 0525ce0 0525d70 0526280 05262e0 0526380 05265c0 0526630 05266c0 05269a0 0526a10 0526a80 0526b00 0526ba0 0526c00 0526ca0 0527030 05270e0 0527190 0527290 0527370 0527440 0527510 05275b0 0527620 0527710 0527970 05279f0 0527a20 0527e90 0529240 05296a0 05296f0 0529700 0529770 0529a10 0529c20 0529f30 052a020 052a210 052a2a0 052a300 052aa80 052aff0 052b150 052b180 052b5f0 052b6d0 052b760 052b790 052b7c0 052b890 052b9a0 052bc70 052bde0 052c020 052c0b0 052c7d0 052c950 052c970 052ca10 052caa0 052cac0 052cb50 052ccb0 052cff0 052d040 052d090 052d160 052d1b0 052d260 052d590 052d6c0 052d870 052da00 052dbb0 052dd40 052de00 052df90 052e0f0 052ebb0 052ebd0 052ec50 052ee50 052f0a0 052f880 052f8d0 052f950 052f960 052f980 052f9b0 0530b70 05319e0 0532660 05326f0 05327b0 0532840 0532870 05328a0 0532c00 05330d0 0533220 05335a0 0533bb0 0534180 0534330 0534550 0534780 0534980 0534a10 0534d00 0535050 0535120 05353a0 05358c0 0535a60 0535cb0 0535f90 0536060 0536680 0536740 0536a10 0537530 0537d90 0537e40 05380d0 0538690 05389d0 0538ac0 0539330 0539400 053d280 053db60 053dd80 053e230 053e2e0 053e500 053ef70 053faf0 0546210 05492d0 0549c10 054aeb0 054b170 054b6d0 054d200 054d270 054d350 054d490 054eb50 054eb80 054ed30 054f000 0550400 0550a70 0550b90 0551bc0 0551fa0 05523b0 0552e80 0552ed0 0552f20 0552fb0 0553160 0553400 05538a0 0553c80 0554090 0554600
- **50 resource-copies** (4): 054ae10 054edb0 054f690 05506b0
- **51 library-copies** (53): 053c6c0 053c7b0 053c950 053ca60 053cdc0 053cef0 053d010 053fa00 05498a0 0549ed0 054a010 054a150 054a210 054a560 054ab00 054ab30 054b120 054b350 054c2f0 054c480 054db00 054dfb0 054e1c0 054e8a0 054ea20 054f930 054f940 0550000 0550120 0550350 05503a0 0550930 0550990 0550b30 0550bd0 0550cf0 0551440 05517e0 0551910 0551a40 0551ad0 0552550 0552e70 0553680 05537b0 0554230 05543b0 0554500 05558c0 0555b60 0555c30 0555e60 0556000

### Slice 1, from all other files (557)

0046da0 0046db0 0046dc0 0046e70 0048cb0 0048f40 0048f80 0049960 0049970 0049980 00499a0 0049b50 0049b60 0049b70 0049b90 0049da0 0049db0 0049dc0 0049fa0 0049ff0 004a000 004a010 004a080 0051370 00528d0 0052a30 0052d30 0052e70 0052f20 00544f0 0054500 0054510 00545e0 00548c0 0054a00 0054a10 0054a20 0054a60 0054ae0 0054d00 0054da0 0054db0 0054e70 0054fe0 0055430 0055530 00557b0 0138150 0138260 0138a10 0138a20 0138a30 0138a40 0138e10 0138e30 0138e40 0138f10 0139bd0 013f3d0 013f3e0 013f3f0 013f460 013feb0 013ff70 01400c0 0140fb0 0140fc0 01412d0 0142130 0142140 0142150 01421a0 01425d0 01425f0 0142620 0145cb0 0146430 0146630 0146e30 0146e50 0146e60 0146eb0 01471f0 0147200 0147260 0148490 014c990 014ca10 014d660 014d6c0 014d720 014d760 014e310 014e570 014e580 014e700 014fa40 014fa50 014fa60 0150450 0150470 0150480 0150540 0151b10 0151b20 0151b30 0152130 0152140 0152220 0152230 0152bc0 0154550 01558d0 01596e0 0159770 015af90 015afa0 015afb0 015b040 015b670 015cc40 015ced0 015fda0 015fe50 015ff70 0161fb0 0161fd0 0161fe0 0162040 0164d00 0164d10 0164d70 01652c0 01652d0 01652e0 0165490 0166880 0166c80 0169100 0169190 01691a0 0169a70 0169a80 0169a90 016a220 016a230 016a240 02a2ba0 02a2bb0 02a2bc0 02a2bd0 02a2be0 02a5690 02a5950 02a5f60 02a5fb0 02a6130 02a66b0 02a6720 02a6a00 02c0fd0 02c4380 02c7110 02c8560 02c8850 02cb080 02cb0a0 02cb0c0 02cb4b0 02cdf90 02cdfd0 02ce060 02d1a80 02d1ac0 02d1fa0 02d2470 02d2480 02d2490 02d24a0 02d24b0 02d26d0 02d5b50 02d5bc0 02d6380 02d8760 02d8800 02d9330 02da730 02da7d0 02db780 02dde60 02ddf50 02df060 02e0370 02e0410 02e1180 02e11c0 02e1640 02e4030 02e40d0 02e40f0 02e51b0 02e51f0 02e6c70 02e6cb0 02e6fe0 02e7470 02e74b0 02e7c80 02ea320 02ea3a0 02ea3c0 02eade0 02eb2b0 02ec450 02ec460 02ec510 02ec580 02ec590 02ed750 02ee300 02ee350 02eed40 02ef6e0 02ef720 02efb50 02f0220 02f0260 02f0290 02f0da0 02f1160 02f14b0 02f14d0 02f14f0 02f23b0 02f2890 02f6630 02f6770 02f84c0 02f8880 02f8d10 02f8d50 02f9020 02f9530 02f9570 02fa6c0 02fbb10 02fbba0 02fc3c0 02fce40 0304dc0 0304e60 0304e80 0305f70 0306040 0306b80 0306bb0 0306bd0 0307e40 0309840 03098c0 0309b80 0309bf0 030a1d0 030a210 030cfc0 030d350 030e7b0 030e800 030efe0 030fd60 030fda0 0311510 0313200 0313240 03138a0 03140e0 0314120 0314fe0 0319b80 0319c20 031b010 031b0c0 031b630 031b670 031b680 031c5e0 031c620 031db80 031dc20 031f840 031f880 031f8a0 0320470 03231e0 0323290 0328840 032c410 032c570 032d900 032dcc0 032dd00 032eb60 03305a0 0330630 0332900 03355c0 0335610 0336210 0336790 03380e0 0338130 0338fb0 03395d0 033aba0 033abe0 033b140 033b720 0342d30 0342da0 0344640 0344c00 0345d20 0345dc0 0346830 03468c0 0346f20 0346f60 0347ef0 0347f30 035b890 035b990 035ba70 035beb0 035bef0 0372bd0 03738a0 03738c0 03738e0 03743e0 0374420 03794c0 03798d0 0379910 037eb30 038a180 038a370 038d630 038d670 038d8f0 038df60 038dff0 038e030 038e2b0 038e790 038e7d0 038ebc0 038ecf0 03908d0 0390910 0390920 0393240 0398980 0399450 0399490 0399ff0 039a030 039c250 039c290 03ab150 03abde0 03abe20 04885d0 048a470 048b9b0 048b9f0 048d330 048f090 048f110 048f420 049ecf0 049f290 049f2d0 049f4f0 049fb80 04a18c0 04a2e40 04a6200 04a6260 04a70c0 04a81e0 04a8280 04a8dd0 04a8e10 04a9120 04aa330 04aa660 04aa6a0 04aac10 04ab650 04ab690 04abee0 04ac640 04ac680 04ac980 04acd20 04af6e0 04af780 04b02d0 04b0650 04b1650 04b1690 04b2dc0 04b2e10 04b33a0 04b3520 04b41f0 04b4290 04b4820 04b4ce0 04b4d20 04b5310 04b6570 04b65d0 04b6b60 04ba280 04ba9d0 04bb1a0 04bb1e0 04bbc70 04bc490 04bc4e0 04bcab0 04bcf50 04bcf90 04bd420 04be110 04be150 04be990 04beb20 04bf9a0 04bfa10 04c00b0 04c16c0 04c1700 04c1b70 04c2fb0 04c3460 04c4830 04c4870 04df660 04df6a0 04dfdd0 04e0590 04e05d0 04e1730 04e1780 04e1d30 04e3320 04e3330 04e6810 04e68f0 0558220 05585b0 0558850 0559740 0559780 0559d60 055a590 055a5d0 055a770 055ac50 055ac90 055afc0 055b000 055b780 055b7a0 055b7c0 055cae0 055ea30 055f510 0560170 05601b0 05605a0 0560bb0 05624f0 05625c0 05626b0 05628f0 0563910 0565e50 0565e90 05668c0 0567610 0567660 0567ee0 05683f0 0568450 0568820 0568830 0568cf0 056a0d0 056a170 056aec0 056cc20 056dc40 056dce0 056e9b0 056f170 056f1b0 056f600 056f8b0 056ff20 0570360 05707c0 05735d0 0573730 05737d0 0573830 05738f0 0577410 057d2f0 05885a0 0589ee0 0589f80 0598740 059bb30 059cf60 059e5f0 05a1810 05a1850 05a3210 05a3bb0 05a3bf0 05a3cd0 05a3ce0 05a4290 05a42d0 05a44b0 05a4700 05a7aa0 05a7b60 05a8660 05a8c90 05a9e00 05f9010 05fa840 05fae70 06009e0 06072b0 060f5f0 060f7d0 0612150 06191d0 061e1d0 06203b0 062b3f0
