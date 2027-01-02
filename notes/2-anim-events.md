# 2-anim-events: which clip comes after which event, and animations for two

Parts of slices 28, 31 and 32 of `notes/2-map-engine.md`. **No new dependency.** Begun at `claude/2-train11`. No shared type was changed. Lines in files that were there: `library.rs`, `idles.rs` and `lib.rs` of `f4-animation`, and `tests/kinds.rs`. Besides, a test in `idles/tests.rs`: it compared the spelling of names, which depends on what test runs first, and so failed now and then in CI. It compares the names now.

**One thing for the owner of `f4-world::furniture`:** the comment of `Steps` names the events `SyncFootLeft` and `SyncFootRight`. Their names are `SyncLeft` and `SyncRight`: `SyncFoot...` is only what the decompilation calls the variables. Nothing of the code depends on it. I did not change it, as it is not my file.

## Result

| Where | What |
|---|---|
| `f4_animation::library::events` | `Events`: for each behavior graph its events, with their clips and whether the animation moves whoever plays it (`AnimEventInfo`). `first_clip`, `of` for `interactions::attacks`, and `idles_of`: the graph whose idles it uses |
| `f4_animation::library::partners` | `Partners`: which events of two graphs belong to one scene, and where each of the two begins (`SyncAnimData`). `reply`: what the other one has to play. `seen_from_leader` and `draw_together`: where they have to be, and how they get there |
| `f4_animation::idles::files` | `Known` implements the trait `Files` with `Events` and `Clips`. `Course`: where a clip leads somebody, how long it takes, and when the feet touch the ground |
| `tests/kinds.rs` | Each folder of `AnimTextData` is named with what reads it. A new folder there fails the test now |

**How it fits together**, as `tests/anim_events/ways.rs` goes it, from the files to points in the world:

1. `Events::add` gets every file in `AnimTextData\AnimEventInfo`, and `Partners::add` those in `SyncAnimData`, but for `DirList.txt`. Files of add-ons come after those of the game.
2. `Graph::of_set(set, events.idles_of(set.behavior))` for each set of `sets_for`.
3. `interactions::find` with a `Known`. Its `exists` has to take any extension: names of idles end in `.hkx` or `.hkt`.
4. For each `Interaction`: `Clips::find`, then `Course(found).end()` and `steps()` make a `Way` for `Site::entries` and `Site::exits`.

For two people: `partners.reply(graphs, event, other)` says `Alone`, `Impossible` or `With(event)`. Graphs of the player for the view through their eyes come first in `graphs`.

## Proof

`cargo test --workspace --test anim_events -- --include-ignored`: 11 tests, about 45 s in debug and 6 s in release. With `F4_ALL_CLIPS=1`, more people at each piece of furniture and all graphs: 18 s in release. Profiles: `exe base meshes plugins`, and `dlc` besides. It passes with and without the archives of the add-ons.

| What | Compared with the game |
|---|---|
| Events | All 147 files: 5,313 events with their clips, and the idles of 63 graphs that wrap others. 3,000 made-up files of versions 1 to 3 |
| Partners | 2,599 graphs, 199 events: 328,192 marks. 97,603 replies. 6,000 made-up files of versions 1 to 5, with events that are there twice |
| Where two people have to be | 5,000 scenes of three |
| How they get there | 40,000 steps with two or three people |
| Where clips lead | 44,497 clips of all graphs for furniture and those of the single file, at three times each, and 2,000 made-up ones that lean |
| **Ways into all furniture, from the files on** | 1,856 pieces with 768 kinds of people: each race with each group of labels that a set wants. 164,853 times, 712,502 points. 1,774 pieces are used by somebody |

In the last one, the game loads the sets of all races, the idles of all plugins and the files itself, and finds the ways with its own functions. Only these are made up: labels of who uses it, answers to conditions (half of the time all are true), and that nothing is in the way. `tests/idles` has compared what these stand for.

**Tolerances:** places in the world within 0.02 units and a thousandth of the lengths of the ways to the marker and from there, and angles within 0.002, as the game has faster stand-ins for the sine and the arc tangent. Clips within 0.001 units. Steps of two people within 0.002. Marks, events, times and replies are the same bit for bit.

### Planted errors

32, one at a time, in all three modules. 26 were found at first. The six that were missed have cases now that find them: graphs that wrap others in made-up files (three), and made-up clips that lean, are mirrored and begin in the middle of their animation (three). None of the game's own clips leans at its start.

## Decisions

- **`GraphEvent` of `idles::interactions` is what `Events` gives.** So there is one type for an event, and the trait `Files` fits as it was.
- **Nobody keeps these files for the whole program.** The original has two stores for everybody, which read whole folders when told to. Whoever has the archives gives the contents here.
- **Files of the first version of `SyncAnimData` are read and give nothing**, as in the original: they do not say for which graph they are.
- **The game's own file says that it has 26 lists, but has 25.** So lists that are missing at the end are no error. Anything else that is missing is.
- **`draw_together` gets the pull of gravity from outside**, as only physics knows whether somebody has ground below the feet.

## Differences from the original, for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Two lists in `SyncAnimData` with the same scenes and places, but other events | The second graph gets the events of the first, and not its own: a checksum leaves out the names | Each graph has its own events | Mods with animations for two whose places are the same as in another file | `graphs_with_the_same_places_keep_their_events` in `tests/anim_events/partners.rs`, which shows both |
| Graphs that wrap each other in a circle | Never ends | It stops after each was there once | Mods that do so work | `wrapping_graphs_use_idles_of_others` in `library/events.rs` |
| A place or a turn without all its numbers | Reads a bad address | An error | Nobody | `damaged_files_change_nothing` in `library/partners/tests.rs` |
| Counts that are higher than what the file has | Goes on with empty events, up to 4 billion | An error, but for lists at the end | Nobody | `counts_have_to_fit`, `damaged_files_change_nothing` |

The first one is fixed in the same commit that ports it, not in one of its own: the test shows the original's result beside ours.

**Found and kept:**

- An event that a graph has twice: only the first one counts for its clip, also if it has none. In `SyncAnimData`, the last one counts, and takes the place of the first too.
- Who wants to play an animation for two can get **their own event** as the answer for the other one, if the other's graph has no other event for the scene.
- The clip's own speed does not count for where furniture leads, and steps of feet count from the start of the animation, also if the clip leaves out a part of it.
- People who stand nearly in the same place turn the long way around if their angles are on both sides of half a turn.

## Left for others

**For "a graph that runs for somebody" (slice 28) and "two bodies in one animation" (32)**, all `todo`:

| Rows | What they are |
|---|---|
| The whole `BGSSynchronizedAnimationInstance` and most of `BGSSynchronizedAnimationManager` | Scenes that run: who is in one, when it begins (`EvaluateAction`), what each step does with bodies, what happens if one leaves, whether two see each other, and saves of it. `InspectAction` is `Partners::reply`, with the rule that nobody does this to the player in V.A.T.S. |
| `UpdateModelSpace` 0x14080e860 | `seen_from_leader` is its arithmetic, and compared. It also lets people go whose animation is over |
| `GetAnimationDataAtTime` 0x140803da0, `SumAnimationDataToTime` 0x1407ffe10, `GetAnimationEndTime` 0x140800140, `GetTimesForClipDataFromEvent` 0x1407fff40 and 0x140800120 | `Course` does this for one clip that nobody plays, and is compared for that. For a running graph, they mix several clips by their weights and speeds |
| `GetAnimationEndpoint` 0x140801a40 | The end is compared. It also gives speeds at the start and at the end |
| `IsFileInHkxDB` 0x140803620 | Whoever has the archives answers it. The test lets the game ask its own |

## Not tested

- The part of gravity in `draw_together` (`fall`): only by our own test, as it needs people with physics in the game.
- Lines with more than 511 letters (events) or 1,023 (partners), which the original cuts. The longest in the files has 82.
- Nobody looked at it in motion, as nothing uses it yet.
- 82 pieces of furniture have no way in for anybody in the game and here alike. Why was not looked at.

## Checked against the rules of `rust-port`

The whole diff, for `own`, `err`, `api`, `type`, `trait`, `name`, `num`, `pat`, `closure`, `coll`, `doc`, `test`, `unsafe`, `lint` and `anti`. Repaired: labels of people in a test came in the order of a `HashSet`, a flag in place of an empty list, and a comment that claimed more than is known.

Left aside:

- `test-proptest-properties`: made-up files depend on each other (the same graph again, one that wraps another), so the tests draw them with `Random` and fixed seeds.
- `num-float-compare`: the tolerances above.
- `type-no-stringly`: `Course` knows the names `SyncLeft` and `SyncRight` as text, as they are what the files say. It is the place where they become fields.

## Ledger

52 rows closed: 22 `ported`, 14 `generated` and 16 `dropped`. The commands, with tabs between the columns:

```text
ported	f4_animation::library::events::Events::add crates/f4-oracle/tests/anim_events/events.rs::all_versions_of_events_are_read_alike	0x14002b6c0 0x14002ba10
ported	f4_animation::library::events::Events::of crates/f4-oracle/tests/anim_events/events.rs::graphs_have_the_same_events	0x14002aee0 0x14002b530 0x14002c4c0
ported	f4_animation::library::events::Events::first_clip crates/f4-oracle/tests/anim_events/events.rs::graphs_have_the_same_events	0x14002aec0 0x14002b3f0
ported	f4_animation::library::events::Events::idles_of crates/f4-oracle/tests/anim_events/events.rs::graphs_have_the_same_events	0x14002af10 0x14002b5f0
ported	f4_animation::library::events::is_wrapping crates/f4-oracle/tests/anim_events/events.rs::graphs_have_the_same_events	0x1414b0030
ported	f4_animation::library::partners::Partners::add crates/f4-oracle/tests/anim_events/partners.rs::all_versions_of_partners_are_read_alike	0x140813450 0x140812460
ported	f4_animation::library::partners::read_parts crates/f4-oracle/tests/anim_events/partners.rs::all_versions_of_partners_are_read_alike	0x140812ca0
ported	f4_animation::library::partners::Partners::mark crates/f4-oracle/tests/anim_events/partners.rs::animations_for_two_are_the_same	0x140813bf0 0x140813cc0 0x140819940
ported	f4_animation::library::partners::Partners::reply crates/f4-oracle/tests/anim_events/partners.rs::animations_for_two_are_the_same	0x140813a70 0x140813800
ported	f4_animation::library::partners::Partners::farthest crates/f4-oracle/tests/anim_events/partners.rs::animations_for_two_are_the_same	0x140813560
ported	f4_animation::library::partners::draw_together crates/f4-oracle/tests/anim_events/together.rs::people_come_together_in_the_same_way	0x14080ec30
ported	f4_animation::idles::files::Known::has_clip crates/f4-oracle/tests/anim_events/ways.rs::ways_into_all_furniture_are_the_same	0x140801950
ported	f4_animation::idles::files::Known::has_clip crates/f4-oracle/tests/anim_events/courses.rs::clips_after_events_lead_to_the_same_place	0x1407ffd20
generated		0x14002ae50 0x14002b110 0x14002bda0 0x14002cec0 0x14002e650 0x1408151a0 0x1408152b0 0x140815380 0x140815f30 0x140817100 0x1408173d0 0x140817500 0x140817bd0 0x140819fb0
dropped	Whoever needs the files owns what was read of them; there is no store for everybody	0x14002ae60 0x14002ae90 0x14002b030 0x140812790
dropped	Whoever has the archives reads the files and gives their contents	0x14002b290 0x14002b2f0 0x14002c110 0x14002e780 0x1408128a0 0x140812910 0x140814e10
dropped	Tells stores that the files can be read or are to be forgotten; their owner does that	0x14002d460 0x14002d510 0x14002ee80 0x14002f160 0x14002fb40
```
