# 2-procedures-live: how people spend their time

Slice 26 of `notes/2-ai-map.md`: the procedures `Sandbox`, `Sit`, `Sleep`, `Eat` and `UseIdleMarker`. Begun at `claude/2-train12`. No new dependency.

## What is done

All in `f4_ai::packages::tree::live`:

| File | Holds |
|---|---|
| `rest` | Sitting and sleeping: goes to furniture, uses it, and takes reserved places after there was none |
| `meal` | Eating: a food, any of a kind, the best that one has, or only pretending |
| `idle_marker` | Going to an idle marker, turning, and its idles in their order or by chance |
| `sandbox` | One frame of a sandbox: comes back to the area, goes on to the next one, begins and ends pastimes |
| `sandbox/appointment` | When people sleep and have breakfast, lunch and dinner |
| `sandbox/look_around` | What there is to do in the area, and which of it the package allows |
| `sandbox/choice` | The choice by weight |
| `sandbox/ways_in` | Up to five searches at once for a way that leads into furniture without a stop |
| `saves` | All five in saves, and how they go on after loading |
| `loading` | Where somebody is put who is loaded in the middle of one, and furniture that they are in at once |

Shared files: one line in `packages/tree.rs`, and `Moment::saved` and `Moment::from_saved` in `packages/range.rs` can now be used in all of `packages`.

## What others have to give

| What | For | From |
|---|---|---|
| `live::Resident` (about 90 questions and deeds) | All of it | `f4-gameplay`, once it has actors |
| Its type `Use` | Using furniture (`BGSProcedureActivateExecState`) | `2-procedures-use` |
| Its type `Stroll` | Strolling in an area (`BGSProcedureWanderExecState`) | `2-procedures-walk` |
| Its type `Path` | A way that was asked for | Slices 11 and 12 |
| `saves::Keepsakes` | The same three in saves | The same |
| `loading::Loaded` | What only matters when somebody is loaded | `f4-gameplay` |
| `meal::Food::usual` | The default object `EatPackageDefaultFood` | `f4-gameplay` |

For `tree::saves::Keeper`, the kinds are `Remembered::Sandbox`, `SitSleep`, `Eat` and `UseIdleMarker`.

## Proof

`crates/f4-oracle/tests/procedures_live` (C1, profiles `exe pdb`, 8 tests, 18 s in debug on 4 threads, 7 s in release). The game's own functions run on objects that its constructors make. About 130 functions that ask people, things and the world are answered from a made-up world, and ours get the same answers from a copy of it. In each frame, all requests in their order, the result and everything that is remembered have to be the same. Floats are compared bit for bit or by their shortest text.

| Test | How much | What |
|---|---|---|
| `people_sit_and_sleep_alike` | 4,000 people, 40 frames | With saves of two versions |
| `people_use_idle_markers_alike` | 4,000 people, 40 frames | With saves, and being asked for another idle |
| `people_eat_alike` | 10,000 people, 25 frames | With saves, inventories and records |
| `people_spend_their_time_alike` | 600 people, 150 frames | All five stages and seven pastimes, with saves, things that go away and others who take places |
| `the_same_ways_are_smooth` | 20,000 ways | |
| `people_who_rest_are_loaded_alike` | 20,000 people | |
| `people_at_idle_markers_are_loaded_alike` | 1 | |
| `people_in_a_sandbox_are_loaded_alike` | 3,000 people | |

Saves: the game writes the same bytes as we do, reads ours, and has the same in memory afterwards, also after `InitLoadGame`. Then both go on with what was loaded. Ways, the use of an object and strolls are only numbers in these saves.

With `F4_ALL_PROCEDURES=1`, each does 10 times as much. That was run once in release, one test after the other, and all agreed: 72 s, of which 43 s are the sandbox. It takes several GB of memory, as the objects of the game are not freed. Before, it had found one error that the usual run misses: directions that are more than a turn and a half apart.

Seven tests in `live/tests.rs` have numbers worked out by hand and run in CI.

### Planted errors

31, and all were found.

| Error | Found by |
|---|---|
| Reserved places are never taken | sit and sleep, spend time |
| Sleepers do not close their eyes | sit and sleep, spend time, loaded in a sandbox |
| The sequence of idles goes one too far | idle markers |
| A marker that waits for less than 0 seconds | idle markers |
| Time since the beginning is wrong after midnight | spend time, loaded in a sandbox |
| Standing meal does not count | spend time |
| Weights do not grow | spend time, loaded in a sandbox |
| Groups do not count | spend time, loaded in a sandbox |
| Things in another room get no score | spend time, loaded in a sandbox |
| Everything is of any kind | spend time, loaded in a sandbox |
| The way in after a place in use is not passed over | spend time, loaded in a sandbox |
| The last curve is looked at at 0.94 instead of 0.95 | smooth ways |
| The appointment that has just ended is never planned again | spend time |
| Saves never have the flag for reserved places | sit and sleep, spend time |
| Two numbers of a chance changed places | spend time |
| Another order after something is gone | spend time |
| Reserved places taken after loading | spend time |
| Those who walk perch as well | loaded at rest |
| Sleepers on a perch | loaded at rest |
| Still eats after the end | spend time, loaded in a sandbox |
| Any object is food | eat |
| 1.01 instead of 1 second further into the area | spend time, loaded in a sandbox |
| The area stays at the end | spend time |
| Least radius of 36 instead of 35 | spend time, loaded in a sandbox |
| Four searches at once instead of five | spend time, loaded in a sandbox |
| 0.71 instead of 0.7 radians at the start | smooth ways |
| An appointment goes on for one more moment | `live/tests.rs` only (nights_go_on_after_midnight): two times are never equal by chance |
| Any furniture in a fight | loaded in a sandbox |
| Furniture from another room | loaded in a sandbox |
| People choose before they are put somewhere, even if no menu is open | loaded in a sandbox |
| No next area after loading | spend time |

## Not tested

- Nothing was compared with the running game, and no save of a real game was read: real saves need ways, which are not here.
- Whether the answers of the made-up world are possible together. They come by chance.
- People without a process of their own. The original has no frame for them.
- What the original does when it reads memory that it never wrote (see below). The test avoids it: each furniture has one way in that is far away, and nobody moves while ways are looked for.
- `Sit` and `Sleep` without their first input. Whoever calls them has to look for it, as `tree::needs` does.

## Decisions

- **One trait for the person.** `Resident` has the questions and `Deed` what needs no answer, so that the order of all that happens can be compared.
- **Ways, use and strolls are types of the trait**, and not made here, as other tasks make them.
- **An object that is gone counts as none**, as with the handles of the original. Where the original forgets it, it is forgotten here too.
- **Whoever fills a scene is in no list**: `SceneFillers` says why.
- **`IsReferenceRestored`** is the parameter `is_restored` of `finish_loading`. Only its name says what it means.

## Rows for `CHANGES.md`

| What | Original | Here |
|---|---|---|
| Looking for a way into furniture when none is left: all are nearer than `fFurnitureWalkingEntryMinAcceptableDistanceSq`, or the person has moved since | Takes a way whose number it reads from memory that it never wrote | Gives up this furniture |
| Ways into furniture that are equally far away | In the order of a heap | In the order of the furniture |
| Appointments with settings beyond all measure | Endless loop | They end after 1,000 days |
| A sandbox in a save at a stage that there is not, or that does something that nobody does in a sandbox | Goes on with it, or crashes | An error |

Found, and kept as they are:

| What | Why it is kept |
|---|---|
| The end of a sandbox frees the reserved place in the name of nobody, which does nothing. So the place stays reserved | It changes which furniture people find free |
| After a place that somebody uses, the next way in is passed over as well | It changes where people sit down |
| Places are counted by their order in the list when a way in is checked, and not by their own number | The same |
| Directions that are more than a turn and a half apart count as different even if they are the same | Only odd animations could show it |
| What is in another room or world than the area keeps its weight, which is not added to the sum. It can be chosen, and the last things cannot | It changes what people do |
| A sandbox that only allows things of a kind (bed, chair) allows nothing, as the reference is looked at and not what it is one of | The same |
| Who may only eat in a sandbox finds no chair | The same |
| The distance to the player only makes things more likely for those who fill a scene, and never rules them out | The same |
| Food of a kind is looked for, but nothing is eaten up then | It changes what people carry |

## Ledger

`cargo xtask mark -` with 106 rows of `shared/ai`: 84 `ported`, 13 `generated`, 9 `dropped`. Still `todo` are 26 rows of these files, for all 37 procedures alike: names and types of inputs (`QExpectedParamName`, `QExpectedParamType`, `QExpectedParamTypeName` and the tables behind them), `GetCanSucceed`, `GetContinueWhenDone` and `GetSandbox`. Nothing was found that asks for them.

## Slices that should follow

- An enum of what all procedures remember, with `Performer` and `Keeper`, once `use`, `walk` and `guard` are there.
- `Resident`, `Keepsakes` and `Loaded` for real actors. Then a sandbox of the game can be watched.
- `BGSVisitProceduresInitActorLocation`, which asks a whole package for what `Whereabouts` says of one procedure.
- The names and types of inputs for all 37 procedures at once, or a reason why nobody needs them.

## Review

Gone over by the row "Code review" of the skill `rust-port`: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `test`, `unsafe`, `macro`, `closure`, `coll`, `mem`, `perf`, `lint`, `anti`.

- Repaired: two things called `Arrival`; an `unsafe fn` in the tests that needed nothing from its caller; a request for the list of scene fillers, in which nobody ever is; functions with too many lines.
- `type-option-nullable`: `Sandbox::place` is a number with `NO_PLACE` and no `Option`, as saves have it, and as the original asks about that place.
- `num-cast-try-from`: the extra weight for filling a scene is cast with `as`. It lies between two settings, so that only settings above 2 billion would show a difference.
- `test-mock-traits`: `Resident` is a large trait, and needs a whole made-up person in the tests. Plain values would be read before the original reads them, and the order of what it asks and does is what is compared.
