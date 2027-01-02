# 2-flash-files: files, pictures, fonts and words for movies (M8.2, slice 3)

**New in `f4-flash`:** `png` 0.18.1 (HANDOFF.md, section 4) and `unic-langid` 0.9.6, whose type a trait of Ruffle has, as with `url`. Ruffle brings both already, so no package is new in `Cargo.lock`. Also `f4-platform` and `f4-ui`.

**Begins at** `claude/2-train13`.

## Result

```rust
let (shared, problems) = Shared::read(&files, "en", &plugins);      // once, when the game starts
let mut movie = Flash::open_with(path, &files.read(path)?, &shared)?; // for each menu
for request in movie.take_requests() {
    request.answer_from(&files, &pictures);
}
```

| File | What it does |
|---|---|
| `src/requests.rs` | `Shared`: fonts and words, read once for all movies. `Shared::read` says which files are missing or broken. `Request::answer_from` takes files from `f4_platform::files::Files`, and pictures from `Pictures`. Who imports a file that is on its way waits for the same answer |
| `src/fonts.rs`, `src/fonts/` | `Fonts`: what `FontConfig.txt` says, and its libraries. `Imports`: what the movies of one player import. `movie.rs` reads fonts out of movies, `desktop.rs` gives them to Ruffle |
| `src/pictures.rs` | `Picture`, plain pixels, and `Pictures`: lent by name, counted, until the last one takes them back |
| `src/texts.rs` | `Words`, a small trait: what to show for a text with `$`. `f4_ui::translate::Translations` has it. Reads the game's file and those of plugins |

`Flash::open` stays as it was, without fonts and words. `Flash::font` says which font texts get for a name.

**How a font is found,** as in `FontManager` and `MovieDefImpl::GetFontResource`:

1. In the movie with the text, then in each that it imports, in their order: a font with this name in the wanted style, or one that the movie exports by this name. `$CClub_Font` and `$Grognak` are only found this way.
2. What `FontConfig.txt` says for the name, in its libraries.
3. Both again, neither bold nor slanted.

## What other slices need to know

- **Menus import `fonts_en.swf` without naming anything.** So Ruffle gets an empty movie for it, and the font when a text asks. Whoever names something gets the whole library. No request comes for a library any more.
- **Letters go to Ruffle one by one** (`FontRenderer`), from fonts that are read once for all menus. Ruffle throws letters away that no text has had for a frame, and asks again. For `flash-draw`: then their shape is registered again. If that shows up in a measurement, keep them there.
- **`Pictures` is for what the game has as pixels.** Each load makes a `.png` without compression, as Ruffle takes only files. For the map of the Pip-Boy, or anything that is drawn anew, a texture of `wgpu` has to go to Ruffle without that way. That is for `flash-draw`.
- **`BSScaleformExternalTexture`** is whoever lends a picture: it takes back the last one before it lends another, and at its end. That stays with the menus that have one, so its rows are open.
- **Merging with `2-flash-movie`:** in `Flash::open` I add `Imports`, `with_ui`, and the words for `Program`; in `scaleform.rs`, which is theirs, the answer to `translate`, and that the movie is not compressed again, which took up to 100 milliseconds.

## Speed

Release, 4 cores in the cloud, from the archive to the first frame, the fastest of five. "Before" has neither fonts nor words.

| | Before | Now |
|---|---:|---:|
| The menu in the middle of 46 | 29 ms | 14 ms |
| `HUDMenu` | 49 ms | 23 ms |
| `StreamingInstallMenu` | 99 ms | 52 ms |
| `LevelUpMenu` | 186 ms | 71 ms |

**42 of 46 menus open in less than 20 milliseconds.** The others are the last three above and, by a hair, `MainMenu` (20.1). What is left is Ruffle's: 9 ms to make its own classes for each player, scripts of the HUD, and for the level-up menu 4.6 MB of shapes and unpacking them. The test counts the time that its own thread works, keeps the other tests of its program waiting, and wants 30 of 46, as the machine can have other work.

What made the difference: fonts read once (about 16 ms for each menu), and movies that are not packed again after `scaleform.gfx` is put in.

## Proof

| Test | What is the same |
|---|---|
| `all_menus_ask_for_the_same_and_get_it` in `crates/f4-oracle/tests/flash_files.rs` (C1) | 46 menus, 60 frames, both players: each file with its number of requests, now with fonts too; each text with `$` and what is shown for it; each font that the game's `FontManager` finds: its name, style and number of letters. In each movie that looks for a font, about 30 names more in all four styles |
| `pictures_are_lent_as_in_the_game` (C1) | 500 series of up to 40 steps with the game's `AddTexture`, `RemoveTexture` and `LoadProtocolImage`: names that differ in case, slashes or accents, and none at all |
| `files_of_a_mod_win` (C1 for files) | A folder with a mod: its texts, its fonts, and a movie that `MainMenu` loads win over those of the archive. The game's player asks for the same files then. Texts of a plugin add to those of the game and change none |
| `most_menus_open_in_less_than_20_milliseconds` | See above |
| `small_movie.rs`, two new tests, and one in `fonts.rs` | Without the game: a picture, a text, and a font whose width and height follow from the numbers in the file |

**Planted errors:** 31. 29 were found at once. Two were missed, and are found since the tests are stricter: somebody who waits for a file and gets nothing, and the height of letters.

**The game's player asks for no picture in these 46 menus,** as nothing of the game is behind them. That ours asks by the same names is in the small movie only. Conversations with `2-flash-movie` can show it for the map and saves.

**Run:** `cargo fmt --all --check`, `xtask tidy`, `xtask ledger`, clippy with `-D warnings`; all tests without the game in debug and release (2,321 pass in each); with the game `flash_files`, `flash`, `scaleform` and `translations` in debug and release. All of `flash_files` takes 8 seconds. Profiles: exe, base, and dlc, as `HolotapeMenu (Automatron)` has its movie in an add-on. `every_archived_file_is_found` in `files.rs` fails on this machine, as it wants the archives of all profiles; `f4-platform` was not changed.

**Checked against the skill rust-port:** by their lines in the rule index, `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `trait-`, `conv-`, `closure-`, `coll-`, `mem-`, `num-`, `test-`, `unsafe-`, `doc-`, `proj-`, `lint-` and `anti-`. Repaired: a copy of each opened movie that nobody needed, a comment on kerning that had it the wrong way around, and a test of time that others could disturb. Left aside: `type-no-stringly` for the files with problems, which are paths to show to somebody; `own-rc-single-thread` and `own-refcell-interior`, as Ruffle's traits work through `&self` and a player stays on its thread.

## Decisions

- **Fonts are found as above, whoever asks first.** See the row for CHANGES.md.
- **Names with `img://` go to `Pictures` as they are.** The original goes by a checksum of the name in small letters; here it is the name in small letters, so that two names are never taken for one.
- **The second who lends a picture under a name that is taken gets the first one's**, as in the original.
- **A missing library or a broken file of a plugin is told and left out**, where the original says nothing.
- **Time is that of the thread** in the test, with `clock_gettime`.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A font that a movie has itself, and that `FontConfig.txt` names too | Once a text has found it by its own name, all names that stand for it get it, also if the library has more letters. So it matters which text comes first | Names of the file always go to the library | Nobody, as far as known: letters that are missing are there | `all_menus_ask_for_the_same_and_get_it` lets this difference through, and no other |

## Ledger

19 rows, with `cargo xtask mark -`:

```text
ported	f4_flash::pictures::Pictures::lend crates/f4-oracle/tests/flash_files/pictures.rs::pictures_are_lent_as_in_the_game	0x1422e5ad0
ported	f4_flash::pictures::Pictures::take_back (the same test)	0x1422e5de0
ported	f4_flash::pictures::Pictures::get (the same test)	0x1422e58f0
generated	f4_flash::pictures::Pictures	0x1422e5860 0x1422e6950 0x1422e5fb0 0x1422e6240 0x1422e66c0 0x1422e6a10
ported	f4_flash::fonts::movie::FontMovie::find crates/f4-oracle/tests/flash_files.rs::all_menus_ask_for_the_same_and_get_it	0x1421f9eb0
ported	f4_flash::fonts::Imports::font (the same test)	0x1422e0300 0x1422e0410 0x1422e07a0
ported	f4_flash::fonts::Fonts::find (the same test)	0x1422e8dd0 0x1422e5010
ported	f4_flash::requests::Request::answer_from untested: the game's player gets its files from a stand-in in tests	0x142114720 0x1421146b0 0x142117b10
ported	f4_platform::files::Files::exists untested: read, as its resource system does not run in tests	0x142114c40
```

**Open in `BSScaleformFileOpener`** (about 65 rows): the game's own cache of movies with its queues and threads, which is a template of `BSResource` for this type, and the functions of a file in memory. We have neither. I did not read each of them, so they are not marked. They should go in bulk, together with the same templates for other types. Open in `BSScaleformExternalTexture`: 7, see above. `BSScaleformImageLoader::CreateImage` lets movies have pictures of their own only while a menu is open, which is for `flash-draw`.

## Not tested

- How letters look: nothing is drawn yet. The game makes bold or slanted letters itself if a font has none. Ours stay plain.
- Fonts in the older and newer kinds of tags (`DefineFont`, `DefineFont4`), and `.gfx` movies, which the game's menus do not use.
- FallUI and other mods: this session did not have `mods`. In `notes/1-ruffle-2.md` FallUI asks for `CustomFonts.swf` only in Ruffle. Fonts of imported movies are found now, but the request may still come.
- Other languages than English in a menu. Their files were compared in `2-ui-objects`.
- A movie within a movie finds fonts of its siblings here, as Ruffle does not say who asks. The game keeps them apart.
- The archives of add-ons other than `DLCRobot`, and menus on Windows. There CI runs the small tests.

## In Ruffle

No patch is needed.

## Slices that should follow

1. **A player in reserve:** make Ruffle's classes while nothing is opened, and put the movie in later. Saves 9 ms for each menu, and brings the HUD below 20. In `flash.rs`, after `2-flash-movie`.
2. **Unpack large movies ahead**, on another thread: `LevelUpMenu` needs it. What `with_scaleform` gives is plain bytes.
3. Whoever starts the game: `Shared::read` with `sLanguage` and the plugins of `Plugins.txt`, and show its problems. Each frame: `answer_from` for the requests of all open menus.
4. Lend pictures: map, saves, loading screens, with `Pictures::lend` and `take_back`.
