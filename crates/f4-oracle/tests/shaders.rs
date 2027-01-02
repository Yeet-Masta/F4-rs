//! The game's shaders.

use std::{collections::BTreeMap, sync::Mutex};

use f4_formats::shader::read_shaders;
use f4_oracle::data::{check_archived, each};
use f4_render::shader::{Program, translate, translate_for_picture};
use naga::valid::{Capabilities, ValidationFlags, Validator};

#[test]
#[ignore = "needs the game's files"]
fn every_shader_can_be_translated() {
    let count = check_archived(".fxp", |_, contents| {
        let groups = read_shaders(&contents).map_err(|error| error.to_string())?;
        for group in &groups {
            let lists = [&group.pixel, &group.vertex, &group.hull, &group.domain, &group.compute];
            // A program says itself for which stage it is, in the first number of its code.
            for (stage, list) in [0, 1, 3, 4, 5].into_iter().zip(lists) {
                let has_stage = |code: &[u8]| {
                    let start = code.windows(4).position(|tag| tag == b"SHEX")?;
                    code.get(start + 10).map(|&number| number == stage)
                };
                assert!(list.iter().all(|shader| has_stage(shader.code) == Some(true)));
            }
        }
        assert_eq!(groups.iter().map(|group| group.hull.len()).sum::<usize>(), 69);
        // `wgpu` cannot divide triangles.
        let shaders: BTreeMap<_, _> = groups
            .iter()
            .flat_map(|group| group.vertex.iter().chain(&group.pixel).chain(&group.compute))
            .map(|shader| (shader.code, shader.number))
            .collect();
        assert!(shaders.len() >= 2013, "only {}", shaders.len());
        let problems = Mutex::new(BTreeMap::<String, (usize, String)>::new());
        each(&shaders.into_iter().collect::<Vec<_>>(), |(code, number)| {
            if let Err(problem) = check(code) {
                let key = problem.lines().next().unwrap_or_default().to_owned();
                let mut problems = problems.lock().unwrap();
                problems.entry(key).or_insert_with(|| (0, format!("{number:#x}: {problem}"))).0 += 1;
            }
            Ok(())
        });
        let problems = problems.into_inner().unwrap();
        // These corners go to a stage that divides triangles.
        let expected = "cannot translate a shader for triangles that are divided";
        if problems.len() == 1 && problems.get(expected).is_some_and(|(count, _)| *count == 8) {
            return Ok(());
        }
        Err(format!("{problems:#?}"))
    });
    assert_eq!(count, 1);
}

/// Translates a shader, and lets `wgpu`'s compiler look for mistakes.
fn check(code: &[u8]) -> Result<(), String> {
    let program = Program::read(code).map_err(|error| error.to_string())?;
    for translation in [translate(&program, 0), translate_for_picture(&program, 0, None)] {
        let source = &translation.map_err(|error| error.to_string())?.source;
        let module = naga::front::wgsl::parse_str(source).map_err(|error| error.emit_to_string(source))?;
        let checked = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module);
        checked.map_err(|error| error.emit_to_string(source))?;
    }
    Ok(())
}
