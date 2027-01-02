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

**FallUI's HUD runs the same under the game's `HUDMenu` and under ours:** the 11 chosen series, and 100 by chance, with its movie. As `2-ui-hud` says, `f4_oracle::imports` needs `_ftime64` and `GetTimeZoneInformation` for it. I had both in a copy only, with one change to the test: FallUI makes names from Flash's numbers of things without a name, which are others in each movie. With these, `F4_MOD=<folder of the mod> cargo test --workspace --test hud_frame all_meters -- --include-ignored` runs it.

What would break mods if it changed, besides the list in `2-ui-hud`: `RadsBar_mc`, `ActionPointSegments_mc` with `AddSegments`, `CritMeterStars_mc` with `SetCritStars`, `LegendaryIcon_mc`, `SkullIcon_mc`, `xptext`, `LevelUPBar`, `LeveUpTextClip` (misspelled in the game's movie as well) with `AnimateText`, `NumberText`, `FatigueWarning_tf`, `FatigueHead_mc`, `RadsNumber_tf`, `RADS_tf`, `RadsIcon_mc`, `ClipCount_tf`, `ReserveCount_tf`, `AvailableCount_tf`, `TypeIcon_mc`, `ClipHolderInternal`, `CLIP_FLASH_CLASS`, `MAX_NUM_CLIPS`, `CLIP_HEIGHT`, `CLIP_SPACER`, `IconFrame`, `bInPowerArmorMode`, and `Percent` of each bar.

## Proof

All C1, profiles `exe` and `base`.

| Test | What is equal |
|---|---|
| `hud_frame`, `the_hud_does_the_same_with_all_meters` | **The game's own `HUDMenu` with 18 parts, and ours, on two movies of the same file.** 11 chosen series and 40 by chance: after each step 22 values of each thing in the movie, sounds, and messages about new levels |
| `hud_meters`, `the_same_enemy_is_shown` | `HUDTargetHealthModel`: 3,000 series of up to 60 steps with four people who change, and two chosen ones |
| `radiation_looks_and_sounds_the_same` | `HUDRadiationModel`: 3,000 series. Three values, and each sound that fades or begins |
| `ammunition_is_counted_the_same` | `HUDAmmoCountModel`: 2,000 series, also what is told about grenades and mines |
| `the_same_effects_have_a_picture` | `HUDActiveEffectsModel`: 3,000 series, with all four values of the setting |

- The player and what they have are memory with the few values that are read. Names, levels, hostility and magnitudes are answers from a table.
- The health of the player in the movie sits where a made-up meter was before, which has all that a meter can have. So the nine old parts stay in `the_hud_does_the_same`, and the new test has eight of them and the ten new ones.
- **Long runs:** 250 series of the HUD in release with the repaired counter, and 60,000 of each test in `hud_meters`, 15,000 at a time. No difference. An earlier run of 600 found the mistake in the counter.
- **Memory:** what these tests give to the game is never freed. More than some 40,000 cases at once need more than the 6 GB that a test may have.

**What the comparison found in the first version:** the counter for ammunition took it for a reload that nobody had told anything about reloading yet. It took some 300 series by chance, and has a chosen one now. Also, news about aiming has to wait while there is a target in V.A.T.S.: I had taken that out as useless, and 40,000 series showed a case for it, which is a chosen one now too.

**Planted errors:** 77, one at a time, each in a copy of the repository: 45 in what the movie shows and 32 in what is counted. All are found now. At first these were missed, and got a chosen series or a better error:

| Planted | What was missing |
|---|---|
| The meter for critical hits stays for its usual time after an order to go | A look at it in between |
| The sound for too few action points is not heard in the cockpit | A series in power armor |
| The warning about fatigue stays too long | A series with its time |
| The fists show ammunition | A series with them |
| A mine has the third picture | The movie has only two, so it shows the second one |
| News about aiming is read during V.A.T.S. | A series with somebody who is gone |

One more changed nothing that one can see: the meter of an enemy took orders to stay, which nobody else takes. So it does not take them any more.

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

159 rows: 132 `ported`, 22 `generated`, 4 `crate`, 1 `dropped`. They are all rows of the 14 original files of the slice that were open, and `OnPlayerReloaded`, `OnPlayerSetWeaponState` and `ShowFatigueWarningOnHUD`, which `2-ui-hud` left to it. Marked with one list, `cargo xtask mark -`, whose lines have this form:

```text
ported	f4_ui::hud::meters::target::Chooser::update crates/f4-oracle/tests/hud_meters/target.rs::the_same_enemy_is_shown	0x140ad9b30 0x140ada940 …
ported	f4_ui::hud::ammo::Supply::update crates/f4-oracle/tests/hud_meters/ammo.rs::ammunition_is_counted_the_same	0x140a19bf0 0x140a19c00
generated	f4_ui::hud::ammo::AmmunitionCounter	0x140a13e60
```

One `ported` row is untested: `ForEachEquippedItem` 0x140a1a800 counts the stacks of what is thrown. That is `Inventory::count`, which whoever fills `Throwables::first` has to call. Lazy values of the original (`BSTCachedCalculation`) are marked with the function that uses them.

## Rules

Checked over the whole diff: `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `coll`, `mem`, `closure`, `test`, `unsafe`, `anti`. Repaired: a function that did two things (`Chooser::update`), rules that stood in the test and not in the code (`Person::needs_player`, `talks_to_player`), and an override that did nothing. Left aside:

- `name-no-get-prefix`: `Choice::get` is beside `Choice::set`, as with `Fact::get`.
- `conv-fromstr-parsing`: `Ticking::new` takes the text of a setting and never fails, as the original ignores what it cannot read.
- `mem-write-over-format`: numbers are formatted only when another one is shown.

## What was not tested

- No picture was compared, and nothing was drawn or heard.
- Who tells the values, as nobody does yet.
- Settings with other values than the usual ones in the movie. `target` and `exposure` have a third of their series with others.
- HUDFramework inside of a HUD.

## Slices that should follow

1. The two changes to the frame of the HUD above.
2. `UIUtils::GetPlayerHPGain`, on top of `strength` of `2-pipboy-person`.
3. An engine that has the four `Host`s, once slices 11 to 13 are there.
