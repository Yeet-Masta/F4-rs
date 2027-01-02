# 2-hud-messages: what the HUD tells (U5b)

Slice 11 (`hud-messages`) of `2-map-interface.md`. **No new dependency.** Begun at `claude/2-ui-hud` as the brief says, so that has to be merged first.

## Result

| Module of `f4_ui::hud` | What it does |
|---|---|
| `messages` | `Corner`: messages in the corner, which wait their turn and do not come twice. `Note`: one of them, also for things that come and go, and for radio stations. `MessageList`: its part of the movie |
| `notifications` | `Told`: **all that the HUD tells, in one object that lives as long as the game.** `Notifications`: quests, objectives and places, one after the other, with help between them. `parts`: the seven parts of the movie |
| `notifications::notice` | `Notice`: one piece of news, made from a quest, an objective or a place |
| `notifications::experience` | `Counter`: experience that is counted up, by itself or together with news |
| `notifications::perks` | `Perks`: the Vault Boy for perks, critical hits and persuasion, who does one thing at a time. `PerkBoy`: his part |
| `notifications::parts` | `QuestBoy`, `Objectives`, `Headlines`, `HelpText` |
| `subtitles` | `Subtitles`: whose line is shown, by importance and distance. `text::SubtitleText` makes letters smaller and the text wider until it fits |

**`Order` is a payload of its own now**, `f4_world::message::Payload::Hud`, in a commit of its own. `Message::from(order)` makes the message. So every part of the game can send one. A mode is a `Name` in it, as the list of modes belongs to the HUD, which ignores names that it does not know. `f4_ui::hud::message::set_mode` makes one from a `Mode`. `MeterKind` moved with it, and lost its made-up names.

## For other slices

**Who owns the game** keeps a `Told`, implements `notifications::Host`, and gives `notifications::parts()` to `hud::kind`. In each frame, before the HUD's own update:

1. `told.update(&Around { … }, next_help)`, which decides what is shown, in the order of the original: messages, Vault Boy, news. It gives a list of `Effect`s: sounds to play, and that the reminder about a new level may count down.
2. `told.subtitles.update(…)`.

What others do with it:

| Who | What |
|---|---|
| Quests (`2-quests`) | `notifications.add(Notice::quest_started(…), …)` and so on. Names are filled in already (`BGSQuestInstanceText`) |
| Whoever gives experience | `notifications.gain(…)`. **For a quest or a place the same `Gain` has to be in both**, with `comes_with_news`. Otherwise all news wait for ever, as in the original |
| Inventory | `corner.add(Note::item(…))`, and `Removals` if things are taken from several stacks. The caller knows when the game is silent (`ScopedInventoryChangeMessageContext`), and plays the sound of the thing |
| Scripts (`Debug.Notification`), radio, everybody else | `corner.add(Note::new(…))`, `Note::radio` |
| Dialogue | `subtitles.add` when somebody begins a line, `remove` when they are done. `Dialogue` says whether they belong to the player's dialogue |
| Menus of V.A.T.S. and dialogue | watch `perks.shown()`, show `CriticalHit`, `CriticalReady` or `Persuasion` themselves, and say so in `is_critical_shown` and `is_persuasion_shown`. If nobody does, it is over in the next frame |
| The workbench | `is_item_featured` |
| Help messages (slice 7) | the closure `next_help` of `Told::update`. It is only called while there is room, as its time goes by with each call |
| Meter of experience (slice 10) | watches `notifications.experience().shown()`, and asks `notifications.hides_experience()` |
| Compass, and meters beside subtitles (10, 12) | `subtitles.is_long()` and `is_wide()` |

What is not there yet comes in as plain data (`Around`, `Notice`, `Gain`, `Line`), and through these:

| Trait | For |
|---|---|
| `notifications::Host` | The `Told`, and playing the sound of a record |
| `subtitles::People` | Where somebody is, and their names |

**What would be better in files that are not mine:**

- `Widget::call` has no arguments. The movie says which file came to its end, and the original ignores it if that is not the one that is shown. Ours takes each call for the one that is shown.
- `Hud::recolor` paints every part with the color of the HUD. Subtitles have two colors of their own, so they take that away again in their next update, before anything is drawn. A `Widget::paint` with a default would be shorter.
- `Panel` does not say whether it has faded out. `is_gone` asks the movie for its transparency. That differs by one frame if a part begins to fade in during a frame of no length and is not wanted after it. Nobody can see that.

## Mods

All names that the movie is asked for are the original's: `MessageArray`, `HUDMessageItemData`, `Update`, `ShownCount`, `CanAddMessage`, `RemoveMessages`; `ObjectiveDataV`, `ObjectiveItemPoolV`, `HUDObjectiveItemData`, `ClearObjectives`, `CanShowXP`, `isShowingXP`; `UpdateType_tf`, `QuestName_tf`; `SetText` of help and of names of quests; `SWFLoad`, `SWFUnload`, `onLastFrame`; `SpeakerName_tf`, `SubtitleText_tf`, `VerticalAutoSize`. A part that a movie does not have is left out. The compass and the crosshair are not touched.

No mod was run: `F4_MOD` needs two functions in `f4_oracle::imports` that `2-ui-hud` names.

## Proof

All C1, profiles `exe` and `base`.

| Test | What is equal |
|---|---|
| `hud_frame`: `the_hud_does_the_same` | The game's own `HUDMenu` with 16 parts, 7 of them new, and its three models, beside ours, on two movies of the same file. News come between all that was there before |
| `hud_frame`: `news_come_at_the_same_times` | The same with mostly news, many at once: 20 series of up to 60 steps and up to 60 frames each, also with other settings. **In each frame** what is shown, what one hears, how often help is asked for, and how often the reminder counts. After each step, each thing in the movie |
| `hud_messages`: `news_take_the_same_turns` | The models alone, without a HUD: 1,500 series of up to 50 steps, with 40 sets of settings, modes, and the console |
| `hud_messages`: `experience_is_counted_the_same` | 1,500 series of gains for two levels: points, the part of the level bit for bit, when a level is reached, and the sound |
| `hud_messages`: `quests_and_places_send_the_same_news` | The seven senders, with what has no name |
| `hud_messages`: `changes_of_things_are_told_the_same` | The texts for things, also too long ones, and how things are counted together |
| `hud_messages`: `the_same_subtitles_are_shown` | `SubtitleManager`: 3,000 series of up to 40 steps with six people at any distance, who go, are disabled, are in the player's scene, have other names, and say several lines. After each step the name and the text |

Made up: quests, objectives, places and people are memory with the few values that are read, and the functions that are asked about them have stand-ins. Two things are left out of the comparison: the head beside help, for which the movie throws dice, and fading backwards, which a negative `fQuestFadePerSecond` would do.

