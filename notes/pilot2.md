# Second pilot

What works in a cloud session of the environment `F4`, measured on 1 January 2027 at `5ed38ad`: 4 CPUs, 15 GiB RAM, no swap, 59 GB free disk, kernel `6.18.44-fc-v5796`. No code was changed.

| Question | Answer | Time |
|---|---|---|
| Did the setup script work? | Yes: Clang and `llvm-objdump` 21.1.8, llvmpipe on Mesa 25.2.8 (Vulkan 1.4.318), `nightly-2026-12-30` with the Windows target. But the environment runs an older version of the script (problem 1) | done before the session |
| Are `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0` set? | Both | |
| Submodule | 794 MB of files, 612 MB in `.git/modules` | 79 s, beside the downloads |
| `assets.py fetch` of `exe`, `plugins`, `base` | Works, hashes right; 57 GB free afterwards | 2 s, 27 s, 42 s for 0.07, 0.52, 0.93 GB: 19 to 33 MB/s |
| `meshes`, 3.37 GB | Works, hashes right; 53 GB free afterwards | 77 s, 44 MB/s, beside the compiler |
| More profiles, for the failed tests | `dlc` and `sound`, 8.8 GB; then all textures, 18.9 GB, with three fetches side by side. With everything but `pdb` and `saves`, and one release build, 26 GB are free | 257 s, 34 MB/s; 276 s, 68 MB/s |
| `cargo xtask oracle` | Works: 174 of 174 functions | 4 s |
| Build of all tests, release, empty target | Works; whole machine 3.5 GB at most | 170 s, beside other work; `-p f4-oracle` alone then builds 45 s more (problem 4) |
| **Does the executable map to 0x140000000 and run?** | **Yes.** `game` passes: the executable is mapped to its address and constructs its globals with its own code. The kernel refuses nothing | 0.1 s |
| All tests of the release build, each in a process of its own, 4 at a time | 234 processes: 350 tests passed, 16 failed, none reached the limit of 10 minutes. 15 of the 16 lack files, 1 lacks wine and Proton. With all files, those 15 pass too. Tables below | 111 s; whole machine 3.1 GB at most |
| Documentation tests, release | 6 passed | 1 s after the build |
| Drawing tests on llvmpipe | They run and agree. `drawing`: 23 of 24 pass, also with llvmpipe as the only driver; the last passes with `dlc`. `layers` 11, `lights` 2, `sky` 2: all pass, without a graphics device. `shader_results` fails, as it needs wine and Proton | 32 s the slowest |
| `src.py 0x141d24ad0` | Runs, but prints only the name of the source file, not the function (problem 3) | 0.8 s |
| `dis.sh 0x140001000 64` | Works | 0.1 s |
| `refs.py` | Works: 269,826 functions, 670,202 references | 4 s |

"Whole machine" is the most anonymous memory of all processes together, read twice a second.

## Test programs, release

With `exe`, `plugins`, `base` and `meshes`. Times are of the slowest process, with four side by side.

| Program | Passed | Failed | What the failed ones need | Slowest process | Largest process |
|---|---:|---:|---|---:|---:|
| `archives` | 5 | 0 |  | 13.9 s | 1312 MB |
| `combat_formulas` | 14 | 0 |  | 0.2 s | 129 MB |
| `combined` | 1 | 2 | `dlc`; `dlc` and textures | 18.4 s | 141 MB |
| `crc` | 3 | 0 |  | 0.1 s | 130 MB |
| `drawing` | 23 | 1 | `dlc` | 31.7 s | 1006 MB |
| `f4` (unit tests) | 5 | 0 |  | 0.0 s | 2 MB |
| `f4_core` (unit tests) | 45 | 0 |  | 0.1 s | 3 MB |
| `f4_formats` (unit tests) | 31 | 0 |  | 0.1 s | 4 MB |
| `f4_forms` (unit tests) | 15 | 0 |  | 0.0 s | 4 MB |
| `f4_platform` (unit tests) | 2 | 0 |  | 0.0 s | 3 MB |
| `f4_render` (unit tests) | 12 | 0 |  | 0.0 s | 3 MB |
| `f4_scene` (unit tests) | 24 | 0 |  | 0.1 s | 5 MB |
| `faces` | 1 | 2 | `sound`; `dlc` and `sound` | 0.3 s | 85 MB |
| `files` | 1 | 1 | `dlc` | 1.3 s | 163 MB |
| `finish` | 5 | 0 |  | 0.1 s | 129 MB |
| `forms` | 0 | 3 | `dlc` | 2.6 s | 806 MB |
| `frames` | 2 | 0 |  | 0.1 s | 129 MB |
| `game` | 1 | 0 |  | 0.2 s | 128 MB |
| `gameplay_formulas` | 18 | 0 |  | 0.6 s | 129 MB |
| `kinds` | 1 | 0 |  | 0.2 s | 64 MB |
| `land` | 3 | 0 |  | 19.2 s | 797 MB |
| `layers` | 11 | 0 |  | 1.2 s | 190 MB |
| `lights` | 2 | 0 |  | 0.4 s | 243 MB |
| `load_order` | 4 | 0 |  | 0.3 s | 322 MB |
| `magic_formulas` | 8 | 0 |  | 0.6 s | 129 MB |
| `materials` | 0 | 1 | `dlc` | 0.3 s | 65 MB |
| `maths` | 16 | 0 |  | 0.6 s | 129 MB |
| `meshes` | 0 | 1 | `dlc` | 18.6 s | 180 MB |
| `names` | 3 | 0 |  | 0.3 s | 130 MB |
| `particles` | 1 | 0 |  | 13.2 s | 320 MB |
| `perception_formulas` | 4 | 0 |  | 0.5 s | 129 MB |
| `plugins` | 2 | 0 |  | 3.4 s | 454 MB |
| `random` | 2 | 0 |  | 0.7 s | 138 MB |
| `record_values` | 63 | 0 |  | 26.6 s | 972 MB |
| `scene` | 4 | 0 |  | 0.2 s | 129 MB |
| `scripts` | 1 | 0 |  | 7.7 s | 432 MB |
| `shader_results` | 0 | 1 | not files: wine and Proton | 2.1 s | 98 MB |
| `shaders` | 1 | 0 |  | 1.8 s | 112 MB |
| `sky` | 2 | 0 |  | 1.5 s | 130 MB |
| `small_files` | 0 | 3 | `dlc` | 0.1 s | 65 MB |
| `surfaces` | 3 | 0 |  | 0.6 s | 190 MB |
| `techniques` | 4 | 0 |  | 0.7 s | 190 MB |
| `textures` | 0 | 1 | all textures | 0.3 s | 95 MB |
| `wildcard` | 1 | 0 |  | 0.5 s | 129 MB |
| `xtask` (unit tests) | 6 | 0 |  | 0.0 s | 6 MB |

The slowest: `shadows::far_lamps_use_smaller_images` 32 s and `shadows::lamps_throw_shadows` 31 s (`drawing`), `land_means_the_same` 27 s and `placed_things_mean_the_same` 22 s (`record_values`),
`every_mesh_has_its_shaders` 21 s (`drawing`), `all_land_is_the_same` 19 s (`land`).

### Which profiles the failed tests need

Found by fetching more and running only the failed tests again, with and without each profile.

| Tests | Need | Confirmed by running |
|---|---|---|
| `forms` (3), `small_files` (3), `materials`, `meshes`, `files`, `combined_meshes_find_their_shapes`, `every_mesh_has_its_shaders` | `dlc` | Yes, pass without `sound` |
| `every_voice_can_be_read` | `sound` | Yes, passes without `dlc` |
| `every_sound_can_be_read` | `dlc` and `sound` | Yes, fails without either |
| `every_texture_can_be_read` | all ten texture profiles, 18.9 GB | Yes, passes with all of them |
| `cells_need_what_there_is` | `dlc` and the textures | Yes, fails with `dlc` alone and passes with both |
| `shaders_compute_the_same` | wine and Proton | No |

A brief that reads all files needs `exe plugins base meshes dlc`, 8.5 GB. `sound` is for `faces` only, and the textures for two tests only.

## Problems

1. **The environment runs an older setup script** than `cloud/setup.sh`: its `apt-get` line has `gh` and lacks `time`, so `/usr/bin/time` is missing. Paste the newest version into the environment.
   Here it was installed by hand, with `apt-get install time`.
2. **`shader_results` cannot run in the cloud**: it looks for `vkd3d-shader` in the Proton of a Steam folder and runs it with wine. It stays a test for the owner's machine.
   A gate in the cloud has to expect this one failure.
3. **`src.py` prints only a file name** for a function in a file of more than 9,000 characters that has no `// @f4` line, such as the one asked for. The file has to be opened by hand.
4. **`cargo test -p f4-oracle` after a build with `--workspace` compiles again**, as the features of shared crates differ. Use `--workspace --test <name>` to keep one build.

## Not tested

- Debug: neither its build nor its tests were run here, as the brief asked for release only.
- `gate.sh` itself. Its steps for the release tests were run with a copy that has 4 processes and a limit of 10 minutes, instead of 12 and 15.
- The profiles `pdb` and `saves`. No test here asked for them.
