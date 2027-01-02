# 2-magic-looks: how magic looks (S28)

No new crate from outside. `f4-scene` now uses `f4-save` directly: it had it already by way of `f4-world`, and each crate says itself how its things are saved (`DECISIONS.md`, end). Branch begins at `claude/2-train12`.

Nothing is drawn, heard or loaded here. Effects say what has to be done, and whoever has the meshes does it.

## What there is

| Module in `f4_scene::effects` | What it does |
|---|---|
| `effects.rs` | `Effects`: all that sticks to somebody. Adds, ends, finds, and says which glow is seen if there are several. One effect at most on the model in a menu |
| `lead` | What makes an effect (magic, a weapon, the weather, a script, the camera) says: model, glow, whom it faces, size, age, how long, gore, whether a save has it |
| `model` | A model on somebody: waits until it is loaded, goes along, turns to somebody or with the camera, plays its last animation, ends |
| `cover` | A glow on somebody: begins, goes along to another body, is taken off and comes back, ends; on which shapes and nodes it is |
| `attach` | On which bones the parts of a model sit, from its texts `AttachT` |
| `weapon` | Which hand and what of a weapon magic hangs on; the blood on all weapons |
| `burst` | Sparks and smoke: direction, time, going along, and particles that fall down however the mesh is turned |
| `ground` | Meshes that bend with the land: which bones, and when one has to look at the land again |
| `falling` | Rain and snow that scripts and the console let fall |
| `pieces` | Which part of a broken piece falls |
| `saved`, `saving` | `Part::TemporaryEffects` of a save, whole, and `Effects` in and out of it |

`temporary::glow` got `go_on`, `show`, `times` and `with_times`, as a glow can go on without a look at it, and comes back from saves. `update` does the same as before (`impacts::temporary::glows_match`).

What was there already and is only used: decals cut out of bodies (`decals::skin::Cut`, all triangles compared in `2-impacts`), pulses and colors of glows, debris and its limit (`iDebrisMaxCount`), blood on one weapon, lifetimes of meshes.

## How many there may be

The original has no limit for models, glows and bursts. Limits are: 1 effect in a menu, 1 blood for each weapon, 1 of each kind of rain, and those for debris and decals. While a lot is drawn (`Main::iSceneIsComplex`), only the player gets new models; glows are for everybody.

## Which glow wins

The last one on the same person, unless their race allows several (bit 29 of `RaceNumbers::flags`). Glows on weapons cover nothing. A covered one goes on with its time, and starts again from its first flare once the last one that covers it is gone.

## What a save has

Read and written whole, for all 12 kinds. Of 4 kinds only the clock is saved (blood on weapons, bursts, debris, others), so nothing is seen of them after loading. Looks of magic on people and on weapons are not saved: they come back with the magic, without model and first flare. What behavior graphs of models do stays as bytes (`Animation`).
`PartContents` in `f4-save` still keeps part 1000 as bytes: call `SavedEffects::read` with a `Reader` over them.

## What drawing has to call (`crates/f4/src/view`, another session)

```rust
// 1. Magic begins on somebody (`World::notice` with `Notice::Shows` of 2-casters).
let lead = Lead::of_magic(&effect.data, influence, &forms);
let shown = lead.shown(is_busy, is_player, &gore);
if shown.art.is_some() {
    effects.add(numbers.take(), Effect::Model(Model::new(lead, None, is_third_person)), cell, &people);
}
if let Some(link) = shown.shader {
    let cover = Cover::new(lead, (link, &forms.get(link)?.data), None);
    effects.add(numbers.take(), Effect::Cover(cover), cell, &people);
}

// 2. Each frame.
let gone = effects.update(&people, |number, effect, cell| match effect {
    // `stage` implements `Stage` for the mesh with this number.
    Effect::Model(model) => {
        let goes_on = model.update(seconds, target, &model_settings, &mut stage);
        model.place(&mut root, &parent, &surroundings); // only the root of what is not on bones, or turns
        goes_on
    }
    Effect::Cover(cover) => match cover.update(shader, seconds, &look, &glow_settings) {
        Progress::Shines(shine, changes) => { /* changes first, then `shine` for `f4_render`'s `glow::Look` */ true }
        Progress::Waits(changes) => true,
        Progress::Ends => false,
    },
});
// 3. What is gone: models are taken off, and glows as `Cover::take_off` says.
// 4. Magic ends (`Notice::Vanishes`): `effects.get_mut(number)?.release()`.
```

- `Stage::attach`: `attach::seats` gives each node and its bone. `sits_exactly` means that the node's own place is set to nothing.
- `Change::PutOn(root)`: all shapes below `root` for which `Shape::glows` is true. On people, leave out what is below a node for which `cover::leaves_out` is true; on things and weapons leave out nothing.
- `Change::MoveParticles(root)`: particles of `EffectShader::model` are born on the shapes below `root`. Emitting from skins is `2-particle-forces`.
- What is on the camera (`Hold::Camera`) is drawn whatever the camera sees.
- `Burst::new` with `burst::flying`, `begin` once the mesh is loaded, and `gravities` with `downwards` at that moment.
- `Ground::bends` after animations moved the bones, then `ground::apply` on each: first `Bones::still`, then `Bones::carried`.

## What comes in from elsewhere

| What | How | From |
|---|---|---|
| The mesh, its graph and its sequence | trait `model::Stage` | `view`, `2-view-animations` |
| Races and records of glows | trait `People` | `f4-game` |
| Numbers of people in a save | trait `Names` | `f4-game` |
| Height and slope of the land | trait `ground::Land` | `f4_scene::land` |
| Body, posture, camera, whom it faces | `Surroundings` | `view`, AI |
| Magic that works on somebody | `lead::Influence` | `2-casters` |
| What is different if both hands cast it | `lead::BothHands`: the record `DUAL` has no type in `f4-forms` | Whoever adds it |

## Proof

`crates/f4-oracle/tests/magic_looks.rs`, 18 tests, 18 seconds together in debug, and 24 plain ones in `f4_scene::effects`.

| Test | What was compared |
|---|---|
| `saves::effects_of_saves_are_read_and_written_again` | 4 real saves: same bytes for 30 models, 12 glows and 15 decals. Taken over into `Effects` and saved again, they are the same |
| `saves::the_game_reads_all_kinds_of_effects` | The game's `LoadGame` of all 12 kinds reads what we write to the last byte, and has the same values |
| `leads::magic_says_what_it_looks_like` | All answers of the controller for all magic effects of `Fallout4.esm`, 8 times with random marks, and what `InstantiateHitEffects` begins |
| `others::other_leads_match` | The same for scripts, camera, weather and weapons |
| `places::models_are_where_the_game_has_them` | 20,000 made-up people, doors, dead, cameras: place and turn |
| `steps::models_begin_and_end_as_in_the_game` | 3,000 models step by step, 34,870 steps: age, lifetime, flags, size, sequence, last animation |
| `steps::glows_begin_and_end_as_in_the_game` | 16,136 steps with the shaders of the owner: clocks, flags, and what is put on and taken off |
| `steps::glows_leave_out_the_same_nodes` | Names of nodes |
| `others::the_same_effects_cover_others` | 300 lists of up to 40 changes: who covers whom, what ends by order, what goes with a cell |
| `others::models_sit_on_the_same_bones` | The game's `AttachItem` on the models of the owner: 136 parts |
| `others::particles_fall_down...`, `bursts_fly...`, `the_same_bones_bend...`, `bones_are_bent...`, `rain...`, `each_weapon...`, `magic_hangs...`, `the_same_part...` | As they say |

Profiles: `exe plugins meshes`, and `saves` for one test (60 MB, not in the brief). The last one fails without saves, as `save_people` does.

**Planted errors:** 40, each alone: in times, places, turns, sizes, flags, which glow covers which, what a save has, bones, rain, blood, hands and pieces. At first 34 were found. Six were missed, and the tests find them now: a covered glow that is put on another body, parts whose bone is not there, models of which not all children have a text, and three in what is saved (two times exchanged, a lifetime below 0, a flag that saves do not have). `StartEffectShader` and the rest under "Not tested" had none.

Run on the branch with `main` of 2 January: `cargo fmt --check`, `xtask tidy`, `xtask ledger`, clippy with `-D warnings`, `cargo test --locked` in debug and release, and with `--include-ignored` the programs `magic_looks` and `impacts` in both. The other tests that need the game were not run, as nothing that they use has changed.

## Not tested

- Nothing was drawn, and nothing was compared with the running game (D).
- Read only, and the ledger says `untested:` with the reason: what belongs to whoever has the meshes (taking off, changing the body of the player), beginning a `Ground`, `Lead::lost_limb`, and `Shape::glows`, whose function (`StartEffectShader`) stays `todo`.
- No model of the owner has keywords of a race that move it, `PArrayOnHand` or `HavokGeometry`. `Technique::of_race` has only a plain test. With the last two, nothing happens beyond the root being hung up.
- No race of the owner's was looked up for the bit that allows several glows; the test sets it where the game reads it.

## Differences on purpose, for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| An effect whose target loses its model while the graph of the effect is loaded | Is gone. Before and after that moment it waits | Always waits | Nobody, as far as known | `models_begin_and_end_as_in_the_game` leaves that moment out |
| A glow that is not covered any more | Is put on its shapes at once. If it is taken off at that moment, it keeps how strong it was | With its next step, and always from its start | Nobody | `glows_begin_and_end_as_in_the_game` |

## Found, and not changed

| What the original does | Who could notice |
|---|---|
| Rain or snow that a script takes away in 0 seconds stays for good | Scripts with `Remove(0)`. Locked, as it is what scripts do |
| Something that goes is seen in full at first, even if it was about to appear; letting it fall again meanwhile does nothing | The same |
| A glow without any texture never begins, not even its particles, and never ends by its time. None in `Fallout4.esm` is like that | Mods |
| A model without a behavior graph whose sequence `SpecialIdle_HitEffect` does not repeat is gone in its first step. None of the owner's has one without a graph | Mods |
| A glow that waits for its textures when another one comes is not covered by it, and then takes its place | Two spells at the same moment |
| If a cell with a glow is unloaded, glows that it covered stay covered | Nobody, as far as known |

The C++ says that an effect which faces a thing looks at the place of its model. The machine code takes the middle of it, and so does ours.

## Rows of the ledger

`cargo xtask mark -` with 253 of the 263 rows: 147 `ported` (51 of them say `untested:` with the reason), 67 `dropped`, 39 `generated`. The commands are at the end of this note, where `@` stands for `crates/f4-oracle/tests/magic_looks`. These stay `todo`:

- `PostChangeAnimationManager` 0x140c76270, `CreateAnimationChannels` 0x140c76300, `SetupAnimEventSinks` 0x140c76440, `RestoreLoadedAnimationData` 0x140c764f0: they tie the graph of a model to that of its target and take back its state. That needs graphs for models in the scene.
- `BSTempEffectSPG::CreateGeometry` 0x140737940 and `KeepVisible` 0x1407379b0: drawing rain, which nobody has yet (`notes/2-weather.md`).
- `BSTerrainEffect::SetFollowNode` 0x14073b180: takes somebody along, for the walker.
- `InstallPhysHandlerFunctor` 0x14073ce50 and `PhysicsWorldHandler` 0x14073d140, 0x14073d6f0: particles that are meshes with bodies.

`AttachItem`, `ProcessAttachTechniques` and the techniques for bones in `shared-misc` are compared too. They are not rows of this slice and stay `todo`: `f4_scene::effects::attach::seats` took over from 0x140171470, 0x140171780, 0x140172190, 0x140174bd0, 0x140175230, 0x140175320, 0x140175660 and 0x140175720, with the test `models_sit_on_the_same_bones`. Likewise `Effects::{add, remove, leave_cell, finish_shader, finish_art}` from 0x140f11390, 0x140f114a0, 0x140f0d960, 0x140f0e060 and 0x140f0e180 in `game-ai`, with `the_same_effects_cover_others`, and `SavedEffects` from 0x140f0fc20, 0x140f0fdb0, 0x140182000, 0x140182210, 0x140187a00 and 0x140188c40. Whoever owns these rows can mark them so.

## Slices that should follow

1. Drawing, as above, and joining it to `2-casters` in `f4-game`.
2. Graphs for models of effects: the four rows above, and `Animation` in saves.
3. Rain and snow: `falling::Showers` and `f4_world::weather::falling` both say what and how dense.
4. `SummonPlacementEffect` (`2-magic-kinds`): `saved::Summoning` has what a save has of it.
5. `PartContents::TemporaryEffects` with `SavedEffects` instead of bytes, if `f4-save` shall know them: move `saved.rs` there then, as `Stored` is a copy of its private `Field`.

## Checked against the skill rust-port

The lines of these categories in `rule-index.md` were read against the diff, and only a few rules were opened: `own-`, `err-`, `num-`, `type-`, `trait-`, `api-`, `pat-`, `name-`, `doc-`, `coll-`, `mem-`, `closure-`, `test-`, `unsafe-`, `lint-`, `proj-`, `anti-`, and the house style.

- Repaired, `test-no-tautological`: what is saved had only a test that reads its own bytes for three fields. It has expected values now.
- Repaired, `api-parse-dont-validate`: which part of a piece falls took a mesh and guessed whether its root only fades. It takes what it has to know.
- Repaired, `err-result-over-panic`: the comment at the error for unknown kinds gave a wrong reason for its position, which is counted from the end, as `f4_save::Reader` only says how much is left.
- Left aside, `type-enum-states`: `Lead::own` takes a `bool` for whether a part was chosen, as the other ways to hang have makers of their own.
- Left aside, `coll-set-membership`: `gravities` looks through a `Vec`, as a mesh has a few such nodes and their order stays that of the file.
- Left aside, `anti-over-abstraction`: `Stored` is a copy of the private trait `Field` in `f4-save`, whose files belong to others. See the last slice above.
- Left aside, `err-no-unwrap-prod` does not apply: there is none outside of tests.

## Commands

```
generated |  | 0x140c74890 0x140c74a20 0x140c76b80 0x140c76cf0 0x140c76d00 0x142a972a0 0x142bd58a0
ported | f4_scene::effects::model::Model::new untested: only takes over what its lead says, which was compared | 0x140c74950
ported | f4_scene::effects::model::Model::new untested: asks with whose eyes the player is seen, and lets the model be loaded, which Stage does | 0x140c74af0
ported | f4_scene::effects::model::Model::update @/steps.rs::models_begin_and_end_as_in_the_game | 0x140c74c00 0x140c75f20 0x140c76600
ported | f4_scene::effects::model::Model::place @/places.rs::models_are_where_the_game_has_them | 0x140c74e90 0x140c76a10
ported | f4_scene::effects::Effects::update untested: the caller says in which cell the target is, and hangs what is not attached there | 0x140c757c0 0x140c7c1c0
ported | f4_scene::effects::saved::SavedEffects::write @/saves.rs::effects_of_saves_are_read_and_written_again | 0x140c75800 0x140c80fe0
ported | f4_scene::effects::saved::SavedEffects::read @/saves.rs::the_game_reads_all_kinds_of_effects | 0x140c75940 0x140c81140 0x14073b670 0x140732c30 0x140737790 0x14072e7c0
ported | f4_scene::effects::saved::SavedEffects::write untested: read in the C++; the game reads what we write, see the_game_reads_all_kinds_of_effects | 0x14073b490 0x140732900 0x1407376d0
ported | f4_scene::effects::model::Model::hear @/steps.rs::models_begin_and_end_as_in_the_game | 0x140c75a80
ported | f4_scene::effects::attach::seats untested: chooses the body and hands over to AttachItem, which was compared | 0x140c75c20
ported | f4_scene::effects::Effects::update untested: gives back what is gone, and whoever has the model takes it off | 0x140c75ae0 0x140c75e30 0x140c7c020
ported | f4_scene::effects::model::Model::look_from untested: read in the C++; what it does to the model is up to Stage | 0x140c75e80
ported | f4_scene::effects::Effects::leave_cell @/others.rs::the_same_effects_cover_others | 0x140c76cb0
ported | f4_scene::effects::saving::Effects::save @/saves.rs::effects_of_saves_are_read_and_written_again | 0x140c76cd0
dropped | gives out a field | 0x140c74ae0 0x140c757e0 0x140c80f70 0x14072f9e0 0x140731f90
dropped | reads or sets one bit; flags are fields here | 0x140c75ad0 0x140c82be0 0x140c82f00
generated |  | 0x140c7ba00 0x140c7bb40 0x140c7cc70 0x140c7cd40 0x140c7cdc0 0x140c7cdd0 0x142a97e50 0x142bd5da0 0x140c7c7d0 0x140c7e8f0
ported | f4_scene::effects::model::Model::new untested: as for both kinds of effects, with a lifetime or none; only takes over what its lead says | 0x140c7ba50 0x140c7be70 0x140c7bed0 0x140422180
ported | f4_scene::effects::lead::Lead::shown @/leads.rs::magic_says_what_it_looks_like | 0x140c7bbb0
dropped | does nothing | 0x140c7c0f0 0x140c7c100 0x140c7c110 0x140c7c7c0 0x140c7ce10 0x14072e7b0 0x14072e860 0x14072e870 0x140736c80 0x140736ef0 0x140c7cf50 0x140c7cf80 0x140c7cfe0 0x140c7d130 0x140c7d160 0x140c7d170
dropped | always the same answer: only other classes have a real one | 0x140c7c700 0x140c7cde0 0x14072e640 0x14072e830 0x14072e840 0x14072e850 0x140c813f0 0x140c7cf90 0x140c7d140
dropped | a target that is gone is not found by its key, and the effect ends with its next step | 0x140c7c120 0x140c80e10
dropped | finds somebody by a handle; keys do that | 0x140c7c130
ported | f4_scene::effects::saving::Effects::load untested: what a save has of real effects was taken over, but the game needs models for this step | 0x140c7c490 0x140c81290
ported | f4_scene::effects::cover::Cover::update @/steps.rs::glows_begin_and_end_as_in_the_game | 0x140c7c630 0x140c80f80
ported | f4_scene::effects::model::aim_point @/places.rs::models_are_where_the_game_has_them | 0x140c7c710
ported | f4_scene::effects::lead::Lead::own @/others.rs::other_leads_match | 0x140c7cf60 0x140c7cf70 0x140c7cfa0 0x140c7cfb0 0x140c7cfc0 0x140c7cfd0 0x140c7d0b0 0x140c7d0c0 0x140c7d0f0 0x140c7d100 0x140c7d110 0x140c7d180 0x140c7d1d0 0x140c7d1e0 0x140c7d1f0 0x140c7d210 0x140c7d260
ported | f4_scene::effects::lead::Lead::own untested: whom an effect is on is a key here, which Hold says | 0x140c7cff0 0x140c7d270 0x140c7d550
dropped | nothing of effects asks for it: only the table of its class refers to it | 0x140c7d020 0x140c7d030 0x140c7d040 0x140c7d050 0x140c7d060 0x140c7d0e0 0x140c7e000 0x140c7e010 0x140c7e020 0x140c7e030 0x140c7e050 0x140c7dbc0 0x140c7dbe0
ported | f4_scene::effects::cover::leaves_out untested: whether the target is a person, which the caller knows | 0x140c7d070 0x140c7e040
dropped | only called if faces are turned to somebody, and then other classes answer | 0x140c7d0d0
dropped | always yes; Stage::is_loaded says whether something can begin | 0x140c7d120
dropped | nothing can hang on a target without a model, so the question is never asked with another answer than no | 0x140c7d150 0x140c7dbf0
ported | f4_scene::effects::lead::Lead::lost_limb untested: read in the C++; needs the lost limbs of somebody as the game has them | 0x140c7d460
ported | f4_scene::effects::lead::Lead::on_camera @/others.rs::other_leads_match | 0x140c7d5a0 0x140c7d660 0x140c7d670 0x140c7d680
ported | f4_scene::effects::saved::SavedEffects::read @/saves.rs::the_game_reads_all_kinds_of_effects | 0x140c7d700
ported | f4_scene::effects::lead::Lead::of_magic @/leads.rs::magic_says_what_it_looks_like | 0x140c7d800 0x140c7d810 0x140c7d890 0x140c7d8b0 0x140c7d920 0x140c7d940 0x140c7d970 0x140c7d9e0 0x140c7da30 0x140c7da80 0x140c7dad0 0x140c7dae0 0x140c7db40
ported | f4_scene::effects::lead::Lead::of_magic untested: only makes a handle for the target | 0x140c7d790
dropped | tells the magic behind it, which does nothing with it | 0x140c7d7e0 0x140c7d870
dropped | the magic finds its looks by their numbers; there is no list to take them out of | 0x140c7d9a0
dropped | magic that somebody is under is saved with them, and its looks come back with it | 0x140c7dc40 0x140c7dcb0
ported | f4_scene::effects::lead::Lead::of_weapon @/others.rs::other_leads_match | 0x140c7dcd0 0x140c7ddc0 0x140c7ddd0 0x140c7dde0 0x140c7ddf0 0x140c7e060
ported | f4_scene::effects::weapon::Hand::of @/others.rs::magic_hangs_on_the_same_part_of_a_weapon | 0x140c7de00 0x140c7e0b0
ported | f4_scene::effects::weapon::extent @/others.rs::magic_hangs_on_the_same_part_of_a_weapon | 0x140c7ded0
ported | f4_scene::effects::model::Model::update untested: Stage::is_loaded says whether the weapon is there | 0x140c7e070
ported | f4_scene::effects::lead::Lead::of_weather @/others.rs::other_leads_match | 0x140c7e240 0x140c7e250 0x140c7e260 0x140c7e270 0x140c7e280 0x140c7e290
ported | f4_scene::effects::Effects::remove untested: whoever has the weather keeps the number of its effect | 0x140c7e2a0
ported | f4_scene::effects::lead::Lead::of_weather untested: Hold::Camera says it | 0x140c7e2b0
generated |  | 0x140c7ffb0 0x140c80250 0x140c82860 0x140c82ba0 0x140c82bc0 0x142a98440 0x142bd5fc0 0x140c82330 0x140c829e0 0x140c82ae0 0x140c82c90 0x140c812a0
ported | f4_scene::effects::cover::Cover::new untested: takes over what its lead says; the steps after it were compared | 0x140c800b0 0x140c80350
ported | f4_scene::effects::cover::Cover::update @/steps.rs::glows_begin_and_end_as_in_the_game | 0x140c80900 0x140c80bd0 0x140c81a30 0x140c81af0
ported | f4_scene::effects::cover::Cover::suspend @/steps.rs::glows_begin_and_end_as_in_the_game | 0x140c80ae0
ported | f4_scene::effects::cover::Cover::update untested: with Flags::RESTARTS, the shapes of a target get their glow again | 0x140c80d20
ported | f4_scene::effects::cover::Cover::take_off @/steps.rs::glows_begin_and_end_as_in_the_game | 0x140c81520
ported | f4_scene::effects::cover::Cover::take_off untested: the same for a target whose model is gone already | 0x140c81cf0
ported | f4_scene::effects::Effects::add @/others.rs::the_same_effects_cover_others | 0x140c81400
dropped | whoever draws loads the textures and says when they are there: see Look::is_loaded | 0x140c81710 0x140c81830 0x140c819b0
ported | f4_scene::effects::cover::leaves_out @/steps.rs::glows_leave_out_the_same_nodes | 0x140c81f00 0x140c81f30
generated |  | 0x14072e530 0x14072e880
ported | f4_scene::effects::Numbers::take untested: the number is one more than the last, and starts again with 1 before the one that stands for none | 0x14072e570
ported | f4_scene::effects::burst::Burst::update untested: the age grows, and the end is when it is above the lifetime | 0x14072e620
ported | f4_scene::effects::pieces::Model::falling_part @/others.rs::the_same_part_of_a_piece_falls | 0x14072f6c0
ported | f4_scene::effects::pieces::Model::falling_part untested: puts the model of a piece where Loose says, and hands over to InitHavok, which was compared | 0x14072f230
generated |  | 0x140730240 0x140730310
ported | f4_scene::decals::Decal::of_effect untested: only draws a random turn and sets the rest to nothing | 0x1407306a0
ported | f4_scene::decals::skin::SkinMarks::remove_from untested: a mesh that is gone takes its decals along, so nothing hangs on it | 0x140731fc0 0x140732200
ported | f4_scene::decals::skin::Cut::new crates/f4-oracle/tests/impacts/skin.rs::decals_on_bodies_are_cut_as_in_the_game | 0x140733ff0
ported | f4_scene::effects::burst::flying @/others.rs::bursts_fly_into_the_same_direction | 0x140734560
ported | f4_scene::effects::burst::Burst::new untested: takes over the place; going along with something is Follower, which was compared | 0x140734770 0x140735160
ported | f4_scene::effects::burst::Burst::begin untested: read in the C++; the time of a mesh is temporary::lifetime, which was compared | 0x1407352b0 0x140735040
ported | f4_scene::effects::burst::gravities @/others.rs::particles_fall_down_as_in_the_game | 0x1407357e0
ported | f4_scene::effects::burst::downwards @/others.rs::particles_fall_down_as_in_the_game | 0x1407354c0 0x140735970
dropped | models are loaded by others and shared | 0x140735650 0x140736450 0x140736e20
dropped | only plays the two sounds of an impact, which f4_gameplay::impact chooses | 0x140734cc0 0x140734ce0
ported | f4_scene::effects::falling::Showers::update @/others.rs::rain_appears_and_goes_as_in_the_game | 0x140737300
ported | f4_scene::effects::falling::Showers::begin @/others.rs::rain_appears_and_goes_as_in_the_game | 0x140737430
ported | f4_scene::effects::falling::Showers::end @/others.rs::rain_appears_and_goes_as_in_the_game | 0x140737620
ported | f4_scene::effects::falling::Showers::new untested: takes back what a save has | 0x140737840
generated |  | 0x140739520 0x140739580
ported | f4_scene::effects::weapon::Weapons::blood @/others.rs::each_weapon_has_its_own_blood | 0x140738e40 0x140738ec0
ported | f4_scene::effects::weapon::Weapons::clean @/others.rs::each_weapon_has_its_own_blood | 0x1407390d0
ported | f4_scene::effects::weapon::Weapons::clean_all @/others.rs::each_weapon_has_its_own_blood | 0x1407391d0
generated |  | 0x14073acb0 0x14073c1e0 0x14073c800
ported | f4_scene::effects::ground::Ground::new untested: read in the C++; how a bone is bent was compared | 0x14073aee0 0x14073b2c0
ported | f4_scene::effects::ground::Ground::update untested: read in the C++; how bones are bent was compared | 0x14073b3f0
ported | f4_scene::effects::ground::Ground::end untested: one line | 0x14073b810
ported | f4_scene::effects::ground::apply @/others.rs::bones_are_bent_as_in_the_game | 0x14073b940
ported | f4_scene::effects::ground::Bones::new untested: has the model loaded, and sorts its bones, which was compared | 0x14073bb00
ported | f4_scene::effects::ground::Bones::new @/others.rs::the_same_bones_bend_with_the_land | 0x14073c9d0 0x14073cdb0
ported | f4_scene::effects::ground::Ground::end untested: a save has only what has not ended | 0x14073b800
ported | f4_forms::effect::ReferenceEffect::read crates/f4-oracle/tests/record_values/effects.rs::looks_mean_the_same | 0x14038dc10
generated |  | 0x14038df60
dropped | only stops the two sounds of an impact, which whoever plays them does when their effect is gone | 0x140734d70
ported | f4_scene::effects::burst::Burst::update untested: says when it is gone, and whoever has the mesh takes it off | 0x140734e10
ported | f4_scene::effects::falling::Showers::update untested: what is not in the list any more is not drawn | 0x1407372d0
```
