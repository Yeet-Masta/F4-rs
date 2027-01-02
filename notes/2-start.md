# 2-start: `f4` starts as the game does (P1b)

No new package: `f4-oracle` uses `anyhow` in its tests, which the workspace has.

Outside of the paths of the brief:

- `crates/f4/src/view.rs`: where the game is comes from the options, and lines about problems are printed.
- `crates/f4/src/view/window.rs`: the window gets its size from the preferences.
- `crates/f4-oracle/Cargo.toml`: `anyhow` for tests. `crates/f4-oracle/tests/files.rs`: `Files::add_plugin` cannot fail any more.

## Result

**`f4 view [<Data folder>] <cell> <picture.bmp>` and `f4 walk [<Data folder>] <cell>`**

- Without a `Data` folder, the game is the one in the current folder, beside the program, or in a library of Steam (`settings::folders::find_game`). With one, everything works as before.
- They read the player's settings, `Plugins.txt`, `Fallout4.ccc`, the archives that the settings name, those of add-ons, creations and mods, loose files, and texts and voices in the player's language.
- `--settings <folder>`, `--plugins <folder>` and `--language <name>` win over what is found.
- What is missing or broken is left out, with a line such as `problem: /games/Data/Mod.esp: it needs Other.esm, which is not there or cannot be loaded`. Only without `Fallout4.esm` the program stops.
- The window has the size of `iSize W` and `iSize H`, and follows `bFull Screen`, `bBorderless` and `bMaximizeWindow`. **There is no quality to choose yet**: the renderer has nothing that can be turned down, and anisotropic filtering is fixed at 16 in `f4-render`.
- All of this is in `crates/f4/src/view/load.rs`: `Installed::find` finds and chooses, and `Game::load` then loads forms.

**`f4_platform::settings::current::CurrentSettings`**: settings while the game runs.

- `group`, `declare`: code says which settings it has, and gets their values.
- `get`, `set`: one setting by name. `set` is what `Utility.SetINIBool`, `SetINIInt`, `SetINIFloat` and `SetINIString` do, with the original's messages. The binding for scripts itself is not there.
- `console_get`, `console_set`, `refresh`, `save`: `GetINISetting`, `SetINISetting`, `refreshini`, `saveini`, with the lines that the console shows. There is no console yet.
- `watch`, `update`: whoever has to hear of a change keeps a `Watched` group and asks for news. This takes the place of `SettingHandlerMap`, without functions that are kept somewhere.

**One function looks for names in any case:** `files::find`, with `find_file` and `find_folder` for one kind. Of several names that only differ in case, the exact one counts, or else the first by name.

## What was found out

`Files` did these wrong, and DECISIONS.md (M3, "File lookup") says the first one wrong too:

1. **Without `bInvalidateOlderFiles`, a loose file counts only if its folder is in `sResourceDataDirsFinal`.** It does not help that no archive has it: `BSResource::GetOrCreateStream` does not look on the disk then. `BSResource::Exists` does, so such a file is seen but cannot be read.
2. **An archive that the settings name twice, or that a plugin has as well, is added twice,** and the later place counts.
3. **The archives of a plugin in `Plugins.txt` are added even if the plugin itself is not there.**
4. **In the two lists of folders, only what is in front of the last backslash counts.** `STRINGS` without one is the whole `Data` folder, and so is nothing between two commas, and an empty `sResourcePrefixList`.
5. Voices of plugins were never added by `f4 view`, and come after loose files.

More about the start:

- `Fallout4.ccc` is looked for in `Data` first, then beside the game.
- If nothing in `Plugins.txt` can be turned on, the game turns on `Fallout4.esm` itself.
- **If a plugin needs one that in turn needs one that is missing, the game loads nothing at all.**
- Of two plugins with the same time, the one with the last name is first.

**`LoadOrder` in `f4-forms` is wrong in one rare case** (not my file): the game puts its plugins in order twice, and the second time begins with the first result. This only matters if a master builds on a plugin that is no master, which the Creation Kit does not make. 1 of about 2,500 made-up cases has another order then. The test compares only which plugins are loaded in such a case (`has_odd_master`).

**The stand-in for `strtoul` in `f4_oracle::imports`** (not my file) gives the largest number for one below 0. Microsoft says that it is negated. The test leaves these out.

## Proof

`crates/f4-oracle/tests/start`:

- **C1, `the_same_plugins_and_files_are_found`:** the game's own code runs with a made-up disk (23 functions of Windows, in the test itself, so `imports.rs` is unchanged). It reads `Fallout4.ccc`, finds add-ons, adds archives and folders, lists the plugins, puts them in order, and reads `Plugins.txt`, up to the end of `TESDataHandler::CompileFiles` before the forms. Then eight files are looked up and read in both. Made up are plugins with masters, flags, versions and times, both lists, archives, loose files and 11 settings. 256 cases run by default, and 10,000 were run.
- **C1, `plugins_with_the_same_time_are_in_the_same_order`.**
- **C1, `the_console_and_scripts_do_the_same`:** the game's own commands and script functions against ours, for random settings out of its 2,300, with the lines that they show. Then both read files again and save. 40 cases with 100 steps each by default, and 3,000 were run.
- **C1, `the_settings_at_the_start_match`:** names, types and defaults of the settings that `load.rs` declares.
- Plain tests with made-up folders in `f4-platform` and `f4`, which CI runs.
- By hand: `f4 view` draws a room of the game without and with `--settings`, and `f4 walk` opened a window of 900 x 500 on a screen without a monitor (Xvfb) when `Fallout4Prefs.ini` said so.

**Planted errors:** 18, and a test failed for each. Plain tests missed 3, which the game found: plugins before creations, voices for the first plugin, and `bAutoloadDLC` without effect. The comparison with the game first missed 2, and was made better: loose files that are always found, and the order of plugins with the same time. It still misses 1, which plain tests find: `refreshini` with the files of plugins.

## Not tested

- The owner's mods and settings: none were there. Nor was Windows itself, or a real installation of Steam.
- Archives with textures: the game keeps those in another list, whose start needs more of the renderer. That loose textures always win is from the source, as before.
- `settings_files` has one test that needs Wine, which this machine does not have. The code that it tests (`ini.rs`) did not change.
- Numbers that are too large, typed into the console: the original uses Microsoft's library, where they become the largest one. Linux stands in for it in the test and does something else, so this follows Microsoft's documentation.

## Not done

- `sTestFile1` to `sTestFile10`: if one of these is set and there, the original ignores `Plugins.txt`. They are for people who make mods.
- The original also finds loose files beside `Data` and not only in it, if `bInvalidateOlderFiles` is on.
- Geometry in files of its own (`.csg`, `.psg`, `.cdx`), and `Fallout4 - Nvflex.ba2`.
- On Linux, a mod can have both `Meshes` and `meshes`. One of them is used.

## Rows for CHANGES.md

| The original | Here | Who could notice | Test |
|---|---|---|---|
| Loads nothing if a plugin needs one that in turn needs a missing one, or if all that are chosen are for a newer version | Leaves out what cannot be loaded, says why, and loads the rest | Who has broken mods | `what_is_missing_or_broken_does_not_stop_the_rest`, `the_main_plugin_is_always_loaded` in `crates/f4/src/view/load.rs` |
| Never ends if plugins build on each other in a circle | They are left out | The same | `what_is_missing_or_broken_does_not_stop_the_rest` |
| Needs the texts of a plugin in the player's language, and uses memory that is not there without them | Uses the English ones, or none | Who plays in another language with mods that do not have it | `texts_are_in_the_language_or_else_english` |
| The console's `saveini` writes all settings into the file that was read last: that of the last plugin, or `Fallout4Custom.ini` | Writes only what has changed, into `Fallout4.ini`, or into `Fallout4Custom.ini` if that has the line, as it would win | Who uses `saveini` | `changes_are_written_into_the_right_file` in `crates/f4-platform/src/settings/current.rs`; the original's file in `the_console_and_scripts_do_the_same` |
| A color that somebody types without transparency becomes invisible in memory, and opaque when read from a file | Opaque | Nobody is known | `the_console_answers` |

For DECISIONS.md, in "File lookup": "A file that is not in the index is still looked for in `Data`, so new loose files work without `bInvalidateOlderFiles`" is wrong, see 1 above.

## Ledger

```bash
S="crates/f4-oracle/tests/start/main.rs::the_same_plugins_and_files_are_found"
C="crates/f4-oracle/tests/start/console.rs::the_console_and_scripts_do_the_same"
W="crates/f4-platform/src/settings/current.rs::whoever_watches_hears_of_changes"
cargo xtask mark ported "f4_platform::files::read_creations $S" 0x14292be40 0x14292b9c0
cargo xtask mark ported "f4_platform::files::Files::add_all $S" 0x140d3ef60 0x140d3f290 0x140d41f30 0x141b7d100
cargo xtask mark ported "f4_platform::files::Files::add_archives_of $S" 0x14011d180
cargo xtask mark ported "f4_platform::files::Files::add_plugin $S" 0x14011d410
cargo xtask mark ported "f4_platform::files::Files::archives_of_add_on $S" 0x14292bc20 0x14292caf0 0x14292cb10 0x14292ccc0
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::console_get $C" 0x1404f1d10
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::console_set $C" 0x1404f1fa0
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::refresh $C" 0x14051e470
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::save $C" 0x14051fb80
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::set $C" 0x141451f60 0x1414520a0 0x1414521e0 0x141452320
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::find $C" 0x140516d70
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::change $C" 0x141c91f50
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::watch $W" 0x141c91bd0
cargo xtask mark ported "f4_platform::settings::current::CurrentSettings::update $W" 0x141c91e10
cargo xtask mark dropped "who no longer watches settings drops its group" 0x141c91d60
cargo xtask mark dropped "the list of creations is a list that its caller has" 0x14292ba90 0x14292bb30
T="crates/f4/src/view/load.rs::texts_are_in_the_language_or_else_english"
cargo xtask mark ported "f4_platform::files::Files::add_archive $S" 0x141b7d900 0x141b7d970
cargo xtask mark ported "f4_platform::files::items $S" 0x141b7d9d0 0x141b7da00 0x141b7fb70 0x141b7fcc0
cargo xtask mark ported "f4_platform::files::Files::add_all $S" 0x141b7db30 0x141b7fa20
cargo xtask mark ported "f4_platform::files::Files::read $S" 0x141b7d440 0x141b7ec90
cargo xtask mark ported "f4_platform::files::Files::exists $S" 0x141b7d650
cargo xtask mark ported "f4_platform::files::Files::add_loose $S" 0x141b7da70 0x141b7dfd0
cargo xtask mark ported "f4::view::load::Installed::texts $T" 0x1401b3db0
cargo xtask mark ported "f4::view::load::Installed::texts_in $T" 0x1401b5780
```

`Main::StartUp` (0x140d360a0) stays `todo`: it also starts all that the game has, which comes with each part.

## Slices that should follow

1. The console, with these four commands, and the bindings of `Utility.SetINI...` for scripts. Both only need `CurrentSettings` in `Game`.
2. `LoadOrder`: put plugins in order twice, as above. `crates/f4-oracle/tests/start` can then compare the order in all cases.
3. Who has to hear of changes: settings about sound, eyes, faces and V.A.T.S. have handlers in the original. Each belongs to its part, as a `Watched` group.
4. Settings for quality, once the renderer has something to turn down: `iMaxAnisotropy`, shadows, distances.
