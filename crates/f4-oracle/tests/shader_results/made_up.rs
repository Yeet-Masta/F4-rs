//! Shaders that try each operation with numbers that the game's shaders may not meet here.

/// An operation: its number, how many results and operands it has, and whether it works on numbers with fractions.
struct Operation {
    number: u32,
    results: u32,
    operands: u32,
    is_float: bool,
}

const fn float(number: u32, operands: u32) -> Operation {
    Operation { number, results: 1, operands, is_float: true }
}

const fn whole(number: u32, operands: u32) -> Operation {
    Operation { number, results: 1, operands, is_float: false }
}

#[rustfmt::skip]
const OPERATIONS: [Operation; 53] = [
    // add, div, dp2, dp3, dp4, eq, exp, frc, ftoi, ftou, ge
    float(0, 2), float(14, 2), float(15, 2), float(16, 2), float(17, 2), float(24, 2), float(25, 1), float(26, 1),
    float(27, 1), float(28, 1), float(29, 2),
    // log, lt, mad, min, max, mov, movc, mul, ne
    float(47, 1), float(49, 2), float(50, 3), float(51, 2), float(52, 2), float(54, 1), float(55, 3), float(56, 2),
    float(57, 2),
    // round_ne, round_ni, round_pi, round_z, rsq, sqrt, rcp, f32tof16
    float(64, 1), float(65, 1), float(66, 1), float(67, 1), float(68, 1), float(75, 1), float(129, 1), float(130, 1),
    // and, iadd, ieq, ige, ilt, imad, imax, imin, ine, ineg
    whole(1, 2), whole(30, 2), whole(32, 2), whole(33, 2), whole(34, 2), whole(35, 3), whole(36, 2), whole(37, 2),
    whole(39, 2), whole(40, 1),
    // ishl, ishr, itof, not, or, ult, umax, umin, ushr, utof, xor
    whole(41, 2), whole(42, 2), whole(43, 1), whole(59, 1), whole(60, 2), whole(79, 2), whole(83, 2),
    whole(84, 2), whole(85, 2), whole(86, 1), whole(87, 2),
    // f16tof32, ubfe, ibfe, bfi
    whole(131, 1), whole(138, 3), whole(139, 3), whole(140, 4),
];

/// sincos, udiv and imul have two results.
const PAIRS: [Operation; 3] = [
    Operation { number: 77, results: 2, operands: 1, is_float: true },
    Operation { number: 78, results: 2, operands: 2, is_float: false },
    Operation { number: 38, results: 2, operands: 2, is_float: false },
];

/// Shaders with their numbers, and whether all their results must be the same for negative numbers too.
pub fn made_up() -> Vec<(Vec<u8>, u32, bool)> {
    let arithmetic = OPERATIONS.iter().chain(&PAIRS).map(|operation| {
        let is_strict = !needs_positive(operation);
        (put_together(&try_out(operation)), 0xf000_0000 | operation.number, is_strict)
    });
    arithmetic.chain([(put_together(&read_textures()), 0xf100_0000, true)]).collect()
}

/// The logarithm and the roots of negative numbers are no numbers.
fn needs_positive(operation: &Operation) -> bool {
    matches!(operation.number, 47 | 68 | 75)
}

const RETURN: u32 = 0x0100_003e;

/// Shows the results for eight different places in a buffer.
fn try_out(operation: &Operation) -> Vec<u32> {
    // dcl_constantBuffer cb0[64], and the outputs
    let mut code = vec![0x0400_0059, 0x0020_8e46, 0, 64];
    code.extend((0..8).flat_map(|output| [0x0300_0065, 0x0010_20f2, output]));
    let has_sign = operation.is_float && !needs_positive(operation);
    for output in 0..8 / operation.results {
        let mut words = vec![operation.number];
        match operation.number {
            // The upper half of the product is not needed.
            38 => words.extend([0xd000, 0x0010_20f2, output]),
            _ => words.extend((0..operation.results).flat_map(|result| [0x0010_20f2, output + result * 4])),
        }
        // Half of them keep the result between 0 and 1.
        let has_range = operation.is_float && !matches!(operation.number, 24 | 27..=29 | 49 | 57 | 130);
        if has_range && output % 2 == 1 {
            words[0] |= 1 << 13;
        }
        for operand in 0..operation.operands {
            let register = output * 5 + operand;
            match output % 4 {
                // Negative, and negative without a sign, with another order of the numbers.
                2 if has_sign => words.extend([0x8020_81b6, 0x41, 0, register]),
                3 if has_sign => words.extend([0x8020_8e46, 0xc1, 0, register]),
                _ => words.extend([0x0020_8e46, 0, register]),
            }
        }
        words[0] |= (words.len() as u32) << 24;
        code.extend(words);
    }
    code.push(RETURN);
    code
}

/// Reads textures beside the place that is asked for, and their sizes.
fn read_textures() -> Vec<u32> {
    const OFFSET: u32 = 1 | 2 << 9 | 0xd << 13;
    const DEEP: u32 = 1 | 1 << 9 | 0xe << 13 | 3 << 17;
    #[rustfmt::skip]
    let code = vec![
        // dcl_constantBuffer cb0[64], dcl_sampler s0 and s1
        0x0400_0059, 0x0020_8e46, 0, 64, 0x0300_005a, 0x0010_6000, 0, 0x0300_005a, 0x0010_6000, 1,
        // dcl_resource_texture2d t0, texture3d t1, texture2darray t2, all with floats
        0x0400_0058 | 3 << 11, 0x0010_7000, 0, 0x5555,
        0x0400_0058 | 5 << 11, 0x0010_7000, 1, 0x5555,
        0x0400_0058 | 8 << 11, 0x0010_7000, 2, 0x5555,
        0x0300_0065, 0x0010_20f2, 0, 0x0300_0065, 0x0010_20f2, 1, 0x0300_0065, 0x0010_20f2, 2, 0x0300_0065, 0x0010_20f2, 3,
        0x0300_0065, 0x0010_20f2, 4, 0x0300_0065, 0x0010_20f2, 5,
        // dcl_temps 1
        0x0200_0068, 1,
        // sample_l(2, -3) o0, cb0[0], t0, s0, cb0[1].x
        0x8000_0048 | 13 << 24, OFFSET, 0x0010_20f2, 0, 0x0020_8e46, 0, 0, 0x0010_7e46, 0, 0x0010_6000, 0, 0x4001, 0x3f00_0000,
        // sample_l(1, -2, 3) o1, cb0[2], t1.wzyx, s1, 0.5
        0x8000_0048 | 13 << 24, DEEP, 0x0010_20f2, 1, 0x0020_8e46, 0, 2, 0x0010_71b6, 1, 0x0010_6000, 1, 0x4001, 0x3f00_0000,
        // sample_l(2, -3) o2, cb0[3], t2, s0, 0.5
        0x8000_0048 | 13 << 24, OFFSET, 0x0010_20f2, 2, 0x0020_8e46, 0, 3, 0x0010_7e46, 2, 0x0010_6000, 0, 0x4001, 0x3f00_0000,
        // ld(2, -3) o3, l(4, 5, 0, 1), t0
        0x8000_002d | 11 << 24, OFFSET, 0x0010_20f2, 3, 0x4e02, 4, 5, 0, 1, 0x0010_7e46, 0,
        // resinfo_uint o4, 1, t2 and resinfo o5, 1, t1
        0x0700_003d | 2 << 11, 0x0010_20f2, 4, 0x4001, 1, 0x0010_7e46, 2,
        0x0700_003d, 0x0010_20f2, 5, 0x4001, 1, 0x0010_7e46, 1,
        RETURN,
    ];
    code
}

/// Makes a shader for pixels without inputs. The names of its outputs are set later.
fn put_together(code: &[u32]) -> Vec<u8> {
    let outputs = code.windows(3).filter(|words| words[0] == 0x0300_0065).count() as u32;
    let output = |register| [8, register, 0, 3, register, 0xf];
    let output: Vec<_> = [outputs, 8].into_iter().chain((0..outputs).flat_map(output)).collect();
    let code = [&[0x50, code.len() as u32 + 2], code].concat();
    let mut words = vec![u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, 0, 3];
    let chunks = [(b"ISGN", vec![0, 8]), (b"OSGN", output), (b"SHEX", code)];
    let mut offset = 44;
    for (_, chunk) in &chunks {
        words.push(offset);
        offset += 8 + chunk.len() as u32 * 4;
    }
    for (tag, chunk) in chunks {
        words.extend([u32::from_le_bytes(*tag), chunk.len() as u32 * 4]);
        words.extend(chunk);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}
