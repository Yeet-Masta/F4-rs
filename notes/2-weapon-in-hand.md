# 2-weapon-in-hand: the weapon that is out (slice 18)

No new dependency. No shared type is changed.

The code is `crates/f4-gameplay/src/armed.rs` with its folder. The test is `crates/f4-oracle/tests/weapon_in_hand.rs`, with its parts in the folder beside it, and runs with `--test weapon_in_hand`.

## What is there

**`Armed`** is what somebody near the player keeps about their weapons: one `InHand` for each place of the hands, and how they hold them. Each part is a small type that works alone, so that others can take only what they need.

| Module | What |
|---|---|
| `drawing` | `Armament`: wanting a weapon out or away, asking again until the animation begins, and what happens as it ends. The player waits 3 seconds at most |
| `hidden` | `Hidden`: why one does not see a weapon, as saves have it |
| `loading` | `Magazine`, `Loader` and `PlayersGun`: loading, one round at a time too, cells with many shots, what a shot takes, and loading by itself. `attack_with` says which animation shoots |
| `holding` | `Hold`: looks for walls before a gun, and lets people relax |
| `sights` | `Aiming` and `Cover`: aiming, the scope, and looking out to either side or over something low. `SteadyRules` for holding the breath, `BlurRules` for the focus |
| `shooting` | `Trigger`: what one shot does, in order. `Charging`: how strong it is |
| `muzzle` | Where a shot begins and goes, for the player and for others |
| `sounds` | `Firing`: shots, their echoes, slow time and automatic fire. `Hum`: a weapon that is only out |
| `stances` | How high somebody is in each pose, from what their animations say |
| `torch` | `TorchTime`: when somebody takes a light into the other hand |
| `shouts` | `Shout`: how a shout ends. The game has none |

What has to happen elsewhere goes to the trait `Others`, as a `Deed` or an `Action`, in the order of the original. Nothing calls `Armed` yet.

### What is needed from others

| What | Who has it |
|---|---|
| `Others::animate`, `is_unequipping`: an action of the behavior graph | `2-actor-graph` |
| Who calls `drawn`, `put_away`, `load`, `fire`, `Aiming::set`: events of animations | `2-anim-handlers` |
| `Gunner::spread`, `launch` | `Spread` of `f4-ai`, and `projectile::launch` |
| `Handling::look`, `Surroundings::reach`: ways through the world | Physics |
| `Handling::change`: another state of the gun, with the event for the graph | `GunPose::change` of `2-fighter` (pull request 232) |
| `Speaker`: voices by a key | `f4-audio` |
| `Lights`: whether it is dark, and the best light that somebody has | Weather and inventories |
| The nodes of muzzles and hands, as `Node` and `Barrel` | `2-parts-models` |

What a caller has to know:

- `Loader::load` needs ammunition in the hand. `Deed::TakeAmmo` asks for it, and has to be done first.
- `Trigger::fire` is not for a weapon that needs ammunition and has none.
- V.A.T.S. and the player's grenades have their own places for a shot. `muzzle` does not know them.
- `Charging::Alone` wants the milliseconds since the last shot. `Spread` of `f4-ai` has them, but does not give them out.
- The weapon drops its case by `Deed::EjectCase`. How the case flies is not part of this.

## Proof

Profiles `exe`, `base` and `plugins`. Both sides get the same made-up people, with the owner's weapons and ammunition, and write down what they ask others to do. The lists have to be the same, in the same order, and so does everything that is kept. `F4_ALL_ROUNDS` makes 20 times as many rounds.

| Test | Rounds |
|---|---|
| `weapons_come_out_the_same` | 3,000 people who draw and put away |
| `weapons_are_hidden_for_the_same_reasons`, `the_same_people_can_draw` | All reasons; all answers |
| `weapons_are_loaded_and_emptied_the_same` | 6,000 loads and shots, with cells, things, perks and `tgm` |
| `attacks_begin_with_the_same_action`, `ammunition_is_held_the_same`, `the_round_is_seen_the_same` | All weapons; 200; all cases |
| `guns_are_held_the_same` | 400 people for 60 frames |
| `the_player_looks_out_the_same` | 1,500 corners for 20 steps |
| `what_is_in_the_way_counts_the_same`, `the_focus_follows_the_same` | 20,000 for the focus |
| `a_shot_does_the_same`, `weapons_charge_the_same` | 6,000 each, with traps |
| `shots_begin_in_the_same_place`, `a_muzzle_is_seen_from_its_bone` | 20,000 for the places |
| `weapons_sound_the_same` | 1,500 weapons for 30 steps |
| `lights_come_out_the_same`, `shouts_end_the_same` | 3,000 people for 12 steps |
| `poses_are_as_high_as_in_the_game` | 1,000 |
| By hand: `a_breath_steadies_the_weapon`, `only_guns_go_on_after_loading`, `only_what_a_weapon_takes_counts_as_its_rounds`, `a_player_does_not_wait_forever`, `each_hand_keeps_a_weapon_of_its_own` | |

Everything is compared bit for bit, with two exceptions: angles of a shot may differ by 0.0001, as the game estimates the arc tangent, and steps to the side by 0.001.

**Planted errors.** 63, in all modules. 58 were found at once. Four were missed, and the tests found them after they got more to do: which projectile of a shot says what it costs, a trap that throws something, a light whose time is exactly 0, and people who relax a little late. One cannot be found: who does not think holds no weapons, so that asking for both says nothing new. The review found one real error besides, which the test finds now: how a negative number of rounds becomes a whole one.

## Not tested

- **With real people.** Everything around somebody is made up, as no actor calls this yet.
- **The time limit of the player who draws, holding the breath, and the rounds of the Junk Jet** have tests by hand only. In the original they are in the middle of `PlayerCharacter::Update` and of functions that need the whole inventory.
- **`InHand::new`** only puts together what has tests of its own.
- **How anything sounds or looks.**

## Decisions

- **One list of deeds** instead of many traits, as most of them only tell somebody something and their order is what counts.
- **Small types instead of one state machine.** Slices for animations and for the player call single parts.
- **Questions to physics stay open over frames** (`Answer::Pending`), as the original asks in one frame and reads in a later one.
- **Shouts are there although the game has none**, as mods could have them. They are 44 lines.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A shot whose first projectile cannot be launched | Crashes | Goes on, and costs what the next one says | Nobody, or whoever had the crash | None: there is nothing to compare |

For "Found, and not changed yet":

| What | Why it waits |
|---|---|
| People other than the player never lower a gun before a wall, although the game looks for walls all the time. It asks for the state that the gun is in already (`Hold::update`) | One sees it ("feel"), so the owner decides. A fix is one line |

## For others

- `crates/f4-oracle/tests/detection/stage.rs`: made-up people are 16 bytes larger now, as the player is so large. That is the only change outside of this slice.
- Cells with a factor below 0 (only mods have that) give as many rounds as the magazine holds, as in the original.
- The decompilation names some states of a gun wrongly. The numbers of `f4_ai::life::Gun` are right.

## The ledger

122 rows are marked with `cargo xtask mark -`: 48 `ported` and 57 `dropped` of slice 18, and 17 `ported` beside it, which are parts of the same functions. Of the 167 open rows of the slice, 62 are left (11,101 of 36,021 bytes):

| Rows `0x140…` | What | Where it belongs |
|---|---|---|
| `d778b0` `d779b0` `d7ec20` `db47e0` `dbe9a0` `dd6c90` `dd7000` `dd7530` `dd7b00` `e6f170` `e70ef0` `e70f50` `e70fb0` `e87780` `ea0d30` `ebb050` | Hanging models on bones, loading them, hiding nodes. `Deed::HangWeapon` and `ShowWeapons` ask for it | `2-parts-models`, and who joins both |
| `db5f60` `db5fd0` `e796e0` | The model of a second arrow | The same |
| `dbb0d0` `dd7450` `e3cc00` `e48700` `e64090` | The model, the light and the sound of a torch. `LightDeed` asks for it | The same |
| `e38d40` `e38ec0` `e38f40` `e63520` `e63620` `e63e80` `e71230` `e71250` | Animations of a weapon, and what the graph said last | `2-actor-graph` |
| `e781a0` `e782a0` `e78340` `e8a790` `f0d420` `f0d770` | Flashes, which `projectile::flash::Flashes` has. Nobody compared these functions | Who starts projectiles |
| `f0d5b0` | Flashes of traps. The original throws one away once it is off, and ours keeps it | The same |
| `e6f2c0` `e79240` | Which sounds belong to the labels of a weapon | A slice of `f4-audio` |
| `dd6e50` `dd7710` `dd7fb0` `dd8200` `e0b430` `f71da0` `0x1411c81c0` | Walks over the hands with a question inside: which one strikes, whether another weapon needs the same ammunition, who can shoot from cover | Who asks: animations, equipment, cover |
| `e37910` `e3c4c0` `e3c4e0` `e3c750` `e48920` `e76f40` | Flags that are only kept here | Who reads them |
| `e8a2f0` `ecf550` | Ammunition of somebody who has only what their record says | Inventories |
| `eff8c0` | Ends the blur: `Deed::EndBlur` | Effects of the picture |
| `dd7d30` `e0ba90` `e1fd50` `e6edf0` `e728f0` | Marked already in pull requests 229 and 232 | |

`e05070` (whether the graph allows a state of the gun) and `e04f00` belong to `2-fighter`.

## What should follow

1. A slice that gives `Armed` to real people: events of animations on one side, and equipment, projectiles and sounds on the other.
2. Which sounds belong to the labels of a weapon (2 rows), and how an empty case flies (`EjectShellCasing`).
3. The player's own start of a shot in V.A.T.S. and of a grenade.
