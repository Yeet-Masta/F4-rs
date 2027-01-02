# 2-magic-kinds: what each kind of magic effect does (S27)

No new dependency. The branch began at `claude/2-train12`, and the newest `main` is merged into it.

## What is there

`f4_gameplay::magic::effects`: what an effect does when it starts, as time goes by and when it ends, for every archetype that the game has. `magic::active` of `2-casters` still says when that is. A table at the top of `effects.rs` tells which module has which kinds.

- An effect that changes an actor value keeps what it remembers in its `ValueKind`, as before. Three are new: effects that grow (wards), jetpacks, and enchantments for weapons.
- Every other effect remembers a `Deed`: who was brought back, how far a summoned person is, the hazards of a guide, whether the light shines, and so on.
- Everything that they change or ask in the world goes through one trait, `Deeds` (`effects/deeds.rs`), with a line for each method. `World` needs it now.
- `SavedWork` is what a save has of each kind, byte by byte. What `2-casters` had to keep unread is read now.

Nothing calls it yet, as nothing calls `magic::active` yet.

### What somebody has to call who joins it with the rest

| When | Call, for the effects of |
|---|---|
| The player presses the button to jump in the air and is free to move, or lets go of it, or a menu opens | `turn_on_jetpack`, `turn_off_jetpack`: the player |
| The menu of V.A.T.S. opens or closes | `aim_in_vats`: the player |
| Something takes strength from a ward | `hold_wards`: whoever has it |
| The animation of an arrival says so (`PlaceActor`) | `arrive`: who summons |
| Somebody takes another weapon, or puts theirs away | `weapon_was_changed`, `weapon_was_put_away`: them |
| The answer of `Deeds::look_for_player` comes later | `player_was_looked_for`: who wears the disguise |
| Somebody wants to cast | `keeps_from_casting`, from `Scene::obstacle` |

`Deeds` also needs, from others: where there is room and a way (navigation), what somebody holds by telekinesis and how it flies away (physics), light and how the air bends around somebody (drawing), hazards, explosions, and who sees the player (`2-ai-detection`).

### What changed in files of others

- `magic/active*`: `World::accepts`, `start`, `go_on` and `finish` are gone, as the kinds do that. `World` needs `Deeds`. `Work::Other` is `Work::Deed`. `Hit` has `room`, where the player wants somebody to appear, and `Cast` has `cloak`. Effects that another one ends during an update leave the list after it, before those that are over. Somebody who is not the player learns from effects that change no value, as in the game. Some methods can be seen in all of `magic`.
- `magic/cast`: `Scene::obstacle` is told whether held magic hits already. Who holds something by telekinesis can go on with it.
- Tests of `2-casters` and `2-magic`: `casting.rs` has its scenes in `casting/scene.rs` now, so that the new test can use them. Both tests let the game use its own classes of effects, where stand-ins had been. The made-up plugin has lights, hazards and the forms that effects work with. No test was removed, and nothing is compared less: what effects remember, everybody's values, and the state of everything around them are compared now as well.

## Proof

Level C1, with the profiles `exe` and `plugins` (`base` for the texts in `magic`). The game and ours play the same scenes with its own classes of effects. After each event, everything has to be equal to the last bit: what was done and in which order, each effect with what it remembers, the values of everybody, and everything around them.

| Test | What it compares |
|---|---|
| `magic_kinds.rs::each_kind_lives_the_same` | Each kind in scenes of its own, with real and with made-up effects, and others beside it: hits, time, the signals of the table above, saving and loading, and people who change. It fails if a kind never began, went on or ended |
| `magic_kinds.rs::magic_locks_and_opens_the_same` | Locks, on something that is no person |
| `magic_kinds.rs::late_answers_reach_disguises` | Who sees the player, if that takes a while |
| `magic_kinds.rs::the_same_keeps_from_casting` | What keeps people from casting |
| `casting.rs::people_under_magic_feel_the_same`, `people_cast_the_same` | The scenes of `2-casters`, with the real kinds |

RUNS

### Stand-ins

What effects ask of the world is a stand-in on the side of the game, as in `2-casters`: it writes down that it was asked, and both get the same answer. That is the line where `Deeds` is here. Three stand-ins repair the game instead, as the table of differences says: who obeys after a resistance changed, who is to blame for a hazard after loading, and the question whether something can have a lock.

### Planted errors

PLANTS

## Decisions, with reasons

- **`Deeds` is one large trait.** Each method is one thing that one kind asks or does, and most are used by one module only. Several traits would have to be joined again by `World`, and what is asked depends on what was done a moment ago, so it cannot come as data.
- **Kinds that are not there do nothing.** The game has no class for two unused archetypes, for weapons that appear in a hand, and for concussions. Scripts hear of their effect from outside.
- **Nobody is put into a list of who summons or commands.** The effect knows whom it is about.
- **What shows that somebody arrives is not saved.** It is a model with an animation, and belongs to slice 28. Somebody who was on their way when the game was saved comes after loading, without it.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Magic that locks or opens a door or a container | Never works, as it compares the kind of record with those of things in the world | Works | Mods. The owner has no such magic | `magic_locks_and_opens_the_same`, with that question repaired |
| A disguise, if it takes a while to find out whether somebody sees the player | The answer is lost, and the disguise never works. After loading it arrives | It arrives | Mods | `late_answers_reach_disguises`, after loading |
| A resistance changes while somebody is brought back by magic that it protects from, or such magic that is held hits again | From then on, whoever cast it obeys themselves, and dies when the effect ends | The same one goes on to obey | Mods | The test repairs the original |
| A hazard from an effect that was saved before it started | Nobody is to blame for it | Its caster is | Hardly anybody | The test repairs the original |
| `iMagicGuideWaypoints` below 0 | Goes round four billion times | Shows no way | Nobody | None |
| An effect that ends while another one ends it | Listeners are told twice | Once | Nobody | The test leaves the second out |

Found and not changed:

- **Somebody invisible bends the air too little when one of several such effects ends.** The original divides by 100 twice there.
- **`fCloakEffectUpdateInterval` counts whole seconds only**, and is 0.5. So a cloak looks who is near in each frame.
- **Soul traps do nothing** but end when one of the two is dead.
- **Who stops being paralyzed falls from where they are then**, whatever they did before.

## Not tested

- The running game, and plugins of mods.
- What the other side of `Deeds` does: how light is made, how things fly away by telekinesis, how a way is found.
- Which goal of a quest is the nearest (`guide::nearest`), as the original asks each goal for its way and the test answers in its place.
- Effects on things that are no people, apart from locks.
- The model that shows an arrival, and what a save has of it.

## Slices to follow

- Slice 28, how magic looks and sounds: the 27 functions of effects that are left in the ledger, among them `SummonPlacementEffect` (15), and the hit effects, sounds and nodes of `ActiveEffect`.
- Who joins `Deeds` with physics needs `RemoveSpringFunctor` (0x140c897b0), and with explosions `FindExplosionFunctor` (0x140c7f760). Both are left in the ledger.

## Ledger

LEDGER
