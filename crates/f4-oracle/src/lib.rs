//! Tests of the Rust against the original game. Shipped crates never depend on this one.
//!
//! There are three ways to get the original's answer:
//!
//! - [`game`] loads the owner's executable and calls its functions. This is the stronger check: the
//!   code, its constants and its settings are the game's own. Such tests are ignored by default,
//!   because the executable is not part of the repository. Run them with
//!   `cargo test -- --include-ignored`.
//! - The decompiled C++, which needs nothing but Clang. `cargo xtask oracle` compiles the files listed
//!   in `units.txt`, and the build script links them to the tests. The linker leaves out C++ functions
//!   that no test calls, so a test only has to define the globals that its own functions read.
//! - For the game's shaders, the translator in Proton. The test `shader_results` needs Proton, `wine` and Mesa's
//!   `llvmpipe`, and is ignored by default too.

#![expect(clippy::missing_panics_doc, reason = "only tests use this crate, and they fail by panics")]

mod cast;
pub mod data;
pub mod game;
pub mod havok;
mod imports;
pub mod numbers;
pub mod player;
pub mod records;
pub mod scaleform;
pub mod scenes;
pub mod settings;
pub mod shading;
pub mod stand_ins;
