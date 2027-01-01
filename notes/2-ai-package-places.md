# 2-ai-package-places: where a package takes place, and who it is about

No dependency that is new to the workspace. `f4-ai` uses `f4-core`, `f4-formats`, `f4-forms`, `f4-save`, `f4-world` and `glam` now, and `f4-oracle` uses `f4-ai` and `f4-world` in tests. So `Cargo.toml` of the workspace and of both crates changed, and `Cargo.lock`, which the brief does not name.

This is slice 3 of `notes/2-ai-map.md`.

## Result

- **`places::Finder`** knows who asks, in which quest. It turns a `PackagePlace` of a record into an `Area`, says whether somebody is at a place, and which reference a `PackageTarget` means.
- **`places::Area`** is one of four: around a reference, around a position, a cell, or a trigger. It answers whether somebody is inside, how far away they are, where to go, and how exactly to turn there.
- **`targets::found::FoundObjects`** is the list of what somebody found, such as food: the easiest to get first, then the nearest. It can be mixed with the game's dice.
- All of these can be saved and read, with the bytes of the original.
- **`places::Surroundings`** is the trait for what this needs of the world. Nothing but tests implements it yet.

## Proof

`crates/f4-oracle/tests/package_places.rs` makes the same random world in the game and here: six things in five cells and three worlds, with links, aliases and triggers of all five shapes, and other values for the settings in three of four worlds. The game makes all its objects itself. Each test tries 2,000 worlds and takes at most two seconds in debug; 15,000 were run once.

| Test | What it compares |
|---|---|
| `places_mean_the_same_areas` | All 16 kinds of places. For each area 18 questions, for each thing whether it is inside and how far away; the bytes in a save, and the area that both read from them; whether each thing is at the place; the question for people who sell things |
| `areas_of_any_size_are_the_same` | Radii and heights around the values of the settings |
| `areas_whose_reference_is_gone_answer_the_same` | The same 18 questions afterwards |
| `older_packages_mean_the_same_references` | Which reference a place of an older package is, and whether somebody is in its trigger |
| `targets_mean_the_same_references` | All 10 kinds of targets |
| `places_and_targets_are_the_same_in_saves` | Bytes, and what the game reads from them; equal or not, for all pairs |
| `found_objects_are_taken_in_the_same_order` | Each object that is added; mixing with the same dice; then each answer until the list is empty |
| `nobody_fills_scenes` | The bytes of the empty list, and that entries are skipped |

Numbers are equal to the last bit, but for positions in triggers: these go through a rotation, which the game works out in another order, so 0.01 units are allowed. Seven more tests in `f4-ai` need nothing.

**What answers in place of the rest of the game**, by a rule that both sides share: aliases of quests, the entrance of a cell, the search for ground on a navigation mesh, whether something can move or floats, the size of people, and whether somebody touches a trigger.

### Planted errors

PLANTED

## Decisions

- **The references in an area are keys, and those in a place are numbers.** What is gone finds nothing, as in the original.
- **`Space` is a room or a world.** The original has a pointer for each, and checks a flag each time.
- **Only the trait knows when a package began.** In the original, asking for an area "where the package began" first notes where the person is now, if their package needs that. Here whoever begins the package has to do it.
- **Kept as it is, as it decides where people go:** the two mistakes under "Found and not changed".
- **Saves:** the original writes the form of a place also for kinds that have none. That is 0, and is skipped when it is read. The keyword of "near what I am linked to" is not saved, so reading needs the old place.
- **People who fill scenes** (`BGSSceneFiller`) are not ported. The sandbox procedure asks to add somebody, but that function is empty in this version, so the list stays empty. Only its part of a save is here.

## Rows for CHANGES.md

Nothing behaves differently on purpose.

Found and not changed:

| What | The original | Who could notice |
|---|---|---|
| How near somebody has to be to a marker or to furniture to be "at" a place | Looks at what the one is who comes, and not at what they come to. So people only need to be within 100 units, and not 25 | Packages of people near markers. `Finder::is_near` |
| Whether people who sell things are where their package began | Never outdoors, as it looks for a cell and the note has a world | Shops outdoors whose place is "where the package began". `Finder::is_person_at` |
| Two targets that differ only in what interrupts the package | Count as equal, as read in the C++. Here they differ; nothing was found that depends on it | Nobody, as far as known |
| Ellipsoids as triggers | Are balls with the first radius | Mods with such triggers |

## Not tested

- The real world: nothing implements `Surroundings` yet, and no package of a plugin was run. Places were made up, and not read from `Fallout4.esm`.
- Saves of the owner. The bytes were compared with what the game's functions write.
- The search for ground itself.
- Triggers whose reference is an actor, which cannot be.
- How areas behave while their reference moves.

## Ledger

LEDGER

**Belongs elsewhere.** 54 rows of the slice stay `todo`. 51 of them, in `BGSAIWorldLocation.cpp` and `BGSAIWorldLocationPointRadius.cpp`, load files in the background (`BSResource::Streamer`, `EntryDB`, their trees, queues and locks). The linker only kept the copy there. They belong to whoever decides about that for `bsresource`, where hundreds of copies are open in other ledgers. The others are the lock that they use and the world of a cell (0x140008880), which belongs to `f4-world`.

**Rows of other ledgers that this has done**, for whoever owns them:

- `shared-misc`: 0x1401bc6a0, 0x1401bc3a0 and 0x1401bcb90 (what is in a shape), and 0x1401bc370, 0x1401bc660, 0x1401bcad0 and 0x1401bcce0 (how large it is) are in `f4_ai::packages::places::bounds::Bounds`. Proof: `places_mean_the_same_areas`. If triggers need them too, `Bounds` should move to `f4_forms::placed` or `f4-world`.
- `shared-tesforms`: 0x1403eb220 (`ExistInSameSpace`) is `f4_ai::packages::places::Finder::share_land`, with the same proof.

The `mark` commands, for `cargo xtask mark -`, with tabs between the columns:

```text
MARKS
```

## Slices that should follow

1. **`Surroundings` for `f4-world`**, once `2-extra-data` is merged: it has position, links, cell and size. Missing are the kind of a base (marker, furniture), where a package began, the entrance of a cell (`DetermineCOCPlacement`, 0x1403bb0b0), and aliases of running quests.
2. **Inputs of a package** (slice 5) can use `Finder::inputs`, `area_of_found` and `target`. `BGSPackageDataRef::AllocateLocation` is the same as `area_of_found` for one reference.
3. **Counts in saves** (`save_count`, `load_count` in `places/saves.rs`) belong into `f4_save::buffer`. Others need them too.
4. `f4-ai/src/lib.rs` has no `#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]` yet, as other crates do.
