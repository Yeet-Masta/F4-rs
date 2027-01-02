# 2-weather: time and weather

**Outside of the files of the brief**, as `f4 walk` could not have a day otherwise: small changes in `crates/f4/src/view.rs` and `view/scene.rs`, `window.rs`, `canvas.rs` and `draw.rs`, one line in `crates/f4-oracle/tests/layers/water.rs` (a `Sky` has more fields now), and the line for `f4-world` in the `Cargo.toml` of `f4` and `f4-oracle`. `f4-world` uses `glam`, which the workspace has already. No new dependency.

## What is done

- **Calendar** (`f4_world::calendar`): year, month, day, hour and how fast they go by are six global variables, and live in `Calendar` alone. `Calendar::global_mut` gives each of them by its form number, for scripts, conditions and saves. Dates, parts of the day, all texts with times, and sleeping or waiting (`Rest`).
- **Weather over time** (`f4_world::weather`): `Course` says which weather there is, which one was there, and how far the change is. The next one comes from the region, the climate, or a script; which region counts at a place is `Course::enter`. `Wind`, `Downpour` (wetness, rain, rings on water, how much falls), `heard` (sounds with volumes) and `Lightning` follow it.
- **Sky** (`f4_scene::sky`): every color and number between two weathers, the light of a flash, clouds of both with their `Drift`, moons with phases, objects and lights in the sky, beams of light, the look of the picture with all numbers mixed, and `Exposure`: which rooms have a sky, and which are lit by it.
- **`f4 walk`** has a day: hours, days and weathers go by (faster with T), things get wet in the rain, lightning flashes, clouds change, the small moon is there around midnight, and the 90 rooms of the owner that show a sky have the one that their cell asks for. The weather follows the region that the camera is in. `f4 view` shows the likeliest weather of the climate, as before.

## What was not tested

- No picture was compared with the game itself. I looked at a coast at noon, in the middle of a change to rain, in the rain, at dusk and at midnight, and at a factory that the sky lights, with the game's textures. `f4 walk` ran for 45 seconds in a virtual window: 2.6 hours went by and clouds moved. Nobody saw a whole change there.
- On `llvmpipe`, `f4 view` of very full cells such as `SanctuaryExt` ends with a crash inside of the driver (`libvulkan_lvp.so`, while it makes room for the shadows). The code for that is not from here, and I did not compare it with `main`.
- The shadow behind a moon is computed and compared, but not drawn, as its texture `MoonShadow.dds` is missing in the game's files. So are two of the eight phases, in which there is no moon. That is the same in the game, as far as the code says.
- Of the planted errors, two were missed that real weathers cannot show: a flash stronger than the whole, and a density of 0 for rain.
- `printf` of the game's C library rounds a tie such as 0.25 hours to one digit in another way than Linux does; the test uses that of Linux for both, so `Part::Timer` can differ there.
- `Rest` is checked by hand only: `PlayerCharacter::PlayerSleep` needs the whole game around it.
- The weather while a save is loaded, and the blend of light between two rooms or after a journey (`Sky::StartSkyBlend`), are not there.
- Worlds with a light of their own (`LTMP`) count as rooms in `Exposure`, but their light is not used. The owner's plugins have none.

- Profiles used: `exe`, `plugins` and `base` for the tests, and the meshes and textures only for pictures, which stay private.

## Decisions

- **Variables of the time live in `Calendar`**, and not in a table of all global variables, as the original reads and writes them in each frame. Whoever makes that table has to ask `global_mut` first.
- **`Course` has public fields**: a save has all of them (`Sky::SaveGame`), and `2-save-people` can fill it.
- **The region's own "current weather" is left out.** The original picks one at random for each region whenever the weather changes, and nothing found reads it. So it uses more random numbers than we do; the test takes the list of regions away from the game.
- **Sounds come out as a list of what is heard now**, with volumes. Whoever plays them starts what is new and stops what is gone. Thunder comes out once, as a `Strike`.
- **Clouds of two weathers lie over each other** during a change. The original mixes their textures in the shader, which `SkyPass` cannot do yet.
- **The colors of the whole picture are those of one look**: the original mixes up to four tables (`Sky::color_tables` gives them), and `FinishPass` takes one. So they jump in the middle of a change or a twilight, while brightness and all other numbers glide.

## Rows for `CHANGES.md`

| Where | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| An hour that is not a number below infinity | Takes away days for ever | Midnight | Nobody | `an_endless_time_ends` in `crates/f4-world/src/calendar.rs` |
| Thunder of a weather whose record has no number for how often | Divides by 0 and crashes | It never thunders | Mods with such a weather | None: the owner's weathers all have one |
| A time that stands still (`TimeScale` 0) while somebody sleeps | Divides by 0, and the hour is not a number any more | Sleeping ends, and no time has gone by | Who sets it with the console | `nobody_rests_for_no_time` in `crates/f4-world/src/calendar/rest.rs` |
| Clouds while the weather changes | One layer with both textures mixed | Two layers over each other | Hardly visible | None |

Found, and kept as in the original:

- More than one day in a single step counts as one day passed and one midnight, and at most one month goes by (`Calendar::go_on`).
- In texts, the day after 31 December is 31 December again, and 1 January never comes (`Date::after`). The tag `Day` gives one day less than the date in the menu for waiting.
- "Any day" (`IsTimeSpanAnyDay`) ends with the afternoon at 16 o'clock, and the evening is "any night".
- Large random numbers of `BSRandom::UnsignedInt` are multiples of 256. So of 100 parts only each fourth can come up when a weather is chosen, and it thunders twice as often as an even number for how often asks for.
- `Weather.FindWeather` gives the weather of a kind with the smallest chance, and not the likeliest.

## Slices that should follow

- Draw rain and snow: `falling` says what and how much, `Downpour` and `Wind` the rest. `BGSShaderParticleGeometryData` (shape and movement) and `BSParticleShader` are not ported, and `f4-render` has no pass for them. With it: what rain does not reach (`Precipitation::RenderOcclusionMap`).
- `SkyPass`: mix two textures of clouds. `FinishPass`: mix four tables of colors.
- Functions for scripts (`BGSTESWeatherBindings`: 9 of them), conditions about time and weather, and the console. `Course::change_to`, `set`, `release` and `find`, and `Spans::contains` are made for them.
- Play the sounds (`heard`, `Strike`) with the mixer, and cast the spells of weathers on the player (`Weather::spells`, `Strike::spell`).
- Objects of the cell of the sky and lights at night (`Sky::object_alpha`, `Sky::aurora`), and the effect around the camera (`Weather::effect`).
- Region: music and sounds of a place, and borders, which `PlayerRegionState::DetermineRegionStateFromLocation` also finds out.
- `Cell::SHOWS_SKY` in `f4-forms` is the bit for rooms that the sky *lights*. That one sees the sky is the bit below it, `1 << 7`. `Exposure` has both right, and the shared type should get both names.
- Functions of the sky that stay `todo`: what loads and frees nodes and textures, room to room light (`UpdateColorsFromTemplate`, `UpdateFogFromTemplate`), the occlusion map of rain, saves, reflections in windows, and the effect around the camera. `UpdateColors`, `UpdateFog`, `Sun::Update` and `Clouds::Update` also stay, as each of them has such a part, though all that is done outside is compared.

## Ledger

76 functions, with `cargo xtask mark -`: the calendar with its dates and texts (`game/misc/calendar`, `shared/misc/Date`), choosing and changing the weather, regions, wind, sounds, thunder, rain and wetness, the mix of colors, the look of the picture, beams of light, moons, stars, objects and lights in the sky, and which places have a sky.
