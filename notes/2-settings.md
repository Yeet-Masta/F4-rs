# 2-settings: files with settings (P1a)

Dependencies: `f4-platform` uses `encoding_rs`, which HANDOFF.md section 4 names, and `thiserror` and `f4-core`, which the workspace has. Nothing new in `Cargo.lock` but these lines.

Outside of the paths of the brief: `mod settings` in `crates/f4-platform/src/lib.rs`, its `Cargo.toml`, and `crates/f4-oracle/windows/read_settings.rs`, the program that asks Wine. `f4_core::settings` did not need a change.

## Result

- **`f4_platform::settings::SettingsFiles`** reads `Fallout4.ini`, `Fallout4Custom.ini`, `Fallout4Prefs.ini` and the files of plugins, and gives their values to groups of `settings!`: `group::<T>()`, or `apply` for a group that already has the values of plugins (`GameSettings::group`). `text` and `color` are for the two kinds that groups do not have. `archives` fills `files::Settings`.
- **`save`** writes the preferences of a group into `Fallout4Prefs.ini`.
- **`settings::ini::IniFile`** is one file: `get`, `set`, and everything else in it stays as it is.
- **`settings::folders::Folders::find`** finds settings, saves and `Plugins.txt`: on Windows by asking it; on Linux in the prefix that `WINEPREFIX` names, in Steam's prefix for the game (`steamapps/compatdata/377160/pfx`), or else in `~/.local/share/Fallout4`.
- **`settings::prepare`** is for somebody without any files: it makes the folder and copies `Fallout4_Default.ini`, as the game does. Without that file too, all settings have their defaults.

Nobody calls it yet: `f4` still uses `files::Settings::default()`. `crates/f4` was not among the paths.

## How the original does it

| Kind | Files in this order, the last one wins |
|---|---|
| `Ini` | `Fallout4.ini`, `Fallout4Custom.ini`, then `Data\<plugin>.ini` in the order of `Plugins.txt` |
| `Preferences` | `Fallout4.ini`, `Fallout4Prefs.ini` |
| `Game` | none, only `GMST` of plugins |

- **`Fallout4Custom.ini` and the files of plugins cannot change a preference.** The console's `refreshini` reads preferences only from `Fallout4Prefs.ini`.
- **Plugins:** only those with a star in `Plugins.txt`, in the order of that file and not in the load order. Official add-ons have no say, unless the file lists them. The name ends at the first `.esp` in it, or else `.esl`, or else `.esm`.
- **A line:** blanks around names and values do not count, nor upper and lower case, nor one pair of quotes around the value. The first section and the first line of a name count. `; note` behind a value is part of it, which numbers do not mind.
- **Whole numbers:** what is no number is 0, so `bSomething=true` turns it off. `0x`, `0o` and `0b` work. Too large ones lose their highest bits. A name with nothing behind it changes nothing.
- **Floats:** what is no number changes nothing. Each file without the setting rounds it to 6 decimals.
- **Text:** at most 1,023 letters. Texts of the section `LANGUAGE` come from the section with the name of the language, such as `[de]`.
- **The first letter:** `b`, `i`, `u`, `f`, `s`, `c` (8 bits with a sign), `h` (read like `i`), `r` and `a` (three and four numbers). Names without a colon are in `[MAIN]`.
- **Two settings with the same name:** there are 14 pairs. The game adds only the first one to its collection, so the second always has its default. Do not declare it with `settings!`, but as a constant: `fPipboy3DItemScreenPosX`, `PosY` and `Scale`, `uMaxClothCount`, `fUIPowerArmorGeometry_TranslateX`, `Y` and `Z`, `fLoadingModel_MouseToRotateSpeed`, `MinScreenThresholdX` and `MaxScreenThresholdX`, `uMainMenuMusicAttnmB`, `sMenuNewGameSoundFile`, `fMaxDistanceMoved`, `fTessFactorMaxDistanceScale`. The second is the one at the higher address. `Game::settings` cannot tell them apart.
- **Written** are all preferences, when the player leaves the menu of settings, turns survival on or off, and when the game ends. Floats get 4 decimals.
- **The registry** has one setting, `sBasePath`. It is dropped.

## Proof

`crates/f4-oracle/tests/settings_files.rs`:

- **C1:** the game's own `Main::PickIniFile`, and the part of `Main::StartUp` that reads settings, run with eight made-up files and `Plugins.txt`. All 2,348 settings that it reads are the same here. Then its own collection writes the preferences, and our file gives the same values. The test plays Windows (11 functions, in the test itself, so `imports.rs` is unchanged).
- **Wine 9.0** answers 4,800 questions about 400 files with its own functions, and agrees with the part that plays Windows and with `IniFile`. It reads what we write, and we read what it writes.
- **Microsoft's `sscanf`:** the `MSVCR110.dll` of Visual Studio 2012, which the game uses, was asked about 20 texts with a small program in Wine. It finds 1 in `1e`, `1e+` and `1e+x`, as we do. Wine's own library and glibc 2.43 find no number there, and glibc of the cloud machines finds 1. So the stand-in for `sscanf` in the test cuts such a power of ten off first.
- 23 tests in `f4-platform` need nothing.

By hand, not as a test: built for `x86_64-pc-windows-gnu`, `Folders::find`, `prepare` and `read` work in Wine, which is how a prefix of Proton looks from inside.

**Planted errors:** 18, and each made a test fail. Among them: a wrong order of files, `Fallout4Custom.ini` for preferences, no rounding to 6 decimals, a text one letter longer, `c` without a sign, 3 decimals when writing, the last section instead of the first, colors in another order, numbers that stop at the limit.

- The comparison with the game missed two, which tests without the game found: a section that ends at the first `]`, and a new line in front of the last one of its section.
- The tests without the game missed one, which the game found: the order of `.esp`, `.esl` and `.esm` in a name with several of them.

## Not tested

- **Windows itself.** Wine is the witness for what Microsoft's documentation leaves open: `0x` and the like, quotes, which of two sections counts.
- A line with a name but no `=` above one with both: Wine then finds no value, and we find the second. `GetPrivateProfileInt` of Wine reads only 29 letters, and we read all.
- Settings of the owner: no file of a player was there to read. `Fallout4_Default.ini` is not among the private files either.
- A prefix whose documents were moved in Wine's registry, and prefixes of Heroic or Lutris without `WINEPREFIX`.

## For DECISIONS.md

- **`unsafe` in `crates/f4-platform/src/settings/folders/windows.rs`:** one call, `SHGetFolderPathW`, as the player can have moved the documents, for example into OneDrive. No crate for it, since HANDOFF.md names none. CI does not build it; `cargo clippy -p f4-platform --target x86_64-pc-windows-msvc` passes.
- **No `rust-ini`:** the quirks of Windows matter, and a file has to keep its comments.
- **Linux uses the files in Proton's prefix, not a copy**, so that the original and this program share settings and saves. Whoever does not want that passes another folder to `SettingsFiles::read`.
- **A group has whole numbers and floats only.** Texts and colors are read by name, as `Value` is shared and has no variant for them. The one preference that is a text, `sAntiAliasing:Display`, is therefore never written; its line stays.

## Rows for CHANGES.md

| The original | Here | Who could notice | Test |
|---|---|---|---|
| Writes all preferences, floats with 4 decimals, so `0.123456` in the file becomes `0.1235` | A line that already gives the value stays as it is, and settings that nobody declares are not touched | Nobody, or who compares files | `saves_preferences_only` |
| Windows takes out blank lines and notes behind sections and values when it writes | Only the value changes. A note behind that value is still lost | Who writes notes into the file | `changes_only_one_line` |
| A crash while the file is written can leave half of it | The old or the new file is there | | |
| Text in UTF-8 without a mark is read as Windows-1252 | Read as UTF-8 if it is valid | Who has letters beyond ASCII in texts | `knows_the_encodings_of_windows` |

Found and not ported: **the console's `saveini`** writes all settings of the kind `Ini` into the file that was read last, which is that of the last plugin in `Plugins.txt`, even if it does not exist. It should be `Fallout4.ini`.

## Ledger

```bash
cargo xtask mark ported "f4_platform::settings::SettingsFiles::apply crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x141c93410 0x140024ef0
cargo xtask mark ported "f4_platform::settings::SettingsFiles::read crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x140550400
cargo xtask mark ported "f4_platform::settings::SettingsFiles::add_plugins crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x140d41cb0 0x140d41dc0
cargo xtask mark ported "f4_platform::settings::SettingsFiles::save crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x140551a40 0x140026d30
cargo xtask mark ported "f4_platform::settings::store crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x141c93220
cargo xtask mark ported "f4_platform::settings::split crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x141c93810 0x141c93870
cargo xtask mark ported "f4_platform::settings::prepare crates/f4-oracle/tests/settings_files.rs::the_game_reads_and_writes_the_same" 0x140d3ec60
cargo xtask mark dropped "groups of settings hold their values; there is no collection to open, search or write" 0x140021d90 0x1400256f0 0x140022890 0x140024890 0x140024ee0 0x140025020 0x140026d20 0x141c937e0 0x141c937f0 0x1400200d0 0x1400215d0 0x1400219a0 0x140108d00 0x140024120 0x14010a0a0 0x140021580 0x140021730 0x140108b60
cargo xtask mark dropped "the registry of Windows; its one setting says where the game's folder is, which the program is told" 0x141cf7710 0x141cf7800 0x141cf7950 0x141cf79d0 0x140d4d290 0x140d47940 0x140d49420 0x140d4a8f0
cargo xtask mark dropped "does nothing on a PC" 0x140046d60 0x140046d80 0x140046d90
```

Main marked 0x140021580, 0x1400215d0, 0x140021730 and 0x1400219a0 as made by the compiler in the meantime. Its marks stay, so 11 rows are `ported` and 25 `dropped` here.

## Slices that should follow

1. Use it in `f4`: `Folders::find`, `prepare`, `read`, `add_plugins` with `Plugins.txt`, then `archives()` for `Files::add_all`, and the load order from the same `Plugins.txt`.
2. Settings at run time: `SetINISetting`, `GetINISetting`, `refreshini`, `saveini` of the console, `Utility.SetINI...` of scripts, and what has to hear of a change (`SettingHandlerMap`).
3. The size and place of the window (`iSize W`, `iLocation X` and so on) with the window. The original writes its place into `Fallout4Custom.ini` whenever it moves.
4. `Files::loose` and `folders::find_file` both look for a name in any case. One of them should do.
