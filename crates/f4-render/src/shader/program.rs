//! Reads programs in `DXBC`, the format of shaders for Direct3D 11.

use f4_formats::reader::Reader;

use super::{Error, Result};

/// A compiled shader.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// Where in drawing it runs.
    pub stage: Stage,
    /// What it takes from the stage before it.
    pub inputs: Vec<Signature>,
    /// What it gives to the stage after it.
    pub outputs: Vec<Signature>,
    pub(super) declarations: Vec<Declaration>,
    pub(super) code: Vec<Instruction>,
}

/// Where in drawing a shader runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// For each pixel.
    Pixel,
    /// For each corner of a triangle.
    Vertex,
    /// For parts of triangles. The game has none.
    Geometry,
    /// Before a triangle is divided. `wgpu` has no such stage.
    Hull,
    /// For each corner of a divided triangle. `wgpu` has no such stage.
    Domain,
    /// Without drawing.
    Compute,
}

/// A value that goes from one stage to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// What it is for, such as `TEXCOORD`.
    pub name: String,
    /// Which one of that name it is.
    pub index: u32,
    /// What Direct3D uses it for.
    pub system: Option<SystemValue>,
    /// What its numbers are.
    pub component: Component,
    /// Its register.
    pub register: u32,
    /// Which of the four numbers there belong to it, one bit for each.
    pub mask: u8,
}

/// What Direct3D uses a value for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemValue {
    /// The place on the screen.
    Position,
    /// How far it is from a plane that cuts off what is behind it.
    ClipDistance,
    /// The number of the corner.
    VertexIndex,
    /// The number of the copy of the model.
    InstanceIndex,
    /// Whether one sees the front of the triangle.
    IsFrontFace,
    /// The color of the pixel.
    Target,
    /// The depth of the pixel.
    Depth,
}

/// What a number is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    /// Without a sign.
    Uint,
    /// With a sign.
    Int,
    /// With a fraction.
    Float,
}

/// Something that a program needs.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Declaration {
    Temps(u32),
    /// A list of registers that the program can choose from while it runs.
    IndexedTemps {
        register: u32,
        size: u32,
    },
    ConstantBuffer {
        slot: u32,
        size: u32,
    },
    Constants(Vec<[u32; 4]>),
    Sampler {
        slot: u32,
        compares: bool,
    },
    Texture {
        slot: u32,
        dimension: Dimension,
        component: Component,
    },
    /// A buffer, whose items have this many bytes if it has any.
    Buffer {
        slot: u32,
        stride: Option<u32>,
    },
    StorageTexture {
        slot: u32,
        dimension: Dimension,
    },
    StorageBuffer {
        slot: u32,
        stride: Option<u32>,
    },
    /// Memory that a group of threads shares, in numbers of 4 bytes.
    Shared {
        slot: u32,
        stride: Option<u32>,
        size: u32,
    },
    /// How many threads are in a group.
    Threads([u32; 3]),
    /// The depth is tested before the program runs.
    EarlyDepthTest,
    /// An input that does not change within a triangle.
    Flat(u32),
}

/// What a texture is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    /// A line.
    D1,
    /// A picture.
    D2,
    /// A block.
    D3,
    /// The six sides of a cube.
    Cube,
    /// A list of lines.
    D1Array,
    /// A list of pictures.
    D2Array,
    /// A list of cubes.
    CubeArray,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Instruction {
    pub op: Op,
    /// Bits that depend on the operation.
    pub controls: u32,
    /// Added to where a texture is read, in pixels.
    pub offset: [i32; 3],
    pub operands: Vec<Operand>,
}

impl Instruction {
    /// Whether the result is kept between 0 and 1.
    pub fn saturates(&self) -> bool {
        self.controls & 1 << 13 != 0
    }

    /// Whether a condition is met by numbers other than 0, and not by 0.
    pub fn wants_nonzero(&self) -> bool {
        self.controls & 1 << 18 != 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Operand {
    pub place: Place,
    /// Which of the four numbers are used: for what is written, those in the mask, and for what is read, one for
    /// each number of the result.
    pub components: Components,
    pub is_negative: bool,
    pub is_absolute: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Components {
    None,
    /// It only has one.
    One,
    Mask(u8),
    Swizzle([u8; 4]),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    Temp(u32),
    IndexedTemp(u32, Index),
    Input(Index),
    Output(Index),
    Immediate([u32; 4]),
    ConstantBuffer(u32, Index),
    Constants(Index),
    Sampler(u32),
    Resource(u32),
    Storage(u32),
    Shared(u32),
    Depth,
    /// The result is not needed.
    Nothing,
    Thread,
    ThreadGroup,
    ThreadInGroup,
    ThreadNumberInGroup,
}

/// A place in a list, which can depend on a register.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Index {
    pub fixed: u32,
    pub relative: Option<Box<Operand>>,
}

macro_rules! operations {
    ($($name:ident = $number:literal,)*) => {
        /// What an instruction does. The names are those of Microsoft.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Op { $($name = $number,)* }

        impl Op {
            fn from_number(number: u32) -> Option<Self> {
                match number {
                    $($number => Some(Self::$name),)*
                    _ => None,
                }
            }
        }
    };
}
operations! {
    Add = 0, And = 1, Break = 2, Breakc = 3, Case = 6, Default = 10,
    Discard = 13, Div = 14, Dp2 = 15, Dp3 = 16, Dp4 = 17, Else = 18, EndIf = 21,
    EndLoop = 22, EndSwitch = 23, Eq = 24, Exp = 25, Frc = 26, Ftoi = 27, Ftou = 28, Ge = 29, Iadd = 30, If = 31,
    Ieq = 32, Ige = 33, Ilt = 34, Imad = 35, Imax = 36, Imin = 37, Imul = 38, Ine = 39, Ineg = 40, Ishl = 41,
    Ishr = 42, Itof = 43, Ld = 45, Log = 47, Loop = 48, Lt = 49, Mad = 50, Min = 51, Max = 52, Mov = 54, Movc = 55,
    Mul = 56, Ne = 57, Not = 59, Or = 60, Resinfo = 61, Ret = 62, RoundNe = 64, RoundNi = 65,
    RoundPi = 66, RoundZ = 67, Rsq = 68, Sample = 69, SampleCLz = 71, SampleL = 72, SampleD = 73,
    Sqrt = 75, Switch = 76, Sincos = 77, Udiv = 78, Ult = 79, Uge = 80, Umax = 83,
    Umin = 84, Ushr = 85, Utof = 86, Xor = 87, Lod = 108, Gather4 = 109, DerivRtxCoarse = 122,
    DerivRtyCoarse = 124, Rcp = 129, F32tof16 = 130, F16tof32 = 131, Ubfe = 138, Ibfe = 139,
    Bfi = 140, StoreUavTyped = 164, LdRaw = 165, StoreRaw = 166, LdStructured = 167, StoreStructured = 168,

    AtomicUmax = 176, AtomicUmin = 177, ImmAtomicIadd = 180,

    Sync = 190,
}

fn unsupported<T>(what: impl Into<String>) -> Result<T> {
    Err(Error::Unsupported(what.into()))
}

impl Program {
    /// Reads a program.
    ///
    /// # Errors
    ///
    /// If the data is no program, or has something that no shader of the game has.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        if reader.bytes(4)? != b"DXBC" {
            return Err(reader.invalid("no DXBC").into());
        }
        // A checksum, a version, and the size.
        let _: [u32; 6] = reader.read()?;
        let count: u32 = reader.read()?;
        let (mut inputs, mut outputs, mut program) = (Vec::new(), Vec::new(), None);
        for offset in reader.list::<u32>(count as usize)? {
            let mut chunk = Reader::new(data);
            chunk.bytes(offset as usize)?;
            let tag = chunk.bytes(4)?;
            let size: u32 = chunk.read()?;
            let content = chunk.bytes(size as usize)?;
            match tag {
                b"ISGN" => inputs = read_signature(content)?,
                b"OSGN" => outputs = read_signature(content)?,
                b"SHEX" => program = Some(read_code(content)?),
                _ => {}
            }
        }
        let Some((stage, declarations, code)) = program else { return Err(reader.invalid("no program").into()) };
        Ok(Self { stage, inputs, outputs, declarations, code })
    }
}

fn read_signature(data: &[u8]) -> Result<Vec<Signature>> {
    let mut reader = Reader::new(data);
    let [count, _]: [u32; 2] = reader.read()?;
    let mut values = Vec::new();
    for _ in 0..count {
        let [name, index, system, component, register]: [u32; 5] = reader.read()?;
        let [mask, _, _, _]: [u8; 4] = reader.read()?;
        let mut text = Reader::new(data);
        text.bytes(name as usize)?;
        let name = String::from_utf8_lossy(text.until_zero()?).into_owned();
        let system = match system {
            // Only the names of these say what they are.
            0 if name.eq_ignore_ascii_case("SV_Target") => Some(SystemValue::Target),
            0 if name.eq_ignore_ascii_case("SV_Depth") => Some(SystemValue::Depth),
            0 => None,
            1 => Some(SystemValue::Position),
            2 => Some(SystemValue::ClipDistance),
            6 => Some(SystemValue::VertexIndex),
            8 => Some(SystemValue::InstanceIndex),
            9 => Some(SystemValue::IsFrontFace),
            _ => return unsupported(format!("the value {name}")),
        };
        let component = match component {
            1 => Component::Uint,
            2 => Component::Int,
            3 => Component::Float,
            _ => return Err(reader.invalid("unknown kind of number").into()),
        };
        values.push(Signature { name, index, system, component, register, mask });
    }
    Ok(values)
}

fn read_code(data: &[u8]) -> Result<(Stage, Vec<Declaration>, Vec<Instruction>)> {
    let mut reader = Reader::new(data);
    let [version, length]: [u32; 2] = reader.read()?;
    let stage = match version >> 16 {
        0 => Stage::Pixel,
        1 => Stage::Vertex,
        2 => Stage::Geometry,
        3 => Stage::Hull,
        4 => Stage::Domain,
        5 => Stage::Compute,
        _ => return Err(reader.invalid("unknown stage").into()),
    };
    if matches!(stage, Stage::Geometry | Stage::Hull | Stage::Domain) {
        return unsupported(format!("the stage {stage:?}"));
    }
    let mut reader = Reader::new(reader.bytes((length as usize).saturating_sub(2) * 4)?);
    let (mut declarations, mut code) = (Vec::new(), Vec::new());
    while reader.left() > 0 {
        const CUSTOM_DATA: u32 = 53;
        let first: u32 = reader.read()?;
        let number = first & 0x7ff;
        if number == CUSTOM_DATA {
            const CONSTANTS: u32 = 3;
            let size: u32 = reader.read()?;
            let content = reader.bytes((size as usize).saturating_sub(2) * 4)?;
            if first >> 11 == CONSTANTS {
                declarations.push(Declaration::Constants(Reader::new(content).list(content.len() / 16)?));
            }
            continue;
        }
        let length = (first >> 24 & 0x7f) as usize;
        let mut part = Reader::new(reader.bytes(length.saturating_sub(1) * 4)?);
        if let Some(op) = Op::from_number(number) {
            code.push(read_instruction(op, first, &mut part)?);
        } else {
            declarations.extend(read_declaration(number, first, &mut part)?);
        }
    }
    Ok((stage, declarations, code))
}

fn read_instruction(op: Op, first: u32, reader: &mut Reader<'_>) -> Result<Instruction> {
    const IS_EXTENDED: u32 = 1 << 31;
    let mut offset = [0; 3];
    let mut token = first;
    while token & IS_EXTENDED != 0 {
        const SAMPLE_OFFSETS: u32 = 1;
        token = reader.read()?;
        if token & 0x3f == SAMPLE_OFFSETS {
            // Three numbers of four bits with a sign.
            offset = [9, 13, 17].map(|bit| (token << (28 - bit)) as i32 >> 28);
        }
    }
    let mut operands = Vec::new();
    while reader.left() > 0 {
        operands.push(read_operand(reader)?);
    }
    Ok(Instruction { op, controls: first, offset, operands })
}

fn read_operand(reader: &mut Reader<'_>) -> Result<Operand> {
    const IS_EXTENDED: u32 = 1 << 31;
    let token: u32 = reader.read()?;
    let (mut is_negative, mut is_absolute) = (false, false);
    let mut extended = token;
    while extended & IS_EXTENDED != 0 {
        const MODIFIER: u32 = 1;
        extended = reader.read()?;
        if extended & 0x3f == MODIFIER {
            is_negative = extended & 1 << 6 != 0;
            is_absolute = extended & 1 << 7 != 0;
        }
    }
    let components = match (token & 3, token >> 2 & 3) {
        (0, _) => Components::None,
        (1, _) => Components::One,
        (2, 0) => Components::Mask((token >> 4 & 0xf) as u8),
        (2, 1) => Components::Swizzle([4, 6, 8, 10].map(|bit| (token >> bit & 3) as u8)),
        (2, 2) => Components::Swizzle([(token >> 4 & 3) as u8; 4]),
        _ => return unsupported("a register with other than 1 or 4 numbers"),
    };
    let kind = token >> 12 & 0xff;
    const IMMEDIATE: u32 = 4;
    if kind == IMMEDIATE {
        let numbers = if components == Components::One { [reader.read()?; 4] } else { reader.read::<[u32; 4]>()? };
        let components = Components::Swizzle([0, 1, 2, 3]);
        return Ok(Operand { place: Place::Immediate(numbers), components, is_negative, is_absolute });
    }
    let mut indices = Vec::new();
    for dimension in 0..token >> 20 & 3 {
        indices.push(match token >> (22 + 3 * dimension) & 7 {
            0 => Index { fixed: reader.read()?, relative: None },
            2 => Index { fixed: 0, relative: Some(Box::new(read_operand(reader)?)) },
            3 => Index { fixed: reader.read()?, relative: Some(Box::new(read_operand(reader)?)) },
            _ => return unsupported("an index of 64 bits"),
        });
    }
    let mut indices = indices.into_iter();
    let mut index = || indices.next().ok_or_else(|| reader.invalid("too few indices"));
    let place = match kind {
        0 => Place::Temp(index()?.fixed),
        1 => Place::Input(index()?),
        2 => Place::Output(index()?),
        3 => Place::IndexedTemp(index()?.fixed, index()?),
        6 => Place::Sampler(index()?.fixed),
        7 => Place::Resource(index()?.fixed),
        8 => Place::ConstantBuffer(index()?.fixed, index()?),
        9 => Place::Constants(index()?),
        12 => Place::Depth,
        13 => Place::Nothing,
        30 => Place::Storage(index()?.fixed),
        31 => Place::Shared(index()?.fixed),
        32 => Place::Thread,
        33 => Place::ThreadGroup,
        34 => Place::ThreadInGroup,
        36 => Place::ThreadNumberInGroup,
        _ => return unsupported(format!("the register type {kind}")),
    };
    Ok(Operand { place, components, is_negative, is_absolute })
}

fn read_declaration(number: u32, first: u32, reader: &mut Reader<'_>) -> Result<Option<Declaration>> {
    let slot = |operand: &Operand| match &operand.place {
        Place::Sampler(slot) | Place::Resource(slot) | Place::Storage(slot) | Place::Shared(slot) => Ok(*slot),
        _ => unsupported("a declaration of something else"),
    };
    Ok(Some(match number {
        88 | 156 => {
            let dimension = match first >> 11 & 0x1f {
                2 => Dimension::D1,
                3 => Dimension::D2,
                5 => Dimension::D3,
                6 => Dimension::Cube,
                7 => Dimension::D1Array,
                8 => Dimension::D2Array,
                10 => Dimension::CubeArray,
                other => return unsupported(format!("the kind of texture {other}")),
            };
            let slot = slot(&read_operand(reader)?)?;
            let component = match reader.read::<u32>()? & 0xf {
                1 | 2 | 5 => Component::Float,
                3 => Component::Int,
                4 => Component::Uint,
                other => return unsupported(format!("the kind of pixel {other}")),
            };
            match number {
                88 => Declaration::Texture { slot, dimension, component },
                _ if component == Component::Float => Declaration::StorageTexture { slot, dimension },
                _ => return unsupported("writing a texture of whole numbers"),
            }
        }
        89 => match read_operand(reader)?.place {
            Place::ConstantBuffer(slot, size) => Declaration::ConstantBuffer { slot, size: size.fixed },
            _ => return unsupported("a declaration of something else"),
        },
        90 => Declaration::Sampler { slot: slot(&read_operand(reader)?)?, compares: first >> 11 & 0xf == 1 },
        98 if first >> 11 & 0xf == 1 => match read_operand(reader)?.place {
            Place::Input(register) => Declaration::Flat(register.fixed),
            _ => return unsupported("a declaration of something else"),
        },
        98 if !matches!(first >> 11 & 0xf, 0 | 2) => return unsupported("the way to interpolate a value"),
        // Ranges of registers, inputs and outputs, which the signatures have too.
        91 | 95..=103 => return Ok(None),
        104 => Declaration::Temps(reader.read()?),
        105 => {
            let [register, size, _]: [u32; 3] = reader.read()?;
            Declaration::IndexedTemps { register, size }
        }
        106 if first & 1 << 13 != 0 => Declaration::EarlyDepthTest,
        106 => return Ok(None),
        155 => Declaration::Threads(reader.read()?),
        157 => Declaration::StorageBuffer { slot: slot(&read_operand(reader)?)?, stride: None },
        158 => Declaration::StorageBuffer { slot: slot(&read_operand(reader)?)?, stride: Some(reader.read()?) },
        159 => {
            let slot = slot(&read_operand(reader)?)?;
            Declaration::Shared { slot, stride: None, size: reader.read::<u32>()?.div_ceil(4) }
        }
        160 => {
            let slot = slot(&read_operand(reader)?)?;
            let [stride, count]: [u32; 2] = reader.read()?;
            Declaration::Shared { slot, stride: Some(stride), size: (stride / 4).saturating_mul(count) }
        }
        161 => Declaration::Buffer { slot: slot(&read_operand(reader)?)?, stride: None },
        162 => Declaration::Buffer { slot: slot(&read_operand(reader)?)?, stride: Some(reader.read()?) },
        _ => return unsupported(format!("the instruction {number}")),
    }))
}
