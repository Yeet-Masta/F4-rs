# 1-sound: decoding the game's sounds (M8.4, first part)

**New dependency: `oxideav-wma` 0.0.7** (MIT, pure Rust, `#![forbid(unsafe_code)]`), and with it `oxideav-core` 0.3.0 and `bytemuck`. HANDOFF.md section 4 does not name it: it left the decoder open, and the brief asked to find one.

## Result

**A Rust crate without C or C++ decodes all of the owner's sounds**, so no decoder was written. `f4_audio::Samples::decode` takes what `f4_formats::sound::Sound::read` found in a `.xwm`, `.wav` or spoken line, and gives `f32` samples by channel, the rate, the length and the part that repeats. `f4 inspect` says the length in samples and seconds.

### The crates that were looked at

| Crate | Licence | Result |
|---|---|---|
| `oxideav-wma` | MIT | Used, by its parts and with two corrections, see below |
| `karbon-audio-lgpl` | LGPL | Not tried: taken from FFmpeg, and `deny.toml` does not allow the licence |
| `symphonia` | MPL | Has no Windows Media Audio |

### What is wrong in `oxideav-wma`, and what is done about it

1. Its own decoder takes 48,000 Hz for 44,100 and 32,000 for 22,050. Sounds at these rates become noise. `packed.rs` drives the parts below it, which get this right.
2. Gains below 18 dB are rounded to powers of two, up to 3.8 dB wrong. Its makers read that in Microsoft's decoder. The owner's sounds contradict it: where a steady tone goes on over the border, 61 pairs of blocks with gain 1 fit with a median factor of 1.03 without the rounding, and 1.60 with it. `ffmpeg` does not round either.
   Here 40 dB are added to all gains and taken from the result, so that the rounding never happens. If a later version repairs this, `GAIN_SHIFT` can go.

The parts are public, but most are marked as not stable. The version is fixed by `0.0.7`, as every `0.0.x` counts as another one. 0.0.8 appeared on the day of this work and decodes by the same code.

### What the owner's files have

| Coding | Channels | Rate | Bytes per second | Files |
|---|---:|---:|---:|---:|
| Packed (voices) | 1 | 44,100 | 4,000 | 157,476 |
| Packed (voices) | 2 | 48,000 | 8,000 | 589 |
| Packed | 1 | 44,100 | 6,000 | 5,510 |
| Packed | 2 | 48,000 | 6,000 | 1,290 |
| Packed | 2 | 44,100 | 6,000 | 129 |
| Packed | 2 | 44,100 | 12,000 | 8 |
| Packed | 2 | 32,000 | 6,000 | 10 |
| 16 bits | 1, 2 | 8,000 to 48,000 | | 1,941 |
| 24 bits | 2 | 48,000 and 96,000 | | 6 |

These are the archives of the profiles `sound` and `base`. Sounds in the `- Main` archives of add-ons were not there, see "Not tested".

Facts for later slices:

- **Only `.wav` files have points for repeating** (659) and marks. No packed sound has any.
- **The seek table of a packed sound gives exactly the samples that are ready after each packet**, in bytes of 16-bit samples. All samples up to where the last block starts to overlap with the next count, without the first 3,072, which come from packing. So a stream can start at any packet.
- Packets can have unused bits at their end, and some have only the end of a frame from before.

## Proof

`crates/f4-oracle/tests/sounds.rs`, ignored, as it needs the game's files (profiles `sound base`):

- `every_sound_has_the_length_that_its_file_says`: all 166,959 files (158,065 voices, 6,947 `.xwm`, 1,947 `.wav`; 173 hours) decode to exactly the length that the seek table or the size says, in every channel. That took 130 minutes of processor time. The code was only put into smaller functions after that run, and the next test checks the length again with the final code.
  So that checks stay fast, only one of 50 files is decoded unless `F4_ALL_SOUNDS` is set.
- `samples_are_equal_to_those_of_ffmpeg`: 3,254 sounds of all 17 kinds (up to 500 of each, or all there are), every sample of every channel within **0.00001**, where the loudest is 1. Steps of 16 bits are three times as large. `ffmpeg` 6.1.1 runs as a program, and only in this test.
  It never decodes the last frame of a file, so the test puts a packet of silence behind it. In one file it forgets a frame in the middle as well, and that one is compared up to there.
- `broken_sounds_are_errors_or_noise_but_never_stop_the_program`: four changed bytes each in sounds of every kind.

Nine tests in `f4-audio` need no files. Their packets are made bit by bit from the format: lengths, a wave and a band of noise with loudness worked out by hand, errors.

**Planted errors:** 24. 21 were caught at once by the tests without files. Three were missed first (the last flag of the format, the gain of noise, points that end with the sound), and the tests now catch them. With the 40 dB left out, `ffmpeg` differs in 25 more of the 3,254 sounds.

## Speed

Release build, one thread: voices 75 to 135 times as fast as they play, stereo effects 45 to 95 times, music 65 to 75 times. So a sound that plays takes 1 to 2 percent of a processor core, and a piece of music of four minutes takes 3 seconds if it is decoded whole.

Nearly all of it goes into the crate's synthesis, which makes its tables anew for every block and has no fast way for blocks of 128 samples. Reading the bits takes about a tenth.

## Decisions

- **The crate and not a decoder of our own**, as the brief wanted. It is young and has one maker, so `f4-audio` shows none of its types, and only `packed.rs` knows it.
- Samples are not cut off at 1. Microsoft's decoder gives 16 bits and has to.
- The original refuses a packed sound whose seek table does not fit its packets. Here it is decoded, as nothing needs the table.
- A packed sound that is broken is an error, and not silence in part.
- `Samples::repeat` leaves out the last sample of the part that repeats, as the original does.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Packed sounds that are louder than 16 bits can say | Cuts them off | Keeps them as they are until they are mixed | Loud sounds are a little cleaner | `samples_are_equal_to_those_of_ffmpeg` in `crates/f4-oracle/tests/sounds.rs` |
| Packed sounds with a seek table that does not fit, or none | Does not play them | Plays them | Sounds of mods that were packed wrongly | `silence_has_the_length_of_its_frames_without_the_start` in `crates/f4-audio/src/packed.rs` |

For "Found, and not changed yet": the original leaves out the last sample of the part of a sound that repeats, as it takes the number of the last one for the one behind it. In 234 of the 659 sounds the part ends with the sound's last sample, so these skip one sample each time. It can hardly be heard.

## Ledger

```
cargo xtask mark ported "f4_audio::samples::stated_length crates/f4-oracle/tests/sounds.rs::every_sound_has_the_length_that_its_file_says" 0x141af6d40
cargo xtask mark ported "f4_audio::samples::Samples::repeat crates/f4-audio/src/samples.rs::points_for_repeating_leave_out_their_end_and_have_to_fit" 0x141af6cd0
```

## Not tested

- Sounds of the add-ons' `- Main` archives: 2,981 `.xwm` and 489 `.wav` by the counts in `faces.rs`. The tests take them where they are.
- Packed sounds with so few bytes per second that bands of noise replace sound. The owner has none. Only the loudness of such noise is tested, and `ffmpeg` makes other noise.
- Plain samples of 8 and 32 bits, other than by hand: the owner has none.
- The original's own decoder, which belongs to Windows. How anything sounds: nobody has listened.

## Slices that should follow

1. **A faster synthesis**, if the mixer's measurements ask for it: keep the crate's reader, and make the transform and windows once for each size. The comparison with `ffmpeg` is ready for it.
2. **Decoding packet by packet**, for music: a track of 14 minutes takes about 320 MB as `f32`. The seek table says where each packet starts.
3. The mixer and output, as planned.
