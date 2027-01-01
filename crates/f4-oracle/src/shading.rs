//! Runs the functions of the game that give shaders their constants.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::shader::Shader;

use crate::game::Game;

/// What the buffers contain before. Constants that are not set stay so.
pub const NOTHING: f32 = -12345.0;
/// How many numbers a buffer has.
pub const SIZE: usize = 256;

/// The number of `ID3D11DeviceContext::Map` among the functions of a device.
pub const MAP: usize = 14;

/// Stands for `ID3D11DeviceContext::Map`, the function with the number [`MAP`]. The buffer is its own memory here.
///
/// # Safety
///
/// `result` must be a place for an address.
pub unsafe extern "win64" fn map(_: *mut c_void, buffer: usize, _: u32, _: u32, _: u32, result: *mut usize) -> i32 {
    // SAFETY: the caller vouches for it.
    unsafe { *result = buffer };
    0
}

/// Stands for all other functions of the device.
pub extern "win64" fn nothing() -> usize {
    0
}

/// An object of the game, whose fields are set by their offsets.
#[repr(align(16))]
pub struct Memory(pub [u32; 0x1000]);

impl Memory {
    /// An object that is all 0.
    pub fn new() -> Box<Self> {
        Box::new(Self([0; 0x1000]))
    }

    /// Where it is, for other objects.
    pub fn address(&self) -> usize {
        ptr::from_ref(self) as usize
    }

    /// The field at an offset.
    pub fn get<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside. The test only reads numbers, for which all bits are valid.
        unsafe { ptr::from_ref(self).byte_add(offset).cast::<T>().read_unaligned() }
    }

    /// Sets a `NiTransform`, which has the axes of the turned object one after the other.
    pub fn set_transform(&mut self, offset: usize, transform: &Transform) {
        let Transform { rotation, translation, scale } = transform;
        let axes = [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|axis| axis.extend(0.0));
        self.set(offset, axes);
        self.set(offset + 0x30, translation.extend(*scale));
    }

    /// Sets the field at an offset.
    pub fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside, and nothing else uses the object.
        unsafe { ptr::from_mut(self).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// Stands for `BSShaderProperty::SetMaterial`, which keeps equal materials once. The property has a place for it here.
///
/// # Safety
///
/// The property must have such a place at 0x58.
pub unsafe extern "win64" fn keep_material(property: *const Memory, material: *const u8, _: bool) {
    const SIZE_OF_LARGEST: usize = 0xf0;
    // SAFETY: the test gives the property a place that is large enough, and materials of the game have this size.
    unsafe { (*property).get::<*mut u8>(0x58).copy_from(material, SIZE_OF_LARGEST) };
}

/// If one of our numbers is one that the game has written. We set what is not used to 0.
pub fn is_close(ours: f32, original: f32) -> bool {
    let original = if original == NOTHING { 0.0 } else { original };
    (ours - original).abs() <= original.abs().max(1.0) * 1e-4
}

/// The two groups of constants that the game sets for each thing. The numbers are those of their buffers.
#[derive(Clone, Copy)]
pub enum Level {
    /// Set by `SetupMaterial`.
    Material = 1,
    /// Set by `SetupGeometry`.
    Geometry = 2,
}

/// What the function at an address writes for corners and for pixels. It gets `object`, which is a material or
/// a `BSRenderPass`. This sets the buffers in `state`, a `RendererShadowState`.
///
/// # Safety
///
/// The address must be that of such a function, and `object`, `state` and the globals must have all that it reads.
pub unsafe fn constants(
    game: &Game,
    (address, level): (usize, Level),
    shader: &Shader,
    technique: u32,
    object: &Memory,
    mut state: Box<Memory>,
) -> [Vec<f32>; 2] {
    const VERTEX_SHADER: usize = 0x1467_32e10;
    const PIXEL_SHADER: usize = 0x1467_32e28;
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;

    let mut functions = [nothing as *const c_void; 128];
    functions[MAP] = map as *const c_void;
    let device = [functions.as_ptr()];
    let mut buffers = [(); 2].map(|()| vec![NOTHING; SIZE]);
    let [mut vertex_shader, mut pixel_shader] = [(); 2].map(|()| Memory::new());
    vertex_shader.set(0x18 + level as usize * 0x18, SIZE as u32 / 4);
    vertex_shader.set(0x68, shader.constants);
    pixel_shader.set(0x10 + level as usize * 0x18, SIZE as u32 / 4);
    pixel_shader.set(0x58, shader.constants);
    let mut this = Memory::new();
    // Shaders keep it in one of these places.
    this.set(0x118, [technique; 2]);
    // The game has a buffer of each size for each stage.
    let [of_vertex, of_pixel] = match level {
        Level::Material => [0x1190, 0x1700],
        Level::Geometry => [0x11e0, 0x17a0],
    };
    state.set(of_vertex + SIZE / 4 * 8, buffers[0].as_mut_ptr());
    state.set(of_pixel + SIZE / 4 * 8, buffers[1].as_mut_ptr());

    // SAFETY: the signature of both functions, and the caller has made sure of the rest.
    unsafe {
        let set_up: unsafe extern "win64" fn(*const Memory, *const Memory) = game.function(address);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        game.global::<*const Memory>(VERTEX_SHADER).write(&raw const *vertex_shader);
        game.global::<*const Memory>(PIXEL_SHADER).write(&raw const *pixel_shader);
        set_up(&raw const *this, object);
        for address in [VERTEX_SHADER, PIXEL_SHADER] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    buffers
}
