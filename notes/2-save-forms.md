# 2-save-forms: what a save says about forms (V1b)

No new dependency.

## Result

- **`Reader::count` and `Writer::count`**: numbers of variable size. `text` beside them.
- **`f4_save::SavedPlugins`** converts the forms of a save to today's load order, with plugins that are gone, new, moved, made small or made ordinary.
- **`f4_save::ChangedObject` and `ChangedActor`** read all contents of a changed `REFR` or `ACHR`, and write them again. What both share is `ChangedReference`: flags, base, scale, extra data, inventory, animation. `Extra` knows 68 kinds of extra data.
- **What is not known yet stays as bytes**: `Block` for what physics and animations do, `Unread` with the bits that announce it, and `OnlyActor`, whose variants say with what the bytes begin.

## Proof

Seven tests in `crates/f4-oracle/tests/save_forms.rs`, all ignored, as they need the executable or saves, and 20 new ones in `f4_save` that need nothing.

- **B:** all 26,622 objects and 14,840 actors of the four saves are read to the last byte, and give the same bytes again.
- **B, where the unknown part of actors begins:** all 9,637 actors who think have an hour from -1 to 24 there. If a part in front of it were too long or too short, they would not.
- **C1:** the game writes and reads the same numbers of variable size.
- **C1:** `GetConvertedFormID` gives the same forms for a made-up load order, but for the fix below. The lists of slots are made by hand, as the function looks at nothing else.
- **C1:** the same kind of place for each combination of bits, and the same fields in it.
- **C1:** each kind of extra data is announced by the same bits as in the game's table.
- **C1:** the game's own `ExtraDataList::LoadGame` takes as many bytes as we do for 65 of the 68 kinds, for made-up contents of up to 40 sorts each. The other three (0x2d, 0x34, 0xa1) need an actor or a list of crimes that is not there. Real saves have them.
- **C1:** the bits of bases of actors have names in the game exactly where they have some here.

Most fields are plain copies, so a wrong *meaning* gives the same bytes. Meanings are from the C++, and where it does not tell, the documentation says so.

## Read completely, by kind and bit

The bits that do not occur are left out. "Game only" and "item" announce extra data of many kinds.

| Bit | What (object / actor) | REFR | ACHR |
|---:|---|---:|---:|
| 0 | flags of the form | 16,645 of 16,645 | 1,360 of 1,360 |
| 1 | moved | 1,846 of 1,846 | 5,090 of 5,090 |
| 2 | moved by physics | 11 of 1,385 | 0 of 62 |
| 3 | another cell | 17 of 17 | 422 of 422 |
| 4 | scale | 20 of 20 | 14 of 14 |
| 5 | inventory | 527 of 527 | 3,521 of 3,521 |
| 6 | owner | 55 of 55 | - |
| 7 | base | 96 of 96 | - |
| 8 | links | 412 of 412 | 166 of 166 |
| 9 | workshop | 2 of 2 | - |
| 10 | item / life | 1,736 of 1,736 | 331: no part of its own |
| 11 | ammunition / package | 4 of 4 | 119 of 119 |
| 12 | lock / merchant container | 141 of 141 | - |
| 17 | teleport / lost limbs | - | 9 of 9 |
| 18 | (none) / leveled actor | - | 11,427 of 11,427 |
| 23 | open / permanent values | 59 of 59 | - |
| 25 | promoted | 14,653 of 14,653 | 4,853 of 4,853 |
| 27 | leveled inventory | 418 of 418 | 2,860 of 2,860 |
| 28 | animation | 0 of 2,183 | 0 of 61 |
| 29 | encounter zone | - | 264 of 264 |
| 31 | game only | 7,488 of 7,488 | 4,338 of 4,338 |

- **Physics and animation** are blocks with their size in front, and are kept as such. 11 of the blocks of physics are empty.
- **Of the 14,840 actors, 164 are read completely.** 9,637 think, and what stands behind that (also the state of their body) is bytes. 5,039 do not think but have a controller for movement, and only what stands behind that is bytes. None fights without thinking.
- The other kinds of forms stay whole as bytes, as before.

## Decisions

- **Structs are declared with their fields in the order of the file**, by a macro as for meshes and materials, so reading and writing cannot differ.
- **If one kind of extra data is not known, the whole list and all behind it stays as bytes.** Its end cannot be found. No real save has that.
- **Layouts from 66 on.** Older ones differ in parts that are read here (the newest difference, in workshops, is 66), and there is no real file to try. They are an error.
- **Left-over memory is kept.** Three structs have bytes that the original never filled. They are named `unused`, and only there so that the same bytes come out.
- **A number of a size that does not exist is an error.** The original takes it for 0 and reads on at the same place.
- **The bits are not stored in `ChangedObject`.** Whoever writes one gives them, as with `Changed::changes`. `Extra::changes` says which ones extra data needs.
- `Changed` in `change.rs` was not touched. An implementation can use these types inside of `load` and `save`, but `load` has to be given the rest of the data.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Forms of a small plugin in a save that is an ordinary one now | Leaves the old place among the small ones in the number, and finds no form or a wrong one, unless it was the first of them | Finds the form | Who takes the small flag from a plugin in the middle of a game | `forms_move_with_their_plugins_as_in_the_game` in `crates/f4-oracle/tests/save_forms.rs` |
| A number of variable size from 2^30 on | Writes nothing, which breaks the save | Writes the highest that has room | Nobody: no list is that long | `a_number_takes_as_many_bytes_as_it_needs` in `crates/f4-save/src/buffer.rs` |

For "Found, and not changed yet":

| What | Why it waits |
|---|---|
| The leveled list that an item comes from (extra data 0x2e): the original saves its plain number and never converts it, so it is another form once the load order changed | Whoever loads references has the `SavedPlugins` to convert it with, and has to do it |

## Not tested

- Layouts before 68, and a list of extra data with a kind that is not known, other than made up by hand.
- 18 of the 68 kinds of extra data occur in none of the saves. Their sizes are those of the game, their meanings are only read from the C++.
- Conversion with a real save and a really changed load order. Nobody has given us such a pair.
- Nothing was put into a running world, and no save that we wrote was given to the original. They are the same bytes.

## Ledger

19 rows, by `cargo xtask mark -` with these lines (columns separated by tabs):

```text
ported	f4_save::buffer::Writer::count crates/f4-oracle/tests/save_forms.rs::numbers_of_variable_size_are_those_of_the_game	0x140d09c70
ported	f4_save::buffer::Writer::count crates/f4-oracle/tests/save_forms.rs::references_are_read_and_written_again	0x140d09d80
ported	f4_save::buffer::Reader::count crates/f4-oracle/tests/save_forms.rs::numbers_of_variable_size_are_those_of_the_game	0x140d06dc0
ported	f4_save::buffer::Reader::count crates/f4-oracle/tests/save_forms.rs::references_are_read_and_written_again	0x140cda040
ported	f4_save::buffer::Reader::text crates/f4-oracle/tests/save_forms.rs::references_are_read_and_written_again	0x140d06d40
ported	f4_save::buffer::Reader::version crates/f4-save/src/reference.rs::broken_data_is_an_error	0x140d06520 0x140d06ba0
ported	f4_save::buffer::Writer::form crates/f4-oracle/tests/save_forms.rs::references_are_read_and_written_again	0x140d09a20 0x140d09aa0
ported	f4_save::buffer::Writer::bytes crates/f4-oracle/tests/save_forms.rs::references_are_read_and_written_again	0x140d09eb0 0x140d0a090
ported	f4_save::plugins::SavedPlugins::convert crates/f4-oracle/tests/save_forms.rs::forms_move_with_their_plugins_as_in_the_game	0x140cde410
ported	f4_save::plugins::SavedPlugins::convert_all crates/f4-save/src/plugins.rs::forms_that_are_gone_keep_their_places	0x140cdb4d0
generated	f4_save::buffer::Writer	0x140d098b0 0x140d098d0 0x140d0a110 0x140d0a2a0
dropped	a list is written once its length is known, so nothing has to make room for it afterwards	0x140d09c10 0x140d0a220
```

Not marked:

- `LoadGame` and `SaveGame` of references, actors and extra data: they also change or look at living objects, which are not there yet. The layouts are done, so what is left is small.
- `GetInitialDataType` and `LoadInitialDataStruct`: the three kinds of places for cells are missing.
- `LoadPluginList`: the player is not told yet which plugins are missing.

## Slices that should follow

1. **What actors think** (`AIProcess::SaveGame`), with their packages and procedures: two thirds of all actors, and most bytes of a save apart from scripts.
2. **The controller for movement** (`MovementControllerNPC::SaveGame`): another third, and then these actors are complete.
3. **The blocks**: physics (`SaveHavokData`) and animations (`SaveAnimation`).
4. **NPC_**: `ChangedBaseActor` has all parts but the face. Then QUST, CELL with its own places, FLST and LVLI, which are small.
5. Kinds of extra data that no save had and that are left out: 0x16, 0x19 to 0x1b, 0x26, 0x32, 0x44, 0x45, 0x4d, 0x65, 0x67, 0x68, 0x6c, 0x6f, 0x78, 0x82, 0x98, 0x9c, 0x9d, 0xa4, 0xa9, 0xac, 0xae, 0xaf, 0xbd, 0xc3, 0xc4, 0xc8.
6. References in the world: loading these types into `f4_world`, which also decides what happens to those whose base is gone.
