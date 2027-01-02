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

- **Made-up people, real lines** (C1). Seven people with random facts; the quests, topics, answers and conditions are the owner's. In each of 200 steps, everybody has a turn of one of 12 kinds, the player does something, time passes, somebody joins or leaves a scene, and somebody talks with the player. Each turn calls the game's own function and ours.
- **Compared after each turn**: all that was asked and done, in order; the lines; which conditions were asked; the random numbers; what is remembered of all seven; both queues; the menu; results.
- **Saves**: the bytes of the steps and of a meeting, and both read them again.
- 200 streets by default. `F4_STREETS=2500` was run before the last additions (500,000 steps), and STREETS_LAST at the end.
- Another 8 tests in `f4-ai` are worked by hand.

PLANTED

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
- **The closest conversation** (`PlayerCharacter + 0x9f8`) is not kept. Only saves have it, and `f4_save` keeps what it read.
- **`Behavior::NO_CHATTER_IN_SCENE`** in `packages::rules::flags` has the wrong name: the bit says that somebody *may* chatter while the player is in a scene. The type is not mine, so I left it.
- **`Around::has_player_begun`** is a flag that looks like one of the camera. It is set when the player has spoken first, and cleared when they walk away.

## Slices that should follow

1. The frame: `People` for the actors of `f4-world`, with `Speaker`, `Attention`, `Errands` and `Detection`.
2. `BGSScene::DisplayPlayerSpeechChallenge`, and `Conversation` of `2-menu-people` behind `Scenes`.
3. Voices of the sound system: `VoiceSoundFunctionEx`, `PlayASound`, the effect of a helmet on a voice, pausing a voice.
4. Files for lips: asking for them, and waiting for them (`LoadLipFile`, `GetWaitingforLipFile`, `GetLipQueued`).
5. What the package `WaitForDialogue` is (`InitiateWaitForDialoguePackage`), for `2-made-packages`.

