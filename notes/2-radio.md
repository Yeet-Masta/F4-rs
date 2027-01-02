# 2-radio: which station plays where, and what

`f4-gameplay` now uses `slotmap`, and so does the program of the tests with it. Both were in the workspace, so there is no new dependency. No shared type is changed.

## What is there

`f4_gameplay::radio::Radio` connects transmitters with receivers. A receiver is a radio in the world, or the Pip-Boy, which is always there.

| File | What |
|---|---|
| `radio.rs` | `Radio`: radios that are added, turned on, set and heard; music and voices on all radios that hear them; `update` for each frame |
| `radio/reception.rs` | How strong a station is, when that is measured again, ways through doors, and repeaters, of which the best signal counts for all. `RadioSettings` has the ten settings |
| `radio/pip_boy.rs` | The Pip-Boy: tuning, stations found and lost, going off with the signal and on again with it, rooms, and what a save keeps |
| `radio/transmitters.rs` | Stations and repeaters that come and go |
| `radio/sounds.rs` | What plays on which radio, in step with each other, and where music begins |
| `radio/broadcast.rs` | `Broadcast`: an action of a scene on the radio. A station's program is made of these |

**What plays if nobody listens.** The original has no clock for stations. An action that *begins* while nobody listens ends in the same frame, and its scripts run as if it had been heard. So a program rushes through its conditions until somebody turns on a radio. Music that somebody *did* hear goes on by the clock: `Broadcast` counts its seconds, and who comes back hears the moment that it has reached.

**Songs, speeches and news in their order** are actions and phases of scenes. Which one is next, and its conditions, is `Performance` of `2-dialogue`, and is not built again here.

**What others have to do** comes out as `Notice`: messages, events for scripts and the Pip-Boy, the click, the game's own music that has to be silent.

What is asked of others is in three traits:

| Trait | Asks | Who can answer |
|---|---|---|
| `Sounds` | Begin, follow, fade, seek, set volumes; is it heard, paused, how long is it | `f4_audio::Mixer` of `2-mixer`, with the default objects for outputs and categories |
| `Surroundings` | How a reference sends (`XRDO`, or what makes it a repeater), where it is, how far two are apart, ways through doors | `f4-world`, `2-path-builder` |
| `Voices` | Choose, say and skip lines, holotapes | `2-dialogue` |

To connect it with scenes: `Cast::start`, `update` and `end` of `2-dialogue` call those of `Broadcast` for `ActionKind::Radio`, and keep one `was_heard` for each scene (the original has it as bit 7 of the scene's flags).

**Saves.** `found_stations` and `restore_found_stations` are the frequencies of `f4_save::player::KnownStations`. Whether the Pip-Boy is on, and its frequency, are fields of the player: the original loads them with `tune_pip_boy` and, when loading is done, `switch_pip_boy` with `Click::Silent`. `Broadcast` has the fields of `f4_save::scene::RadioAction`. Radios in the world are saved with their reference.

## Proof (C1)

`crates/f4-oracle/tests/radio/`, run as `--test radio`. It is a folder and not the single file of the brief, as it has five parts. Profiles `exe` and `plugins`, 8 to 13 s in debug.

The game's own radio runs: its tables, its repeaters, its searches. Stand-ins are sounds, ways, `GetTransmitterData`, names, events and everything about talking. Distances and whether two are in the same world are the game's own functions for both sides.

| Test | Compared |
|---|---|
| `stations_are_as_strong` | The strength, for any numbers and other settings |
| `radios_play_the_same_in_a_made_up_world` | 300 worlds with 5 radios, the Pip-Boy, 8 transmitters and 150 steps each: some 20 kinds of events at random, a third with other settings, a third with sounds that cannot be played |
| `the_owners_stations_are_heard_alike` | All stations that the owner's plugins place, with their real places and ranges. 1,200 visits by the player and five radios, inside and beyond the range |
| `programs_of_the_owner_go_on_in_the_same_way` | All 2,276 radio actions of the owner's scenes, six times, on a clock of more than a day, while radios are turned on and off, things pause, and transmitters are disabled |

After each step these are the same: every sound with its content, output, place, and each volume and moment that it was given, bit for bit; what others are told, in order; and the answers to all questions. The made-up worlds also compare what a save keeps.

`F4_ALL_RADIOS` takes 20 times as many of all but the first. All of that passed in release, in 33 s.

Six tests in `f4-gameplay` need no game, among them the song that goes on while the Pip-Boy is off, with its moment worked out by hand.

**36 planted errors.** 33 were found at once. Two were missed, and the tests were repaired until they found them: repeaters never changed what they repeat, and lines with music never came together with an action that is over. One is still not found, as it makes no difference: `<` for `<=` where frequencies may differ by 0.01, which no two frequencies near 100 do exactly.

## Where the C++ is not what the machine code does, or misleads

- `BGSAudio::QDefaultSpeedOfSound` is in truth `fRadioStationFuzzyRange`.
- `IsPlayerListening` asks for the station that is *heard*, not for what the dial is set to.
- `GetPlayerDistanceToTransmitter`, `SetReceiverActive` and their like take a pointer to the handle.
- After loading, only transmitters that the Pip-Boy can be set to are measured anew.

## Decisions

- **Radios go through stations in the order of their references.** The original uses the order of a hash table of handles. It decides which of several radios leads, and which way is looked for first. The tests give the original's table the same order.
- **The Pip-Boy is never taken away.** `remove_receiver` only ends its sounds. The original would go on with freed memory.
- **Noise and volumes are not rounded or smoothed**: that is the mixer's work.
- `Broadcast::left` is nothing until the length is known. The original has -1 for that, so a song with exactly -1 seconds left would begin to wait anew. That cannot be told from chance, and is not kept.
- The silent music (`RadioMusicOverride_DO`), the click, and how radios look are only told.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Repeaters that repeat each other in a circle | Never ends | Each is added once | Mods that build such a circle | `a_circle_of_repeaters_ends` in `crates/f4-gameplay/src/radio/tests.rs` |
| A radio action without anybody who speaks, while music of it is left | Reads at address 0 | Is over | Broken mods | none of its own |
| Repeaters of a station that is taken away | One can be left over, as the list is changed while it is gone through | All go | A station that is still found | `a_repeater_is_heard_where_its_source_is_not`, same file |

Found and kept:

- **If a repeater is found before its source, scripts are told that the source is *not* heard** (`OnPipboyRadioDetection`). It should be the other way round. Locked, as scripts may have got used to it.
- While nobody listens, a program rushes on. Who turns on a radio seldom hears the beginning of what the station's conditions would have it play.

## Not done

- **Who calls it.** Three listeners are still `todo`: when the game begins (0x140cd3130, `reset`), when the player enters a cell (0x140cd3200, `enter_room`), and when something in a settlement is destroyed (0x140cd3260, which ends a repeater).
- The chase from one station to the next and its burst of noise (`PipboyRadioController`) belong to the Pip-Boy's menu.
- What a repeater is, as a reference has it (`MakeTransmitterRepeater`, `GetTransmitterData`), is not in `f4_world::Extra` yet.

## Not tested

- How it sounds, and anything in the running game.
- `Voices::forget_topic`: the speakers of the test are no actors. Read in the machine code.
- `Surroundings::start_search`: the test checks which places and markers the game gives to the search for a way, but the search itself is a stand-in.
- Reading frequencies from a save with `restore_found_stations` was compared with the numbers only. Their bytes are `2-save-people`'s.

## Slices that should follow

1. Scripts: `Game.SetPlayerRadioOn` and its relatives, `ObjectReference.MakeTransmitterRepeater`, `SetRadioOn`, `SetRadioFrequency`, `SetRadioVolume`, and the events of `Notice::Transmitter`.
2. `Sounds` for the mixer, and default objects for outputs and categories.
3. `Voices` with the lines of `2-dialogue`, for its slice "talking itself".

## Ledger

Of 287 open rows of `RadioManager`, `main` had closed most members of containers meanwhile. This branch marks 136 more: 80 ported, 9 dropped, 47 generated. Three are left, see above.

- **Bulk rule for the 47**: members of hash tables, arrays, caches of objects and `std::function`, and the start and end of globals, by name and place in the file. Functions whose body has a rule of the game were taken out first, by reading each one that has `lambda` in its name.
- Rows of other files that were ported too, for the main agent:

```
cargo xtask mark ported "f4_gameplay::radio::broadcast::Broadcast::start crates/f4-oracle/tests/radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way" 0x1402c7300
cargo xtask mark ported "f4_gameplay::radio::broadcast::Broadcast::update crates/f4-oracle/tests/radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way" 0x1402c77e0
cargo xtask mark ported "f4_gameplay::radio::broadcast::Broadcast::end crates/f4-oracle/tests/radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way" 0x1402c76a0
cargo xtask mark ported "f4_gameplay::radio::broadcast::Broadcast::play_part untested: read in the machine code, and the test does the same by hand" 0x140591120 0x14058f140
```

The marks of this branch, where `W` is `crates/f4-oracle/tests/radio/main.rs::radios_play_the_same_in_a_made_up_world`:

```text
ported | f4_gameplay::radio::reception::RadioSettings::strength crates/f4-oracle/tests/radio/main.rs::stations_are_as_strong | 0x140cc5dd0
ported | f4_gameplay::radio::reception::Meter::signal W | 0x140cc6ba0
ported | f4_gameplay::radio::reception::Meter::measure W | 0x140cc3b60
ported | f4_gameplay::radio::reception::Meter::measure_own W | 0x140cc6560 0x140cd26d0
ported | f4_gameplay::radio::reception::Meter::finish_search W | 0x140cc68b0
ported | f4_gameplay::radio::reception::Meter::combine W | 0x140cc6ca0
ported | f4_gameplay::radio::Radio::reset W | 0x140cc0bc0 0x140cc10b0
ported | f4_gameplay::radio::Radio::add_receiver W | 0x140cc14c0
ported | f4_gameplay::radio::Radio::remove_receiver W | 0x140cc1720
ported | f4_gameplay::radio::Radio::switch W | 0x140cc3120
ported | f4_gameplay::radio::Radio::set_volume W | 0x140cc3260
ported | f4_gameplay::radio::Radio::set_frequency W | 0x140cc3340
ported | f4_gameplay::radio::Receiver::set_noise_beside W | 0x140cc3980
ported | f4_gameplay::radio::Receiver::hears W | 0x140cc3a70
ported | f4_gameplay::radio::Radio::play_music W | 0x140cc1e00
ported | f4_gameplay::radio::Radio::play_voice W | 0x140cc2340
ported | f4_gameplay::radio::Radio::play W | 0x140cca770
ported | f4_gameplay::radio::Radio::stop_scene W | 0x140cc2830 0x140cc9fd0
ported | f4_gameplay::radio::Radio::is_heard W | 0x140cc28b0 0x140cc4a00 0x140cca270
ported | f4_gameplay::radio::Radio::has_music W | 0x140cc2900
ported | f4_gameplay::radio::Radio::music_state W | 0x140cc2b30
ported | f4_gameplay::radio::Radio::music W | 0x140cc2ce0
ported | f4_gameplay::radio::Radio::music_length W | 0x140cc2f00
ported | f4_gameplay::radio::sounds::Channel::music_sound W | 0x140cc3780
ported | f4_gameplay::radio::sounds::Channel::catch_up W | 0x140cc3700
ported | f4_gameplay::radio::sounds::Channel::join W | 0x140cc5040 0x140cca9d0
ported | f4_gameplay::radio::sounds::Channel::leave W | 0x140cc84c0
ported | f4_gameplay::radio::sounds::Channel::end W | 0x140cc3800 0x140cd4640
ported | f4_gameplay::radio::Radio::update W | 0x140cc3450
ported | f4_gameplay::radio::Radio::update_receiver W | 0x140cc7f30
ported | f4_gameplay::radio::Radio::follow W | 0x140cc8270 0x140cc8c50
ported | f4_gameplay::radio::Radio::set_noise W | 0x140cc4250
ported | f4_gameplay::radio::Radio::update_channels W | 0x140cc85d0 0x140cc9280 0x140cc9420
ported | f4_gameplay::radio::Radio::retune W | 0x140cc3a00 0x140cc6e50 0x140cc9e10
ported | f4_gameplay::radio::Radio::tune_to W | 0x140cc38c0 0x140cc4f00 0x140cca530
ported | f4_gameplay::radio::Radio::leave_channels W | 0x140cc4b40 0x140cc4c30
ported | f4_gameplay::radio::Radio::new W | 0x140cc5600
ported | f4_gameplay::radio::pip_boy::Radio::look_for W | 0x140cc8090
ported | f4_gameplay::radio::pip_boy::Radio::find W | 0x140cc4510
ported | f4_gameplay::radio::pip_boy::Radio::lose W | 0x140cc60a0
ported | f4_gameplay::radio::pip_boy::Radio::tell_of_source W | 0x140cc5ea0 0x140ccaeb0
ported | f4_gameplay::radio::pip_boy::Radio::switch_pip_boy W | 0x140cc1b90
ported | f4_gameplay::radio::pip_boy::Radio::tune_pip_boy W | 0x140cc19d0
ported | f4_gameplay::radio::pip_boy::Radio::pip_boy_frequency W | 0x140cc1a60
ported | f4_gameplay::radio::pip_boy::Radio::is_pip_boy_on W | 0x140cc1cf0
ported | f4_gameplay::radio::pip_boy::Radio::is_player_listening W | 0x140cc1b20
ported | f4_gameplay::radio::pip_boy::Radio::is_player_in_range W | 0x140cc1ab0 0x140cc7e40
ported | f4_gameplay::radio::pip_boy::Radio::player_distance W | 0x140cc1d40
ported | f4_gameplay::radio::pip_boy::Radio::transmitter_on W | 0x140cc1950 0x140cc87b0
ported | f4_gameplay::radio::pip_boy::Radio::found_stations W | 0x140ccb050
ported | f4_gameplay::radio::pip_boy::Radio::enter_room W | 0x140cc5700 0x140cc57a0 0x140cc5860
ported | f4_gameplay::radio::pip_boy::Radio::after_loading W | 0x140cc5ba0 0x140cd31a0
ported | f4_gameplay::radio::transmitters::Radio::add_transmitter W | 0x140cc10c0 0x140ccadc0
ported | f4_gameplay::radio::transmitters::Radio::register W | 0x140cc7010
ported | f4_gameplay::radio::transmitters::Radio::remove_transmitter W | 0x140cc10d0 0x140cc7a80
ported | f4_gameplay::radio::pip_boy::Radio::found_stations untested: it only copies the list, which was compared | 0x140cc1870
ported | f4_gameplay::radio::sounds::Listener::place W | 0x140cc4880
dropped | Radio::notices takes the place of event sources | 0x140cc3580 0x140cc35a0 0x140cc35c0 0x140cc35e0 0x140cc3600 0x140cc3620
dropped | no singleton: Radio::new and Radio::reset; whoever runs the frame tells it what happens | 0x140cc0b00 0x140cc0b60
dropped | no station is None | 0x140cc1860
generated |  | 0x140cc4400 0x140cc9000 0x140cc90e0 0x140cc9c30 0x140cca120 0x140cca3e0 0x140cca610 0x140cca6c0 0x140cca880 0x140ccab50 0x140ccad10 0x140ccafa0 0x140ccbc70 0x140ccc2d0 0x140ccc440 0x140cccb30 0x140ccccf0 0x140ccdfb0 0x140ccefd0 0x140ccf240 0x140ccf3a0 0x140cd01a0 0x140cd0320 0x140cd0480 0x140cd0560 0x140cd0670 0x140cd1570 0x140cd15e0 0x140cd1650 0x140cd16c0 0x140cd1730 0x140cd1bc0 0x140cd1e00 0x140cd2120 0x140cd42a0 0x140cd43b0 0x140cd4490 0x140cd4570 0x140cd4720 0x140cd59b0 0x140cd5b40 0x142a9bb60 0x142a9bb80 0x142a9bc20 0x142a9bc90 0x142a9bd30 0x142bd7b20
```
