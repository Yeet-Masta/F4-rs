//! Pictures are lent to movies as the game's `BSScaleformImageLoader` does it.

use std::{
    ffi::{CString, c_char, c_void},
    mem, ptr,
    rc::Rc,
};

use f4_flash::{Picture, Pictures};
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use proptest::{prelude::*, test_runner::TestRunner};

use super::INTERFACE;

/// Names that differ, that differ only in case, and that the game might take for the same.
const NAMES: [&str; 9] = ["Map", "MAP", "map", "Other", "a/b", r"a\b", "É", "é", ""];

/// A `BSScaleformExternalTexture` whose picture is something that the game draws itself.
#[repr(C)]
struct ExternalTexture {
    texture: *const c_void,
    target: u32,
    name: usize,
}

/// A `Render::Texture` of ours, which the loader only hands around.
#[repr(C)]
struct Texture {
    functions: *const [Function; 32],
    users: u32,
    unused: [u64; 4],
    size: [u32; 2],
    unused_too: [u64; 8],
}

/// A `Render::TextureManager` that makes them.
#[repr(C)]
struct Maker {
    functions: *const [Function; 32],
    users: u32,
    unused: [u64; 8],
}

type Function = extern "win64" fn() -> usize;

extern "win64" fn yes() -> usize {
    1
}

/// Any texture that is not there yet.
extern "win64" fn make_texture() -> usize {
    static FUNCTIONS: [Function; 32] = [yes; 32];
    let texture = Texture { functions: &FUNCTIONS, users: 1, unused: [0; 4], size: [4, 2], unused_too: [0; 8] };
    // The loader counts its users, and would free it itself. There are few enough to keep them all.
    ptr::from_mut(Box::leak(Box::new(texture))).addr()
}

/// The loader of the game, with its table of names. It is never freed.
struct Loader(*mut u64);

impl Loader {
    fn new(game: &Game) -> Self {
        /// Among the functions of the manager, this one says whether textures can be made now.
        const CAN_MAKE: [usize; 2] = [6, 7];
        let mut functions = [make_texture as Function; 32];
        CAN_MAKE.iter().for_each(|place| functions[*place] = yes);
        let maker = Maker { functions: Box::leak(Box::new(functions)), users: 1, unused: [0; 8] };
        let maker: *mut Maker = Box::leak(Box::new(maker));
        let loader = Self(Box::leak(Box::new([0; 32])).as_mut_ptr());
        // SAFETY: the signature of the constructor, for which there is more than enough room.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut u64, *mut Maker)>(0x1_422e_5860)(loader.0, maker);
        }
        loader
    }

    /// `AddTexture`
    fn lend(&self, texture: &ExternalTexture) -> bool {
        type Lend = unsafe extern "win64" fn(*mut u64, *const ExternalTexture) -> bool;
        // SAFETY: the signature of the function, which the game has here.
        unsafe { mem::transmute::<usize, Lend>(0x1_422e_5ad0)(self.0, texture) }
    }

    /// `RemoveTexture`
    fn take_back(&self, texture: &ExternalTexture) {
        type TakeBack = unsafe extern "win64" fn(*mut u64, *const ExternalTexture);
        // SAFETY: as above.
        unsafe { mem::transmute::<usize, TakeBack>(0x1_422e_5de0)(self.0, texture) };
    }

    /// The texture within the picture that `LoadProtocolImage` gives to a movie.
    fn get(&self, name: &str) -> Option<usize> {
        /// A `Scaleform::String`, which nobody has to free.
        #[repr(C)]
        struct Text {
            size: u64,
            users: u32,
            letters: [u8; 52],
        }
        type Load = unsafe extern "win64" fn(*mut u64, *const [u64; 4], *const *const Text) -> *const [usize; 7];

        let address = format!("img://{name}");
        let mut text = Text { size: address.len() as u64, users: 1000, letters: [0; 52] };
        text.letters[..address.len()].copy_from_slice(address.as_bytes());
        // SAFETY: the signature of the function. The picture has as much room, and its texture is at a known place.
        let image =
            unsafe { mem::transmute::<usize, Load>(0x1_422e_58f0)(self.0, &[0; 4], &ptr::from_ref(&text)).as_ref() };
        image.map(|image| image[PLACE])
    }
}

/// Where a `TextureImage` has its texture.
const PLACE: usize = 2;

/// What happens to the picture with a number of a name.
#[derive(Clone, Copy, Debug)]
enum Step {
    Lend(usize),
    TakeBack(usize),
    Load(usize),
}

#[test]
#[ignore = "needs the game's executable and files"]
fn pictures_are_lent_as_in_the_game() {
    /// `Renderer::GetScaleformTextureTypeFromRenderTarget`
    const DRAWN: usize = 0x1_41d1_3990;
    /// The constructor of `BSFixedString`.
    const MAKE_NAME: usize = 0x1_41b4_1d40;

    let steps = prop_oneof![
        3 => (0..NAMES.len()).prop_map(Step::Lend),
        2 => (0..NAMES.len()).prop_map(Step::TakeBack),
        3 => (0..NAMES.len()).prop_map(Step::Load),
    ];
    let mut game = game();
    // SAFETY: the loader only hands around what this gives. No other test here draws.
    unsafe { game.replace(DRAWN, yes as *const c_void) };
    let textures = NAMES.map(|name| {
        let name = CString::new(name).unwrap();
        let mut texture = ExternalTexture { texture: ptr::null(), target: 1, name: 0 };
        // SAFETY: the signature of the constructor. The game keeps the name.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut usize, *const c_char)>(MAKE_NAME)(
                &mut texture.name,
                name.as_ptr(),
            );
        }
        texture
    });
    let loader = Loader::new(&game);
    game.with_scaleform(Files::open(&[INTERFACE]), |_| {
        let series = prop::collection::vec(steps, 0..40);
        let mut runner =
            TestRunner::new(ProptestConfig { cases: 500, failure_persistence: None, ..Default::default() });
        let result = runner.run(&series, |series| {
            // What the last series left behind, also if it failed.
            for (name, texture) in NAMES.iter().zip(&textures) {
                while loader.get(name).is_some() {
                    loader.take_back(texture);
                }
            }
            let mut ours = Pictures::default();
            // Which of our pictures is which texture of the game.
            let mut same = Vec::<(Rc<Picture>, usize)>::new();
            for step in series {
                match step {
                    Step::Lend(name) => {
                        let picture = Rc::new(Picture::new([1, 1], vec![0; 4]).unwrap());
                        ours.lend(NAMES[name], &picture);
                        prop_assert_eq!(loader.lend(&textures[name]), !NAMES[name].is_empty());
                    }
                    Step::TakeBack(name) => {
                        ours.take_back(NAMES[name]);
                        loader.take_back(&textures[name]);
                    }
                    Step::Load(name) => {
                        let (ours, theirs) = (ours.get(NAMES[name]), loader.get(NAMES[name]));
                        prop_assert_eq!(ours.is_some(), theirs.is_some(), "{}", NAMES[name]);
                        let Some((ours, theirs)) = ours.zip(theirs) else { continue };
                        match same.iter().find(|(picture, _)| Rc::ptr_eq(picture, ours)) {
                            Some((_, texture)) => prop_assert_eq!(*texture, theirs),
                            None => {
                                prop_assert!(same.iter().all(|(_, texture)| *texture != theirs));
                                same.push((Rc::clone(ours), theirs));
                            }
                        }
                    }
                }
            }
            Ok(())
        });
        result.unwrap();
    });
}
