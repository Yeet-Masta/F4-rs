# 2-hud-compass: compass, crosshair, hits, and the view through a scope (U5c)

Slice 12 (`hud-compass`) of `2-map-interface.md`. **No new dependency.** Begun at `claude/2-ui-hud`, as the brief asks, and no later train was merged. `main` came in at the end, for the pull request.

## Result

| Module of `f4_ui` | What it does |
|---|---|
| `hud::compass` | `Compass`: the widget of the HUD, and with `in_cockpit` that of power armor. `Scale`: which direction is where. `Host`: what both widgets need of the game |
| `hud::compass::nearby` | `Nearby`: **what is on the compass**, found anew in each frame from plain data, as a list of `Marker`s. `Showing`: its settings, and how far perception reaches |
| `hud::compass::pointer` | One marker in the movie: picture, distance, size |
| `hud::compass::floating` | `FloatingMarkers`: the markers that float in the world |
| `hud::crosshair` | `Crosshair`: the widget. `Aim`: what it is for. `Spread`, `Lens`, `Measure`: how far its lines are apart |
| `hud::indicators` | `Attackers`: where hits came from, with a clock. `find_explosives`: grenades, mines and cars that burn. They fill `Hits` and `Explosives`, whose widgets 2-ui-hud made |
| `hud::markers` | **The mistake of ours is put right:** `place_far` and `place_near` are settings now. New: `View`, which says where on the screen the camera sees a place |
| `menus::scope` | `ScopeMenu`, the menu with the picture of the scope: fading, holding the weapon still, and which sound a weapon makes when it is raised |

## For other slices

- **Nothing was added to `hud::kind`.** It takes its parts from the caller, so whoever joins the HUD with the game (`2-wire`) adds these:
  ```rust
  (Place::Compass, |scene, clip| Box::new(Compass::new(scene, clip))),
  (Place::Crosshair, |scene, clip| Box::new(Crosshair::new(scene, clip))),
  (Place::FloatingQuestMarkers, |scene, clip| Box::new(FloatingMarkers::new(scene, clip))),
  ```
  and `power_armor::kind(|scene, clip| Box::new(Compass::in_cockpit(scene, clip)))`.
- **Order in a frame:** `Nearby::update`, `Attackers::update` and `find_explosives` come before `Hud::update`. The original has explosives, then hits, and the compass last.

What is not there yet comes in through these:

| What | How | Who has it |
|---|---|---|
| Targets of quests, with doors on the way | `QuestTarget`, `QuestPlace` | quests, paths |
| Places on the map, **always in the same order** | `Landmark` | the map of the Pip-Boy has the same places |
| Hostile people whom the player notices | `Enemy`. They have to be within `Showing::reach_for_enemies` | detection, combat |
| What a homing weapon aims at, the player's marker, the power armor | `Surroundings` | projectiles, map |
| Direction and matrix of the camera | `compass::Host::direction`, `View` | camera, renderer |
| The part of the movie that one sees | `visible_area`, from `Stage::visible_frame` after the view is set | who opens the HUD |
| Whether a long subtitle is shown | `Knows<LongSubtitle>` | **2-hud-messages** |
| What the crosshair is for, and whether it would be a crime | `Knows<Aim>`, `Knows<IsCrime>` | slice 13 (`hud-rollover`). The rule for `Aim` is the lambda 0x140abcec0 there |
| How far shots go astray | `crosshair::Host::spread` | combat |
| Hits that the player got | `Blow`, to `Attackers::hit` | combat |
| Grenades and mines **in cells that are there** | `Charge` | projectiles |
| Cars, and in how many seconds one explodes | `Car`, and an answer to a `Danger` | destructible objects (0x14013cd60) |
| Everything about the scope | `menus::scope::Host`, whose `change` takes a list of things to do | camera, V.A.T.S., image effects, the menu that darkens the screen |

- **Who opens the scope** sends `Request::Enter.message(MessageKind::Show)` and then the same with `Update` if the weapon has a scope, and only `Update` without one. Lowering it is `Request::Leave` with `Update`. V.A.T.S. uses `ShowAtOnce` and `HideAtOnce`.
- **Who darkens the screen** has to send `scope::faded(number)` when a `Fade` is over, **and also when another one takes its place**. The menu counts on both.

## A proposal for who owns `hud.rs`

`Hud::recolor` paints each part as a whole. The original lets a part say what it paints: the compass and what floats paint only what is inside, and would be too dark otherwise. As `Widget` and `Panel` are not mine, both take the color away again in their next `update`. That comes before anything is drawn, so nobody sees it, but `Widget` should get a function `recolor` of its own.

## Mods

- **FallUI's HUD runs the same** under the game's `HUDMenu` and under ours with these three parts as well: 50 series. As `2-ui-hud.md` says, `f4_oracle::imports` needs `_ftime64` and `GetTimeZoneInformation` for it, which I added for that run only.
- Every path that the movie of the game has is asked for once, and if it is missing that piece is left out.
- The fade of a `Panel` only touches the clip at the place of the part, as HUDFramework needs it. `CompassBar_mc` keeps the color of the HUD, and so does what hangs in it. `CrosshairBase_mc` gets the transparency of `fCrosshairAlphaPercent`.
- Movies get `requestedState` and `requestedRadius` of `CrosshairBase_mc`, and the classes `CompassMarkerWidget`, `DirectionMarkerWidget` and `FloatingTarget` are made by name.

## Proof

All C1, profiles `exe` and `base`. `hud_compass` takes 3 seconds in debug.

| Test | What is equal |
|---|---|
| `hud_frame::the_hud_does_the_same` | Three more parts in the HUD of the game and in ours, with two movies: markers of all kinds, directions, subtitles, waiting, modes, colors, aims, crimes, spread, settings. 40 series; 340 more with `F4_CASES` |
| `hud_frame::the_compass_of_the_cockpit_shows_the_same` | The game's `PowerArmorHUDCompass`, in the movie of the cockpit, 60 frames |
| `the_same_things_are_on_the_compass` | `HUDDataModel::UpdateCompassModel` as a whole, 4,800 frames: which markers, in which order, each number bit for bit |
| `directions_are_at_the_same_places` | 200,000 places on the compass, bit for bit, many of them just at the edge |
| `the_camera_sees_the_same` | 100,000 cameras and places, bit for bit, and whether a place is on the screen |
| `the_crosshair_is_as_wide` | 50,000 spreads, bit for bit |
| `arrows_show_the_same_hits` | 24,000 frames with a clock, hits and people who vanish |
| `the_same_explosives_are_near` | 6,000 frames: which ones, their order and angles, and what is asked about cars |
| `perception_reaches_as_far` | 2,000 sets of settings |
| `both_menus_look_through_the_scope` | The game's `ScopeMenu` and ours, 150 times from opening to closing, on two movies: everything they do to the game, and the frames of the movie |
| `the_menu_behaves_the_same`, `weapons_sound_the_same` | The constructor of the menu; all 64 sets of the six keywords |
| `ui_names::markers_say_the_same` | Now with random settings for the two distances, after `InitializeMarkerDistances` |

**Planted errors:** 44, one at a time. 40 were found at once. The other four got past at first, and each is found now: a distance of just 100 that is written, sixteen places instead of fifteen, a crosshair for somebody who rides, and an arrow that stays a millisecond longer. For them, the tests got two chosen series of steps, 250 places around the player, and times that are just over when a frame comes.

| Examples | Found by |
|---|---|
| A direction wraps the wrong way; something is not at the edge but beyond it | `directions_are_at_the_same_places` |
| A marker changes its place with another one; a picture stays; the whole compass is colored | `the_hud_does_the_same` and the one for the cockpit |
| Eleven places are looked at in a frame; hostility does not go on | `the_same_things_are_on_the_compass` |
| The camera looks the wrong way behind itself; the left edge is taken away only once | `the_camera_sees_the_same`, `the_crosshair_is_as_wide` |
| Explosives are not sorted; an old arrow stays beside the new one | `the_same_explosives_are_near`, `arrows_show_the_same_hits` |
| A fade that was given up counts; the camera does not go back | `both_menus_look_through_the_scope` |

**What the comparison found in the first version:** pictures of places stood on the wrong line, a direction more than half a turn to the left was some last bits beside the original's, and the decompiled source calls a keyword "enemy of a quest" that is the default object `QMLO`, "Quest Marker Location": such a target is shown as a place.

## Decisions

- **`Nearby` takes plain data and no trait.** All of it changes in other slices, and a test can write it down.
- **Equal distances keep their order.** The original sorts with a method that may swap two places or explosives that are equally far away. Nobody can rely on that.
- **How transparent an arrow for a hit should be is left out.** The original computes it, and its HUD never looks at it.
- **Fades have numbers.** The original has an object for each, which can outlive the menu.
- **The Vita is left out.** `SetIsVita` is still called, with `false`, as movies may wait for it.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A marker for a place of which nothing is known | Crashes in the movie | Has no picture. A target of a quest gets the marker of a quest | Nobody | None |
| A marker right at the camera | Floats at a place that was never set | Is not shown | Nobody | `the_camera_sees_the_same` |

Found and **not** fixed:

| What | Effect |
|---|---|
| The spread subtracts the left edge of the movie twice | On screens that are wider or narrower than the movie, the lines of the crosshair are a little beside where shots go |
| Once quests have 16 markers, no further target gets any | Somebody who follows many quests does not see all of them |
| One hostile place of a target | Those after it are hostile as well, but not those before |

## Ledger

98 rows: 73 `ported`, 23 `generated`, 2 `dropped`. That is all of slice 12, and three that 2-ui-hud left to it: `InitializeMarkerDistances`, `CacheWorldToScreenMatrix`, `WorldPtToScreenPt3`. Marked with one list, `cargo xtask mark -`, whose lines have this form:

```text
ported	f4_ui::hud::compass::Scale::place crates/f4-oracle/tests/hud_compass/places.rs::directions_are_at_the_same_places	0x140a21260
generated		0x140a1eb00 0x140a1ed80 …
dropped	nobody registers for events: the modes come with each call	0x140a30eb0 0x140a27690
```

**These are not my rows and stay open, although the code is there and tested:**

| Row | Takes over |
|---|---|
| `HUDDataModel::UpdateCompassModel` 0x140a51c40 | `compass::nearby::Nearby::update`, compared as a whole by `the_same_things_are_on_the_compass` |
| `NiCamera::WorldPtToScreenPt3` 0x141badb00, 0x141badab0 | `markers::View::place` |
| `NiCamera::WorldPtToScreenPt` 0x141bad780 | `markers::View::is_on_screen` |

`SendHUDMessage::OnPlayerSetWeaponState` 0x140ae2110 stays open too: it tells slice 13 to think again about the `Aim`.

## What was not tested

- No picture was compared, and nothing was drawn. **The glass on which the scope is drawn** (`Interface3D`, in the constructor of `ScopeMenu`) is for who draws menus onto models. The menu only says that its surface is the model `ScopeMenu`.
- The button bar of the scope's movie: ours takes it over, and the game's was left out of the comparison. Bars are compared in `scaleform`.
- Who steadies a weapon: that the original hears only of keys that go down or up is taken from how all menus hear of them.
- HUDFramework inside of a HUD. What it relies on is in the list in `2-ui-hud.md`, and holds.
- The HUD inside of our own `Stack`, and in Ruffle.

## Slices that should follow

1. `hud-rollover` (13), which knows `Aim` and `IsCrime`.
2. A function `recolor` for `Widget`, see above.
3. Joining `Nearby` with quests, map, detection and camera, in `2-wire` or after it.
