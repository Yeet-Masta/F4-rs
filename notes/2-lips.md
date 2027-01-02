# 2-lips: lips that say a line (A4)

Nothing new among the dependencies. `faces.rs` has one new line, and nothing else that is shared was touched.

## Result

| Module | What it does |
|---|---|
| `f4_ai::faces::lips` | `Line` is a line while somebody says it. `update` takes it to where its sound is, `speech` is for a `Face`, `variables` for a `VariableFace` |
| `lips::pronunciation` | `Pronunciation`: what the face of a man or a woman looks like for each of 43 sounds and 8 gestures, from `FaceEmotions.bin` |
| `lips::things` | `opening` and `Swing`: the animation `Talking` of things without a face, such as a speaker |

The questions of the brief:

- **Two origins.** Files with an actor's filmed face have the expressions themselves. All others were computed from the sound and say how strong each sound of speech is, or have variables for a graph. The owner's main archive has 1,682 of the first kind, 106,502 with sounds, 5,185 with 16 variables or 1, and 2,732 without movement.
- **Smoothing** is a straight line from one frame to the next. Nothing else smooths.
- **Start and end.** A line gets the face within 0.5 seconds, and lets go of it in its last 0.5. Computed mouths are there after 0.07, and only brows and lids take 0.5. Lines that are shorter than both do neither.
- **Where the sound is** counts, to the millisecond. Computed movement is 0.1 seconds ahead of it. Frames with negative numbers are left out at the start. While a sound waits, the face waits at the start; when it is over, the face goes on by itself.
- **Lines without such a file** do not move the face. The original makes nothing up from the text or the loudness: the text only gives the length, which `VoiceSettings::length` has. A `.fuz` file without movement is different: the face gets ready to speak and does not blink. That is `Line::new(None)`. Things without a file swing open and shut (`Swing`).
- **`bBlendPCapEmotions`** is `Line::weaken_emotion`, which is off in the game. See "What is still to join".
- **Looking and turning the head while speaking** are in the files, and the original multiplies them with its settings `fDialogue…Exaggeration`, but never uses them. So neither do we.

## What a caller does, once a frame

Nobody calls it yet. Only plain values come in:

1. When somebody begins: `Line::new(lips)` and `Face::begin_line`.
2. `Line::update(seconds, playback, pronunciation, settings)`, unless no time passes. From the mixer: `Playback::Missing` if `Mixer::sound(key)` has nothing, `Waiting` if it is paused or has not begun, otherwise `At(sound.time())`.
3. `Face::update` with `line.speech()`, or `VariableFace::update` with `line.variables()`.
4. If `line.is_over(playback)`: `Face::finish_line`, and drop the line. The same if it is broken off.

Which file belongs to a sound (`LipSynchAnimDB::Request`) is for the slice that lets people talk: a `.lip` file beside the sound comes first, if `bEnableLipLookup` is on, as it is. Otherwise it is the `.fuz` file, but only if there is no `.wav` file with that name.

## Proof

10 tests in `crates/f4-oracle/tests/lips.rs` and 10 in `f4-ai`. Those with the game take 15 seconds at most in debug, each.

- **Made-up files** (C1), 2,000 cases each: the game reads the file itself, and then `UpdateChannelsFromLip`, the whole of `BSFaceGenAnimationData::Update` with up to three lines after each other, `NonMorphFaceManagement::Update` and `TalkingSequenceUpdate` run with random times, sounds that wait, play and end, and random settings. All strengths, the emotion that is left, the end of a line and whether the face changed are equal bit for bit.
- **The owner's files** (C1): every strength at 8 random times of each line, for both sexes, with the owner's `FaceEmotions.bin`; and whole faces that say lines from start to end.
- **All of them to their end** (B).

The tests take one of 20 to 800 files. With `F4_ALL_LIPS` set they took all: 116,101 lines of the main archive against the game, and all 158,065 and more to their end.

**Planted errors:** 32, of which tests found 31. The last one was in code that could not change any result, so I took it out.

**Not tested**

- Nothing was seen in the running game, or drawn.
- The sound system: the tests say where a sound is.
- Things with a performed line, for which the game has too little room.
- Two files for graphs on a face with expressions one after the other, see the table below.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A line whose sound ends before its movement, if the face rests there | Time stands still: the line never ends by itself, and the face does not blink until the next one or until the line is taken away | The line goes on to its end | One of 15 lines gets there. The voice timer ends most of them soon | `the_game_can_freeze_without_a_sound` in `crates/f4-oracle/tests/lips.rs` |
| Faces that graphs move, such as those of robots, when the sound of a line is over or missing | Go back to the start of the line and stay there, as the time is not kept | Go on to the end of the line | Mouths of robots do not twitch after a line | `the_game_sends_robots_back_to_the_start` in the same file |
| Performed lines with 53 expressions instead of 54 | Takes the first number of the next frame for the last one, and reads behind the file in the last frame | The expression rests | 190 lines of the player, Piper, Mama Murphy and the Vault-Tec salesman. `LookRight` does not follow the squeezed brows any more | `the_game_makes_up_a_missing_expression` in the same file |
| Lines for graphs, if a face with expressions says them | Expressions that the file does not have stay as the last line left them | They rest | Nobody, as far as known | None |
| Things that talk with a performed line | Writes behind its memory | Opens as for others | Mods | None |
| Several things that swing without a file | Share the direction, so that one turns the other around | Each has its own | Two such things that talk at once | None |
| Names of sounds in `FaceEmotions.bin`, if the game had the same text in another spelling before | Does not find the sound | Finds it | Nobody, as far as known | None |

## What is still to join

- **`bBlendPCapEmotions`**: `Face::update` has to call `Line::weaken_emotion` with `felt` and the expressions of `feeling.emotion()`, between `feeling.update` and `speak`. `Speech` would have to carry the line for that. `faces.rs` is not mine, so the setting does nothing yet. It is off in the game.
- **`f4_formats::voice::Lips` forgets the version** of its file, which says whether it was performed. `Origin::of` tells it by the number of shapes: more than 43, and no gestures. That is right for every file of the owner. A public field for it would be better, as a computed file with 44 or more shapes and no gestures would be taken for a performed one.

## Ledger

20 rows are closed, with `cargo xtask mark -`:

```text
ported	f4_ai::faces::lips::show crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1401d5ba0
ported	f4_ai::faces::lips::Line::update crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x140669050
ported	f4_ai::faces::lips::Line::fade crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1406696a0 0x140669840
ported	f4_ai::faces::lips::Line::is_over crates/f4-oracle/tests/lips.rs::whole_faces_say_made_up_lines	0x140668040
ported	f4_ai::faces::Face::begin_line crates/f4-oracle/tests/lips.rs::whole_faces_say_made_up_lines	0x140668e70
ported	f4_ai::faces::lips::Origin::of crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1401d5b80
ported	f4_ai::faces::lips::pronunciation::Pronunciation::add_sounds crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1401d7370
ported	f4_ai::faces::lips::pronunciation::Pronunciation::add_gestures crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1401d74d0
ported	f4_ai::faces::lips::pronunciation::Pronunciation::new crates/f4-oracle/tests/lips.rs::made_up_lines_have_the_same_strengths	0x1409c2a40 0x1401d5180 0x1401d51f0
ported	f4_ai::faces::lips::things::opening crates/f4-oracle/tests/lips.rs::things_talk_the_same	0x1404095a0
dropped	Line::update takes what it needs as arguments	0x140668fa0
dropped	nothing calls it, as its code is in the functions that need it	0x140668ff0
dropped	nobody reads what it works out	0x140669660
dropped	whoever needs the setting reads it	0x140668770
dropped	the numbers of a file stay in one list, without pointers to each frame	0x1401d5260
dropped	whoever has such a face keeps it, so there is no list of them	0x140e631c0
generated		0x1406685f0
```

Functions of other slices that these tests prove, and whose rows have no test yet: `0x1401d5600`, `0x1401d6480` and `0x1401d6810` (`f4_formats::voice`), by `the_owners_lines_have_the_same_strengths`.

Of the 19 rows that `2-ai-faces` named for F2, two are about lines and are closed: `0x1409c2a40` and `0x140e631c0`. The other 17 load heads, find eyes in models and copy tints:
`0x140d9c3f0 0x140da21d0 0x140dae080 0x140db9360 0x140e461d0 0x140e461f0 0x140e46270 0x140e47bf0 0x140e494a0 0x140e627d0 0x140e62880 0x140e6c590 0x140e6ce20 0x140eb8a80 0x140eb8aa0 0x140eb8ac0 0x140f11ff0`.

## Slices that should follow

1. **Talking itself**, as `2-dialogue` says: `SpeakSoundFunction`, `PlaySoundFile`, `LoadLipFile`, `SetFacesLipSynchResourceAndSoundHandle` and `ClearLipAnim` join a line of a dialogue, its sound and its file with `Line`. `TalkingSequenceStart` and `Stop` do so for things.
2. The queues that load files (`LipSynchAnimDB`), which slice 50 of the map has.
