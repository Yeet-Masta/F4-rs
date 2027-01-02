//! Meshes that the game itself loads, to let it run them.

use std::{
    ffi::{CStr, c_void},
    ptr,
    sync::Once,
};

use f4_core::maths::Transform;

use crate::{
    game::{Game, text},
    shading::{Memory, nothing},
};

/// An object of a scene in the game's memory.
#[derive(Clone, Copy)]
pub struct SceneObject<'a> {
    game: &'a Game,
    address: usize,
}

/// Classes of Bethesda's that the game has to know before it loads meshes, each with what makes an object of it.
const LOADERS: [(&CStr, usize); 8] = [
    (c"BSValueNode", 0x1_41ca_e700),
    (c"BSMultiBoundNode", 0x1_41cd_8e20),
    (c"BSOrderedNode", 0x1_428b_ede0),
    (c"BSWindModifier", 0x1_41cb_bc30),
    (c"BSPSysSubTexModifier", 0x1_41cf_e100),
    (c"BSPSysScaleModifier", 0x1_41cf_e680),
    (c"BSPSysSimpleColorModifier", 0x1_428c_7960),
    (c"BSPSysLODModifier", 0x1_428c_8090),
];

/// Stands for what gives the triangles of a shape to the graphics card. It only reads past them.
unsafe extern "win64" fn skip_triangles(
    _: usize,
    stream: *const Memory,
    layout: u64,
    vertices: u32,
    indices: u32,
    _: usize,
) -> usize {
    let bytes = (layout as u32 & 0xf) * 4 * vertices + indices * 2;
    // SAFETY: `NiStream` has the file here, and it is the `NiMemStream` of `load_scene`, with its position here.
    unsafe {
        let file = (*stream).get::<*mut u64>(0x398);
        *file.add(3) += u64::from(bytes);
    }
    0
}

impl Game {
    /// Lets the game load a mesh, with only those of its blocks whose class is `wanted`, and gives the root.
    ///
    /// # Panics
    ///
    /// If it cannot be loaded, or its root is not wanted.
    pub fn load_scene(&self, file: Vec<u8>, wanted: impl Fn(&str) -> bool) -> SceneObject<'_> {
        let stream = self.load_stream(file, wanted);
        // SAFETY: the stream has a list of the roots here.
        let address = unsafe { *stream.get::<*const usize>(0x360) };
        assert_ne!(address, 0, "the root of the mesh was left out");
        SceneObject { game: self, address }
    }

    /// Does the same, and gives the `NiStream` that has loaded it.
    ///
    /// # Panics
    ///
    /// If it cannot be loaded.
    pub fn load_stream(&self, mut file: Vec<u8>, wanted: impl Fn(&str) -> bool) -> &'static Memory {
        static READY: Once = Once::new();
        READY.call_once(|| self.prepare_scenes());
        leave_out(&mut file, |class| !wanted(class));

        // The objects stay as long as the stream that has loaded them, and the game needs neither again.
        let stream: &'static Memory = Box::leak(Memory::new());
        let source: &Memory = Box::leak(Memory::new());
        // SAFETY: the signatures of the constructors of `NiStream` and `NiMemStream`, and of `NiStream::Load`. Both
        // objects are smaller than their places.
        let is_loaded = unsafe {
            self.function::<unsafe extern "win64" fn(*const Memory)>(0x1_41bb_8f90)(stream);
            let open: unsafe extern "win64" fn(*const Memory, *const u8, usize) = self.function(0x1_41b4_0260);
            open(source, file.as_ptr(), file.len());
            self.function::<unsafe extern "win64" fn(*const Memory, *const Memory) -> bool>(0x1_41bb_97e0)(
                stream, source,
            )
        };
        // SAFETY: the stream has room for a message here.
        let message = unsafe { text(ptr::from_ref(stream).byte_add(0x4ec).cast()) };
        assert!(is_loaded, "the game cannot load the mesh: {message}");
        stream
    }

    /// An object in its memory.
    ///
    /// # Safety
    ///
    /// There must be one of a class that is based on `NiObject`.
    pub unsafe fn scene_object(&self, address: usize) -> SceneObject<'_> {
        SceneObject { game: self, address }
    }

    fn prepare_scenes(&self) {
        const RESOURCES: usize = 0x1_45c0_8f08;
        let mut functions = [nothing as *const c_void; 64];
        functions[3] = skip_triangles as *const c_void;
        let functions: &'static _ = Box::leak(Box::new(functions));
        let resources: &'static _ = Box::leak(Box::new(ptr::from_ref(functions)));
        // SAFETY: these set up the classes that the game can load, as it does when it starts, and the pointer is the
        // only one to the manager of triangles and textures.
        unsafe {
            for start in [0x1_41bb_a480, 0x1_41bc_5ee0, 0x1_41c2_3d40, 0x1_41c6_1a90] {
                self.function::<unsafe extern "win64" fn()>(start)();
            }
            let register: unsafe extern "win64" fn(*const i8, usize) = self.function(0x1_41bb_a390);
            for (class, create) in LOADERS {
                register(class.as_ptr(), create);
            }
            self.global::<*const c_void>(RESOURCES).write(ptr::from_ref(resources).cast());
        }
    }
}

/// Lets the game skip blocks of a mesh. It can do that with classes that it does not know, if the file allows it.
pub fn leave_out(file: &mut [u8], is_unwanted: impl Fn(&str) -> bool) {
    const MAY_SKIP: u8 = 0x80;
    let number = |file: &[u8], at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    // After the first line: version, byte order and the version of Bethesda.
    let mut at = file.iter().position(|&byte| byte == b'\n').unwrap() + 1 + 4 + 1 + 4;
    let blocks = number(file, at);
    let version = number(file, at + 4);
    at += 8;
    for _ in 0..if version >= 103 { 4 } else { 3 } {
        at += 1 + usize::from(file[at]);
    }
    let classes = u16::from_le_bytes([file[at], file[at + 1]]);
    at += 2;
    let mut unwanted = Vec::new();
    for _ in 0..classes {
        let length = number(file, at);
        at += 4;
        unwanted.push(is_unwanted(str::from_utf8(&file[at..at + length]).unwrap()));
        if unwanted.last() == Some(&true) {
            file[at] = b'!';
        }
        at += length;
    }
    for block in file[at..at + blocks * 2].as_chunks_mut::<2>().0 {
        if unwanted[usize::from(u16::from_le_bytes(*block))] {
            block[1] |= MAY_SKIP;
        }
    }
}

impl SceneObject<'_> {
    /// Where it is, for functions of the game.
    pub fn address(self) -> usize {
        self.address
    }

    /// The field at an offset.
    ///
    /// # Safety
    ///
    /// The object must have one of this type there.
    pub unsafe fn get<T: Copy>(self, offset: usize) -> T {
        // SAFETY: the caller vouches for it.
        unsafe { ((self.address + offset) as *const T).read_unaligned() }
    }

    /// The object that a field at an offset refers to.
    ///
    /// # Safety
    ///
    /// The object must have the address of another there.
    #[must_use]
    pub unsafe fn at(self, offset: usize) -> Self {
        // SAFETY: the caller vouches for it.
        Self { address: unsafe { self.get(offset) }, ..self }
    }

    /// Sets the field at an offset.
    ///
    /// # Safety
    ///
    /// The object must have one of this type there.
    pub unsafe fn set<T>(self, offset: usize, value: T) {
        // SAFETY: the caller vouches for it.
        unsafe { ((self.address + offset) as *mut T).write_unaligned(value) };
    }

    /// The virtual function with this number, as `F`.
    ///
    /// # Safety
    ///
    /// As for [`Game::function`].
    pub unsafe fn virtual_function<F: Copy>(self, number: usize) -> F {
        // SAFETY: an object starts with the address of its functions, and the caller vouches for the type.
        unsafe { self.game.function((self.get::<*const usize>(0)).add(number).read()) }
    }

    /// Whether it is of a class or of one that is based on it.
    pub fn is(self, class: &str) -> bool {
        #[repr(C)]
        struct Class {
            name: *const u8,
            base: *const Class,
        }
        // SAFETY: the signature of `NiObject::GetRTTI`, which gives one of these. The first class has none above.
        unsafe {
            let mut of = self.virtual_function::<unsafe extern "win64" fn(usize) -> *const Class>(2)(self.address);
            while !of.is_null() && text((*of).name) != class {
                of = (*of).base;
            }
            !of.is_null()
        }
    }

    /// What it is called.
    pub fn name(self) -> String {
        const TEXT: usize = 0x18;
        // SAFETY: everything in a scene has a `BSFixedString` here, whose text comes after its head.
        unsafe {
            let name = self.get::<*const u8>(0x10);
            if name.is_null() { String::new() } else { text(name.add(TEXT)) }
        }
    }

    /// What is below it in the scene, itself included, from top to bottom. Only for objects that have a place.
    pub fn all(self) -> Vec<Self> {
        let mut all = vec![self];
        if self.is("NiNode") {
            // SAFETY: a node has a list of its children here, in which some can be missing.
            let (children, count) = unsafe { (self.get::<*const usize>(0x128), self.get::<u16>(0x132)) };
            for index in 0..usize::from(count) {
                // SAFETY: as above.
                let address = unsafe { *children.add(index) };
                if address != 0 {
                    all.extend(Self { address, ..self }.all());
                }
            }
        }
        all
    }

    /// Moves the root of a scene.
    pub fn place(self, place: &Transform) {
        const LOCAL: usize = 0x30;
        let mut memory = Memory::new();
        memory.set_transform(LOCAL, place);
        // SAFETY: everything that has a place has it here.
        unsafe { self.set(LOCAL, memory.get::<[f32; 16]>(LOCAL)) };
    }

    /// Updates it and what is below it, and lets controllers run if there is a `time`.
    pub fn update(self, time: Option<f32>) {
        #[repr(C, align(16))]
        struct Update {
            time: f32,
            camera: usize,
            flags: u32,
            rest: [u32; 3],
        }
        let mut update =
            Update { time: time.unwrap_or(0.0), camera: 0, flags: u32::from(time.is_some()), rest: [0; 3] };
        // SAFETY: the signature of `NiAVObject::UpdateDownwardPass`.
        unsafe {
            let update_below: unsafe extern "win64" fn(usize, *mut Update, u32) = self.virtual_function(48);
            update_below(self.address, &raw mut update, 0);
        };
    }
}
