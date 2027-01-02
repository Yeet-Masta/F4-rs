# 2-json: JSON as the game reads it

No new dependency. Built on `2-train12`, which has `2-map-rest`.

**`f4_formats::json`** reads and writes JSON as the original does, into `serde_json::Value`. All 155 open rows of `jsoncpp` are closed. **Nothing calls it yet**, as the files with the callers belong to others: see "Slices that should follow".

## Who still reads JSON

Found by following calls in the machine code, from every function that is not `dropped`:

| Who | Files | In the owner's base game | Ours today |
|---|---|---|---|
| `BSShaderData` | Materials (`.bgsm`, `.bgem`) that begin with `{` | 5, all in `Fallout4 - Startup.ba2` | `f4_formats::material`, with `serde_json` |
| `BSGeometrySegmentSharedData::LoadSSF`, `BSGraphics::Utility::LoadSSFMetadata` | Segments of meshes (`.ssf`) | 497, one of them only `null` | `f4_formats::body::SegmentBones`, with `serde_json` |
| `TESObjectARMA::ImportBoneScaleModifiers` | Scales of bones (`.sclp`) | 54 | `f4_formats::body::read_bone_scales`, with `serde_json` |
| `TESRace::ReadFacialBoneRegions` | `…FacialBoneRegions….txt` | 6 | `f4_scene::head::regions`, with `serde_json` |
| `TESRace::ImportBodyMorphBoneModifiers` | `…BoneModifiers….txt` 6 | not ported |

- Nothing else is alive: the phone app (the only one that **writes** JSON), `bsdiag/JSONMetaData` and the editor's side of materials are `dropped`. So is Bethesda.net, which had a library of its own.
- The ready faces of `FaceGen` are meshes, not JSON.
- 22 more texts (`…BoneScales….txt`) are JSON, but the function that reads them, `ImportBodyMorphBoneBaseScales`, is never called.

## Why not `serde_json` alone

**For the files of the game it would do**: a strict reader takes all of them, no name comes twice, and none has comments. But these are formats that mods bring, often written by hand or by tools, and were only ever tried with the original. `private/mods` has no such file, so how many of them need this is not known. The reader is 300 lines without new dependencies, and then the question is closed.

| Text | Original, and ours | `serde_json` |
|---|---|---|
| `// …`, `/* … */` | read, except between a name and its colon, and in an empty list | refused |
| Anything after the first value | ignored | refused |
| Line breaks and control characters within a text | read | refused |
| `007`, `1.`, `-.5`, `1e`, `-` (0) | read | refused |
| `1e999` | infinite (ours: the largest `f64`, which is the same as an `f32`) | refused |
| Anything in place of a comma in an object, after a comment | read | refused |
| `{"": 1,}` | read, because the last name is empty | refused |
| More than 127 values in each other | read up to 1,000, then the program ends (ours: an error) | refused |
| `{"a": 1,}`, `[1,]`, `{a: 1}`, a mark for the order of bytes | refused | refused |
| A name twice | the last counts | the same for `Value`, but a struct with `Deserialize` refuses it |
| `\udc00` alone | three bytes that are no text (ours: `U+FFFD`) | refused |

What a value counts as is also wider: `to_f32`, `to_whole` and `to_bool` take nothing as 0, `true` as 1, and cut off fractions. Where they give `None`, the original ends the program.

## Writing

`to_line` is `Json::FastWriter` and `to_pages` is `Json::StyledWriter`. In the game only the phone app used them. They are here because the brief asks for the same bytes, and because they are what makes the proof of the reader strong: the game writes what it has read, and every byte is compared. Comments are never kept by the reader in the game, so they are not written.

## Proof

`crates/f4-oracle/tests/json.rs`, 9 tests in 5 seconds, all against the game's own `Json::Reader`, writers and `as…` functions: made-up documents, documents with one letter broken, signs without order, numbers, letters, 62 special cases, lists of all lengths, and every file of the kinds above.

It found two things that reading the C++ had missed: what follows a comment in place of a comma, and how numbers from 2^63 on are rounded twice as an `f32`.

Planted errors: 12, of which 11 were found at once. `\f` read as another control character was missed, as such texts were skipped; `texts_have_the_same_letters` has all escapes since then and finds it.

**Stand-ins**, set by the test itself: `sscanf` with `%lf` by `strtod` of Linux, `strpbrk`, and `sprintf_s` with `%.17g`.

## Not tested

- That exponents have three digits (`1e+017`), and that `1e` is 1, is how Microsoft's library of 2012 is known to work. The stand-ins say so, not the game.
- How the game writes control characters other than `\b \f \n \r \t`: that needs streams of its C++ library. Ours is by the C++ (`\u001F`).
- Everything at which the original ends the program: more than 1,000 values in each other, a text as a number, numbers out of range. Ours gives an error or `None`.
- `.ssf` and `.sclp` of add-ons: only the archives of `exe base meshes` were here. The test takes all that it finds.

## Slices that should follow

1. **Use it in the three readers** (small): in `body.rs` and `regions.rs`, `serde_json::from_str(&text(data))` becomes `json::parse(&text(data))` and then `serde_json::from_value`. That alone brings comments, loose numbers and names that come twice. In `material.rs`, `json()` can call `json::parse(&text(data))`, and the three `Field::find` for numbers and `bool` can use `to_f32` and `to_bool`.
   - In `.ssf` files the original also turns every `\` into `/` that has no second `\` behind it, before it reads them. Ours does not.
   - The fields of `.ssf` are only looked at if they are needed: with `bAllSegmentsAreEnabled`, a `BaseBoneName` of a wrong kind does not matter. `Deserialize` refuses it.
2. **`TESRace::ImportBodyMorphBoneModifiers`** 0x140604f90: how the body's shape moves bones (`bone`, `miny`, `minz`, `maxy`, `maxz`).
3. Rows of others that this answers: `LoadSSFMetadata` 0x141d2a0f0 and 0x141d2a2f0 (`bsgraphics`), the lambda 0x1401d0700 and the destructor 0x1401d1640 of `GlobalFunc` (`shared-misc`), and `PipboyPrimitiveValue::Serialize` 0x140c3aa30 (`game-interface`), which only the phone app uses like its siblings.

## Records

**For `CHANGES.md`:**

| What | Original | Here | Who could notice | Test |
|---|---|---|---|---|
| JSON with more than 1,000 values in each other | ends the program | an error | nobody | `json::tests::has_a_limit_for_depth` |
| A lone second half of a letter (`\udc00`) | bytes that are no text | `U+FFFD` | nobody | `json::tests::letters_can_have_two_numbers` |

**For `DECISIONS.md`**, in place of the last sentence of "jsoncpp is not Bethesda.net's, and stays": JSON that mods may bring is read with `f4_formats::json::parse`, and not with `serde_json::from_str`, which refuses comments and more.

**Marked** with `cargo xtask mark -`, 155 rows of `jsoncpp`: 39 `ported`, 49 `crate` (35 `serde_json`, 14 `std`), 48 `generated` (lists, trees, constructors), 19 `dropped`: its second reader (`OurReader`, 7), comments (9), more errors after the first, ending the program, and names that are numbers.

**Files used:** `exe base`, and `meshes` for the files beside meshes.

**Rules:** see the pull request.
