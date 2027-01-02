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

**Planted errors:** 72, one at a time. All that change something are found, by these tests:

| Found by | How many | For example |
|---|---:|---|
| `hud_messages` | 32 | Experience keeps the wrong beginning when more is added; news wait for no pause; the pivot of the sort goes to the other side; distances are not squared |
| Only `hud_frame` | 33 | The next message is forgotten too early; letters do not get smaller; the movie is told that experience is counted when it is not; a picture is never let go |
| Only a unit test | 2 | The sound of experience comes again one frame late; what is shown comes again in capitals |

Eight of these 67 were missed at first, so the tests got what was missing: what the HUD tells other parts of itself (whether objectives hide the experience, and long and wide subtitles) is compared in each frame, and there are four chosen series: messages that come again, subtitles that one does not see, and the same experience twice.

Five change nothing:

| Planted | Why nobody sees it |
|---|---|
| How long news stay is shortened one millisecond earlier, if nothing else waits any more | News never go before those in front of them. **Ours does not have it** |
| The pause before the end of a quest is not taken back while objectives are shown | It is set anew behind the last one. Ours does not do it |
| The Vault Boy still goes when the next animation comes | The next one only comes when he has gone. Ours does not do it |
| There is room for a message while the movie has not begun with the last one | The game's movie takes it in the same frame. A mod's may not, so ours asks, as the original does |
| There is room for objectives while they fade out | The pause between two news is longer. It is a setting, so ours asks |

**What the comparison found in the first version:** a failed quest came one frame too early; names of quests have to be in capitals, which the movie does if it is asked; and the last subtitle stays if its line went while others spoke.

## Decisions

- **All that is told is in one object, `Told`,** and not in twelve values that models and parts of the movie send each other. Each part says in plain fields whether it has room, and decides nothing.
- **Room is used up.** After a message or an objective is handed over, the next one waits until the movie says again that it has room. So nothing is lost while the HUD is closed.
- **`Told::update` gives a list of what to do**, as it cannot borrow the engine that it is part of.
- **Lines are sorted as in the original**, and not with the standard library. Two lines of who is shown now both come before each other, for which `sort_by` may panic, and for lines that are equal the order decides which one is read.
- **Made here although slice 10 has its rows:** `Gain` is the original's `XPChangeData`. Its two rows are left to `2-hud-meters`.

## How it joins with slices 10 and 12

Both were finished at the same time. They wait for values that are here:

| There | Here |
|---|---|
| `meters::Experience`, `Knows<Experience>` | `notifications.experience().shown()`, a `Fact<Counted>` with the same four fields |
| `meters::experience::ExperienceGain` | `Gain`, the same |
| `meters::WideSubtitles`, `compass::LongSubtitle` | `subtitles.is_wide()`, `is_long()` |
| `meters::Host::show_new_level(message)` | `corner.add(Note::new(message), …)` |

One of each pair should go: I suggest to use the types of `meters` here. `notifications.hides_experience()` has no reader there yet; find out whether the meter needs it. In `tests/hud_frame/{main,movie}.rs` all three tasks added parts, and the lists have to be joined in the order of `Place`.

## Rows for CHANGES.md

Changed:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The spelling of messages | All names and short texts that differ only in case get the spelling that came first | As they were sent | Who reads "stimpak" for "Stimpak" in the original | `the_same_text_rests_in_any_case` |
| The name of a thing that is too long for a message | Is cut after 259 bytes, also within a letter | Is cut before that letter | Nobody | `things_of_one_name_are_counted_together` |
| A negative `iQuestWaitTime` or `iObjectivesWaitTime` | News come after 49 days | At once | Nobody | None |
| The Vault Boy for a perk, when the movie says that another file than his has ended | Goes on | Goes | A movie of a mod that says so, if there is one | None |

Found and **not** fixed:

| What | Effect |
|---|---|
| News of a quest or place whose experience never comes, or is another one | All news wait for ever |
| Two quests or places in a row that give just the same experience at the same number of points, which needs 0 points or a script | After the first one all news wait for ever (`the_same_experience_twice_blocks_all_news`) |
| The last line goes because who said it was disabled | If a line of somebody else is shown, it stays until they are done |
| A subtitle is measured before its letters have their usual size again | After one that had small letters, a long one can have more lines than there is room for |
| `uDelayBeforePlayingXPSoundMS` of 0 | One never hears that experience is counted |
| Somebody says a second line while their first one is shown | The second one is only read if the first one was taken away in between |

## Ledger

129 rows: 103 `ported`, 13 `dropped` (they only register and unregister), and 13 `generated`. All of slice 11, and the 16 rows of `SendHUDMessage`, three of `HUDEvents` and one of `HUDTypes` that `2-ui-hud` and `names` left to it. 16 rows of `Order` have a new path. Marked with `cargo xtask mark -`, in lines such as:

```text
ported	f4_ui::hud::notifications::Notifications::show_end crates/f4-oracle/tests/hud_messages/main.rs::news_take_the_same_turns	0x140a65ea0 0x140a660f0
ported	f4_ui::hud::subtitles::Subtitles::update crates/f4-oracle/tests/hud_messages/subtitles.rs::the_same_subtitles_are_shown	0x1412b33e0 0x1412b3530
dropped	nobody registers for events: values are watched, and what happens is a list that the next stage reads	0x140a64d70 …
ported	f4_world::message::Message::from crates/f4-oracle/tests/hud_frame/orders.rs::others_send_the_same_orders	0x140ae1ff0 …
```

## What was not tested

- Nothing runs in the game yet: nobody keeps a `Told`.
- No picture was compared, and no mod's movie was run.
- When the original decides in its frame, and whether it does so while a menu stops the game. Only the order of its models was read.
- What the original does with its values when the HUD closes. Ours waits.
- Filling names into texts of quests, the sound of things, and whether the game is silent: these are for who sends.
- Two rows: getting and setting the two switches for subtitles, and that the original counts the same experience as news again.
- Threads. The original locks each list.

## The rules of the skill

Checked: `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `trait-`, `num-`, `coll-`, `closure-`, `test-`, `unsafe-`, `anti-`. Repaired: a comparison that answered `Option<bool>` is an `Ordering` now (`type-enum-states`), a comment that made up what an argument of the movie means, and conditions that never hold. Left aside: `num-float-compare` where a part of a level is compared with its end, as it is set to just that value; `test-proptest-properties` as far as it asks for shrinking, which is cut short as each series runs a movie.

## Slices that should follow

1. Whoever joins 10, 11 and 12: one type for each value, and a `HUD` with all parts.
2. The frame of the game: a `Told` in it, and quests, things, scripts, dialogue and radio that send to it.
3. Help messages (`loading`, 7), for `next_help`.
