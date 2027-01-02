# 2-flash-crate: Ruffle in the workspace (M8.2, slice 1)

**New packages:** `ruffle_core` and `asc` (the compiler for ActionScript, only for building) from https://github.com/Yeet-Masta/ruffle at `7cad8d97`, and `async-channel`, `percent-encoding` and `url`, which Ruffle needs anyway and whose types its traits have. HANDOFF.md section 4 names Ruffle.

**Begins at** `claude/2-train11`.

## Result

`crates/f4-flash` opens a Flash movie and runs its frames without a window:

```rust
let mut movie = Flash::open("Interface/HUDMenu.swf", &contents)?;
for request in movie.take_requests() {
    // `request.wanted()` is `Wanted::File(path)` or `Wanted::Picture(name)`.
    request.answer(contents_or_nothing);
}
movie.advance(1.0 / 30.0);
```

| File | What it does |
|---|---|
| `src/flash.rs` | `Flash`: opening, time, the frame, requests. It has Ruffle's `Player` |
| `src/requests.rs` | `Request`, `Wanted`, and `Asking`, which is Ruffle's `NavigatorBackend`: paths become addresses and come back, and a file is waited for |
| `src/scaleform.rs` | Puts `scaleform.gfx` into each movie, and answers what our changes in Ruffle ask (`Program`, Ruffle's `ExternalInterfaceProvider`) |
| `actionscript/` | `scaleform.gfx`, moved here from the experiment, which takes it from here. `Beginning.as` tells it what the stage is |
| `build.rs` | Compiles that |

All 46 menus run for 60 frames in it. They ask for the same files as in the game's own player, and are at the same frame.

## Decisions

- **`open` also takes the path of the movie**, which the brief did not have. What a movie asks for is relative to it, as `Components/ConditionClips/Condition_Head.swf` of the HUD.
- **The movie asks, and somebody answers later.** `Flash` gets no object to read files with. So it knows nothing of archives, an answer can take several frames, and a test needs no stand-in. A movie that imports something has no first frame until it has an answer. A request that is dropped is a file that is not there.
- **Paths are written with `/`**, and `..` is taken out. Case stays as the movie has it. Ruffle's addresses name no drive, as those of the experiment would fail on Windows.
- **Ruffle's renderer is not in the workspace yet.** Nothing would use it before slice 4, and it brings OpenGL until patch 3 below is in. So there is no `khronos-egl` and nothing else with native code: of the 210 packages that the crate has on Linux and 211 on Windows, only `windows-sys` has such a name, and we had it. 154 packages are new in `Cargo.lock`.
- **Java only builds.** What `build.rs` compiles is in the program.
- **`build.rs` compiles the classes of Flash a second time** (0.6 seconds), as Ruffle does not say where it has them. It finds their sources by their place in Ruffle's repository. Patch 2 makes an end to this.
- **The compiler does not fail if a script has errors.** So `build.rs` deletes its last result first, and looks whether there is a new one.

### `deny.toml`

The addresses are allowed, and `simple_asn1` (ISC). Two things of `1-ruffle-2` were not needed:

- **`publish = false`**: that was because the experiment had Ruffle in a folder. With a `git` dependency `cargo deny` has no objection.
- **`chrono`** (RUSTSEC-2026-0543, unmaintained): the advisory is in the database that I checked with, and `cargo deny` 0.22.3 and the one in CI are content all the same. I think that it only looks at what our own crates name, as the experiment named `chrono` and came up. An exception that nothing needs would be a warning of its own. **Whoever names `chrono` in a crate of ours**, such as slice 2 for the clock, has to add it, with the reason that Ruffle's `LocaleBackend` has its types.

`h263-rs` and `regras3` are Ruffle's, at GitHub only.

## Patches for our Ruffle

The orchestrator has to push these to `scaleform`; I cannot. **Nothing waits for them but slice 4, which needs the third.** I tried all three together, with our workspace changed as it says below each: `f4-flash` passes its tests, and the library of the experiment compiles without `khronos-egl`, for Linux; for Windows I only looked at the list of packages. Ruffle's own tests were not run. Its program for the desktop has the same features of `wgpu` as before.

Ruffle's `Cargo.lock` on that branch is older than its move to `wgpu` 31, and `cargo` changes it at once. It should be committed with these.

### 1. Take the next commit of flash-lso, which allows newer thiserror

Then `[patch]` goes from our `Cargo.toml` and that of the experiment, and the address in `deny.toml` loses its second slash.

```diff
diff --git a/core/Cargo.toml b/core/Cargo.toml
index 3ea17308..aa74e16f 100644
--- a/core/Cargo.toml
+++ b/core/Cargo.toml
@@ -27,7 +27,7 @@ either = "1.16.0"
 encoding_rs = { workspace = true }
 enum-map = { workspace = true }
 enumset = "1.1.13"
-flash-lso = { git = "https://github.com/ruffle-rs/rust-flash-lso", rev = "11a0836a52c4aacbca96d8299bffd12f9715eec2" }
+flash-lso = { git = "https://github.com/ruffle-rs/rust-flash-lso", rev = "8d76d894eb9e6998a403d6326e3e92c42272587a" }
 flate2 = { workspace = true }
 fluent-templates = { workspace = true }
 flv-rs = { path = "../flv" }
```

### 2. Tell other build scripts where the classes of Flash are

Then `classes_of_flash` goes from our `build.rs`, and `env::var("DEP_RUFFLE_CORE_PLAYERGLOBAL_ABC")` takes its place.

```diff
diff --git a/core/Cargo.toml b/core/Cargo.toml
index aa74e16f..09acd26c 100644
--- a/core/Cargo.toml
+++ b/core/Cargo.toml
@@ -7,6 +7,8 @@ license.workspace = true
 repository.workspace = true
 rust-version.workspace = true
 version.workspace = true
+# So that build scripts of other crates get what ours says.
+links = "ruffle_core"
 
 [lints]
 workspace = true
diff --git a/core/build.rs b/core/build.rs
index 290f15d1..b85ff64e 100644
--- a/core/build.rs
+++ b/core/build.rs
@@ -14,6 +14,12 @@ fn main() {
         out_dir.to_str().unwrap()
     );
 
+    // Build scripts of crates that depend on this one get it as `DEP_RUFFLE_CORE_PLAYERGLOBAL_ABC`.
+    println!(
+        "cargo:playerglobal_abc={}/playerglobal_import.abc",
+        out_dir.to_str().unwrap()
+    );
+
     // This is overly conservative - it will cause us to rebuild playerglobals
     // if *any* files in these directories change, not just .as files.
     // However, this script is fast to run, so it shouldn't matter in practice.
```

### 3. Let programs choose what wgpu draws with

Then `ruffle_render_wgpu` is named with `default-features = false`, and takes what our `wgpu` has: Vulkan, and no OpenGL.

```diff
diff --git a/Cargo.toml b/Cargo.toml
index 51fe6dfc..d98aee5c 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -123,7 +123,7 @@ walkdir = "2.5.0"
 # Make sure to match wasm-bindgen-cli version to this everywhere.
 wasm-bindgen = "=0.2.127"
 web-sys = "0.3.97"
-wgpu = "31.0.1"
+wgpu = { version = "31.0.1", default-features = false }
 zip = { version = "9.0.5", default-features = false }
 
 [workspace.lints.rust]
diff --git a/render/wgpu/Cargo.toml b/render/wgpu/Cargo.toml
index 6b237683..319a4cd1 100644
--- a/render/wgpu/Cargo.toml
+++ b/render/wgpu/Cargo.toml
@@ -45,6 +45,8 @@ workspace = true
 features = ["HtmlCanvasElement"]
 
 [features]
+# What draws on which system. Programs that draw with their own `wgpu` leave it out, and choose themselves.
+default = ["wgpu/default"]
 render_debug_labels = []
 webgl = ["wgpu/webgl"]
 profile-with-tracy = ["profiling", "profiling/profile-with-tracy"]
```

## CI

`actions/setup-java` gives the job for Linux Java 21, so that it does not hang on what GitHub's machine has. **A job for Windows is new:** it builds `f4-flash` and runs its tests. CI had none for Windows so far, and the other crates are still not tried there.

| | Before, other branches with a cache | The first run, without a cache for Ruffle | The second run, from a full cache |
|---|---:|---:|---:|
| clippy | 34 to 41 s | 2 min 37 s | 51 s |
| Tests in debug | 1 min 53 s to 2 min 16 s | 5 min 56 s | 2 min 42 s |
| Tests in release | 6 min 38 s to 8 min 26 s | 9 min 57 s | 10 min 31 s |
| The whole job for Linux | 11 to 13 min | 21 min 4 s | 15 min 55 s |
| The job for Windows | none | 6 min 29 s | 1 min 59 s |

"Before" is from five runs of the same morning for the whole job, and from three of them for the steps. In the second run Ruffle was not compiled again, in no step: only our own crates were, as before. So at most seconds of it come from Ruffle itself. Why the tests in release still took two to four minutes longer I do not know. GitHub's machines differ by that much among themselves, but one run does not show that it was this. It is worth a look after some more.

## Proof

| Test | What it shows |
|---|---|
| `all_menus_run_and_ask_for_the_same_files` in `crates/f4-oracle/tests/flash.rs` (C1) | The 46 menus, 60 frames, in both players: the files that they ask for, whether they are there, and the frame. The game's player knows no frame for six of them, as their class is no `MovieClip`. Fonts are left out, see slice 3 |
| `small_movie.rs` in `crates/f4-flash/tests`, six tests, without the game | A movie of our own, compiled in the test. Its requests have names that say what it saw: `scaleform true`, `stage 320 x 200` |
| `paths_come_back_from_their_addresses` | Backslashes, `..`, spaces, `%`, `#`, `?`, `:` and letters beyond ASCII |
| The experiment | 29 tests with the game and 11 without, as before, with Ruffle from the repository |

**The repository has what the patches had:** I applied `ruffle.patch` and the ten others to `895b360e`, and the result is `7cad8d97`, without a difference. So they are gone from here with `get-ruffle.sh`.

**Planted errors:** 16, with each test run for each.

- 12 were found in the end. For four of them the tests had to be extended first: answers that arrive a frame late, a movie that is not told that it is drawn, clips that do not stop when nobody sees them, and special signs in paths.
- The extended test also found a mistake of mine: what a movie asked for while it was drawn came out a frame late.
- Three were in code that did nothing, and the code is gone: a conversion of backslashes that `url` does itself, a second look at answers within a frame, and an answer to `translate` that changes nothing.
- **One is missed:** `LoadBehavior::Streaming` in place of `Blocking`. It only matters for movies that are too large to be read within a frame.

**Run:** `cargo fmt --all --check`, `xtask tidy`, `xtask ledger`, clippy with `-D warnings` and `cargo deny check` for the workspace; all its tests without the game, in debug and release (1,885 pass); `all_menus_run_...` in debug and release (3 seconds each). For the experiment: `fmt`, clippy, and all 40 tests in debug (25 seconds) and release (22). Of the tests with the game in `f4-oracle`, only the new one was run, as this slice changes no crate that the others use.

Profiles: exe, base, and dlc, which the brief does not name: `HolotapeMenu (Automatron)` has its movie in an add-on.

**Checked against the skill rust-port:** `own-`, `err-`, `name-`, `pat-`, `api-`, `type-`, `doc-`, `test-`, `proj-`, `lint-`, `closure-` and `anti-`. Repaired: an error type with one shape for two reasons, code without effect (above), and a list of six long paths in the experiment. Left aside: `api-types-send`, as the skill says that a player is bound to its thread. `own-rc-single-thread` and `own-refcell-interior` are used once, for the list of requests, which Ruffle's trait fills through `&self`.

## Not tested

- **Errors of scripts** are not seen by anybody. Ruffle writes them with `tracing`, and the crate has no ear for them yet. `all_menus_run_...` would not notice one; the experiment does.
- On Windows only the six small tests and the one for paths run, in CI, and no menu.
- Java older than 21. That 8 is enough is from `1-ruffle-2`.
- Movies with the older kind of scripts: `Flash::open` takes them, and the game refuses them (`SafeZoneMenu`, `TutorialMenu`).
- A movie of a mod with 65,534 things in it would clash with `Beginning`.
- How much memory an open menu needs.

## For other files

- CHANGES.md: no rows. No `mark` commands, as nothing of the ledger is ported.
- HANDOFF.md, section 4: the row "Scaleform" can say that Ruffle is in the workspace, and that expat, PCRE and libpng are not needed.
- HANDOFF.md, section 6, "Crates": `f4-flash`, "Runs Flash movies in our Ruffle", above `f4-ui` and beside `f4-render`. The same in the table "Where code goes" of the skill.
- PROGRESS.md: slice 1 of M8.2 is done, and 2 to 7 can begin.
- The owner's PC and the setup script of the cloud need Java. The machine of this session had it.

## What slices 2 to 7 need to know

**What holds the player:** `Flash::player` (`flash.rs`), an `Arc<Mutex<Player>>`, as Ruffle makes it. It stays private. All else of Ruffle is reached from it: `Player::mutate_with_update_context` gives the `UpdateContext`, with the stage, the objects and the library of fonts.

**How a call from a movie reaches the game:** not at all yet. The way is there: a function of ActionScript calls `ExternalInterface.call(name, ...)`, and Ruffle hands it to `Program::call_method` (`scaleform.rs`) together with the `UpdateContext`. So slice 2 has what it needs in the middle of a call, without asking `Player` again, which would wait forever. `Program` is made in `Flash::open`, before there is a game, and `Calls` only lives as long as one `advance`, `input` or `invoke`. So the two have to meet in something that both hold, as requests do (`Rc<RefCell<...>>`).
`Value` of Ruffle's interface knows neither objects nor functions. Arguments that are such things have to go around it: through a table by number, or by a native function of Ruffle in place of `ExternalInterface`, for which our Ruffle has the package `__ruffle__` (`core/src/avm2/globals/__ruffle__.rs`).

**Which file is whose.** All touch a line or two of `Flash::open`, where the player is put together, and of `lib.rs`. Besides:

| Slice | Owns | To know |
|---|---|---|
| 2. `flash-movie` | `flash.rs`, `scaleform.rs`, new `objects.rs`, `values.rs`, `input.rs`, `clock.rs`, `errors.rs` | `Flash` gets `Movie` and `Stage` of `f4-ui`, which becomes a dependency then. The experiment has `keys.rs`, `clock.rs` and `ear.rs` to begin with. `Movie::advance` takes `&mut dyn Calls`, and `Flash::advance` nothing: the second can become a part of the first |
| 3. `flash-files` | `requests.rs`, new `fonts.rs`, `pictures.rs`, `texts.rs` | Somebody has to answer requests from archives: `Request` is made for that. `translate` arrives in `Program::call_method`, with the text; without an answer it stays. **Movies import fonts by file**: nearly each menu asks for `Interface/fonts_en.swf`, and Grognak for `Programs/fonts_programs.swf` once for each movie in it. The game has the first from its start, so an answer should come from what was read once |
| 4. `flash-draw` | new `draw.rs` | Needs patch 3, and adds `ruffle_render_wgpu` and `f4-render`. The renderer goes into `PlayerBuilder::with_renderer` in `Flash::open`. `advance` ends with `render_no_draw`, which tells movies that they are drawn. With a picture, `render` takes its place |
| 5. `flash-3d` | Ruffle only | Patches, as above |
| 6. `flash-scripts` | `f4-oracle` and the experiment | Nothing of this crate |
| 7. `flash-sound` | new `sound.rs` | `PlayerBuilder::with_audio`. Ruffle's features `mp3` and others are off: look first which sounds the movies have in them |

2 and 3 meet in `Program`: 2 should go first there, or 3 leaves `translate` to the end.
