# 2-dialogue: who says what, and how scenes go

No new dependency. `f4-gameplay` now uses `f4-core` and `f4-formats`, and the tests use `f4-gameplay`, `f4-world` and `slotmap`, all of which were in the workspace. No shared type is changed.

## What is there

**`f4_gameplay::dialogue`**

- `Topics`: all topics by quest and occasion, and their answers in groups.
- `Memory`: what was said: once, in this round, in a group, and when, for answers that wait for hours. Also what the player heard, and rumors.
- `Chooser`: picks an answer for a topic (`answer`), or for an occasion from all quests that run or from the only one that somebody talks about (`answer_on`).
- `Line`: an answer while it is said: its responses (also those of another answer), what scripts are told, which scene starts, how long it lasts, when its subtitle has to be there, and when the player can interrupt it.
- `VoiceFile`: where the sound of a response is.

**`f4_gameplay::scenes`**

- `Plan`: a scene with the actors, phases and actions that it takes from its template.
- `Performance`: the scene while it goes on: phases with their conditions, actions, timers, scripts that it waits for, other scenes that follow, pauses and ends, repeating, and the player walking away.
- `Speaks` and `Choice`: what the player can say, what is answered, and rumors that can be told again.

**What others have to do** comes out as `Effect`, `Progress` and `Event`. What is asked of others is in two traits:

| Trait | Asks |
|---|---|
| `Circumstances` | Is a condition true; does a quest run; who is the player; did the player speak to somebody |
| `Cast` | Who is there, or in another scene, or out of reach; can all begin; begin, go on and end with talking, packages and radio, and leave packages; is there still a fight or a talk with the player; how far is the player from a scene; greet the player; can a scene end at once |

The face, sound and idles of a response are fields of `f4_forms::answer::Response`, which `Line::response` gives.

## Proof

`crates/f4-oracle/tests/talking.rs`, with the profiles `exe` and `plugins`. The game reads the owner's records and links them with its own functions. Both sides get the same dice, calendar and answers to conditions. Every test also compares which conditions were asked in which order, and how many dice were thrown.

| Test | Compared |
|---|---|
| `the_same_answers_are_given` | All 46,427 topics, each asked seven times, with hours or days in between, and with lines that nobody says to their end. Also what both remember |
| `the_same_answers_are_found_on_occasions` | 615 occasions, each 250 times with other quests, speakers and hours |
| `the_same_answers_are_given_with_other_flags`, `the_same_answers_are_found_with_other_flags`, `the_same_lines_are_chosen_with_other_flags` | The same with flags that the test changes in the records which both sides read, and with topics without a branch: the owner's plugins have no refusals, hardly any rumors in scenes, and no such topics |
| `the_same_lines_are_chosen_in_scenes` | Choices of the player and their replies in one of four scenes, and in all that ask quests. `F4_ALL_SCENES` takes all scenes |
| `lines_bring_about_the_same` | 26,005 answers: scripts, stages, scenes, and the names of 30,199 sound files |
| `scenes_go_on_in_the_same_way` | All scenes but 71, each twice, the second time with other flags, for up to 70 frames with disturbances. Calls to actors, events, phases and pauses |

All eight take 32 seconds or less in debug, run as three processes side by side, and 10 seconds in release. With `F4_ALL_SCENES`, 92,286 lines in 1,869 scenes are the same, and 99,199 with other flags.

16 tests of this in `f4-gameplay` work without the game, with values worked out by hand.

75 errors were planted, one at a time. All are found: 74 by the tests against the game, and one by a test without it (`responses_can_be_those_of_an_answer_further_on`).

## Decisions

- **Three arguments of the original are not there**: the topic before, the list of what is said in a conversation, and whether it is one. No caller in the C++ gives anything but 0 for them.
- **Answers "refused because of disposition" are not there.** The original can give back the last of these, but the field for it is only ever set to 0 in the C++ that was read.
- **Topics of a quest are in the order of the plugins.** For the player's topics, the original goes through the branches of a quest in the order of a hash table, which depends on addresses in memory. No difference was seen in the owner's plugins.
- **Which topics need a branch** is a list of 17 occasions, as the original drops topics of these kinds without one.
- **Whether a scene can begin is the cast's answer** (`CanActorsRunScene`), as it takes actors out of other scenes. So is everything about looking at each other, turning and cameras.
- **Scripts must always answer**: `Performance::scripts_are_over` has to be called for each event, also if there is no script.
- `Memory` and `Performance` have private fields. Whoever reads them from saves needs a way in.

## What planting errors found

The stand-ins for packages were wrong at first, and the port was wrong in the same way, so that the test passed. An action with packages is complete when they end, but stays active: the game asks it in each frame, can let it begin again, and lets actors go only when the phase is over. At first 15 errors were missed, and the tests with other flags were written for them. One of them was in that place, and the machine code of `EndAction`, `UpdateAction` and `CleanUpActionActor` showed why. The stand-ins for talking, choices, replies and radio were then checked in the same way.

## Where the C++ is not what the machine code does

- `BGSSceneActionNPCResponseDialogue::GetCurrentTopicInfo` asks for rumors if there is no label. The C++ calls the number 2 a scene there.
- `GetOnlyStartSceneActionActiveInPhase` compares the **last** phases of actions, not the first ones.
- The folder of a voice file is that of the plugin with the **other** answer, if an answer uses the responses of one.
- The field that `SetAllSaidTrackingData` calls shared info is the global for the time.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Answers that have the responses of each other in a circle | Never ends | Takes those of the last one before the circle closes | Mods with such answers | `answers_in_a_circle_have_no_end` in `crates/f4-gameplay/src/dialogue/tests.rs` |
| Groups of answers that are in each other | Never ends | Notes each one once | Mods with such groups | `groups_in_a_circle_have_no_end` in `crates/f4-gameplay/src/dialogue/tests.rs` |
| Scenes that are templates of each other in a circle | Never ends | Takes each one once | Mods with such scenes | `templates_give_phases_for_walking_away` in `crates/f4-gameplay/src/scenes/tests.rs` |
| An answer in a group of another topic | Reads behind the end of a list | Is never said | Mods with such answers | `groups_of_other_topics_are_left_out` in `crates/f4-gameplay/src/dialogue/tests.rs` |

Found and kept, as what people say is "feel" and the owner was not asked:

- **Answers that wait for more than about two days wait for ever**, and others often wait too long. The time is added to the hour at which something was said, and the result is compared with the hour of the day. `answers_wait_for_hours` and `answers_with_many_days_wait_for_ever` show it.
- When all in a group was said, it is repeated without asking its conditions again.
- A scene that repeats while it is ending only lets its first action go on.
- If the player walks away in the frame in which a phase ends, the scripts of the next phase run instead of its own.
- An inherited timer has no number, so its scripts can count for another action.

## Not done

- **What actors do in an action**: talking itself (`ProcessGreet`), turning, looking, packages, radio. `StartAction`, `UpdateAction` and `EndAction` of these kinds are still `todo`.
- **Speech challenges**: the chance, success, and that they can be tried again after a day.
- **The name of the player that Codsworth says** (`Misc\PA.DAT`). `Line::begins_with_name` tells when it is needed.
- **Scenes that begin on their own between two people** (`SetSceneRandomDialoguePack`), with their timers.
- `TESTopicInfo::StartScene` takes the speaker out of the old scene. `Effect::StartScene` and `Performance::go_to` are there, and what connects them is not.
- Saving and loading of both.
- Records of Fallout 4 have no list of further topics, as older games did. A conversation goes on through scenes.

## Not tested against the game

- **How long a line lasts, and what happens when in it** (`VoiceSettings::length`, `Line::advance`, `is_interruptible`): read from the C++ of `Actor::SpeakSoundFunction`, `UpdateVoiceTimer` and `UpdateInDialogue`, which need a whole actor. Only tested by hand. Their rows are still `todo`.
- **What is said again and again** (`IS_LOOPING`): the 71 scenes that have it were left out, because the stand-ins replace the function that waits. The order of its dice was read in the machine code.
- The path of a voice file around its name.
- `Speaks::alone`, which says what an action without the player is about. Which answer comes of it was compared, as it takes the same way as the others.
- Nothing was compared with the running game.

## Slices that should follow

1. Talking itself: `AIProcess::ProcessGreet`, `Actor::UpdateVoiceTimer` and `SpeakSoundFunction`, which connect `Line` with sound and faces.
2. `Cast` for real actors: `CanActorsRunScene`, `AddorRemoveSceneOnActors`, and the actions for speech, packages and the player's choices.
3. Speech challenges.
4. `MenuTopicManager`: the menu and camera for talking.
5. Saves of scenes, lines and what was said.

## Ledger

68 rows with one call of `cargo xtask mark -`, where `T` is `crates/f4-oracle/tests/talking`:

```text
ported | f4_gameplay::dialogue::chooser::Chooser::answer_in T/choices.rs::the_same_answers_are_given | 0x14061a820
ported | f4_gameplay::dialogue::chooser::Chooser::choose T/choices.rs::the_same_answers_are_given | 0x14061b080
ported | f4_gameplay::dialogue::chooser::Chooser::can_say T/choices.rs::the_same_answers_are_given | 0x140623150
ported | f4_gameplay::dialogue::chooser::Chooser::answer T/lines.rs::the_same_lines_are_chosen_in_scenes | 0x14061a7a0
ported | f4_gameplay::dialogue::chooser::Chooser::collect_of_topic T/choices.rs::the_same_answers_are_found_on_occasions | 0x14061a940
ported | f4_gameplay::dialogue::chooser::Chooser::collect T/choices.rs::the_same_answers_are_found_on_occasions | 0x14061ba30
ported | f4_gameplay::dialogue::chooser::Chooser::collect_of_quest T/choices.rs::the_same_answers_are_found_on_occasions | 0x1405ddba0 0x1405dd970 0x1407fc410
ported | f4_gameplay::dialogue::chooser::Chooser::answer_on T/choices.rs::the_same_answers_are_found_on_occasions | 0x1407fa8e0
ported | f4_gameplay::dialogue::chooser::Chooser::pick T/choices.rs::the_same_answers_are_found_on_occasions | 0x1407fd040
ported | f4_gameplay::dialogue::topics::Topics::new T/choices.rs::the_same_answers_are_given | 0x14061c3f0 0x14061d1d0
ported | f4_gameplay::dialogue::topics::quest_of T/choices.rs::the_same_answers_are_found_on_occasions | 0x1405df8a0 0x1405dfe60
ported | f4_gameplay::dialogue::memory::Memory::finish T/choices.rs::the_same_answers_are_given | 0x140623580 0x140621040 0x140eb7f80
ported | f4_gameplay::dialogue::memory::Memory::is_resting T/choices.rs::the_same_answers_are_given | 0x140eb81b0
ported | f4_gameplay::dialogue::memory::Memory::wake T/choices.rs::the_same_answers_are_given | 0x140eb82a0
ported | f4_gameplay::dialogue::memory::Memory::forget_topic T/choices.rs::the_same_answers_are_given | 0x1406197a0 0x140623660
ported | f4_gameplay::dialogue::memory::Memory::is_said_in_group T/choices.rs::the_same_answers_are_given | 0x140620f20
ported | f4_gameplay::dialogue::memory::Memory::forget_group T/choices.rs::the_same_answers_are_found_on_occasions | 0x140621210
ported | f4_gameplay::dialogue::memory::Memory::add_rumor T/choices.rs::the_same_answers_are_found_on_occasions | 0x140eb89a0
ported | f4_gameplay::dialogue::memory::Memory::is_rumor T/choices.rs::the_same_answers_are_found_on_occasions | 0x140eb8a30
ported | f4_gameplay::dialogue::memory::Memory::forget_rumors T/lines.rs::the_same_lines_are_chosen_in_scenes | 0x140eb8a10
ported | f4_gameplay::dialogue::line::Line::results T/lines.rs::lines_bring_about_the_same | 0x140623250
ported | f4_gameplay::dialogue::line::Line::scene T/lines.rs::lines_bring_about_the_same | 0x1406234f0
ported | f4_gameplay::dialogue::line::Line::responses T/lines.rs::lines_bring_about_the_same | 0x140623df0
ported | f4_gameplay::dialogue::line::VoiceFile::new T/lines.rs::lines_bring_about_the_same | 0x1406124f0
ported | f4_gameplay::scenes::speaks::Speaks::answer T/lines.rs::the_same_lines_are_chosen_in_scenes | 0x1402c6170 0x1402c3880
ported | f4_gameplay::scenes::plan::Plan::inherit T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058ca40 0x1405917f0 0x140597760
ported | f4_gameplay::scenes::plan::is_in_phase T/scenes.rs::scenes_go_on_in_the_same_way | 0x140597910
ported | f4_gameplay::scenes::performance::Performance::prepare T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058ce60
ported | f4_gameplay::scenes::performance::Performance::play T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058d1b0
ported | f4_gameplay::scenes::performance::Performance::end T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058da70
ported | f4_gameplay::scenes::performance::Performance::start_phase T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059f440
ported | f4_gameplay::scenes::performance::Performance::end_phase T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059f600
ported | f4_gameplay::scenes::performance::Performance::ask_end_scripts T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059f060
ported | f4_gameplay::scenes::performance::Performance::update_actions T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058fac0
ported | f4_gameplay::scenes::performance::Performance::update_action T/scenes.rs::scenes_go_on_in_the_same_way | 0x140590500
ported | f4_gameplay::scenes::performance::Performance::stop_actions T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058fb70 0x140590810 0x1405978f0 0x14059d3b0
ported | f4_gameplay::scenes::performance::Performance::restart_actions T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058fa10
ported | f4_gameplay::scenes::performance::Performance::start_others T/scenes.rs::scenes_go_on_in_the_same_way | 0x1402c8af0 0x1402c8d10
ported | f4_gameplay::scenes::performance::next_scene T/scenes.rs::scenes_go_on_in_the_same_way | 0x1402c89e0
ported | f4_gameplay::scenes::performance::Performance::is_near T/scenes.rs::scenes_go_on_in_the_same_way | 0x1402c98e0 0x1402c9910 0x14058cb60
ported | f4_gameplay::scenes::performance::Performance::is_alone T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058f240
ported | f4_gameplay::scenes::performance::Performance::start_action T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059d200
ported | f4_gameplay::scenes::performance::Performance::go_on_with_action T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059d380
ported | f4_gameplay::scenes::performance::Performance::end_action T/scenes.rs::scenes_go_on_in_the_same_way | 0x14059d240 0x140597950
ported | f4_gameplay::scenes::performance::Performance::player_walks_away T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058ed90 0x14058ee80
ported | f4_gameplay::scenes::performance::Performance::reaction T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058c6c0
ported | f4_gameplay::scenes::performance::Performance::calm T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058d8f0
ported | f4_gameplay::scenes::performance::Performance::go_to T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058efa0
ported | f4_gameplay::scenes::performance::Performance::start_in T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058ef40
ported | f4_gameplay::scenes::plan::Plan::is_optional T/scenes.rs::scenes_go_on_in_the_same_way | 0x14058c7a0
```
