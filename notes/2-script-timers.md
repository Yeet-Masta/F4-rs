# 2-script-timers: what scripts ask to be told later

No new dependencies.

## Result

`f4_script::timers` and `f4_script::registrations` know which script wants to be told what, and when that ends. Nothing in them runs a script: time and everything that happens come in as arguments, and what scripts are told comes out as `Request`s for the machine, in the order of the original.

| What | How it was compared | Result |
|---|---|---|
| All of it at once | 300 made-up games with up to 1,800 random steps: asking, taking back, things that happen, things that go away or get another handle, frames of 0 to 120 ms and now and then one of a day. The game's own handlers run beside the port in the test process (C1). After each step both must have told the same scripts the same, in the same order | The same |
| Functions for scripts | The 39 of `ScriptObject` and the 3 waits of `Utility` are called as the machine would do it, with good and bad arguments. What they give and what the log says is compared | The same |
| Their signatures | Once, by hand, against the table of functions that the game gives its machine | All 42 fit |

The test counts what was told: 32 kinds of events and waits, each at least 20 times.

## What others have to give

- **Each frame**: `timers.update`, `sights.update` and `distances.update`, in this order, before `Machine::update`. Times are in `Moment`.
- **Traits**: `Places` (how far two things are from each other), `Eyes` (who sees what), `Nature` (keywords, factions, lists, what is in an item), and `functions::Host` for the functions of scripts.
- **When a script or thing goes away**: `Registrations::forget` and `forget_thing` go along with `Machine::stop_listening` and `Machine::forget`, and `rename` with `Machine::move_scripts`.
- **Items**: `ItemHappening::events` gives events for all scripts on a thing. Those with `is_filtered` have to go through `Machine::send_to_some`, with `Items::wants`.
- **Holotapes**: the owner of the item is what the event of the game names, which is not always who has it.

## Decisions, with reasons

- **Requests, and no call of the machine.** So a script that is told something never runs in the middle of the list that it is on.
- **An own heap for times**, and not `BinaryHeap`: scripts notice which of two timers with the same time ends first, and which one is missed.
- **Lists in the order of asking** where the original has hash tables. The order there depends on addresses in memory, so no two runs agree. The test compares these without their order.
- **`Listener` is the same as `f4_gameplay::statistics::watch::Watcher`**, which was there first but is in a crate above. That one could use this now.
- **Distances are kept as squares**, as in the original, and the root in the event is taken from the square.

## Odd things that the original does, and that are kept

- Cancelling all timers of a script can leave some: the timer that takes the place of a cancelled one is not looked at. This is also so when a script is forgotten.
- A timer that is cancelled can make others late, by the place that the last one gets.
- No timer is shorter than 33 ms, or two minutes of the world. No wait or timer in real time is longer than a day.
- Who asks twice for the menu that changes faces is told twice.
- If two scripts wait for the same walk, the first one waits forever.
- A stage of a quest with two parts of the same number never ends for those who wait.
- A filter whose form is gone lets everything through. But one for who did it lets nobody through.
- If one of two things is gone, they count as far from each other.
- At most one ray is sent for scripts in each frame, so somebody may be seen a few frames late.
- The log calls distances "animation events" if a script on nothing asks for `RegisterForDistanceGreaterThanEvent`.

## Not tested

- What the test puts in place of the game: how far things are apart, who sees whom, keywords, factions and components, which alias a reference fills, the names of menus, and how quests set their stages. Both sides get the same answers.
- Threads and locks. The port has none here.
- Aggressors that are gone when the original looks for them: it crashes in the test.
- `Registrations::forget` against `UnregisterForAllEvents` as a whole. The parts are compared, and plain tests look at the whole.
- A wait for the animations of two references that fails because the second has none: the original keeps an empty record of the first one until it cleans up. That only shows if that reference loses its animations without saying so. The port has no such record.
- How long it takes with very many registrations.

## Planted errors

34, one at a time. All are found now. Four were missed at first, and the test was made better for them:

- Waits longer than a day: no game lasted a day. Some frames do now.
- The order of the filters of one script, after a hit and after one is taken away: two errors. Scripts seldom had three filters that fit the same hit.
- Asking for a reference that has no animations just now, but that somebody already listens to.

One more, in the order of looks, makes the port go on forever, and so is found by the time limit only.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Order of scripts that are told of the same hit, effect, radiation, hint, menu or animation | That of a hash table of addresses, another one in each run | That in which they asked | Scripts that depend on chance | `scripts_are_told_the_same` |
| A timer that is left over when a script was forgotten, see above | Tells the old script, which is not there any more | Finds its script by thing and class when it ends. If the thing has got a new script of the same class, that one is told | Scripts that are taken off and put on again while a timer runs | none |

## Ledger

391 rows went from `todo` to something else: 349 of `src/game/script/eventhandlers`, and 42 functions of `ScriptObject` and `Utility` that only call them, which the brief counts to this task too.

| Status | Rows | Which |
|---|---:|---|
| `ported` | 287 | Asking, taking back, telling, filters, waits |
| `generated` | 58 | Constructors, destructors, and forgetting everything for a new game, which is `Registrations::default` |
| `crate` | 36 | `std`: hash tables and arrays |
| `dropped` | 10 | Registering the handlers for events of the game |

The marks were made with `cargo xtask mark -`, in three columns, and can be read from the ledger: all rows that this pull request changes.

These stay `todo` in the same files: saving and loading, and what the log and the console say about who waits for what (188 rows together), and the files of fragments and of events that scripts make themselves.

## Slices that should follow

1. **Saves** of timers, registrations and waits, together with S1d. The original writes what is left of each time, and not the time itself.
2. **The frame**: `f4_game` keeps the `Registrations`, calls the three updates, and hands over what happens.
3. **`UnregisterForAllEvents`**, which needs the machine, the statistics and this.
4. **Who implements `Host`, `Places`, `Eyes` and `Nature`**: places, detection and forms are in several tasks.
5. **What the log says** about who waits (`DumpEventInformationToLog`) and the console's list of timers.
6. **Fragments** of quests, scenes and packages.
