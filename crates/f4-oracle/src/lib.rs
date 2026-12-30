//! Tests of the Rust against the decompiled C++. Shipped crates never depend on this one.
//!
//! `cargo xtask oracle` compiles the C++ files listed in `units.txt`, and the build script links them
//! to the tests. The linker leaves out C++ functions that no test calls, so a test only has to
//! define the globals that its own functions read.
