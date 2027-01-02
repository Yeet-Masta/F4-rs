# 2-ui-hud: the frame of the HUD (U4)

Slice 9 (`hud-frame`) of `2-map-interface.md`. **No new package.** `f4-ui` has `f4-forms` among its dependencies now, for `FormId`, which the workspace already had: one line each in its `Cargo.toml` and in `Cargo.lock`, which the brief does not name. Begun at `claude/2-train10`. The test is a folder, `crates/f4-oracle/tests/hud_frame/`, as it has five parts.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `hud` | `Hud`, the menu `HUDMenu`: opening, closing, modes, orders, colors. `Place`: the 30 parts of its movie by their paths. `Widget`: what a part does. `Scene`: what a part can use. `Host`: what the HUD needs of the game |
| `hud::values` | `Fact`, `Watch` and `Knows`: **the one generic type for values that are shown** |
| `hud::values::saving`, `::survival` | What is said about saving and for how long; the box that says that survival is over |
| `hud::colors` | `Palette`: all colors by the settings. `Look`: the opacity of the HUD |
| `hud::message` | `Order`: what others tell the HUD, as a `Message` |
| `hud::panel` | `Panel`: a part that fades in and out, by who wants it, the modes, and whether the player lives |
| `hud::meter` | `Bar`, `Meter`, `ValueMeter` and `percent_left`: bars, those that show up when they change, and those that blink |
| `hud::widgets` | The eight small parts: hit mark, stealth, name of the place, hurt limbs, explosives, hits, light, battery of power armor |
| `hud::power_armor` | `Cockpit`: needles, counters, lamps and the red light as numbers. `CockpitMenu`: the menu `PowerArmorHUDMenu` with its compass |

`stack::names` uses `GameMenu` and `Word` now, as the brief asks.

## For other slices

- **A value that is shown:** make a type for it, keep a `Fact` of it where it is found out, and implement `Knows<T>` for the engine. A part has a `Watch<T>` and asks `scene.news(&mut watch)`. The first answer always comes, also if nobody knows the value yet. A part that only wants the value itself asks `fact.get()`.
  | Original | Here |
  |---|---|
  | `SetValue`, `SetValueIfDifferent` | `tell`, `update` |
  | `ClearValue`, `ClearValueIfHasValue` | `clear`, `forget` |
  | `CopyEventData` of a sink | `Watch::news` |
  | `HasValueAndValueIs`, `QHasValue` | `get` |
  | `BSTValueRequestEvent` | nothing: who comes late sees the value |
- **A part of the HUD (10 to 14):** implement `Widget`, make its `Panel` with `scene.panel(clip, Part::…)`, and give `hud::kind` the pair of its `Place` and a function that makes it. The order is that of `Place`, whatever the list says. Functions that the movie calls are made under `Place::function(name)` and arrive at `Widget::call`. `Life` in `tests/hud_frame/movie.rs` is a whole meter in 50 lines.
- **Modes:** `Host::modes` is a `Fact` too. Whoever needs to know that the HUD opened, or what the player does, watches it. It stands for `HUDModeEvent`, `RequestHUDModesEvent` and the two `PickRefStateChangedEvent`s of the HUD.
- **Senders of orders** are mostly below `f4-ui` and cannot see `Order`. **It should move into `f4_world::message` as a payload of its own.** `Payload` is a shared type, so until then an order is a `Payload::Named` with the original's `HDT_…` name. `Payload` has no room for several values at once, which `2-ui-stack` found as well.
- **`Palette::colors`** has to be asked again when the player enters or leaves power armor and when the settings change. The HUD sees by itself that `buttons::Host::colors` are others. In V.A.T.S. targets have the color `GameColors::hud`.
- **What a menu puts into the HUD** (`GameMenuBase::SetMenuHUDMode`, `OnAddedToMenuStack`, `OnRemovedFromMenuStack`): send `Order::SetMode` when it opens and closes.
- **`input::layers::Change`:** whoever takes the changes sends `Order::for_change`.
- **Who adds listeners:** the original's `BSTEventSource` tells them in order, lets one stop the rest, and fills the gap of one that leaves with the last one. So the order changes. Nothing of the HUD relies on it. Its rows are `dropped`, as nobody registers here.

What is not there yet comes in through these:

| What | How |
|---|---|
| Time, settings, the player, the text for a button, who a companion listens to | `hud::Host` |
| Actor values, batteries, camera, models and graph of the cockpit | `hud::power_armor::Host` |
| What the parts show | `Knows<T>`: `Stealth`, `Condition`, `LightIsOn`, `LowBattery`, `Explosives`, `Hits`, `Ammunition` |
| Texts of settings | Plain text in `Settings` and `saving::Texts` |

## Mods

HUDFramework and FallUI's HUD were read in the private repository, and nothing of them is here. They would break if one of these changed:

| Who | Relies on |
|---|---|
| HUDFramework | That the first thing on the stage has the class `HUDMenu`. `BottomCenterGroup_mc.CompassWidget_mc.CompassBar_mc`, and in power armor `CenterGroup_mc.HUDCrosshair_mc.CrosshairBase_mc` with `CrosshairClips_mc` and `CrosshairTicks_mc.Up`: it hangs its widgets in there, so **they fade with the compass or the crosshair**, and get their color. Both `Panel`s have to fade what the movie has at that place, and nothing else |
| FallUI's HUD | All 30 paths of `Place`; `BGSCodeObj.GetButtonFromUserEvent`; `Percent` of bars and `MeterBar_mc`, `MeterBarInternal_mc`, `Bracket_mc`, `Optional_mc`, `DisplayText_tf` in meters; `onBarFlashedDark`, `onBarFlashedBright`, `onBarFlashingDone`, `onAnimationComplete`; `SetStealthMeter`; `ConditionBoy_mc` with `BodyFlags` and `HeadFlags`; the classes `ExplosiveIndicator` and `DirectionalHitIndicator` with `GrenadeIcon_mc`, `CarIcon_mc`, `MineIcon_mc`, `Arrow_mc`, `Arc_mc`; `WarningTextHolder_mc` with `warningText` |

**FallUI's HUD runs the same under the game's `HUDMenu` and under ours:** 100 series of `the_hud_does_the_same` with its movie. For that, `f4_oracle::imports` needs `_ftime64` and `GetTimeZoneInformation`, which its script asks for. That file is not mine, so I added both for this run only. With them, `F4_MOD=<folder of the mod> cargo test --workspace --test hud_frame the_hud -- --include-ignored` runs it.

## Proof

All C1, profiles `exe` and `base`. `scaleform` and `ui_names`, which were run because of `stack::names`, also need `dlc` and `plugins`. 15 tests, 15 to 20 seconds together in debug.

| Test | What is equal |
|---|---|
| `the_hud_does_the_same` | **The game's own `HUDMenu` with nine of its parts, and ours, on two movies of the same file.** 40 series of up to 30 steps: modes, orders, all values, damage, death, new colors, frames of 0 to 1,250 ms. After each step 19 values of each thing in the movie, some 300 things, and the sounds. A run with 160 series passes, too; `F4_CASES` asks for more |
| `the_instruments_show_the_same` | `UpdatePowerArmorHUD`, 600 series of up to 40 frames: each variable of the graph bit for bit, the red light, the lamp, and when one sees the cockpit |
| `everybody_learns_of_the_same_news` | Five types of `BSTValueEventSource` with any number of sinks, 500 series of 40 steps each |
| `colors_are_the_same` | The eight colors, 3,000 sets of settings, bit for bit |
| `others_send_the_same_orders`, `stealth_and_the_hud_itself_are_told_the_same`, `whoever_cannot_walk_sees_less` | What 20 functions of `SendHUDMessage` send |
| `the_modes_are_in_the_same_order`, `the_hud_opens_and_closes_the_same` | `HUDMenu::ProcessMessage` |
| `the_menus_have_the_same_parts` | The constructors of both menus: file, root, each path in its order, features, depth, model |
| `the_same_is_said_about_saves`, `the_box_about_survival_opens_in_the_same_frame`, `the_fader_has_the_same_color` | `GameUIModel` |
| `the_compass_of_the_cockpit_learns_the_modes`, `the_movie_asks_for_buttons_and_sounds` | Ours alone |

The player, the camera and the cockpit's model are memory with the few values that are read.

**Planted errors:** 63, one at a time. 60 of them are found. Six of these were missed at first, so the tests got four chosen series of steps and frames of exactly one second: a bar that blinks twice, a player who dies, a meter in the last frame of its time, a place that comes twice, and the red light just after its pause. The other three change nothing that one can see:

| Planted | Why nobody sees it |
|---|---|
| All parts get an order that one of them took | No order has two takers |
| A part begins as hidden | The HUD tells each part its modes when it opens, which decides it |
| The text beside a bar is written again | It is the same text |

**What the comparison found in the first version:** hits were turned by 90 degrees too much. The original adds a variable `frotateAdjust`, which nothing ever sets.

## Decisions

- **Values are looked at, and nobody is told.** The original calls each listener under a lock. Here a part compares two counters once per frame. What changes twice in a frame is seen once.
- **Stealth is a value, not an order.** `HDT_SHOW_STEALTH_METER` comes in every frame while the player sneaks, with three values at once.
- **The opacity of the HUD is no order.** Who draws reads `colors::Look`.
- **The HUD owns the `Cockpit`**, as the original lets both go together.
- **`HDT_HIDE_METER` is left out.** Nothing in the executable sends it.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The meter for sneaking | Hidden and shown again in the same frame, it jumps to its value | Glides there | Nobody | None |
| A movie for the HUD that lacks a part | Works with nothing | The part is not made | Nobody | `the_modes_are_in_the_same_order` runs without a movie |
| A mode with a name that the game does not have | Goes on the stack, so that nothing is shown | Ignored | A plugin of the script extender that has modes of its own, if there is one | None |

Found and **not** fixed:

| What | Effect |
|---|---|
| The warning about the battery of power armor has the modes of the counter for grenades | It is not shown in all modes in which one sees the cockpit |
| The lamp of a piece of power armor is off above 100 percent | As if the piece were broken |
| Walking that is allowed again by a menu does not reach the HUD | It shows less until somebody else changes what is allowed |
| A part that begins to fade in during a frame of no length | Counts as shown, and stays invisible until it goes and comes again |
| `uLocationTextDisplayTime` of 0 | The name of the place never goes |
| `ExperienceMeterDisplayData::operator==` asks whether **one** side has a sound, and not whether both are alike | Experience without a sound is always news. For slice 11 |

**A correction for `2-ui-names`:** its note says that the original squares `iMapMarkerFadeStartDistance` and `iMapMarkerFullAlphaDistance` before it reads any file. It does, but the constructor of `HUDMenu` calls `HUDMenuUtils::InitializeMarkerDistances` (0x140ae2750), which squares them again. So these settings do work, and `hud::markers` should read them instead of `PLACE_FAR` and `PLACE_NEAR`. I left that file as it is, as the brief asks, and that row open.

## Ledger

322 rows: 283 `ported`, 26 `generated`, 13 `dropped`. 321 of them are among the 377 of `hud-frame`. The last one, `UIUtils::SetText` 0x1412c13d0, lies in `names`, which left it to this slice. Marked with one list, `cargo xtask mark -`, whose lines have this form:

```text
ported	f4_ui::hud::values::Fact::update crates/f4-oracle/tests/hud_frame/facts.rs::everybody_learns_of_the_same_news	0x140a01280 0x140a1b500 …
ported	f4_ui::hud::panel::Panel::update crates/f4-oracle/tests/hud_frame/movie.rs::the_hud_does_the_same	0x140a22b10
generated	f4_ui::hud::values::Watch	0x140a052e0 0x140a08820 …
dropped	nobody registers for events: values are watched, and what happens is a list that the next stage reads	0x1409e6910 …
```

**About the 143 rows of templates for values:** the test runs five types. The others are the same template with another payload. I read about 30 of them, not all. When two payloads count as equal is a function of its own for each type, and belongs to the slice of that type.

**56 rows stay open**, as what they need is not here:

| Rows | Who should take them |
|---|---|
| `HUDScreenModel` (4) | Who draws the HUD onto its glass |
| The model of the cockpit: constructor, loading, lights, rain, the glass of the Pip-Boy, `PreloadPowerArmor`, `ExitPowerArmor` (20) | The same. `Change` says when it is shown and when a light goes on |
| `HUDDataModel`: constructor, `UpdateHUDModels`, `PerformInputProcessing`, `UpdateCompassModel` with its two walks, `~HUDTargetHealthModel`; `GameUIModel`: polling the controls, a new game (10) | The frame of the game, once the models of slices 10 to 13 are there. Their order is: health of the target, radiation, explosives, hits, ammunition, messages, Vault Boy, notifications, effects, condition, compass |
| Quests, objectives, places, messages, radio, the Vault Boy for perks and critical hits, clearing, and what kind of news something is (16) | What the HUD tells (11) |
| `OnPlayerReloaded`, `OnPlayerSetWeaponState`, `ShowFatigueWarningOnHUD` (3) | Meters (10) and crosshair (12) |
| `CacheWorldToScreenMatrix`, `WorldPtToScreenPt3` (2) | Markers that float (12) |
| `InitializeMarkerDistances` | Whoever repairs `hud::markers`, see above |

## What was not tested

- No picture was compared, and nothing was drawn.
- **No model, graph or sound of the cockpit.** Only the numbers, as the brief says.
- The HUD inside of our own `Stack`, and in Ruffle.
- HUDFramework inside of a HUD. Its names were read.
- `hud_opened` and `stop_commanding`: that the original opens the menus for sitting and for the vertibird again was read.
- Movies that call a function of a part while that part works: our HUD keeps the call until the part is done. No movie here does it.
- Threads. The original locks each value.

## Slices that should follow

1. `hud-meters` (10), `hud-messages` (11) and `hud-compass` (12), which can run at once now.
2. `Order` into `f4_world::message`, before the first sender below `f4-ui` is written. It is small, and somebody who owns shared types should do it.
3. The settings of `hud::markers`, and the two functions for `f4_oracle::imports`, so that mods' HUDs can be tested.
