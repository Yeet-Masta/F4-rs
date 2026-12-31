//! Lets the translator of Proton, `vkd3d-shader`, turn shaders into SPIR-V.

use std::{env, fs, path::PathBuf, process::Command};

use f4_render::shader::{Binding, BindingKind};

use super::rewrite::words;

/// A shader, and where its bindings go: the group and what is in it.
pub struct Job {
    pub shader: Vec<u32>,
    pub group: u32,
    pub bindings: Vec<Binding>,
}

/// Gives SPIR-V, or what is wrong.
pub fn convert(jobs: &[Job]) -> Vec<Result<Vec<u32>, String>> {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shaders");
    fs::create_dir_all(&folder).unwrap();
    let library = find_library();
    fs::copy(&library, folder.join(library.file_name().unwrap())).unwrap();
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout;
    let sysroot = PathBuf::from(String::from_utf8(sysroot).unwrap().trim());
    let linker = sysroot.join("lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld");
    // The program needs no library of C, but Rust asks for one.
    fs::write(folder.join("msvcrt.lib"), "!<arch>\n").unwrap();
    let built = Command::new("rustc")
        .args(["--edition=2024", "--target=x86_64-pc-windows-msvc", "-O", "-Cpanic=abort", "-Clinker-flavor=lld-link"])
        .arg(format!("-Clinker={}", linker.display()))
        .args(["-Clink-arg=/libpath:.", "-Clink-arg=/entry:start", "-Clink-arg=/subsystem:console", "-oconvert.exe"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/windows/convert_shaders.rs"))
        .current_dir(&folder)
        .status();
    assert!(built.unwrap().success());

    let mut input = Vec::new();
    for job in jobs {
        input.push(job.bindings.len() as u32);
        let mut bindings = job.bindings.clone();
        bindings.sort_by_key(|binding| binding.number);
        // `wgpu` counts the bindings of a group from 0 on for Vulkan.
        for (number, binding) in (0..).zip(&bindings) {
            const BUFFER: u32 = 1;
            const IMAGE: u32 = 2;
            let (kind, flags) = match binding.kind {
                BindingKind::Texture { .. } => (0, IMAGE),
                BindingKind::Buffer => (0, BUFFER),
                BindingKind::StorageTexture => (1, IMAGE),
                BindingKind::StorageBuffer => (1, BUFFER),
                BindingKind::Constants(_) => (2, BUFFER),
                BindingKind::Sampler { .. } => (3, IMAGE),
            };
            input.extend([kind, binding.slot, flags, job.group, number]);
        }
        input.push(job.shader.len() as u32);
        input.extend(&job.shader);
    }
    let input: Vec<_> = input.iter().flat_map(|word| word.to_le_bytes()).collect();
    fs::write(folder.join("shaders.in"), input).unwrap();
    let ran = Command::new("wine")
        .arg("convert.exe")
        .current_dir(&folder)
        .env("WINEPREFIX", folder.join("prefix"))
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .status();
    assert!(ran.unwrap().success());
    let output = fs::read(folder.join("shaders.out")).unwrap();
    let output = words(&output);
    let mut rest = &output[..];
    let results = jobs.iter().map(|_| {
        let (words, others) = rest[2..].split_at(rest[1] as usize);
        let code = rest[0] as i32;
        rest = others;
        if code >= 0 {
            return Ok(words.to_vec());
        }
        let message: Vec<_> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        Err(format!("{code}: {}", String::from_utf8_lossy(&message)))
    });
    results.collect()
}

/// The library is part of Proton.
fn find_library() -> PathBuf {
    let steam = PathBuf::from(env::var_os("HOME").unwrap()).join(".steam/steam/steamapps/common");
    let versions = fs::read_dir(steam).unwrap().map(|entry| entry.unwrap().path());
    let mut found: Vec<_> = versions
        .map(|version| version.join("files/lib/vkd3d/x86_64-windows/libvkd3d-shader-1.dll"))
        .filter(|library| library.exists())
        .collect();
    found.sort();
    found.pop().expect("Proton is not installed")
}
