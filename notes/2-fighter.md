# 2-fighter: an actor who fights (AI45)

No new dependency. Everything is in `crates/f4-ai/src/combat/actor*` and `combat/fighter*`; "Shared files" lists the few lines elsewhere.

Nothing calls it yet: whoever has actors implements the traits below.

## What is there

**`combat::actor`** is the side of the actor, in plain functions:

| Module | What |
|---|---|
| `enmity` | Who attacks whom, who is hostile, who helps whom. `Aggression`, `Cause`, `Person` |
| `entry` | How somebody begins to fight (`enter`, `begin`) and stops (`end`), with everybody whom it concerns: mounts, commanders, companions, groups |
| `attacked` | What somebody does who was attacked: forgive friends a few hits, call for help, or begin to fight |
| `hands` | How far each attack has come, what can begin now, what ends or is broken off, and how a gun is raised and lowered |
| `facing` | Where somebody aims, how far their arms reach, and from where they shoot and look |
| `strength` | Damage per second, combat strength, whether a hit kills |
| `player` | Whom the player fights, which news that makes, when the fight is over, which enemies are near |
| `status` | What others see of a fight, when somebody ignores fights, which style counts, who makes way, who watches, who recovers, who learns of a death |

**`combat::fighter`** puts the parts together:

| Type | What |
|---|---|
| `Warrior` | One fighter from frame to frame: the frame, weapons, aims, views, plans for magic, their place, and where they are in the trees |
| `Field` | What all share: groups, clusters, areas, places, selectors |
| `Acting` | A warrior whose turn it is, with the field and the world lent to them. It is the `Combatant` of attacks and the `Parts` of the frame |
| `Tools` | The part of it that is the `Mage` of magic |
| `World` | Everything else, by traits that were there (`Wielder`, `Surroundings`, `Opponents`, `Grounds`, `Things`, `Holdings`) and three small ones: `Body`, `Sorcery`, `Senses`. These have only those methods of `Combatant`, `Mage` and `Parts` that a warrior cannot answer |
| `mind::Thinker` | Whoever is one has a `Mind` for all trees, with the tasks of attacks and magic |
| `mind::Steps` | The place for all other tasks: movement, cover, fleeing, searching. `Standing` is in it for now, which never moves |

### The order in a frame (`Acting::turn`)

1. Nothing at all for who is suspended. Who is dead, is not processed, or is only ridden is out of the fight.
2. Choose the target. Ask whether the fight is over.
3. Who is tied up, or whose target is the player and ignores fights, waits.
4. Get up from a seat, unless the fight is paused.
5. Near the player, `Fighter::update`: state, areas, weapons, trees, aims, body, views, stance. Far away, `update_far`.
6. Show others the target, and whether the group searches.

`turn` says whether the fight is over. Then `Acting::end` ends it.

### For the slices of movement (47 to 51)

Write a type for all of your tasks, and implement `Steps<W>` for it. `task` and `question` find them by the words of `tree::outline`. Each method gets `who: &mut W`, where `W: Thinker`. Through `who.body()` you have a `Combatant`. If you need more, add a trait of your own to what your type asks of `W::Body`. When several slices are there, one enum joins them, as `mind::Task` joins attacks and magic.

Covering fire (47) makes the calls that grenades answer: `Body::cover_call`, `cover_score`, `offer_cover`, `begin_cover`.

## What others have to bring

| Trait | From whom |
|---|---|
| `enmity::Society`, `entry::Arena`, `attacked::Assault`, `player::Company` | Whoever has actors, factions, crime and packages. Each `Deed` names what has to happen |
| `hands::Gunman` | Animation |
| `fighter::Body`, `Senses` | Actors, equipment, animation, physics, hits |
| `fighter::Sorcery` | Magic and hands |
| `World` itself | Words and voices, seats, sizes, ways |

## Proof

The profile is `exe plugins saves`. All is C1 unless it says otherwise.

| Test | What |
|---|---|
| `fighters`, 21 tests, 7 s in debug | The people are actors that the game constructs, in the factions of the owner's plugins. Who is an enemy and who helps; fights that begin and end, and attacks, with all requests in their order; hands over 8 steps each; aims; the player's fights; the frame (0x140dff330), and what a package changes. The stand-ins answer both sides from the same tables |
| `fighters_minds`, 2 tests, 23 s | The 2,000 made-up fights of `combat_attacks`, up to 60 frames each, walked with the mind of a whole fighter. The same deeds in the same order, and the same bytes in saves |
| `f4-ai`, 21 tests without the game | A whole warrior in a made-up world. They take a gun, draw and shoot, or cast a spell; nothing is left when the fight is over; after a save both go on with the same deeds; near and far; paused, tied up, seated |

More cases that were run once: enmity 15,000 crowds; begin and end 12,000 each; attacks 60,000; hands 20,000; aims 20,000.

### Planted errors

105 were planted one at a time, in places chosen by chance: 60 in all files, and 45 more in `fighter*`. 80 were found at once. The other 25:

- **Eleven showed gaps, and are found now.** For `Hands::can_throw` the test had its own formula in place of the call. Ten were in what ties the parts of a fighter together: what listens after a save was loaded, whom the world is told about, whether an aim or a glance is really gone, where the target is as seen from somebody who does not stand in the middle of the world, and being quiet for a while.
- **One is an exact limit of a distance**, in `EnemiesNear::is_enemy`.
- **13 are not found.** Most change nothing that can happen: answers for somebody without a group or an item without magic, the fighter who stands in for the real one, or questions that the trees never ask in this way. Three are not tested: that the fighter hears of another area when they stop to hold one, what happens while the trees run, and paths and cover in the save of a whole fighter.

## What was not tested

- **A whole group against the game's, over hundreds of steps.** The brief asks for it. The original needs its whole AI for that, with processes, physics, animation and movement, of which nothing is there. Each part is compared by itself, the trees over whole fights, and the frame of the controller in `2-combat-frame`. What ties them together (`fighter::{parts, answers, save}`) has only the tests without the game.
- **The save of a whole fighter** is read back by ours, and not by the game. Its parts are compared in their own slices, and the trees with attacks here.
- **Magic in the joined mind** has a test without the game only. By itself it is compared in `2-combat-magic`.
- `Arena::riders`: the game's side had no rider.
- `Facing::wanted_heading`: a goal comes from movement.
- What stand-ins replace: perks, scenes, detection, crime, expressions, animation.

## Decisions

- **The world is lent by value.** A `Machine` keeps the type of its mind, so that type cannot borrow anything. `Acting` owns everything during a turn, and `finish` gives it back.
- **Lists of methods stand once**, in `fighter::passing`. A macro makes the small traits of them and passes the questions on, as 180 methods would stand there twice without it.
- **Only the methods of `Steps` ask for a `Thinker`**, not the trait. Otherwise each would wait for the other, and the compiler gives up.
- **The dice go along with the trees.** What is asked meanwhile without them, as magic does for its aims, gets others that follow from them. The numbers are the same in each run, but not those of the original.
- **What happens while the trees run is told to them after that.** The original tells its tasks at once. Nothing that attacks or magic do makes such an event.
- **The trees hear all events.** In the original each task says what it wants to hear. The `hear` of each task decides here.
- **Kept though odd:** lowering a gun that is before the eyes also plays the animation that ends this, as the original falls through a `switch`. The alarm for resisting arrest is in a branch that is never reached, and was left out.
- **Dropped:** the answer about an enemy that the original keeps for the rest of the same moment, and the lists of actors near a fight.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Two people who command each other, or a longer circle | Looks for the commander of the commander for ever, and hangs | Gives up after 16 | Who plays with a mod that does this | `two_who_command_each_other_can_be_asked` in `crates/f4-ai/src/combat/actor/enmity.rs` |

## Shared files

- `combat.rs`: two lines for the modules.
- `combat/attacks/combatant.rs`: `GunState::is_sighted` can be used in all of `combat`.
- `combat/attacks/save.rs`: `Task::load` is now made of `load_alone` and `Memory::find_strikes`, as a fighter cannot lend themselves twice. It does the same as before.
- `combat/weapons.rs`: `Weapons::end` gives the keys of all items back. `weapons/save.rs`: two functions for objects can be used in all of `combat`.
- `crates/f4-oracle/tests/combat_attacks/ours.rs`: four things are `pub`, as `fighters_minds` uses them.

## The ledger

138 rows are closed: 100 `ported`, three of them `untested:`, and 38 `dropped`, each with its reason. None of the dropped ones is in `reports/picked.tsv`.

89 rows of the slice stay `todo`:

| What | Rows | Waits for |
|---|---|---|
| Blows and hits: `DoHitMe`, `CombatHit`, `ObjectHit`, `DoMeleeAttack`, who is struck, who sees a blow coming, spells of weapons, the force on a dead body, killing moves, which attack is made, whether an attack would kill | `0x140daecd0` `0x140dfeab0` `0x140dff920` `0x140dffad0` `0x140dffc20` `0x140e00290` `0x140e00340` `0x140e003b0` `0x140e00590` `0x140e006c0` `0x140e006e0` `0x140e00760` `0x140e011c0` `0x140e012e0` `0x140e01370` `0x140e01410` `0x140e01460` `0x140e014e0` `0x140e01630` `0x140e03700` `0x140e03ce0` `0x140e03d80` `0x140e03e20` `0x140e03ec0` `0x140e05a30` `0x140e060a0` `0x140e073d0` `0x140e074f0` `0x140e07830` `0x140e07cc0` `0x140e07e50` `0x140e07ed0` `0x140e0c680` `0x140e0d450` `0x140e0e7e0` `0x140e46aa0` `0x140e47320` `0x140e47340` `0x140e473f0` `0x140ea3fe0` | The record of a hit (`2-explosions`), and `2-wounds` |
| What somebody holds, arrows, ammunition and loading | `0x140dfcd80` `0x140dfcf70` `0x140dfd140` `0x140dfd310` `0x140dfd890` `0x140dfde80` `0x140dfdf90` `0x140dff9a0` `0x140dffd00` `0x140dffd20` `0x140dffd80` `0x140dffdd0` `0x140e00030` `0x140e00170` `0x140e001c0` `0x140e00200` `0x140e002b0` `0x140e010a0` `0x140e01130` `0x140e01600` `0x140e04080` `0x140e09fd0` `0x140e0a810` `0x140e0b430` `0x140e0bc30` `0x140e0c3d0` `0x140e0c490` `0x140e0c550` `0x140e0c7a0` `0x140e0c880` | `2-equipment` |
| Going into cover and out of it | `0x140e040c0` `0x140e04140` `0x140e04190` `0x140e04340` | `2-use-cover` |
| Movement and animation: nodes of a gun, actions, the sides to which arms reach, the body that others cannot push | `0x140d979b0` `0x140dab940` `0x140db7530` `0x140db7670` `0x140dbd0e0` `0x140e00510` `0x140e044d0` `0x140e04f00` `0x140e04f60` `0x140e04fb0` `0x140e05070` | `2-actor-movement` and animation |
| The player: the pause after a strong blow, whether their weapon is out, whether their body is seen | `0x140eb8e40` `0x140eb8e60` `0x140ec1ad0` `0x140ef5c60` | The player's frame |

## What should follow

1. **Blows and hits** as a slice of its own, once `2-explosions`, `2-wounds` and `2-equipment` are merged. It is the largest part that is left: the first row above has some 30 kB of machine code.
2. **Movement in fights** (47 to 51) as `Steps`.
3. **A world for fighters**: who has actors implements `World`, `Arena` and `Assault`. Then whole groups can fight, and be compared.
4. The `mark` list of this slice is in the ledger itself: `grep f4_ai::combat::actor ledger/*.csv`.
