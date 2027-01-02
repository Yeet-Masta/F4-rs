//! Compiles the ActionScript that every movie gets. The compiler comes with Ruffle and needs Java.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use asc::{AscConfig, run_asc};

/// Each class comes after those that it needs.
const SOURCES: [&str; 6] = [
    "scaleform/gfx/DisplayObjectEx.as",
    "scaleform/gfx/InteractiveObjectEx.as",
    "scaleform/gfx/Extensions.as",
    "scaleform/gfx/TextFieldEx.as",
    "scaleform/gfx/FocusManager.as",
    "Beginning.as",
];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=actionscript");

    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("Cargo sets OUT_DIR")?);
    // Ruffle's own build script says where the classes of Flash are, which ours need.
    let flash = env::var("DEP_RUFFLE_CORE_PLAYERGLOBAL_ABC")?;

    // The compiler writes its result beside the source.
    for source in SOURCES {
        let copy = out.join(source);
        fs::create_dir_all(copy.parent().ok_or("sources are in a folder")?)?;
        fs::copy(Path::new("actionscript").join(source), copy)?;
    }
    let [others @ .., main] = SOURCES;
    let mut arguments = vec!["-AS3", "-optimize", "-import", &flash];
    arguments.extend(others.iter().flat_map(|source| ["-in", source]));
    arguments.push(main);
    let mut compiler = AscConfig::new(arguments);
    compiler.working_directory(&out);

    // The compiler does not say whether it found errors, but then it writes nothing.
    let result = out.join("Beginning.abc");
    if result.exists() {
        fs::remove_file(&result)?;
    }
    run_asc(compiler)?;
    if !result.exists() {
        return Err("the ActionScript has errors, see above".into());
    }
    Ok(())
}
