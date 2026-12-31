//! Tests of the Rust against the original game. Shipped crates never depend on this one.
//!
//! There are two ways to get the original's answer:
//!
//! - [`game`] loads the owner's executable and calls its functions. This is the stronger check: the
//!   code, its constants and its settings are the game's own. Such tests are ignored by default,
//!   because the executable is not part of the repository. Run them with
//!   `cargo test -- --include-ignored`.
//! - The decompiled C++, which needs nothing but Clang. `cargo xtask oracle` compiles the files listed
//!   in `units.txt`, and the build script links them to the tests. The linker leaves out C++ functions
//!   that no test calls, so a test only has to define the globals that its own functions read.

mod cast;
pub mod data;
pub mod game;
mod imports;
pub mod numbers;
pub mod records;
pub mod settings;
pub mod stand_ins;
