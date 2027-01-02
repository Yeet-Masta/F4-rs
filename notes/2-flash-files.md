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
- **Merging with `2-flash-movie`:** in `Flash::open` I add `Imports`, `with_ui`, and the words for `Program`; in `scaleform.rs`, which is theirs, the answer to `translate`, and that the movie is not compressed again, which took up to 60 milliseconds.

## Speed

Release, 4 cores in the cloud, from reading the file to the first frame, the fastest of five:

| | Before | Now |
|---|---:|---:|
| Most menus (middle of 46) | 29.8 ms | 14.5 ms |
| `HUDMenu` | 48.6 ms | 25.3 ms |
| `LevelUpMenu` | 186 ms | 73 ms |

