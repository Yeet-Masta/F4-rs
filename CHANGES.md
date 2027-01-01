# Changes from the original

Where this program behaves differently from Fallout 4 on purpose. The rules are in section 3 of [HANDOFF.md](HANDOFF.md). Newest last.

Every difference made from 31 December 2026 on gets a row. Of the older ones only three are here; DECISIONS.md has more, such as errors where the original crashes or never ends.

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Angles of an object that points straight up or down | Gives the angles of another rotation, in all orders but `Xzy` | Gives the right ones | Objects at exactly a quarter turn. No data is known to depend on it | `angles_of_rotations` in `crates/f4-oracle/tests/maths.rs` |
| Archived files with letters outside ASCII in their names | Cannot find three voice files of its own archives | Finds them | Three lines of speech are heard | `every_archive_is_used_up_and_finds_its_files` in `crates/f4-oracle/tests/archives.rs` |
| `atan2`, reciprocal square roots and sines | Approximations and tables: off by up to 0.00002, 1.2 % and one of 512 steps | The ordinary functions. `rotation::blend` stays approximate, as every animation uses it | Nobody, as far as known | `crates/f4-oracle/tests/maths.rs`, each with its tolerance |
| What throws shadows of the sun from above or below what the camera sees | Is chosen with its own volumes around the camera's view | Is all that is between the sun and what the camera sees | Shadows of far things could be there that the original leaves out. None is known | `the_sun_throws_shadows` in `crates/f4-oracle/tests/drawing/shadows.rs` |
| Lamps that do not shine on water, if they are among its first six | Leaves what was in the buffer before in their place, so the water may reflect another lamp | They have no light there | Water near such lamps could lose a reflection that was never meant | `places_and_lamps_match` in `crates/f4-oracle/tests/layers/water.rs`, `still_water_looks_as_computed` in `crates/f4-oracle/tests/drawing/water.rs` |
| Lamps with a shadow and a cone that never fade | Are always off: it takes them for too far away | Are on, however far away | There are three: the projector of the Starlight Drive-In lights its screen, and two windows of the Museum of Freedom in Concord are lit | `far_lamps_with_shadows_are_gone` in `crates/f4-render/src/shadow_pass.rs` |
| How much lights change the color of an effect, if its file says more than 1 | Keeps the lowest byte, so that 1.5 becomes 0.49 | Is 1 at most, and 0 at least | Two materials with 1.5 are lit fully | `lights_change_all_of_a_color_at_most` in `crates/f4-render/src/effect_pass/look.rs` |
| What a favor costs, if the weight for looking at the same thing follows it in the file | Takes the weight for the cost | Keeps both | Two things in the game have both, and the cost last, so nothing changes for them | `changed_placed_things_mean_the_same` in `crates/f4-oracle/tests/record_values/placed.rs` |
| The face of somebody who says a line, if the plugin defines that face itself | Takes the number in the file for one of the load order, and finds a wrong face or none | Finds the face | Lines of mods with faces of their own. All real ones are from the first plugin | `faces_of_answers_can_be_of_any_plugin` in `crates/f4-oracle/tests/record_values/dialogue.rs` |
| Leveled lists with more than 255 entries | Forgets all entries at the 256th, and goes on with the rest | Keeps them all | Loot and enemies of mods with such lists. The longest in the game has 131 | `leveled_lists_can_be_long` in `crates/f4-oracle/tests/record_values/leveled.rs` |
| The order of the components of an item, if the file says more places than there are components | Writes 0 over the last one | Leaves out those that are too many | Nobody, as far as known | `too_many_places_of_components_do_no_harm` in `crates/f4-oracle/tests/record_values/leveled.rs` |
| Land with a layer of ground behind a missing one | Draws that layer with the amounts of another one | Draws it with its own | Land of mods with such gaps. The game has none | `missing_layers_do_not_matter` in `crates/f4-scene/src/land.rs` |
| Where the middle of land is, if its first point is the highest one | Overlooks that point | Takes the real middle | Nobody: heights count from there. Land that only falls had none, and lost all its heights | `the_first_point_of_land_can_be_the_highest` in `crates/f4-oracle/tests/record_values/land.rs` |
| How high the highest thing around a place is, west or south of the middle of the world | Takes the other half of the cell | Takes the right one, as in the files. The heights of single cells there confirm it | What flies could keep another distance from the ground | `worlds_mean_the_same` in `crates/f4-oracle/tests/record_values/worlds.rs`, `halves_of_cells_are_where_they_are` in `crates/f4-forms/src/world.rs` |
| The sun in the very moment in which it starts to appear, and in the one in which it is gone | Is there completely | Is not there yet, or no more | One bright picture at most | `the_sun_appears_slowly` in `crates/f4-scene/src/sky.rs` |
| Forms in a save with a number from 0x400000 on, of the first plugin or made by the game | Drops a bit of the number, and finds another form after loading | Puts them into the list of numbers of the save, as those of other plugins | Long games that made more than four million things, if there are any. Not compared with the game yet | `what_does_not_fit_into_22_bits_is_in_the_list` in `crates/f4-save/src/buffer.rs` |

## Found, and not changed yet

What these are meant to do is not certain, and no file of the owner has them, so nothing could show whether a fix is right.

| What | Why it waits |
|---|---|
| Actor values of armor (`AVMG`) in versions before 0x5e: the original takes them for numbers with a fraction, while it converts whole numbers everywhere else | The old files may really have had fractions there |
| The place of a marker of furniture (`ENAM`): the original forgets it at once, and the fields behind it change the first marker | 36 real ones have it, but a complete list (`SNAM`) replaces all markers behind it |
| Numbers of forms in scripts of the oldest format: the original does not turn them into those of the load order | What scripts do is locked. All real scripts have a newer format |

## Kept for good

Mistakes that mods may rely on:

- What `*` and `?` match in patterns (`f4_core::wildcard`), and which paths count as being in a folder (`in_folder`).
- What stays of a record if a later plugin replaces it without saying it: the decal of an impact, the message of a key, how somebody looks from far away, and the sliders, body textures and hair colors of a race. Each `FormType::again` says what. A mod can look right only because of that.
- What is not a number equals every number in conditions (`Comparison::holds`).
