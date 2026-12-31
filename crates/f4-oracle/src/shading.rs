//! Runs the functions of the game that give shaders their constants.

use std::{ffi::c_void, ptr};

use f4_formats::shader::Shader;

use crate::game::Game;

/// What the buffers contain before. Constants that are not set stay so.
pub const NOTHING: f32 = -12345.0;
/// How many numbers a buffer has.
pub const SIZE: usize = 256;

/// Stands for `ID3D11DeviceContext::Map`. The buffer is its own memory here.
unsafe extern "win64" fn map(_: *mut c_void, buffer: usize, _: u32, _: u32, _: u32, result: *mut usize) -> i32 {
    // SAFETY: the game passes a place for the address.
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

    /// Sets the field at an offset.
    pub fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside, and nothing else uses the object.
        unsafe { ptr::from_mut(self).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// If one of our numbers is one that the game has written. We set what is not used to 0.
pub fn is_close(ours: f32, original: f32) -> bool {
    let original = if original == NOTHING { 0.0 } else { original };
    (ours - original).abs() <= original.abs().max(1.0) * 1e-4
}

/// What the `SetupGeometry` at an address writes for corners and for pixels. This sets
/// the technique in `pass`, a `BSRenderPass`, and the buffers in `state`, a `RendererShadowState`.
///
/// # Safety
///
/// The address must be that of such a function, and `pass`, `state` and the globals must have all that it reads.
pub unsafe fn constants(
    game: &Game,
    address: usize,
    shader: &Shader,
    technique: u32,
    pass: &mut Memory,
    mut state: Box<Memory>,
) -> [Vec<f32>; 2] {
    const VERTEX_SHADER: usize = 0x1467_32e10;
    const PIXEL_SHADER: usize = 0x1467_32e28;
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;

    let mut functions = [nothing as *const c_void; 128];
    functions[14] = map as *const c_void;
    let device = [functions.as_ptr()];
    let mut buffers = [(); 2].map(|()| vec![NOTHING; SIZE]);
    let [mut vertex_shader, mut pixel_shader] = [(); 2].map(|()| Memory::new());
    vertex_shader.set(0x18 + 2 * 0x18, SIZE as u32 / 4);
    vertex_shader.set(0x68, shader.constants);
    pixel_shader.set(0x10 + 2 * 0x18, SIZE as u32 / 4);
    pixel_shader.set(0x58, shader.constants);
    let mut pass_shader = Memory::new();
    pass_shader.set(0x118, technique);
    pass.set(0x48, technique);
    // The game has a buffer of each size for each stage.
    state.set(0x11e0 + SIZE / 4 * 8, buffers[0].as_mut_ptr());
    state.set(0x17a0 + SIZE / 4 * 8, buffers[1].as_mut_ptr());

    // SAFETY: the signature of `SetupGeometry`, and the caller has made sure of the rest.
    unsafe {
        let set_up: unsafe extern "win64" fn(*const Memory, *const Memory) = game.function(address);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        game.global::<*const Memory>(VERTEX_SHADER).write(&raw const *vertex_shader);
        game.global::<*const Memory>(PIXEL_SHADER).write(&raw const *pixel_shader);
        set_up(&raw const *pass_shader, pass);
        for address in [VERTEX_SHADER, PIXEL_SHADER] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    buffers
}
