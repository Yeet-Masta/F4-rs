# 2-pipboy-person: status, perks and SPECIAL in the Pip-Boy (U6b)

Slice 18 of `2-map-interface.md`. No new package. **Needs `2-ui-items`** (pull request 125), which is merged into this branch: damage and resistance by kind are its `items::figures`, and the player's judgment is its `items::Judge`.

## What is there

| Module of `f4_ui::pipboy` | What it does |
|---|---|
| `person` | `Person`: what the Pip-Boy has to know of the player. `News`: what is different since the last frame. `Care`: what the page does in the game |
| `person::info` | `Info` fills `PlayerInfo`, `InfoPage` shows it: health, action points, load, caps, level, date, health that comes back, damage, resistance in all and for each place of the figure |
| `person::stats` | `Stats` and `StatsPage`: limbs, medicine, effects, and the buttons for stimpaks, RadAway and the sounds of perks |
| `person::effects` | `LastingEffect`, and the list of effects by what they come from, with strength, time and name |
| `person::ailments` | `Ailments`: the flags of the figure. `radiation_share`, for meters |
| `person::strength` | `strength`: how strong an effect is for the player after perks, difficulty and resistances, as all menus show it |
| `person::figure` | Which places of the figure armor covers, and which share each gets |
| `person::special` | `Special` and `SpecialPage`: the seven attributes |
| `perks` | `Perks` and `PerksPage`: all perks that players can have with their ranks, and the list of those that the player has |
| `status` | `Status`: `IsDataUnavailable` |

**Most of the original's status is for the phone.** Besides `IsDataUnavailable`, its 14 entries (dead, in dialogue, in V.A.T.S., the color, games on holotapes and so on) are read by `PipboyStatusData::IsReadOnly` and the app alone, and `IsReadOnly` only by commands of the app. That was looked up in all code of the executable. They are left out.

## What others have to give

| What | Who |
|---|---|
| `Person`, on top of `Judge` | Whoever has the whole game. Names of actor values, things and perks are links to forms |
| `Person::news` | The same: from `f4_ai::values::Consequence`, inventories, `f4_gameplay::progress::News`, magic and quests. Each variant says what it is for |
| `Judge::effect` | Should call `person::strength::strength`. `Changed` says what it needs of perks, difficulty and resistances |
| `Person::ranks` | `f4_gameplay::progress::Chain`, as the test does |
| `Person::health_gain` | `UIUtils::GetPlayerHPGain` and `GetEffectHPGain`, which the meter in the HUD needs too. Not ported yet |
| `Person::icon`, `magic_icon` | `PipboyInventoryData::GetItemIconID`, of the slice for things (19) |
| `LastingEffect::label` | `PipboyInventoryData::GetAbbrev`, the same slice |
| `Care` | Taking medicine, and the sound of a perk |

The parts are `InfoPage`, `StatsPage`, `SpecialPage` and `PerksPage`, and the sources `Info`, `Stats`, `Special`, `Perks` and `Status`. Nothing makes the lists of them for `menu::kind` and `Pipboy::begin_game` yet, as the groups of 19 to 21 are missing.

`Ailments`, `LastingEffect::is_listed`, `is_shown` and `radiation_share` are for the HUD as well, which shows the same.

