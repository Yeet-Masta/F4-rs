# 2-procedures-use: do something with an object

Slice 27 of `notes/2-ai-map.md`: activate, lock, find, acquire, play an idle, cast, use a weapon, look at. No new dependency. It begins at `claude/2-train12`.

## What is done

**`f4_ai::packages::tree::use_object`** has a type for what is remembered of each procedure, with `go_on` for a frame, `stop` where something has to be ended, and `save` and `load` for its part of a save.

| Module | Procedure of packages | Type |
|---|---|---|
| `activation` | Activate | `Activation` |
| `doors` | LockDoors, UnlockDoors | `DoorRound` |
| `search` | Find | `Search` |
| `taking` | Acquire | `Taking`, which uses `Activation` |
| `idles` | PlayIdle | `Performance` |
| `magic` | UseMagic | `Casting` |
| `weapon` | UseWeapon | `Armed` |
| `attention` | Headtrack | `Gaze` |
| `aiming` | | What casting and weapons share: who is in the way, and what somebody does before they begin |

`first_area` says where somebody is put who begins with a procedure while nobody sees it. A search looks around at once then: set `is_urgent` for the first frame.

### What others have to give

Nothing here knows actors, paths, animations or fights. All comes in through traits. Each has only what its procedures ask:

| Trait | For | From |
|---|---|---|
| `User` | Who the person is, how near the player is, what the inputs stand for, how they sit, sneak and look | `packages::inputs`, `places::Finder`, `life::Posture` |
| `activation::Handler` | Ways, furniture, power armor, what it does to use something | `2-path-follow`, furniture, `f4_gameplay::activate` |
| `taking::Taker` | Factions, owners, to begin a fight | `f4_gameplay::factions`, combat |
| `search::Seeker` | References around, items, owners | `f4_world`, `f4_gameplay::inventory` |
| `doors::Doorkeeper`, `attention::Onlooker`, `idles::Player` | Rooms, who notices whom, the head, idles | Detection, animations |
| `aiming::Aimer` | To go to an area (`Travel`), to aim, who is around | The Travel procedure, combat |
| `magic::Caster` | Hands and spells | `f4_gameplay::magic::cast`, whose `Progress` has the same steps |
| `weapon::Fighter` | Weapons, ammunition, guns, blows | Combat, animations |
| `WayKeeper`, `TravelKeeper` | Their parts of a save | Ways and Travel |

Whoever joins the procedures makes one enum of them, as `notes/2-ai-procedures.md` says, and calls the functions whose names begin with `note_`, and `end_idle`, when something happens.

`Goal`, `Activation::with` and `go_on_as_ordered` are for other procedures that use an object as a part of what they do, such as to sit or to eat.

## Proof

`crates/f4-oracle/tests/procedures_use`, 16 tests, 28 s in debug on 4 threads, with `exe pdb plugins`.

- **Frames (C1).** The game's functions and ours get the same made-up world in each frame. Everything that they ask of it and do to it is answered by the test and written down. Both lists, the results, and all that is remembered have to be the same, bit for bit. That is so for 12,000 worlds with up to 40 frames each for Activate, Acquire, UseMagic and UseWeapon, and for 3,000 to 6,000 for the others. The tests also check that each thing that somebody can do happens often enough.
- **The long run.** With `F4_ALL_USES=1`, in release, it is 400,000 worlds for those four. It was run. @LONG@
- **Saves (C1).** The game reads our bytes, and writes the same ones.

### What the test leaves out

- People, objects and areas of the game only have what these functions read. What is behind the traits is not tested here: ways, `Travel`, animations, whether somebody can aim at a target.
- Ways are numbers in the saves here, as they have their own tests.
- Kinds of objects are from the test, as `package_rules` compares them for all records.

### Planted errors

@PLANTED@

## Decisions, with reasons

- **One module for each procedure, with a trait for each.** One trait for all would have a hundred functions, and nobody could tell what a procedure needs.
- **Nothing is asked twice under two names.** What more than one procedure asks is in `User` or `Aimer`.
- **Things without an answer are one enum for each trait** (`Deed`, `Step`). So whoever does them has one `match`, and tests can compare them.
- **States that only say what somebody does are left out.** UseWeapon has 21, and only two of them change anything: `Attacking`. They are not in saves either.
- **The area in which a target has to be is not here.** Casting and weapons have room for one, also in saves, but nothing ever sets it. It is read and left out.
- **Far away, UseWeapon always fails.** The original has code to let people go there, but gives up before, as it asks whether the weapon is *not* known. This is kept, as their package then ends, and goes on once the player comes.
- **A package for no weapon does nothing.** The original never raises the fists, as no weapon is of that kind.
- **Two flags of weapons were mixed up by their names in the C++.** The one for which people hold the trigger during a volley is "charging attack", such as for a minigun, and not "automatic".
- **Other names there are wrong as well**: what is called `GetLifeState` and `ResetCombat` in UseMagic is whether somebody sits, and that they stand up. The machine code decided.
- **In shared files** only `Access::from_number` is visible in the crate now, `ObjectKind` has its `number`, and `tree.rs` has a line for the module.

## Rows for CHANGES.md

Changed:

| What | In the original | Here |
|---|---|---|
| A way is looked for again | Some switches stay as the last way had them, such as not to slow down at the end | Each way is only as it was asked for |
| Somebody fails to land and has no way of their own, or comes to furniture from the wrong side without one | It crashes | They look for a new way, or go on |
| The first target for a spell is gone | The package fails | They take the next one |

Kept, although they look like errors:

- An idle waits until the head is turned exactly, as degrees are compared with radians.
- After loading, others are always warned before doors are locked, also if the package does not say so.
- Whoever takes something from somebody has taken one, however many it were.
- Once the last object of a list was used, the list stands for nothing.
- Numbers between two bounds never reach the higher one: how often somebody casts, and how many shots a volley has.
- A blow with a small chance is often passed over, also if there is no other one. Then nothing happens in that frame.

## Ledger

221 rows: 98 `ported`, 90 `dropped`, 33 `generated`. They were marked with one `cargo xtask mark -`. The reasons for `dropped`:

- "registers the class or its names for a factory; enums take their place", and "there are no factories and pools of objects; enums and Drop take their place"
- "links are numbers of forms, so nothing has to be looked up after loading"
- "nothing that was found asks a procedure for the names and types of its inputs; it looks like something for the Creation Kit"
- "does nothing for most procedures; here only those have such a function that do something in it"
- "an action is an enum or a link, and who does it knows the rest", "the time on the clock of the AI is a parameter", "a hand that casts has a name, and who casts knows what belongs to it", "who has a way knows its last points"

23 rows in these files stay `todo`:

- 21 are what procedures say about themselves, such as `GetMentalOnly`, `GetCanSucceed` and `GetSuccessCompletesPackage`. Nearly all are of the base class, and the packages as a whole ask for them.
- `AIProcess::GetEquippedWeapon` (0x140713bf0) belongs to the equipment of people.
- `LipSynchAnimDB::ReleaseEntry` (0x1400124f0) has nothing to do with packages.

## Slices that should follow

1. **Travel.** UseMagic and UseWeapon go to their area with it.
2. **One person for all procedures**, who implements these traits with the world, the combat code and the animations, and an enum of what is remembered.
3. **What procedures say about themselves** (`GetMentalOnly` and the like), with `HoldPosition`, which lets those go on that only need the mind.
