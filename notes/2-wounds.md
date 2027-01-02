# 2-wounds: what a hit does to a body (AI22)

Slice 22 of `notes/2-ai-map.md`. Begun at `claude/2-train14`. No new dependency, and no shared type is changed. The only line in a file of others is `pub mod wounds;` in `f4-gameplay`.

## What is there

All of it is in `f4_gameplay::wounds`. Nothing calls it yet.

| Where | What |
|---|---|
| `Hurt` | Somebody for a moment: `Body` (what one has to know), `Wounds` (what is kept), `Posture` of `f4_ai::life`, `Rules`, and `Others`, who act on `Deed`s and `Animation`s in the order of the original |
| `down` | Thrown by an explosion, falling where one stands, lying, getting up, turning limp, falling late if nobody could see the death |
| `stagger`, `pain` | Staggering, stumbling, recoiling, blocking; which part the graph shows as hit; cries, and what the player sees and feels of them |
| `bump` | Being brushed and bumped into, and making way |
| `change` | Ash, goo and ice |
| `acting` | Holding somebody still |
| `push`, `fall` | How a deadly blow pushes the body; damage of falls; when a ragdoll lies still |
| `limbs`, `limbs::lost` | To which limb a hit belongs, what appears with crippled and burst ones, which bone is cut, what a new model loses again, when a limb is hidden |
| `blood` | Who bleeds, and where blood appears: picture, body, air, what is behind, weapon |
| `struck` | Things that fly against somebody |
| `sight` | What is between somebody and their target in V.A.T.S. |

**How long it lasts:** down 15 s at most, or until the ragdoll lies still (root and head below 0.16 m/s, in water 0.39). Staggering 3 s, somebody else's deadly move 10 s. Silence after a cry 1.5 s. Who is brushed bears it for 5 s, and stands for 5 s before going on, or 10 s if they were moving. A limb that came off is hidden after 0.25 s.

**What surprised:**

- Both legs count as crippled as soon as one of them breaks in somebody who lives on.
- Children never bleed and never lose limbs. `notes/2-dismember.md` says of the same call that it asks for "essential or protected": it asks for children, and another bit for essential ones.
- With more than 4 fights at once, the blood of others is shown from any distance, and with fewer only from near. It looks the wrong way around, and is kept.
- The animation of staggering is asked for twice: the graph hears where the hit was only if the first one begins.
- A dead body that a plugin has placed never counts as hit in the trunk while it is far away.

## Proof

`cargo test --workspace --test wounds -- --include-ignored`: 24 tests against the game's own functions (C1), 14 s in debug in one process. Profiles `exe plugins`; `pdb` was for reading. 16 tests in `f4-gameplay` have numbers worked out by hand and run in CI.

| Test | Cases | Compared |
|---|---:|---|
| `falls::people_fall_and_get_up_the_same` | 60,000 people, 3 acts each | All calls to others in the same order, answers, and all that is kept |
| `staggers::people_stagger_and_cry_the_same` | 60,000 | The same, with losing the use of a limb |
| `bumps::*` | 60,000 | The same, and the goal, the spheres and what is asked about places |
| `changes::bodies_turn_to_the_same` | 20,000 | The same, and what is written down of lost limbs |
| `bleeding::the_same_blood_flows` | 40,000 hits | With all sets, materials and textures of the owner's plugins: what appears where, its size and turn, and as many dice |
| `limbs_off::*` | 122,000 | Limbs, effects, cuts, and which race the blood is of |
| `plain::*`, `sights::*`, the others | | Timers, forces, damage, weapons, things, cameras |

**People are made up**, not of the owner's races: the functions ask a race only for a few bits and for its parts, and both are random here.

**Tolerances:** places that the game turns into meters and back 0.001 to 0.01 units; directions 1e-5, as it divides in another way; its own sine 0.001; `powf` 1e-5 of the result. All else is equal.

**Planted errors:** 56, each found by the test that it belongs to. 55 were found at first. The one that was missed (when the timer for twitching stands still) was in a test that wrote over the number before it compared. That is repaired, and the error is found.

## Not tested

- Nothing was seen in a running game. Ragdolls, the walking capsule, sounds and pictures are stand-ins.
- Where the original makes several calls for one deed, the test looks at one.
- A force above 2^31 lets somebody stagger here whom nothing knocks over, and not in the original.

## What others have to give

| What | From |
|---|---|
| `Others::act`, `animate` | Graph, ragdoll, capsule, packages, talking |
| `Others::stagger_strength` | `CombatFormulas::CalcStagger` 0x140660220, which is still open |
| `Scene::lying`, `Motion` | The skeleton and physics |
| `Site` | `f4-navigation` |
| `blood::Surroundings`, obstacles of `sight` | Physics |
| `cripple`, `burst`: their `Burst` and the place on the bone | `f4_scene::limbs::wound::effects`, `place_on_bone` |
| Which limbs a deadly hit breaks | `f4_scene::limbs::fate`, after `Whole::can_break` |
| `blood::Limb::is_crippled` | goes to `f4_scene::limbs::wound::blood_material`, with the race of power armor if it covers the limb |
| `Deed::WaitForDeath`, `BeginDying`, `FinishDeath` | `f4_ai::life::ActorLife` |

## Decisions

- **Deeds and not calls**, as in `f4_ai::life`. What is posture stays in `Posture`; only what has no place there is in `Wounds`.
- **`is_staggered` and the other bits are changed here directly**, as the next question depends on them.
- **Bits of body parts are written down a second time** in `limbs`, as `f4_scene` is above this crate.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Bloody Mess bursts a body that has no trunk part | Ends the program | Nothing happens | Mods with such bodies | none; the test leaves the case out |
| No default set of impacts | Ends the program | No blood from it | Nobody | none |

## For the main session

`Blow::push` is also `Actor::DoWeaponKillForce`, which is not in the rows of this slice and has no brief that I found. It is compared by `plain.rs::blows_push_bodies_the_same`. To mark:

```text
ported	f4_gameplay::wounds::push::Blow::push crates/f4-oracle/tests/wounds/plain.rs::blows_push_bodies_the_same	0x140e074f0
```

## Left `todo`

| Rows | Why |
|---|---|
| 0x140d9e3b0, 0x140dd5ee0, 0x140dca8b0, 0x140d9e8f0, 0x140d9e6b0 | Hiding, copying and healing limbs in the model with their cloth, and pushing those that fly: "limbs as things in the world" of `notes/2-dismember.md` |
| 0x140e86740, 0x140e86f60, 0x140d73b40, 0x140d73b80 | What physics does for `LowerWalker` and `FollowAnimations`, and the capsule of who floats |
| 0x140e74780 | Loads models of parts ahead |
| 0x140e47940 | A note that the kind of movement has to be chosen anew: `f4_ai::movement` |
| 0x140f12780, 0x140f128f0, 0x140f16570 | Who is updated in a frame, and by how much time: the frame |

## Slices that should follow

1. Hits (`HitData`, `Actor::HitMe`), which call most of this.
2. Limbs as things in the world.
3. An `Others` for real people, once ragdolls are there.

## Checked against the rules

Over the whole diff: `own-`, `err-`, `api-`, `type-`, `trait-`, `name-`, `num-`, `pat-`, `closure-`, `coll-`, `doc-`, `test-`, `unsafe-`, `lint-`, `anti-`, and the house style.

- **Repaired:** a state of V.A.T.S. with three values of which the game has two; tests over 100 lines; a test that wrote over what it should compare; doc links that named their target twice.
- **Left aside:** `test-proptest-properties`, as the cases depend on each other: they use `Random` with fixed seeds. `num-cast-try-from` for the force above.

## Ledger

97 rows: 82 `ported`, 4 `generated`, 11 `dropped`. `cargo xtask mark -` with:

```text
ported	f4_gameplay::wounds::limbs::parts_of crates/f4-oracle/tests/wounds/limbs_off.rs::bodies_have_the_same_parts	0x140d6fdc0
ported	f4_gameplay::wounds::down::Hurt::fall_limp crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d70010
ported	f4_gameplay::wounds::blood::Bleeder::bleeds crates/f4-oracle/tests/wounds/bleeding.rs::the_same_blood_flows	0x140d71540
ported	f4_gameplay::wounds::blood::Limb::is_crippled crates/f4-oracle/tests/wounds/limbs_off.rs::blood_is_that_of_the_same_race	0x140d716f0
ported	f4_gameplay::wounds::state::Wounds::falls_limp crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140d787c0 0x140d787f0 0x140e795d0 0x140e795f0
ported	f4_gameplay::wounds::fall::Falls::damage crates/f4-oracle/tests/wounds/plain.rs::falls_hurt_the_same	0x140dccfe0 0x140d7a080
ported	f4_gameplay::wounds::down::Hurt::fall_late crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d7d580 0x140eed3c0
ported	f4_gameplay::wounds::bump::Hurt::be_bumped crates/f4-oracle/tests/wounds/bumps.rs::people_react_to_bumps_the_same	0x140d80dc0 0x140e44890 0x140e448b0 0x140e448d0 0x140e44900 0x140e47900 0x140e47920
ported	f4_gameplay::wounds::bump::Hurt::be_brushed crates/f4-oracle/tests/wounds/bumps.rs::people_react_to_bumps_the_same	0x140e44810 0x140e48540
ported	f4_gameplay::wounds::bump::Hurt::evade crates/f4-oracle/tests/wounds/bumps.rs::people_make_way_the_same	0x140e5bbe0
ported	f4_gameplay::wounds::down::Hurt::is_knocked_out crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d89d90
ported	f4_gameplay::wounds::down::Hurt::lies_crippled crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d89db0
ported	f4_gameplay::wounds::down::Hurt::can_fall crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d89dd0
ported	f4_gameplay::wounds::down::Hurt::is_limp crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d8a160
ported	f4_gameplay::wounds::down::Hurt::moves_with_bones crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140db0710
ported	f4_gameplay::wounds::fall::turn_movement crates/f4-oracle/tests/wounds/falls.rs::movement_turns_the_same	0x140db07b0
ported	f4_gameplay::wounds::acting::Hurt::set_acting crates/f4-oracle/tests/wounds/falls.rs::people_are_held_still_the_same	0x140d8c870
ported	f4_gameplay::wounds::change::Hurt::ask_for_change crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140d98da0
ported	f4_gameplay::wounds::change::Hurt::apply_change crates/f4-oracle/tests/wounds/changes.rs::bodies_turn_to_the_same	0x140db49c0
ported	f4_gameplay::wounds::limbs::hit_limb crates/f4-oracle/tests/wounds/limbs_off.rs::hits_belong_to_the_same_limb	0x140d9cab0
ported	f4_gameplay::wounds::limbs::lost::is_on_lost_limb crates/f4-oracle/tests/wounds/limbs_off.rs::models_lose_the_same_limbs_again	0x140d9cd20
ported	f4_gameplay::wounds::limbs::burst crates/f4-oracle/tests/wounds/limbs_off.rs::broken_limbs_have_the_same_effects	0x140d9ce10
ported	f4_gameplay::wounds::limbs::cripple crates/f4-oracle/tests/wounds/limbs_off.rs::broken_limbs_have_the_same_effects	0x140db9ce0
ported	f4_gameplay::wounds::limbs::lost::to_cut_again crates/f4-oracle/tests/wounds/limbs_off.rs::models_lose_the_same_limbs_again	0x140d9d510
ported	f4_gameplay::wounds::limbs::lost::Whole::can_break crates/f4-oracle/tests/wounds/limbs_off.rs::limbs_come_off_at_the_same_bone	0x140d9da90
ported	f4_gameplay::wounds::limbs::lost::bone_to_cut crates/f4-oracle/tests/wounds/limbs_off.rs::limbs_come_off_at_the_same_bone	0x140dc9b40
ported	f4_gameplay::wounds::limbs::Hurt::lose_use crates/f4-oracle/tests/wounds/staggers.rs::people_stagger_and_cry_the_same	0x140d9e520
ported	f4_gameplay::wounds::limbs::lost::to_remove crates/f4-oracle/tests/wounds/limbs_off.rs::models_lose_the_same_limbs_again	0x140d9ea70 0x140d9ec00
ported	f4_gameplay::wounds::limbs::lost::Waiting::pass crates/f4-oracle/tests/wounds/plain.rs::limbs_are_hidden_at_the_same_time	0x140e78610 0x140e78710 0x140e85180
ported	f4_gameplay::wounds::pain::Hurt::ask_for_pain crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140da2350
ported	f4_gameplay::wounds::pain::Hurt::feel_pain crates/f4-oracle/tests/wounds/staggers.rs::people_stagger_and_cry_the_same	0x140db4cf0
ported	f4_gameplay::wounds::fall::Motion::is_rest crates/f4-oracle/tests/wounds/plain.rs::bodies_rest_at_the_same_speed	0x140da4880
ported	f4_gameplay::wounds::blood::Shot::bleed crates/f4-oracle/tests/wounds/bleeding.rs::the_same_blood_flows	0x140da4a00
ported	f4_gameplay::wounds::blood::Strike::stain crates/f4-oracle/tests/wounds/bleeding.rs::weapons_get_the_same_blood	0x140da5e20
ported	f4_gameplay::wounds::struck::Thing::touch crates/f4-oracle/tests/wounds/bleeding.rs::things_hurt_the_same	0x140de65a0
ported	f4_gameplay::wounds::stagger::Hurt::block crates/f4-oracle/tests/wounds/staggers.rs::people_stagger_and_cry_the_same	0x140da68e0
ported	f4_gameplay::wounds::stagger::Hurt::recoil crates/f4-oracle/tests/wounds/staggers.rs::people_stagger_and_cry_the_same	0x140da69c0
ported	f4_gameplay::wounds::stagger::Hurt::stagger crates/f4-oracle/tests/wounds/staggers.rs::people_stagger_and_cry_the_same	0x140da6a40 0x140e3baa0 0x140e3bac0 0x140e3ba60 0x140e3ba80 0x140e79d90
ported	f4_gameplay::wounds::stagger::HitPart::of crates/f4-oracle/tests/wounds/staggers.rs::the_same_part_reacts_to_hits	0x140da6c90
ported	f4_gameplay::wounds::sight::Look::farthest crates/f4-oracle/tests/wounds/sights.rs::cameras_see_targets_from_the_same_places	0x140da7b00
ported	f4_gameplay::wounds::sight::Aim::is_free crates/f4-oracle/tests/wounds/sights.rs::shots_reach_the_same_targets	0x140da8330
ported	f4_gameplay::wounds::state::Wounds::pass crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140e48600 0x140e48620 0x140e4ba80 0x140e35e70 0x140e35e90 0x140e73bd0
ported	f4_gameplay::wounds::state::Wounds::push crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140e45f10 0x140e45f40 0x140e45f90 0x140e45ff0 0x140e46010
ported	f4_gameplay::wounds::push::DeathPush::aim crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140e45fb0
ported	f4_gameplay::wounds::push::DeathPush::clear crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140e45f60
ported	f4_gameplay::wounds::state::Wounds::begin_kill_move crates/f4-oracle/tests/wounds/plain.rs::timers_run_out_the_same	0x140e79d60
ported	f4_gameplay::wounds::down::Hurt::paralyze crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e73c10
ported	f4_gameplay::wounds::down::Hurt::ask_to_throw crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e73f40
ported	f4_gameplay::wounds::down::Hurt::update_fall crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e73f80
ported	f4_gameplay::wounds::down::Hurt::stand_up crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e743e0
ported	f4_gameplay::wounds::down::Hurt::throw crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e83a60
ported	f4_gameplay::wounds::down::Hurt::show_fall crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e86550
ported	f4_gameplay::wounds::down::Hurt::stop_aiming crates/f4-oracle/tests/wounds/falls.rs::people_fall_and_get_up_the_same	0x140e85150
generated		0x140de1eb0 0x140de2bc0 0x140de4380 0x140de4e90
dropped	Gives or keeps a counted pointer to what keeps a ragdoll out of walls; whoever has the ragdoll owns that	0x140d73bd0 0x140e72de0 0x140e72e30
dropped	Only joins making the hit of a trap and being hit, which have rows of their own	0x140d8dd00
dropped	Sets one field that anybody can write, Wounds::change	0x140d98d90
dropped	The loop over what has touched the walking capsule; whoever has the list calls Thing::touch for each	0x140da6090
dropped	Nobody here keeps nodes of the model; whoever has the model finds the bone of a part by its name	0x140d6fe20 0x140e784b0 0x140e78500
dropped	A job list, and the job in it that only hands over a model; the frame has stages instead	0x140f12590 0x140f12690
```
