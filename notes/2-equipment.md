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
| Putting on, taking off, emptying a slot, toggling as menus do, the queue, scripts that dress somebody | 250 people of all races with random things, parts, conditions and marks, up to 40 steps each, with the game's own functions from `ActorEquipManager::EquipObject` down to the list of the inventory | After each step the same stacks, marks, slots, ammunition, queue and visible armor. The same deeds in the same order |
| The best weapon and ammunition, whether a weapon can be used, outfits, the usual clothes, wearing again, food | 200 people | The same |
| What is dropped, lost or picked up, and weapons struck out of hands | 250 people, up to 30 steps, with `Actor::DropObject`, `PlayerCharacter::DropObject`, `RemoveItem` of both classes, the two `PickUpObject` and `Actor::Disarm` | The same things lie in the world with the same shots, the same owners, and all of the first row |
| Protection of each piece and of all, resistances with the properties of race, class and person, weight worn, weight for each, how rich one looks | 100 people, all pieces, with perks that change each | The same bits |
| Steps | All 400 or so footsteps of the plugins, and names that are none | The same |
| Sounds of taking, putting down and using | All weapons, armor, ammunition, food and books | The same. Usual sounds of a type are compared in `form_basics` |

Chance, perks, magic, damage in a second and what is asked of the body come from stand-ins that answer both alike. 11 tests beside the code need no game.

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
| `UnequipAll` for somebody who wears two stacks of a kind | It goes on from a stack that is gone by then: it leaves things on, or never ends | All comes off | Who uses the command or the function for scripts | `wears_two_of_a_kind` in the same test |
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

@@PLANTED@@

## Marks in the ledger

@@MARKS@@
