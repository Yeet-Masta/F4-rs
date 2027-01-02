# 2-equipment: what somebody wears and holds

Begun at `claude/2-train14`, which was not in `main`. No dependency is new.

## Changes that others meet

| What | Was | Is |
|---|---|---|
| `inventory::Inventory` | | `unmark`, `join` and `set_owner`, for this crate only |
| `inventory::filling::Inventory::add_outfit`, `moving::Inventory::is_last_of_its_look`, `moving::PERSON_OF_PLAYER` | Private | For this crate only |
| `inventory::made_up` (tests) | Private, and one set of forms | For the tests of this crate, and `load` takes any records |

These files are outside the brief: `crates/f4-gameplay/src/inventory.rs`, `inventory/filling.rs`, `inventory/moving.rs` and `inventory/made_up.rs`. What they did before they still do.

## Where things are

Everything is in `f4_gameplay::equipment`.

- **`Dressing`** holds what somebody uses, has and is for the time of one change. It is made for each change, and its `deeds` say in order what others have to do or hear: scripts, sounds, models, magic, messages to the player, actor values.
- **`Gear`** is what has to be kept of somebody beside their inventory: what is in which slot, what waits for its model, and what the player held in single hands before something for both. Who keeps it is open: `Engine` needs one beside each inventory of somebody.
- **`putting_on`, `taking_off`**: `put_on`, `add_worn`, `take_off`, `empty`, `take_all_off`, `take_each_off`, `take_off_where`, `toggle`.
- **`queue`**: changes that wait, `do_waiting`, `put_on_waiting`, `Gear::forget`.
- **`rules`**: what keeps somebody from using something.
- **`choosing`**: the best weapon and ammunition, outfits, what somebody wears if nothing else is said, what a script wants, food.
- **`letting_go`**: dropping, losing, picking up, and being disarmed.
- **`figures`**: how much armor stops, resistances, weight, how rich one looks, whether the player carries too much.
- **`footsteps`**: which events of animations are steps, and which count in the air.

## Result

All with the owner's seven plugins and the real program. The numbers of rounds are for debug; with `F4_ALL_ROUNDS` it is twenty times as many, which passed in release.

| What | How it was compared | Result |
|---|---|---|
| Putting on, taking off, emptying a slot, toggling as menus do, the queue, scripts that dress somebody | 200 people of several races with random things, parts, conditions and marks, up to 40 steps each, with the game's own functions from `ActorEquipManager::EquipObject` down to the list of the inventory | After each step the same stacks, marks, slots, ammunition, queue and visible armor. The same deeds in the same order |
| The best weapon and ammunition, whether a weapon can be used, outfits, the usual clothes, wearing again, food | 150 people | The same |
| What is dropped, lost or picked up, and weapons struck out of hands | 200 people, up to 30 steps, with `Actor::DropObject`, `PlayerCharacter::DropObject`, `RemoveItem` of both classes, the two `PickUpObject` and `Actor::Disarm` | The same things lie in the world with the same shots, the same owners, and all of the first row |
| Protection of each piece and of all, resistances with the properties of race, class and person, weight worn, weight for each, how rich one looks | 100 people, all pieces, with perks that change each | The same bits |
| Steps | All footsteps of the plugins, and names that are none | The same |
| Sounds of taking, putting down and using | All weapons, armor, ammunition, food and books | The same. Usual sounds of a type are compared in `form_basics` |

Chance, perks, magic, damage in a second and what is asked of the body come from stand-ins that answer both alike. 16 tests beside the code need no game.

## What comes in from outside

| What | As |
|---|---|
| Whether a limb is crippled, somebody attacks or begins to, magic works for them, something has an animation for its use, food goes down, and how many shots are in a weapon | The trait `Body` |
| How much damage a weapon does in a second, and whether a race has animations for it | The trait `Judge`. `2-combat-weapons` has the first |
| Race, skin, power armor, light, whether they fight, and whether a change can wait for models | `Wearer` |
| What one sees of them now | `Shown`. Whoever reads the models keeps it |
| Two flags of slots that `f4_forms::combat::EquipSlot` does not read: for things that are held (bit 2), and that it can do without what it is made of (bit 1) | `SlotKinds`. They belong into `EquipSlot`, which is not in this brief |
| What perks make of protection and weight, and what magic costs | Functions |
| What the player can carry | A number for `is_overloaded` |
| Where dropped things lie, and whose they are there | The caller, as `notes/2-inventory.md` says |

## Decisions, with reasons

- **What happens is a list of deeds.** The original calls scripts, sounds, models and magic in the middle of a change. All of these belong to others here, and a list keeps the order that scripts can see.
- **Places are numbers, not hands.** A race can have any number of slots, and something in a slot that the race does not have still is in use (`Place::NONE`), as in the original.
- **Parts are compared as a whole.** The original compares addresses of the data that it made for a stack. Two stacks with the same parts are the same here, see below.
- **Waiting things keep the slot for which they make room**, as the original does.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Two stacks of a kind have the same parts and particulars, and only one is worn | Once one comes off, they join. Then it does not find the one that it was told, and uses what the form says without its parts | It finds the stack | Who wears one of two equal things with parts: its figures are right | `the_same_things_are_put_on_and_off` leaves it out (`is_confusing`) |
| `UnequipAll` for somebody who wears two stacks of a kind, or has a weapon out whose ammunition only stands for other things, as for the Junk Jet | It goes on from a stack or a kind that is gone by then: it leaves things on, or never ends | All comes off | Who uses the command or the function for scripts | `cannot_take_each_off` in the same test |
| Something that cannot be taken off is taken away | It goes without coming off: its magic and its slot stay in use | It comes off first | Who loses such a thing by a script | `what_cannot_be_taken_off_comes_off_when_it_is_taken_away` |
| A change waits for a stack that is gone when its turn comes | It can use things without extra data, and crashes when stacks are compared | It uses another stack of the kind, or none | Nobody | `the_same_changes_when_things_leave` leaves it out (`is_about_to_crash`) |

Found and not changed. The owner has to agree, as all of it is "feel":

- **Who drops one of several weapons or pieces of armor with parts loses what the next one would give to actor values**, even if none was worn. The loss stays.
- A lamp in the hand counts as worn on every part of the body, so that putting on armor can take the lamp off.
- Where new armor covers several parts, only the last one decides whether something that cannot be taken off is in its way.
- Things without parts are only known by their place. If stacks moved meanwhile, another one is put on.
- Who can carry less than nothing by some magic is never overloaded.
- The label by which armor for the chest gains twice as much by its condition is empty in the owner's plugins, so that it never does. The test uses another label.

## Not tested

- Using something with an animation: the stand-in says that there is none.
- How whole a piece of power armor is when it is put on, since what reads it is replaced.
- Enchantments that go when something is taken off, scrolls and spells. See below.
- The armor that one sees from far away, and the parts of robots.
- What something in the world was before, in events.

## What is not done

These rows are `todo`:

- **Spells in the hands** (`EquipSpell`, `UnequipSpell` and what they call). No spell of the game is for a hand, but mods have some.
- **Picking up as a whole** (`Actor::PickUpObject`, `PlayerCharacter::PickUpObject`): only what somebody puts on afterwards, and what the player cannot take, is here. Theft is in `crime::alarm`, and the inventory in `inventory::moving`. Who wanted to have the thing has to look for another one: that needs packages.
- **What falls at death** (`DropAddOnObjects`, `DropDogItems`), which needs bones, and **shields that one hides** (`HideShield`), which needs models.
- **Changing animations** with a weapon (`PollItemEquip`, `RequestLoadAnimationsForWeaponChange`) and the notes of the process for it.
- **Poisoning a weapon** after the player has agreed, and the reminder that they carry too much: both are for menus.
- The queue and the changed actor in **saves** (`ObjectEquipParams`).
- **Prints and sounds of steps** beyond which event is one: which foot is where, and the impact, are in the slice of impacts.
- Orders and packages that ask whether somebody has enough of something (`HasObjects`, `CheckIfHasObject`).

Slices that should follow: the two flags of `EquipSlot`; one `Gear` beside each inventory in `Engine`; who does the deeds (magic, models, scripts, sounds); picking up with packages.

## Mistakes that were planted

32 errors were planted, one at a time. The tests with the game find 24 of them, and the tests beside the code 5 more:

- **With the game:** the flag of races that hold things with crippled limbs; limbs that a slot can do without; how much ammunition is put on; the flag of weapons that are cranked; the skin as something to take off; force against what cannot be taken off, when armor is put on; the lamp that counts as armor (only over all rounds); which of two slots something comes off from; the dead, who can take off everything; weapons that stay on the back; the order of what waits; whether who has a weapon may use one that is not for players; broken armor for the head in power armor; the sign of no protection at all; armor whose condition is below 1; whether only one of a stack weighs nothing; which of two weapons that are as good; whether losing something is heard; shots that go with a weapon; actor values after dropping; grenades in the hand of somebody who is disarmed; weapons that magic made; the sound of food; the order of things at the same place.
- **Beside the code:** what comes back into the other hand; which of two cells that are as full; a dagger that changes hands; things that cost just as much as the limit; weapons that share the last bullets.

Three stay unseen, since the result is the same: that only a slot for both hands gives back what was in single hands (nothing waits for that otherwise), the parts in a change that waits (its slot says enough), and how ammunition with negative damage is compared (there is none).

The first round missed 13. The tests got more weapons for single hands and with cells, hats, skin, lamps in front of armor and other settings because of that.

## Marks in the ledger

81 lines were given to `cargo xtask mark -`: 65 functions are `ported`, 26 `merged`, 13 `dropped`, with 42,029 bytes together.

```text
ported	f4_gameplay::equipment::putting_on::Dressing::put_on crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1bcd0
ported	f4_gameplay::equipment::putting_on::Dressing::replace crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1eb50
ported	f4_gameplay::equipment::putting_on::Dressing::wanted_slot crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1cee0
ported	f4_gameplay::equipment::putting_on::Dressing::wear crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dbea80
ported	f4_gameplay::equipment::putting_on::Dressing::add_worn crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dc0530 0x140eb8e80
ported	f4_gameplay::equipment::putting_on::Dressing::hold_again crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1d250
ported	f4_gameplay::equipment::putting_on::Dressing::is_being_replaced crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1cc90
ported	f4_gameplay::equipment::putting_on::Dressing::is_hurt crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1f9b0
ported	f4_gameplay::equipment::putting_on::Dressing::has_to_wait crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140da4360
ported	f4_gameplay::equipment::putting_on::Dressing::wait_to_put_on crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140da4430
ported	f4_gameplay::equipment::putting_on::Dressing::use_in crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2c3e0
ported	f4_gameplay::equipment::putting_on::Dressing::change_values crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dd9930
ported	f4_gameplay::equipment::taking_off::Dressing::take_off crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1c0b0 0x140e203a0
ported	f4_gameplay::equipment::taking_off::Dressing::slot_in_use crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1d070
ported	f4_gameplay::equipment::taking_off::Dressing::empty crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1c390
ported	f4_gameplay::equipment::taking_off::Dressing::stop_wearing crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dbf900
ported	f4_gameplay::equipment::taking_off::Dressing::remove_worn crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dc0ea0
ported	f4_gameplay::equipment::taking_off::Dressing::stop_using crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2c630
ported	f4_gameplay::equipment::taking_off::Dressing::stop_using_all crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2c880
ported	f4_gameplay::equipment::taking_off::Dressing::tell_of_weapons crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2ca00
ported	f4_gameplay::equipment::taking_off::Dressing::take_all_off crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140d8e5c0
ported	f4_gameplay::equipment::taking_off::Dressing::take_each_off crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140d8e370
ported	f4_gameplay::equipment::taking_off::Dressing::take_off_where crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140e1c690
ported	f4_gameplay::equipment::taking_off::Dressing::toggle crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1c750
ported	f4_gameplay::equipment::rules::Dressing::obstacle crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e1cd00
ported	f4_gameplay::equipment::rules::can_use_weapon crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140d8eb70
ported	f4_gameplay::equipment::Gear::in_slot crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2bf70 0x140e2c220
ported	f4_gameplay::equipment::Gear::at crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e2c100
ported	f4_gameplay::equipment::queue::Gear::wait crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140da4540 0x140e70bc0
ported	f4_gameplay::equipment::queue::Gear::forget crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140e70d50
ported	f4_gameplay::equipment::queue::Dressing::do_waiting crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e708a0
ported	f4_gameplay::equipment::queue::Dressing::put_on_waiting crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140e70a60
ported	f4_gameplay::equipment::choosing::Dressing::obey_script crates/f4-oracle/tests/equipment/changes.rs::the_same_things_are_put_on_and_off	0x140dba020
ported	f4_gameplay::equipment::choosing::best_weapon crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x1403ff8a0
ported	f4_gameplay::equipment::choosing::best_ammo crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x1403ff5c0
ported	f4_gameplay::equipment::choosing::first_food crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140d8e180
ported	f4_gameplay::equipment::choosing::Dressing::take_best_weapon crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140d8e290
ported	f4_gameplay::equipment::choosing::Dressing::wear_outfit crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140dc0310
ported	f4_gameplay::equipment::choosing::Dressing::wear_usual crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140dba9e0
ported	f4_gameplay::equipment::choosing::Dressing::wear_again crates/f4-oracle/tests/equipment/choices.rs::people_choose_the_same	0x140d8e400
ported	f4_gameplay::equipment::figures::Protection::of_piece crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d97160
ported	f4_gameplay::equipment::figures::Protection::of_worn crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d97050
ported	f4_gameplay::equipment::figures::Protection::desirability crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d8e540
ported	f4_gameplay::equipment::figures::resistances crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140ca6040
ported	f4_gameplay::equipment::figures::weight_worn crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140dc3f20
ported	f4_gameplay::equipment::figures::weight_for crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d8e930
ported	f4_gameplay::equipment::figures::Clothing::impression crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d8a290
ported	f4_gameplay::equipment::figures::is_overloaded crates/f4-gameplay/src/equipment/tests.rs::whole_numbers_decide_who_carries_too_much	0x140d87240
ported	f4_gameplay::equipment::figures::reach_unarmed crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140d89a10
ported	f4_gameplay::equipment::choosing::unarmed crates/f4-oracle/tests/equipment/figures.rs::what_is_worn_does_the_same	0x140662120 0x140dffd80
ported	f4_gameplay::equipment::footsteps::StepEvents::find crates/f4-oracle/tests/equipment/figures.rs::the_same_events_are_steps	0x140e8f510
ported	f4_gameplay::equipment::footsteps::StepEvents::is_step crates/f4-oracle/tests/equipment/figures.rs::the_same_events_are_steps	0x140e8f4d0
ported	f4_gameplay::equipment::footsteps::StepEvents::is_step_in_air crates/f4-oracle/tests/equipment/figures.rs::the_same_events_are_steps	0x140e8f4f0
ported	f4_gameplay::equipment::letting_go::Dressing::lose crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140dadd90
ported	f4_gameplay::equipment::letting_go::Dressing::drop crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140d8ee10
ported	f4_gameplay::equipment::letting_go::Dressing::player_drops crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140e9eca0
ported	f4_gameplay::equipment::putting_on::Dressing::load_from_inventory crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140dfdf90
ported	f4_gameplay::equipment::letting_go::Dressing::can_be_disarmed crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140d8fc20
ported	f4_gameplay::equipment::letting_go::Dressing::disarm crates/f4-oracle/tests/equipment/leaving.rs::the_same_changes_when_things_leave	0x140d8fd20
ported	f4_gameplay::equipment::Noise::sound crates/f4-oracle/tests/equipment/figures.rs::things_sound_the_same	0x140d70ab0
merged	0x140e1bcd0	0x140e1d6d0 0x140e1f7d0
merged	0x140e1c0b0	0x140e1d780
merged	0x140d8e370	0x140dde860 0x140e1fc90
merged	0x140e1d070	0x140e1f260 0x140e1fd50
merged	0x140e1c690	0x140e20840
merged	0x140d8e5c0	0x140dd2c20
merged	0x140dba020	0x140dd2380
merged	0x140dba9e0	0x140dd1cc0
merged	0x140dc0310	0x140de5eb0 0x140de5f50 0x140dd6830
merged	0x140d8e180	0x140dd4410 0x140dd6410
merged	0x140d97050	0x140dd83e0 0x140de1c10 0x140def1c0 0x140df4010
merged	0x140dc3f20	0x140de5c60
merged	0x140d8a290	0x140de6400
merged	0x140dadd90	0x140dd22f0
merged	0x140d8fd20	0x140dc74e0
merged	0x140d8fc20	0x140dc7390 0x140dd7d30
dropped	nobody registers for events of what somebody puts on: what others have to hear is the list f4_gameplay::equipment::Dressing::deeds	0x140d6d9d0 0x140d6da00 0x140d6dbb0 0x140d6dbe0 0x140dc5f30 0x140dc5fd0 0x140dc60e0 0x140e79aa0 0x140e79ae0
dropped	only forgets a sum that the original keeps; f4_gameplay::equipment::figures::Protection works it out when it is asked	0x140d8edd0
dropped	the lock of a list that only one owner changes here	0x140e7ace0
dropped	gives a list that is the public field f4_gameplay::equipment::Gear::in_use	0x140e7ad00
dropped	empties a list that is the public field f4_gameplay::equipment::Gear::waiting	0x140e70e40
```
