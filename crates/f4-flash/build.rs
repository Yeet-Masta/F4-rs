//! Compiles the ActionScript that every movie gets. The compiler comes with Ruffle and needs Java.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use asc::{AscConfig, jar_path, run_asc};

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
    let flash = classes_of_flash(&out)?;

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

/// Compiles the classes of Flash itself, which ours need, and gives the name of the file with them.
///
/// Ruffle has done the same already, but its build script does not tell ours where the file is.
fn classes_of_flash(out: &Path) -> Result<String, Box<dyn Error>> {
    const NAME: &str = "flash";

    let compiler = jar_path();
    let ruffle = compiler.ancestors().nth(3).ok_or("the compiler is in tools/asc of Ruffle")?;
    let sources = ruffle.join("core/src/avm2/globals");
    let mut arguments: Vec<_> = ["-builtin", "-apiversioning", "-version", "9", "-outdir"].map(str::to_owned).into();
    arguments.push(out.display().to_string());
    arguments.extend(["-out", NAME].map(str::to_owned));
    arguments.extend(["Toplevel.as", "globals.as"].map(|source| sources.join(source).display().to_string()));
    let mut compiler = AscConfig::new(arguments);
    compiler.custom_main_class("macromedia.asc.embedding.ScriptCompiler");
    run_asc(compiler)?;
    Ok(format!("{NAME}.abc"))
}
