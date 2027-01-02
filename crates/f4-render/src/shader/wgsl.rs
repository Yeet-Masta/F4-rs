//! Writes programs in WGSL.
//!
//! Registers have no types in `DXBC`, so all of them are `vec4<u32>`, and each operation reads them as what it
//! needs. That keeps all bits as they are.

use std::{collections::BTreeMap, fmt::Write as _};

use wgpu::{
    BindGroupLayoutEntry, BindingType, BufferBindingType, SamplerBindingType, ShaderStages, StorageTextureAccess,
    TextureFormat, TextureSampleType, TextureViewDimension,
};

use super::{
    Component, Dimension, Error, Program, Result, Signature, Stage, SystemValue,
    program::{Components, Declaration, Index, Instruction, Op, Operand, Place},
};
use crate::depths::FROM_PLACE;

/// A shader in WGSL. Its entry point is called `main`.
#[derive(Clone, Debug, PartialEq)]
pub struct Translation {
    /// Its text.
    pub source: String,
    /// What it needs, all in the group [`Stage::group`].
    pub bindings: Vec<Binding>,
}

/// Something that a shader needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// Its number in the group.
    pub number: u32,
    /// Its register in Direct3D, where each kind has its own numbers.
    pub slot: u32,
    /// What it is.
    pub kind: BindingKind,
}

/// What a [`Binding`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingKind {
    /// A buffer with this many constants, of four numbers each.
    Constants(u32),
    /// A texture.
    Texture {
        /// How many directions it has.
        dimension: Dimension,
        /// What its numbers are.
        component: Component,
        /// Whether it has depths, which are compared.
        is_depth: bool,
    },
    /// A buffer.
    Buffer,
    /// What says how a texture is read.
    Sampler {
        /// Whether it compares what it reads with a number.
        compares: bool,
    },
    /// A texture that the shader writes.
    StorageTexture,
    /// A buffer that the shader writes.
    StorageBuffer,
}

impl BindingKind {
    /// What is added to a register for the number of its binding.
    pub(crate) fn first(self) -> u32 {
        match self {
            Self::Constants(_) => 0,
            // Direct3D has 14 buffers with constants, 128 textures and buffers, 16 samplers and 8 to write.
            Self::Texture { .. } | Self::Buffer => 16,
            Self::Sampler { .. } => 144,
            Self::StorageTexture | Self::StorageBuffer => 160,
        }
    }
}

/// The pixels of textures that shaders write.
pub const STORAGE_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

impl Binding {
    /// What `wgpu` wants to know about it if the texture in a slot has the depth of a picture, which cannot be smoothed.
    pub(crate) fn layout_with_depth(self, stage: Stage, depth_slot: Option<u32>) -> BindGroupLayoutEntry {
        let mut entry = self.layout(stage);
        if Some(self.slot) == depth_slot {
            match &mut entry.ty {
                BindingType::Texture { sample_type, .. } => {
                    *sample_type = TextureSampleType::Float { filterable: false };
                }
                BindingType::Sampler(kind) => *kind = SamplerBindingType::NonFiltering,
                _ => {}
            }
        }
        entry
    }

    /// What `wgpu` wants to know about it.
    pub fn layout(self, stage: Stage) -> BindGroupLayoutEntry {
        let buffer = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let ty = match self.kind {
            BindingKind::Constants(_) => buffer(BufferBindingType::Uniform),
            BindingKind::Buffer => buffer(BufferBindingType::Storage { read_only: true }),
            BindingKind::StorageBuffer => buffer(BufferBindingType::Storage { read_only: false }),
            BindingKind::Texture { dimension, component, is_depth } => BindingType::Texture {
                sample_type: match component {
                    _ if is_depth => TextureSampleType::Depth,
                    Component::Float => TextureSampleType::Float { filterable: true },
                    Component::Int => TextureSampleType::Sint,
                    Component::Uint => TextureSampleType::Uint,
                },
                view_dimension: dimension.view(),
                multisampled: false,
            },
            BindingKind::Sampler { compares: true } => BindingType::Sampler(SamplerBindingType::Comparison),
            BindingKind::Sampler { compares: false } => BindingType::Sampler(SamplerBindingType::Filtering),
            BindingKind::StorageTexture => BindingType::StorageTexture {
                access: StorageTextureAccess::WriteOnly,
                format: STORAGE_FORMAT,
                view_dimension: TextureViewDimension::D2,
            },
        };
        let visibility = match stage {
            Stage::Pixel => ShaderStages::FRAGMENT,
            Stage::Compute => ShaderStages::COMPUTE,
            _ => ShaderStages::VERTEX,
        };
        BindGroupLayoutEntry { binding: self.number, visibility, ty, count: None }
    }
}

impl Dimension {
    /// How `wgpu` calls it.
    pub fn view(self) -> TextureViewDimension {
        match self {
            // `wgpu` has no lists of textures with one direction, and `translate` refuses them.
            Self::D1 | Self::D1Array => TextureViewDimension::D1,
            Self::D2 => TextureViewDimension::D2,
            Self::D3 => TextureViewDimension::D3,
            Self::Cube => TextureViewDimension::Cube,
            Self::D2Array => TextureViewDimension::D2Array,
            Self::CubeArray => TextureViewDimension::CubeArray,
        }
    }
}

impl Stage {
    /// The group for the bindings of this stage. Shaders for corners and for pixels are used together.
    pub fn group(self) -> u32 {
        u32::from(self == Self::Pixel)
    }
}

/// Writes a program in WGSL.
///
/// `flat` has the registers of inputs that do not change within a triangle, one bit for each. Shaders for corners
/// must say this about their outputs too, and only [`Program::flat_inputs`] of the shader for pixels knows it.
///
/// # Errors
///
/// If it does something that no shader of the game does, or that `wgpu` cannot do.
pub fn translate(program: &Program, flat: u32) -> Result<Translation> {
    write(program, flat, Depths::OfGame)
}

/// As [`translate`], for a shader that draws into a picture of the world or reads its depths. These are 1 near the camera
/// and 0 far away, and the program goes on seeing them as the game has them.
///
/// `depth_slot` is the texture with the depths, if the program reads it.
///
/// # Errors
///
/// As for [`translate`], or if it compares these depths while it reads them.
pub fn translate_for_picture(program: &Program, flat: u32, depth_slot: Option<u32>) -> Result<Translation> {
    write(program, flat, Depths::OfPicture { slot: depth_slot })
}

fn write(program: &Program, flat: u32, depths: Depths) -> Result<Translation> {
    let mut writer = Writer::new(program, depths);
    for instruction in &program.code {
        writer.instruction(instruction)?;
    }
    let body = writer.text;
    let mut source = String::new();
    let has = |wanted| program.outputs.iter().any(|value| value.system == Some(wanted));
    if program.stage == Stage::Vertex && !has(SystemValue::Position) {
        return unsupported("a shader for triangles that are divided");
    }
    if has(SystemValue::ClipDistance) {
        source.push_str("enable clip_distances;\n");
    }
    let bindings = declare(program, &writer.info, &mut source)?;
    write_entry(program, &writer.info, flat | program.flat_inputs(), &mut source)?;
    let _ = write!(source, "fn run() {{\n{}{body}}}\n", writer.info.locals);
    Ok(Translation { source, bindings })
}

impl Program {
    /// The registers of inputs that do not change within a triangle, one bit for each.
    pub fn flat_inputs(&self) -> u32 {
        let declared = self.declarations.iter().filter_map(|declaration| match declaration {
            Declaration::Flat(register) => Some(*register),
            _ => None,
        });
        declared.fold(0, |flat, register| flat | 1 << register)
    }
}

/// Which way the depths go that a program meets.
#[derive(Clone, Copy, Default, PartialEq)]
enum Depths {
    /// From 0 near the camera to 1, as the program thinks.
    #[default]
    OfGame,
    /// From 1 near the camera to 0, also in the texture in this slot.
    OfPicture { slot: Option<u32> },
}

/// What the code needs to know of the declarations.
#[derive(Default)]
struct Info {
    directions: Depths,
    textures: BTreeMap<u32, (Dimension, Component)>,
    /// Textures with a depth that is compared. WGSL has a type of its own for them.
    depths: Vec<u32>,
    /// Sizes of the items in buffers that have items, by the kind of the register and its number.
    strides: BTreeMap<(char, u32), u32>,
    /// What several threads can change at once, by the kind of the register and its number.
    atomics: Vec<(char, u32)>,
    writes_depth: bool,
    locals: String,
}

struct Writer {
    text: String,
    depth: usize,
    info: Info,
    /// For each `switch` around the current place, whether it has a default case, and the cases that are not written
    /// yet.
    switches: Vec<(bool, Vec<String>)>,
}

/// How an operation sees the bits of a register.
#[derive(Clone, Copy, PartialEq)]
enum As {
    Float,
    Int,
    Uint,
}

impl As {
    fn name(self) -> &'static str {
        match self {
            Self::Float => "f32",
            Self::Int => "i32",
            Self::Uint => "u32",
        }
    }

    fn vector(self, count: usize) -> String {
        if count == 1 { self.name().to_owned() } else { format!("vec{count}<{}>", self.name()) }
    }
}

const LETTERS: [char; 4] = ['x', 'y', 'z', 'w'];

fn letters(numbers: &[u8]) -> String {
    numbers.iter().map(|&number| LETTERS[usize::from(number)]).collect()
}

fn unsupported<T>(what: impl Into<String>) -> Result<T> {
    Err(Error::Unsupported(what.into()))
}

/// The atomic operation, and whether the program wants the old value.
fn atomic(op: Op) -> Option<(&'static str, bool)> {
    match op {
        Op::AtomicUmax => Some(("atomicMax", false)),
        Op::AtomicUmin => Some(("atomicMin", false)),
        Op::ImmAtomicIadd => Some(("atomicAdd", true)),
        _ => None,
    }
}

impl Writer {
    fn new(program: &Program, directions: Depths) -> Self {
        let mut info = Info { directions, ..Info::default() };
        for declaration in &program.declarations {
            match *declaration {
                Declaration::Temps(count) => {
                    for register in 0..count {
                        let _ = writeln!(info.locals, "    var r{register}: vec4<u32>;");
                    }
                }
                Declaration::IndexedTemps { register, size } => {
                    let _ = writeln!(info.locals, "    var x{register}: array<vec4<u32>, {size}>;");
                }
                Declaration::Texture { slot, dimension, component } => {
                    info.textures.insert(slot, (dimension, component));
                }
                Declaration::Buffer { slot, stride: Some(stride) } => {
                    info.strides.insert(('t', slot), stride);
                }
                Declaration::StorageBuffer { slot, stride: Some(stride) } => {
                    info.strides.insert(('u', slot), stride);
                }
                Declaration::Shared { slot, stride: Some(stride), .. } => {
                    info.strides.insert(('g', slot), stride);
                }
                _ => {}
            }
        }
        for instruction in &program.code {
            if instruction.op == Op::SampleCLz
                && let Some(Operand { place: Place::Resource(slot), .. }) = instruction.operands.get(2)
            {
                info.depths.push(*slot);
            }
            if let Some((_, has_result)) = atomic(instruction.op)
                && let Some(operand) = instruction.operands.get(usize::from(has_result))
            {
                info.atomics.extend(buffer(operand));
            }
            info.writes_depth |= instruction.operands.iter().any(|operand| operand.place == Place::Depth);
        }
        Self { text: String::new(), depth: 1, info, switches: Vec::new() }
    }

    fn line(&mut self, line: impl AsRef<str>) {
        let _ = writeln!(self.text, "{:1$}{2}", "", self.depth * 4, line.as_ref());
    }

    fn open(&mut self, line: impl AsRef<str>) {
        self.line(line);
        self.depth += 1;
    }

    fn close(&mut self) {
        self.depth -= 1;
        self.line("}");
    }

    fn index(&self, index: &Index) -> Result<String> {
        let Some(relative) = &index.relative else { return Ok(index.fixed.to_string()) };
        let relative = self.read(relative, &[0], As::Uint)?;
        Ok(if index.fixed == 0 { relative } else { format!("{relative} + {}u", index.fixed) })
    }

    /// The register of an operand.
    fn register(&self, place: &Place) -> Result<String> {
        Ok(match place {
            Place::Temp(register) => format!("r{register}"),
            Place::IndexedTemp(register, index) => format!("x{register}[{}]", self.index(index)?),
            Place::Input(index) => format!("v[{}]", self.index(index)?),
            Place::Output(index) => format!("o[{}]", self.index(index)?),
            Place::ConstantBuffer(slot, index) => format!("cb{slot}[{}]", self.index(index)?),
            Place::Constants(index) => format!("constants[{}]", self.index(index)?),
            Place::Depth => "depth".to_owned(),
            Place::Thread => "thread".to_owned(),
            Place::ThreadGroup => "thread_group".to_owned(),
            Place::ThreadInGroup => "thread_in_group".to_owned(),
            Place::ThreadNumberInGroup => "thread_number_in_group".to_owned(),
            Place::Immediate(_)
            | Place::Sampler(_)
            | Place::Resource(_)
            | Place::Storage(_)
            | Place::Shared(_)
            | Place::Nothing => return unsupported("a register that cannot be read like this"),
        })
    }

    /// The numbers of an operand for these numbers of the result.
    fn read(&self, operand: &Operand, wanted: &[u8], kind: As) -> Result<String> {
        let wanted: Vec<u8> = match operand.components {
            // This one has only one number.
            _ if operand.place == Place::ThreadNumberInGroup => Vec::new(),
            Components::Swizzle(places) => wanted.iter().map(|&number| places[usize::from(number)]).collect(),
            Components::One => Vec::new(),
            Components::None | Components::Mask(_) => wanted.to_vec(),
        };
        let count = wanted.len().max(1);
        let vector = kind.vector(count);
        let mut text = if let Place::Immediate(numbers) = operand.place {
            let numbers: Vec<_> = wanted.iter().map(|&number| literal(numbers[usize::from(number)], kind)).collect();
            if count == 1 { numbers.concat() } else { format!("{vector}({})", numbers.join(", ")) }
        } else {
            let register = self.register(&operand.place)?;
            let bits = if wanted.is_empty() { register } else { format!("{register}.{}", letters(&wanted)) };
            if kind == As::Uint { bits } else { format!("bitcast<{vector}>({bits})") }
        };
        if operand.is_absolute {
            text = format!("abs({text})");
        }
        if operand.is_negative {
            text = if kind == As::Uint {
                format!("bitcast<{vector}>(-bitcast<{}>({text}))", As::Int.vector(count))
            } else {
                format!("-({text})")
            };
        }
        Ok(text)
    }

    /// Writes a result, which has as many numbers as the operand takes.
    fn write(&mut self, operand: &Operand, result: &str, kind: As, saturates: bool) -> Result<()> {
        let mask = mask(operand);
        let result = if saturates { format!("saturate({result})") } else { result.to_owned() };
        let result = match kind {
            As::Uint => result,
            As::Float | As::Int => format!("bitcast<{}>({result})", As::Uint.vector(mask.len())),
        };
        if operand.place == Place::Nothing {
            return Ok(());
        }
        let register = self.register(&operand.place)?;
        if operand.components == Components::One || mask.len() == 4 {
            self.line(format!("{register} = {result};"));
        } else if let [number] = mask[..] {
            self.line(format!("{register}.{} = {result};", letters(&[number])));
        } else {
            self.open("{");
            self.line(format!("let result = {result};"));
            for (place, &number) in mask.iter().enumerate() {
                self.line(format!("{register}.{} = result.{};", letters(&[number]), LETTERS[place]));
            }
            self.close();
        }
        Ok(())
    }

    fn instruction(&mut self, instruction: &Instruction) -> Result<()> {
        let operands = &instruction.operands[..];
        if self.control_flow(instruction)? || self.memory(instruction)? {
            return Ok(());
        }
        let [target, sources @ ..] = operands else {
            return unsupported(format!("{:?} without a result", instruction.op));
        };
        let wanted = mask(target);
        let saturates = instruction.saturates();
        if let Some(texel) = self.texture(instruction)? {
            // The register of a texture says which of its numbers go where.
            let texture = sources.iter().find(|source| matches!(source.place, Place::Resource(_)));
            let Some(Components::Swizzle(places)) = texture.map(|texture| texture.components) else {
                return unsupported("a texture without an order of its numbers");
            };
            let places: Vec<u8> = wanted.iter().map(|&number| places[usize::from(number)]).collect();
            let (texel, kind) = self.with_game_depth(instruction, texel)?;
            return self.write(target, &format!("{texel}.{}", letters(&places)), kind, saturates);
        }
        match (instruction.op, operands) {
            (Op::Sincos, [sine, cosine, angle]) => {
                // The angle can be in one of the registers that this changes.
                self.open("{");
                for (function, target) in [("sin", sine), ("cos", cosine)] {
                    if target.place != Place::Nothing {
                        let angle = self.read(angle, &mask(target), As::Float)?;
                        self.line(format!("let {function}e = {function}({angle});"));
                    }
                }
                for (name, target) in [("sine", sine), ("cose", cosine)] {
                    if target.place != Place::Nothing {
                        self.write(target, name, As::Float, saturates)?;
                    }
                }
                self.close();
                Ok(())
            }
            (Op::Imul, [high, low, a, b]) if high.place == Place::Nothing => {
                let wanted = mask(low);
                let product = format!("{} * {}", self.read(a, &wanted, As::Int)?, self.read(b, &wanted, As::Int)?);
                self.write(low, &product, As::Int, false)
            }
            (Op::Udiv, [quotient, rest, a, b]) => {
                self.open("{");
                for (name, operator, target) in [("quotient", '/', quotient), ("rest", '%', rest)] {
                    if target.place != Place::Nothing {
                        let wanted = mask(target);
                        let (a, b) = (self.read(a, &wanted, As::Uint)?, self.read(b, &wanted, As::Uint)?);
                        let all = splat("0xffffffffu", As::Uint, wanted.len());
                        let zero = splat("0u", As::Uint, wanted.len());
                        // Direct3D sets all bits for a division by 0.
                        self.line(format!("let {name} = select({a} {operator} {b}, {all}, {b} == {zero});"));
                    }
                }
                for (name, target) in [("quotient", quotient), ("rest", rest)] {
                    if target.place != Place::Nothing {
                        self.write(target, name, As::Uint, false)?;
                    }
                }
                self.close();
                Ok(())
            }
            _ => {
                let (mut result, mut kind) = self.arithmetic(instruction.op, &wanted, sources)?;
                if saturates && kind == As::Uint {
                    // Moves do not say what they move, but only numbers with a fraction can be kept in a range.
                    (result, kind) = (format!("bitcast<{}>({result})", As::Float.vector(wanted.len())), As::Float);
                }
                self.write(target, &result, kind, saturates)
            }
        }
    }

    /// Writes an instruction that decides what comes next, or gives `false` for others.
    fn control_flow(&mut self, instruction: &Instruction) -> Result<bool> {
        let condition = |writer: &Self| {
            let Some(operand) = instruction.operands.first() else { return unsupported("no condition") };
            let comparison = if instruction.wants_nonzero() { "!=" } else { "==" };
            Ok(format!("{} {comparison} 0u", writer.read(operand, &[0], As::Uint)?))
        };
        if !matches!(instruction.op, Op::Case | Op::Default) {
            self.begin_case();
        }
        match instruction.op {
            Op::If => {
                let condition = condition(self)?;
                self.open(format!("if {condition} {{"));
            }
            Op::Else => {
                self.depth -= 1;
                self.open("} else {");
            }
            Op::EndIf | Op::EndLoop => self.close(),
            Op::Loop => self.open("loop {"),
            Op::Break => self.line("break;"),
            Op::Ret => self.line("return;"),
            Op::Breakc | Op::Discard => {
                let what = if instruction.op == Op::Breakc { "break" } else { "discard" };
                let condition = condition(self)?;
                self.line(format!("if {condition} {{ {what}; }}"));
            }
            Op::Switch => {
                let Some(operand) = instruction.operands.first() else { return unsupported("no choice") };
                let choice = self.read(operand, &[0], As::Uint)?;
                self.open(format!("switch {choice} {{"));
                self.switches.push((false, Vec::new()));
                self.depth += 1;
            }
            Op::Case | Op::Default => {
                let case = match &instruction.operands[..] {
                    [Operand { place: Place::Immediate([number, ..]), .. }] => format!("{number}u"),
                    _ => "default".to_owned(),
                };
                let Some((has_default, cases)) = self.switches.last_mut() else {
                    return unsupported("a case outside of a choice");
                };
                *has_default |= case == "default";
                cases.push(case);
            }
            Op::EndSwitch => {
                let has_default = self.switches.pop().is_some_and(|(has_default, _)| has_default);
                self.close();
                if !has_default {
                    self.line("default: {}");
                }
                self.close();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Writes the cases that come before an instruction.
    fn begin_case(&mut self) {
        let Some((_, cases)) = self.switches.last_mut() else { return };
        if cases.is_empty() {
            return;
        }
        let cases = std::mem::take(cases).join(", ");
        self.depth -= 1;
        // The first case has none before it that ends here.
        if !self.text.trim_end().ends_with('{') {
            self.line("}");
        }
        self.open(format!("case {cases}: {{"));
    }

    /// Writes an instruction that uses a buffer or shared memory, or gives `false` for others.
    fn memory(&mut self, instruction: &Instruction) -> Result<bool> {
        let operands = &instruction.operands[..];
        if let Some((function, has_result)) = atomic(instruction.op) {
            let [place, address, value] = &operands[usize::from(has_result)..] else {
                return unsupported("an atomic operation with other operands");
            };
            let word = self.word(place, address, None)?;
            let value = self.read(value, &[0], As::Uint)?;
            let result = format!("{function}(&{}[{word}], {value})", name(place)?);
            if has_result {
                self.write(&operands[0], &result, As::Uint, false)?;
            } else {
                self.line(format!("{result};"));
            }
            return Ok(true);
        }
        match (instruction.op, operands) {
            (Op::Sync, _) => {
                const THREADS: u32 = 1 << 11;
                const SHARED: u32 = 1 << 12;
                const STORAGE: u32 = 3 << 13;
                // WGSL only has barriers for which all threads of a group wait.
                if instruction.controls & (THREADS | SHARED) != 0 {
                    self.line("workgroupBarrier();");
                }
                if instruction.controls & STORAGE != 0 {
                    self.line("storageBarrier();");
                }
            }
            (Op::LdRaw, [target, address, place]) => self.load(target, address, None, place)?,
            (Op::LdStructured, [target, item, offset, place]) => self.load(target, item, Some(offset), place)?,
            (Op::StoreRaw, [place, address, value]) => self.store(place, address, None, value)?,
            (Op::StoreStructured, [place, item, offset, value]) => self.store(place, item, Some(offset), value)?,
            (Op::StoreUavTyped, [place, address, value]) => {
                let address = self.read(address, &[0, 1], As::Int)?;
                let value = self.read(value, &[0, 1, 2, 3], As::Float)?;
                self.line(format!("textureStore({}, {address}, {value});", name(place)?));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The place of a number in a buffer, counted in numbers of 4 bytes.
    fn word(&self, place: &Operand, address: &Operand, offset: Option<&Operand>) -> Result<String> {
        let stride = buffer(place).and_then(|buffer| self.info.strides.get(&buffer));
        let first = self.read(address, &[0], As::Uint)?;
        Ok(match (stride, offset) {
            (None, None) => format!("({first}) / 4u"),
            (Some(stride), Some(offset)) => {
                format!("({first}) * {}u + ({}) / 4u", stride / 4, self.read(offset, &[0], As::Uint)?)
            }
            // Atomic operations have both in one operand.
            (Some(stride), None) => {
                format!("({first}) * {}u + ({}) / 4u", stride / 4, self.read(address, &[1], As::Uint)?)
            }
            (None, Some(_)) => return unsupported("items of a buffer without items"),
        })
    }

    fn load(&mut self, target: &Operand, address: &Operand, offset: Option<&Operand>, place: &Operand) -> Result<()> {
        let word = self.word(place, address, offset)?;
        let is_atomic = buffer(place).is_some_and(|buffer| self.info.atomics.contains(&buffer));
        let Components::Swizzle(places) = place.components else {
            return unsupported("a buffer without an order of its numbers");
        };
        let buffer = name(place)?;
        let wanted = mask(target);
        self.open("{");
        self.line(format!("let word = {word};"));
        let numbers = wanted.iter().map(|&number| {
            let item = format!("{buffer}[word + {}u]", places[usize::from(number)]);
            if is_atomic { format!("atomicLoad(&{item})") } else { item }
        });
        let numbers = numbers.collect::<Vec<_>>().join(", ");
        let numbers = if wanted.len() == 1 { numbers } else { format!("vec{}<u32>({numbers})", wanted.len()) };
        self.write(target, &numbers, As::Uint, false)?;
        self.close();
        Ok(())
    }

    fn store(&mut self, place: &Operand, address: &Operand, offset: Option<&Operand>, value: &Operand) -> Result<()> {
        let word = self.word(place, address, offset)?;
        let is_atomic = buffer(place).is_some_and(|buffer| self.info.atomics.contains(&buffer));
        let buffer = name(place)?;
        self.open("{");
        self.line(format!("let word = {word};"));
        for (offset, &number) in mask(place).iter().enumerate() {
            let value = self.read(value, &[number], As::Uint)?;
            self.line(if is_atomic {
                format!("atomicStore(&{buffer}[word + {offset}u], {value});")
            } else {
                format!("{buffer}[word + {offset}u] = {value};")
            });
        }
        self.close();
        Ok(())
    }

    /// What was read from a texture, turned around if it is from the one with depths.
    fn with_game_depth(&self, instruction: &Instruction, (texel, kind): (String, As)) -> Result<(String, As)> {
        let Depths::OfPicture { slot: Some(slot) } = self.info.directions else { return Ok((texel, kind)) };
        if !instruction.operands.iter().any(|operand| operand.place == Place::Resource(slot)) {
            return Ok((texel, kind));
        }
        let texel = match instruction.op {
            Op::Resinfo | Op::Lod => texel,
            Op::Gather4 => format!("(1.0 - {texel})"),
            Op::SampleCLz => return unsupported("a comparison with the depth of the picture"),
            // Only the first number is the depth.
            _ => format!("(vec4<f32>(1.0, 0.0, 0.0, 0.0) + vec4<f32>(-1.0, 1.0, 1.0, 1.0) * {texel})"),
        };
        Ok((texel, kind))
    }

    /// What an instruction reads from a texture, as four numbers, or nothing if it is another one.
    fn texture(&self, instruction: &Instruction) -> Result<Option<(String, As)>> {
        let sources = instruction.operands.get(1..).unwrap_or_default();
        if instruction.op == Op::Resinfo {
            let [level, Operand { place: Place::Resource(slot), .. }] = sources else {
                return unsupported("the size of something else");
            };
            return self.size(instruction, level, *slot).map(Some);
        }
        let [coordinates, Operand { place: Place::Resource(slot), .. }, rest @ ..] = sources else {
            return Ok(None);
        };
        let Some(&(dimension, component)) = self.info.textures.get(slot) else {
            return unsupported("a texture that is not declared");
        };
        let texture = format!("t{slot}");
        let is_depth = self.info.depths.contains(slot);
        let (count, array) = shape(dimension);
        let wanted = &[0, 1, 2][..count];
        let shift = instruction.offset;
        let has_shift = shift != [0; 3];
        let shift: Vec<_> = shift[..count].iter().map(ToString::to_string).collect();
        let shift = if count == 1 { shift.concat() } else { format!("vec{count}<i32>({})", shift.join(", ")) };
        if instruction.op == Op::Ld {
            let mut place = self.read(coordinates, wanted, As::Int)?;
            if has_shift {
                place = format!("{place} + {shift}");
            }
            let layer = match array {
                Some(layer) => format!(", {}", self.read(coordinates, &[layer], As::Int)?),
                None => String::new(),
            };
            let level = self.read(coordinates, &[3], As::Int)?;
            let texel = format!("textureLoad({texture}, {place}{layer}, {level})");
            let kind = match component {
                Component::Uint => As::Uint,
                Component::Int => As::Int,
                Component::Float => As::Float,
            };
            return Ok(Some((if is_depth { format!("vec4<f32>({texel}, 0.0, 0.0, 1.0)") } else { texel }, kind)));
        }
        let [Operand { place: Place::Sampler(sampler), components, .. }, rest @ ..] = rest else {
            return unsupported(format!("{:?} without a sampler", instruction.op));
        };
        let mut place = format!("{texture}, s{sampler}, {}", self.read(coordinates, wanted, As::Float)?);
        if instruction.op == Op::Lod {
            let coordinates = self.read(coordinates, wanted, As::Float)?;
            return Ok(Some((level_of_detail(&texture, &coordinates, count), As::Float)));
        }
        if let Some(layer) = array {
            // Direct3D takes the nearest layer.
            let _ = write!(place, ", i32(round({}))", self.read(coordinates, &[layer], As::Float)?);
        }
        let end = if has_shift { format!(", {shift})") } else { ")".to_owned() };
        let number = |place: usize| match rest.get(place) {
            Some(operand) => self.read(operand, &[0], As::Float),
            None => unsupported(format!("{:?} with too few operands", instruction.op)),
        };
        let texel = match instruction.op {
            Op::Sample => format!("textureSample({place}{end}"),
            // Textures with depths only have whole levels here.
            Op::SampleL if is_depth => format!("textureSampleLevel({place}, i32({}){end}", number(0)?),
            Op::SampleL => format!("textureSampleLevel({place}, {}{end}", number(0)?),
            Op::SampleCLz => format!("textureSampleCompareLevel({place}, {}{end}", number(0)?),
            Op::SampleD => {
                let [x, y] = rest else { return unsupported("a texture with other slopes") };
                let [x, y] = [self.read(x, wanted, As::Float)?, self.read(y, wanted, As::Float)?];
                format!("textureSampleGrad({place}, {x}, {y}{end}")
            }
            Op::Gather4 => {
                let Components::Swizzle([number, ..]) = components else {
                    return unsupported("four pixels of no color");
                };
                let texel = if is_depth {
                    format!("textureGather({place}{end}")
                } else {
                    format!("textureGather({number}, {place}{end}")
                };
                return Ok(Some((texel, As::Float)));
            }
            other => return unsupported(format!("{other:?} of a texture")),
        };
        let is_compared = instruction.op == Op::SampleCLz;
        Ok(Some((
            match (is_compared, is_depth) {
                (true, _) => format!("vec4<f32>({texel})"),
                (false, true) => format!("vec4<f32>({texel}, 0.0, 0.0, 1.0)"),
                (false, false) => texel,
            },
            As::Float,
        )))
    }

    fn size(&self, instruction: &Instruction, level: &Operand, slot: u32) -> Result<(String, As)> {
        let Some(&(dimension, _)) = self.info.textures.get(&slot) else {
            return unsupported("a texture that is not declared");
        };
        let level = self.read(level, &[0], As::Int)?;
        let size = format!("textureDimensions(t{slot}, {level})");
        let size = match shape(dimension) {
            (1, None) => format!("{size}, 0u, 0u"),
            (1, Some(_)) => format!("{size}, textureNumLayers(t{slot}), 0u"),
            (2, None) => format!("{size}, 0u"),
            (2, Some(_)) => format!("{size}, textureNumLayers(t{slot})"),
            _ if dimension == Dimension::D3 => size,
            _ => return unsupported("the size of a cube"),
        };
        let size = format!("vec4<u32>({size}, textureNumLevels(t{slot}))");
        match instruction.controls >> 11 & 3 {
            0 => Ok((format!("vec4<f32>({size})"), As::Float)),
            2 => Ok((size, As::Uint)),
            _ => unsupported("one divided by the size of a texture"),
        }
    }

    /// The result of an operation with the numbers that are wanted, and what it is.
    fn arithmetic(&self, op: Op, wanted: &[u8], sources: &[Operand]) -> Result<(String, As)> {
        use As::{Float, Int, Uint};
        let read = |place: usize, kind| match sources.get(place) {
            Some(source) => self.read(source, wanted, kind),
            None => unsupported(format!("{op:?} with too few operands")),
        };
        let count = wanted.len();
        let function = |name: &str, kind| Ok((format!("{name}({})", read(0, kind)?), kind));
        let functions = |name: &str, kind| Ok((format!("{name}({}, {})", read(0, kind)?, read(1, kind)?), kind));
        let operator = |name: &str, kind| Ok((format!("{} {name} {}", read(0, kind)?, read(1, kind)?), kind));
        let compare = |name: &str, kind| {
            let (all, none) = (splat("0xffffffffu", Uint, count), splat("0u", Uint, count));
            Ok((format!("select({none}, {all}, {} {name} {})", read(0, kind)?, read(1, kind)?), Uint))
        };
        let convert = |from: As, to: As| Ok((format!("{}({})", to.vector(count), read(0, from)?), to));
        // Only the lowest five bits count.
        let shift = |name: &str, kind| {
            let bits = splat("31u", Uint, count);
            Ok((format!("{} {name} ({} & {bits})", read(0, kind)?, read(1, Uint)?), kind))
        };
        let dot = |size: usize| {
            let wanted = &[0, 1, 2, 3][..size];
            let [a, b] = sources else { return unsupported("a product with other operands") };
            let product = format!("dot({}, {})", self.read(a, wanted, Float)?, self.read(b, wanted, Float)?);
            Ok((splat(&product, Float, count), Float))
        };
        match op {
            Op::Mov => {
                let has_sign = sources.first().is_some_and(|source| source.is_negative || source.is_absolute);
                let kind = if has_sign { Float } else { Uint };
                Ok((read(0, kind)?, kind))
            }
            Op::Movc => {
                let has_sign = sources.iter().skip(1).any(|source| source.is_negative || source.is_absolute);
                let kind = if has_sign { Float } else { Uint };
                let none = splat("0u", Uint, count);
                Ok((format!("select({}, {}, {} != {none})", read(2, kind)?, read(1, kind)?, read(0, Uint)?), kind))
            }
            Op::Add => operator("+", Float),
            Op::Mul => operator("*", Float),
            Op::Div => operator("/", Float),
            Op::Mad => Ok((format!("{} * {} + {}", read(0, Float)?, read(1, Float)?, read(2, Float)?), Float)),
            Op::Dp2 => dot(2),
            Op::Dp3 => dot(3),
            Op::Dp4 => dot(4),
            Op::Min => functions("min", Float),
            Op::Max => functions("max", Float),
            Op::Exp => function("exp2", Float),
            Op::Log => function("log2", Float),
            Op::Sqrt => function("sqrt", Float),
            Op::Rsq => function("inverseSqrt", Float),
            Op::Rcp => Ok((format!("{} / ({})", splat("1.0", Float, count), read(0, Float)?), Float)),
            Op::Frc => function("fract", Float),
            Op::RoundNe => function("round", Float),
            Op::RoundNi => function("floor", Float),
            Op::RoundPi => function("ceil", Float),
            Op::RoundZ => function("trunc", Float),
            Op::DerivRtxCoarse => function("dpdxCoarse", Float),
            Op::DerivRtyCoarse => function("dpdyCoarse", Float),
            Op::Eq => compare("==", Float),
            Op::Ne => {
                // What is no number is different from everything. The comparison `!=` does not promise that.
                let (all, none) = (splat("0xffffffffu", Uint, count), splat("0u", Uint, count));
                Ok((format!("select({all}, {none}, {} == {})", read(0, Float)?, read(1, Float)?), Uint))
            }
            Op::Lt => compare("<", Float),
            Op::Ge => compare(">=", Float),
            Op::Ieq => compare("==", Int),
            Op::Ine => compare("!=", Int),
            Op::Ilt => compare("<", Int),
            Op::Ige => compare(">=", Int),
            Op::Ult => compare("<", Uint),
            Op::Uge => compare(">=", Uint),
            Op::Iadd => operator("+", Int),
            Op::Imad => Ok((format!("{} * {} + {}", read(0, Int)?, read(1, Int)?, read(2, Int)?), Int)),
            Op::Imin => functions("min", Int),
            Op::Imax => functions("max", Int),
            Op::Umin => functions("min", Uint),
            Op::Umax => functions("max", Uint),
            Op::Ineg => function("-", Int),
            Op::Not => function("~", Uint),
            Op::And => operator("&", Uint),
            Op::Or => operator("|", Uint),
            Op::Xor => operator("^", Uint),
            Op::Ishl => shift("<<", Uint),
            Op::Ishr => shift(">>", Int),
            Op::Ushr => shift(">>", Uint),
            Op::Ftoi => convert(Float, Int),
            Op::Ftou => convert(Float, Uint),
            Op::Itof => convert(Int, Float),
            Op::Utof => convert(Uint, Float),
            Op::F32tof16 | Op::F16tof32 | Op::Ubfe | Op::Ibfe | Op::Bfi => self.by_number(op, wanted, sources),
            other => unsupported(format!("the operation {other:?}")),
        }
    }

    /// Operations that WGSL only has for one number, or whose settings must be the same for all.
    fn by_number(&self, op: Op, wanted: &[u8], sources: &[Operand]) -> Result<(String, As)> {
        let mut results = Vec::new();
        for number in wanted {
            let read = |place: usize, kind| match sources.get(place) {
                Some(source) => self.read(source, &[*number], kind),
                None => unsupported(format!("{op:?} with too few operands")),
            };
            results.push(match op {
                Op::F32tof16 => format!("pack2x16float(vec2<f32>({}, 0.0))", read(0, As::Float)?),
                Op::F16tof32 => format!("unpack2x16float({}).x", read(0, As::Uint)?),
                Op::Bfi => {
                    let [width, offset] = [read(0, As::Uint)?, read(1, As::Uint)?];
                    let [bits, all] = [read(2, As::Uint)?, read(3, As::Uint)?];
                    format!("insertBits({all}, {bits}, {offset} & 31u, {width} & 31u)")
                }
                _ => {
                    let kind = if op == Op::Ibfe { As::Int } else { As::Uint };
                    let [width, offset] = [read(0, As::Uint)?, read(1, As::Uint)?];
                    format!("extractBits({}, {offset} & 31u, {width} & 31u)", read(2, kind)?)
                }
            });
        }
        let kind = match op {
            Op::F16tof32 => As::Float,
            Op::Ibfe => As::Int,
            _ => As::Uint,
        };
        let count = results.len();
        let results = results.join(", ");
        Ok((if count == 1 { results } else { format!("{}({results})", kind.vector(count)) }, kind))
    }
}

/// The numbers that an instruction writes.
fn mask(operand: &Operand) -> Vec<u8> {
    match operand.components {
        Components::Mask(mask) => (0..4).filter(|number| mask & 1 << number != 0).collect(),
        Components::Swizzle(_) => vec![0, 1, 2, 3],
        Components::One | Components::None => vec![0],
    }
}

/// The kind of register and its number, if it is a buffer or shared memory.
fn buffer(operand: &Operand) -> Option<(char, u32)> {
    match operand.place {
        Place::Resource(slot) => Some(('t', slot)),
        Place::Storage(slot) => Some(('u', slot)),
        Place::Shared(slot) => Some(('g', slot)),
        _ => None,
    }
}

fn name(operand: &Operand) -> Result<String> {
    match buffer(operand) {
        Some((kind, slot)) => Ok(format!("{kind}{slot}")),
        None => unsupported("a buffer that is none"),
    }
}

/// One number, for each number of the result.
fn splat(number: &str, kind: As, count: usize) -> String {
    if count == 1 { number.to_owned() } else { format!("{}({number})", kind.vector(count)) }
}

fn literal(bits: u32, kind: As) -> String {
    match kind {
        As::Uint => format!("{bits:#x}u"),
        // The least number cannot be written in another way.
        As::Int if bits == 1 << 31 => "i32(-2147483648)".to_owned(),
        As::Int => (bits as i32).to_string(),
        As::Float => {
            let number = f32::from_bits(bits);
            // WGSL has no way to write these, and refuses to compute them in advance.
            if number.is_finite() { format!("{number:?}f") } else { format!("bitcast<f32>(special({bits:#x}u))") }
        }
    }
}

/// How many numbers say where in a texture, and which number after that says the layer.
fn shape(dimension: Dimension) -> (usize, Option<u8>) {
    match dimension {
        Dimension::D1 => (1, None),
        Dimension::D1Array => (1, Some(1)),
        Dimension::D2 => (2, None),
        Dimension::D2Array => (2, Some(2)),
        Dimension::D3 | Dimension::Cube => (3, None),
        Dimension::CubeArray => (3, Some(3)),
    }
}

/// WGSL cannot ask which level of detail a texture would use. This computes it as Vulkan's specification says.
fn level_of_detail(texture: &str, coordinates: &str, count: usize) -> String {
    let size = format!("{}(textureDimensions({texture}, 0))", As::Float.vector(count));
    format!(
        "level_of_detail(length(dpdx({coordinates}) * {size}), length(dpdy({coordinates}) * {size}), \
         textureNumLevels({texture}))"
    )
}

/// The buffers with the places of bones in the last and in this frame.
pub(crate) const BONES: [u32; 2] = [9, 10];
/// Vertices name their bones with a byte, and each bone has three constants. The game's shaders say that they use 60 bones,
/// but some meshes have more. The game then sends them all, and graphics cards read them.
const BONE_CONSTANTS: u32 = 256 * 3;

/// Writes what the program needs, and gives a list of it.
fn declare(program: &Program, info: &Info, text: &mut String) -> Result<Vec<Binding>> {
    let mut bindings = Vec::new();
    let mut bind = |text: &mut String, kind: BindingKind, slot: u32| {
        let number = kind.first() + slot;
        bindings.push(Binding { number, slot, kind });
        let _ = write!(text, "@group({}) @binding({number}) ", program.stage.group());
    };
    for declaration in &program.declarations {
        let _ = match declaration {
            Declaration::ConstantBuffer { slot, size } => {
                let size = if BONES.contains(slot) { &BONE_CONSTANTS } else { size };
                bind(text, BindingKind::Constants(*size), *slot);
                writeln!(text, "var<uniform> cb{slot}: array<vec4<u32>, {size}>;")
            }
            Declaration::Constants(numbers) => {
                let numbers: Vec<_> = numbers
                    .iter()
                    .map(|numbers| format!("vec4<u32>({})", numbers.map(|number| literal(number, As::Uint)).join(", ")))
                    .collect();
                let count = numbers.len();
                writeln!(text, "var<private> constants: array<vec4<u32>, {count}> = array({});", numbers.join(", "))
            }
            Declaration::Sampler { slot, compares } => {
                bind(text, BindingKind::Sampler { compares: *compares }, *slot);
                writeln!(text, "var s{slot}: sampler{};", if *compares { "_comparison" } else { "" })
            }
            Declaration::Texture { slot, dimension, component } => {
                let is_depth = info.depths.contains(slot);
                let (dimension, component) = (*dimension, *component);
                bind(text, BindingKind::Texture { dimension, component, is_depth }, *slot);
                let shape = match dimension {
                    Dimension::D1 => "1d",
                    Dimension::D2 => "2d",
                    Dimension::D3 => "3d",
                    Dimension::Cube => "cube",
                    Dimension::D2Array => "2d_array",
                    Dimension::CubeArray => "cube_array",
                    Dimension::D1Array => return unsupported("a list of textures with one dimension"),
                };
                if is_depth {
                    writeln!(text, "var t{slot}: texture_depth_{shape};")
                } else {
                    let component = match component {
                        Component::Uint => "u32",
                        Component::Int => "i32",
                        Component::Float => "f32",
                    };
                    writeln!(text, "var t{slot}: texture_{shape}<{component}>;")
                }
            }
            Declaration::Buffer { slot, .. } => {
                bind(text, BindingKind::Buffer, *slot);
                writeln!(text, "var<storage, read> t{slot}: array<u32>;")
            }
            Declaration::StorageTexture { slot, dimension: Dimension::D2 } => {
                bind(text, BindingKind::StorageTexture, *slot);
                writeln!(text, "var u{slot}: texture_storage_2d<rgba16float, write>;")
            }
            Declaration::StorageTexture { .. } => return unsupported("writing a texture that is not flat"),
            Declaration::StorageBuffer { slot, .. } => {
                bind(text, BindingKind::StorageBuffer, *slot);
                writeln!(text, "var<storage, read_write> u{slot}: array<{}>;", info.word('u', *slot))
            }
            Declaration::Shared { slot, size, .. } => {
                writeln!(text, "var<workgroup> g{slot}: array<{}, {size}>;", info.word('g', *slot))
            }
            _ => Ok(()),
        };
    }
    if program.stage == Stage::Vertex && info.directions != Depths::OfGame {
        bind(text, BindingKind::Constants(1), FROM_PLACE);
        // Pipelines for what lies on other surfaces set the second one.
        text.push_str("var<uniform> from_place: vec4<f32>;\noverride lead: f32 = 0.0;\n");
    }
    Ok(bindings)
}

impl Info {
    fn word(&self, kind: char, slot: u32) -> &'static str {
        if self.atomics.contains(&(kind, slot)) { "atomic<u32>" } else { "u32" }
    }
}

/// Gives a corner its depth, see [`crate::depths::from_place`]. The game puts the sky at the far limit, however far away it
/// is, and there it stays.
pub(crate) const DEPTH_FROM_PLACE: &str = "    let in_picture = output.position;
    let depth = in_picture.z * from_place.x + in_picture.w * from_place.y + from_place.z + in_picture.w * lead;
    output.position.z = select(depth, 0.0, in_picture.z == in_picture.w);
";

/// Writes the entry point, which gives the inputs to the program and takes its outputs.
fn write_entry(program: &Program, info: &Info, flat: u32, text: &mut String) -> Result<()> {
    text.push_str(
        "var<private> zero: u32;\n\
         fn special(bits: u32) -> u32 { return bits | zero; }\n\
         fn level_of_detail(x: f32, y: f32, levels: u32) -> vec4<f32> {\n    \
             let level = log2(max(x, y));\n    \
             return vec4<f32>(clamp(level, 0.0, f32(levels) - 1.0), level, 0.0, 0.0);\n\
         }\n",
    );
    let registers = |values: &[Signature]| values.iter().map(|value| value.register + 1).max().unwrap_or(0).max(1);
    let is_depth = |value: &&Signature| value.system == Some(SystemValue::Depth);
    let outputs: Vec<_> = program.outputs.iter().filter(|value| !is_depth(value)).cloned().collect();
    let _ = writeln!(text, "var<private> v: array<vec4<u32>, {}>;", registers(&program.inputs));
    let _ = writeln!(text, "var<private> o: array<vec4<u32>, {}>;", registers(&outputs));
    if info.writes_depth {
        text.push_str("var<private> depth: u32;\n");
    }
    if program.stage == Stage::Compute {
        return write_compute_entry(program, text);
    }
    let (mut parameters, mut before) = (String::new(), String::new());
    for value in by_register(&program.inputs) {
        write_input(program.stage, &value, flat, info.directions, &mut parameters, &mut before)?;
    }
    let (mut fields, mut after) = (String::new(), String::new());
    for value in by_register(&outputs) {
        write_output(program.stage, &value, flat, &mut fields, &mut after)?;
    }
    let is_turned = info.directions != Depths::OfGame;
    if is_turned && program.stage == Stage::Vertex {
        after.push_str(DEPTH_FROM_PLACE);
    }
    if info.writes_depth {
        fields.push_str("    @builtin(frag_depth) depth: f32,\n");
        let depth = if is_turned { "1.0 - bitcast<f32>(depth)" } else { "bitcast<f32>(depth)" };
        let _ = writeln!(after, "    output.depth = {depth};");
    }
    let stage = if program.stage == Stage::Pixel { "fragment" } else { "vertex" };
    let early = program.declarations.contains(&Declaration::EarlyDepthTest);
    let early = if early { "@early_depth_test(force) " } else { "" };
    if fields.is_empty() {
        let _ = write!(text, "{early}@{stage}\nfn main({parameters}) {{\n{before}    run();\n}}\n");
    } else {
        let _ = write!(
            text,
            "struct Output {{\n{fields}}}\n{early}@{stage}\nfn main({parameters}) -> Output {{\n{before}    run();\n    \
             var output: Output;\n{after}    return output;\n}}\n"
        );
    }
    Ok(())
}

fn write_compute_entry(program: &Program, text: &mut String) -> Result<()> {
    let threads = program.declarations.iter().find_map(|declaration| match declaration {
        Declaration::Threads(threads) => Some(threads),
        _ => None,
    });
    let Some([x, y, z]) = threads else { return unsupported("a program without threads") };
    let values = [
        ("thread", "global_invocation_id", "vec3<u32>"),
        ("thread_group", "workgroup_id", "vec3<u32>"),
        ("thread_in_group", "local_invocation_id", "vec3<u32>"),
        ("thread_number_in_group", "local_invocation_index", "u32"),
    ];
    let (mut parameters, mut before) = (String::new(), String::new());
    for (name, builtin, kind) in values {
        let _ = writeln!(text, "var<private> {name}: {kind};");
        let _ = write!(parameters, "@builtin({builtin}) {name}_: {kind}, ");
        let _ = writeln!(before, "    {name} = {name}_;");
    }
    let _ = write!(text, "@compute @workgroup_size({x}, {y}, {z})\nfn main({parameters}) {{\n{before}    run();\n}}\n");
    Ok(())
}

/// The values, with those that share a register put together, unless Direct3D uses them.
fn by_register(values: &[Signature]) -> Vec<Signature> {
    let mut result: Vec<Signature> = Vec::new();
    for value in values {
        let same = |other: &&mut Signature| other.register == value.register && other.system.is_none();
        match result.iter_mut().find(same).filter(|_| value.system.is_none()) {
            Some(other) => other.mask |= value.mask,
            None => result.push(value.clone()),
        }
    }
    result
}

fn number_kind(component: Component) -> As {
    match component {
        Component::Uint => As::Uint,
        Component::Int => As::Int,
        Component::Float => As::Float,
    }
}

/// How a value goes from a corner to a pixel.
fn interpolation(value: &Signature, flat: u32) -> &'static str {
    if value.component != Component::Float || flat & 1 << value.register != 0 { "@interpolate(flat) " } else { "" }
}

fn write_input(
    stage: Stage,
    value: &Signature,
    flat: u32,
    directions: Depths,
    parameters: &mut String,
    before: &mut String,
) -> Result<()> {
    let register = value.register;
    let first = LETTERS[value.mask.trailing_zeros() as usize & 3];
    let _ = match value.system {
        Some(SystemValue::Position) if stage == Stage::Pixel => {
            let _ = write!(parameters, "@builtin(position) position: vec4<f32>, ");
            // WGSL has 1 divided by the number that Direct3D has at the end.
            let depth = if directions == Depths::OfGame { "position.z" } else { "1.0 - position.z" };
            let position = format!("vec4<f32>(position.xy, {depth}, 1.0 / position.w)");
            writeln!(before, "    v[{register}] = bitcast<vec4<u32>>({position});")
        }
        Some(SystemValue::VertexIndex) => {
            let _ = write!(parameters, "@builtin(vertex_index) vertex: u32, ");
            writeln!(before, "    v[{register}].{first} = vertex;")
        }
        Some(SystemValue::InstanceIndex) => {
            let _ = write!(parameters, "@builtin(instance_index) instance: u32, ");
            writeln!(before, "    v[{register}].{first} = instance;")
        }
        Some(SystemValue::IsFrontFace) => {
            let _ = write!(parameters, "@builtin(front_facing) is_front: bool, ");
            writeln!(before, "    v[{register}].{first} = select(0u, 0xffffffffu, is_front);")
        }
        None => {
            let kind = number_kind(value.component).vector(4);
            let interpolation = if stage == Stage::Pixel { interpolation(value, flat) } else { "" };
            let _ = write!(parameters, "@location({register}) {interpolation}v{register}: {kind}, ");
            // A system value can have another part of the register.
            let bits = format!("bitcast<vec4<u32>>(v{register})");
            for number in (0..4).filter(|number| value.mask & 1 << number != 0) {
                let _ = writeln!(before, "    v[{register}].{0} = {bits}.{0};", LETTERS[number]);
            }
            Ok(())
        }
        Some(other) => return unsupported(format!("the input {other:?}")),
    };
    Ok(())
}

fn write_output(stage: Stage, value: &Signature, flat: u32, fields: &mut String, after: &mut String) -> Result<()> {
    let register = value.register;
    let _ = match value.system {
        Some(SystemValue::Position) => {
            // Shaders that draw the same place in several steps must agree about it.
            fields.push_str("    @invariant @builtin(position) position: vec4<f32>,\n");
            writeln!(after, "    output.position = bitcast<vec4<f32>>(o[{register}]);")
        }
        Some(SystemValue::ClipDistance) => {
            let numbers: Vec<_> = (0..4).filter(|number| value.mask & 1 << number != 0).collect();
            let _ = writeln!(fields, "    @builtin(clip_distances) distances: array<f32, {}>,", numbers.len());
            for (place, &number) in numbers.iter().enumerate() {
                let letter = LETTERS[number];
                let _ = writeln!(after, "    output.distances[{place}] = bitcast<f32>(o[{register}].{letter});");
            }
            Ok(())
        }
        None | Some(SystemValue::Target) => {
            let kind = number_kind(value.component).vector(4);
            let interpolation = if stage == Stage::Vertex { interpolation(value, flat) } else { "" };
            let _ = writeln!(fields, "    @location({register}) {interpolation}o{register}: {kind},");
            writeln!(after, "    output.o{register} = bitcast<{kind}>(o[{register}]);")
        }
        Some(other) => return unsupported(format!("the output {other:?}")),
    };
    Ok(())
}
