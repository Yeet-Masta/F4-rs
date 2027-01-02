//! Turns the game's compiled shaders into ones for `wgpu`.
//!
//! The game only has them compiled for Direct3D 11, in Microsoft's format `DXBC`. [`Program`] reads that, and
//! [`translate`] writes it in WGSL.

mod program;
mod wgsl;

pub use program::{Component, Dimension, Program, Signature, Stage, SystemValue};
pub(crate) use wgsl::{BONES, DEPTH_FROM_PLACE};
pub use wgsl::{Binding, BindingKind, STORAGE_FORMAT, Translation, translate, translate_for_picture};

/// Why a shader cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The program could not be read.
    #[error(transparent)]
    Format(#[from] f4_formats::Error),
    /// The program does something that no shader of the game did so far, or that `wgpu` cannot do.
    #[error("cannot translate {0}")]
    Unsupported(String),
}

/// The result of using a shader.
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::{Binding, BindingKind, Error, Program, Stage, SystemValue, translate, translate_for_picture};

    /// Puts chunks together to a shader.
    fn shader(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut data = b"DXBC".to_vec();
        data.extend([0; 24]);
        data.extend((chunks.len() as u32).to_le_bytes());
        let mut offset = 32 + chunks.len() * 4;
        for (_, chunk) in chunks {
            data.extend((offset as u32).to_le_bytes());
            offset += 8 + chunk.len();
        }
        for (tag, chunk) in chunks {
            data.extend(*tag);
            data.extend((chunk.len() as u32).to_le_bytes());
            data.extend(chunk);
        }
        data
    }

    fn bytes(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    /// A list of one value with four numbers with fractions.
    fn signature(name: &str, system: u32) -> Vec<u8> {
        [bytes(&[1, 8, 32, 0, system, 3, 0, 0xf]), name.as_bytes().to_vec(), vec![0]].concat()
    }

    /// A shader with these instructions.
    fn with_code(stage: u32, input: Vec<u8>, output: Vec<u8>, code: &[u32]) -> Vec<u8> {
        let code = [&[stage << 16 | 0x50, code.len() as u32 + 2], code].concat();
        shader(&[(b"ISGN", input), (b"OSGN", output), (b"SHEX", bytes(&code))])
    }

    const RETURN: u32 = 0x0100_003e;

    #[rustfmt::skip]
    const CODE: [u32; 32] = [
        // dcl_constantbuffer cb1[2]
        0x0400_0059, 0x0020_8e46, 1, 2,
        // dcl_input_ps constant v0.xyzw
        0x0300_0862, 0x0010_10f2, 0,
        // dcl_temps 1
        0x0200_0068, 1,
        // mad_sat r0.xz, v0.zyxw, -|cb1[1].xxxx|, l(1, 0.5, -2, infinity)
        0x0e00_2032, 0x0010_0052, 0, 0x0010_1c66, 0, 0x8020_8006, 0xc1, 1, 1,
        0x0000_4002, 0x3f80_0000, 0x3f00_0000, 0xc000_0000, 0x7f80_0000,
        // ne o0.xyzw, r0.xyzw, r0.wwww
        0x0700_0039, 0x0010_20f2, 0, 0x0010_0e46, 0, 0x0010_0ff6, 0,
        // discard_nz r0.x
        0x0300_0000 | 1 << 18 | 13, 0x0010_000a,
    ];

    #[test]
    fn translates() {
        let code = [&CODE[..], &[0, RETURN]].concat();
        let program = Program::read(&with_code(0, signature("TEXCOORD", 0), signature("SV_Target", 0), &code)).unwrap();
        assert_eq!(program.stage, Stage::Pixel);
        assert_eq!((program.inputs[0].name.as_str(), program.inputs[0].system), ("TEXCOORD", None));
        assert_eq!(program.outputs[0].system, Some(SystemValue::Target));
        assert_eq!(program.flat_inputs(), 1);
        let translation = translate(&program, 0).unwrap();
        assert_eq!(translation.bindings, [Binding { number: 1, slot: 1, kind: BindingKind::Constants(2) }]);
        let body = translation.source.split_once("fn run() {\n").unwrap().1;
        let expected = "    var r0: vec4<u32>;\n    \
            {\n        \
                let result = bitcast<vec2<u32>>(saturate(bitcast<vec2<f32>>(v[0].zx) \
                    * -(abs(bitcast<vec2<f32>>(cb1[1].xx))) + vec2<f32>(1.0f, -2.0f)));\n        \
                r0.x = result.x;\n        \
                r0.z = result.y;\n    \
            }\n    \
            o[0] = select(vec4<u32>(0xffffffffu), vec4<u32>(0u), \
                bitcast<vec4<f32>>(r0.xyzw) == bitcast<vec4<f32>>(r0.wwww));\n    \
            if r0.x != 0u { discard; }\n    \
            return;\n}\n";
        assert_eq!(body, expected);
        assert!(translation.source.contains("@location(0) @interpolate(flat) v0: vec4<f32>"));
    }

    #[test]
    fn corners_need_a_place() {
        let read = |system| {
            let shader = with_code(1, signature("POSITION", 0), signature("SV_POSITION", system), &[RETURN]);
            translate(&Program::read(&shader).unwrap(), 0)
        };
        assert!(read(1).unwrap().source.contains("output.position = bitcast<vec4<f32>>(o[0]);"));
        assert!(matches!(read(0), Err(Error::Unsupported(_))));
    }

    #[rustfmt::skip]
    const READS_DEPTH: [u32; 23] = [
        // dcl_sampler s0
        0x0300_005a, 0x0010_6000, 0,
        // dcl_resource_texture2d (float) t3
        0x0400_1858, 0x0010_7000, 3, 0x5555,
        // dcl_temps 1
        0x0200_0068, 1,
        // sample r0.xyzw, v0.xyxx, t3.xyzw, s0
        0x0900_0045, 0x0010_00f2, 0, 0x0010_1046, 0, 0x0010_7e46, 3, 0x0010_6000, 0,
        // mov oDepth, r0.x
        0x0400_0036, 0x0000_c001, 0x0010_000a, 0,
        RETURN,
    ];

    #[test]
    fn pixels_see_the_depths_of_the_game() {
        let shader = with_code(0, signature("SV_Position", 1), signature("SV_Depth", 0), &READS_DEPTH);
        let program = Program::read(&shader).unwrap();
        let sources = [
            translate(&program, 0).unwrap(),
            translate_for_picture(&program, 0, None).unwrap(),
            translate_for_picture(&program, 0, Some(3)).unwrap(),
        ]
        .map(|translation| translation.source);
        let has = |text: &str| sources.each_ref().map(|source| source.contains(text));
        assert_eq!(has("vec4<f32>(position.xy, position.z, 1.0 / position.w)"), [true, false, false]);
        assert_eq!(has("vec4<f32>(position.xy, 1.0 - position.z, 1.0 / position.w)"), [false, true, true]);
        assert_eq!(has("output.depth = bitcast<f32>(depth);"), [true, false, false]);
        assert_eq!(has("output.depth = 1.0 - bitcast<f32>(depth);"), [false, true, true]);
        assert_eq!(has("vec4<f32>(-1.0, 1.0, 1.0, 1.0) * textureSample(t3, s0, "), [false, false, true]);
    }

    #[test]
    fn corners_get_our_depths() {
        let shader = with_code(1, signature("POSITION", 0), signature("SV_POSITION", 1), &[RETURN]);
        let translation = translate_for_picture(&Program::read(&shader).unwrap(), 0, None).unwrap();
        assert_eq!(translation.bindings, [Binding { number: 14, slot: 14, kind: BindingKind::Constants(1) }]);
        let place = translation.source.find("output.position = bitcast<vec4<f32>>(o[0]);").unwrap();
        assert!(translation.source[place..].contains("output.position.z = select(depth, 0.0, "));
    }

    #[test]
    fn corners_can_name_256_bones() {
        // dcl_constantbuffer cb10[180]
        let code = [0x0400_0059, 0x0020_8e46, 10, 180, RETURN];
        let shader = with_code(1, signature("POSITION", 0), signature("SV_POSITION", 1), &code);
        let translation = translate(&Program::read(&shader).unwrap(), 0).unwrap();
        assert_eq!(translation.bindings, [Binding { number: 10, slot: 10, kind: BindingKind::Constants(768) }]);
        assert!(translation.source.contains("cb10: array<vec4<u32>, 768>"));
    }

    #[test]
    fn what_is_unknown_is_an_error() {
        let program =
            |stage, code: &[u32]| Program::read(&with_code(stage, signature("A", 0), signature("SV_Target", 0), code));
        assert!(program(0, &[RETURN]).is_ok());
        assert!(matches!(program(3, &[RETURN]), Err(Error::Unsupported(_))));
        assert!(matches!(program(0, &[0x0100_07ff]), Err(Error::Unsupported(_))));
        assert!(matches!(program(0, &[0x0300_0036]), Err(Error::Format(_))));
        assert!(matches!(Program::read(b"DXBC"), Err(Error::Format(_))));
        assert!(matches!(Program::read(&shader(&[])), Err(Error::Format(_))));
    }
}
