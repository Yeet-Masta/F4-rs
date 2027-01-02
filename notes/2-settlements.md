# 2-settlements: the rules of a workshop

Dependencies: none that is new to the workspace. `f4-gameplay` uses `f4-core`, `f4-formats` and `glam` now, and `f4-oracle` uses `f4-gameplay` in tests. This needs `2-extra-data` (pull request 29) for `PowerLink`.

Everything is in `f4_gameplay::settlement`, by subject: `power`, `resources`, `building`, `snapping`, `placement`.

## Result

The game's own functions run in the test process (C1) on references, lists and grids that the game made itself. Cases are made up.

| What | How it was compared | Result |
|---|---|---|
| Grids of power | Settlements of 2 to 13 things, 40 changes each: wires laid and taken away, things removed, switched, broken and repaired, all six kinds of logic gates, things that share power when snapped. After each change: all lines of all grids in their order, what they give and take, what has power, what each gate does, who is told. 8,000 settlements | The same but for the three changes below |
| Saves of grids | What the game writes for a grid, and what it makes of it again, also of old saves without sums | The same |
| Power without wires | The same, with lamps and radiators that come, move and go. What the world of physics finds near them is made up | The same |
| Food, water, safety, beds and all other resources | Settlements of 1 to 11 things and people, with workers, beds, turrets, dead and broken things | The same sums and losses, the same that is missing, the same rating of power |
| Happiness, beds, jobs, damage, and when it is added up again | Any numbers | The same |
| How full a settlement is, costs of repairs, experience, waiting after building, how often something can be built, scrap, what is stored | Any numbers, with other settings | The same |
| Snapping to points, sides of wires, the grid to lay things on | Made-up meshes and names | The same points. Places to 0.001 units and angles to 0.01, as the game has approximations of square roots |
| Where one can build, what needs dirt or water, room around turrets and plants, length of wires, how much they sag | Borders of all five shapes made by the game, water from cells and from placed bodies | The same answer and the same reason |

## What changes over days comes from scripts

The brief also asks for happiness by day, caravans, attacks that end without the player, and who is sent to work where. **None of that is in the program.** No function of the executable does it. It is in two compiled scripts of the owner's game, `WorkshopScript` and `WorkshopParentScript`. HANDOFF.md says that scripts run as they are, and mods replace these two often. So there is no second version of them in Rust, and **"the same change over days" was not tested as a whole**. What speaks for it:

- `1-vm` compared the functions of all scripts of the owner with the game's own machine, one by one. The functions of the game were not there, so a whole day was not.
- All that these scripts ask the engine for about a settlement is here, and is compared: the sums, what is lost, what is missing, whether resources are still being added up, who has power, and the damage to a resource.

A test of whole days needs the script functions of references, actor values, locations and workshops. It should follow as soon as those are there: run `DailyUpdate` of both machines on the same settlement.

## What others have to give

- `power::Things`, a trait: a thing by its number (`Thing`: what it gives and takes, its keywords as yes or no, its gate, its place and size), and its `PowerLink`s, which `f4_world` has.
- `placement::Border`, a trait: whether a border is switched off, and whether a place is in it. `f4_ai` can test shapes already, so there is no second version here.
- As plain numbers: what physics finds near a radiator or at a place, the height of water, whether there is dirt, values of actors, triangles and meshes of a model, perks for scrap.
- What comes back: `Change` lists what got power, lost it, and what gates do. Whoever gets it tells scripts and animations.

## Decisions, with reasons

- **`power::table` is a hash table with the original's order.** If there is too little power, the order decides which lamp stays dark. The original goes through its hash tables, so a loaded settlement would look different with any other order.
- **Everything is asked by number when it is needed**, as things can leave the world while their grid stays.
- **The game stores the sums of resources as actor values of the workbench.** Here `add_up` gives them back as a map, and whoever has the actor values writes them.
- **Radiators that lose several lamps at once** let go of them by number. The original goes by their places in memory.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A second wire between the same two things, when their grid falls apart | Is forgotten at one end only. The game can crash at the next change | Is forgotten at both ends | Nobody, but for the crash | `the_game_forgets_a_second_line_at_one_end_only` in `crates/f4-oracle/tests/settlements/power.rs` |
| Power comes to a logic gate without an input while another gate has one | Reads memory that was never written | The gate has no inputs | Gates without an input can act differently, and always the same now | None, as the original has no fixed answer |
| Logic gates that wait for each other | The answer depends on where they are in memory, and can change with each start | Always the same answer, one of the original's | Circles of gates | `grids_have_the_same_lines_and_power` in the same file, which looks for the answer at other places in memory |

Found and not changed:

- A grid falls apart although there is a second wire between the two things that were disconnected.
- A second line between the same two things is lost in saves.
- If something that gets power without a wire moves away, power does not flow anew for what it was connected to, until something else changes.
- Gates that give up waiting are meant to take open switches for off too. The original asks the reference and not its base whether it is a switch, which is never so.
- Places below 0 on the grid to lay things on are rounded towards 0, places above it to the nearest step.
- The balance of power in the menu stops at the first grid with nothing left over. Later grids do not count.
- The reason why something cannot stand where there is no known ground stays the one of the picture before. Here it is that it needs dirt.

## Not done, or not tested

- Whether things are on dirt, floating, or in each other: this needs the world of physics. `IsLocationValid` stays `todo` for that reason, though its rules for water and borders are here and compared.
- `EstablishTerminalLinks`: which terminal opens which door, through wires. It sets links of references, and needs all things of a settlement.
- Which settlements share what they have because a caravan goes between them (`AddOtherContainers`): it needs links between locations.
- What may be stored, scrapped or selected: this is asked by the menu, and needs recipes with conditions.
- Repairing, and laying wires that follow moved things: they change references, bodies and animations.
- Whether a turret or anything else gets power in time: nobody reads `Change` yet.

## Planted errors

47 errors in the shipped code, one at a time, with 1,000 cases for each test. 39 were found at once. Of the other eight:

- Five are found since the tests look closer at the edges of areas, at points with equal names and at second lines.
- The balance of power that goes on behind a grid with nothing left over is found by the test of resources, which had not been run for it.
- A gate `Xnor` that is off without inputs is found with 3,000 settlements, and by a unit test.
- The last one showed that `Table::extract` had a condition that changes nothing, so it is gone.

## Ledger

90 rows of `shared-misc`, by `cargo xtask mark -`, with tabs between the columns. No rule for many rows at once was used.

```
ported	f4_gameplay::settlement::power::network::Network::remove crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f69c0
ported	f4_gameplay::settlement::power::network::Network::connect crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f6e20
ported	f4_gameplay::settlement::power::network::Network::disconnect crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f7440 0x1401f8550
ported	f4_gameplay::settlement::power::network::Network::is_wired crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f77d0
ported	f4_gameplay::settlement::power::network::Network::is_powered crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f7840
ported	f4_gameplay::settlement::power::network::Network::grid crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401f7950 0x1401f79f0
ported	f4_gameplay::settlement::power::network::Network::connect_receiver crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x1401f7a90 0x140242040 0x140202d30
ported	f4_gameplay::settlement::power::network::Network::connect_without_wire crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x140203c80
ported	f4_gameplay::settlement::power::network::Network::connect_radiator crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x1401f6890 0x140201a60
ported	f4_gameplay::settlement::power::network::Network::move_thing crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x140201b10
ported	f4_gameplay::settlement::power::Thing::is_receiver crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x1401fc140
ported	f4_gameplay::settlement::power::Thing::stops_power crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401fc360
ported	f4_gameplay::settlement::power::Thing::is_generator crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140201210
ported	f4_gameplay::settlement::power::Thing::reaches crates/f4-oracle/tests/settlements/power.rs::power_without_wires_reaches_the_same_things	0x140201930
ported	f4_gameplay::settlement::power::Gate::is_on crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401fc230
ported	f4_gameplay::settlement::power::Gate::from_value crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1401fc2e0
ported	f4_gameplay::settlement::power::is_at_output crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140201290
ported	f4_gameplay::settlement::power::grid::Grid::add crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14023f150
ported	f4_gameplay::settlement::power::grid::Grid::remove_end crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14024a7f0
ported	f4_gameplay::settlement::power::grid::Grid::side_without crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140245490 0x140241670
ported	f4_gameplay::settlement::power::grid::Grid::split crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14024cf40
ported	f4_gameplay::settlement::power::grid::Grid::merge crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140244f90 0x140202050
ported	f4_gameplay::settlement::power::grid::Grid::contains crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140241910
ported	f4_gameplay::settlement::power::grid::Grid::is_wired crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14023fc00
ported	f4_gameplay::settlement::power::grid::Grid::update crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140242160
ported	f4_gameplay::settlement::power::grid::Grid::restore crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140244dc0 0x1402443d0
ported	f4_gameplay::settlement::power::grid::Grid::saved_lines crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14024b620 0x140241610 0x1402030e0 0x140203630
ported	f4_gameplay::settlement::power::flow::flow crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140242360
ported	f4_gameplay::settlement::power::flow::Flow::begin crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140202550
ported	f4_gameplay::settlement::power::flow::Flow::give_up_waiting crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140202b50
ported	f4_gameplay::settlement::power::flow::Flow::goes_to crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1402029c0
ported	f4_gameplay::settlement::power::table::Table::insert crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x14022a800 0x14022aae0
ported	f4_gameplay::settlement::resources::add_up crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x1401f5d40 0x14023cc30
ported	f4_gameplay::settlement::resources::Member::has_resources crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x1401f3000
ported	f4_gameplay::settlement::resources::Producer::can_produce crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x1401f6290
ported	f4_gameplay::settlement::resources::PowerRating::new crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x1401f6170 0x1401eeab0
ported	f4_gameplay::settlement::resources::resource_damage crates/f4-oracle/tests/settlements/resources.rs::damage_counts_the_same	0x1401f6490
ported	f4_gameplay::settlement::resources::Supply::has_enough_beds crates/f4-oracle/tests/settlements/resources.rs::people_feel_the_same	0x1402101a0
ported	f4_gameplay::settlement::resources::happiness_trend crates/f4-oracle/tests/settlements/resources.rs::people_feel_the_same	0x1401ee9d0
ported	f4_gameplay::settlement::resources::Job::of crates/f4-oracle/tests/settlements/resources.rs::people_have_the_same_jobs	0x1401ee5a0
ported	f4_gameplay::settlement::resources::Waiting::add crates/f4-oracle/tests/settlements/resources.rs::settlements_wait_for_the_same_time	0x14020e320
ported	f4_gameplay::settlement::resources::Waiting::contains crates/f4-oracle/tests/settlements/resources.rs::settlements_wait_for_the_same_time	0x1401f5c70
ported	f4_gameplay::settlement::resources::Waiting::pass crates/f4-oracle/tests/settlements/resources.rs::settlements_wait_for_the_same_time	0x14020e390
ported	f4_gameplay::settlement::building::Size::part_of crates/f4-oracle/tests/settlements/building.rs::settlements_are_as_full	0x1401ee770
ported	f4_gameplay::settlement::building::Size::add crates/f4-oracle/tests/settlements/building.rs::sizes_add_up_the_same	0x1402050f0
ported	f4_gameplay::settlement::building::Size::remove crates/f4-oracle/tests/settlements/building.rs::sizes_add_up_the_same	0x140205250
ported	f4_gameplay::settlement::building::RepairCosts::count crates/f4-oracle/tests/settlements/building.rs::repairs_cost_the_same	0x1401fb000
ported	f4_gameplay::settlement::building::BuildingExperience::points crates/f4-oracle/tests/settlements/building.rs::building_teaches_the_same	0x1401fc400
ported	f4_gameplay::settlement::building::possible_count crates/f4-oracle/tests/settlements/building.rs::as_many_can_be_built	0x1401fc7d0
ported	f4_gameplay::settlement::building::scrap crates/f4-oracle/tests/settlements/building.rs::scrap_is_the_same	0x1401f5540
ported	f4_gameplay::settlement::building::BuildingPause::after crates/f4-oracle/tests/settlements/building.rs::one_waits_as_long_after_building	0x140204d90
ported	f4_gameplay::settlement::building::Stored::add crates/f4-oracle/tests/settlements/building.rs::stored_things_are_the_same	0x1401f7bf0
ported	f4_gameplay::settlement::building::Stored::take crates/f4-oracle/tests/settlements/building.rs::stored_things_are_the_same	0x1401f7e50
ported	f4_gameplay::settlement::snapping::names_fit crates/f4-oracle/tests/settlements/snapping.rs::the_same_names_fit	0x1401fec90
ported	f4_gameplay::settlement::snapping::Point::is_for_parts crates/f4-oracle/tests/settlements/snapping.rs::the_same_points_are_for_parts	0x1401fc4e0
ported	f4_gameplay::settlement::snapping::closest_side crates/f4-oracle/tests/settlements/snapping.rs::wires_go_to_the_same_side	0x140200590
ported	f4_gameplay::settlement::snapping::Matches::look_at crates/f4-oracle/tests/settlements/snapping.rs::parts_snap_to_the_same_points	0x1402142b0
ported	f4_gameplay::settlement::snapping::snap_to_grid crates/f4-oracle/tests/settlements/snapping.rs::grids_are_the_same	0x140209c20
ported	f4_gameplay::settlement::placement::AreaLimits::contains crates/f4-oracle/tests/settlements/placement.rs::the_same_places_are_in_a_settlement	0x1401f47c0 0x14023cb70
ported	f4_gameplay::settlement::placement::Ground::of_thing crates/f4-oracle/tests/settlements/placement.rs::things_need_the_same_ground	0x140217150
ported	f4_gameplay::settlement::placement::ClearLimits::radius crates/f4-oracle/tests/settlements/placement.rs::the_same_things_keep_room_clear	0x140205540
ported	f4_gameplay::settlement::placement::WireLimits::problem crates/f4-oracle/tests/settlements/placement.rs::the_same_wires_are_fine	0x1401fbf00
ported	f4_gameplay::settlement::placement::WireLimits::reaches crates/f4-oracle/tests/settlements/placement.rs::wires_reach_as_far	0x140214e10
ported	f4_gameplay::settlement::placement::WireLimits::slack crates/f4-oracle/tests/settlements/placement.rs::wires_sag_the_same	0x1401fff50
dropped	takes grids apart in memory; Rust does that by itself	0x140221a40 0x14021f580 0x14023a900 0x14023dff0 0x140229af0 0x140229c70 0x140229d30 0x140239b10 0x14023da10 0x14023d9c0 0x1401f67e0
```
