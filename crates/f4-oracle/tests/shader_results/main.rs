//! Compares what translated shaders compute with what they compute when `vkd3d-shader`, the translator of Proton,
//! translates them.

mod convert;
mod made_up;
mod rewrite;
mod run;

use std::{
    collections::BTreeMap,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use convert::{Job, convert};
use f4_formats::shader::read_shaders;
use f4_oracle::data::{check_archived, each};
use f4_render::shader::{Program, Stage, Translation, translate};
use made_up::made_up;
use rewrite::{Parts, TARGETS, Value};
use run::{Runner, Setting, TARGET_SIZE};

struct Test {
    number: u32,
    /// Whether the results must be the same for negative numbers too.
    is_strict: bool,
    program: Program,
    translation: Translation,
    inputs: Vec<Value>,
    /// Which numbers of each output the shader writes.
    targets: Vec<u32>,
}

#[test]
#[ignore = "needs the game's files, Proton, wine and llvmpipe"]
fn shaders_compute_the_same() {
    let mut codes = BTreeMap::new();
    let found = Mutex::new(&mut codes);
    check_archived(".fxp", |_, contents| {
        for group in read_shaders(&contents).map_err(|error| error.to_string())? {
            for shader in group.vertex.iter().chain(&group.pixel).chain(&group.compute) {
                found.lock().unwrap().insert(shader.code.to_vec(), shader.number);
            }
        }
        Ok(())
    });
    let (mut tests, mut jobs) = (Vec::new(), Vec::new());
    let mut skipped = 0;
    let real = codes.into_iter().map(|(code, number)| (code, number, false));
    for (code, number, is_strict) in real.chain(made_up()) {
        let mut first = 0;
        loop {
            let mut parts = Parts::new(&code);
            let (inputs, outputs, targets) = parts.rewrite(first);
            let shader = parts.put_together();
            let bytes: Vec<_> = shader.iter().flat_map(|word| word.to_le_bytes()).collect();
            let program = Program::read(&bytes).unwrap();
            let translation = translate(&program, 0).unwrap();
            // Only depth, or nothing, cannot be read back here.
            if translation.source.contains("frag_depth") || program.stage == Stage::Pixel && outputs == 0 {
                skipped += 1;
                break;
            }
            jobs.push(Job { shader, group: program.stage.group(), bindings: translation.bindings.clone() });
            tests.push(Test { number, is_strict, program, translation, inputs, targets });
            first += TARGETS;
            if first >= outputs {
                break;
            }
        }
    }
    // Two write only depth, and the others only leave pixels out.
    assert!(skipped <= 24 && tests.len() >= 2077, "{} tests, {skipped} skipped", tests.len());
    let converted = convert(&jobs);
    let tests: Vec<_> = tests.into_iter().zip(converted).collect();
    let runner = Runner::new();
    let different = AtomicUsize::new(0);
    // Each shader runs on one thread and needs little memory, so more of them can run than `each` starts.
    thread::scope(|scope| {
        for tests in tests.chunks(tests.len().div_ceil(3)) {
            scope.spawn(|| {
                each(tests, |(test, spirv)| {
                    let spirv = spirv.as_ref().map_err(|error| format!("{:#x}: {error}", test.number))?;
                    let is_different = compare(&runner, test, spirv)?;
                    different.fetch_add(usize::from(is_different), Ordering::Relaxed);
                    Ok(())
                });
            });
        }
    });
    let different = different.into_inner();
    assert!(different <= 50, "{different} shaders differ with negative numbers");
}

/// Fails if the results differ for positive numbers, and says whether they differ for others.
///
/// The logarithm and the root of a negative number are no numbers, but a compiler may turn `exp2(log2(x) * 1.0)` into
/// `x`. `llvmpipe` does so for one translation and not for the other. A graphics card from Nvidia gave the same results
/// for all of these shaders.
fn compare(runner: &Runner, test: &Test, spirv: &[u32]) -> Result<bool, String> {
    let source = &test.translation.source;
    let threads = source.split_once("@workgroup_size(").map(|(_, rest)| {
        let numbers = rest.split(')').next().unwrap().split(", ").map(|number| number.parse().unwrap());
        let numbers: Vec<_> = numbers.collect();
        (numbers[0], numbers[1], numbers[2])
    });
    let shaders = [runner.wgsl(source), runner.spirv(spirv, threads.unwrap_or_default())];
    let setting = Setting {
        stage: test.program.stage,
        bindings: &test.translation.bindings,
        inputs: &test.inputs,
        flat: test.program.flat_inputs(),
        targets: test.targets.len(),
        seeds: &[0, 1],
        small: source.contains("loop {"),
    };
    let [ours, theirs] = &runner.run(&shaders, &setting)[..] else { unreachable!() };
    // The outputs come last, each with the same size. Numbers that a shader does not write can be anything.
    let size = ours.len() / setting.seeds.len();
    let start = size - test.targets.len() * TARGET_SIZE;
    let is_written = |place: usize| match (place % size).checked_sub(start) {
        Some(place) => test.targets[place / TARGET_SIZE] & 1 << (place % 4) != 0,
        None => true,
    };
    let different: Vec<_> =
        (0..ours.len()).filter(|&place| is_written(place) && !is_same(ours[place], theirs[place])).collect();
    match different.first() {
        Some(&first) if first < size || test.is_strict => Err(format!(
            "{:?} {:#x}: {} of {} differ, first {first}: {:#x} and {:#x}",
            test.program.stage,
            test.number,
            different.len(),
            ours.len(),
            ours[first],
            theirs[first],
        )),
        first => Ok(first.is_some()),
    }
}

/// Translators can compute steps in one or two operations, which changes the last digits.
fn is_same(a: u32, b: u32) -> bool {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    // Some textures have numbers of two bytes.
    let is_none = |half: u32| half & 0x7fff > 0x7c00;
    let same_half = |a: u32, b: u32| a == b || is_none(a) && is_none(b);
    let same_halves = same_half(a & 0xffff, b & 0xffff) && same_half(a >> 16, b >> 16);
    // Small whole numbers look like fractions that are almost zero.
    let is_whole = x.is_subnormal() || y.is_subnormal();
    same_halves || (x.is_nan() && y.is_nan()) || !is_whole && (x - y).abs() <= 1e-3 * x.abs().max(y.abs()).max(1e-2)
}
