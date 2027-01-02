# 2-hud-whole: the HUD as a whole (U5)

Joins `2-ui-hud`, `2-hud-meters`, `2-hud-messages` and `2-hud-compass`. **No new dependency.** Begun at `claude/2-train14`, which is not in `main` yet and has to be merged first.

## Result

| Module of `f4_ui::hud` | What it does |
|---|---|
| `facts` | `Facts`: **every value that a part of the HUD asks for**, in one struct that lives as long as the game that is played. `Facts::update` finds most of them out once in each frame, in the order of `HUDDataModel::UpdateHUDModels` |
| `facts::Senses` | What `update` asks the rest of the game: 11 questions, and the two small traits about people (`meters::target::People`, `subtitles::People`). `Present` has all that is a plain number or a yes |
| `facts::Host` | What the game has to do for the HUD: give its `Facts`, and eight functions more. **All nine older `Host`s and all 22 `Knows` are implemented for every `facts::Host`**, so nobody writes them by hand |
| `facts::Settings` | All settings, and `Facts::visit_settings` to load every number at once |
| `hud::parts`, `hud::add_to` | All 28 parts that are there; the HUD and the compass of the cockpit as menus |
| `healing` | `coming_health`: `UIUtils::GetPlayerHPGain` with `GetEffectHPGain` |

**One type for each value:**

| Was there twice | Is now |
|---|---|
| `meters::WideSubtitles`, `compass::LongSubtitle`, two `bool`s in `Subtitles` | `subtitles::WideSubtitle` and `LongSubtitle`, facts of `Subtitles` that its part of the movie changes |
| `ammo::CrosshairMode`, `crosshair::Aim` | `Aim`. The original's number 0 is gone, as nothing sends it |
| `meters::Experience`, `ExperienceGain` | `notifications::Counted`, `Gain` |
| `power_armor::Worn`, `meters::Amount` | `meter::Amount` |
| Radiation and sources in `Gauges` | Filled from `Exposure` |
| The message about a new level (`show_new_level`) | Goes into the corner by itself |
| `LowBattery` | The cockpit tells it, and the warning reads it |
| Whether one sees the cockpit: three ways to ask | `hud::Host::sees_cockpit`, as the train has it |

**What the frame lacked:** `Widget::recolor` for parts that have several colors, and `Panel::set_covered` for what needs the place of a part. Also asked for: `Widget::set_modes`, the arguments of `Widget::call`, and `Panel::has_gone`.

## What `2-wire` calls

Once:

```rust
hud::add_to(&mut menus);
facts.visit_settings(&mut |source, name, value| ...); // and the texts of `facts.settings`, by the names beside them
```

In each frame in which a game is loaded, also while it is paused:

```rust
// 1. After the controls were read: what the player looks at (`2-hud-rollover`).
// 2. What the HUD shows. `Around` borrows everything but the facts.
let deeds = facts.update(&mut Around { engine, player, .. });
// 3. Sounds, the box about the difficulty, the reminder of a level.
for deed in deeds { ... }
// 4. Menus: messages, then movies.
stack.process(..); stack.advance(..);
```

- The engine of the menus implements `facts::Host`, and `buttons::Host::colors` is `&self.facts.colors`. Without a loaded game, as in the main menu, call only `facts.saving.update(now)`.
- **Call `update` before the HUD opens.** The crosshair keeps the size of the screen from that moment, as in the original.
- **Another game begins** with new `Facts` and a HUD that is opened again, as its parts count news.
- What happens in between: `Facts::hit`, `change_effect`, `note`, `notice`, `say`, `told.notifications.gain`, `told.perks.add`, and the facts that others tell, below. Orders to the HUD stay messages.

## Who has what

"Nobody" means that no function in the workspace gives it yet. Functions were looked up, and none was joined.

| `Senses` and `Present` | Who has it | What is missing |
|---|---|---|
| `Vitals`: health, action points, fatigue, with their damage | `f4_ai::values`: `ActorValues::now`, `change_of` (`Layer` of damage) | The values of the player in the engine |
| `Vitals::coming_health` | `healing::coming_health`, from `f4_gameplay::magic::active::ActiveEffects` (`elapsed`) and `pipboy::person::strength::strength` | The same. `Person::health_gain` of the Pip-Boy wants it too |
| `Vitals::critical`, critical hits that are saved up | Nobody | V.A.T.S. (slice 30) |
| `Vitals::level` | `f4_gameplay::progress` | |
| `radiation`, `condition` | `pipboy::person::ailments::Ailments::of`, whose two numbers are the bits of `Limbs` and `Face` | The player as a `Person` |
| `Suit` | `Inventory` counts batteries | Battery and pieces of the power armor that is worn: nobody |
| `Stance`, `Camera::heading`, `is_first_person` | `f4_gameplay::camera::Camera::heading`, `view` | |
| `Camera::lens` | `f4_gameplay::camera::field_of_view::FieldOfView::of_world` | |
| `Camera::view` | `f4_render::camera` makes the matrix for the picture | The matrix of the last frame in the form of `markers::View` |
| `Camera::north` | Nobody | The direction of north in a cell inside: `TESObjectCELL::GetNorthRotation` |
| `Screen` | The window, and `Stage::visible_frame` of the HUD's movie | |
| `spread` | `f4_ai::combat::aim::spread::Spread::radii`, `radius` | The player's weapon |
| `is_mounted`, `sees_pipboy`, `is_in_dialogue`, `shows_waiting`, `is_console_open`, `is_loading` | `Stack` knows open menus | Mounts, dialogue |
| `has_battle_music` | `f4_ai::combat::controller::music` says when it should play | What plays now: nobody |
| `is_counter_paused`, and `Deed::Tick` | The mixer of `2-mixer` | |
| `source`, `change_effect` | `ActiveEffects`, `ActiveEffect::strength`, `is_active` | Its news as `radiation::Change` |
| `charges` | `f4_gameplay::projectile::Projectiles` (`charge`, `timer`) | |
| `cars`, `seconds_left` | Nobody | Destructible objects |
| `position_of`, `target::People::exists`, `subtitles::People::presence` | `f4_world::References` | |
| `target::People::person` | `f4_gameplay::conditions::people` asks the same questions | One who answers for everybody |
| Names in `subtitles::People` | Forms; `f4_gameplay::quests::text` | The name that one reads: `GetDisplayFullName` |
| `held_weapon`, `throwables` | `f4_gameplay::inventory::Inventory::held`, `count`; `ammo::Throwables::first` | What is equipped |
| `next_help` | Nobody | Help messages (slice 7) |
| `shown_effects` | `pipboy::person::effects::LastingEffect::is_listed`, `is_shown`, `icon`; `effects::full_duration` | The player as a `Person` |
| `surroundings`: quests | `f4_gameplay::quests::journal::Journal::targets` | Doors on the way |
| `surroundings`: places | `References::extra.map_markers` | One list that keeps its order |
| `surroundings`: enemies | `f4_ai::detection` | Who notices whom near the player. Keep them within `Showing::reach_for_enemies` |

| What others tell | Who | Is there |
|---|---|---|
| `aim`, `crime` | `2-hud-rollover`, whose `Finder` has both | Finished, see below |
| `targets.look` | The same: what one looks at, if it is somebody | `Finder::in_reach` has the key |
| `targets.vats`, `targets.planned`, `costs`, `perks.is_critical_shown` | V.A.T.S. (30) | Nobody |
| `targets.aim`, `weapon`, `reloaded`, `released`, `tired`, `light` | What the player does | Nobody |
| `stealth` | `f4_ai::detection` | The word and the percent: nobody |
| `hit` | `f4_ai::combat`, with `markers::View::is_on_screen` | The `Blow`: nobody |
| `gain`, `notice` | `f4_gameplay::progress::News`, `f4_gameplay::quests` | Not joined |
| `say` | `f4_gameplay::talking`, `dialogue` | Not joined |
| `saving`, `difficulty` | `f4_save` | Not joined |

**The place for the prompt and the small list** of `2-hud-rollover`: `Widget::recolor` is the same as in that branch. Take it in and then:

1. `hud::parts`: `(Place::Rollover, ..)` and `(Place::QuickContainer, ..)`.
2. `Facts`: `finder: Finder` in place of `aim` and `crime`, `keeper: Keeper`, and `remapped: Fact<Remapped>`. `facts::host` gets a line in `knows!` for `Prompt`, `Contents` and `Remapped`, and `icons` becomes a function of `facts::Host`.
3. `Finder::look` and `Keeper::look` come after the controls and before `Facts::update`, as `HUDDataModel::PerformInputProcessing` does.

## Proof

All C1, profiles `exe` and `base`.

| Test | What is equal |
|---|---|
| `hud_frame::the_hud_does_the_same` | **The game's `HUDMenu` and ours with all 28 parts** on two movies of the same file, with the game's three models for news beside `Told`. 25 chosen series and 16 by chance, and 180 more in release after the last difference was found. A long subtitle, experience and a new level go from part to part by themselves on both sides |
| `hud_frame::a_meter_can_do_all_the_same` | The meter that has all that a meter can have, as no part uses its sounds |
| `hud_frame::the_same_is_found_out_first` | The order of `UpdateHUDModels`, by what each model asks. Messages, perks and the condition ask nothing, so their place was only read |
| `hud_frame::each_part_of_the_hud_gets_its_value` | That each answer arrives in its fact. Without the game, so it says nothing about the original |
| `hud_meters::as_much_health_comes_back` | `GetPlayerHPGain` with `GetEffectHPGain`, 5,000 lists of effects, bit for bit |

The movie test compares before the first frame now as well. That was not possible as long as parts put their colors right in an update.

**What the whole cast found**, which the three casts had not:

- The compass has to ask for a long subtitle when the mode changes, and not only in its update.
- The compass took the modes for whether one sees the cockpit. The original also looks at the player. The stand-in of the old test had made the same mistake, and is gone.
- The low sound for action points is heard also while a wide subtitle covers the meter.

**Mods:** FallUI's HUD runs the same with all parts: the chosen series, and 60 by chance. `f4_oracle::imports` needs `_ftime64` and `GetTimeZoneInformation` for it, as `2-ui-hud` says. Both were there for that run only. One more thing was: FallUI draws the name of a quest anew when a script sets `text`, which the game's own player does not notice if the program sets it. So in ours the name of no quest, a space, is drawn anew once. Nobody can see that. HUDFramework cannot run, as its compiled script is missing.

**Planted errors:** 44, one at a time. 42 are found. Twelve had got past at first. For ten of them the tests got series that look at the movies every five frames while news fade, a subtitle that really is wide, a change of modes right after it, effects in new colors, and players who would have less than no health without their wounds. The other two were conditions that could never matter, in `Panel::has_gone` and about the files of the Vault Boy, and both are gone.

## What a frame costs

Release, on the cloud's machine, mean of 2,000 frames, in the game's own player:

| | Nothing to show | Eight markers, hurt, a weapon, a subtitle, the camera turns |
|---|---:|---:|
| `Facts::update` with a made-up world | 1.4 µs | 1.9 µs |
| `Hud::update` | 19 µs | 55 µs |
| of it inside of the movie | 16 µs in 36 calls | 46 µs in 121 calls |
| The movie's own frame | 35 µs | 36 µs |
| The game's `UpdateHUD` | 12 µs | 26 µs |

So five sixths of our part is the movie. We ask for members by their names, and the game keeps handles. Nothing was made faster, as all of it is a thousandth of a frame. **What it costs in Ruffle was not measured**: `f4-flash` has no `Movie` in this branch.

## Decisions

- **Two traits and not one.** While `Facts` are updated, nobody else can have them, so what is asked then cannot be a function of who owns them.
- **The fields of `Facts` are public.** Each is a value of its own, and the test tells them one by one.
- **What the player is like is copied once in a frame** into `Present`. An order that refreshes the meters shows the values from the beginning of the frame, where the original asks again.
- **The counter for radiation gives back what one hears**, in place of a trait.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Orders to the HUD that show meters | Ask for actor values again | Show those from the beginning of the frame | Nobody | None |

The row of `2-hud-messages` about a movie that says that another file than the Vault Boy's has ended can go: ours compares the name now.

## Ledger

Four rows are new: `GetEffectHPGain` 0x1412c1530, `GetPlayerHPGain` 0x1412c1680, `UpdateHUDModels` 0x140a51b60, `UpdateCompassModel` 0x140a51c40. 71 have another path or test, as casts and types were joined. Marked with one list, `cargo xtask mark -`, with lines such as:

```text
ported	f4_ui::hud::facts::Facts::update crates/f4-oracle/tests/hud_frame/whole.rs::the_same_is_found_out_first	0x140a51b60
ported	f4_ui::hud::meters::make_room crates/f4-oracle/tests/hud_frame/movie.rs::the_hud_does_the_same	0x140a03710 0x140a34c30 0x140a81980
```

Still open of this file: the constructor of `HUDDataModel`, a new game, and the two rows about reading the controls, which come with the prompt and the running game.

## What was not tested

- **Nothing runs in the game.** `Facts::update` was never fed by a real world, and no engine implements `Senses`.
- The HUD inside of our own `Stack`, and in Ruffle.
- `Facts::update` was not compared with the game's models as a whole. Each model is, in the tests of the three slices.
- The cockpit as a part of the whole HUD: its numbers have a test of their own, and `gauges` of `facts::host` was only read.
- No picture was compared, and nothing was drawn or heard.

## Slices that should follow

1. `2-hud-rollover` into `Facts`, as above. It is small.
2. `Senses` for the engine, beginning with what is there: camera, actor values, effects, projectiles, quests.
3. `pipboy::items::card` has `effect_gain`, which is `Healing::share` without the time that went by. It should use that.
