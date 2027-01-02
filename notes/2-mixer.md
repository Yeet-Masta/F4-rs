# 2-mixer: many sounds as one stream, and playing it (M8.4, second part)

**New dependencies.** HANDOFF.md section 4 names `cpal`. On Windows that is used. On Linux it always needs the C library of ALSA, also for building, so there `pulseaudio` 0.3 (MIT, pure Rust) speaks to the sound server itself. Both PulseAudio and PipeWire understand it. With it comes `futures-executor`, only to wait for its answers.
So no C is compiled or linked, and CI needs no package. Who has neither server, only bare ALSA, hears nothing.

## What is there

`f4_audio::Mixer` has no device and no clock. `render` gives the samples that come next, and time goes by as they do. In blocks of 10 ms it works out where and how loud each sound is.

| Part | Does |
|---|---|
| `clip` | A sound that is ready to play. Packed ones longer than 10 seconds stay packed and are decoded frame by frame while they play |
| `playing` | One sound: pause, stop, fade in and out, volume, making room, speed, time, place, category, route, and how one that repeats ends |
| `space`, `falloff`, `speakers` | Direction, Doppler, volume by distance, loudspeakers from mono to 7.1 |
| `category` | Volumes from records, settings, snapshots and compression; fades, pauses, mutes and speeds, with parents |
| `effect`, `reverb` | Filters, overdrive and echoes of a sound; the echo of a place, and the way to that of another |
| `mixer` | The sum, and which sounds give way if there are more than `limit` |
| `output` | A trait, and the loudspeakers of the system behind it |

`f4 play <file> [<path in it>] [around|away|echo|radio]` plays a file, also out of an archive.

## Proof

`crates/f4-oracle/tests/mixing.rs`, 14 tests, all `ignored` because they need the executable, and the last one the profile `sound`. They take 17 to 25 seconds in debug on 4 threads. What the game's own functions are compared for:

| What | Result |
|---|---|
| Decibels, volumes, sliders, fades, volume by distance | Bit for bit |
| Volumes for 8 loudspeakers on fewer ones, and those that are used if nothing says so | Bit for bit, for 5 layouts |
| Volume, speed, fades and pauses of categories with parents | Bit for bit, 5,000 categories |
| Overdrive, filter and echo, with the game's `XAPO` objects | Bit for bit, 600 effects and 5,760 moments each |
| The numbers of a place's echo | Equal, 5,000 records |
| `XAudio2`'s general function that mixes channels | Bit for bit, also while the volume changes |
| Its faster functions for mono to stereo, mono to 5.1 and stereo to 5.1 | Within 0.00002: they add up the steps of the volume, which gives other last bits |
| Samples of 8, 16, 24 and 32 bits | Bit for bit |
| A whole sound: from its output, place and category to the matrix, echo, filter and speed that `XAudio2` is told | 3,000 sounds. Speeds are equal, volumes within 0.00002, as the game's curve has shares of the greatest distance |
| Velocities of sound and listener | 800 moves, speeds within 0.00001 |
| Where a sound that repeats goes on to end, by the marks in its file | Equal, 500 sounds |
| A long sound decoded while it plays, and from the middle on | The same samples as if it were decoded before, but for the seldom case below |

**A sound that is begun in the middle can lack a few milliseconds.** A short block may use the loudness of bands from a block long before, in one song from 324 packets before. Who begins in between does not have it, and the crate would then make all bands as loud as the loudest.
Here such a block is silent. Only a run over all 529 long sounds found it, in one song (256 samples, off by 0.0003). To look for the block that is needed would at worst mean to read the whole file. 30 of the 529 have blocks that reach back into an earlier packet. It happens only when a sound starts inside, or comes back after it was unheard.

**What belongs to Windows is not in the executable**: `X3DAudio` for directions, and `XAudio2`'s own echo and change of rate.

- **Directions, filter and Doppler** were compared with `FAudio` 24.02, whose authors measured the library of Windows: 200,000 random cases on 5 layouts within 0.000003. That program is not in the repository, as it needs `FAudio` as a library. Nine of its results are in a test in `space.rs`.
- **The echo of a place is our own.** It has the delays, levels and times of the record. Loudness was set by measuring `FAudio`'s, whose own echo is no copy of Microsoft's either. Only ears can judge it.
- **The rate** is changed along a curve through four samples.

**Run over all files too**, with `F4_ALL_SOUNDS`: the 529 long sounds decoded in parts (17 minutes, 13.8 hours of sound), and the lengths of all 166,959 sounds and lines (37 minutes beside other work).

Without files, 60 tests in `f4-audio` and 2 in `f4` check the rest: a sound pauses, fades, makes room, gives way and comes back, broken numbers are silent and do no harm, and it makes no difference how many samples one asks for at once.

**The output was tested with a PulseAudio server** with an empty device: what it recorded from `f4 play` is what the mixer makes, within 0.000016 over 8 seconds (half a step of 16 bits, which that device has). The code for Windows was only compiled.

**44 planted errors**: 42 were found at once, by these tests or those of `f4-audio`. Two were missed, and both tests were repaired until they found them:

- Of sounds with the same priority the loudest gave way: the test used sounds that were all as loud.
- A volume jumped instead of going evenly: now `a_change_never_cracks` looks at each sample while a sound gets quieter, pauses, goes on and stops.

## Speed

Release build, one thread, for 10 ms of sound:

| | Mean | Longest |
|---|---:|---:|
| 64 sounds, stereo | 0.7 ms | 0.8 ms |
| 64 sounds, 7.1 | 0.8 ms | 0.9 ms |
| 64 sounds with three effects each | 1.1 ms | 2.1 ms |
| 1 piece of music, decoded while it plays | 0.17 ms | 2.9 ms |
| 64 pieces of music at once, which never happens | 9 ms | 139 ms, when all begin |

So 64 sounds take 7 percent of one core. A piece of music of 14 minutes takes its 5 to 7 MB of packets in memory and not 320.

## Decisions

- **A limit of 128 sounds at once**, `Mixer::limit`. The original has none: nothing in its code looks at the priority of a sound except for loading and for sounds that run in step. We keep low numbers, as the records mean it: shots of the player's weapons have 64, most sounds 128, insects far away 192 and 255.
  Sounds that give way, and those that are too far away, go on without being heard and cost next to nothing.
- **`f4-audio` depends on `f4-forms`**, for categories, outputs, echoes and effects as the records have them.
- **The echo's volumes are factors.** `SoundEffect::Delay` in `f4-forms` says that `wet` and `feedback` are in percent, but the game multiplies with them as they are, and the 10 in the owner's files are from 0.15 to 0.6. Its comment should be changed; the file was not mine.
- The mixer can be moved to another thread (`Send` is checked at compile time), and the output calls its source on a thread of its own. How the game's thread reaches the mixer is open: a channel with changes fits best, as the game has its queue of messages.
- Packets are read from memory. Sounds are at most 7 MB packed, so nothing streams from the disk.

## What the owner should listen to

Nobody has heard any of this. Good headphones, and for the last point a second pair of loudspeakers:

1. `f4 play "Fallout4 - Sounds.ba2" "Sound\FX\MUS\Radio\Institute\MUS_Institute_Strauss_BlueDanubeWaltz.xwm"`: no cracks, no gaps, also after some minutes.
2. A short noise and a spoken line with `around`: it begins in front, goes to the right, behind and to the left in 8 seconds. Stereo cannot tell front from behind; the original cannot either.
3. With `away`: it gets quieter and duller, comes back, and is a little higher on the way back.
4. With `echo`: a large hall. Is it smooth, or does it ring like metal?
5. With `radio`: a spoken line as from a small loudspeaker.
6. On 5.1 or 7.1: whether `around` uses all loudspeakers in the right order.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Pitch of sounds while the listener moves | Takes the way north for the way up, and the other way round | Right | Who runs north or south near one of the few sounds with Doppler | `a_sound_is_higher_for_one_who_runs_towards_it` in `crates/f4-audio/src/mixer.rs` |
| Very many sounds at once | All play | 128 at most, by priority and volume | Nobody, or who misses the quietest of 129 sounds | `those_that_matter_least_give_way_and_go_on_unheard`, same file |
| Sounds that repeat and are too far away | Stop, and begin from the start when one comes near | Go on unheard | A noise does not begin anew at the border | the same |
| Sounds that stop or pause | Are cut off | Fade out within 10 ms | No crack | `a_sound_pauses_goes_on_and_stops`, same file |
| Volumes and places | Are worked out every 66 ms and jump | Every 10 ms, and go evenly to the new value | Sounds that pass close by are smoother | `volumes_change_evenly` in `crates/f4-audio/src/matrix.rs` |
| Echo of a place | An effect of Windows | Our own, with the same numbers | How a hall sounds | `echoes_are_gone_after_the_time_of_the_place` in `crates/f4-audio/src/reverb.rs` |
| Echoes of a sound that take more than 100 ms in stereo | Write behind the end of their memory | Work, up to a second | Mods | `an_echo_comes_again_and_again` in `crates/f4-audio/src/effect.rs` |
| Categories whose parents lead back to them | Hang | Count as having no parent | Broken mods | `categories_that_are_their_own_parents_end_nowhere` in `crates/f4-audio/src/category.rs` |

For "Found, and not changed yet": the echo of a sound cuts off only the upper half of a wave that is too loud.

## Ledger

664 rows, as tab-separated lines through `cargo xtask mark -`. Of `directx` none is left. Of `bsaudio` 335 are left, all for the next slices below.

- 134 ported, 133 dropped with the reason, 397 generated.
- **Bulk rule for the 397**: members of hash tables, arrays, trees, smart pointers, event sources and factories, and the start and end of globals, by name. Of 64 random ones, 62 were only that. Those two (one sorts the parts of a sound, one shuts everything down), all other destructors of whole objects, and everything whose name has `lambda`, `ConditionalRemove` or `Visitor`, were left out.
- Functions of other folders that were ported too, but whose rows are not mine. For the main agent, with the proof `crates/f4-oracle/tests/mixing.rs::…`:

```
cargo xtask mark ported "f4_audio::category::Categories::volume crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd570
cargo xtask mark ported "f4_audio::category::Categories::set_volume crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd5f0
cargo xtask mark ported "f4_audio::category::Categories::speed crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd630 0x1404bd860
cargo xtask mark ported "f4_audio::category::Categories::set_speed crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd660
cargo xtask mark ported "f4_audio::category::Categories::attenuation crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd670
cargo xtask mark ported "f4_audio::category::Categories::is_paused crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd770
cargo xtask mark ported "f4_audio::category::Categories::fade crates/f4-oracle/tests/mixing.rs::categories_have_the_same_volumes_and_speeds" 0x1404bd750 0x1404bd7f0 0x1404bd830
cargo xtask mark ported "f4_audio::falloff::Falloff::reach crates/f4-oracle/tests/mixing.rs::sounds_get_quieter_with_the_same_distance" 0x1404c0220
cargo xtask mark ported "f4_audio::falloff::Falloff::new crates/f4-oracle/tests/mixing.rs::sounds_get_quieter_with_the_same_distance" 0x1404c0240
cargo xtask mark ported "f4_audio::falloff::Falloff::volume_at crates/f4-oracle/tests/mixing.rs::sounds_get_quieter_with_the_same_distance" 0x1404c05d0
cargo xtask mark ported "f4_audio::speakers::Speakers::chosen crates/f4-oracle/tests/mixing.rs::sounds_are_as_loud_from_each_loudspeaker_as_in_the_game" 0x1404c08a0
```

## Not tested

- How anything sounds.
- Windows' output, and real devices. A device that goes away: `f4 play` ends with an error some seconds later, and nothing looks for another one.
- Snapshots and compression against the game: their steps (`TESAudio::UpdateActiveSnapshot`, `UpdateCategoryCompressionLevels`) were read, and only the volumes that they lead to were compared.
- The messages that start and end fades in the original. Its functions for single moments were compared, and the order of things only with numbers worked out by hand.
- The cost on the owner's machine, and with the rest of the game.

## Slices that should follow

1. **The level of sounds for the motors of a controller and for compression**: the original sends each sound to up to three "monitors" (`MonitorAPO`, `SetMonitorSendOnVoice`, `BGSAudioMonitors`), which measure it.
2. **Sounds that run in step** (`SyncedPlaybackManager`): layers of music, where one leads.
3. **Sounds of several parts by distance** (`BSMultisound`): at most four of its parts play. Belongs to the sound descriptors.
4. **Sounds that follow an object**, another place or output for all sounds of an object, and a speed for all sounds of an output (`MovingRefrMap`, `OutputOverrideMap`, `OPMFrequencyOverrideMap`).
5. The queue of snapshots by priority (`TESAudio`), with `Categories::snap_to` at its end.
