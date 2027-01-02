# 2-sky-models: clouds that stand in the world, and light from outside

Built on `claude/2-train11`. No new dependency. New: `crates/f4-scene/src/sky/models.rs` and `emittance.rs`, four lines in `sky.rs`, and the test `sky_models`. The view calls none of it yet: "What the view has to call" says where each piece goes.

## Result

| Type or function | What it answers |
|---|---|
| `SkyModels::new`, `contains` | Which objects belong to the sky: all that any weather lists |
| `SkyModels::add`, `remove` | Which of them stand in the world now |
| `SkyModels::seen` | Which of them one sees under a `Sky` from a place, and how solid each is. `Sky::object_alpha` was there before (`2-weather`) |
| `LitFromOutside::new` | Whether a thing gets its color from outside, and what of it: its parts, the whole lamp, or a model of the sky |
| `RegionWeathers` | Which weather each region has now |
| `Sky::light_from_outside`, `Sky::light_of` | The color, as screens show it |

### 1. Models of the sky

- How solid one is: the part of the weather now, if that lists it, plus the part of the one before, if that does. Nearer than `fSkyStaticFadeStart` (20,000) it fades, and is gone at 19,000. Only the distance on the map counts. Less than 0.01 is not drawn.
- All have one color, `SkyColor::SkyStatics`.
- **Only a model with a part that is lit from outside fades at all** (`Features::EXTERNAL_LIGHT`, a bit of its mesh or `bExternalEmittance` of its material). The game never looks at others. All 144 meshes `Sky\Cloud*` and `Sky\INV_Cloud*` of the owner have it. A mod's cloud without it would be solid anywhere.

### 2. Light from outside

`XEMI` of a placed thing names a region or a light. All seven official plugins together have 28,163 such records: 4,631 things with a region, 13,362 with a light, and 10,170 lamps.

- **Parts** with `EXTERNAL_LIGHT` get the color of the source: for effects a factor for all of it, and no lamp lights them any more; for surfaces the color of their own light in place of the material's, which keeps its strength.
- **Lamps** get their own color times that of the source. The brief does not mention them, but they are more than a third. They need no such part. A lamp whose model has such a part, and no source, takes the region that the player was in when they were outside (`Course::outside_region`).
- **A region** gives `SkyColor::EffectLighting` of its own weather at this hour. Mostly it is a region that is nowhere on the map, such as `FXLightRegionSunlightWhite`, whose only weather has just that color. So daylight that falls into a room follows the clock.
- **Each region has a weather of its own.** If it can have the one in the sky, it has that. Otherwise it picks one each time the sky's changes. One without any has the usual one, `0000015E`. **This corrects `notes/2-weather.md`**, which left it out because nothing was found that reads it: `TESObjectCELL::UpdateManagedNodes` does.
- **Lightning** makes it brighter, up to the lightning color of the weather in the sky. This also happens while the weather changes, unlike for the sun.
- **A light** gives its color, without its strength and without its flicker.

### 3. The light of the far clouds

**Nobody uses it.** `Sun::Update` fills a second light with `CloudsFarAway`, `CloudsFarAwayAmbient` and the specular color, and `Main::InitSky` hands it to `ShadowSceneNode::SetCloudSunLight`, which keeps it. I looked through the machine code for whoever reads it:

- Nothing in the code for drawing reads that field but the function that replaces it. `Sun::GetCloudSunLight` has no caller.
- The two colors are read in `Sun::Update` only, and in what saves and mixes all colors.
- The specular color, also that of the sun itself is only read where lights are copied and compared. For lamps, its red part is their radius.

So there is nothing to port. `Sky::color` still gives both colors, for whoever wants to light the clouds better than the game does.

## What is drawn from afar

References with the flag 0x10000 (`GetFullLODRef`) go into a cell of their world that is always loaded, the sky cell (`TESWorldSpace::PutAllFullLODRefsInSky`), if they are always there (0x400) and no actor. **For lamps the flag means that they never fade; theirs for this is 0x4.** Texture sets never count. A world that uses the sky cell of its parent has the things of that.

These are all in the seven official plugins together, as the last one that changes each has it:

| World | Clouds | Lamps | Others |
|---|---:|---:|---|
| `Commonwealth` | 324 | 57 | 116: 15 power lines, the parts of the Prydwen and its airport, rubble, barricades, vertibirds, 5 pieces of water, smoke and glow of Diamond City, the window of the lighthouse, and some that nobody sees, such as 10 areas that fliers avoid |
| `DLC03FarHarbor` | 39 | | 5: 3 oil lamps, and 2 banks of clouds that no weather lists |
| `NukaWorld` | 39 | 197 | 32: lights of the park, its mesas, the monorail, and 3 banks of clouds that no weather lists |
| `SanctuaryHillsWorld` | 1 | | 24: 18 power lines, 5 buildings on the horizon, and the shock wave of the bomb |
| `DiamondCity` | 2 | 1 | |
| `DLC03VRWorldspace` | | | 1,006: nearly all are cubes at the border |
| `TestClaraCoast` | 2 | | |
| `NukaWorldAmphitheater` | | | 1 |

The brief says 329 clouds in the Commonwealth; I count 325 in `Fallout4.esm`, of which one is gone with all add-ons. The 5 clouds that no weather lists are solid from any distance, and white.

## What the view has to call

**Clouds, and what else one sees from afar** (`crates/f4/src/view/cells.rs`)

1. Keep one `SkyModels::new(&game.forms)` in place of `sky_models`, and a `Scenery` for the world that belongs to no square: the sky cell. Make it when a world is entered, and leave it until another one is.
2. Its things are all references of this world with the flags 0x400 and 0x10000, or 0x4 for lamps, that are no actors. `f4_world` has them in the world from the start, also where no cell is loaded: `Cells::contents` of their squares gives them. Leave them out of `Job::new` for the squares, or they are drawn twice.
3. For each with a model for which `has_parts` is true (any `Look::features` of it has `EXTERNAL_LIGHT`), call `SkyModels::add(key, base, reference.position)`. It takes only what belongs to the sky. `remove` when it goes or is switched off.
4. In each picture: `models.seen(&sky, camera.xy(), &settings)` with `ObjectSettings` from the game's settings. Draw those that it gives with this alpha as a factor for that of their material, and no others that were added. The game measures from the player and not from the camera.
5. The camera must see them: they stand up to some 100,000 units away, farther than the cells. Fog applies as to any other effect.

**Colors**

1. `LitFromOutside::new(base, has_parts, placed.emittance, &models, &forms)` once for each thing. Keep it beside its model if it is something.
2. Keep one `RegionWeathers`. Call `follow(weather, ...)` right after `Course::go_on` with the same dice if `course.is_new`, and once when a game begins. For a save, then call `offer` with the region and the weather that `PlayerRegionState` has in it. It belongs into `f4_game::day::Day`.
3. In each picture: `sky.light_from_outside(lit, course.outside_region, &regions, &forms)`. In a room too, with the hour and climate of the world that the sky is of. Sources are few (160 for things, in three plugins), so one color for each source and picture is enough.
4. **Effects:** `effect_pass::Look` needs a new field for it, `Vec3::ONE` by default, and `pixel_geometry` has to set constant 0 to `linear(color)` and the alpha that it has now. **It also loses `Features::EFFECT_LIGHTING`**: the game clears that bit when it gives an effect a color from outside (`SetExternalEmittanceFunctor`, read in the machine code), so lamps and the sun do not light it as well. This matters for all clouds and beams of light.
5. **Surfaces:** `surface::Look::emissive` and that of `forward_pass` become this color times `emissive_scale` of the material. `Look` only has the product today, so it has to keep the scale.
6. **Lamps:** `Lamp::color` becomes `color(light.color)` times this.

## Proof

`cargo test --workspace --test sky_models -- --include-ignored`, 6 s in debug with all five tests.

| Test | The game's functions | What is the same |
|---|---|---|
| `clouds_are_as_solid` (C1) | `AddSkyStaticReference`, `RemoveSkyStaticReference`, `UpdateSkyStaticReferences`, `UpdateSkyStaticReference`, `SetIsSkyObject` | 4,000 moments with the owner's weathers, up to six models each: how solid, to the bit, and which are hidden; that the list loses what is gone. Also with the bit for weathers that are the same as in the last frame, and with any of the two bits that it then goes by |
| `the_same_things_are_lit_from_outside` (C1) | `CheckUsesExternalEmittance`, `AddEmittanceRef` | Which color and which table each of 32 combinations of thing, source and parts gets |
| `sources_of_the_owner_have_the_same_color` (B and C1) | `TESRegion::SetCurrentWeather`, `UpdateManagedNodes` | 300 moments: the weather of all regions, with the same random numbers, and the colors of all 160 sources and 219 pairs of lamp and source that three plugins use. Within 0.0001 as all colors of the sky |
| `lights_have_their_color` (C1) | `TESObjectLIGH::Load` | The color of each 20th light |
| `all_sources_of_the_owner_give_light` (B) | | All 28,163 references of the seven official plugins |

The second test of colors counts how often another of nine kinds of colors would have given something else: for each kind in at least 3,978 of 5,400 cases. So it can tell them apart, which the brief asked for.

Four tests run without the game.

PLANTED

## Not tested

- No picture was made, as nothing draws with this yet.
- The sky cell was read, not run. Which world uses that of its parent (`PARENT_USE_SKY_CELL`) is not checked here.
- Whether a model has parts that are lit from outside is given to our function and to the game's. `FindEmittanceProperty` itself, which looks through the parts, was read only. Its row stays `todo` until the view does that.
- The weather that a save has for the region of the player. `offer` does what the game does with it, but nothing here reads that part of a save.
- Chances of weathers that hang on global variables are with the values that the plugins give them.

## Decisions

- **`RegionWeathers` is not a field of `Course`**, as that is not among my files. It would fit there.
- **How solid a model is gets set in each picture.** In the middle of a change, the game leaves a model that is wholly there as it was in the frame before, so it can stay a little too clear until the change is over.
- **A lamp that names something else than a region or a light keeps its color.** The game gives it white light, which is the same.

## Rows for `CHANGES.md`

| Where | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A bank of clouds that gets wholly solid while the weather changes, because the player walks away from it | Stays as clear as it was in the frame before, until the change is over | Is solid at once | Hardly anybody | `clouds_are_as_solid` in `crates/f4-oracle/tests/sky_models/clouds.rs` |

## Ledger

LEDGER

## Slices that should follow

1. The view: the sky cell, and the colors, as above. That brings back the clouds on the horizon, and makes windows and beams of light follow the hour.
2. The sky cell for the rest of the game: `PutAllFullLODRefsInSky`, `GetSkyCell`, `AssignPersistentRefsToCell`, `RemoveFromSky`, its part in saves (`SaveAllSkyCellIDs`), and its people (`CheckSkyCellActorsProcessLevel`).
3. `SetEmittanceRecurse` and its functor copy a color once. Only a message of the task queue leads there, and nothing sends it. They stay `todo`.
