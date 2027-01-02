#[test]
fn dump() {
    use f4_formats::shader::read_shaders;
    use f4_render::shader::{Program, translate_for_picture};
    f4_oracle::data::check_archived(".fxp", |_, contents| {
        let groups = read_shaders(&contents).map_err(|error| error.to_string())?;
        for (stage, list) in [("vs", &groups[4].vertex), ("ps", &groups[4].pixel)] {
            for shader in list.iter().filter(|shader| shader.number & 0x300_0000 != 0) {
                println!("{stage} {:#x} {:?}", shader.number, &shader.constants[..24]);
                let program = Program::read(shader.code).unwrap();
                let source = translate_for_picture(&program, 0, None).unwrap().source;
                std::fs::write(format!("/home/user/F4-rs/private/work/{stage}_{:x}.wgsl", shader.number), source)
                    .unwrap();
            }
        }
        for (index, group) in groups.iter().enumerate() {
            println!("group {index}: {} {}", group.vertex.len(), group.pixel.len());
        }
        Ok(())
    });
}
