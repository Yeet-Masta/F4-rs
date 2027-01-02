# 2-menu-workshop: wires, looking, and what the menu wants (U29)

No new dependency. The branch began at `claude/2-train15`, with `claude/2-menu-build` merged.

## Two briefs for the same menus

`briefs/2-menu-workshop.md` asks for `WorkshopMenu` and `Workshop_CaravanMenu`, and so does `briefs/2-menu-build.md`, which was nearly done when this task began. Both menus are in `claude/2-menu-build`, with their proof in `tests/menu_build`, and **were not written a second time**. Nothing of that branch is changed here. This task has what only its own brief asks for: the three files below.

## What is there

All in `f4_gameplay::settlement::placing`:

| File | What |
|---|---|
| `looking` | `look` finds what the player looks at: something to choose (`Glance::Choose`), an end for a wire (`Connect`), or a neighbor on the grid (`Beside`). `Choice` says what can be chosen |
| `wire` | `Laying`: a wire whose first end is fixed. `aim` takes what the player looks at, `frame` says how it hangs, what its sparks do and what is wrong, `fix` fixes an end, `take_up` and `put_back` are for a wire that hangs already. `goes_through_things` goes for the wires of moved things too |
| `hands` | `Hands`: what the player holds or looks at. Each wish of the menu is a function that gives a list of `Request`s |

## How the menu and this fit together

`f4-ui` does not know `f4-gameplay`, so the `Host` of the menu belongs to the running game. For each `Deed` it calls this, and then fulfills the requests in their order:

| `Deed` | Here |
|---|---|
| `ToggleBuilding` | `Hands::toggle_building` |
| `PutBack` | `Hands::put_back` |
| `Move` | `Hands::take_or_put`. For a wire, `Hands::take_wire` with its two ends right after it is taken |
| `TakeAll` | `expand`, and `Hands::take_all` if that gave something. Otherwise `Load::of` |
| `HoldNext` | `Hands::hold_next` |
| `BeginWire` | `Hands::begin_wire` |
| `Forget` | `Hands::forget` |
| `Host::build` | `Hands::build`. It worked unless there is a `Request::Refuse` or nothing |
| `ResetOffset`, `Recenter`, `Shift`, `Turn`, `KeepPlace` | `Hold::default().offset`, and `recenter`, `pan` and `lift`, `turn`, `set_level` of `Placing::hold` |
| `Situation::IS_BUILDING`, `IS_MOVING` | `Hands::is_building`, `is_moving` |
| `HAS_WIRE_END`, `HAS_CONNECTION` | `Laying::start`, `Laying::goal` |
| `CAN_PLACE` | `Picture::problem` is none for wires, `Placing::obstacle` for the rest |

In each picture: if `looks_to_choose`, `look` with `Choose`, `look_at` and `Laying::glance`; then if `looks_to_connect`, `look` with `Connect` and `aim`; then `Placing::frame` or `Laying::frame`. `aim` and `glance` say when the menu has to be told (`workshop::looked`).

## What others have to give

- `judge` for `look`: whether a thing is a marker, an area or the player (`Met::Nothing`), and whether it is what is looked for. For a movable part that is linked to a plant, it is the plant. What has the keyword `WorkshopBlockInteraction` is `Met::Other`.
- `Connections`: power and wires, which `settlement::power::network::Network` and `settlement::wires::are_wired` answer.
- What a wire is made of (`shown`), and its model. Building that from `Hung` is not there yet.
- The sparks themselves (`PowerSparks`), the two sounds of a wire, and the colors: what a wire can lead to is shown anew at `Request::BeginWire` and when a wire is fine again, and the wire is red while it has a problem other than a missing second end.

## Proof

C1, in `crates/f4-oracle/tests/menu_workshop`. 24 meshes of the owner stand in the game's Havok and in `f4_physics::Engine`, as in `settlement_placing`, whose stage is used. It needs the profile `meshes` besides those of the brief.

LOOKS

- `wires_are_laid_the_same`: 250 settlements, 5,000 pictures of the game's whole `Workshop::Update` with a wire, with the choice of its end before and the click after: place, length, sag, sparks, reason, ends, sides, and when the menu is told. **All the same.** Every reason that a wire can have comes more than 350 times.
- `a_look_finds_the_same_side`, `wires_can_lead_to_the_same_things`, `the_same_things_can_be_chosen`: all the same, the last two for every combination.
- `wishes_change_the_same`: 120 players with 25 wishes each, in the order of chance. After each one: what is made, deleted, taken up, moved, built, begun and refused, in this order; what is held; whether the player builds or moves; both ends of the wire; and what they look for next.

What is made up: points are called as those for wires are, who has power, which wires are there, and the thing that stands for the body of the wire.

PLANTS

## Not tested

- Where the ends of a wire go if it is deleted before it is done: the stand-in for `DestroyItem` forgets them as the C++ of `FinishDestroyItem` does, and the real function did not run.
- The body of a real wire, which the game makes from its curve.
- `Hands` with everything that touches a thing (`is_group`), beyond what `settlement_placing` and `settlement_placing_steps` compare of it.
- The table above: no `Host` in the game uses it yet.

## Decisions

- **`Hands` gives requests and changes nothing else**, as `steps` and `session` do.
- **`Surroundings` stays as it is.** What only looking needs comes as a function, `judge`.
- **The reason of a wire is `placement::Problem`**, which `WireLimits::problem` had already.

## Rows for CHANGES.md

None: everything here does as the original does.

Found and not changed:

- If the player takes up a wire, walks so far away that it is too long, and puts it back, it is refused like any other wire that is too long. It then hangs where it was, without leading anywhere.
- A wire that only just touches a joined mesh counts as going through it, except in soft ground. Things count at any depth.
- While every side of a gate is taken, looking at it leaves the wire at what it led to before.

## Ledger

MARKS

`Workshop::Update` stays `todo`: `session`, `placing::Placing::frame` and `placing::wire::Laying::frame` have its parts now, and nothing joins them yet. `FindMagnetismRefrenceAlongLook::IsValid` stays `todo`, as `judge` has to say that.

## Slices that should follow

1. The `Host` of `WorkshopMenu` in the running game, with the table above.
2. The curve of a wire, its body and its model, from `Hung`.
