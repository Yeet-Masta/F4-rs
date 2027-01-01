# 1-drops2: the rest of Bethesda.net, and mods on the disk (D2)

Dependency: `f4-platform` uses `encoding_rs` now, which the workspace has already and HANDOFF.md section 4 names. Nothing new from outside.

## Dropped

2,860 rows that were `todo`, with the reason of D1, "no Bethesda.net (the owner)":

| Ledger | Rows | Which |
|---|---:|---|
| `bsplatform` | 2,400 | all that were `todo`, but for `compress2` |
| `bsscript` | 434 | `BSScriptObjectBindPolicy*` from 0x142674990 to 0x1426e1350, and 0x142b462b0 and 0x142b47140 |
| `CryptLibrary` | 26 | all that were `todo` |

**The check.** Each instruction of the code was disassembled, and all that name one of these functions were looked up, whether they call it, jump to it or take its address. A scan of each byte came first. What only the scan saw was disassembled once more from the start of its function: 240 pairs, none of them real. Code that belongs to no function (2,656 places, nearly all for exceptions) was assigned to its function by the tables for exceptions.

- From outside of Bethesda.net, they are used by functions among the 92 of DECISIONS.md, by three functions that nothing refers to (0x1412a3510, 0x1412a3560, 0x1412a4130), and by ActionScript's `ByteArray.compress`, which calls `compress2`. That one stays `todo`.
- One jump to `InitSDM` stands alone at 0x140d3fae0, and nothing refers to it.
- 855 pointers to them are in 157 tables. 156 are used only from inside. The last is the list of what runs when the game starts.
- An address that is computed while the game runs would not be seen. The source shows none.
- 50 random rows each of `bsplatform` and `bsscript` were read, and all 26 of `CryptLibrary`. All belong to the service, to its library, or are containers and pointers for their types.

**Left `todo`:** `cipher_is_valid`, 0x1426e2110, lies behind the range of the brief. Only three functions call it, and they are dropped now, so it can go too. The real `ObjectBindPolicy` begins behind it, at 0x1426e2140.

## Mods on the disk

- **`f4_forms::load_order::Library`** lists the plugins of mods in their order, each with whether it is on, off, or needs a plugin that is not there. It turns on and off one plugin, all of a mod, or all there are, moves a plugin, and gives the text for `Plugins.txt`.
- **`f4_platform::mods`** reads and writes `Plugins.txt`, reads a manifest, and lists the files to delete for a mod (`files_of_mod`). It deletes no files of mods itself.
- `LoadOrder::new` and `Library::new` share the code that puts plugins in order. What `LoadOrder::new` does did not change.

What was found out, beyond group 5 in DECISIONS.md:

1. **Manifests are not text with a path per line,** as DECISIONS.md says. Each path has its length in front, in two bytes. The paths begin in the folder of the game: `Data/Mod.esp`.
2. **The movie decides the order in `Plugins.txt`.** The game lists the plugins as Windows gives them, and the movie sorts that list at once (`sortModsFunc`): by `sortIndex`, the place in the load order, and those without one behind, by name. The game then writes the list in this order. This was read in the movie of the owner's game.
3. In the menu one can move a plugin up and down. When that is done, the movie calls `onLibraryReorderComplete`, and the game writes the list as it is. `Library::move_to` is for that.
4. After each change the game sorts its plugins again by the file. So the caller should write the file, and then make a new `Library`.
5. What is left out of the file: the main plugin, add-ons, creations, each plugin that builds on no other, and each whose name contains `Fallout4.esm`. Without any mod there is no file.

### Decisions

- **Turning off what needs a missing plugin is not a step of its own.** `Library::new` does it, as the original does when it starts. So nobody can forget it.
- **The text is in the encoding of western Windows, as the original reads it.** If a name has other letters, the whole file is UTF-8, which our reader knows. The original could not name such a plugin at all in western Windows.
- **The new file is written beside the old one first,** so that a full disk does not cost the old one.
- **Nothing outside of the game's folder is listed for deletion,** whatever a manifest says.

## Proof

Ten tests against the game's own functions (C1), in `crates/f4-oracle/tests/load_order.rs` and `mods.rs`. They need the executable only. Each also ran with 10,000 cases. No file of a real game is touched: the game gets `Plugins.txt` and manifests from memory, and our side works in folders for temporary files.

| Test | The game's function |
|---|---|
| `the_file_is_written_as_in_the_game` | `PluginsFile::WriteOut`, byte for byte, with its own check for add-ons and creations |
| `the_order_matches` | `SortAndLoadPluginsFromPluginsFile` with `CollectFiles`, and `CanInstallPlugin`. Until now `LoadOrder::new` had only tests of its own for `Plugins.txt` and creations |
| `plugins_without_their_masters_are_turned_off` | `FixModDependencies` |
| `plugins_of_manifests_match` | `GetPluginFilesFromManifest`, also for files that are cut off |
| `the_same_files_are_deleted` | `DeleteFilesUsingManifest` |
| `the_manifest_of_a_plugin_matches` | The function that looks for a plugin in each manifest |

`Plugins.txt` that is read and written again is the same, as text in the test above and in bytes in `the_file_keeps_its_bytes`. The exception is a master that builds on a plugin that is none: the order then changes each time, in the game too.

**Planted errors:** 21, one at a time. All were found. Two of them, about manifests, only the game found at first, so a test that CI runs was extended:

| In | Planted | By the game | By tests that CI runs |
|---|---|---|---|
| `Library` | the star on the wrong plugins; plugins without masters in the file; creations listed; the header without its last line break | yes | yes |
| | what cannot be used listed first; what cannot be used can be turned on; only the exact name counts as the main plugin; moving goes one too far | no | yes |
| The order | plugins of the file not first; names compared with their case; creations before add-ons; plugins without their masters count as listed | yes | yes |
| Manifests | one byte for a length; a file listed twice; the last of both kinds of slash; no `.esl`; the manifest itself stays | yes | yes |
| Files | paths may leave the folder; UTF-8 in any case; the old file stays without mods; the archive with textures stays | no: these are ours, or without a manifest | yes | yes |

### Not tested

- Against a running game, or with real mods, a real `Plugins.txt` or a real manifest: there are none here. The format of manifests comes from the function that reads them.
- On Windows. There, a file that is marked as read-only is deleted by Rust's library only on newer systems.
- The list of plugins (`PopulateLibraryPluginList`) against the game, as it fills objects of the movie. What it leaves out follows the C++ and has a test of its own.
- The plugin with its two archives, if no manifest has it, follows the C++ and has a test of its own.
- In encodings of Windows other than the western one, the original reads other letters than we do.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Mods that Bethesda has banned | Turns off their plugins when the game starts | Has no such list | Nobody: the service gives none | None |
| A plugin that builds on one of a mod which is deleted by its manifest, in the list of mods | Keeps its star in `Plugins.txt` until something else is changed after the next start. It is not loaded | Loses the star at once, as in the original's other ways to delete a mod | Who puts the deleted mod back by hand at once | `plugins_without_their_masters_are_turned_off` in `crates/f4-oracle/tests/load_order.rs` |
| A manifest with paths that lead out of the game's folder | Deletes those files | Leaves them out | Nobody, as far as known | `a_mod_has_the_files_of_its_manifest` in `crates/f4-platform/src/mods.rs` |
| Names of plugins in `Plugins.txt` with letters that western Windows does not have | Cannot name them | Writes the file in UTF-8 | The original and old tools would not read such a name. Without one nothing changes | `the_file_keeps_its_bytes` in `crates/f4-platform/src/mods.rs` |

**Found, and kept,** as `Plugins.txt` is locked: a plugin that builds on no other is never written into the file, so turning it on has no effect.

## Ledger

Besides the dropped rows:

The commands, with the same reason or proof as the second argument:

```bash
cargo xtask mark dropped "no Bethesda.net (the owner)" <the 2,860 addresses>
cargo xtask mark ported "f4_forms::load_order::library::Library::to_text crates/f4-oracle/tests/load_order.rs::the_file_is_written_as_in_the_game" 0x140046330
cargo xtask mark ported "f4_forms::load_order::library::Library::new crates/f4-oracle/tests/load_order.rs::plugins_without_their_masters_are_turned_off" 0x140b74050
cargo xtask mark ported "f4_forms::load_order::library::Library::new crates/f4-oracle/tests/load_order.rs::the_order_matches" 0x140b64cf0
cargo xtask mark ported "f4_forms::load_order::LoadOrder::new crates/f4-oracle/tests/load_order.rs::the_order_matches" 0x140117d80 0x140046610
cargo xtask mark ported "f4_platform::mods::Manifest::plugins crates/f4-oracle/tests/mods.rs::plugins_of_manifests_match" 0x140b64670
cargo xtask mark merged "0x140b64670" 0x140b4b130
cargo xtask mark ported "f4_platform::mods::files_of_mod crates/f4-oracle/tests/mods.rs::the_same_files_are_deleted" 0x140b648d0
cargo xtask mark ported "f4_platform::mods::files_of_mod crates/f4-oracle/tests/mods.rs::the_manifest_of_a_plugin_matches" 0x140b74330
```

- 0x140b4b130 is the same code for the Creation Club, instruction by instruction.
- `SortAndLoadPluginsFromPluginsFile` and `CollectFiles` were `ported` before, and have a proof now.

- `InstallMod*`, `UninstallMod*`, `DisableAllMods`, `SetLoadedPlugins`, `PopulateLibraryPluginList`, `DoDeleteModFromLibrary` and `DoDeleteAllMods` stay `todo`. They belong to the menu: they take objects of the movie. What is left of them is to call the functions above.
- `IsDLCMasterFile`, `IsCCFile` and `IsDLCMasterOrCCFile` stay `todo`, as no function of ours answers that question alone yet.

## The rules of `rust-port` that were checked

The whole diff was read against `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `conv-`, `doc-`, `num-`, `mem-`, `coll-`, `test-`, `unsafe-`, `proj-`, `lint-` and last `anti-`.

Repaired: the code that sorts plugins was about to be there twice and is now `Sorted` (`anti-over-abstraction` allows it, as it has two users). Turning on gave only the name of the plugin and now also what it lacks (`err-custom-type`, with the error that was there already). Two errors that only the game's tests found are found by tests beside the code too (`test-integration-dir`).

Left aside, with the reason:

- `coll-set-membership`: whether a plugin is an add-on or creation is looked up in a short list.
- `conv-fromstr-parsing`, `conv-tryfrom-fallible`: `Manifest::read` is called like all readers here, and cannot fail, as the original takes what it can read.
- `test-proptest-properties`, for `many_cases`: these tests make folders and plugins, so they run 256 cases. They passed 10,000 by hand.

## Slices that should follow

1. **M8, the menu for mods:** the bindings for the functions in the list above. `turn_on` says which plugin is missing, which the original's message does not.
2. **Loading the chosen plugins:** `f4 view` still calls `LoadOrder::new` without `Plugins.txt` and `Fallout4.ccc`. Both can be given now. Where the folder of `Plugins.txt` is on Linux has to be decided for that.
3. `cipher_is_valid`, as said above.
