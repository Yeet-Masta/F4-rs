# 2-procedures-guard: keep away or keep watch

Slice 28 of `notes/2-ai-map.md`. It begins at `claude/2-train12`. No new dependency.

## What is done

`f4_ai::packages::tree::guard` has eight procedures, each with its frame, its end, and its part of a save:

| Procedure | Type | What it does |
|---|---|---|
| `Flee` | `flee::Flee` | Runs away from whoever is closest, through a door if there is one, or to where the package says |
| `StayAway` | `stay_away::StayAway` | Lets somebody flee (`Deed::Flee`) as soon as one of these people is too close |
| `Guard`, `GuardArea` | `watch::Guard` (`go_on`, `go_on_in_areas`) | Looks for the first one who is too close and whom the guard suspects, and warns them |
| `KeepAnEyeOn` | `watch::KeepAnEyeOn` | Follows who was seen in an area and is behind something now |
| `Hover`, `Orbit` | `flight::Hover`, `flight::Orbit` | Fly to a place, and hover there or circle around it |
| `FlightGrab` | `grab::Grab` | Flies to somebody and grabs them. Far from the player, it kills them |

`suspicion::Search` finds whom to warn. It stands alone, as the package for warning somebody asks it too. `Guard::guards_any` answers the condition `GetIsWarningAbout`.

In shared files: one line in `packages/tree.rs`, and `Area::save` and `load` in `packages/places/saves.rs` are split, since a guard writes first which areas there are and then the areas. Their bytes are the same as before.

### What others have to give

What a procedure is told comes as `Given` (its inputs and where things are), `Runner`, `Flyer` or `Sentry`. What is done comes out as `Route` (a way to ask for) and `Deed` (everything else), in the order of the original.

| What | For | From |
|---|---|---|
| `Others`, `suspicion::Strangers` | Who is dead, paralyzed, in a faction, an owner | Slices 10, 29 |
| `Doer` | The way somebody goes now, asking for another one, and every `Deed` | Movement and ways (slices 11, 12), flight |
| `flee::Fugitive` | The procedure `Travel`, mounts, doors around somebody, how many searches a frame allows | Slices 23 and 25 |
| `watch::Watcher` | Whom somebody knows, a look at them, whether they are an enemy | Detection and `combat` |
| `saves::WayArchive`, `TravelArchive` | Ways and travelling in a save | Slices 12 and 23 |

- `Deed::Flee`, `Watch` and `Warn` are packages that the game makes (slice 31). Their data is there.
- The enum of what all procedures remember, with `Performer` and `Keeper`, has to call these types.

## Proof

`crates/f4-oracle/tests/procedures_guard` (C1), with `exe pdb plugins`: nine tests, 12 s in debug on four threads. The game's functions and ours go through the same made-up worlds for up to 15 frames. Compared in each frame: every request and deed in its order, how it went, and what is remembered, as the bytes of a save for areas. What the game's functions call in the rest of the game (ways, flight, animations, packages, detection) is replaced by functions of the test, which write down how they were called.

With `F4_ALL_PROCEDURES=1` each test does 50 times as many worlds. That was run once in release for all nine, and passes. It takes about two minutes for each of the longest, and found two mistakes of the test itself: cases in which it let the game crash or took an area away from it.

`guard/tests.rs` has six tests with numbers checked by hand, which need no game.

### Planted errors

50 errors were planted in our code, one at a time. 49 were found:

| Errors in | Number | Found by |
|---|---|---|
| Whom to avoid | 3 | `fleeing::people_stay_away_the_same`, one of them also by `people_flee_the_same` |
| `Flee`: limits and distances, doors, hazards, shouting, when they have escaped | 17 of 18 | `fleeing::people_flee_the_same` |
| `StayAway`: how far, limits | 3 | `fleeing::people_stay_away_the_same` |
| `Hover` | 3 | `flying::hovering_is_the_same` |
| `Orbit` | 4 | `flying::circling_is_the_same` |
| `FlightGrab` | 5 | `flying::grabbing_is_the_same` |
| Whom to warn | 6 | `watching::the_same_people_are_warned_next`, four of them also by `guards_watch_the_same` |
| `Guard` | 3 | `watching::guards_watch_the_same` |
| `KeepAnEyeOn` | 2 | `watching::people_keep_an_eye_on_the_same` |
| Saves | 3 | `saving::saves_are_the_same` |

Two of them were only found after people could be at the same place, and exactly as far away as the limit.

Not found: that a door from before stays while it is no time to look for doors. It only matters if somebody has a door and a refuge at once, and loses the refuge and everybody to flee from in the same frame. The made-up world does not get there.

## Not tested

- Nothing was compared with the running game.
- Ways in saves. Those are in a part of the save that belongs to paths, so the test only has "no way", and travelling that has just begun.
- What the functions do that the test replaces. Nothing was done to check `Deed`s beyond their order and values.
- Inputs that make the original crash, see below.

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| Somebody flees, and nobody is there to flee from when the way is asked for | Crashes | Asks for no way |
| Guarding a reference that is gone | Crashes | Guards an area where nobody is, and looks again in the next frame |
| The guarded thing is gone, and guards warn from that same area | Frees the area twice | Does not |
| Keeping an eye on a list of people | Leaves out the first one, and reads one behind the end | Looks at all of them |
| Circling around a place that is no longer valid | Goes on for a frame, and can even count as done | Fails at once |
| A list of forms that is in itself, for whom guards suspect | Overflows the stack | Stops after 16 lists |
| Somebody who is deleted | Some of these procedures only look at who is disabled | Both count as absent |

Found, and kept as they are:

- The first one of the people to avoid who is gone ends the search for the closest. Those behind them do not count until the next frame.
- People who have a goal only travel until they are in its room or world. There they run, and if the goal is a place without a reference, they count as done at once.
- A dead target of a grab is lost, but not while the person does something in the air.
- Guards suspect nobody if the package has a kind of target that the game does not know.
- People look for doors with the timer that is otherwise for those who lie on the ground and cannot die.
- In low detail, `Hover` does not count its search for a way among those that a frame allows. Here `Doer::set_out` always counts.

## Decisions

- **Deeds are a list, not calls into traits for each.** The test compares them as they are, and who carries them out can do so later.
- **A way is a number with a stage.** The original keeps a pointer to a request and asks it six questions. Only four answers matter: failed, waiting, going, there.
- **The comments in the C++ are wrong in a few places.** The machine code decided: the "contains" of a goal is "in the same space", and a guard keeps an eye on who was noticed once and is now behind something.

## Left over

41 rows of the slice stay `todo`:

- 33 about names and types of inputs (`ExpectedParam`, `init_k…ParamTypes`, `GetDefaultTypeName`), as for the other procedures. Which inputs are needed is in `tree::needs`.
- 7 of `GetMentalOnly`, `GetCanSucceed` and `GetContinueWhenDone`. They are virtual, and no call was found, so what their answers are for is not known.
- `UpdateActorSpeed` 0x1406e63c0: what `Deed::AnimateSpeed` has to do. It needs the animations of movement.

Slices that should follow: 31 (packages made by the game), for `Deed::Flee`, `Watch` and `Warn`, and one that joins all procedures to one `Performer`.

## Ledger

121 rows: 86 `ported`, 21 `generated`, 14 `dropped`. They were marked with one `cargo xtask mark -`. The reasons for `dropped`:

- "registers the class or its names for a factory; enums take their place"
- "links are numbers of forms, so nothing has to be looked up after loading"
- "does nothing: there is nothing to end"

The lines are like these, one for each function of ours:

```
ported	f4_ai::packages::tree::guard::flee::Flee::run crates/f4-oracle/tests/procedures_guard/fleeing.rs::people_flee_the_same	0x1406d46e0
ported	f4_ai::packages::tree::guard::watch::Guard::watch crates/f4-oracle/tests/procedures_guard/watching.rs::guards_watch_the_same	0x1406e2450
```
