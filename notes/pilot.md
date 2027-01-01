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
| `cargo fmt --all --check` | Passes | as in `ci.yml` | 0.7 s |
| `cargo xtask tidy` | Passes | | 26 s, most of it building `xtask` |
| `cargo xtask ledger` | Passes | | 1.3 s |
| `cargo xtask oracle` | **Fails**: `FileNotFoundError: No such file or directory: 'clang-21'` | | 4 s |
| `cargo clippy` | Passes | `cargo clippy --locked --all-targets -- -D warnings`, empty target | 78 s; target 263 MB; largest process 1.7 GB, whole machine 2.4 GB (0.6 GB of it idle) |
| Build of the tests, debug | **Fails** at the linking of `f4-oracle`, as the oracle object is missing. Everything else builds | `cargo test --locked --no-run --no-fail-fast`, alone, empty target | 144 s until Cargo stopped; target 441 MB; largest process 1.7 GB, whole machine 2.9 GB |
| Build of the tests, release | **Fails** in the same way | the same with `--release` | 146 s until Cargo stopped; target 430 MB; largest process 1.7 GB, whole machine 2.8 GB |
| Tests of all other crates | 146 passed, 0 failed, 0 ignored, in debug and again in release | `cargo test --locked --workspace --exclude f4-oracle`, both profiles at once, on top of the builds above | 103 s debug, 130 s release, mostly building; targets then 608 and 555 MB |
| Is f4-private here? | Yes, cloned beside F4-rs, and `git fetch` works | | |
| Does `assets.py fetch` work? | **No.** `gh release download` uses GraphQL, which answers `403 Forbidden`: "GitHub GraphQL is not available from Claude Code sessions; use the REST API". REST lists all 18 releases with their assets | `python3 assets.py fetch <F4-rs> exe` | 0.1 s |
| `exe plugins base`: time, size | Not fetched: the brief stops here if the assets do not work | | |
| Does the executable map to 0x140000000 and run? | **Not answered.** Not tried, nor was the small program in its place, as this step was only for the case that the assets work. `vm.mmap_min_addr` is 4096, and the kernel is a real Linux 6.18 | | |
| The ignored tests | Not run: no game files, and `f4-oracle` does not link. No other crate has ignored tests | | |
| Do the drawing tests run on llvmpipe? | Not answered: `drawing` and `layers` are in `f4-oracle`. The 12 tests of `f4-render` pass, but none was checked to use a graphics device | | |
| `src.py 0x141d24ad0` | Works | | 0.6 s |
| `dis.sh 0x140001000 64` | **Fails**: no `/usr/lib/llvm-21/bin/llvm-objdump`; the executable is missing too | | |

## GitHub

| Question | Answer | Command |
|---|---|---|
| `gh run list`, `gh run view`, `gh run view --log-failed` | Work | `-R Yeet-Masta/F4-rs` |
| `gh pr list`, `gh pr view`, `gh pr checks`, `gh release view`, `gh release download` | Fail: GraphQL, 403 | |
| `gh pr create`, `gh pr ready` | Fail in the same way | |
| Open a pull request through REST, also as a draft | Works | `gh api repos/Yeet-Masta/F4-rs/pulls -f title=... -f head=... -f base=main -F body=@<file> -F draft=true` |
| Mark a draft as ready through REST | Works | `gh api -X POST repos/Yeet-Masta/F4-rs/pulls/<n>/ccr/ready_for_review` |
| REST: pull requests, `commits/<sha>/check-runs`, logs of a job, releases | Work | `gh api repos/Yeet-Masta/F4-rs/...` |

## Problems

1. **`gh release` does not work in cloud sessions**, so no session gets game files from `assets.py` as it is. Its `gh()` would have to use REST: `gh api repos/<owner>/<repo>/releases/tags/<profile>` for the
   id of each asset, then `gh api -H "Accept: application/octet-stream" repos/<owner>/<repo>/releases/assets/<id>`. Whether the download works, and whether it copes with parts of 1.9 GB, was not tried.
   `assets.py` also hides the reason, as it does not print what `gh` wrote to stderr.
2. **The environment `Default` has no Clang 21**: `apt.llvm.org` is blocked and Ubuntu 24.04 does not have the package. Without it `cargo xtask oracle`, all of `f4-oracle` and so `cargo test` of the workspace
   fail. The environment needs `apt.llvm.org` among its allowed hosts.
3. **The setup script stops at the first blocked host** because of `set -e`, and then installs nothing at all.
4. **`/usr/bin/time` is missing** in the image; `apt-get install time` adds it.
5. **`dis.sh` returns 0 when `llvm-objdump` is missing**, as `tail` ends the pipe. Only its message shows the failure.
6. **Still open, and everything with the game depends on it:** whether the executable maps to its address here, the ignored tests with their time and memory, and drawing on llvmpipe. The pilot has to be
   repeated for these in an environment with Clang 21, after `assets.py` is repaired.
