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

By default 20 scenes for each kind and each of the two sets of plugins, which takes 20 seconds in debug, and 200 for the tests of `casting.rs`. `F4_CASES` and `F4_FIRST` choose others. **The full run in release was 20,000 scenes of each of the two tests of `casting.rs`, and 2,480 for each kind, with each of the two sets of plugins. All are equal.** The tests give most settings of magic random values too, which `2-casters` did with some.

Four plain tests in `f4-gameplay` need no game: what a save has of each kind, and two formulas.

### Stand-ins

What effects ask of the world is a stand-in on the side of the game, as in `2-casters`: it writes down that it was asked, and both get the same answer. That is the line where `Deeds` is here. Three stand-ins repair the game instead, as the table of differences says: who obeys after a resistance changed, who is to blame for a hazard after loading, and the question whether something can have a lock.

### Planted errors

47, one at a time. 42 were found, 5 of them only after the tests were made better or the error larger: settings that never differed hid the limit of lights, and people changed so often that hardly anything lasted. So half of the scenes of each kind are calm now. Another one showed that a line of the code did nothing, and it is gone.

Not found:

- That the original takes three things beside the first at most, with telekinesis and both hands. There are only three people in the test.
- In which order two effects leave that the same one ended. Nothing that is written down tells them apart.
- That conditions are asked again at once after V.A.T.S. was closed. They have been asked a moment before, as the effect could not work otherwise.
- What one learns if two undefined numbers meet, with the usual number of scenes. Larger runs had found this very error before.

What the tests found in the code before is repaired, among it: where somebody appears whom others than the player summon, who learns from effects that change no value, which wards stop to grow, in which order effects leave, how fast the weapon in the left hand gets, and what happens if somebody is summoned twice by the same effect.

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

`cargo xtask mark -` with the rows in `ledger/game-magic.csv`: 283 of the 312 functions that were left of slice 27, 133 `ported` and 150 `dropped`, each with its reason. 29 stay `todo`: 27 for slice 28, and the two that `Slices to follow` names. Five rows of `2-casters` name `does_not_suit` where it is now.

<details><summary>The lines that it got</summary>

`K` is `crates/f4-oracle/tests/magic_kinds.rs::each_kind_lives_the_same`. `L`, `D` and `O` are `magic_locks_and_opens_the_same`, `late_answers_reach_disguises` and `the_same_keeps_from_casting` in the same file, and `magic::` is `f4_gameplay::magic::`.

| Status | Function and proof, or reason | Addresses |
|---|---|---|
| ported | magic::effects::growing::Affected::hold_wards K | 0x140c4d370 |
| ported | magic::effects::obeying::Affected::outlives_death K | 0x140c4ffd0 0x140c7b5b0 |
| ported | magic::effects::Affected::leave_deed K | 0x140c50020 0x140c852c0 |
| ported | magic::effects::cloak::Affected::go_on_cloaking K | 0x140c57240 0x140c57280 |
| ported | magic::active::target::ActiveEffect::take_cast K | 0x140c57e80 |
| ported | magic::effects::obeying::Affected::leave_obedience K | 0x140c58050 |
| ported | magic::effects::obeying::Affected::go_on_obeying K | 0x140c58200 |
| ported | magic::effects::obeying::Affected::go_on_reanimating K | 0x140c7b840 |
| ported | magic::effects::saved::SavedWork::of K | 0x140c58310 0x140c5b330 0x140c5f3f0 0x140c7b510 0x140c7eec0 0x140c83390 0x140c86370 |
| ported | magic::effects::saved::SavedWork::load K | 0x140c583a0 0x140c5b380 0x140c5f300 0x140c7b4b0 0x140c7ef50 0x140c833f0 0x140c865a0 |
| ported | magic::effects::obeying::Affected::finish_loading_obedience K | 0x140c583e0 |
| ported | magic::effects::obeying::Affected::start_reanimating K | 0x140c584b0 0x140c7b5e0 |
| ported | magic::effects::obeying::Affected::finish_reanimating K | 0x140c58590 0x140c7b190 |
| ported | magic::effects::Affected::start_deed K | 0x140c58b00 0x140c5d5d0 0x140c7ed60 |
| ported | magic::effects::Affected::finish_deed K | 0x140c5d600 0x140c7edc0 |
| ported | magic::effects::Affected::go_on_with_deed K | 0x140c7ee60 |
| ported | magic::effects::suits::Affected::does_not_suit_person K | 0x140c58b80 0x140c5a970 0x140c5afb0 0x140c5b5d0 0x140c5e880 0x140c61fd0 0x140c79240 0x140c7b130 0x140c83920 0x140c84270 0x140c88240 0x140d227b0 |
| ported | magic::effects::suits::Affected::has_free_soul K | 0x140c83b30 |
| ported | magic::effects::suits::Affected::does_not_suit K | 0x140c5c320 |
| ported | magic::effects::suits::Affected::came_from_explosion K | 0x140c7f980 |
| ported | magic::effects::simple::Affected::start_cure K | 0x140c59400 |
| ported | magic::effects::valued::Affected::darken_body K | 0x140c5a150 0x140c5a200 |
| ported | magic::active::updating::Affected::is_of_use K | 0x140c5a950 |
| ported | magic::effects::simple::Affected::start_disarm K | 0x140c5b0d0 |
| ported | magic::effects::simple::Affected::go_on_disarming K | 0x140c5b120 |
| ported | magic::effects::disguise::Affected::hide_disguise K | 0x140c5b2a0 |
| ported | magic::effects::disguise::Affected::finish_loading_disguise K | 0x140c5b3c0 |
| ported | magic::effects::disguise::Affected::look_for_witnesses K | 0x140c5b3f0 |
| ported | magic::effects::disguise::Affected::hear_of_sight D | 0x140c5b740 |
| ported | magic::effects::disguise::Affected::start_disguise K | 0x140c5b8b0 |
| ported | magic::effects::disguise::Affected::finish_disguise K | 0x140c5b920 |
| ported | magic::effects::simple::Affected::start_dispel K | 0x140c5c180 |
| ported | magic::effects::guide::Affected::show_way K | 0x140c5e910 |
| ported | magic::effects::guide::Affected::finish_guide K | 0x140c5efc0 |
| ported | magic::effects::guide::Affected::start_guide K | 0x140c5f5b0 |
| ported | magic::effects::valued::Affected::finish_loading_valued K | 0x140c5ffc0 |
| ported | magic::effects::valued::Affected::start_valued K | 0x140c60120 0x140c76f00 0x140c790d0 0x140c88290 0x140c883b0 0x140d24080 |
| ported | magic::effects::valued::Affected::finish_valued K | 0x140c60210 0x140c60fe0 0x140c79190 |
| ported | magic::effects::valued::Affected::go_on_valued K | 0x140c79140 |
| ported | magic::effects::jetpack::Affected::turn_off_jetpack K | 0x140c608b0 |
| ported | magic::effects::jetpack::Affected::turn_on_jetpack K | 0x140c60970 |
| ported | magic::effects::jetpack::Affected::start_thrust K | 0x140c60aa0 |
| ported | magic::effects::jetpack::Affected::stop_thrust K | 0x140c60d10 |
| ported | magic::effects::jetpack::Affected::go_on_with_jetpack K | 0x140c60eb0 |
| ported | magic::effects::jetpack::Affected::fly K | 0x140c61110 |
| ported | magic::effects::light::Affected::go_on_shining K | 0x140c61b70 |
| ported | magic::effects::light::Affected::finish_shining K | 0x140c61c00 |
| ported | magic::effects::light::Affected::lighten K | 0x140c61c60 |
| ported | magic::effects::light::Affected::darken K | 0x140c61d70 |
| ported | magic::effects::Affected::finish_loading_deed K | 0x140c61f70 0x140c86750 |
| ported | magic::effects::simple::Affected::start_lock L | 0x140c62880 |
| ported | magic::effects::simple::Affected::start_open L | 0x140c789e0 |
| ported | magic::effects::slow_time::Affected::is_kept_from_working K | 0x140c83170 |
| ported | magic::effects::slow_time::Affected::go_on_with_slow_time K | 0x140c83190 |
| ported | magic::effects::slow_time::Affected::aim_in_vats K | 0x140c83340 |
| ported | magic::effects::slow_time::Affected::start_slow_time K | 0x140c83460 |
| ported | magic::effects::slow_time::Affected::finish_slow_time K | 0x140c83540 |
| ported | magic::effects::suits::keeps_from_casting O | 0x140c835e0 0x140c89b30 |
| ported | magic::effects::simple::Affected::go_on_trapping K | 0x140c83c40 |
| ported | magic::effects::simple::Affected::start_stagger K | 0x140c842d0 |
| ported | magic::effects::summoning::Affected::start_summoning K | 0x140c853d0 |
| ported | magic::effects::summoning::Affected::finish_summoning K | 0x140c85720 |
| ported | magic::effects::summoning::Affected::go_on_summoning K | 0x140c85880 |
| ported | magic::effects::summoning::Affected::place_summoned K | 0x140c85af0 |
| ported | magic::effects::summoning::Affected::find_place K | 0x140c85dd0 |
| ported | magic::effects::summoning::Affected::arrive K | 0x140c86870 |
| ported | magic::effects::summoning::Affected::set_place K | 0x140c87d80 |
| ported | magic::effects::feelings::Affected::start_feeling K | 0x140c88160 |
| ported | magic::effects::feelings::goal K | 0x140c88220 0x140c88230 0x140c882e0 0x140c883a0 |
| ported | magic::effects::feelings::Affected::calm_down K | 0x140c882f0 |
| ported | magic::effects::feelings::Affected::finish_frenzy K | 0x140c88400 |
| ported | magic::effects::telekinesis::Telekinesis::go_on K | 0x140c89a80 |
| ported | magic::effects::telekinesis::Affected::grab_all K | 0x140c89ba0 |
| ported | magic::effects::telekinesis::Affected::finish_telekinesis K | 0x140c8a220 0x140c8a370 |
| ported | magic::effects::telekinesis::Affected::start_telekinesis K | 0x140c8a400 |
| ported | magic::effects::telekinesis::Affected::go_on_with_telekinesis K | 0x140c8a470 |
| ported | magic::active::updating::Affected::take_out K | 0x140c8a900 |
| ported | magic::active::values::Affected::change_at_once K | 0x140c8acd0 |
| ported | magic::effects::weapons::Affected::enchant_weapons K | 0x140d22690 0x140d23f40 |
| ported | magic::effects::weapons::Affected::finish_enchanting K | 0x140d23b10 |
| ported | magic::effects::weapons::Affected::finish_loading_weapons K | 0x140d23be0 |
| ported | magic::effects::weapons::Affected::weapon_was_put_away K | 0x140d23db0 |
| ported | magic::effects::hazard::Affected::finish_hazard K | 0x140d57b30 |
| ported | magic::effects::hazard::Affected::start_hazard K | 0x140d57c80 0x140d57e30 |
| ported | magic::effects::guide::nearest untested: the test gives the nearest goal in its place, as the original asks each goal for its way | 0x140c5daf0 0x140c5e600 |
| dropped | makes an object of its class and fills it, which `ActiveEffect::new` does for all | 0x140c4c8c0 0x140c57160 0x140c57fe0 0x140c58a40 0x140c59080 0x140c59160 0x140c59240 0x140c59320 0x140c5a090 0x140c5a9b0 0x140c5b010 0x140c5b4f0 0x140c5c0c0 0x140c5d500 0x140c5f210 0x140c5fcd0 0x140c5ff00 0x140c606e0 0x140c60760 0x140c61910 0x140c627c0 0x140c76e20 0x140c78920 0x140c79010 0x140c7b310 0x140c7b3e0 0x140c7eb90 0x140c7ec80 0x140c7fcf0 0x140c83230 0x140c83a70 0x140c84180 0x140c841b0 0x140c851c0 0x140c85310 0x140c8a270 0x140d23cd0 0x140d57950 0x140d57bd0 |
| dropped | does nothing in the original | 0x140c4cf60 0x140c4cf70 0x140c4cf80 0x140c4cfa0 0x140c4cfb0 0x140c57230 0x140c5aa70 0x140c5bf30 0x140c5d5c0 0x140c5f780 0x140c60110 0x140c61bf0 0x140c76ef0 0x140c83d00 |
| dropped | goes through a list; what it does with each item is in the function that asks for it | 0x140c4dd20 0x140c5bce0 0x140c7a6f0 0x140d23000 0x140d230d0 0x140d23240 0x140d23300 0x140d23620 0x140d236c0 0x140d23760 |
| dropped | only reads or writes a field | 0x140c5cdb0 0x140c84cd0 0x140c8ac50 0x140d23c40 0x140d23cb0 |
| dropped | tells whether a collision of something that is moved by telekinesis counts, and then does nothing with the answer | 0x140c56b60 0x140c56c30 0x140c56d10 |
| dropped | frees memory, which Rust does by itself | 0x140c58020 0x140c58890 0x140c5b6b0 0x140c62680 0x140c7ebe0 0x140c7ec10 0x140c7f890 0x140c7f900 0x140c830f0 0x140c87b30 0x140d23a30 0x140d57aa0 |
| dropped | handles of the original; keys do that | 0x140c5e210 0x140c5ee30 0x140c5f0e0 |
| dropped | a container of the original | 0x140c5f4c0 |
| dropped | a loaded game gets new people and new effects, so nothing has to be undone before | 0x140c600b0 0x140c60880 0x140c61fa0 0x140d23ee0 |
| dropped | listens to events of the original; whoever joins menus, buttons and weapons with this calls the methods for them | 0x140c60820 0x140c608e0 0x140c60f80 |
| dropped | always says no, as it asks about the wrong kind of record. Here such magic works, see notes/2-magic-kinds.md | 0x140c62930 0x140c78a70 |
| dropped | the name of a setting with a text, which `Obstacle` names | 0x140c83450 0x140c8a250 0x140d23ca0 0x140d23cc0 |
| dropped | takes the first step of a class as the original starts on its main thread; here an effect starts at once | 0x140d57bb0 |
| dropped | ends as all effects on values do, and asks for something after that which it does not use | 0x140c76f50 |
| dropped | fills a table of functions, for which there is a match | 0x142a93fd0 0x142a941a0 0x142a949a0 0x142a94d80 0x142a94f50 0x142a94f80 0x142a94fb0 0x142a94fe0 0x142a951b0 0x142a95380 0x142a95500 0x142a95720 0x142a958f0 0x142a95ac0 0x142a95c90 0x142a95e60 0x142a960b0 0x142a96280 0x142a963d0 0x142a96480 0x142a96620 0x142a96870 0x142a96980 0x142a973a0 0x142a97750 0x142a97950 0x142a97a60 0x142a97c00 0x142a97c30 0x142a98200 0x142a98230 0x142a98660 0x142a98840 0x142a98a10 0x142a98b10 0x142a98e50 0x142a98e80 0x142a98fe0 0x142a99010 0x142a99040 0x142a99110 0x142a99140 0x142a99170 0x142a99360 0x142a995d0 0x142a9eea0 0x142aa3ce0 0x142bd6300 |
</details>
