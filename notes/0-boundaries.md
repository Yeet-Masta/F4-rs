# 0-boundaries: what the parts of the game ask of each other

**New dependency:** `slotmap` 1.1.1 (HANDOFF.md, section 3, names it). Its licence is Zlib, so `deny.toml` has one more exception.
**New crates:** `f4-world`, `f4-gameplay` and `f4-game`, each because something here belongs in it. `f4` stays the program.

Nothing is ported: no ledger rows and no `mark` commands.

## Which crate is above which

`f4-physics` and `f4-save` know nothing of the world. `f4-world` is above `f4-save`; `f4-gameplay` above `f4-world`, `f4-physics` and `f4-script`; `f4-ui` above `f4-world`; `f4-game` above all of them.

- **`f4-save` is low, not high.** It has the traits and the numbers of files, and each crate says itself how its things are written. Only the order of loading needs everything, and that is up to `f4-game`.
- **`Message` (for menus) is in `f4-world`**, as actors, scripts and menus all send them, and all but the world are above each other.
- **`Engine` is in `f4-gameplay`**, as the functions for scripts take it and they belong there. What a crate above has cannot be a field of it. `Engine` has two lists instead, for scripts and for menus.

## Decisions

### Keys (`f4_world::references`)
- **Form numbers outside, keys inside.** Plugins, saves and scripts name a reference by number; the running game holds a key. Only `References` changes one into the other. So nothing saved has a key in it, and loading needs no second pass for pointers.
- **`ActorKey` is the same slot as the actor's `ReferenceKey`**, not one of a second map. The original's handles of both kinds are the same bits too. One can always go from actor to reference, and the other way only through `References::actor`.
- What only actors have goes into a `SecondaryMap<ActorKey, _>` of the crate that needs it.
- Bodies do not know what they belong to. Whoever adds them keeps a `SecondaryMap<BodyKey, ReferenceKey>`.

### Physics (`f4_physics`)
- **`Box<dyn Physics>` and not a type parameter**, which would be in the signature of everything in the world, AI and gameplay. A call through a table costs little next to a ray.
- **Questions take `&self`, changes `&mut self`.** The original has a queue for changes from several threads (`DeferPhysicsCommands`). Here a job collects `Change`s, and one thread makes them in a fixed order.
- **`System` is a description of our own**, not the bytes of the file and not a type of an engine. So H0b can fill it from files, tests and placed boxes by hand, and it can be built on other threads. A port that wants the tree that the file has for a mesh has to build it anew or add a field to `Mesh`.
- **Joints are limits on six axes.** All of the original's joints that hold bodies are a case of it, except for cones, which become two limits.
- **One step for each call.** The original tells listeners before and after each step; here that is code of whoever loops.
- **Events are a list**, not listeners. The original's listeners run on the threads of the engine.
- **Units are the game's**, as all callers have them. Only the engine knows its scale.

### The frame (`f4_game::stage`)
- **The order comes from the game's own tables of jobs** and `Main::OnIdle`, see the pull request. The tables are data in the executable, so the C++ does not have them.
- **14 stages instead of 11 lists and some code around them.** Where a list has a "signal" and a "sync" in it, what stands after the sync waits for what was before the signal. That splits one list into `Minds`, `Senses` and `Plans`.
- **The picture comes last** and nothing runs beside it. The original draws the last frame while it works on the next. That can come back when there are numbers; it needs a copy of what is drawn.
- `Stage` is not a list of jobs that crates add to. Who runs when is decided in one place, `Game::run`.

### Scripts (`f4_script`)
- **The Rust signature is the declaration.** Parameter types, result, and whether scripts wait for it follow from the function. The machine can compare them with the `.pex`, as the original does when it links.
- **A latent function returns `Option<Waiting<T>>`.** It ends with a request, so a script never goes on in the middle of something else. A wait is a `StackId`, which saves have.
- **`immediate` is the original's "callable from tasklets".** It decides how much a script gets done in one frame, so it is part of "what scripts do" (locked), also without threads.
- **Functions and events go by name.** What is added later replaces what was there. F4SE's functions can be in a crate of their own.
- **The table is generic over the game (`E`)**, so the machine can be tested without one. `E` owns its parts: with borrowed ones, each function would have a lifetime of its own in the table.
- Strings are `Arc<str>` and not `Name`, which never frees its text. DECISIONS.md leaves that question to M9, and this does not decide how the machine compares them.

### Menus (`f4_ui`)
- **Only names cross**: paths, members and functions. What is missing is `Undefined`, as movies of mods may have less.
- **Mods can register menus while the game runs**, as the functions of F4SE for scripts do. They call `Menus::add` with a `MenuKind`, whose texts are known from the start or made at run time (`Cow`). `open`, and the function of an `AddedFunction`, are closures that keep what they were registered with. They are `Send + Sync`, so that `Menus` is too.
- **`MenuKind::new` takes plain text and a plain closure**, so that the game's own menus stay short to write.
- **A movie calls back while it runs** and waits for the answer (`Calls`), which the original's menus rely on.
- **`Movie` need not be `Send`**: Ruffle's player is probably bound to a thread. So menus are one job.
- `Object` counts who holds it, and the player looks at that. So nobody has to release anything by hand.

### Saves (`f4_save`)
- **Forms are read-only; `Changed` is what differs.** `changes()` is the set of bits that the file has, and `revert` takes the record again.
- **The numbers of `Part` and the bits of `…Changes` are those of files.** Bits without a name are kept.
- **The list of form numbers counts from 1** (`FormNumbers`), as place 0 always means no form. `numbers()` is what the file has, so without place 0. A 0 in the list of a file, such as for a plugin that is gone, takes a place and is read as no form, but "no form" is always written as place 0. If a number is in the list twice, its last place is written, as in the original.
- `FormNumbers`, `Reader` and `Writer` really work, as the traits cannot be written without them. V1a can build on them.

## For the next tasks

- **S1a** (`1-vm`): the machine takes `&Natives<E>`, `&mut E` and `Vec<Request>`, and gives `Vec<Finished>`. It looks for functions in parent classes itself (`Natives::get` does not) and casts arguments before the call. That nothing counts as an empty list (`Argument for Vec`) is a guess: compare it.
- **H0b** (`1-hkx`): fill `f4_physics::System` from the files. If its list has shapes or joints that do not fit, `Shape` and `Limit` are the places to change.
- **V1a** (`1-saves`): `Part` has the numbers of global data. What it finds in files beyond them should be added there.
- **N1a** (`1-paths`) needs nothing of this.

## Left open on purpose

- **Keys:** what else a `Reference` has (W1).
- **Physics:** cloth; water; the spring with which the player carries things; wind; loading in the background; who makes a world, and when the player changes it.
- **Frame:** how long a frame is divided into steps of physics (the original: 1/60 to 1/30 s, at most 6), slow motion in V.A.T.S., the mode in which the console stops time.
- **Scripts:** the machine with its budget of time, registrations for events (they belong to whoever sends the event), writing into a script's array, and states of native functions.
- **Menus:** how the picture of a movie is drawn (M8.1 decides), pictures that the game gives to movies, the Pip-Boy's own screen.
- **Saves:** the header and the file itself (V1a), the bits of quests, people, cells and other forms, the first data of references that the game made, and the file of F4SE beside a save, which can use `Writer` and `Reader` too.

## Row for CHANGES.md

- Forms with a number from 0x400000 on, of the first plugin or made by the game, go into the list of numbers of a save. The original (`BGSNumericIDIndex::SetNumericID`) drops a bit of it and finds another form after loading. Test: `f4_save::buffer::tests::what_does_not_fit_into_22_bits_is_in_the_list`. Not compared with the game; V1a can.

## Not tested

- None of this was compared with the game. The executable was only read for the tables of jobs.
- No real engine stands behind `Physics`: neither a port nor `rapier3d` was tried. The stand-in knows balls and level floors, and no characters, joints or ragdolls.
- No Flash player stands behind `Movie`, and no real menu is written against `Menu`.
- `Saved` and `Changed` are only implemented by made-up things in a test.
- `Game::frame` was run without a world of physics.
