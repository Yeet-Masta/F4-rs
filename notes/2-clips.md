# 2-clips: which animation is for whom, and how fast it walks (H4)

Slices 26 and 27 of `notes/2-map-engine.md`. **A new dependency of `f4-animation`:** `half`, which HANDOFF.md, section 4, names and which the workspace has already. The original keeps times of animations as 16-bit floats.

## What is done

`f4_animation::library` and `f4_animation::speeds`. Neither knows about forms: races and labels are type parameters, and files come as bytes.

| Question | Answer |
|---|---|
| Which graph and folders does somebody get, for a race, a role, their labels and those of what they use? | `Races::find` gives an `AnimationSet`. `Races::uses` and `Races::add` take what the records of races say (`SRAC`, `SADD`, `SAKD`, `STKD`, `SGNM`, `SAPT`, `SRAF`) |
| Under which number do the files in `AnimTextData` know it? | `AnimationSet::id`, a `GraphId` |
| Which files belong to a project or a graph, and which graph is its first? | `FileList` (`AnimationFileData`) |
| Which animation is a clip, how long is it, where does it lead, when does it say something? | `Clips::find` (the single file, `AnimationOffsets`, `ClipGeneratorData`) |
| Which files are there for an idle whose name has a `*`, and which one is chosen? | `Idles`, `idles::choose` (`DynamicIdleData`) |
| What do I tell the graph so that the legs go at this speed in this direction? | `Speeds::contour`, `Contour::answer` (`AnimationSpeedInfo`) |
| Where are head, torso and weapon in a stance? | `Stances` (`AnimationStanceData`) |

The way from a weapon to a file, as the tests go it:

1. For each race in load order: `uses` if its record names another race, then `add` for each set. With `SADD` the sets are added for the other race, otherwise for the race itself. The fourth argument says which labels are archetypes and genders (`KeywordKind`).
2. `find(race, role, is_first_person, has, target_has)`. People have the labels of their race too. `target_has` is true if **any** of the things in use has the label, so several things can share the labels that a set wants.
3. `set.id()`, then `Clips::find(id, clip, None)` gives the path of the animation, and the file `AnimationSpeedInfo\<id>.txt` the speeds.
4. The editor wrote no such files for graphs of mods that did not run it. Then `set.places_of(name)` has the places to look at.

**For `2-view-animations`:** `Races` can take the place of its `Body` for choosing folders. Its `Project` stays, as nothing here looks for a skeleton: that is in the files of the project, which `2-behavior-graph` reads too. I made no third one.

## Proof

`cargo test --workspace --test clips -- --include-ignored`, 19 s in debug. With `F4_ALL_CLIPS=1`, every file is compared and not only some: 26 s in release, both with the archives of the add-ons.

| What | Compared with the game, all files |
|---|---:|
| Sets for 110 races, 204 kinds of weapons by their labels, 5 roles, both views | 224,400 questions |
| Clips of 3,440 graphs: names, speed, events, length, and the way at 5 times | 607,436, and 127,895 that have none |
| Lists of files: 318 projects, 3,393 graphs | 3,711 |
| Speeds: 109,910 state machines, 12 requests each | 1,318,920 |
| Stances: bodies, shots, places for directions | 27,284, 60,922 and 2,067,655 |
| Folders of idles, patterns, and the choice with the same random numbers | 211 folders |

Besides that, made-up data: races that share their sets in any order, files of all versions (1 to 4 for clips, 1 to 6 for speeds), and the second kind of stances. The game's own files are only of the last version. Every one of the 3,836 sets of the game and its add-ons has a list of files under the number that we work out.

The brief's profiles are `exe base meshes plugins`. I fetched `dlc` as well, and it paid: some stances of add-ons have a rotation of only zeros, which the original takes for none. The tests also run without it.

## Decisions

- **The number of a graph depends on spelling if it has one folder.** With several, all letters are small before the checksum. With one, the game's table of names gives back the spelling that came first, so the editor named the files of 555 such sets after the mixed case. `notes/2-behavior-start.md`, point 4, says that it is always small letters: that holds only for several folders. So `AnimationSet::folders` are `String` and not `Name`. All spellings in the records fit their files.
- **Old versions are read**, as the original does. Mods could have such files, though none was seen.
- **Times are rounded to 16 bits** when a file is read.
- **The turn between two times is compared within 1e-6**, as it is the product of `f4_core::maths::rotation::blend`, and places with a weapon within 0.001 units, as the original turns them by a matrix. Everything else is the same bit for bit.
- **What is known first about an animation stays**, also if a later file says something else, as in the original. All files of the owner agree with each other.
- **Loading in the background is not ported**: whoever has the archives reads the files.

## Differences from the original, for CHANGES.md

| What | Original | Here | Level |
|---|---|---|---|
| A direction without samples (`AnimationSpeedInfo`) | Reads in front of a list | Counts as no animation | Free: a bad read |
| An event without a name in an old text file | Crash | An empty name | Free: a crash |
| Counts that are higher than what the file has | Reads on, with zeros or what was there | An error | Free |
| Contours in each other without an end | The stack overflows | An error after 32 | Free: a crash |
| A role above 4 in `SRAF` | Writes behind a list | `Role::from_number` gives none | Free: a bad write |
| More than 255 events of an animation | The number is cut to a byte, so some are not found | All are found. The most in the owner's files is 88 | Free |

**Found and kept:**

- An animation that is asked for more speed than its limit, but less than twice its own, gets the rate for the **slowest** speed (`change >= 1.0` where `> 0.0` must have been meant). With the limit of the executable (`fMaxSpeedAdjustmentPercent:Animation`, 2) this cannot happen; with one below 1 in an INI file it does.
- Speeds for a direction in front of the first one take the remainder of 4,294,967,295 by the number of directions as "the one before", which is the last one only for some numbers.
- Idles that are chosen from a whole folder are never recognized as done before, because their checksum needs an extension and they have none. So somebody can do the same thing twice in a row. Idles that are found by a pattern are recognized. A fix would be a change of feel: the owner has to say.

## Ledger

381 rows closed: 134 ported, 140 generated, 89 dropped, 18 `crate std`. The commands are one `cargo xtask mark -` with the lines in the pull request's commit "Record what became of clips and speeds".

Two rows are of slice 29 (`BSSubBehaviorUtils::CreateID` and `JoinAnimationPaths`), as the number of a graph is needed here.

**Left `todo` in the files of both slices:**

- 12 functions of `AnimationFileManagerSingleton`: an idle is loaded in the background, and when it is there, the graph gets its event and the clip its animation. That is the timing of a graph that runs for somebody, slice 28.
- 2 of `AnimationSpeedInformationUtils`: they put a mark on the state machines of a graph that have speeds. Slice 28 too: ask `Speeds::contour` with the name `<behavior>.hkb/<state machine>`.
- 25 of `BShkbHkxDB` that are the store for files (`BSResource...`): the map has such rows in slice 35.

## Not tested

- `ClipGeneratorData`: no archive of the owner has this folder. The reader is tested with made-up files, and that the first file for a graph counts was only read.
- A set that wants the same label twice. The original then also wants as many labels as the set has. No record has one.
- The order of idles in a folder: the game's depends on the order in which it reads the lists.
- Lines with more than 1,023 letters, which the original cuts. No file has one.

## Slices that should follow

1. **Who answers `has` and `target_has`**: the labels of a person with their weapon and its parts, when `2-weapons-made` is in `main`. Then `f4 view` can choose the animations for a weapon.
2. **The loop around `Contour::answer`** (`ActorSpeedChannel`, `GetActiveContourFromHolder`): which state machine is active, and what was told to it last. In slice 28.
3. **`GetDynamicIdleFullFilePath`** of the AI: puts the parts into the names of idles. The constants for it are in `library::idles`.
4. `AnimEventInfo` and `SyncAnimData`, the two kinds of files in `AnimTextData` that are still unread: slices 28 and 32.
5. In `crates/f4-oracle/tests/kinds.rs`, the files of `AnimTextData` can move from `LATER` to `READ` after that. It was not in my files.
