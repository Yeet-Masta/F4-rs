# 2-wire: the pieces become one game that runs (X1)

Built on group 5 (`claude/2-train5`), with group 4 in it. No new package from outside. Between our own crates: `f4` uses `f4-game` and `f4-world`, and `f4-game` uses `f4-core`, `f4-forms`, `f4-platform` and `f4-world`.

## Repairs of the joined groups

Group 4 compiled as it was joined. Group 5 did not. Each repair has a commit of its own:

| What was wrong | Commit |
|---|---|
| `2-start` moved the files of the game into `Game::installed`, and heads, guests and far land still asked `Game` | Look for files where the start keeps them |
| `2-ai-values` took reading and writing out of `TimeStamp`, and detection still used it | Save the times of detection as the clock gives them now |
| `Event` has a field `also` since `2-script-events`, and statistics did not fill it | Tell only the script that waits for a statistic |
| A draw has to know what scripts added to lists since `2-who-appears`, and three tests came from before that | Draw from lists without what scripts added in the tests of other slices |
| Calling a function of the game needs `Surroundings` since `2-script-linking`, and the test of statistics had none | Say what there is around scripts in the test of statistics |

**A worktree inside of the checkout cannot be built as it is.** Cargo joins the lists of `.cargo/config.toml` of both folders, so the linker gets `libudev` twice and refuses. `private/work/wire/c.sh` starts Cargo from a folder outside of both, with `--config`.
