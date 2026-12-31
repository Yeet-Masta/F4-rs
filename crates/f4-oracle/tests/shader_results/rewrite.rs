//! Changes compiled shaders so that all they compute can be read back.
//!
//! Shaders for corners become shaders for pixels, whose outputs are pixels of whole numbers: the same bits. And
//! buffers become ones that can be written, which `vkd3d-shader` treats like `wgpu` does.

/// How many pictures a shader can draw at once.
pub const TARGETS: u32 = 8;

const DECLARE_INPUT: u32 = 95;
const DECLARE_INPUT_VALUE: u32 = 96;
const DECLARE_PIXEL_INPUT: u32 = 98;
const DECLARE_OUTPUT: u32 = 101;
const DECLARE_OUTPUT_VALUE: u32 = 103;
const DECLARE_TEMPS: u32 = 104;
const DECLARE_STORAGE_BUFFER: u32 = 157;
const DECLARE_BUFFER: u32 = 161;
const DECLARE_ITEMS: u32 = 162;
const CUSTOM_DATA: u32 = 53;
const MOVE: u32 = 54;
const LEVEL_OF_DETAIL: u32 = 108;

/// Numbers of 4 bytes.
pub fn words(data: &[u8]) -> Vec<u32> {
    data.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word)).collect()
}

/// A shader in numbers of 4 bytes, taken apart.
pub struct Parts {
    chunks: Vec<(u32, Vec<u32>)>,
}

const INPUTS: u32 = u32::from_le_bytes(*b"ISGN");
const OUTPUTS: u32 = u32::from_le_bytes(*b"OSGN");
const CODE: u32 = u32::from_le_bytes(*b"SHEX");

/// A value between stages: its register, what it is for, what its numbers are, and which it has.
#[derive(Clone, Copy, Debug)]
pub struct Value {
    pub register: u32,
    pub system: u32,
    pub component: u32,
    pub mask: u32,
}

impl Parts {
    pub fn new(code: &[u8]) -> Self {
        let words = words(code);
        let chunks = words[8..8 + words[7] as usize].iter().map(|&offset| {
            let start = offset as usize / 4;
            (words[start], words[start + 2..start + 2 + words[start + 1] as usize / 4].to_vec())
        });
        Self { chunks: chunks.collect() }
    }

    fn chunk(&mut self, tag: u32) -> &mut Vec<u32> {
        &mut self.chunks.iter_mut().find(|chunk| chunk.0 == tag).unwrap().1
    }

    pub fn stage(&mut self) -> u32 {
        self.chunk(CODE)[0] >> 16
    }

    pub fn put_together(&self) -> Vec<u32> {
        let mut words = vec![u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, 0, self.chunks.len() as u32];
        let mut offset = 8 + self.chunks.len();
        for (_, chunk) in &self.chunks {
            words.push(offset as u32 * 4);
            offset += 2 + chunk.len();
        }
        for (tag, chunk) in &self.chunks {
            words.extend([*tag, chunk.len() as u32 * 4]);
            words.extend(chunk);
        }
        words[6] = words.len() as u32 * 4;
        words
    }

    /// The values that a stage takes or gives. Those that share a register are one, unless Direct3D uses them.
    fn values(&mut self, tag: u32) -> Vec<Value> {
        let chunk = self.chunk(tag);
        let mut values: Vec<Value> = Vec::new();
        for &[_, _, system, component, register, mask] in &chunk[2..].as_chunks().0[..chunk[0] as usize] {
            let mask = mask & 0xf;
            let same = |other: &&mut Value| other.register == register && other.system == 0 && system == 0;
            match values.iter_mut().find(same) {
                Some(other) => other.mask |= mask,
                None => values.push(Value { register, system, component, mask }),
            }
        }
        values
    }

    fn set_values(&mut self, tag: u32, name: &[u8; 12], values: &[Value]) {
        let end = (2 + values.len() * 6) as u32 * 4;
        let mut chunk = vec![values.len() as u32, 8];
        for value in values {
            // Inputs also say which of their numbers are read. For outputs this would be what is never written.
            let used = if tag == INPUTS { value.mask << 8 } else { 0 };
            chunk.extend([end, value.register, value.system, value.component, value.register, value.mask | used]);
        }
        chunk.extend(name.chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())));
        *self.chunk(tag) = chunk;
    }

    /// Changes the shader. It draws its outputs from `first` on. Gives what it needs, how many outputs it has, and
    /// which numbers of each output it writes.
    pub fn rewrite(&mut self, first: u32) -> (Vec<Value>, u32, Vec<u32>) {
        let is_vertex = self.stage() == 1;
        if self.stage() == 5 {
            self.rewrite_code(false, 0);
            return (Vec::new(), 0, Vec::new());
        }
        let mut inputs = self.values(INPUTS);
        if is_vertex {
            inputs.iter_mut().for_each(|value| value.system = 0);
        }
        for value in inputs.iter_mut().filter(|value| value.system == 0) {
            value.mask = 0xf;
        }
        let mut outputs = self.values(OUTPUTS);
        // Depth has no register.
        outputs.retain(|value| value.register != u32::MAX);
        let count = outputs.iter().map(|value| value.register + 1).max().unwrap_or(0);
        let mut drawn: Vec<Value> = Vec::new();
        let mut masks = vec![0; count.saturating_sub(first).min(TARGETS) as usize];
        for value in outputs {
            let register = value.register.wrapping_sub(first);
            if let Some(mask) = masks.get_mut(register as usize) {
                *mask |= value.mask;
            }
            if register < TARGETS && drawn.iter().all(|other| other.register != register) {
                drawn.push(Value { register, system: 0, component: 1, mask: 0xf });
            }
        }
        self.set_values(INPUTS, b"TEXCOORD\0\0\0\0", &inputs);
        self.set_values(OUTPUTS, b"SV_Target\0\0\0", &drawn);
        self.rewrite_code(is_vertex, first);
        (inputs, count, masks)
    }

    fn rewrite_code(&mut self, is_vertex: bool, first: u32) {
        let mut buffers = Vec::new();
        // What is not drawn goes to registers after the others.
        let mut temps = 0;
        for instruction in instructions(self.chunk(CODE)) {
            match instruction[0] & 0x7ff {
                DECLARE_BUFFER | DECLARE_ITEMS => buffers.push(instruction[2]),
                DECLARE_TEMPS => temps = instruction[1],
                _ => {}
            }
        }
        let mut result = vec![self.chunk(CODE)[0], 0];
        if is_vertex {
            result[0] &= 0xffff;
        }
        if temps == 0 {
            result.extend([DECLARE_TEMPS | 2 << 24, 32]);
        }
        let mut edit = Edit { buffers, temps, first };
        for instruction in instructions(self.chunk(CODE)) {
            let mut instruction = instruction.to_vec();
            let number = instruction[0] & 0x7ff;
            let start = result.len();
            match number {
                CUSTOM_DATA => {}
                DECLARE_TEMPS => instruction[1] += 32,
                DECLARE_BUFFER | DECLARE_ITEMS => {
                    instruction[0] = instruction[0] + DECLARE_STORAGE_BUFFER - DECLARE_BUFFER;
                    edit.operand(&mut instruction, 1);
                }
                DECLARE_INPUT | DECLARE_INPUT_VALUE if is_vertex => {
                    // Numbers of corners and copies are whole ones, which do not change within a triangle.
                    let (way, length) = if number == DECLARE_INPUT { (2, 3) } else { (1, 3) };
                    instruction.truncate(length);
                    instruction[0] = DECLARE_PIXEL_INPUT | way << 11 | (length as u32) << 24;
                }
                DECLARE_OUTPUT | DECLARE_OUTPUT_VALUE if instruction.len() > 2 => {
                    let register = instruction[2].wrapping_sub(first);
                    if register >= TARGETS {
                        continue;
                    }
                    instruction.truncate(3);
                    instruction[0] = DECLARE_OUTPUT | 3 << 24;
                    instruction[2] = register;
                }
                LEVEL_OF_DETAIL => {
                    // Each driver has its own way to estimate it. Both shaders get the same number here.
                    let end = edit.operand(&mut instruction, 1);
                    instruction.truncate(end);
                    instruction.extend([
                        0x4002,
                        1.5f32.to_bits(),
                        1.5f32.to_bits(),
                        1.5f32.to_bits(),
                        1.5f32.to_bits(),
                    ]);
                    instruction[0] = MOVE | (instruction.len() as u32) << 24;
                }
                // Declarations have nothing else to change.
                88..=107 | 113..=121 | 142..=162 => {}
                _ => {
                    let mut at = 1;
                    let mut token = instruction[0];
                    while token >> 31 != 0 {
                        token = instruction[at];
                        at += 1;
                    }
                    while at < instruction.len() {
                        at = edit.operand(&mut instruction, at);
                    }
                }
            }
            result.extend(instruction);
            debug_assert!(result.len() > start);
        }
        result[1] = result.len() as u32;
        *self.chunk(CODE) = result;
    }
}

fn instructions(code: &[u32]) -> impl Iterator<Item = &[u32]> {
    let mut rest = &code[2..code[1] as usize];
    std::iter::from_fn(move || {
        let first = *rest.first()?;
        let length = if first & 0x7ff == CUSTOM_DATA { rest[1] } else { first >> 24 & 0x7f };
        let (instruction, others) = rest.split_at(length as usize);
        rest = others;
        Some(instruction)
    })
}

struct Edit {
    buffers: Vec<u32>,
    temps: u32,
    first: u32,
}

impl Edit {
    /// Changes an operand and gives the place after it.
    fn operand(&mut self, words: &mut [u32], start: usize) -> usize {
        const TEMP: u32 = 0;
        const OUTPUT: u32 = 2;
        const IMMEDIATE: u32 = 4;
        const RESOURCE: u32 = 7;
        const STORAGE: u32 = 30;
        let token = words[start];
        let mut at = start + 1;
        let mut extended = token;
        while extended >> 31 != 0 {
            extended = words[at];
            at += 1;
        }
        let kind = token >> 12 & 0xff;
        let set_kind = |words: &mut [u32], kind: u32| words[start] = token & !(0xff << 12) | kind << 12;
        match kind {
            IMMEDIATE => return at + if token & 3 == 1 { 1 } else { 4 },
            RESOURCE => {
                if let Some(place) = self.buffers.iter().position(|&slot| slot == words[at]) {
                    set_kind(words, STORAGE);
                    // The shaders that compute write to registers before these.
                    words[at] = place as u32 + 8;
                }
            }
            OUTPUT => {
                assert_eq!(token >> 22 & 7, 0, "an output that depends on a register");
                let register = words[at].wrapping_sub(self.first);
                if register < TARGETS {
                    words[at] = register;
                } else {
                    set_kind(words, TEMP);
                    words[at] += self.temps;
                }
            }
            _ => {}
        }
        for dimension in 0..token >> 20 & 3 {
            match token >> (22 + 3 * dimension) & 7 {
                0 => at += 1,
                2 => at = self.operand(words, at),
                3 => at = self.operand(words, at + 1),
                other => panic!("an index of kind {other}"),
            }
        }
        at
    }
}
