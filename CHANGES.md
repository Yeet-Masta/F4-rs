# Changes from the original

Where this program behaves differently from Fallout 4 on purpose. The rules are in section 3 of [HANDOFF.md](HANDOFF.md). Newest last.

Every difference made from 31 December 2026 on gets a row. Of the older ones only three are here; DECISIONS.md has more, such as errors where the original crashes or never ends.

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Angles of an object that points straight up or down | Gives the angles of another rotation, in all orders but `Xzy` | Gives the right ones | Objects at exactly a quarter turn. No data is known to depend on it | `angles_of_rotations` in `crates/f4-oracle/tests/maths.rs` |
| Archived files with letters outside ASCII in their names | Cannot find three voice files of its own archives | Finds them | Three lines of speech are heard | `every_archive_is_used_up_and_finds_its_files` in `crates/f4-oracle/tests/archives.rs` |
| `atan2`, reciprocal square roots and sines | Approximations and tables: off by up to 0.00002, 1.2 % and one of 512 steps | The ordinary functions. `rotation::blend` stays approximate, as every animation uses it | Nobody, as far as known | `crates/f4-oracle/tests/maths.rs`, each with its tolerance |

## Found, and not changed yet

The port does what the original does here. Each needs its own commit, and those marked with "owner" a yes first.

| What | Why it waits |
|---|---|
| Lamps with a shadow and a cone that never fades are off; the original seems to take them for too far away | A likely fix. First compare the rooms that have them, which may have been built around the mistake |
| An influence of light of 1.5 in two material files wraps around to 0.49 | Owner: it changes how those two materials look |

## Kept for good

Mistakes that mods may rely on: what `*` and `?` match in patterns (`f4_core::wildcard`), and which paths count as being in a folder (`in_folder`).
