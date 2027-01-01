# Pilot

What works in a cloud session, measured on 1 January 2027 at `5ed38ad`, in the environment `Default`, which has no setup script.

| Question | Answer | Command | Time |
|---|---|---|---|
| Does the setup script work? | No. It stops at its first download: `curl: (22) The requested URL returned error: 403`, host `apt.llvm.org` is blocked. Nothing was installed by it | `setup.sh` | 0.4 s |
| Does the rest of it work? | Yes: Mesa, `vulkan-tools`, `gh`, numpy and PIL from Ubuntu's mirrors, then the pinned toolchain from rustup. `clang-21` and `llvm-21` are not in Ubuntu 24.04, whose newest is 20 | the script's other lines by hand | 5 s `apt-get update`, 7 s install, 1 s rustup (`cargo` or `rustup` had installed the toolchain before, without a measured time) |
| Machine | 4 CPUs (Xeon, 2.1 GHz), 15 GiB RAM, no swap, 59 GB free disk, Ubuntu 24.04.5, kernel `6.18.44-fc-v5796` | `nproc`, `free -h`, `df -h`, `uname -r` | |
| Clang 21, `llvm-objdump` 21 | Missing. Only Clang 18.1.3 is there | `clang-21 --version` | |
| Vulkan on the CPU | Yes: llvmpipe, Mesa 25.2.8, LLVM 20.1.2, Vulkan 1.4.318 | `vulkaninfo --summary` | |
| Rust | `nightly-2026-12-30` (rustc 1.103.0-nightly, 86e1353db) with the Windows target | `rustup show` | |
| `gh` | 2.89.0 was there already in `/usr/local/bin` and comes before Ubuntu's 2.45.0 | `gh --version` | |
| numpy, PIL | 2.5.3, 13.0.0 | `python3 -c "import numpy, PIL"` | |
| Submodule | 794 MB of files and 612 MB in `.git/modules` | `git submodule update --init` | 86 s |
