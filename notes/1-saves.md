# 1-saves: saves of the original (V1a)

No new dependency from outside. `f4-oracle` has `f4-save` among its dependencies for tests now, which changes one line each of its `Cargo.toml` and of `Cargo.lock`.

## Result

- **`f4_formats::save::Save`** reads a whole `.fos` file and writes it again: header, picture, plugins with the small ones, global data in its three groups, changed forms, the numbers of forms and of worlds, and the history.
  What is inside of global data and of a changed form stays bytes. `ChangedForm::unpack` gives them uncompressed.
- **`f4 inspect <save>`** shows the header, the plugins, the global data, and the changed forms by kind.
- **`f4_save` was compared with the game.** One thing did not fit and is repaired, see below.

## Proof

Tests are in `crates/f4-oracle/tests/saves.rs`, 9 of them, all ignored as they need the executable, saves, or both. They read `private/saves`, or the folder that `F4_SAVES` names. 11 more in `save.rs` need nothing: they use a small save that was written down by hand after the C++.

- **B:** all four saves (two of 1.10.163, two of 1.10.984, one of them with more than 500 plugins) are read without an unread byte, every place in the table is where the list really begins, and writing gives the same bytes.
- **C1:** the game's own functions read the same files from memory and find the same: the header, the names of all plugins, every global data, all 50,698 changed forms with their unpacked contents, both lists of numbers and the history.
  Replaced are only the functions for the file itself (read, write, position, seek), the search for races and plugins, and whoever gets the global data at the end.
- **C1, `f4_save`:** three bytes stand for the same form for every place of the four lists and at the edges, in both directions. The bits of references and actors have names in the game exactly where they have some here.
- **C1:** the kinds have the game's numbers, in both directions, and a number that no kind has is none.

## Why 8,083 of 8,146 numbers are 0

**The plugins of these forms were gone when the game was loaded before this save.** The game does this itself, and `the_game_forgets_forms_of_plugins_that_are_gone` shows it with its own functions: while it loads the list, a form of a missing plugin becomes 0 but keeps its place, and the next save has that 0.
The places have to stay, because contents that are kept as bytes name forms by them.

- It fits the file: it has one add-on, and all 63 numbers that are left are of that add-on. Another save of the owner, with all add-ons, has the same forms of it with similar distances between them.
- **The file has nothing that could bring these forms back.** What they were was lost when the original saved. Our reader loses nothing more.
- No changed form of the file is one of them. In its changed lists of forms (FLST), what was such a form is "no form" (place 0), not one of these places: 28 of 50 entries, where the other three saves have none.
- To do better than the original, we would have to keep the names of missing plugins with the numbers of their forms, in a file of our own beside the save. That is a question for the owner, not for this task.

## What did not fit in `f4_save`

1. **`Part::Animations` (108) is removed.** The game knows the number, but the function that would save it always says that there is nothing, and the one that loads it does nothing. All four saves have exactly the 34 parts that are left, in the order of `Part::ALL`.
2. The tests of `Reader` gave 15 as the version of the layout. That is the version of the header; the layout is 68. Only the tests said so.
3. **Left as it is:** a place outside of the list is an error for `Reader::form`, and no form for the game. No save should have one. If a broken save ever has to be loaded as the original does, this is the place.

## Changed forms by kind, for the next slices

| Kind | 163, no mods | 984, no mods | 984, some mods | 163, many mods | Together | Bytes unpacked |
|---|---:|---:|---:|---:|---:|---:|
| REFR | 3,429 | 2,776 | 3,630 | 16,787 | 26,622 | 1,295,263 |
| ACHR | 1,443 | 1,792 | 1,889 | 9,716 | 14,840 | 10,440,019 |
| NPC_ | 72 | 63 | 81 | 3,383 | 3,599 | 125,997 |
| QUST | 290 | 470 | 508 | 1,798 | 3,066 | 208,538 |
| INFO | 193 | 96 | 102 | 738 | 1,129 | 0 |
| FLST | 19 | 33 | 36 | 298 | 386 | 24,464 |
| CELL | 66 | 16 | 44 | 214 | 340 | 5,224 |
| LVLI | 5 | 5 | 5 | 216 | 231 | 6,391 |
| SCEN | 43 | 47 | 46 | 94 | 230 | 85,806 |
| FACT | 8 | 16 | 16 | 33 | 73 | 8,925 |
| LCTN | 1 | 0 | 0 | 56 | 57 | 85 |
| SMQN | 2 | 1 | 2 | 43 | 48 | 860 |
| PHZD | 4 | 9 | 9 | 15 | 37 | 1,428 |
| ECZN | 1 | 0 | 1 | 12 | 14 | 224 |
| INNR | 3 | 3 | 3 | 3 | 12 | 129 |
| LVLN | 0 | 2 | 2 | 7 | 11 | 1,194 |
| BOOK | 0 | 0 | 0 | 2 | 2 | 2 |
| PGRE | 0 | 0 | 0 | 1 | 1 | 235 |

The other 32 kinds do not occur. Of the global data, the scripts (1001) are by far the largest: 2 to 39 MB.

## Facts about the files that the next tasks need

- **Version 1.10.984 compresses almost nothing:** 33 of 5,329 and 66 of 6,374 changed forms, nearly all of them actors. 1.10.163 compresses about half. So a reader must look at each form and not at the version of the game.
- All compressed contents are what zlib 1.2 makes with its default level. Ours are never packed anew, so the bytes stay as they are.
- All four saves have header 15, and layout 68 for the file and for every form.
- The history is empty in all four: the setting for it is off.
- The sizes of a changed form are as wide as its unpacked size needs, in all 50,698.
- `INFO` has bit 30 set in 1,085 forms, for which the game has no name. Bit 31 is "said once". Whoever reads answers has to find out what 30 means.

## Decisions

- **`Save` borrows from the file** and copies nothing but the lists. Whoever saves builds the contents first and then a `Save` that borrows them.
- **Text is bytes.** The file does not say its encoding, and a save has to come out as it went in.
- **The kind of a changed form is the tag of its record**, a part of global data has a plain number: `f4_save::Part` is above this crate.
- **What the original never writes is an error**: a table of places that does not fit the lists, a number above 0 in its unused part, and a kind or width without a meaning. The game would use some places, ignore others, and skip forms of an unknown kind. A tool that edits saves could only notice if it writes a wrong table.
- **Headers from 11 to 15**, as in the original. Layouts before 68 have no small plugins. No real save of such an age was there to try.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A save with broken compressed contents of a form that is loaded | Goes on with what was in memory before | Is an error | Broken saves only | `contents_of_another_size_are_an_error` in `crates/f4-formats/src/save.rs` |

The row about numbers from 0x400000 on says "Not compared with the game yet". It is now, and the original does mix them up: 0xff400801 becomes 0x00000801. The test is `the_game_mixes_up_numbers_that_do_not_fit` in `crates/f4-oracle/tests/saves.rs`.

## Not tested

- Saves with a header before 15, a layout before 68, a history, or sizes of four bytes for a changed form. The small save by hand covers them, which shows that we follow the C++, not that real ones are like that.
- The sex of the character: the game reads it and throws it away, so it was only compared in its place between its neighbors.
- Saves of consoles, and the file of F4SE beside a save.
- Nothing was loaded into a running game, and no save that we wrote was given to the original. They are the same bytes, so there is nothing to see yet.
- `f4 inspect` has a test for its dates only. It was run on the saves by hand.

## Ledger

47 rows, by `cargo xtask mark -` with these lines (columns separated by tabs):

```text
ported	f4_formats::save::read_header crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_header_and_plugins	0x140ce9160
ported	f4_formats::save::text crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_header_and_plugins	0x140d06c40
ported	f4_formats::save::text crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140cda100
ported	f4_formats::save::block crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_header_and_plugins	0x140d06a10 0x140d06a60
ported	f4_formats::save::Picture::size crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_header_and_plugins	0x140cdacc0
ported	f4_formats::save::read_parts crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_contents	0x140ce4b20
ported	f4_formats::save::read_changed_form crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_contents	0x140d06370 0x140cd9ef0
ported	f4_formats::save::read_changed_form crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140d0aa30
ported	f4_formats::save::ChangedForm::unpack crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_contents	0x140d06530 0x140cff7a0
ported	f4_formats::save::read_history crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_contents	0x140ce9e10
ported	f4_formats::save::kind::Kind::from_number crates/f4-oracle/tests/saves.rs::kinds_have_the_numbers_of_the_game	0x140cff550
ported	f4_formats::save::kind::Kind::from_tag crates/f4-oracle/tests/saves.rs::kinds_have_the_numbers_of_the_game	0x140cff580 0x140cff5f0
ported	f4_formats::save::write::write_changed_form crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140d0a930 0x140cd9e60 0x140cd9e20 0x140cd9e40
ported	f4_formats::save::write::write_text crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140cda090 0x140d09b30
ported	f4_formats::save::write::write_numbers crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140cdb3e0
ported	f4_formats::save::write::write_block crates/f4-oracle/tests/saves.rs::saves_are_read_and_written_again	0x140d09960
ported	f4_save::buffer::FormNumbers::decode crates/f4-oracle/tests/saves.rs::three_bytes_stand_for_the_same_form_as_in_the_game	0x140cff490 0x140cdb310
ported	f4_save::buffer::FormNumbers::encode crates/f4-oracle/tests/saves.rs::three_bytes_stand_for_the_same_form_as_in_the_game	0x140cff4e0 0x140cdb160
ported	f4_save::buffer::Reader::form crates/f4-oracle/tests/saves.rs::three_bytes_stand_for_the_same_form_as_in_the_game	0x140d06bc0
ported	f4_formats::reader::Reader::read crates/f4-oracle/tests/saves.rs::the_game_reads_the_same_header_and_plugins	0x140d06e20
merged	0x140cd9ef0	0x140cd9f80
merged	0x140cd9e60	0x140cd9ed0
generated	f4_formats::reader::Reader	0x140d069a0 0x140d069d0 0x140d07050
generated	f4_save::buffer::FormNumbers	0x140cdaf60 0x140cdafb0
generated	f4_formats::save::ChangedForm	0x140d06340
crate	std	0x140cda3e0 0x140cda4c0 0x140cda530 0x140cda570 0x140cd9e10 0x140d06b20 0x140d06af0
crate	flate2	0x140d048d0 0x140d04cc0
```

Not marked, as only a part of them is done: `LoadGame` and `SaveGame` (what happens to forms), `LoadPluginList` (looks the plugins up), `BGSSaveLoadFormIDMap::Load` (changes the numbers to those of the load order), `LoadGameHeader` (tells the loading menu the level), and `BGSSaveFormBuffer::Save` (compresses).

## Slices that should follow

1. **Numbers of variable size** for `f4_save::Reader` and `Writer`: nearly all contents use them, and they are not there yet.
2. **The numbers of a save in today's load order** (`GetConvertedFormID`), with what to do about plugins that are missing.
3. **ACHR and REFR**: 82 % of all changed forms and 96 % of their bytes. First what both share. Then NPC_ and QUST. INFO has no contents at all, so its bits are all there is.
4. **The scripts** (1001), which the script machine needs, and which is the largest part of every save.
5. Global data that is small and stands alone: globals (3), statistics (0), the place of the player (1).
6. Writing: compressing contents, and collecting the header.
