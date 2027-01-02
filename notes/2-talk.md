# 2-talk: people who talk (AI30)

Nothing new among the dependencies. `crates/f4-ai/src/lib.rs` has one new line, and nothing else that is shared was touched.

## Result

`f4_ai::conversation`. `Talks` is what is remembered of everybody who talks; its functions get a `Stage`: the records, the settings (`TalkSettings`), the frame (`Around`), and `People`, which is the rest of the game. What happens to somebody comes out as a `Deed`, in the order of the original.

| Module | What it does |
|---|---|
| `chatter.rs` | Who greets the player in passing, who says something to nobody in particular, last words, and words about a corpse |
| `partners.rs` | `can_chat`; who looks for somebody to chat with, whom they find, and when they try it again |
| `greeting.rs` | Somebody speaks to the player, or is spoken to: with the menu, without it, or later if they have to get up first. People whom a package sends |
| `with_player.rs` | The frame of somebody who talks with the player: when the player can go on or choose, impatience, walking away and coming back |
| `remarks.rs` | What people say about what the player does, and who starts back |
| `meeting.rs` | The package for two people who go to each other, near the player and far away |
| `parts.rs` | What follows from it that somebody joins a scene or leaves it |
| `steps.rs`, `steps/` | The steps `Say`, `ForceGreet`, `DialogueActivate` and `Dialogue` of packages: inputs, frames, saves |

The questions of the brief:

- **Who greets whom and when.** Who is within 150 game units of the player (or what the line says), has noticed them and sees them. Then it takes 20 seconds until the same person does it again, and nobody else speaks to the player for up to 5 seconds. A greeting of a quest only counts if the player has none for them from a quest with a higher priority. Otherwise it is a hello.
- **Chatter** waits a random time between two actor values. One person in a frame gets their turn, and then all keep quiet for 4 seconds.
- **Chats** need two free people within 900 game units (500 indoors) and the player within 3,000. They ask quests for a scene. Whom they chatted with is left alone for a while.
- **What was said** and when it may be said again is `dialogue::Memory` of `2-dialogue`. This module only asks for a line.
- **Who looks at whom**: `Face`, `LookAway`, `Glance` and `LookAt` go to `looking::attention`, by their reasons.
- **How a line is said** was there already: `talking::Speaker` (`2-scenes`) for voice, subtitle and gestures, `faces::lips` (`2-lips`) for the mouth. `Voice` is what this module has to know of a `Speaker`.
- **What interrupts it**: a greeting of the player, a forced talk, a fight, the menu that closes, the player who walks away, and leaving the scene. All of them end in `Deed::StopTalking`.

## What others have to give

| Trait or data | What | From |
|---|---|---|
| `People::person` | What is known of somebody now | actors |
| `People::answer`, `say`, `say_on` | `dialogue::Chooser` and `Speaker`. The random numbers of both have to be those of `People::random` | `2-dialogue`, `2-scenes` |
| `People::act` | Does a `Deed`. Each says which one it is | packages, looking, faces, `Speaker` |
| `People::has_noticed`, `sees` | `Detection::request` and lines of sight | `2-detect` |
| `Chats::request` | Asks quests for a scene between two people, and later calls `finish_request` with the answer | quests |
| `Menu`, `Scenes` | `f4_ui::menus::dialogue::Conversation` of `2-menu-people`. `AtMenu` are its fields `is_slow`, `until_shown`, `heeding`, `offers_choice` and `can_choose`, of which three are private today; `open` is `begin`, `end_talk` is `end` | `2-menu-people` |
| `Scenes::walk_away`, `offer_choice` | `Performance::player_walks_away`, and `BGSScene::DisplayPlayerSpeechChallenge`, which is not ported | `2-scenes` |
| `Scenes::join` | Calls `Talks::join_scene` and notes the scene. `People::set_scene` of `2-scenes` is the same, and `leave_scene` if it gets none | the frame |
| `Meetings`, `Walkers`, `Places` | Packages for two, ways, and areas | `2-ai-choose`, `2-made-packages`, `2-path-follow` |
| `Witnesses`, `Attended`, `Part`, `Leaving`, `Wanted` | Small facts | actors, scenes, packages |

`f4_gameplay::scenes::People::can_chat` is `Talks::can_chat(stage, who, other, false)`.

**In each frame:** `begin_frame`; for each person near the player `pass_search_time`, `pass_time_to_greeting`, `follow_intent`, `look_for_words` and `want_partner`; then once `let_one_chatter`, `let_one_search`, `pass_greeting_time` and `pauses().pass`. `go_on_with_player` is for the one in the menu. Nothing calls all this yet.

## Proof

`crates/f4-oracle/tests/conversation/`, run as `--test conversation`. Profiles `exe` and `plugins`. One test, `people_on_the_street_say_the_same`, 17 seconds in debug.

- **Made-up people, real lines** (C1). Seven people with random facts; the quests, topics, answers and conditions are the owner's. In each of 200 steps, everybody but the player has a turn of one of 12 kinds, the player does something, time passes, somebody joins or leaves a scene, and somebody talks with the player. Each turn calls the game's own function and ours.
- **Compared after each turn**: all that was asked and done, in order; the lines; which conditions were asked; the random numbers; what is remembered of all seven; both queues; the menu; results.
- **Saves**: the bytes of the steps and of a meeting, and both read them again.
- 200 streets by default. `F4_STREETS=2500` was run before the last additions (500,000 steps), and STREETS_LAST at the end.
- Another 12 tests in `f4-ai` are worked by hand.

**Planted errors:** 96 by chance from all lines of the shipped files: conditions and steps left out, `!` and limits turned, flags inverted. Tests found 89. Six of the seven others showed what the test did not reach: nobody was ever sent to the player, no important talk went on, and `follow_intent` had no test. Now all six are found. The seventh takes out a `return` for somebody who is gone, which changes nothing, as such people cannot chat. Another 60 in the files that changed since then were all found.

**Not tested**

- Nothing was seen or heard in the running game.
- The inputs of the steps (`with_player`, `with_somebody`, `SayOrders::new`): only what the steps do with them.
- Areas in the saves of a step, which `package_places.rs` compares. The way in the save of `DialogueActivate` is not read at all: people look for a new one.
- Somebody without a process, where the original does nothing or crashes.
- The function for a whole frame of an actor (`UpdateHigh`), of which `follow_intent`, `pass_search_time`, `pass_time_to_greeting` and `pass_greeting_time` are parts. I read those places, and tests work them by hand.

## Errors of the original that stay

| What | What it does |
|---|---|
| Tickets for greetings | Only some people were meant to look for a greeting in a frame, but nothing looks at the answer, so they have no effect |
| With whom one has chatted | Is forgotten after 120 seconds of *looks at others*, as the time is only taken off then |
| The pause for remarks about property | Nothing ever sets it |
| The player at the end of a talk | The time for which somebody minds them is meant to end, but is taken off from itself |
| `keep_meeting` | Adds a distance to a square of one |
| `DialogueActivate` to the player | Looks for a new way in each frame |

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Scenes that are templates of each other in a circle | Never ends | Ends after 64 | Mods with such scenes | `templates_in_a_circle_end` in `crates/f4-ai/src/conversation/tests.rs` |
| A meeting whose first one is gone | Reads at address 0 | The meeting ends | Nobody, the original crashes | none |

## Decisions

- **No `Speaker` in here**, although it belongs together: it is in `f4-gameplay`, above this crate. So `Voice` and `People` are between them.
- **The closest conversation** (`PlayerCharacter + 0x9f8`) is not kept: nothing asks for it but the function that finds it, and saves.
- **`Behavior::NO_CHATTER_IN_SCENE`** in `packages::rules::flags` has the wrong name: the bit says that somebody *may* chatter while the player is in a scene. The type is not mine, so I left it.
- **`Around::has_player_begun`** is a flag that looks like one of the camera. It is set when the player has spoken first, and cleared when they walk away.

## Slices that should follow

1. The frame: `People` for the actors of `f4-world`, with `Speaker`, `Attention`, `Errands` and `Detection`.
2. `BGSScene::DisplayPlayerSpeechChallenge`, and `Conversation` of `2-menu-people` behind `Scenes`.
3. Voices of the sound system: `VoiceSoundFunctionEx`, `PlayASound`, the effect of a helmet on a voice, pausing a voice.
4. Files for lips: asking for them, and waiting for them (`LoadLipFile`, `GetWaitingforLipFile`, `GetLipQueued`).
5. What the package `WaitForDialogue` is (`InitiateWaitForDialoguePackage`), for `2-made-packages`.

## Ledger

This branch marks 134 rows: 75 ported, 54 dropped, 5 generated. In the list, `P` is `crates/f4-oracle/tests/conversation/passing.rs::people_on_the_street_say_the_same`, `N`, `S` and `I` are the tests of `package_tree` and `package_inputs` that compare the same function for all steps, and the two names in backticks are tests in `crates/f4-ai/src/conversation/tests.rs`. Paths are in `f4_ai`.

Left `todo` on purpose, as they belong to others or are only partly here:

- Sounds and lips: `VoiceSoundFunctionEx`, `PlayASound`, `ApplyVoiceEffects`, pausing a voice, `LoadLipFile`, `SetFacesLipSynchResourceAndSoundHandle`, `ClearLipAnim` and the small functions around them, and the callbacks that say that a sound is there.
- Fields that `Speaker`, the sound system, gestures or fleeing need: the states of a voice, the delay of a sound, the talk timer, subtitles.
- `SetLastDialogueInput` (the menu), `InitiateWaitForDialoguePackage` (`2-made-packages`), and the names and types of the inputs of the four steps, which only the editor seems to ask for.

```text
ported | conversation::steps::TalkStep::go_on untested: calls the two that are compared, by how closely the game looks | 0x1406c82d0
ported | conversation::steps::TalkStep::go_on P | 0x1406c84b0 0x1406c86c0 0x1406c8960
ported | conversation::steps::saves::TalkStep::save P | 0x1406c8510
ported | conversation::steps::saves::TalkStep::load P | 0x1406c8640
ported | conversation::steps::orders::SeekTalk::with_somebody untested: the inputs that it reads are compared in package_inputs.rs | 0x1406c9580
ported | conversation::steps::orders::SeekTalk::with_player untested: the inputs that it reads are compared in package_inputs.rs | 0x1406e0e00
ported | conversation::steps::SeekTalk::go_on untested: begins the step again if need be, and calls what is compared | 0x1406c9800 0x1406e0f40
ported | conversation::steps::SeekTalk::go_on P | 0x1406c9e20 0x1406ca460 0x1406cadd0
ported | conversation::steps::SeekTalk::end P | 0x1406c9cb0
ported | conversation::steps::saves::SeekTalk::save P | 0x1406c9e80
ported | conversation::steps::saves::SeekTalk::load P | 0x1406ca0c0
ported | conversation::steps::SeekTalk P | 0x1406c9b00
ported | conversation::steps::SayStep::go_on P | 0x1406fdd00
ported | conversation::steps::saves::SayStep::save P | 0x1406fe260
ported | conversation::steps::saves::SayStep::load P | 0x1406fe2b0
ported | packages::tree::needs::needed N | 0x1406c9320 0x1406cb930 0x1406e19b0 0x1406feb40
ported | packages::tree::Progress::new N | 0x1406e0d30
ported | packages::tree::saves::Progress::fits S | 0x1406e0dd0
dropped | registers the class or its names for a factory; enums take their place | 0x1406c8330 0x1406c99d0 0x1406e1020 0x1406fe100
dropped | empty | 0x1406c84a0 0x1406c86b0 0x1406c9e10 0x1406fe250 0x1406fe2d0 0x140f52d10 0x140ee2860 0x140ee3bd0
dropped | places know where they are without being told after loading | 0x1406ca410
dropped | a field of steps::SeekTalk | 0x1406cb910
ported | conversation::greeting::Talks::talk_with_player P | 0x140d70ba0
ported | conversation::greeting::Talks::speak_as_sent P | 0x140d71160 0x140d711e0
ported | conversation::parts::Talks::join_scene P | 0x140d72f20
ported | conversation::greeting::Talks::speak_to_player P | 0x140d7e0e0
ported | conversation::greeting::Talks::rest_from_greeting P | 0x140d7e5d0
ported | conversation::partners::Talks::can_chat P | 0x140d888c0 0x140e399a0 0x140e39b30
ported | conversation::can_be_spoken_to P | 0x140d889d0
ported | conversation::with_player::Talks::go_on_with_player P | 0x140d91410
ported | conversation::meeting::Talks::arrange_meeting P | 0x140d94180
ported | conversation::meeting::Talks::end_meeting P | 0x140d946a0
ported | conversation::can_speak P | 0x140dbb370
ported | conversation::chatter::Tickets::renew P | 0x140e34ad0
ported | conversation::chatter::Tickets::take P | 0x140e634a0
ported | conversation::partners::Talks::begin_chat P | 0x140e39e10 0x140e61b60
ported | conversation::partners::Talks::let_one_search P | 0x140e39f20 0x140f067b0
ported | conversation::partners::Talks::want_partner P | 0x140f068b0
ported | conversation::partners::Talks::seekers P | 0x140f069c0
ported | conversation::partners::Talks::finish_request P | 0x140e67e10 0x140e6d270
ported | conversation::Talks::end `who_is_gone` | 0x140e39bb0
ported | conversation::Talks::come_near P | 0x140e690c0
ported | conversation::chatter::Talks::cry_out P | 0x140e3a750
ported | conversation::chatter::Talks::look_for_words P | 0x140e4ac30 0x140e626f0
ported | conversation::chatter::Talks::let_one_chatter P | 0x140f064f0
ported | conversation::chatter::Talks::chatterers P | 0x140f066d0 0x140f06780
ported | conversation::Talks::move_away `who_is_gone` | 0x140f06760 0x140f069a0
ported | conversation::chatter::Talks::mourn P | 0x140e5c830
ported | conversation::greeting::can_approach_player P | 0x140e3c770
ported | conversation::greeting::is_player_free P | 0x140ea6a00
ported | conversation::greeting::Talks::forget_greeting P | 0x140ea6970
ported | conversation::greeting::Talks::pass_greeting_time `five_seconds` | 0x140ea6990
ported | conversation::meeting::Talks::go_to_meeting P | 0x140e5a200
ported | conversation::meeting::Talks::go_to_meeting_unseen P | 0x140e833e0
ported | conversation::meeting::Talks::keep_meeting P | 0x140e83100
ported | conversation::meeting::Meeting P | 0x140f52930
ported | conversation::meeting::Meeting::save P | 0x140f52b00
ported | conversation::meeting::Meeting::load P | 0x140f52c80
ported | conversation::remarks::Talks::react P | 0x140f11a30
ported | conversation::remarks::can_remark P | 0x140f13f20
dropped | a field of conversation::Talk, Near or Talks | 0x140df35f0 0x140e39910 0x140e39c40 0x140e39cd0 0x140e39d10 0x140e3a7b0 0x140e3b290 0x140e3ce70 0x140e3ce90 0x140e3ceb0 0x140e3ced0 0x140e3d180 0x140e3d1a0 0x140e398c0 0x140e398e0 0x140e48680 0x140e486c0 0x140e49fc0 0x140e49fe0 0x140eb2e80 0x140e37830 0x140e3b250 0x140e3b270
dropped | a field of meeting::Meeting | 0x140f52ef0 0x140f52fe0 0x140f53000
dropped | a field of f4_ai::conversation::Person | 0x140d72f00 0x140e6c740 0x140e6c7d0
dropped | a meeting is a plain value, so nothing has to be freed or copied | 0x140f52aa0 0x140f52af0
dropped | std's VecDeque and Vec have it | 0x140f1a1a0 0x140f1b4c0 0x140f1b910
dropped | finds the talk that is the nearest to the player, which nothing ever asks for | 0x140e9a510
dropped | a field of with_player::Voice or conversation::Person, which Speaker of f4_gameplay::talking has | 0x140e3ab10 0x140e3b300
ported | packages::inputs::saves::Value::type_name I | 0x1406c9350 0x1406cb950
dropped | the kind of a procedure is an enum, so nothing has to say it | 0x1406e19d0 0x1406feb30
dropped | empty | 0x140f0e650
generated |  | 0x1406cb7b0 0x142a589c0 0x142a58f10 0x142a5bef0 0x142a5f7c0
```
