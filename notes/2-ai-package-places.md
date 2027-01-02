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

`crates/f4-oracle/tests/package_places.rs` makes the same random world in the game and here: six things in five cells and three worlds, with links, aliases and triggers of all five shapes, and other values for the settings in three of four worlds. The game makes all its objects itself. Each test tries 2,000 worlds and takes at most four seconds in debug; 15,000 were run once.

| Test | What it compares |
|---|---|
| `places_mean_the_same_areas` | All 16 kinds of places. For each area 18 questions, for each thing whether it is inside and how far away; the bytes in a save, and the area that both read from them; whether each thing is at the place; the question for people who sell things |
| `areas_of_any_size_are_the_same` | Radii and heights around the values of the settings |
| `areas_whose_reference_is_gone_answer_the_same` | The same 18 questions afterwards |
| `older_packages_mean_the_same_references` | Which reference a place of an older package is, and whether somebody is in its trigger |
| `targets_mean_the_same_references` | All 10 kinds of targets |
| `places_and_targets_are_the_same_in_saves` | Bytes, and what the game reads from them; equal or not, for all pairs |
| `found_objects_are_taken_in_the_same_order` | Each object that is added; mixing with the same dice; then each answer until the list is empty |
| `long_lists_are_the_same_in_saves` | Lists with 63, 64, 16,383 and 16,384 objects |
| `nobody_fills_scenes` | The bytes of the empty list, and that entries are skipped |

Numbers are equal to the last bit, but for positions in triggers: these go through a rotation, which the game works out in another order, so 0.01 units are allowed. Seven more tests in `f4-ai` need nothing.

**What answers in place of the rest of the game**, by a rule that both sides share: aliases of quests, the entrance of a cell, the search for ground on a navigation mesh, whether something can move or floats, the size of people, and whether somebody touches a trigger.

### Planted errors

46 different ones, one at a time, in all files. 44 were found by the tests that were there. One was not: a list with 64 objects, whose count takes two bytes in a save. `long_lists_are_the_same_in_saves` tests the borders now, and finds that one and the one that was planted for the next border.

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

258 rows: 145 `ported`, 68 `dropped`, 24 `crate`, 19 `generated` and 2 `merged`. Each was looked at on its own, and no rule was used.

**Belongs elsewhere.** 54 rows of the slice stay `todo`. 51 of them, in `BGSAIWorldLocation.cpp` and `BGSAIWorldLocationPointRadius.cpp`, load files in the background (`BSResource::Streamer`, `EntryDB`, their trees, queues and locks). The linker only kept the copy there. They belong to whoever decides about that for `bsresource`, where hundreds of copies are open in other ledgers. The others are the lock that they use and the world of a cell (0x140008880), which belongs to `f4-world`.

**Rows of other ledgers that this has done**, for whoever owns them:

- `shared-misc`: 0x1401bc6a0, 0x1401bc3a0 and 0x1401bcb90 (what is in a shape), and 0x1401bc370, 0x1401bc660, 0x1401bcad0 and 0x1401bcce0 (how large it is) are in `f4_ai::packages::places::bounds::Bounds`. Proof: `places_mean_the_same_areas`. If triggers need them too, `Bounds` should move to `f4_forms::placed` or `f4-world`.
- `shared-tesforms`: 0x1403eb220 (`ExistInSameSpace`) is `f4_ai::packages::places::Finder::share_land`, with the same proof.

The `mark` commands, for `cargo xtask mark -`, with tabs between the columns:

```text
ported	f4_ai::packages::places::area::Area::contains crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001090 0x1400073a0 0x140007e80 0x140008ca0 0x14000b6f0
ported	f4_ai::packages::places::area::Area::distance_squared crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007380 0x140007e00 0x140008bd0 0x14000b620
ported	f4_ai::packages::places::area::Area::is_round crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001110 0x140007400 0x1400093c0
ported	f4_ai::packages::places::area::Area::reference crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001120 0x140009230 0x14000bac0
ported	f4_ai::packages::places::area::Area::is_valid crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001140 0x140009330 0x14000bbb0
ported	f4_ai::packages::places::area::Area::outer_radius crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001180 0x140008ff0
ported	f4_ai::packages::places::area::Area::is_airborne crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001190 0x14000bc40
ported	f4_ai::packages::places::area::Area::height crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1400011a0 0x1400093e0
ported	f4_ai::packages::places::area::Area::spot crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1400073c0 0x140007f90 0x140009260 0x14000bae0
ported	f4_ai::packages::places::area::Area::prefers_soft_path crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007410 0x140007fd0 0x1400093d0 0x14000bc30
ported	f4_ai::packages::places::area::Area::find_position crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007b50 0x140007f20 0x140008ee0 0x14000b850
ported	f4_ai::packages::places::area::Area::heading crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007b60 0x140007f10 0x140008e70 0x14000b7e0
ported	f4_ai::packages::places::area::Area::cell crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007b70 0x140007f30 0x140008f10 0x14000b8c0
ported	f4_ai::packages::places::area::Area::world crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007bb0 0x140007f40 0x140008f80 0x14000b930
ported	f4_ai::packages::places::area::Area::angle_tolerance crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007b80 0x140007f70 0x140009240 0x14000bad0
ported	f4_ai::packages::places::area::Area::turns_at_end crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007b90 0x140007f60 0x140009190 0x14000ba20
ported	f4_ai::packages::places::area::Area::radius crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007ba0 0x140008860 0x140009090 0x14000c470
ported	f4_ai::packages::places::area::Area::can_move crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007bc0 0x140007f50 0x140009110 0x14000b9a0
ported	f4_ai::packages::places::area::Area::set_radius crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140006e70 0x140007fe0 0x14000bcc0
ported	f4_ai::packages::places::area::Around::new crates/f4-oracle/tests/package_places.rs::areas_of_any_size_are_the_same	0x14000be80
ported	f4_ai::packages::places::area::Around::with_height crates/f4-oracle/tests/package_places.rs::areas_of_any_size_are_the_same	0x14000b400 0x14000bfd0
ported	f4_ai::packages::places::area::Fixed::new crates/f4-oracle/tests/package_places.rs::areas_of_any_size_are_the_same	0x140007ff0 0x1400080c0
ported	f4_ai::packages::places::area::Trigger::new crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140009570 0x1400095c0 0x140009560
ported	f4_ai::packages::places::area::Trigger::find_ground crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140009840
ported	f4_ai::packages::places::Finder::area_of_cell crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007540
ported	f4_ai::packages::places::saves::Area::save crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1400011b0 0x14002ab20 0x140007420 0x140008180 0x140009460 0x14000bcd0
ported	f4_ai::packages::places::saves::Area::load crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140001250 0x14002abc0 0x1400074b0 0x1400082d0 0x140009510 0x14000bdf0
ported	f4_save::buffer::Writer::bytes crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140006c00 0x140007c30 0x1400088c0
ported	f4_save::buffer::Writer::form crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140009fb0
ported	f4_save::buffer::Reader::form crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140007810 0x140009f10
ported	f4_core::maths::transform::Transform::point crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x14000a540
ported	f4_ai::packages::places::Finder::area crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140727110
ported	f4_ai::packages::places::Finder::is_at crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x140727910
ported	f4_ai::packages::places::Finder::is_person_at crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1407283a0
ported	f4_ai::packages::places::Finder::room crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1407270d0
ported	f4_ai::packages::places::Finder::is_near crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1406a31d0
ported	f4_ai::packages::places::Finder::is_near_spot crates/f4-oracle/tests/package_places.rs::places_mean_the_same_areas	0x1406a32f0
ported	f4_ai::packages::places::Finder::reference_at crates/f4-oracle/tests/package_places.rs::older_packages_mean_the_same_references	0x140728190
ported	f4_ai::packages::places::Finder::is_in_trigger crates/f4-oracle/tests/package_places.rs::older_packages_mean_the_same_references	0x140728300
ported	f4_ai::packages::places::radius_of crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x1407289b0
ported	f4_forms::package::PackagePlace crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x140726b70
ported	f4_forms::package::PackageTarget crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x1407298c0
ported	f4_ai::packages::places::saves::save_place crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x1407286c0
ported	f4_ai::packages::places::saves::load_place crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x140728860
ported	f4_ai::packages::targets::Finder::target crates/f4-oracle/tests/package_places.rs::targets_mean_the_same_references	0x1407293f0
ported	f4_ai::packages::targets::save_target crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x140729fe0
ported	f4_ai::packages::targets::load_target crates/f4-oracle/tests/package_places.rs::places_and_targets_are_the_same_in_saves	0x14072a110
ported	f4_ai::packages::places::saves::SceneFillers::save crates/f4-oracle/tests/package_places.rs::nobody_fills_scenes	0x14002a210
ported	f4_ai::packages::places::saves::SceneFillers::load crates/f4-oracle/tests/package_places.rs::nobody_fills_scenes	0x14002a290
ported	f4_ai::packages::targets::found::Finder::area_of_object crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae590
ported	f4_ai::packages::targets::found::Finder::is_at_object crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae6c0
ported	f4_ai::packages::targets::found::Found::object crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae7f0 0x1406af390
ported	f4_ai::packages::targets::found::FoundObjects::save crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406aeb60 0x1406af6c0
ported	f4_ai::packages::targets::found::FoundObjects::load crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406aec90 0x1406af740
ported	f4_ai::packages::targets::found::FoundObjects crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406aea40 0x1406aee30 0x1406afbf0
ported	f4_ai::packages::targets::found::FoundObjects::objects crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae7e0 0x1406ae860 0x1406ae8c0 0x1406af360 0x1406af410 0x1406af460 0x1406af490 0x1406af4b0
ported	f4_ai::packages::targets::found::FoundObjects::contains crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af430 0x1406b0060
ported	f4_ai::packages::targets::found::FoundObjects::drop_first crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af470
ported	f4_ai::packages::targets::found::FoundObjects::add crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af4c0 0x1406b0140 0x1406b02a0
ported	f4_ai::packages::targets::found::FoundObjects::shuffle crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af550
ported	f4_ai::packages::targets::found::Finder::area_of_found crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af1a0
ported	f4_ai::packages::targets::found::Finder::is_at_found crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406af300
dropped	reads or fills the union behind a place or a target of a package, which is an enum here	0x140726610 0x140726620 0x1407266d0 0x140726700 0x140726790 0x1407267b0 0x1407267d0 0x140726810 0x140726850 0x1407268b0 0x140729520 0x140729530 0x140729550 0x1407295b0 0x1407295d0 0x1407295e0 0x140729600 0x140729620 0x1407296a0 0x1407296f0 0x140729710 0x140729780 0x14072a210
dropped	empty	0x140001080 0x140004eb0 0x140007230 0x140007530 0x1400083e0 0x14000be70 0x14002a000 0x1406aed60 0x1406aef40 0x1406af7c0 0x1406b0b80 0x1406b0c50 0x1406b0c80 0x1406b0d80 0x1406b0ec0 0x1406ae8b0
dropped	describes it for the editor; only the tables of package data lead to it, and nothing was found that asks	0x140727d70 0x140729bc0 0x1406aef50
dropped	a link keeps the number of its form, which f4_forms::load_order gives for the running game when the record is read	0x140726d10 0x140729a00
dropped	nobody fills scenes: what should add people to the list is empty	0x140029f00 0x14002a010 0x14002a090 0x14002a350 0x14002a610
dropped	memory heaps of the game; Rust's allocator does their work	0x1400030d0 0x140003110 0x140003ec0 0x1400048a0 0x1400078e0 0x140007990 0x140007bd0 0x140007c00
dropped	names of kinds are in the save functions, and there are no factories	0x140004370 0x140005480 0x140007c20 0x1406ae920 0x1406b0dd0
crate	slotmap	0x14000a8a0 0x14000aac0 0x14000ab60 0x14000ac90 0x14000aef0 0x14000aff0 0x14000b110 0x14299ff80 0x14299ffb0 0x142bb85f0
crate	std	0x140001770 0x140002d20 0x140003700 0x14000a800 0x14002a8a0 0x14002aa30 0x1406aed70 0x1406aeda0 0x1406af4f0 0x1406b0b10 0x1406b0c70 0x1406b0f10 0x14000b200
generated	f4_ai::packages::places::area::Area	0x1400072a0 0x1400072f0 0x140007d40 0x140007d90 0x1400089f0 0x140008b10 0x14000b280 0x14000b560
generated	f4_forms::package::PackagePlace	0x1407265f0 0x140726960 0x140728e10
generated	f4_forms::package::PackageTarget	0x140729200 0x1407297d0
generated	f4_ai::packages::targets::found::Found	0x1406ae530 0x1406ae930 0x1406b0910
generated	f4_ai::packages::targets::found::FoundObjects	0x1406aedd0 0x1406b0630
merged	0x1406afbf0	0x1406afc70
merged	0x1406b0140	0x1406b0120
ported	f4_ai::packages::targets::found::Found::is_like crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae870
ported	f4_ai::packages::targets::found::FoundObjects::is_valid crates/f4-oracle/tests/package_places.rs::found_objects_are_taken_in_the_same_order	0x1406ae8d0 0x1406af110
dropped	reads or fills the union behind a place or a target of a package, which is an enum here	0x140726f10 0x140728e70
crate	std	0x140001600
generated	f4_core::name::Name	0x140003270
dropped	gives out the only object of its kind; there are no globals here	0x14000b000
dropped	names of kinds are in the save functions, and there are no factories	0x142a56a60
dropped	a single object has no next one	0x1406ae8a0
dropped	a single object is never an input of its own; it only says that two always differ	0x1406b0b00
```

## Slices that should follow

1. **`Surroundings` for `f4-world`**, once `2-extra-data` is merged: it has position, links, cell and size. Missing are the kind of a base (marker, furniture), where a package began, the entrance of a cell (`DetermineCOCPlacement`, 0x1403bb0b0), and aliases of running quests.
2. **Inputs of a package** (slice 5) can use `Finder::inputs`, `area_of_found` and `target`. `BGSPackageDataRef::AllocateLocation` is the same as `area_of_found` for one reference.
3. **Counts in saves** (`save_count`, `load_count` in `places/saves.rs`) belong into `f4_save::buffer`. Others need them too.
4. `f4-ai/src/lib.rs` has no `#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]` yet, as other crates do.
