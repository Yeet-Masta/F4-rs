# 2-debris-draw: debris that one sees, and hits that make it (R27)

No new dependency. Begun at `claude/2-train15`, which was not in `main` yet.

## Result

- **All pieces of a model are one call**, with the game's own shaders, in the pass for solid things. Nothing is made for a picture: only the places are written.
- **The running game keeps debris** in `Game::debris`. It lets time pass, gives it the bodies around, and hands the pieces to the screen with `Screen::take_debris`.
- **A bullet makes what the surface is made of fly off**: `Debris::hit` goes from the number of the surface to its material, the impact, its effect, and the kind of debris.
- **It is off until somebody puts a `Debris::new` into `Game::debris`**, see the list for `wire`. Until then nothing is loaded and nothing looks different.

| Where | What |
|---|---|
| `f4_render::debris::parts`, `Part::paint` | What there is to draw of a model, where it is in it, and how it looks |
| `f4_render::debris::Pieces` | All pieces of a part: `new` once, `place` in each picture, `objects` for `GeometryPass::draw` |
| `f4_game::debris::Debris` | One place for the running game: reads files beside the frame, `hit`, `blow`, `explode`, `shoot`, `go_on`, `instances`, `clear` |
| `f4_game::debris::Materials` | The material for the number that bodies have for a surface |

## What the original does

- **No shadows.** Debris asks for its shaders for shadows with the bit for many copies (0x800000). The package has none with that bit alone, for no model and no kind of light, so nothing is drawn. Ours throws none either.
- **At most 455 pieces in a call**, as the shader has room for 4,095 vectors, nine for each piece. 1,000 pieces of five models are five calls; 456 of one model are two.
- **Debris writes its depth with its colors**, and is not in the pass that draws only depths.
- **Debris does not count as moving.** The game gives each piece its last place too, but none of its 12 shaders for this reads it. What smooths edges takes it for something that stands still.
- **Only plain surfaces.** What bones move, what one can see through, and what sways are left out by the game, and there is no shader for holes. `Pieces::new` gives an error for the last.
- **None of the 19 models has a material file.** The mesh itself says how they look, so the viewer's way through `Library::surface` finds nothing for them. `Part::paint(None)` reads the mesh. A mod's model with a material file works with `Part::paint(Some(&surface))`.

## For the session `wire`

1. After the settings are read: `game.debris = Debris::new(settings.group(), <folder of the game>/nvdebris.txt, files, Materials::new(&forms))`. The folder is the one with `Fallout4.exe`, not `Data`. It returns at once. What could not be read is in `problems` once it is there.
2. In the viewer, implement `Screen::take_debris`, which comes right before each `show`. Without it, no debris is seen. For each of its `Instances`: on first sight of a `model`, read the mesh (in the folder `Meshes`), and for each of `parts` make a `Mesh`, its `paint`, the textures, and a `Pieces` with `part.place`. Do that on the thread that makes cells ready, with `GeometryPass::beside`, as it reads files. Until it is ready, leave the model out.
3. In each picture, after `FrameBuffer::set`: `Pieces::place` with `places`, and an empty list for models that did not come this time. Then give `objects()` to `GeometryPass::draw` with all others. Nothing for the pass of shadows.
4. Marks on walls: debris needs no entry in the list of `Moving`, but a mark of a wall is then also on a piece that lies in its box.

## What is not there yet, and comes in as plain data

| What | How | Who has it later |
|---|---|---|
| Bullets | `Debris::hit` with a `Bullet` and the `f4_physics::Hit` of a ray or sweep | Whoever handles `projectile::Event::Hit` |
| The name of what was hit (`Bullet::thing`) | Empty until bodies know their reference. It only tells eggs from glass | The world of physics |
| What somebody bleeds (`Bullet::material`) | The material of the blood of their limb | People and races |
| Blows, explosions, shots | `blow`, `explode`, `shoot`, with the types of `f4_gameplay::debris` | Blows, explosions, creatures |
| Bodies that move | `go_on` takes the `World` of `Solids`, where nothing moves, so each body was in the same place before | `f4_physics::Engine` in the game: its places of the last frame |
| Bodies that only notice | By their layer. `World` does not keep `Body::is_trigger` | The same |

What the caller has to check stays as in `notes/2-debris.md`: frames of 0.043 s or longer, and people who are alive.

`Game::hit`, which the option `--hits` uses, leaves marks as before and makes no debris: it is given an impact and no set of them.

## Changed outside of the slice's own files

| File | What |
|---|---|
| `f4-render`: `geometry_pass/{draw,depth,far,grass}.rs`, `geometry_pass.rs`, `mesh.rs` | `Object::copies` and `Drawing::run_copies`; buffers that pixels share as well (`Shared`); debris is not in the pass for depths |
| `f4-render`: `effect_pass/draw.rs`, `limb_cut/ends.rs` | One line each for the new field |
| `f4-physics`: `world.rs` | `World::place_of` |
| `f4-game`: `game.rs`, `picture.rs`, `lib.rs` | The field, its calls, and `Screen::take_debris`. It is no field of `Picture`, as `crates/f4/src/view/viewer.rs` names all of these |

## Proof

`crates/f4-oracle/tests/debris_draw/`, with the profiles `exe`, `plugins`, `base` and `meshes`. Ten tests, 14 seconds together in debug.

| Test | Oracle | What it shows |
|---|---|---|
| `shaders_learn_the_same_of_a_piece` | C1 | 2,000 random looks and places through `CacheProperties`, `CachePreviousWorldTransform` and `CacheWorldTransform`. Places, textures and gloss are equal to the last bit; the color of own light and the limit for holes within 1e-6, as the game's power function differs |
| `models_look_as_the_game_reads_them` | C1, B | The game loads the 19 models itself: features, gloss, wetness and the numbers for shaders are those of `Part::paint` |
| `debris_has_shaders_for_its_colors_and_none_for_shadows` | C1, B | Which shaders `DebrisInstanceGroup::GetRenderPasses` asks for, and what the package has |
| `numbers_of_surfaces_lead_to_the_same_materials` | C1 | `GetMaterialFromID` for all 156 materials, and for 1,002 numbers that are mostly nobody's |
| `hits_meet_the_same_materials` | C1, B | Rays at the owner's meshes: `Projectile::GetMaterialAtImpact` with the game's shapes, and our world with ours. With `F4_ALL_DEBRIS` from 0 to 19, all of `Fallout4 - Meshes.ba2` in release: 265802 hits with the same material, 101 with another one, and 75 at another point, which the test leaves out. That those 101 are at edges was not looked at one by one |
| `what_one_sees_is_where_the_solver_has_it` | B | Corners that are drawn are those that the solver fills with balls, for all 19 |
| `pieces_look_like_as_many_single_things` | `llvmpipe` | All six images of 1, 60 and 500 pieces are those of as many things that are drawn one by one with other shaders of the game |
| `a_thousand_pieces_of_five_models_are_five_calls_without_new_buffers` | `llvmpipe` | Five calls, and no buffer and no group made in four pictures in which all pieces move. All 19 models have shaders |
| `bullets_make_debris_of_what_they_hit` | B | The owner's impacts and models: concrete, wood and metal give their pieces, water none, and they come to rest on the floor |
| `debris_is_seen_beside_a_wall` | `llvmpipe` | The whole way, from the bullet to the finished picture |

Without the game: six tests in `f4_game::debris`, three in `f4_render::debris`, one in `f4_game::game`.

**Pictures** of debris beside a wall, in the air and on the floor, with the owner's textures, were looked at. `F4_PICTURE=<folder>` writes them. Two of them are in `f4-private`, branch `claude/2-debris-draw`, `notes/2-debris-draw`.

## Planted errors

19, one at a time. 13 were found at once:

- gloss of surfaces that do not reflect; no limit for holes; two numbers for light swapped; the place in the model on the wrong side; one piece too many for a call; one piece too few drawn; the sphere around larger pieces; debris in the pass for depths; the place of the root;
- names of materials with capital letters; the material that comes from outside; bodies at the origin; debris that stays when it should go.

Six were missed and have a test now that finds them: the place of a texture in the list, which way textures repeat, the strength of own light (`a_mesh_says_itself_how_it_looks`), how far away something in the way is (`what_is_in_the_way_is_at_a_part_of_it`), and that the game lets debris go on and leaves it behind (`debris_lives_with_the_game_and_stays_behind`).

## Not tested

- **The owner's `nvdebris.txt`** is not among the files, so sizes and speeds in the tests are made up.
- No graphics card, and no picture of the original beside ours. That the original has no shadows is read from its shaders and its package, not seen.
- `time_scale` is always 1 in `Game`, as nothing slows time yet.
- In the test, pieces that begin inside each other are pushed apart by the solver, some to several hundred units a second. With models in full size, eight at once, a few flew out of reach. Whether the original does so is not known. With the owner's list it should be looked at.

## Checks

- Review by the skill `rust-port`: `own`, `err`, `name`, `api`, `type`, `num`, `mem`, `conc`, `pat`, `doc`, `test`, `unsafe`, `perf`, `anti`. Repaired: the last place of each piece was kept although no shader reads it, `Debris::new` took all forms although it only needs the materials, and two comments. Left aside: `mem-reuse-collections` for the lists in `Pieces::place`, which are small, and not measured to be slow.
- `every_mesh_has_its_shaders` in `drawing` needs the profile `dlc`, and passes with it.
- `havok` did not run to its end here. This slice only adds `World::place_of` to `f4-physics`, which reads a field.

## Decisions

- **The box around all pieces decides whether they are drawn**, for each call. The original looks at each piece. Ours saves a list for each camera, and the picture is the same.
- **Buffers of 64 KB for each call stay** with the `Pieces`, as for grass, instead of places on the pages: then no group changes, and only as many bytes are written as there are pieces.
- **Materials are a table by number**, made once. If two have the same name, the later one counts, as in the original.

## Rows for CHANGES.md

None: debris is drawn as in the original. The row "Debris that Nvidia's library moves (`bNVFlexEnable`)", which says that it is not there yet, can go once `wire` has joined it.

## Ledger

The brief names no rows, so none was marked. These could be, with the tests above:

```text
ported	f4_render::debris::numbers crates/f4-oracle/tests/debris_draw/numbers.rs::shaders_learn_the_same_of_a_piece	0x142834b30 0x142834fa0
ported	f4_render::debris::Pieces::place crates/f4-oracle/tests/debris_draw/pictures.rs::pieces_look_like_as_many_single_things	0x142834970 0x142835390 0x142835fa0 0x142835ba0 0x142835bd0
ported	f4_render::debris::Pieces::new crates/f4-oracle/tests/debris_draw/numbers.rs::debris_has_shaders_for_its_colors_and_none_for_shadows	0x1428350f0 0x142835570 0x142835800
ported	f4_render::debris::part::parts crates/f4-oracle/tests/debris_draw/numbers.rs::models_look_as_the_game_reads_them	0x142834610
ported	f4_game::debris::material::Materials::of_surface crates/f4-oracle/tests/debris_draw/hits.rs::numbers_of_surfaces_lead_to_the_same_materials	0x1404b3580
ported	f4_game::debris::Debris::hit crates/f4-oracle/tests/debris_draw/hits.rs::hits_meet_the_same_materials	0x140fd1da0
dropped	shaders do not read where a piece of debris was before	0x142834ed0
```

`0x140fd1da0` only as far as it asks a body; the material of blood comes in from outside. The other rows of `DebrisInstanceGroup`, `DebrisInstanceNode` and `DebrisInstanceData` that are `todo` hold lists and nodes, which ours does not have, and the cull for each piece.

## Slices that should follow

1. `wire`: the list above, and the owner's `nvdebris.txt`.
2. Hits of projectiles, blows and explosions in `f4-game`, which call `Debris`.
3. If edges of fast debris look smeared: shaders that know where a piece was. The room for that is in the numbers already.
