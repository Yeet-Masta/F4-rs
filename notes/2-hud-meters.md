# 2-hud-meters: the meters of the HUD (U5a)

Slice 10 (`hud-meters`) of `2-map-interface.md`. **No new dependency.** Begun at `claude/2-ui-hud`, as the brief says.

## Result

| Module of `f4_ui::hud` | What it does |
|---|---|
| `meters` | `HealthMeter`, `ActionPointsMeter`, `CriticalMeter`, `EnemyHealthMeter`, `ExperienceMeter`, `FatigueWarning`. `Vitals`: what they show of the player. `Host`: what they need of the game |
| `meters::target` | `Chooser`: whose health the meter of an enemy shows, for how long, and in which color |
| `radiation` | `RadiationMeter`, the number |
| `radiation::exposure` | `Exposure`: which effects give radiation now, how much, from how many sources. `Ticking` and `Counter`: the sound |
| `ammo` | `AmmunitionCounter` and `ThrowableCounter`. `Supply`: what they count, by the weapon that is held |
| `effects` | `EffectWidget`, and `EffectIcons`: which effects have a picture, and how urgent each is |

Each module has `parts()`, whose pairs go into `hud::kind`. Nobody calls `kind` in the program yet.

## For other slices

**What the HUD needs besides its `Host`:** `meters::Host`, `radiation::Host`, `ammo::Host` and `effects::Host`. All of them are settings and these:

| What | Who should tell it |
|---|---|
| `Vitals` | Actor values and the player. `coming_health` is `UIUtils::GetPlayerHPGain`, which the Pip-Boy needs too (`Person::health_gain` of `2-pipboy-person`) and nobody has ported |
| `Experience`, with `ExperienceGain` for who counts it up | What the HUD tells (11): `HUDNotificationsModel` |
| `WideSubtitles` | Subtitles (11). Health, action points and the warning about fatigue go while they are wide |
| `meters::Host::show_new_level` | The same. It puts a message into the corner, and calls `nsLevelUpMenu::OnLevelUpMessageDisplayed` (slice 25) |
| `CrosshairMode` | The crosshair (12), which should take the type over and make it a fact |
| `LookTarget` | What one looks at (13) |
| `AimTarget` | Who aims for the player |
| `VatsTarget`, `PlannedHealth`, `ActionPointCosts` | V.A.T.S. (30) |
| `WeaponState`, `Reloaded`, `MeleeReleased`, `TooTired` | The player |
| `Supply`, `Exposure`, `Chooser`, `EffectIcons` | Whoever has the frame of the game calls them in the order of `2-ui-hud`, and lets the engine `Know` their facts |

- **Effects:** `EffectIcons::new` wants the effects that the Pip-Boy shows now: `LastingEffect::is_listed` and `is_shown` of `2-pipboy-person`, with `full_duration` for the seconds, and its `icon`.
- **`RadiationShare`** is `radiation_share` of `2-pipboy-person`.
- **The cockpit** has radiation and sources in its `Gauges`. They are `Radiation` and `RadiationSources` here.
- **What is thrown** is called `Throwables`, as `widgets::Explosives` are those that lie around.

**Two things that the frame of the HUD lacks.** I own neither file, so these parts get along without them. Both are small, and somebody who owns `hud.rs` should add them:

1. `Hud::recolor` gives the whole part one color, and then none of its parts can have another one. Health, action points and effects have several. They take that color away in their next frame (`paint_only_parts`). So for the time between opening the HUD and its first frame, they have one color. `Widget` should have a function for it.
2. `Panel` cannot be covered by something. `Yielding` gives it a `Moment` like that of a dead player, and repeats `set_modes` when the modes change meanwhile.

## Mods

MODS_RESULT

What would break mods if it changed, besides the list in `2-ui-hud`: `RadsBar_mc`, `ActionPointSegments_mc` with `AddSegments`, `CritMeterStars_mc` with `SetCritStars`, `LegendaryIcon_mc`, `SkullIcon_mc`, `xptext`, `LevelUPBar`, `LeveUpTextClip` (misspelled in the game's movie as well) with `AnimateText`, `NumberText`, `FatigueWarning_tf`, `FatigueHead_mc`, `RadsNumber_tf`, `RADS_tf`, `RadsIcon_mc`, `ClipCount_tf`, `ReserveCount_tf`, `AvailableCount_tf`, `TypeIcon_mc`, `ClipHolderInternal`, `CLIP_FLASH_CLASS`, `MAX_NUM_CLIPS`, `CLIP_HEIGHT`, `CLIP_SPACER`, `IconFrame`, `bInPowerArmorMode`, and `Percent` of each bar.

## Proof

All C1, profiles `exe` and `base`.

| Test | What is equal |
|---|---|
| `hud_frame`, `the_hud_does_the_same_with_all_meters` | **The game's own `HUDMenu` with 18 parts, and ours, on two movies of the same file.** 10 chosen series and 40 by chance: after each step 22 values of each thing in the movie, sounds, and messages about new levels |
| `hud_meters`, `the_same_enemy_is_shown` | `HUDTargetHealthModel`: 3,000 series of up to 60 steps with four people who change, and two chosen ones |
| `radiation_looks_and_sounds_the_same` | `HUDRadiationModel`: 3,000 series. Three values, and each sound that fades or begins |
| `ammunition_is_counted_the_same` | `HUDAmmoCountModel`: 2,000 series, also what is told about grenades and mines |
| `the_same_effects_have_a_picture` | `HUDActiveEffectsModel`: 3,000 series, with all four values of the setting |

- The player and what they have are memory with the few values that are read. Names, levels, hostility and magnitudes are answers from a table.
- The health of the player in the movie sits where a made-up meter was before, which has all that a meter can have. So the nine old parts stay in `the_hud_does_the_same`, and the new test has eight of them and the ten new ones.
- **Long runs:** LONG_RUNS
- **Memory:** what these tests give to the game is never freed. More than some 40,000 cases at once need more than the 6 GB that a test may have.

**What the comparison found in the first version:** the counter for ammunition took it for a reload that nobody had told anything about reloading yet. It took some 300 series by chance, and has a chosen one now. Also, news about aiming has to wait while there is a target in V.A.T.S.: I had taken that out as useless, and 40,000 series showed a case for it, which is a chosen one now too.

PLANTED

## Decisions

- **`Vitals` is asked, and not told.** The original asks for actor values in every frame too.
- **Effects are looked at again in each frame**, and not kept in a list that events change. The original forgets an effect that stops working, and learns of it again by an event.
- **Radiation keeps the lists**, as food counts for a second after it was eaten, also if its effect has ended.
- **`Exposure<K>`** takes any name of an effect, as the key is made in `2-pipboy-person`.
- **Costs in V.A.T.S. are a value, not an order**, as `Order` belongs to slice 11, and nobody else takes them.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Two equal numbers in `sRadSoundTierThresholds` | The search ends at any of them | Ends at the first | Nobody | None |
| A movie that says that there are more than 1,000 pictures of effects | Makes them all | Makes 1,000 | Nobody | None |

Found and **not** fixed:

| What | Effect |
|---|---|
| Somebody dead who is shown keeps the color of before | Only their first color counts |
| A weapon without ammunition shows its counter in every frame | It never goes, unlike with ammunition |
| The number for radiation has no space for wide subtitles, although it waits for news of them | They can lie over each other |
| A picture with the number 49 is never shown in the HUD, but in the Pip-Boy | It is not known what it is |

## Ledger

LEDGER

## Rules

RULES

## What was not tested

- No picture was compared, and nothing was drawn or heard.
- Who tells the values, as nobody does yet.
- Settings with other values than the usual ones in the movie. `target` and `exposure` have a third of their series with others.
- HUDFramework inside of a HUD.

## Slices that should follow

1. The two changes to the frame of the HUD above.
2. `UIUtils::GetPlayerHPGain`, on top of `strength` of `2-pipboy-person`.
3. An engine that has the four `Host`s, once slices 11 to 13 are there.
