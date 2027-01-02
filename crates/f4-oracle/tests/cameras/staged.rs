//! The view for shots of V.A.T.S.: the game's own `VATSCameraState` with its rig of balls that look for walls.

use f4_gameplay::camera::shot::{Anchor, Part, Person};

use super::{
    shots::{CONTEXT, node},
    *,
};

/// What the stand-ins answer.
#[derive(Debug, Default)]
struct Answers {
    /// Each node with the address of the one whose it is.
    owners: Vec<(usize, usize)>,
    /// How somebody who cannot walk stands.
    orientation: Option<Mat3>,
    /// How much of the way was free for each ball.
    balls: Vec<f32>,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers<R>(action: impl FnOnce(&mut Answers) -> R) -> R {
    action(ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

mod answer {
    use super::*;

    pub extern "win64" fn owner(node: usize) -> usize {
        answers(|answers| answers.owners.iter().find(|(address, _)| *address == node).map_or(0, |&(_, owner)| owner))
    }
    pub extern "win64" fn is_immobile(_: usize) -> bool {
        answers(|answers| answers.orientation.is_some())
    }
    pub extern "win64" fn orientation(_: usize, out: &mut [[f32; 4]; 3]) {
        let Some(turn) = answers(|answers| answers.orientation) else { return };
        *out = [turn.x_axis, turn.y_axis, turn.z_axis].map(|axis| axis.extend(0.0).to_array());
    }
    pub extern "win64" fn filter(person: &Memory, out: &mut u32) -> *const u32 {
        *out = person.get::<u32>(own::HANDLE) << 16;
        out
    }
    /// Makes a request for a ball: just a copy of what it is about, as the game soon uses that place again.
    pub unsafe extern "win64" fn request(out: *mut [usize; 9], query: *const [u32; 24]) -> *mut [usize; 9] {
        // SAFETY: the game passes places for both, and its request is as large as this.
        unsafe {
            let copy = Box::leak(Box::new(query.read()));
            out.write([ptr::from_ref(copy).addr(), 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        out
    }
    pub unsafe extern "win64" fn ask(out: *mut u64, request: *const *const u8) -> *mut u64 {
        // SAFETY: the places of the filter, the shape with its radius, and the vectors in the copy from above.
        let (filter, radius, from, way) = unsafe {
            let query = *request;
            let read = |offset: usize| query.byte_add(offset).cast::<Vec3>().read_unaligned() * METER;
            let shape = query.byte_add(0x20).cast::<*const f32>().read();
            (query.byte_add(0xc).cast::<u32>().read(), shape.byte_add(0x14).read() * METER, read(0x30), read(0x40))
        };
        let world = stage(|stage| stage.world.without_wall_of(filter >> 16));
        let free = world.stop(from, from + way, radius).map_or(1.0, |stop| (stop - from).length() / way.length());
        answers(|answers| {
            answers.balls.push(free);
            // SAFETY: the game passes a place for the number of its request.
            unsafe { *out = answers.balls.len() as u64 - 1 };
        });
        out
    }
    /// Gives the result of a ball: the free part of its way. All are there in the next frame.
    pub extern "win64" fn result(number: &u64, out: &mut f32) -> u32 {
        *out = answers(|answers| answers.balls[*number as usize]);
        1
    }
    pub extern "win64" fn has_hit(result: &f32) -> bool {
        *result < 1.0
    }
    pub unsafe extern "win64" fn collect(result: &f32, collector: *mut u8) {
        // SAFETY: the place for the free part in the game's collector.
        unsafe { collector.add(0x40).cast::<f32>().write(*result) };
    }
}

const FOR_VATS: [(usize, *const c_void); 10] = [
    (0x1_4282_01f0, nothing as *const c_void),
    (0x1_4040_8580, answer::owner as *const c_void),
    (0x1_40da_75a0, answer::is_immobile as *const c_void),
    (0x1_4040_8790, answer::orientation as *const c_void),
    (0x1_40d9_61b0, answer::filter as *const c_void),
    (0x1_41db_ee40, answer::request as *const c_void),
    (0x1_41db_cc70, answer::ask as *const c_void),
    (0x1_41db_cea0, answer::result as *const c_void),
    (0x1_41db_f500, answer::has_hit as *const c_void),
    (0x1_41db_f620, answer::collect as *const c_void),
];

const START_VATS: usize = 0x1_4124_aa30;
const STOP_VATS: usize = 0x1_4124_ab50;

/// What the game knows of a shot.
struct GameShot {
    context: &'static mut Memory,
    form: &'static mut Memory,
    /// What the shot is at, and what it looks at: of the stranger or not.
    nodes: [&'static mut Memory; 3],
    /// What holds the shot for V.A.T.S.
    holder: &'static mut Memory,
}

impl GameShot {
    fn new(both: &Both<'_>) -> Self {
        let [context, form, holder] = [(); 3].map(|()| kept(Memory::new()));
        let nodes = [(); 3].map(|()| node(both.game));
        // SAFETY: the address of the pointer to what the shots remember.
        unsafe { *both.game.global(CONTEXT) = context.address() };
        answers(|answers| {
            *answers = Answers {
                owners: vec![(nodes[0].address(), both.people[STRANGER as usize].address())],
                ..Answers::default()
            }
        });
        Self { context, form, nodes, holder }
    }

    /// Makes up a shot, and tells both sides.
    fn show(&mut self, both: &mut Both<'_>, walk: &mut Walk, is_mounted: bool) {
        let middle = both.now.people[0].position;
        let feet = middle + Vec3::new(50.0, 20.0, 0.0);
        let places = [walk.vector(30.0) + Vec3::Z * 50.0, walk.vector(150.0), walk.vector(300.0)].map(|at| middle + at);
        for (node, place) in self.nodes.iter_mut().zip(places) {
            node.set(0xa0, place);
        }
        both.people[STRANGER as usize].set(POSITION, feet);
        let orientation = is_mounted.then(|| Mat3::from_rotation_x(0.8));
        answers(|answers| answers.orientation = orientation);
        let person = Person { position: feet, up: orientation.map(|turn| turn.z_axis), ..Person::default() };
        // Sometimes the shot is not at somebody, or at nothing, or looks at nothing.
        let (at, looks_at) = (both.now.clock / 700 % 5, both.now.clock / 1100 % 4);
        let stands_at = match at {
            0 => None,
            1 => Some((Anchor::Part { owner: key(STRANGER), part: Part::LookAt }, places[1], None)),
            _ => Some((Anchor::Part { owner: key(STRANGER), part: Part::Torso }, places[0], Some(person))),
        };
        let looks_at = (looks_at != 0).then_some(places[2]);
        let addresses = self.nodes.each_ref().map(|node| node.address());
        let index = if at == 1 { 1 } else { 0 };
        self.context.set(0xd0, if stands_at.is_some() { addresses[index] } else { 0 });
        self.context.set(0xe0, if looks_at.is_some() { addresses[2] } else { 0 });
        let angles = walk.vector(10.0);
        self.context.set(0x98, angles);
        let position = middle + Vec3::new(-120.0, 90.0, 110.0) + walk.vector(20.0);
        both.state(2).set(0x3c, position);
        both.now.shot = Some(Staged {
            position: Some(position),
            target: looks_at.unwrap_or(Vec3::ZERO),
            angles: angles * 1f32.to_radians(),
            stands_at,
            looks_at,
            is_event: false,
            is_steered: false,
            width: (at == 2).then_some(50.0),
        });
        // `BGSCameraShot::Update` would say how wide one sees.
        both.theirs.set(0x168, if at == 2 { 50.0 } else { both.settings.widths.world });
        self.holder.set(0x18, self.form.address());
        both.vats.set(0x48, self.holder.address());
    }

    /// Takes the shot away, so that V.A.T.S. only has somebody to look at.
    fn hide(&mut self, both: &mut Both<'_>) {
        let player = both.now.people[0];
        both.now.shot = None;
        both.now.watched = player.position + Vec3::Z * player.eye_height;
        both.vats.set(0x98, both.people[PLAYER as usize].address());
        self.holder.set(0x18, 0usize);
        both.vats.set(0x48, self.holder.address());
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn shots_of_vats() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_VATS, |game| {
        let mut shot = None;
        let mut seen = 0;
        compare_in(game, 30, 300, 1e-3, |both, walk, frame| {
            if frame == 0 {
                shot = Some(GameShot::new(both));
            }
            let Some(shot) = &mut shot else { return };
            if frame % 50 == 0 {
                walk.build(&mut both.now);
            }
            match frame % 100 {
                5 if frame > 100 => both.show_third_person(),
                10 => {
                    both.now.is_vats_on = true;
                    both.both(START_VATS, [0; 2], |ours, settings, around| {
                        ours.start_shots(settings, around, View::Vats);
                    });
                }
                90 => {
                    both.both(STOP_VATS, [0; 2], Camera::come_back);
                    both.now.is_vats_on = false;
                }
                _ => {}
            }
            if both.ours.view() == View::Vats {
                seen += 1;
                if (40..50).contains(&(frame % 100)) {
                    shot.hide(both);
                } else {
                    shot.show(both, walk, frame % 200 > 100);
                }
            }
        });
        assert!(seen > 2000, "{seen} frames in V.A.T.S.");
    });
}
