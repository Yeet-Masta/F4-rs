//! Links the C++ objects that `cargo xtask oracle` built to the tests.

use std::{fs, path::Path};

fn main() {
    println!("cargo::rerun-if-changed=units.txt");
    let objects = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/oracle");
    for unit in fs::read_to_string("units.txt").expect("units.txt lists the C++ files to link").lines() {
        let object = objects.join(unit.replace('/', "__") + ".obj");
        println!("cargo::rerun-if-changed={}", object.display());
        println!("cargo::rustc-link-arg-tests={}", object.display());
        if !object.exists() {
            println!("cargo::warning={unit} is not built; tests will not link before `cargo xtask oracle`");
        }
    }
    println!("cargo::rustc-link-arg-tests=-lstdc++");
}
