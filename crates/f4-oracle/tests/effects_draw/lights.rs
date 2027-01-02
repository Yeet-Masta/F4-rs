//! What the lights of magic hang on. Which one shines on somebody is in `magic_kinds`.

use std::{ffi::c_void, sync::Mutex};

use f4_core::{maths::Transform, random::Random};
use f4_oracle::{game::game, shading::Memory};
use f4_scene::effects::draw::light::{Hook, place};
use glam::Vec3;

extern "win64" fn nothing() -> usize {
    0
}

/// The models and glows of some magic, as the game would go through them.
static LOOKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Stands for `ActiveEffect::ForEachHitEffect`, with the game's own visitor.
unsafe extern "win64" fn for_each_look(_: usize, visitor: usize) {
    const VISIT: usize = 0x1_40c6_25b0;
    for look in LOOKS.lock().unwrap().iter() {
        // SAFETY: the signature of `AttachLightHitEffectVisitor::operator()`, which says whether to go on.
        unsafe {
            let visit: unsafe extern "win64" fn(usize, usize) -> u32 = std::mem::transmute(VISIT);
            if visit(visitor, *look) == 0 {
                return;
            }
        }
    }
}

/// Where a made-up look says whether it is attached and to what, and where that has its node for light.
unsafe extern "win64" fn is_attached(look: usize) -> bool {
    // SAFETY: the looks of this test have it there.
    unsafe { *((look + 0x10) as *const bool) }
}

unsafe extern "win64" fn field(object: usize) -> usize {
    // SAFETY: as above.
    unsafe { *((object + 0x18) as *const usize) }
}

#[test]
#[ignore = "needs the game's executable"]
fn lights_hang_on_the_same_model() {
    /// `FindAttachNode`
    const FIND: usize = 0x1_40c6_20b0;
    let mut game = game();
    // SAFETY: the signature is the same.
    unsafe { game.replace(0x1_40c4_fe80, for_each_look as *const c_void) };
    let mut functions = [nothing as *const () as usize; 0x48];
    functions[0x210 / 8] = is_attached as *const () as usize;
    functions[0x208 / 8] = field as *const () as usize;
    // `GetObjectByName`
    functions[0x170 / 8] = field as *const () as usize;
    let object = || {
        let mut object = Memory::new();
        object.set(0, functions.as_ptr());
        object
    };
    let mut random = Random::new(9);
    for round in 0..2000 {
        let body = object();
        let mut kept = Vec::new();
        let mut hooks = Vec::new();
        for _ in 0..random.below(5) {
            let [mut look, mut model, node] = [(); 3].map(|()| object());
            let (is_attached, has_node) = (random.below(4) != 0, random.below(2) == 0);
            let is_glow = random.below(2) == 0;
            model.set(0x18, if has_node { node.address() } else { 0 });
            look.set(0x10, is_attached);
            look.set(0x18, if is_glow { body.address() } else { model.address() });
            let hangs_on = if has_node { node.address() } else { model.address() };
            // The place stands for the object, by its number.
            let at = Transform { translation: Vec3::X * kept.len() as f32, ..Transform::IDENTITY };
            hooks.push(match (is_attached, is_glow) {
                (false, _) => Hook::Waits,
                (true, true) => Hook::Body,
                (true, false) => Hook::Model(at),
            });
            kept.push((look, model, node, hangs_on));
        }
        *LOOKS.lock().unwrap() = kept.iter().map(|(look, ..)| look.address()).collect();
        // SAFETY: the signature of the function.
        let theirs =
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(FIND)(0, body.address()) };
        let ours = place(hooks).map_or(0, |place| kept[place.translation.x as usize].3);
        assert_eq!(ours, theirs, "round {round}");
    }
}
