# 2-scenes: people who talk, and take part in scenes

No new dependency, and no shared type is changed. `Cast`, the trait of `2-dialogue`, asks for more than before (see below).

## What is there

| File in `crates/f4-gameplay/src` | What |
|---|---|
| `talking.rs`, `talking/speaker.rs` | `Speaker`: somebody's voice. How long a response lasts, what happens when in it, what waits to be said, who can interrupt it |
| `scenes/company.rs` | `Company`: the `Cast` of the running game. Who leaves one scene for another, who can take part, who is asked to wait |
| `scenes/people.rs` | `People`: what scenes ask of the rest of the game, and `Person`, `Direction` and `MenuCue` as data |
| `scenes/speech.rs`, `choice.rs`, `reply.rs`, `packages.rs`, `on_air.rs` | The actions: lines, the player's choices, answers to them, packages, radio |
| `scenes/change.rs` | A line begins another scene, or is over |
| `scenes/small_talk.rs` | Talks between two people that begin on their own, one at a time |
| `scenes/persuading.rs` | `Persuading`: the chance, what came of it, and the day until some lines can be tried again |
| `scenes/saved.rs`, `dialogue/memory.rs` | What a save has of scenes, small talk, results and lines |

All four parts of the brief are there. The 71 scenes that `2-dialogue` left out of its comparison are in the new one.

**How it is used.** In each frame, `Performance::prepare` and `play` get a `Director` whose cast is a `Company`. Around it, each actor's `Speaker::update` runs. What comes out of a `Speaker` are `Cue`s: `FinishInScene` belongs to `Company::finish_speech`, `Effect::StartScene` to `Company::begin_scene`, `Persuaded` to `Persuading::take_reward`.

## What others have to give

| Trait or data | What | From |
|---|---|---|
| `Performer` | Sounds, lips, faces, gestures, subtitles | `2-mixer`, `2-lips`, `2-ai-faces`, menus |
| `Body`, `Around` | What is known of a speaker and of the game in a frame | the frame |
| `People::person` | What is known of somebody: seat, fighting, the line that they have, … | actors |
| `People::progress`, `follow`, `can_follow` | Packages: whether one is followed, done, interrupted or lost | `2-ai-package-data` |
| `People::send` | An action on the radio. `OnAir::play` connects it with `Broadcast` of `2-radio` | the frame |
| `People::menu`, `tell_menu`, `turn_camera` | The menu for talking and its camera | menus, `2-camera` |
| `People::can_chat` | Whether two people may have a small talk now | not built, see below |
| `People::set_scene` | Notes the scene of somebody. Who leaves one also stops what they say and look at, which is `Actor::SetCurrentScene` | actors |

`Cast` of `2-dialogue` changed: it gets the plan where it only got a number, `end` says whether an action is really over, and there are questions for what the player does. Its test (`--test talking`) was adapted to that, and some parts of `talking/stage.rs` are public now, as both tests use them. All of it still passes. That test did not mark small talks in the game's scenes, which made no difference before; now it does.

## Proof (C1)

`crates/f4-oracle/tests/talking_people/`, run as `--test talking_people`. Profiles `exe`, `plugins`.

| Test | Compared |
|---|---|
| `lines_last_as_long` | 3,000 speakers with 150 frames each: orders, stops, sounds that are late, missing or paused, broken lips, loading saves. The same cues in the same order, and the same times bit for bit. Also who can interrupt a line, 325,000 times |
| `people_do_the_same_in_scenes` | The owner's scenes, each as it is and with other flags, with the game's own actors, for 80 frames of 0.016, 0.5 or 3 seconds. People die, fight, sit, walk off or get stuck; the player chooses, lines end, other scenes take people away, small talks meet. After each frame: what people and the menu are told, in order; who is in which scene; events; dice; what was persuaded; and the bytes of a save. Now and then both sides load that save and go on |
| `the_same_lines_are_remembered` | The owner's lines that can persuade somebody: results, the day until they can be tried again, forgetting, and what a save has of it |
| `small_talk_is_saved_in_the_same_way` | The bytes of a save |

`people_do_the_same_in_scenes` plays one scene in five, as all would take more than a minute. `F4_FROM=0` to `4` are the five parts, `F4_ALL_SCENES` plays all, and `F4_LIVES` is another made-up world. All five parts passed in the worlds 0, 2, 3 and 5.

**35 planted errors**, one at a time. 33 were found at once. One was missed: a chance that is higher by one in a hundred, for which there is now a test without the game (`a_chance_of_nothing_never_works_and_a_full_one_always_does`). One is only found in another made-up world (`F4_LIVES=2 F4_FROM=4`): the next scene that was found is not forgotten when the actor is gone. Nothing but a save shows that.

## Where the C++ misleads

- `QActionCanEnd` is the flag that lets a phase end *before* the action does.
- A scene that is started again by its own action looks for the next scene afresh each time. `StartAction` forgets the last one through `EndAction`, which the C++ does not show.
- The save calls bit 30 of a line "marked" in `f4_save::form::LineChanges`, as nobody knew. It is *heard by the player*. The name could be changed there.

## Decisions

- **Scenes are kept by their form in a `HashMap`**, and the one that has its turn is taken out of it. Nothing that one can see depends on its order.
- **What a save has of persuading is sorted by the numbers of the lines.** The original writes them in the order of a hash table of addresses, which differs each time.

## Rows for CHANGES.md

Kept as in the original, although they look like mistakes:

| What | Who could notice |
|---|---|
| A line that is said by order tells its end to scripts twice if it is interrupted | Scripts on lines of packages |
| Scripts are told that a line begins with each of its responses, not once | Scripts on lines with more than one response |
| A small talk that a line begins again is an ordinary scene from then on, and no longer waits its time | Nobody, most likely |
| For a thing, a scene asks whether it can go on without *somebody who is not there*, and not without the thing | Scenes with talking activators |
| When a package is done, the *first* active package action of the actor ends, which can be another one | Scenes with overlapping packages |
| After it was forgotten, a scene still goes to the phase that was about to come, and a choice keeps whether the player was told of a challenge | Scenes that a line begins again |
| A line can be tried again after a day by the strange rules of `Memory::wake`, so it can take longer | Players with repeatable challenges |
| A scene whose next scene is itself begins with the right phase, but a save then has phase 0 | Nobody |

Changed:

| What | The original | Here | Test |
|---|---|---|---|
| Talking in a scene by somebody who does nothing at all (no process) | Reads at address 0 | The action is over | none, as the original crashes |

## Left out, as it belongs to others

- `ComputeCanInitiateDialogueWithNPC` and `ComputeCanRespondToDialogueFromNPC`: who of two people may chat. `People::can_chat` asks for it.
- `BGSScene::ForceSceneStart`, which scripts call, and the scripts' callbacks when a save is loaded (`InitLoadGame` of four actions).
- The rest of `Actor::UpdateInDialogue`: the menu, and the player walking off from it. Only who can interrupt a line is here.
- The camera of a scene, its field of view, and how near its middle is (`People::distance_to_middle`).
- The player's name before a line, orders to people who are far away, companions who are told what to do, and the voices of things (`TESObjectREFR::VoiceSoundFunction`).
- When lines rest, and since when challenges can be tried again, is in what a save has of the *player*. `Memory` and `Persuading` do not give that out yet.
- The extra data that the original gives to a reference when it joins a scene.

## Not tested

- Nothing was heard or seen in the running game, and nothing calls `Company` yet.
- `OnAir::play` only connects two parts that are each tested.
- Somebody without a process, as the original cannot be asked.
- Effects of a line on scenes are applied after the scene's turn in the tests. Within one frame, the original can do that in between.

## Slices that should follow

1. The frame: `Speaker` and `Company` for each actor in `f4-game`, with `People` for the actors of `f4-world`.
2. `can_chat` and the search for people who chat (`CheckForGreetingIdleChatter`, `RandomDialogueFunctor`).
3. The menu for talking: `MenuCue` and the rest of `UpdateInDialogue`.
4. Scripts: `Scene.ForceStart`, `Start`, `Stop`, `SayCustom`, and the callbacks after loading.
5. The player's two maps of lines in `f4_save`'s player.

## Ledger

This branch marks 131 rows: 90 ported, 41 dropped. In the list, `V` is `voices.rs::lines_last_as_long`, `P` is `acting.rs::people_do_the_same_in_scenes` and `R` is `remembered.rs::the_same_lines_are_remembered`, all in `crates/f4-oracle/tests/talking_people/`. Paths are in `f4_gameplay`. Four rows are those that `notes/2-radio.md` left for the main agent.

Left `todo` on purpose: `Actor::SetCurrentScene` and `Actor::UpdateInDialogue`, of which only a part is here; reading records, destructors and callbacks for scripts.

```text
ported | talking::speaker::Speaker::is_talking V | 0x140d73d50
ported | talking::speaker::Speaker::percent_done V | 0x140d7a4e0
ported | talking::speaker::Speaker::speak V | 0x140d92090 0x140e495d0
ported | talking::speaker::Speaker::take_step V | 0x140d92c60
ported | talking::speaker::Speaker::move_with V | 0x140d93cd0
ported | talking::speaker::Speaker::stop V | 0x140da8ed0
ported | talking::speaker::Speaker::fade V | 0x140da9400
ported | talking::speaker::Speaker::let_time_pass V | 0x140da9af0
dropped | a field of talking::Speaker, Performer or Body | 0x140deb7c0 0x140df0260 0x140e2b7b0 0x140e2b7d0 0x140e35f60 0x140e35f80 0x140e35fb0 0x140e35fd0 0x140e368f0 0x140e390b0 0x140e390d0 0x140e390f0 0x140e39110 0x140e39130 0x140e39150 0x140e39950 0x140e39980 0x140e3ab30 0x140e3aba0 0x140e3b320 0x140e3c200 0x140e3c250
ported | talking::speaker::Speaker::say V | 0x140e2aaa0 0x140e51c30
ported | talking::speaker::Speaker::say_waiting V | 0x140e3a4d0
ported | talking::speaker::Speaker::finish_line V | 0x140e3a690
ported | talking::speaker::Speaker::say_soon V | 0x140e3a7d0
ported | talking::speaker::Speaker::say_what_waits V | 0x140e3a9c0
ported | talking::speaker::Speaker::skip_rest V | 0x140e3ab70
ported | talking::speaker::Speaker::perform V | 0x140e51fc0
ported | talking::speaker::Speaker::play_sound V | 0x140e63220
ported | scenes::persuading::Persuading::set_result R | 0x140eb8600 0x140621d50
ported | scenes::persuading::Persuading::wake R | 0x140eb86d0
dropped | a field of scenes::Persuading | 0x140eb8c00 0x140eb8c20
ported | talking::speaker::Speaker::start_voice V | 0x140f6f980
ported | dialogue::line::Line::go_on V | 0x140ca0bd0
ported | dialogue::line::Line::has_next V | 0x140ca0c00
ported | dialogue::line::Line::response V | 0x140ca0c20
ported | dialogue::line::Line::is_last V | 0x140ca0e00
ported | scenes::speech::Company::turns_body P | 0x1402c12d0 0x140598b30
ported | scenes::speech::Company::choose_head_target P | 0x1402c1420 0x14059a060
dropped | the kind of an action is an enum, so nothing has to say it, or say that it does nothing | 0x1402c2060 0x1402c2600 0x1402c2ae0 0x1402c4660 0x1402c72f0 0x1402c89d0 0x1402c8d30 0x140597790 0x1405977a0 0x1405977b0 0x1405978e0 0x140597940 0x140597980 0x140597990 0x140598b10 0x14059bc40 0x14059d1f0
ported | scenes::plan::Plan P | 0x1402c21f0
ported | scenes::performance::Performance::note_listener P | 0x1402c2610
ported | scenes::reply::Company::start_reply P | 0x1402c2af0
ported | scenes::reply::Company::end_reply P | 0x1402c2fd0
ported | scenes::reply::Company::update_reply P | 0x1402c31a0
ported | scenes::performance::Performance::forget_actions P | 0x1402c36e0 0x1402c5dc0 0x1402c7cb0 0x1402c8e90 0x1405978d0 0x14059a2f0 0x14059c2b0 0x14059d550 0x14059f880
ported | scenes::reply::Company::reply_topic P | 0x1402c3790
ported | scenes::choice::Company::wait_for_choice P | 0x1402c4550
ported | scenes::choice::Performance::choose P | 0x1402c4670 0x14058f910
ported | scenes::choice::Company::start_choice P | 0x1402c4690
ported | scenes::choice::Company::end_choice P | 0x1402c4d80
ported | scenes::choice::Company::update_choice P | 0x1402c4f80
ported | radio::broadcast::Broadcast::start radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way | 0x1402c7300
ported | radio::broadcast::Broadcast::end radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way | 0x1402c76a0
ported | radio::broadcast::Broadcast::update radio/broadcasts.rs::programs_of_the_owner_go_on_in_the_same_way | 0x1402c77e0
ported | scenes::company::Company::can_miss P | 0x14058c9e0
ported | scenes::company::Company::can_join P | 0x14058d540 0x140590990
ported | scenes::performance::Performance::disturb P | 0x14058d890
ported | scenes::small_talk::Company::prepare_small_talk P | 0x14058e050
ported | scenes::performance::Performance::restart_actor P | 0x14058e330
ported | scenes::change::Company::finish_speech P | 0x14058e450 0x14058fde0
ported | scenes::performance::Performance::note_talk P | 0x14058e5b0
ported | scenes::saved::Performance::load P | 0x14058e930 0x14059a1b0 0x14059c1d0
ported | scenes::performance::Performance::forget P | 0x14058ec40
ported | radio::broadcast::Broadcast::play_part untested: read in the machine code, and the test does the same by hand | 0x14058f140 0x140591120
ported | scenes::company::Company::number_of P | 0x14058f5e0
ported | scenes::company::Company::gather P | 0x14058fca0 0x140590080
ported | scenes::performance::Performance::start_others_early P | 0x1405930b0
ported | scenes::speech::Company::start_speech P | 0x140598c10
ported | scenes::speech::Company::end_speech P | 0x1405994c0
ported | scenes::speech::Company::update_speech P | 0x1405997e0
ported | scenes::packages::Company::start_packages P | 0x14059bd40 0x14059c370 0x14059c430
ported | scenes::packages::Company::has_packages_for P | 0x14059bf50
ported | scenes::packages::Company::update_packages P | 0x14059bf80
ported | scenes::packages::Company::leave_packages P | 0x14059c0e0
ported | scenes::persuading::Persuading::result_of_topic R | 0x14061aa60
ported | scenes::persuading::Persuading::forget_scene R | 0x14061aaf0
ported | dialogue::memory::Memory::forget_heard R | 0x1406213c0
ported | f4_forms::answer::Answer R | 0x140621a60
ported | scenes::persuading::Persuading::result R | 0x140621cb0
ported | scenes::change::Company::begin_scene P | 0x140623680
ported | dialogue::memory::Memory::load R | 0x140623ca0 0x140623d00
```
