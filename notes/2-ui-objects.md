# 2-ui-objects: things in a movie, and translations (U3)

Slice 3 of `2-map-interface.md` (`movie-objects`), all 180 rows. **No new package.** `f4-oracle` has `f4-ui` among its dependencies for tests now: one line each in its `Cargo.toml` and in `Cargo.lock`, which the brief does not name. Other tasks for menus will add the same line.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `translate` | `Translations`: what menus show for texts that begin with `$`. Reads the game's `Translate_en.txt`, and the files that plugins bring, `Interface\Translations\<plugin>_en.txt` |
| `movie::fonts` | `FontConfig`: the movies with fonts, what names such as `$MAIN_Font` stand for, and the letters that a name of the player may have |
| `movie::screen` | Where the movie of a menu can be, how it is opened, and where on the screen it is, with its safe zone. `Stage` is what a player has to do for this beyond `Movie` |
| `movie` | Conversions of `Value`, and `decode` for text that the game has as bytes |
| `objects` | `Clip`: place, size, turn, transparency, text, frames, and putting things in and taking them out. `find`, `items`, `push`, `clear` for paths and lists |
| `objects::color` | `Colored`: the colors of the HUD and of menus, backdrops, and the areas of the screen that the renderer draws with them |
| `objects::hook` | `Hook`: a function of a movie that the game answers in its place |
| `buttons` | `MenuBar`, the bar in the movie of a menu, and `ButtonBar`, the menu `ButtonBarMenu` above all others |

Everything goes by the names of ActionScript: `x`, `alpha`, `transform.colorTransform`, `getBounds`, `gotoAndStop`. The original has shortcuts into Scaleform for these. Another player needs nothing special for ours.

## For other slices

- **`Movie::construct`** is new: a class that needs arguments. It has an answer of its own only so that made-up movies in tests of other branches still compile. A real player has to implement it. Later it can take the place of `create_object`.
- **A `Value::Object` is the same object if its number is the same.** The documentation of `Object` says so now. Players have to keep to it.
- **Opening a menu** (slice 2, M8.2): the documentation of `movie::screen` has the order. What `IMenu` does in between (functions, `SetPlatform`, `SetSafeRect`) is not here.
- **The bar of a menu** (all menus): make a `MenuBar` from the `Colored` of `ButtonHintBar_mc`, pass calls that the menu does not know to `MenuBar::call`, and say with `set_on_top` whether the menu is on top. Hand on each `Request` to the bar, and clicks back to `MenuBar::click`.
- **The HUD** (slice 9) fills `GameColors` and calls `Colored::recolor` when they change. Its two bars without `bRedirectToButtonBarMenu` need only `Colored`, `Button`, `State::write` and `Icons::write`.
- **The renderer** gets `Colored::colored_areas` and `shaded_areas`. What its shaders do with brightness, gradient and the alpha of shadows is not looked at.
- **Translations**: whoever starts the game gives `Translations::add` the file at `translate::path`, and then `add_for_plugin` those of `path_for_plugin`, for each plugin that is switched on in `Plugins.txt`, in its order. The player behind `Movie` asks `translate`, when a text is set.

What is not there yet comes in through these:

| What | How |
|---|---|
| What menus want from the bar, clicks, the message about saving, whether the workshop is open, sounds, colors | The trait `buttons::Host` |
| How a movie is shown | The trait `movie::screen::Stage` |
| Files | Bytes |

## Proof

Two test files, C1 throughout. In `scaleform/objects.rs`, two movies of the same file run side by side in the game's player. The game's functions change one and ours the other, and then all that can be read of both is compared: 23 values for each of some 330 things. `objects/player.rs` puts that player behind our `Movie` and `Stage`, and can be the first implementation that M8.2 compares with.

| Test | What is equal |
|---|---|
| `every_text_of_the_game_is_translated_the_same` | Every word of the nine languages in the owner's archive, in seven forms, with the game's translator |
| `made_up_files_are_translated_the_same` | 300 sets of files of mods: missing translations, empty lines, zeros, odd sizes, several files |
| `the_file_of_fonts_says_the_same`, `made_up_files_of_fonts_say_the_same` | The owner's file and 300 others |
| `the_first_font_of_a_name_counts`, `the_same_names_are_allowed` | The rest about fonts |
| `things_change_as_in_the_game` | 60 series of up to 40 changes of 21 kinds in the HUD. 800 series were run once |
| `the_same_areas_are_colored` | 60 trees of up to 11 colored things, on four screens, with bars or not, before and after the colors change. 500 were run once |
| `values_of_objects_are_read_the_same`, `…set…`, `text_from_bytes_is_shown_the_same`, `paths_lead_…`, `lists_are_…`, `new_things_…` | Each of the small functions |
| `movies_are_opened_the_same`, `movies_are_on_the_same_part_of_the_screen` | `LoadMovie` for four movies, and 1,200 screens with four sets of settings |
| `the_bar_shows_the_same_buttons` | The game's own `ButtonBarMenu` with the bar of `ContainerMenu`, 40 series of up to 24 steps: buttons, changes, clicks, messages about saving, the workshop, colors. 500 were run once |
| `one_button_is_changed_the_same`, `the_bar_takes_the_same_messages`, `the_bar_is_the_same_kind_of_menu` | The rest about the bar |

**Planted errors:** 42, one after the other, in all parts. 36 were caught at once: separators and pieces of files, white space, the first or last text that counts, styles of fonts, text in bytes, numbers out of range, black bars, shapes of screens, rounding, edges, labels that are missing, colors, backdrops, parts that are not seen, icons, clicks, who hides the bar, the workshop.
Five were missed, and the tests are stricter now and catch them: exactly half a turn, a brighter color that the movie had set, its filters, transparency of what a thing is in, and functions that the bar does not give back. A sixth, a color of its own that is set again when the others change, made no difference, and the condition for it is gone.

**The same each time:** run together 12 times, the tests failed now and then at first. They compare these with a tolerance now, each with its reason beside it: a 20th of a pixel for the place of text and of what is aligned, two of them for width and height, 2e-7 for transparency. 36 runs after that had no failure.

## What reading alone had wrong

The tests corrected these, which I had read differently in the C++:

- A path with a part that is missing leads to nothing, and not to the last part that is there.
- The first font of a name counts, and not the last.
- A menu's movie says what its buttons do **while** its bar is taken over (`onAcquiredByNativeCode`). Whoever listens only afterwards shows no buttons.
- A label that is not there changes nothing. The same call from a script goes to the last frame.

## Decisions

- **Files of plugins are read as F4SE reads them** (its source at `6f6a7caa`, `Translation.cpp`), as many mods bring some and expect it. That was read and not run. Two things surprise: what is there already stays, so that a plugin cannot change a text of the game or of a plugin before it, and an empty line without a carriage return ends the file.
- **Transparency and scale are in percent**, as in the original's functions, so that the numbers of later slices need no conversion.
- **`Clip::place` takes a closure**, where the original has an object that writes its changes when it goes.
- **The bar hears of changes when it is updated**, and not at once: two movies cannot be borrowed at the same time. It is in the same frame if menus are updated before it.
- **Parts that are colored belong to what has them** (`Colored::parts`). The original keeps lists of pointers and tells each part of new colors by an event.
- **Memory, threads and the loader of Scaleform are `dropped`**, as are its texts outside of movies, which only `DebugText` uses (slice 32). The Flash player has its own.
- **Rows that are `generated`**: constructors, destructors, templates, and seven functions that only pass their arguments on to Scaleform, for which `Movie` stands.

## Where ours differs

Rows for CHANGES.md:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Aligning something in a movie that is not shown in anything, and the area of a movie's root | Calculates with memory that nobody wrote, and can crash | Takes its own place | Nobody | None: the original has no answer |
| Text that the game places in a movie | Can be a 20th of a pixel beside its place, and two pixels if it was turned before | Is at its place | Nobody. No use of turned text is known | `take_rounding` in `crates/f4-oracle/tests/scaleform/objects.rs` |
| Texts that begin with `$$` and have letters beyond Latin-1 | Looks for white space beyond the end of a table | Such letters are no white space | Nobody, as far as known | `two_dollars_keep_what_follows` in `crates/f4-ui/src/translate.rs` has the rule |
| Text in bytes that are no real UTF-8, but that Scaleform takes for it (halves of letters, five and six bytes) | Passes it on | Each byte is a letter of Latin-1 | Nobody | `text_from_bytes_is_shown_the_same` leaves it out |
| Files with translations that belong to plugins | Only with the script extender | Always | Users of mods without the extender see texts in place of `$Name` | `plugins_add_texts_and_change_none` in `crates/f4-ui/src/translate.rs` |

Too small for a row: a bar whose menu gave it no color keeps the one before, where the original would make it black by its code (read, not run). Values of another kind than asked for are 0 or nothing, where the original reads the bits of what is there. A change that is taken back before it is written is not written.

## What was not tested

- No picture was compared. Areas and colors are numbers.
- A transparency that is no number: the original shows such a thing fully or not at all, by what it was before. Here it is not shown.
- A movie that has the variable `BackgroundAlpha`: the game's menus that were tried have none.
- Files of plugins were not compared with F4SE itself, only with its source.
- Movies of mods. FallUI's HUD and workshop have the same names for bars and buttons as the game's (`bRedirectToButtonBarMenu`, `onAcquiredByNativeCode`, `SetButtonHintData`, `onAnnounceDataChange`, `bUseShadedBackground`), which was looked up in the files and not run.
- In Ruffle nothing was run. It needs `construct`, `currentLabels`, `transform` and `getBounds`, which are plain Flash.
- CI runs only the tests without the game. Of `Clip`, `Colored` and the bars they cover little, as there is no movie.

## Ledger

All 180 rows of the slice: 122 `ported`, 33 `generated`, 25 `dropped`. They were marked with one list, `cargo xtask mark -`, whose lines have this form:

```text
ported	f4_ui::translate::Translations::translate crates/f4-oracle/tests/translations.rs::every_text_of_the_game_is_translated_the_same	0x1422e74f0 0x142418d90
generated	f4_ui::objects::hook::Hook	0x1420f05c0 0x140a01820 0x140a01ca0 0x140b06610 0x140b06710
dropped	Scaleform's memory; the Flash player behind f4_ui::Movie has its own	0x1421120c0 …
```

The constructor of `BSScaleformManager` (0x142110430) is `ported` to `translate::path`, the one thing in it that is not done by functions with rows of their own or by the player.

## Slices that should follow

1. `Movie` and `Stage` for Ruffle (M8.2), with the tests here as the first proof: they ask only for the two traits on our side.
2. `hud-frame` (9) and the menus, which can use all of this now.
3. Giving the areas to the renderer, with the shaders of the original's UI (`BSGraphics`/`ImageSpace`), when the first menu is drawn.
