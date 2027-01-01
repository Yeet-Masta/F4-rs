# Second pilot

What works in a cloud session of the environment `F4`, measured on 1 January 2027 at `5ed38ad`. Work in progress.

| Question | Answer | Time |
|---|---|---|
| Did the setup script work? | Yes: Clang and `llvm-objdump` 21.1.8, llvmpipe on Mesa 25.2.8 (Vulkan 1.4.318), `nightly-2026-12-30` with the Windows target | done before the session |
| `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0` | Both are set | |
| Submodule | 794 MB of files, 612 MB in `.git/modules` | 79 s, beside the downloads |
| `assets.py fetch` of `exe`, `plugins`, `base` | All fetched, hashes right | 2 s, 27 s, 42 s (0.07, 0.52, 0.93 GB) |
| `meshes`, 3.37 GB with a part of 1.9 GB | Fetched, hash right; 53 GB free afterwards | 77 s beside the compiler, 44 MB/s with joining and hashing |
| `cargo xtask oracle` | Works: 174 of 174 functions | 4 s |
| `src.py 0x141d24ad0` | Runs, but shows only the file's name | 0.8 s |
| `dis.sh 0x140001000 64` | Works | 0.1 s |
| `refs.py` | Works: 269,826 functions, 670,202 references; `refs.pkl` has 4.6 MB | 4 s |
| Build of all tests, release, empty target | Works; whole machine 3.5 GB at most | 170 s beside other work; 45 s more for `-p f4-oracle`, which needs other features of the crates |
| **Does the executable map to 0x140000000 and run?** | **Yes.** `game` passes: the executable is mapped, its globals are constructed by its own code | 0.1 s |
| All tests of the release build, each in a process of its own, 4 at a time | 234 processes, 350 tests passed, 16 failed, none ran into the limit of 10 minutes | 111 s; whole machine 3.1 GB at most |
