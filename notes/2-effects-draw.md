# 2-effects-draw: how magic is drawn (R26)

No new dependency. Begun at `claude/2-train14`.

Nothing here decides which effects there are: `f4_scene::effects` does (`2-magic-looks`). This turns what it says into what the passes of `f4_render` take. Nothing calls it yet outside of tests.

## What there was already

| What | Where |
|---|---|
| Glows over shapes: shaders, edge, fill, moving textures, growing holes | `f4_render::mark_pass::glow` (`2-decals-draw`) |
| Shells and particles with an effect material | `f4_render::effect_pass` |
| Particles from the skin of a body | `f4_scene::particles::BodyParticles` (`2-particle-forces`) |
| Mixing changes of the whole picture, and drawing them | `f4_render::finish_pass` |

## Done

| Module | What it does |
|---|---|
| `f4_render::falling_pass` | New pass: rain and snow. A thousand cards in a box, drawn up to 40 times, which goes along with the camera. An image from above says where a roof is |
| `f4_scene::effects::draw::glow` | The look of a glow at a moment, its textures, and on which shapes of a mesh it is |
| `draw::puppet` | A model on somebody, as `model::Stage` wants it: its sequence or behavior graph moves it, and each part is on its bone. `Puppet::drawn` gives every shape with its place and bones |
| `draw::sparks` | Particles of a system as the sprites of `effect_pass` |
| `draw::light` | Lights of magic: which one shines on somebody, how many there are, where it is, and the lamp for the renderer |
| `draw::fall` | How far rain and snow have fallen, with the wind, and the camera above for the roofs |
| `draw::picture` | Changes of the whole picture (`IMAD`): which there are, how old and how strong, those that give way to each other, and what each does at a moment |

`shadow_pass.rs` is not among the files of the brief. `draw_into` is new there, so that the image of the roofs is drawn with the pipelines for shadows, and `draw_image` takes an area in place of a size. Shadows are drawn as before.

## What drawing has to call (`crates/f4/src/view` or `f4-game`)

```rust
// A glow: `Progress::Shines(shine, _)` of `Cover::update`, with the record of its shader.
let look = glow::look(record, &shine);
for block in glow::shapes(&mesh, root, record, is_person, |block| features_of(block)) {
    // `GlowPass` with `look`, `glow::surface(...)` and the textures of `glow::textures(record)`.
}

// A model: `Model::update` gets the puppet and whom it hangs on.
let mut stage = OnStage { puppet: loaded.as_mut(), holder: Some(&person) };
model.update(seconds, target, &settings, &mut stage);
for drawn in puppet.drawn(Some(&person), &cell) { /* `drawn.block` at `drawn.origin`, with `drawn.bones` */ }

// Rain and snow, in every picture. The shelter comes first, as all is dry without it.
fall.go_on(seconds, Some(fall::drift(wind_speed, wind_angle, &settings)));
let (falling, shelter) = (fall.seen_from(&view, density), fall.shelter(&view));
pass.draw_shelter(&mut commands, &shadows, &shelter, &casters);
let layers = pass.prepare((&mesh, &fall.cards.shifts), &material, &falling, &shelter, (&view, &lights), size)?;

// The whole picture.
pictures.update(Elapsed { game, real }, |link| record(link));
pictures.mix(&mut mix, &view, |link| record(link), |target| place_of(target));
```

## What comes in from elsewhere

| What | How | From |
|---|---|---|
| Where a bone is, and whether somebody has it | trait `puppet::Holder` | `view`, `f4-game` |
| A behavior graph for a mesh of its own | trait `puppet::Graph`; `NoGraph` until then | whoever joins `f4-animation` |
| The features of the surface of a shape | a function for `glow::shapes` | `view` |
| Magic with a light that somebody is under, without what is dispelled | a list for `MagicLights::choose` | `2-casters` |
| Wind and density | numbers | `f4_world::weather` |
| What is around the target of a change of the picture | a function for `Pictures::mix` | `f4-game` |
| What throws shadows near the camera | casters of `ShadowPass` | `view` |

## Proof

C1 is a comparison with the game's own functions, in `crates/f4-oracle/tests/effects_draw`. Pictures are in `effects_draw_seen`: the game's shaders on `llvmpipe`, and places and colors worked out by hand.

| Test | What is compared | Result |
|---|---|---|
| `drops_and_flakes_are_the_same` | 60 random kinds: packed corners, triangles, layout, shifts, and how many random numbers are used up | Equal, corners to the last digit of 16-bit floats |
| `rain_and_snow_move_as_in_the_game` | 40 kinds for 50 steps each, with wind, turning cameras, and no sky | Equal |
| `shelters_are_seen_from_the_same_place` | The matrix of the image of the roofs | Equal |
| `shaders_learn_what_falls`, `shaders_learn_the_sizes_of_pictures`, `effects_that_fall_have_the_same_technique` | The numbers of `SetupGeometry`, `SetupMaterial` and `SetupTechnique`, and the number of the shaders | Equal. The matrix for snow is ours, see below |
| `glows_look_as_their_records_say` | All 70 effect shaders of the owner at random moments | Equal. What the shader gets of that is proven by `glows_match` |
| `glows_are_on_the_same_shapes` | 232 meshes, with and without the filters for hands and skin | The same 1,772 shapes glow, and 3,638 do not |
| `the_same_light_shines`, `lights_hang_on_the_same_model` | Which magic shines, and on which model | Equal |
| `changes_do_the_same_at_every_moment` | All 269 records of changes at 24 random moments each, 1,735 with a target | Equal to 0.002 |
| `changes_come_and_go_as_in_the_game` | 6,000 steps in which changes begin, end, give way and go on in menus, and the mixed look after each | Equal, with up to 12 at once |
| `all_models_hang_on_somebody` | All 153 meshes of art objects: every shape is drawn once, 117 of 270 on a bone | Ours alone |
| `sequences_go_on_at_the_age_of_the_model` | 201 sequences: what begins late looks like what began in time | Ours alone |
| `flakes_are_where_they_should_be`, `drops_are_as_long_as_their_way`, `roofs_keep_the_rain_out`, `snow_finds_shelter_too` | Pictures | As computed by hand |
| `all_that_falls_has_its_shaders` | The owner's three kinds of rain | All are drawn |

Which bones the parts of a model belong to is compared in `magic_looks`, and particles from skins in `particle_forces`.

Planted errors: 51. 41 were found, and ten were missed. Each of those has a test now that finds it: the wind in the direction of the roofs; changes without strength; a target whose sphere nobody has computed; the value for the average brightness; parts whose bone is gone; sizes of models whose file has its own; whether a sequence repeats; stopping one; and two in the sparks, which had no test.

## Decisions

- **Rain and snow have a pass of their own.** They use the shaders for effects, but no other effect has a second picture of depths, constants for each copy, or corners without a place in the world.
- **The same random numbers as the game make the same cards**, bit for bit. Only so could the corners be compared.
- **A model is asked for its places in every picture.** The original hangs its parts into the skeleton and has to move them when the body changes. Here nothing has to be moved, so `Stage::change_body` does nothing.
- **`Pictures` has one kind of change.** The original has three more that are no records (`ImageSpaceModifierInstanceDOF`, `RB` and `Temp`) for menus, VATS and the scope. They belong to whoever has those, and can add their `Change` to the same `Mix`.
- **The part of the last copy of rain is not seen**: density 2.5 has three full copies. No shader of the game reads that number, although the game sets it.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Snow under a roof | Falls through: the shader for snow asks where roofs are, but the game tells only the one for rain | Stays outside, as rain does | Whoever stands under a roof or a bridge while it snows, with a mod or a script: the base game has three kinds of rain and no snow | `snow_finds_shelter_too` in `crates/f4-oracle/tests/effects_draw_seen/falling.rs` |

Found, and not changed:

- The least distance of a drop from its middle (`middle[0]`) is read only to be taken off the greatest one, so drops begin at 0.
- Value 8 of a change of the picture is the average brightness, and the game uses it. The documentation of `ImageModifier` in `f4-forms` says that values without a name are not used. That file belongs to others.
- `sparks::sprites` does the same as the private `sprite` in `crates/f4/src/view/clouds.rs`. That one can go once the local session uses this.

## Not done and not tested

- **Nothing was compared with the running game** (oracle D), and there are no pictures in this note, as the repository has none of the game.
- Splashes of rain on the ground (`ImageSpaceEffectRainSplash`) are not there.
- Models with a behavior graph stand still: 65 of the 153 meshes of art objects have one. None of the 153 has the sequence that the game would start, `SpecialIdle_HitEffect`. The test gives it to them.
- The light in the hand of who casts something lights only that person in the original. `Lamp` has no way to say so.
- Lights that take light away (flag 4 of a light) are as `light::lamp` has them.
- How a light of magic is made and taken away in the scene (`LightEffect::AttachLight`, `DetachLight` and `Update`) was read, not compared.
- In the camera of the player there is a state in which what is sharp goes by the root of the target and not by its middle. `picture::Target` takes both, and the caller has to leave the middle out.
- Which change gives way to which is not in a save yet: two flags in the part of a save that has them.
- The image of the roofs is drawn anew for each picture, as in the original. It was not measured.
- Profiles used: `exe`, `plugins`, `meshes`, `base`, `dlc` and `saves`. Textures of the game were not.

## Slices that should follow

1. **Magic in `f4 view` and the game**: call the above with the casters of `2-casters` and the weather. Rain needs only a few lines beside the shadows.
2. **Behavior graphs of small meshes**: `puppet::Graph` for `f4-animation`. It makes 65 models of effects move.
3. **Splashes of rain**, and how wet surfaces get.
4. **Changes of the picture without a record**: depth of field and blur for menus, VATS and scopes, and both flags in a save.

## Rows of the ledger

48, all by one `cargo xtask mark -`. 38 are `ported`, each with its test or with why it has none, and 10 are `dropped`: lists and objects that Rust frees, questions for the kind of a change, and moving what is not in a scene here.

`BSEffectShader::SetupTechnique`, `SetupMaterial` and `SetupGeometry` stay `todo`, as others left them: what rain and snow need is in, but each does more. So do `LightEffect::Start`, `Finish`, `Revert` and the like, which belong to the life of magic, and the console command that turns the image of the roofs off.

## Checked against the skill rust-port

Categories: `own-`, `err-`, `num-`, `type-`, `api-`, `pat-`, `name-`, `doc-`, `coll-`, `mem-`, `closure-`, `trait-`, `test-`, `unsafe-` and `anti-`, and the house style.

- Repaired, `num-overflow-explicit`: a record with very many pictures, or a shape with none, stopped the program.
- Repaired, `test-no-tautological`: the mixing of changes was compared only with what the game hands on. Now it is compared with what the game makes of it.
- Left aside, `num-float-compare`: numbers that the game computes from rounded sums have a tolerance, and each test says which.
- Left aside, `own-borrow-over-clone`: a puppet keeps a copy of its mesh, as animations move the objects in it.
