# 2-quests: quests while the game runs (G6)

No new dependency. Shared types are not changed. Outside the paths of the brief there is only the line for `quests` in `crates/f4-gameplay/src/lib.rs`.

The test is a folder, `crates/f4-oracle/tests/quests/`, and not one file. It runs with `--test quests`.

## What is there

`f4_gameplay::quests::Quests` has the state of all quests. The records stay as they are.

- **Begin and end.** `start_all` for those that begin with the game, `start` and `start_now` for scripts, `tell` for something that happened, `stop`. `update`, once in each frame, does what waits. Quests begin with their first stages, wait for the scripts of these, and end with their last ones.
- **Stages.** `set_stage` looks at the conditions of each entry. An entry can write into the journal, finish or fail the quest, and lead to the next one. `reset` and `complete_quest` are there for scripts.
- **Objectives.** `set_objective`, with those of which it is enough to do one. The journal keeps the order in which they are shown, entries, and where markers lead (`Journal`).
- **Texts** with `<Alias=…>`, `<Alias.Name=…>`, `<Global=…>` and `<Relationship.…=…>`. Each time that a quest begins has names and values of its own, as the journal still shows the old ones. The tags are taken apart by `f4_world::tags`.
- **Aliases** of all kinds: always the same, by conditions, closest to something, from another quest, from a place, from an event, linked to something, only one of their kind, and made for it. Aliases for one, for several and for a place, those that fill others, reserved ones, and those that follow an alias of another quest later too. Scripts can change them.
- **What an alias gives**: factions, spells, items, names, and that somebody thinks again about what to do.
- **The story**: which quests begin with an event, with its tree of nodes, lists in any order or in turn, how many at once, and after how many hours again. The 38 kinds of events with what each tells.

### How the rest of the game meets it

Nothing calls it yet. Two boundaries are for whoever does:

- **`Request`**: what quests want to happen, in the order of the original: load references, run the script of an entry, tell the player, give experience, keep a reference in memory. Scripts of entries and scenes run elsewhere; `entry_done` and `loaded` say that they are done.
- **The trait `World`**: what quests ask. Each question goes to a part that other tasks build:

| Questions | Who can answer them |
|---|---|
| `holds` | conditions: `f4-ai` has the rules, and functions are still missing |
| `days_passed`, `date` | the calendar, which comes with time and weather |
| `global` | the values of variables in the running game |
| `status`, `search`, `loaded_person`, `links`, `linked_to`, `distance_squared` | `f4-world`, and lists of what is loaded (`2-cells`) |
| `place_of`, `places`, `has_keyword`, `place_around`, `is_cleared`, `marker`, `special_references`, `unloaded_people` | `2-places` |
| `create`, `discard` | making references, with leveled lists from `1-drops` |
| `is_talked_about` | `2-dialogue` |
| `named_form`, `text_of`, `name_now`, `name_from` | `f4-world` (`2-extra-data`) |
| `relationship` | `2-ai-crime` |

## Proof

The profiles are `exe`, `pdb` and `plugins`. The tests read the owner's plugins with the game's own `Load` and `InitItem`, and the port with `f4-forms`. Behind them comes a made-up plugin (`made_up.rs`) with 60 quests and 12 lists of the story, as few quests of the owner have objectives of which one is enough, variables in texts, or lists that take turns. What quests ask is answered from one table for both, and what they want is written down and compared.

| Test | What it compares |
|---|---|
| `aliases_stand_for_the_same` | 1,737 quests with aliases, each in 12 made-up worlds: whether the quest can begin, what each alias stands for, and that both threw the dice equally often. Filled 9,344 times, and 11,500 times not |
| `quests_live_the_same_lives` | 4,000 random steps with all quests: events, begin, stop, stages, objectives, aliases, variables, texts, time. After each step: all requests in their order, the whole journal, which quests go on, the dice, and the flags, stages, objectives, aliases, markers and texts of the quest. Every 500 steps those of all quests |
| `every_quest_can_begin_and_end` | Without the game's functions: all 1,905 quests of the owner begin in a world that has what they look for, come to all of their stages, and end. Nobody keeps a role |
| `events_are_those_of_the_game` | The 38 kinds of events with their members against the game's list |

All four together take about 20 s in debug. `F4_QUEST_STEPS` and `F4_QUEST_SEED` change how long and which lives. 17 seeds with up to 16,000 steps passed.

In the crate, 18 tests need nothing.

**Planted errors:** 38 different ones, one at a time. 36 were found, 33 by the tests against the game and three by those in the crate. Most were planted before the last changes of the test and not again after them. Several were missed at first. That is why there are made-up quests, steps that are mostly about the story, and some of the plain tests. The two that no test finds:

- A variable of the quest that its texts do not know yet is added to them. Only a save from an older version of a plugin can lead there.
- In a list in any order, a quest that was refused is not tried again for the same event when the list starts over. It has had its turn by then anyway, unless it ran before.

### What the comparison found in the port

Each was wrong at first and is right now: conditions of a quest know the event that it began with; whom an alias from a place may stand for; in which order the closest place is looked for; the order in which aliases are emptied; large numbers in texts (the processor gives the lowest number there is, `as` the highest); what is kept in memory if an alias changes while the quest is still loading; that nothing can be made at the player; and who of several gets what an alias has if others fill it.

### What the test does without

Scenes, lines, saving and the screen are replaced, and so is what loads references. Names come from the table. In `quests_live_the_same_lives` nobody is missing and unloaded, and quests that share something made for them do not begin at once: there the game loses somebody, see below.

## Decisions

- **All quests in one value**, with references, places and people by `FormId`: quests look for who is not loaded, for whom there is no key of `References`.
- **Requests instead of calls.** So quests need no scripts, menus or sounds, and the order of what they do can be compared.
- **The search for quests is not cut in the middle of an event.** The original stops when the time of a frame is over and goes on in the next one, with a cache of conditions for that. Here `update` asks between two events whether there is time. The flag `REPEATS_CONDITIONS` is only for that cache.
- **What changes while a quest is being loaded** is kept and let go of by what the aliases stand for, not by who got something from them. `Request::Load` stands for all that a quest begins with, `Keep` only for what is added later.
- **Limits are fields**: `JournalLimits::most_objectives` is `iMaxQuestObjectives`.

## Found in the original and kept

These are as in the game, and may be worth a repair of their own:

- After how many hours a quest of the story can begin again: the original divides what the quest says by 24 twice, so that a day is an hour. What the list says for all is right.
- If the place closest to something is used already, the one that is farthest is tried next, as the last of the list takes its place.
- An alias that looks for something linked to another one takes the last that it drew, also if the quest uses it already.
- If other aliases fill an alias for several, only the first reference gets what this alias gives: packages, factions, spells, items. Those that a script adds later do get it.
- A failed quest counts as finished too.
- Something can be put into the player's place in the record of an alias, but nothing is made there.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Two quests have an alias for somebody who is not loaded, or for something that is only made when the first one is loaded, and one of them ends or is loaded first | The other alias loses them: both share one stand-in, which the first quest destroys | The other alias keeps them | Quests that take over an alias of another quest while that one begins | None: the test keeps such quests apart, see `Groups::share_what_is_made` in `crates/f4-oracle/tests/quests/lives.rs` |
| A script changes an alias while its quest is being loaded, and something is to be made for it, or there for another alias | It is made where the alias is when all is loaded, or not at all if the alias is empty by then. Another alias that it was added to has something that never comes into the world | It is made where the alias was when the quest began | Scripts that change an alias within a moment after the quest began | None: the test leaves such aliases alone while a quest is loaded |
| An alias for several gets something that is made for another alias | It begins with an entry for nobody, and the thing stands at the end. Nobody gets what the alias gives | It stands where it was added | Mods. No quest of the owner has this | None: the made-up quests leave it out |
| Many quests can begin with one event | The search stops when the time for the frame is over, and goes on in the next one | The search for one event is done at once | Nobody, if it is fast | None |

## Ledger

`cargo xtask mark -` with 168 `ported`, 59 `generated` and 85 `dropped` functions in `shared-tesforms`, `shared-radiant-story`, `shared-events` and one in `game-ai`. They can be read from the ledger: all rows that this pull request changes. These are rows of slices 19 and 20 of `notes/2-map-forms.md`, and of the story.

The `generated` ones are containers, start-up code and factories that the maps had left. Of all such rows in these files, 54 were read, chosen at random, before the maps came into `main`. That showed that helpers of lambdas with more than 25 bytes can have work of others in them, such as freeing topics. So those stay `todo`.

Six functions are `ported` with `untested:` and the reason in the ledger.

## Not done or not tested

- **Saving and loading** of quests, events and the story (`SaveGame`, `LoadGame`, `Revert`). `2-save-people` reads what a save says about them.
- **Topics and scenes** of quests, and loading them when a quest begins (`LoadAllChildData`, `AddTopic`, `HandleGoDormant`): `2-dialogue`.
- **Ways for markers** (`QuestPathingRequest`, `DeferredBuildPathToTarget`) and the cases in which a marker shows the way to a door.
- `SwapAliasedRefs`, which the workshop uses; `BeginShutDownQuest`; linked references from aliases (`ExtraAliasInstanceArray`); that somebody is reset when a role begins; and transmitters of radio quests.
- `journal_text` and `objective_text` against the game, which reads these texts from the plugin again. Their two halves are tested: which entry it is, and the words in place of tags.
- Names of forms and dates come from the table, so how the game makes them is not compared here.
- Speed: nothing was measured.

## Slices that should follow

1. Somebody who answers `World` and does the requests, now that `2-places` and `2-cells` are in `main`, and with the functions of conditions.
2. Quests in saves: state to and from what `2-save-people` reads.
3. Functions of `Quest` and aliases for scripts (`BGSTESQuestBindings`, `BGSBGSRefAliasBindings` and others): nearly all have a method here.
4. Scenes and topics on top of `running` and `priority`: `2-dialogue`.
5. Markers: the way to a target.
