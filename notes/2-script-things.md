# 2-script-things: a thing and what it says

No new dependency. This is slice 13 of `notes/2-map-script.md`. The brief begins at `2-train5`, which is in `main` by now.

There is no profile `scripts`, and nothing here needs one. The test needs only `exe`: its plugin is made in the test.

## Result

All 52 functions of `ObjectReference` that ask or change the state of a thing, in `f4_gameplay::scripts::reference`:

| File | Functions | Trait |
|---|---:|---|
| `reference/activity.rs` | 10 | `Activity`: scene, voice, mass, furniture in use, dialogue, effects, triggers, hits by friends |
| `reference/keywords.rs` | 12 | `Labels`: base, keywords, text in names, what things are for in locations, attractions |
| `reference/links.rs` | 13 | `Links`: linked references both ways, chains, what is used together, what is near |
| `reference/usage.rs` | 10 | `Usage`: using, blocking, opening, locks |
| `reference/values.rs` | 7 | `Values`: actor values, and what crippled limbs do |

`activity.rs`, `keywords.rs` and `usage.rs` are not in the brief. `reference.rs` alone would have had 1,000 lines.

**For whoever joins it with `Engine`:** implement `Things` and these five traits, and call `reference::add_to(natives)`. Nothing does so yet, so the running game does not have these functions. All 52 signatures were compared once with the list that `F4_NATIVES` writes: the same types, readings, receivers and "at once". `2-script-classes` lets `a_class_fits_the_game` go through all classes; this one belongs in it.

## What comes from outside

`Things` lends out forms, references, cells, locations, and `Marks`. **`Marks` is new state** that `Engine` needs a field for: keywords that scripts gave or took, attractions that are turned off, and texts for using something. Call `Marks::remove` when a reference leaves the world. Saves have them as kinds 12, 200 and 196 of extra data.

| Trait | What it asks for | Who has it |
|---|---|---|
| `Usage` | `activate`, `forbid_use`, `is_use_forbidden`, `open_state`, `close_at_once` | `2-ref-actions`: `Activation::activate`, `Uses::limits` (bits 1 and 8), `is_blocked`, `Opening`, `Opener::set`. `OpenState` has the numbers that scripts know; it can go if `Opening` gets them |
| | `set_last_animation` | `2-node-animations` |
| | `level`, `has_owner` | `f4_world::places::Places` |
| | `forgives_broken_locks` | `f4_ai::perks` |
| | `tell` | `f4_world::events::Events::send` |
| `Labels` | `has_own_keyword`, `item_has_own_keyword` | base, modifications, aliases and race. `2-weapons-made`, `2-quests`, `2-races` |
| | `chosen_base` | whoever makes people from leveled lists |
| | `inventory`, `change_item`, `item_keywords` | `2-inventory`, see below |
| | `forms_in` | `2-script-classes`, which has `FormList.AddForm` |
| | `choose_animations_again` | `2-idles` |
| `Links` | `linked_by_alias` | `2-quests` |
| | `used_with` | `2-ref-actions`: `Parents` |
| | `is_dead` | `f4_ai` |
| `Values` | values, and what happens to somebody who is crippled | `f4_ai::values`, and the actor values of things that are no actors, which nobody has yet |
| `Activity` | places of furniture, dialogue, scenes, voices, effects, triggers, mass | AI, `2-dialogue`, `2-quests`, `2-magic`, `2-bodies` |

**`thing_has_keyword` is the whole answer** to whether something in the world has a keyword. Conditions, workbenches and using things ask the same of their own traits: these should all lead there, or they miss what scripts changed.

**Shared types that lack something:**

- `f4_gameplay::inventory::Particulars` has no place for `KeywordChanges`, and two items with other ones must not lie in one stack. So `item_keywords` and `change_item` are in the trait.
- `f4_world::lock::References::set_locked` keeps `failed_tries` when it unlocks. The original sets them to 0 (`REFR_LOCK::SetLocked`, 0x1400b7e10). `usage::lock` does it right itself; others that unlock do not.
- `f4_forms` reads the kind of location (`FTYP`) of talking activators. The original has no place for it, so `GetLocRefTypes` leaves it out.

## Proof (C1)

`crates/f4-oracle/tests/script_things/`. The game makes the references, and its own functions give them locks, doors, links, items and extra data. Its 52 functions for scripts are called at their addresses, the port's through `Native::call`. What lies outside answers both sides alike; what they do there is written down as lines.

| Test | What |
|---|---|
| `things_answer_and_change_the_same` | 300 games with 14 things and 3 carried items, 80 random calls in each. After each call, the same: the answer, what was done outside and in which order, the log, and for all things changes to save, flags, locks, keywords, attractions, texts, labels in names, blocked use, and whether cells are public. 3,000 games were run once, 300 run each time |
| `things_get_and_lose_the_same_roles` | 300 games with only `SetLocRefType` on what the game made: the same lists in the locations |
| `the_same_is_near_outside` | 300 searches by type and by keyword in a grid of 5 by 5 squares, with what is always there outside of it: the same things in the same order |
| `the_same_kinds_can_be_looked_for` | One form of each kind: the same ones are allowed |
| `everything_happens` | Random calls are of use only if they get everywhere: 68 answers, deeds and complaints have to come up |
| `the_game_forgets_the_wrong_link` | The difference below, in the game |
| `circles_come_to_an_end`, `the_own_link_is_forgotten_although_an_alias_has_one` | The differences below, without the game: they run in CI |

### Planted errors

49, one at a time, over all five files. 42 were found at once, and 7 were missed:

- Four led to better tests: the order of body parts that are crippled, roles that things have of their own, roles that are taken away, and items with a higher number before others. All four are found now.
- Two showed that code was of no use, which is gone: a check for forms that the game made in lists, and a second check for whether something is a form.
- One is not found, as it changes nothing that one can see: not forgetting a list of changed keywords that is empty.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| `IsActivateChild` of things that use each other in a circle | Never ends | Answers | Mods that do so | `circles_come_to_an_end` in `crates/f4-oracle/tests/script_things/main.rs` |
| `GetNthLinkedRef` with a high number, and links in a circle | Takes that many steps, for seconds | The same answer at once | Nobody, but for the time | The same |
| `SetLinkedRef` on something that an alias links to something else for the same keyword | What its own link led to goes on counting it as linked. What the alias links it to may forget it | The own link is forgotten, and no other | `GetLinkedRefChildren` and its relatives, for things in such aliases | `the_game_forgets_the_wrong_link` and `the_own_link_is_forgotten_although_an_alias_has_one`, in the same file |

## Odd things that the original does, and that are kept

- `GetValuePercentage` is the part of the value without temporary changes, and not of the base. It is 1 for a value of 0.
- `GetValue` of something that is disabled is 0, and for people that of their base.
- `SetValue` refuses numbers that stand for no choice, such as 7 for how aggressive somebody is, but not negative ones.
- The warning about a chain that is too long always says "128 is too large", whatever the script wanted.
- `GetNthLinkedRef` gives the last one if there are fewer.
- A radius that is no number finds everything in a room.
- `AddTextReplacementData` and `SetAttractionActive` do not note that something has to be saved.
- `IsFurnitureInUse` ignores somebody who is on the way but not in the world any more, `IsFurnitureMarkerInUse` does not.

## Not tested, and open

- The running game, and `Engine` with these functions.
- Everything behind the traits: the stand-ins answer at random.
- `HasEffectKeyword` without a keyword. Here it is false. The original asks the effects for an empty keyword; the stand-in says no to that.
- What keeps references loaded because of links (`BGSDynamicPersistenceManager`), as in `2-extra-data`.
- The flag for the editor that `Lock` and `SetLockLevel` set (`SetAltered`) is left out.
- Flags of cells that `Lock` changes are not noted as a change to save, as `CellState` has no place for that. The original notes them.
- Things that are always there and outside of the grid: the original's order is that in which it read them. Here it is by number. The test has them in that order.
- Numbers in the log that have many digits: both sides use the C library of Linux here, so how Microsoft's rounds a half is not compared.
- A reference whose cell is not loaded has no key, and functions do nothing with it. In the original, what is always there is always found. Here too, but not what is only kept in a save.

## Ledger

`cargo xtask mark -`, 132 rows of `game-script`: 78 `ported`, 52 `generated`, 2 `dropped`. Each `ported` row names the function of its own; they can be read from the ledger.

- 23 deleting destructors, 21 initializers and 5 `Create` of `ConcreteDelayFunctorFactory` are `generated`, as the map did for its relatives. The destructors take the factory out of a table, but run only when the program ends.
- **25 rows are still `todo`**: `GetFunctorType` and its relatives, which only give the number of a kind of work in saves (0x14143bd40 to 0x14143bea0, 0x14143bfa0, 0x14143c910). `f4_save::scripts::deed` of `2-script-saves` has these numbers, and is not in `main` yet. After that:

```text
ported	f4_save::scripts::deed <its test>	0x14143bd40 0x14143bd50 0x14143bd60 0x14143bd70 0x14143bd80 0x14143bd90 0x14143bda0 0x14143bdb0 0x14143bdc0 0x14143bdd0 0x14143bde0 0x14143bdf0 0x14143be00 0x14143be10 0x14143be20 0x14143be30 0x14143be40 0x14143be50 0x14143be60 0x14143be70 0x14143be80 0x14143be90 0x14143bea0 0x14143bfa0 0x14143c910
```

**Functions of other slices that are done here too, and compared by the same test.** Their rows are not in this brief, so they were left alone:

| Function | Rows |
|---|---|
| `keywords::KeywordChanges::{set, reset, get}` | 0x1400899e0 0x140089b00 0x140089bc0 0x140089c70 0x1400c4f20 0x1400c5120 0x1400c5250 0x1400c5350 |
| `keywords::change_keywords` | 0x1403f71a0 |
| `keywords::set_attraction_active` | 0x1403f7280 0x14009b5d0 0x14009b670 |
| `keywords::set_activate_text_override` | 0x1400896f0 |
| `keywords::base_ref_type`, `location_ref_types`, `has_location_ref_type` | 0x140480c40 0x140480d10 0x140480d80 0x14008d590 |
| `links::linked` | 0x140481000 0x14008dc80 |
| `links::near` | 0x140102f80 0x140103da0 0x1401077c0 0x140107b20 0x140107360 0x1400ff050 0x1400ff0c0 |
| `usage::set_cells_public` | 0x1400e0260 0x1403b5590 0x1403b55f0 |
| `usage::change_lock` | 0x14047fd20 0x1400b7e10 |
| `activity::ignore_friendly_hits` | 0x140153f80 |
| `complain_about` | 0x141359110, untested: a stand-in takes its place, and the text was read in the machine code |

## The rules of rust-port

Checked over the whole diff: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `test`, `closure`, `coll`, `mem`, `perf`, `unsafe` (tests only), `proj`, `lint`, then `anti`.

Repaired: the last animation was text and is a `bool` now (`type-no-stringly`); `change_item` took a `&mut dyn FnMut` and takes an `impl FnOnce` (`trait-dyn-vs-generic`, `closure-fn-trait-bounds`); counting made lists (`perf-collect-once`).

Left aside:

- `num-cast-try-from` for the level of a lock, `as u8`: the original keeps the lowest byte, and the comment says so.
- `coll-set-membership` in chains of links: at most 128, and their order is the answer.
- `test-mock-traits`: what lies outside is asked in the middle of a function and depends on what came before, so plain values would mean to work out everything for each call.

## Slices that should follow

1. **Join it**: the traits for `Engine`, once `2-ref-actions` and `2-quests` are in `main`.
2. **14 and 17 of the map** (`scripts/reference/place.rs`, `make.rs`, `items.rs`, `owner.rs`) can use `Things`, `find` and `Marks` as they are.
3. **Repair `References::set_locked`**, see above.
