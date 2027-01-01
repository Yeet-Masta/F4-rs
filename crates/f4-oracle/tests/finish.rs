//! How a picture is finished, compared with the game.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_formats::texture::Texture;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, is_close, nothing},
};
use f4_render::{
    finish_pass::{Finish, adaptation, bloom, curve, square},
    texture::{plain_colors, table_colors},
};
use proptest::prelude::*;

/// Constants for a shader, with four numbers each.
type Constants = [[f32; 4]; 32];

/// What a constant has that nobody sets.
const UNSET: f32 = 12_345.0;

/// Has the game set the constants of some shaders with the function at an address. The original keeps them in this order.
fn constants<const N: usize>(game: &Game, address: usize, mut this: Box<Memory>) -> [Constants; N] {
    let mut values = [[[UNSET; 4]; 32]; N];
    let parameters = values.each_mut().map(|values| {
        let mut parameter = Memory::new();
        parameter.set(0x40, values.as_mut_ptr());
        parameter
    });
    let addresses = parameters.each_ref().map(|parameter| parameter.address());
    this.set(0x30, addresses.as_ptr());
    // SAFETY: the signature of `ImageSpaceEffect::UpdateParams`, and the object has the lists that it uses.
    unsafe {
        let update: unsafe extern "win64" fn(*const Memory, *const c_void) -> bool = game.function(address);
        update(&raw const *this, ptr::null());
    }
    values
}

fn finish() -> impl Strategy<Value = Finish> {
    let number = || 0.0_f32..5.0;
    let part = || 0.0_f32..1.0;
    let light =
        ([number(), number()], (number(), 0.0_f32..100.0), prop_oneof![part(), Just(1.0), number()], part(), number());
    let colors = (number(), number(), number(), [part(), part(), part(), part()]);
    (light, colors).prop_map(|(light, (saturation, brightness, contrast, tint))| {
        let (exposure, (average, adapt_speed), toe, bloom_threshold, bloom_scale) = light;
        Finish {
            exposure,
            average,
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            saturation,
            brightness,
            contrast,
            tint,
        }
    })
}

fn same(ours: [f32; 4], original: [f32; 4]) -> bool {
    ours.iter().zip(original).all(|(&ours, original)| is_close(ours, original))
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn light_becomes_colors(finish in finish(), seconds in 0.0_f32..0.5) {
        const MANAGER: usize = 0x1467_220e8;
        const RATIOS: usize = 0x1438_50cb8;
        const PASSED: usize = 0x1467_21b9c;
        let game = game();
        let mut manager = Memory::new();
        manager.set(0x80, finish.adapt_speed);
        manager.set(0x84, finish.toe);
        manager.set(0x90, finish.exposure);
        manager.set(0xa0, finish.average);
        manager.set(0xa4, [finish.saturation, finish.brightness, finish.contrast]);
        manager.set(0xb0, finish.tint);
        // SAFETY: the function reads these three, and the game's lock is held.
        unsafe {
            game.global::<usize>(MANAGER).write(manager.address());
            game.global::<[f32; 2]>(RATIOS).write([1.0; 2]);
            game.global::<f32>(PASSED).write(seconds);
        }
        let [_, _, original, faded, .., adapted]: [_; 9] = constants(&game, 0x1428_69a60, Memory::new());
        // SAFETY: as above.
        unsafe { game.global::<usize>(MANAGER).write(0) };
        for (index, ours) in curve(&finish).into_iter().enumerate() {
            prop_assert!(same(ours, original[index]), "{index}: {ours:?} is not {:?}", original[index]);
        }
        prop_assert_eq!(original[4], [UNSET; 4]);
        let ours = adaptation(&finish, seconds);
        prop_assert!(same([0.0, 0.0, ours, ours], adapted[1]), "{ours} is not {:?}", adapted[1]);
        prop_assert_eq!(faded, [[UNSET; 4]; 32], "this is for pictures that fade");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn bright_light_spreads(finish in finish(), size in [1_u32..2000, 1_u32..2000]) {
        const RADIUS: usize = 0x1467_32e50;
        const THRESHOLD_AND_SCALE: usize = 0x1438_ca588;
        /// `ImageSpaceTexture::GetDimensions`.
        const DIMENSIONS: usize = 0x1428_cd9a0;
        unsafe extern "win64" fn dimensions(image: *const Memory, width: *mut u32, height: *mut u32) {
            // SAFETY: the test makes the image, and the caller has a place for both.
            unsafe {
                width.write((*image).get(0));
                height.write((*image).get(4));
            }
        }
        let mut game = game();
        let mut image = Memory::new();
        image.set(0, size);
        let images = [0, 0, image.address()];
        let mut this = Memory::new();
        this.set(0x48, images.as_ptr());
        this.set(0xb0, 7_u32);
        this.set(0xb4, true);
        // SAFETY: the stand-in has the signature of the original, the globals are of these types, and the first function,
        // which makes a table, has no arguments.
        unsafe {
            game.replace(DIMENSIONS, dimensions as *const c_void);
            game.global::<f32>(RADIUS).write(7.0);
            game.global::<[f32; 2]>(THRESHOLD_AND_SCALE).write([finish.bloom_threshold, finish.bloom_scale]);
            game.function::<unsafe extern "win64" fn()>(0x142b_4eee0)();
        }
        let original: [_; 2] = constants(&game, 0x1428_97b10, this);
        for (ours, original) in bloom(size, &finish).iter().zip(original) {
            for &(index, ours) in ours {
                prop_assert!(same(ours, original[index]), "{index}: {ours:?} is not {:?}", original[index]);
            }
            let count = original.iter().filter(|constant| constant[2] != UNSET && constant[2] != 0.0).count();
            prop_assert_eq!(count, 15, "there are other weights");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn images_get_smaller_in_the_same_way() {
    let game = game();
    for (side, address) in [(2, 0x1438_c9640), (4, 0x1438_c9680)] {
        let mut ours: Vec<_> = square(side).collect();
        // SAFETY: the constants of the game are that many, and never change.
        let original = unsafe { std::slice::from_raw_parts(game.global::<[f32; 4]>(address), ours.len()) };
        // The order is another one, which changes nothing.
        let mut original = original.to_vec();
        for pixels in [&mut ours, &mut original] {
            pixels.sort_by(|[x, y, ..], [other_x, other_y, ..]| [y, x].partial_cmp(&[other_y, other_x]).unwrap());
        }
        assert_eq!(ours, original);
    }
}

/// The colors in the texture that the game last made.
static MADE: Mutex<Vec<[u8; 4]>> = Mutex::new(Vec::new());

/// Stands for `ID3D11Device::CreateTexture3D`.
unsafe extern "win64" fn make(
    _: usize,
    _: *const u32,
    data: *const *const [[u8; 4]; 4096],
    made: *mut *const Object,
) -> i32 {
    // SAFETY: the caller gives colors for 16 steps of red, green and blue.
    unsafe {
        *MADE.lock().unwrap() = (**data).to_vec();
        made.write(&raw const EMPTY);
    }
    0
}

/// Stands for the functions that look for an unused `BSGraphics::Texture`.
extern "win64" fn unused_texture() -> *const Memory {
    Box::leak(Memory::new())
}

/// An object of the system, which has only a list of functions.
type Object = &'static [unsafe extern "win64" fn() -> usize; 8];
static EMPTY: Object = &[nothing; 8];

/// Has the game make a texture.
fn made(game: &mut Game, make_it: impl FnOnce(&Game)) -> Vec<[u8; 4]> {
    const DEVICE: usize = 0x1460_9bf88;
    const DATA: usize = 0x1460_9bf80;
    let mut functions = [nothing as *const c_void; 8];
    functions[6] = make as *const c_void;
    let device = functions.as_ptr();
    let mut data = Memory::new();
    data.set(8, data.address());
    // SAFETY: the stand-ins have the signatures of the originals, and the globals are pointers.
    unsafe {
        game.replace(0x141d_1e880, unused_texture as *const c_void);
        game.replace(0x141d_1f6f0, unused_texture as *const c_void);
        game.global::<*const *const *const c_void>(DEVICE).write(&raw const device);
        game.global::<*const Memory>(DATA).write(&raw const *data);
        make_it(game);
        game.global::<usize>(DEVICE).write(0);
        game.global::<usize>(DATA).write(0);
    }
    std::mem::take(&mut MADE.lock().unwrap())
}

#[test]
#[ignore = "needs the game's executable"]
fn colors_stay_without_a_table() {
    // SAFETY: the function has no arguments.
    let original = made(&mut game(), |game| unsafe { game.function::<unsafe extern "win64" fn()>(0x141d_37990)() });
    assert_eq!(plain_colors(), original);
}

/// Stands for `BSResourceNiBinaryStream::GetBufferInfo`.
unsafe extern "win64" fn length(stream: *const Memory, about: *mut u64) {
    // SAFETY: the caller has a place for six numbers, of which the second is the length of the file.
    unsafe { about.add(1).write((*stream).get(0x208)) };
}

/// Stands for `BSResourceNiBinaryStream::DoRead`.
unsafe extern "win64" fn read(stream: *const Memory, to: *mut u8, length: usize) -> usize {
    // SAFETY: the test has set the place of the file, and the caller has room for it.
    unsafe { to.copy_from((*stream).get(0x200), length) };
    length
}

/// A `.dds` file with blue, green and red.
fn file(width: u32, height: u32, colors: &[u8]) -> Vec<u8> {
    const SIZES: [u32; 2] = [124, 32];
    const HAS_COLORS: u32 = 0x40;
    let start = [SIZES[0], 0, height, width, 0, 0, 1].into_iter().chain([0; 11]);
    let format = [SIZES[1], HAS_COLORS, 0, 24, 0xff_0000, 0xff00, 0xff, 0];
    let numbers = start.chain(format).chain([0; 5]);
    b"DDS ".iter().copied().chain(numbers.flat_map(u32::to_le_bytes)).chain(colors.iter().copied()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn tables_become_cubes(
        colors in proptest::collection::vec(any::<u8>(), 256 * 16 * 3),
        [width, height] in prop_oneof![Just([256, 16]), Just([16, 256]), Just([128, 32])],
    ) {
        let file = file(width, height, &colors);
        let mut functions = [nothing as *const c_void; 8];
        functions[4] = length as *const c_void;
        functions[5] = read as *const c_void;
        let mut stream = Memory::new();
        stream.set(0, functions.as_ptr());
        stream.set(0x200, file.as_ptr());
        stream.set(0x208, file.len());
        let renderer = Memory::new();
        // SAFETY: the signature of `Renderer::Create3DTextureFrom2D`, and the stream has the functions that it uses.
        let original = made(&mut game(), |game| unsafe {
            let make: unsafe extern "win64" fn(*const Memory, *const Memory) -> usize = game.function(0x141d_35c00);
            make(&raw const *renderer, &raw const *stream);
        });
        let ours = table_colors(&Texture::read(&file).unwrap());
        prop_assert_eq!(ours.unwrap_or_default(), original);
    }
}
