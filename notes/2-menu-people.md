# 2-menu-people: menus for talking and trade (U16, U24)

No new dependency. Everything is in `f4_ui::menus::{dialogue, barter}`, tests in `crates/f4-oracle/tests/menu_people/`. Nothing calls it yet: who joins it to people, scenes and inventories comes later.

## Result

1. **`BarterMenu`** is the game's half of the menu for trade. It shows the lists of both, with the caps and the weight, puts things into a basket and takes them out again, asks before a deal, lets the player invest, and answers what the movie calls.
2. **`Basket`** is what would change hands: how many of which stack, what the player owes, and the entries at the top of each list. `Basket::deeds` is the deal as a plain list: buy, sell, pay, receive. Investing is a fifth deed.
3. **`DialogueMenu`** shows the four answers in the colors for how hard they are, changes what keys mean while the player looks at who talks, turns the camera at the edges of the screen, and shows that the player has persuaded somebody.
4. **`Conversation`** decides in each frame with whom the player talks, when the menu opens and closes, when one can choose, what a choice does, and who is interrupted. It gives a list of cues (`Cue`), such as "the player is in this scene now" or "this person fades out".

The container menu lends its lists, sorting, item cards and the way it is registered.

## What others have to give

| Trait or type | What is missing behind it |
|---|---|
| `barter::Host::look` with `View` | Things of the player and of the offer, each with its price. `price` also has to work for the other direction of a deal, as the card of something in the basket shows that one. `f4_core::formulas::trade` has the formula, and `is_stolen`, `will_trade` and `is_tagged` ask people, factions and settlements |
| `barter::Host::renew_offer` | The offer: the chest of the merchant's faction, what they carry, and what lies in the shop, as copies. Who has each stack in truth is asked when a `Deed::Buy` is performed |
| `barter::Host::perform` | The deeds themselves, with sounds for quests and scripts (`OnItemAdded`, the perk for investing) |
| `dialogue::Host` | The texts of the answers. `f4_core::formulas::persuasion` says how hard they are |
| `dialogue::Talk` and `Cue` | People, their processes and scenes: `f4_ai::conversation` and `MenuCue` of the scenes |
| `DialogueMenu::colored`, and the same for brackets and the background of the caps in the menu for trade | The renderer. Those of the menu for trade are not made yet |

## Proof

The game's own menus and ours run side by side, each in its own movie of the same file (`BarterMenu.swf`, `DialogueMenu.swf` from `Fallout4 - Interface.ba2`) in the game's player. After each step the test compares all that one sees in both movies (places, sizes, colors, texts, frames), and all calls into the rest of the game with their values.

| Test | What it compares | Default | Also run |
|---|---|---|---|
| `barter::trade_goes_the_same` | Visits with 25 random steps each: things in and out of the basket, buttons, questions and their answers, sorting, changes from outside, prices, investing | 32 visits | The same number from seven other seeds |
| `dialogue::talk_looks_the_same` | Talks with 30 random steps each: answers, looks, keys, mouse, gamepad, camera, success. The messages are made by the game's `DialogueMenuUtils` | 96 talks | 1,920 talks |
| `conversation::talks_go_the_same` | Talks with 100 random steps each among five people in three scenes. Every field of the game's `MenuTopicManager` is compared after each step, and every call in its order | 800 talks | 16,000 talks, which are 1.6 million steps |

`F4_ALL_PEOPLE=1` makes twenty times as many, and `F4_FROM=<n>` begins at another seed. Together the three take about 25 seconds in debug. Sixteen tests without the game are in `barter/tests.rs` and `dialogue/tests.rs`.

Places can differ by two 20ths of a pixel. The movie calculates them from the width of a text, and the sum depends on how often it did.

### Planted errors

22 different ones, one at a time, in all parts.

- **19 were found** at once: 5 in trade, 6 in the menu for talking, 8 in who talks with whom.
- **3 showed gaps, and have a test now** that finds them (without the game, in `barter/tests.rs`): a deal in which both sides are worth the same, a merchant who has exactly the caps that they owe, and a player who has exactly what is missing for an investment.

### What the test found in the first version

- Keys interrupt somebody while the player *looks at* who talks. The reading of the decompilation had taken the flag beside it, whether answers are shown.
- The menu for talking is drawn on the flat model of the screen, not on the screen itself.
- Somebody who begins to talk chooses a gesture at once, before the first frame.
- A player who is *putting away* a weapon waits for the menu as well. Only somebody who has it ready lowers it.
- If the player aims at somebody without a model, this frame goes on with that one, although the talk does not turn to them.
- Entries of things in the basket have a negative count in the movie, and the numbers of entries are new with each offer.

## Not tested, or not done

- **Brackets and the background of the caps** in the menu for trade have no color yet, and the background does not go with the menu while a single thing is shown. The rows of the constructor, the destructor and `SetMenuSuppressed` stay open.
- **Models of things** (turning, zooming, the time for them) are left to who draws them. `Host::show_model` says which one.
- **Who opens the menu for trade** (`OpenBarterMenu`) and what ends a talk for it, `OpenMenu` and `CloseMenu` of `DialogueMenuUtils` with the end of building, and the message for a success (`ShowSpeechChallengeAnim`) are for the callers. Their rows stay open.
- **Which real stack a bought one is** (the rule that compares it to those in the chest) was made by the test for its own side, so those rows stay open.
- **The base form of a container with caps in it**: the test gives all caps to the inventory, never to the form.
- **`DialogueItem` and `DialogueResponse`** are about what people say, and belong to `2-talk`.
- The test answers for people, scenes, prices of perks, and the HUD. So whether the real ones give the same is for those who write them.
- The features with which the menu for trade is registered were read, not compared by a test. Those for talking are compared.
- Mods with other movies were not tried. Every name that the two movies of the game call or read is there.

## Decisions

- **The basket does not hold prices of its own.** It adds up as things go in and out, as the original does, so a price that changes meanwhile counts from then on.
- **A message with the number of an answer only** (`answer_changed`). Messages can carry one value, and the menu asks `Host::answer` for the text, the color and whether it was said before.
- **Cues and no calls into people**, as `f4-ui` must not know `f4-gameplay`.
- **A new `Conversation` for each save**. The original clears the old one and leaves some fields as they were.
- **Kept, although odd:** the card of something in the basket shows the price of the other direction. A frame in which the player turns to somebody still asks whether they could see the one before.
- **Visibility only** in `menus/container/menu.rs`, `menus/container.rs`, `container/access.rs` (`Side` can be a key) and `items/list.rs`. `kind_with_lists` is the former body of `container::kind`.

## Rows for CHANGES.md

Mistakes of the original that are not here:

- **Trade** (`2-menu-people`): if the player buys something that the merchant carries or that lies in the shop, the original also takes the same kind out of the merchant's chest, so a thing there is lost. Here only the thing that was bought goes.
- Whether something of the player is stolen depends on its price. The original asks with the price of another stack if some stacks of the kind belong to nobody. Here each stack is asked with its own.
- If the player invests while something to buy is in the basket, the original forgets the things but takes the caps for them with the next deal. Here the basket gives them up, with their price.
- If things of somebody change while the basket has some, the original mixes up the places in the list. Here the list is made anew.
- A merchant who is short of caps gives what they have, and the original asks in vain for the rest. The player gets the same.

Oddities that are kept:

- **Trade** (`2-menu-people`): the card of something in the basket has the price for the other direction of the deal.
- **Talking** (`2-menu-people`): a player who has to lower a weapon looks at somebody for a second until the menu comes, and the second only ends with the next frame after it.

## Ledger

`cargo xtask mark -` with 99 functions: 38 in `BarterMenu.cpp` are ported to `f4_ui::menus::barter`, 22 in `DialogueMenu` and `UIMessageData` to `dialogue::menu` and `dialogue::host`, and 22 in `MenuTopic.cpp` to `dialogue::conversation`. Two have no test and say so. Templates and destructors are `generated`, and five functions that do nothing of use are `dropped`.

## What should follow

1. **Join trade to people:** the offer, the deeds, and who opens the menu, in `f4-gameplay`.
2. **Join talking to scenes:** `Talk` for `f4_ai::conversation`, and the texts of answers from player dialogue actions. `f4_save::player::Conversation` has what a save keeps, which `Conversation::kept` and `loaded` take.
3. **Colors of the menu for trade**, together with those of the menu for containers.
