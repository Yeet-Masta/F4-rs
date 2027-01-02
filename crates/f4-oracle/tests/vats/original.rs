//! The game's own V.A.T.S., with functions that answer from the [`World`](super::world::World) in place of the rest of
//! the game.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_char, c_void},
    sync::atomic::Ordering::Relaxed,
};

use f4_forms::{Form, FormId, Link, camera::CameraPath};
use f4_gameplay::{
    camera::View,
    vats::{
        command::{Aim, Command, State},
        news::Mark,
        stage::{Action, Order, Picture, Sound, Spot},
    },
};
use f4_oracle::{
    game::Game,
    records::GameForm,
    shading::{Memory, nothing},
};
use glam::Vec3;

use super::{
    functions, kept,
    layout::{self, command, context},
    owned::owned,
    perks::{self, ASK_PERKS},
    set_player,
    world::{LIMBS, PEOPLE, PLAYER, Person, SHOTS, STRANGER, Said, Way, World, action_number, key, shot_key},
};

/// Somebody or something has its class, its place, its health and so on here.
mod person {
    pub const COUNT: usize = 0x28;
    pub const TYPE: usize = 0x1a;
    pub const VALUES: usize = 0x58;
    pub const POSITION: usize = 0xd0;
    pub const STATE: usize = 0x128;
    pub const SWING: usize = 0x130;
    pub const HANDS: usize = 0x134;
    pub const PROCESS: usize = 0x300;
}

/// More than the game ever gives back.
const MANY: u32 = 1_000_000;
/// Where a node is in the world.
const PLACE_OF_NODE: usize = 0xa0;
/// The flags of a projectile.
const FLAGS_OF_SHOT: usize = 0x260;
/// What a picture has in its middle.
const CENTER: usize = 0x18;
/// Stands for the picture of a critical hit, and for the perk of the Mysterious Stranger.
const CRITICAL_PICTURE: usize = 0x77;
const STRANGER_PERK: usize = 0x78;
/// Stands for the action that ends an attack at once.
const RESET: usize = 0x2_0000;
/// Stands for actions, by their number.
const ACTIONS: usize = 0x1_0000;

/// What the stand-ins know.
struct Scene {
    world: World,
    said: Vec<Said>,
    people: Vec<&'static mut Memory>,
    weapons: Vec<&'static mut Memory>,
    shots: Vec<&'static mut Memory>,
    nodes: Vec<(Spot, &'static mut Memory)>,
    /// What the shot is at, and what it looks at.
    spots: [usize; 2],
    camera: &'static mut Memory,
    picture: &'static mut Memory,
    /// The request for a way, whether it is for any place near, its goal, and its reach.
    request: &'static mut Memory,
    is_any_place: bool,
    goal: (Option<usize>, Vec3),
    reach: f32,
    solution: &'static mut Memory,
    warp: Vec3,
    searches: bool,
    has_visited: bool,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static PATHS: RefCell<Vec<(FormId, usize)>> = const { RefCell::new(Vec::new()) };
    static VATS: Cell<usize> = const { Cell::new(0) };
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| action(scene.as_mut().expect("there is a scene")))
}

pub fn say(said: Said) {
    let count = scene(|scene| {
        scene.said.push(said);
        scene.said.len()
    });
    if count > 1000 {
        scene(|scene| eprintln!("there is no end: {:?}", &scene.said[950..]));
        std::process::abort();
    }
}

fn order(order: Order) {
    say(Said::Order(order));
}

impl Scene {
    fn who(&self, address: usize) -> usize {
        self.people.iter().position(|person| person.address() == address).expect("somebody of this world")
    }

    fn maybe_who(&self, address: usize) -> Option<usize> {
        (address != 0).then(|| self.who(address))
    }

    fn person(&self, address: usize) -> &Person {
        &self.world.people[self.who(address)]
    }

    fn node(&self, spot: Spot) -> usize {
        self.nodes.iter().find(|(other, _)| *other == spot).expect("a node of this world").1.address()
    }

    fn spot(&self, node: usize) -> Option<Spot> {
        (node != 0).then(|| self.nodes.iter().find(|(_, memory)| memory.address() == node).expect("a node").0)
    }

    fn node_if_there(&self, spot: Spot) -> usize {
        if self.world.exists(spot) { self.node(spot) } else { 0 }
    }

    fn shot(&self, address: usize) -> usize {
        self.shots.iter().position(|shot| shot.address() == address).expect("something that flies")
    }
}

/// Who has an address.
pub fn who_of(address: usize) -> usize {
    scene(|scene| scene.who(address))
}

/// The address of somebody, or 0.
pub fn address_of(who: Option<usize>) -> usize {
    who.map_or(0, |who| scene(|scene| scene.people[who].address()))
}

/// The health of somebody by their address.
pub fn health_of(address: usize) -> f32 {
    scene(|scene| scene.person(address).body.health)
}

/// Changes what the game has of somebody.
pub fn change(who: usize, action: impl FnOnce(&mut Memory)) {
    scene(|scene| action(scene.people[who]));
}

/// An action by its number in the original.
fn action(number: usize) -> Action {
    match number {
        37 => Action::Attack,
        39 => Action::EndAttack,
        59 => Action::PowerAttack,
        62 => Action::Kill,
        108 => Action::Reload,
        110 => Action::Sight,
        113 => Action::Fire,
        114 => Action::FireCharged,
        115 => Action::HoldCharge,
        116 => Action::FireOn,
        143 => Action::ChargeGun,
        _ => panic!("the game wants the action {number}"),
    }
}

fn number_of(action: Action) -> usize {
    (0..200)
        .find(|&number| {
            matches!(number, 37 | 39 | 59 | 62 | 108 | 110 | 113..=116 | 143) && self::action(number) == action
        })
        .unwrap()
}

/// What a command costs is undefined in the game if it has no shots to begin with, and 0 here.
fn defined(number: f32) -> f32 {
    if number.is_nan() { 0.0 } else { number }
}

/// What the game calls of others. All get what the originals get, as far as they look at it.
mod stand_ins {
    use super::*;

    pub extern "win64" fn yes() -> bool {
        true
    }
    pub unsafe extern "win64" fn resolve(handle: &u32, out: &mut usize) -> bool {
        *out = scene(|scene| match *handle {
            0 => 0,
            number if scene.world.people[number as usize - 1].is_gone => 0,
            number => scene.people[number as usize - 1].address(),
        });
        *out != 0
    }
    pub extern "win64" fn handle(person: usize, out: &mut u32) -> *const u32 {
        *out = scene(|scene| scene.who(person)) as u32 + 1;
        out
    }
    pub extern "win64" fn weapon(person: usize, out: &mut [usize; 2], _: usize) -> *const [usize; 2] {
        *out = scene(|scene| {
            let who = scene.who(person);
            [if scene.world.people[who].weapon.is_some() { scene.weapons[who].address() } else { 0 }, 0]
        });
        out
    }
    pub extern "win64" fn hands(_: usize, out: &mut [usize; 2]) -> *const [usize; 2] {
        *out = [scene(|scene| scene.weapons[PEOPLE].address()), 0];
        out
    }
    pub extern "win64" fn equip_index(_: usize, out: &mut u32, _: usize) -> *const u32 {
        *out = 0;
        out
    }
    pub extern "win64" fn reach(person: usize, _: usize) -> f32 {
        scene(|scene| scene.person(person).reach)
    }
    pub extern "win64" fn shot_seconds(weapon: usize, _: usize) -> f32 {
        handling(weapon).shot_seconds
    }
    pub extern "win64" fn shots_per_second(weapon: usize, _: usize) -> f32 {
        handling(weapon).shots_per_second
    }
    pub extern "win64" fn bolt_seconds(weapon: usize, _: usize) -> f32 {
        handling(weapon).bolt_seconds
    }
    fn handling(weapon: usize) -> f4_gameplay::vats::stage::Handling {
        scene(|scene| {
            let who = scene.weapons.iter().position(|other| other.address() == weapon).unwrap();
            scene.world.people[who].weapon.unwrap()
        })
    }
    pub extern "win64" fn loaded(_: usize, _: u32) -> u32 {
        scene(|scene| scene.world.bullets.loaded)
    }
    pub extern "win64" fn ammo(_: usize, _: u32) -> usize {
        /// The byte with the flag of bullets that nobody has to have, and the flag.
        const IS_FREE: (usize, u8) = (0x16c, 2);
        let Some(total) = scene(|scene| scene.world.bullets.total) else { return 0 };
        let mut ammo = Memory::new();
        ammo.set(IS_FREE.0, if total == u32::MAX { IS_FREE.1 } else { 0 });
        // Small, and only for a moment.
        thread_local!(static AMMO: RefCell<Option<Box<Memory>>> = const { RefCell::new(None) });
        let address = ammo.address();
        AMMO.set(Some(ammo));
        address
    }
    /// The one who was hit, and the one who did it.
    pub extern "win64" fn hit_person(event: &[usize; 2]) -> usize {
        event[0]
    }
    pub extern "win64" fn hit_by(event: &[usize; 2]) -> usize {
        event[1]
    }
    pub extern "win64" fn total() -> u32 {
        scene(|scene| scene.world.bullets.total.unwrap_or(0))
    }
    pub extern "win64" fn cost_of_action() -> f32 {
        scene(|scene| scene.world.reload_cost)
    }
    pub extern "win64" fn first_swing(person: usize, _: u32) -> u32 {
        scene(|scene| scene.person(person).first_swing.into())
    }
    pub extern "win64" fn is_attacking(person: usize, _: u32) -> bool {
        scene(|scene| scene.person(person).is_attacking)
    }
    pub extern "win64" fn attack_action(person: usize) -> usize {
        const NONE: usize = 394;
        scene(|scene| scene.person(person).attack).map_or(NONE, number_of)
    }
    pub extern "win64" fn is_paired(_: usize, handle: &u32) -> bool {
        scene(|scene| scene.world.people[*handle as usize - 1].is_paired)
    }
    pub extern "win64" fn leader(_: usize, out: &mut u32, handle: &u32) -> *const u32 {
        // Without a target, nobody is asked about.
        let who = (*handle as usize).checked_sub(1);
        *out = who.and_then(|who| scene(|scene| scene.world.people[who].leader)).map_or(0, |leader| leader as u32 + 1);
        out
    }
    pub extern "win64" fn is_sneaking(person: usize) -> bool {
        scene(|scene| scene.person(person).sneaks)
    }
    pub extern "win64" fn notice(person: usize, _: usize) -> i32 {
        scene(|scene| scene.person(person).notice)
    }
    pub extern "win64" fn health(person: usize) -> f32 {
        scene(|scene| scene.person(person).body.health)
    }
    pub extern "win64" fn health_part(person: usize) -> f32 {
        scene(|scene| scene.person(person).body.health_part)
    }
    pub extern "win64" fn alpha(person: usize) -> f32 {
        scene(|scene| scene.person(person).body.alpha)
    }
    pub extern "win64" fn set_alpha(person: usize, alpha: f32) {
        let who = key(scene(|scene| scene.who(person)));
        order(if alpha == 0.0 { Order::CallStranger(who) } else { Order::ShowStranger(who) });
    }

    // What people do.
    pub extern "win64" fn is_dead(person: usize, _: bool) -> bool {
        scene(|scene| scene.person(person).body.is_dead)
    }
    pub extern "win64" fn floats(person: usize) -> bool {
        scene(|scene| scene.person(person).body.floats)
    }
    pub extern "win64" fn model(person: usize) -> usize {
        scene(|scene| scene.node_if_there(Spot::Target(key(scene.who(person)))))
    }
    pub extern "win64" fn body(person: usize, _: bool) -> usize {
        scene(|scene| scene.node(Spot::Attacker(key(scene.who(person)))))
    }
    pub extern "win64" fn weapon_node(_: usize, person: usize) -> usize {
        scene(|scene| scene.node_if_there(Spot::Weapon(key(scene.who(person)))))
    }
    pub extern "win64" fn torso(process: usize) -> usize {
        scene(|scene| scene.node_if_there(Spot::Torso(key(scene.who(process)))))
    }
    pub extern "win64" fn half_size(person: usize, out: &mut [f32; 4]) -> *const [f32; 4] {
        *out = [0.0, scene(|scene| scene.person(person).body.half_length), 0.0, 0.0];
        out
    }
    pub extern "win64" fn draw(person: usize, draws: bool) {
        order(Order::Draw(key(scene(|scene| scene.who(person))), draws));
    }
    pub extern "win64" fn disable(person: usize) {
        let (who, has_visited) = scene(|scene| (scene.who(person), std::mem::take(&mut scene.has_visited)));
        order(Order::DismissStranger(key(who), has_visited));
    }
    pub extern "win64" fn visit() {
        scene(|scene| scene.has_visited = true);
    }
    pub extern "win64" fn link(person: usize, target: usize, _: usize) {
        if target != 0 {
            let [who, target] = scene(|scene| [person, target].map(|person| key(scene.who(person))));
            order(Order::SendStranger(who, target));
        }
    }
    pub extern "win64" fn move_to(_: usize, place: &Vec3, _: bool) {
        scene(|scene| scene.warp = *place);
    }
    pub extern "win64" fn face(person: usize, target: usize) {
        let (who, target, to) = scene(|scene| (scene.who(person), scene.who(target), scene.warp));
        order(Order::Warp { who: key(who), to, target: key(target) });
    }
    pub extern "win64" fn interrupt(person: usize) {
        order(Order::InterruptAttack(key(scene(|scene| scene.who(person)))));
    }
    pub extern "win64" fn aim(person: usize, node: &usize, strikes: bool) {
        let (who, spot) = scene(|scene| (scene.who(person), scene.spot(*node).unwrap()));
        order(Order::Turn(key(who), spot, strikes));
    }
    pub extern "win64" fn cast(target: usize, spell: usize, by: usize, _: usize) {
        let [target, by] = scene(|scene| [target, by].map(|person| key(scene.who(person))));
        order(Order::Cast { spell: Link::new(FormId(spell as u32)), target, by });
    }
    pub extern "win64" fn calm_face(person: usize) {
        order(Order::CalmFace(key(scene(|scene| scene.who(person)))));
    }

    // Values of people.
    pub extern "win64" fn actor_values() -> usize {
        static VALUES: [usize; 0x200] = [0; 0x200];
        VALUES.as_ptr().addr()
    }
    pub extern "win64" fn value(values: usize, _: usize) -> f32 {
        health(values - person::VALUES)
    }
    pub extern "win64" fn spend(values: usize, _: u32, _: usize, amount: f32) {
        let who = scene(|scene| scene.who(values - person::VALUES));
        order(Order::Spend(key(who), defined(-amount)));
    }
    pub extern "win64" fn restore() {
        order(Order::RestoreActionPoints);
    }

    // Actions.
    pub extern "win64" fn default_objects() -> usize {
        static ALL: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
        // The list of them begins after some other fields.
        ALL.get_or_init(|| (0..0x200).map(|place: usize| ACTIONS + place.saturating_sub(4)).collect()).as_ptr().addr()
    }
    pub extern "win64" fn reset_action() -> usize {
        RESET
    }
    pub extern "win64" fn act(person: usize, number: usize, _: usize) -> bool {
        say(Said::Animate(scene(|scene| scene.who(person)), None, action(number), false));
        true
    }
    pub extern "win64" fn act_at_once(person: usize, form: usize, _: usize) -> bool {
        assert_eq!(form, RESET);
        say(Said::Animate(scene(|scene| scene.who(person)), None, Action::ResetAttack, false));
        true
    }
    pub extern "win64" fn process(data: &Memory) -> bool {
        const TRIES: u32 = 1;
        let [person, target, form]: [usize; 3] = data.get(8);
        let tries = data.get::<u32>(0x58) == TRIES;
        let action = action(form - ACTIONS);
        let (who, target) = scene(|scene| (scene.who(person), scene.maybe_who(target)));
        say(Said::Animate(who, target, action, tries));
        scene(|scene| scene.world.animates(action, tries))
    }
    /// How old an event in the animation of somebody is, and the animation itself.
    pub unsafe extern "win64" fn event(
        person: &usize,
        name: *const *const c_char,
        at: &mut f32,
        age: &mut f32,
    ) -> bool {
        const HIT: usize = 0x1_458d_50a8;
        const RELOAD_END: usize = 0x1_458d_53c8;
        let person = scene(|scene| scene.person(*person).clone());
        let (time, out) = match name.addr() {
            HIT => (person.blow_in, at),
            RELOAD_END => (person.bolt_age, age),
            _ => {
                // SAFETY: the stand-in for texts below puts the address of the text there.
                assert_eq!(unsafe { CStr::from_ptr(*name) }, c"KillActor");
                (person.kill_in, at)
            }
        };
        if let Some(time) = time {
            *out = time;
        }
        time.is_some()
    }
    pub extern "win64" fn text<'a>(out: &'a mut *const c_char, text: *const c_char) -> &'a *const c_char {
        *out = text;
        out
    }
    pub extern "win64" fn empty_text(out: &mut usize) -> *const usize {
        *out = 0;
        out
    }

    // Commands.
    pub extern "win64" fn no_hit(hit: *mut u8) {
        // SAFETY: a hit is a part of a command, and has its flags there.
        unsafe { hit.add(command::HIT - 0x20).cast::<u32>().write(0) };
    }
    pub extern "win64" fn foresee(hit: *mut u8, _: usize) {
        say(Said::Foresee);
        // SAFETY: as above.
        unsafe { hit.add(command::HIT - 0x20).cast::<u32>().write(scene(|scene| scene.world.hit.bits())) };
    }
    pub extern "win64" fn attack_data() -> usize {
        static NOTHING: [usize; 4] = [0; 4];
        NOTHING.as_ptr().addr()
    }
    pub extern "win64" fn tell() {
        order(Order::Tell);
    }
    pub unsafe extern "win64" fn change_mode(_: usize, event: &[u32; 2]) {
        /// Whoever shows feelings hears of it.
        const CALM_DOWN: usize = 0x1_409d_d800;
        // SAFETY: the signature of `VATSFaceEmotionManager::ProcessEvent`, which only looks at the event.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, &[u32; 2]) -> i32>(CALM_DOWN)(0, event);
        }
    }

    // The meter.
    pub extern "win64" fn charge_meter() {
        order(Order::ChargeMeter);
    }
    pub extern "win64" fn fill_meter(_: f32, fills: bool) {
        assert!(fills);
        order(Order::FillMeter);
    }
    pub extern "win64" fn spend_meter() {
        order(Order::SpendMeter);
    }

    // Menus, sounds and time.
    pub extern "win64" fn time(_: usize, factor: f32, _: bool) {
        order(Order::Time(factor));
    }
    pub unsafe extern "win64" fn play(name: *const c_char) -> usize {
        // SAFETY: the game gives a text.
        let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
        let sounds = [Sound::CameraIn, Sound::CameraOut, Sound::Stranger, Sound::StrangerKills, Sound::StrangerPerk];
        order(Order::Play(sounds.into_iter().find(|sound| sound.name() == name).unwrap()));
        0
    }
    pub extern "win64" fn begin() {
        order(Order::Begin);
    }
    pub extern "win64" fn end() {
        order(Order::End);
    }
    pub extern "win64" fn show_death() {
        order(Order::ShowDeath);
    }
    pub extern "win64" fn scope(_: usize, message: u32, _: u32) {
        const SHOW: u32 = 1;
        order(Order::Scope(message == SHOW));
    }
    pub extern "win64" fn close_menu() {
        order(Order::CloseMenu);
    }
    pub extern "win64" fn is_menu_open() -> bool {
        scene(|scene| scene.world.is_menu_open)
    }
    pub extern "win64" fn may_go_on() -> bool {
        scene(|scene| scene.world.may_go_on)
    }

    // The camera.
    pub extern "win64" fn choose_path(_: usize, attacker: usize, target: usize, _: usize) -> usize {
        let (attacker, target, path) = scene(|scene| (scene.who(attacker), scene.maybe_who(target), scene.world.path));
        say(Said::ChoosePath(attacker, target));
        path.map_or(0, address_of_path)
    }
    pub extern "win64" fn begin_shot(shot: &Memory, attacker: usize, target: usize, seconds: f32) {
        let id = shot.get::<u32>(0x14);
        let (attacker, target) = scene(|scene| (scene.maybe_who(attacker), scene.maybe_who(target)));
        say(Said::BeginShot(id, attacker, target, seconds));
        scene(|scene| scene.camera.set(0xf8, usize::from(scene.world.has_model(Link::new(FormId(id))))));
    }
    pub extern "win64" fn end_shot() {
        order(Order::EndShot);
        scene(|scene| {
            scene.spots = [0; 2];
            scene.camera.set(0xf8, 0usize);
        });
    }
    pub extern "win64" fn stand_at(_: usize, node: usize) {
        let spot = scene(|scene| {
            scene.spots[0] = node;
            scene.spot(node)
        });
        order(Order::StandAt(spot));
    }
    pub extern "win64" fn look_at(_: usize, node: usize) {
        let spot = scene(|scene| {
            scene.spots[1] = node;
            scene.spot(node)
        });
        order(Order::LookAt(spot));
    }
    pub extern "win64" fn stands_at() -> usize {
        scene(|scene| scene.spots[0])
    }
    pub extern "win64" fn looks_at() -> usize {
        scene(|scene| scene.spots[1])
    }
    pub extern "win64" fn move_shot(_: usize, seconds: f32, _: usize) {
        order(Order::MoveShot(seconds));
    }
    pub extern "win64" fn forget_shots() {
        order(Order::ForgetShots);
    }
    pub extern "win64" fn new_path() {
        order(Order::NewPath);
    }
    pub extern "win64" fn keep_width(changes: bool) {
        assert!(!changes);
        order(Order::KeepWidth);
    }
    pub extern "win64" fn eye(_: usize, out: &mut Vec3, _: bool) {
        *out = scene(|scene| scene.world.eye);
    }
    pub extern "win64" fn first_person() {
        order(Order::View(View::FirstPerson));
    }
    pub extern "win64" fn camera_of_vats() {
        order(Order::View(View::Vats));
    }
    pub extern "win64" fn place_camera(_: usize, place: &Vec3) {
        order(Order::PlaceCamera(*place));
    }
    pub extern "win64" fn picture(form: usize, _: f32, _: usize) -> usize {
        if form == CRITICAL_PICTURE {
            order(Order::Picture(Picture::Critical));
            return 0;
        }
        show_picture(form);
        if form == 0 { 0 } else { scene(|scene| scene.picture.address()) }
    }
    pub extern "win64" fn blend_picture(_: usize, form: usize, _: f32, _: f32, _: usize) {
        show_picture(form);
    }
    fn show_picture(form: usize) {
        order(Order::Picture(Picture::Shot((form != 0).then(|| Link::new(FormId(form as u32))))));
    }
    pub extern "win64" fn end_picture() {
        order(Order::Picture(Picture::EndShot));
    }
    pub extern "win64" fn light(_: usize, place: &Vec3, target: &usize) {
        let target = key(scene(|scene| scene.who(*target)));
        order(Order::Light(*place, target));
    }

    // What flies.
    pub extern "win64" fn speed(shot: usize) -> f32 {
        scene(|scene| scene.world.shots[scene.shot(shot)].flying.speed)
    }
    pub extern "win64" fn model_of_shot(shot: usize) -> usize {
        scene(|scene| scene.node_if_there(Spot::Projectile(shot_key(scene.shot(shot)))))
    }
    pub extern "win64" fn hide_tracer(shot: usize) {
        order(Order::HideTracer(shot_key(scene(|scene| scene.shot(shot)))));
    }
    pub extern "win64" fn show_trail(shot: usize, _: bool) {
        order(Order::ShowTrail(shot_key(scene(|scene| scene.shot(shot)))));
    }

    // Ways.
    pub extern "win64" fn location(_: usize, out: usize, place: &Vec3, target: usize) -> usize {
        scene(|scene| scene.goal = (scene.maybe_who(target), *place));
        out
    }
    pub extern "win64" fn way_near() -> usize {
        scene(|scene| {
            scene.is_any_place = false;
            scene.request.address()
        })
    }
    pub extern "win64" fn way_to_any_place() -> usize {
        scene(|scene| {
            scene.is_any_place = true;
            scene.request.address()
        })
    }
    pub extern "win64" fn ask_for_way(_: usize, _: usize, _: usize, reach: f32) {
        scene(|scene| scene.reach = reach);
    }
    pub extern "win64" fn look_for_way(_: usize, person: usize, _: usize) -> bool {
        const LEAST_AND_MOST: usize = 0x178;
        scene(|scene| {
            let near =
                if scene.is_any_place { scene.request.get(LEAST_AND_MOST) } else { [scene.reach, scene.goal.1.z] };
            let who = scene.who(person);
            scene.said.push(Said::LookForWay(who, scene.goal.0, near));
            scene.searches |= scene.world.finds_ways;
            scene.world.finds_ways
        })
    }
    pub extern "win64" fn found_way(_: usize, out: &mut usize) -> bool {
        scene(|scene| {
            if !scene.searches {
                return true;
            }
            scene.searches = matches!(scene.world.way, Way::Pending);
            if let Way::Found { .. } = scene.world.way {
                scene.solution.set(0, MANY);
                *out = scene.solution.address();
            }
            !scene.searches
        })
    }
    pub extern "win64" fn length() -> f32 {
        scene(|scene| if let Way::Found { length, .. } = scene.world.way { length } else { 0.0 })
    }
    pub extern "win64" fn point(_: usize, _: f32, _: f32, _: bool, _: usize, out: &mut Vec3) -> bool {
        let point = scene(|scene| if let Way::Found { before_end, .. } = scene.world.way { before_end } else { None });
        if let Some(point) = point {
            *out = point;
        }
        point.is_some()
    }
    pub extern "win64" fn straight_way(_: usize, _: usize, target: usize, _: f32, out: &mut Vec3) -> bool {
        let point = scene(|scene| scene.world.straight_way);
        if let Some(point) = point {
            *out = point;
        }
        // Without a target, the game would fall here.
        point.is_some() || target == 0
    }
    pub extern "win64" fn ground(_: usize, _: usize, _: f32, _: f32, out: &mut f32) -> bool {
        let ground = scene(|scene| scene.world.ground);
        if let Some(ground) = ground {
            *out = ground;
        }
        ground.is_some()
    }
}

macro_rules! table {
    ($($address:literal $name:path),* $(,)?) => { &[ASK_PERKS, $(($address, $name as *const c_void)),*] };
}

/// What the game calls of itself beside V.A.T.S.
pub use stand_ins::{resolve, yes};

/// What the game calls of itself beside V.A.T.S.
pub const REPLACED: &[(usize, *const c_void)] = table![
    0x1_4000_ab60 stand_ins::resolve,
    0x1_4000_ac90 stand_ins::resolve,
    0x1_4041_1410 stand_ins::handle,
    0x1_40d8_9690 stand_ins::handle,
    0x1_40df_fd00 stand_ins::weapon,
    0x1_40df_fd80 stand_ins::hands,
    0x1_40df_fdd0 stand_ins::equip_index,
    0x1_410a_eac0 stand_ins::reach,
    0x1_4066_3400 stand_ins::shot_seconds,
    0x1_4034_d0b0 stand_ins::shots_per_second,
    0x1_4035_9760 stand_ins::bolt_seconds,
    0x1_40d8_ea40 stand_ins::loaded,
    0x1_40db_4ea0 stand_ins::ammo,
    0x1_4030_d110 stand_ins::total,
    0x1_4069_9290 stand_ins::cost_of_action,
    0x1_40e0_07c0 stand_ins::first_swing,
    0x1_40e0_0a20 stand_ins::is_attacking,
    0x1_40ca_5b80 stand_ins::attack_action,
    0x1_4081_1870 stand_ins::is_paired,
    0x1_4081_1f00 stand_ins::leader,
    0x1_4002_43e0 stand_ins::is_sneaking,
    0x1_40da_a580 stand_ins::notice,
    0x1_4047_e560 stand_ins::health,
    0x1_40d7_a290 stand_ins::health_part,
    0x1_40e1_0e10 stand_ins::alpha,
    0x1_40e1_0e30 stand_ins::set_alpha,
    0x1_40e7_0ef0 stand_ins::weapon_node,
    0x1_40e7_8540 stand_ins::torso,
    0x1_40d6_fdc0 nothing,
    0x1_40e9_6760 stand_ins::visit,
    0x1_4048_1020 stand_ins::link,
    0x1_40d7_2190 stand_ins::face,
    0x1_40d7_d980 nothing,
    0x1_40df_d2e0 stand_ins::interrupt,
    0x1_40fe_0090 stand_ins::aim,
    0x1_40e1_3ba0 stand_ins::cast,
    0x1_40db_94f0 stand_ins::calm_face,
    0x1_4043_4510 stand_ins::hit_person,
    0x1_4043_4560 stand_ins::hit_by,
    0x1_4006_b1f0 stand_ins::actor_values,
    0x1_4006_b2a0 stand_ins::default_objects,
    0x1_4080_2c70 stand_ins::reset_action,
    0x1_40e0_4f60 stand_ins::act,
    0x1_40e0_4fb0 stand_ins::act_at_once,
    0x1_40fe_7450 stand_ins::event,
    0x1_41b4_1d40 stand_ins::text,
    0x1_41b4_1ca0 stand_ins::empty_text,
    0x1_41b4_1e60 nothing,
    0x1_40fb_df70 stand_ins::no_hit,
    0x1_40fb_e050 stand_ins::foresee,
    0x1_40fb_fd70 nothing,
    0x1_40fb_def0 nothing,
    0x1_406a_4a90 nothing,
    0x1_40df_f920 stand_ins::attack_data,
    0x1_40fe_ccf0 stand_ins::tell,
    0x1_40fe_c9f0 stand_ins::change_mode,
    0x1_40fe_77b0 stand_ins::charge_meter,
    0x1_40fe_7690 stand_ins::fill_meter,
    0x1_40fe_7990 stand_ins::spend_meter,
    0x1_41b1_39a0 stand_ins::time,
    0x1_412b_e320 stand_ins::play,
    0x1_4082_f700 stand_ins::play,
    0x1_40ae_2b70 nothing,
    0x1_40a5_07a0 nothing,
    0x1_40ae_1ff0 stand_ins::begin,
    0x1_40ae_2030 nothing,
    0x1_4124_ab50 stand_ins::end,
    0x1_4124_ac10 stand_ins::show_death,
    0x1_4204_c1b0 nothing,
    0x1_4204_c870 nothing,
    0x1_4204_f590 stand_ins::scope,
    0x1_4204_cb90 stand_ins::close_menu,
    0x1_4204_2160 stand_ins::is_menu_open,
    0x1_41b2_0ce0 stand_ins::may_go_on,
    0x1_41b2_0d70 stand_ins::may_go_on,
    0x1_404a_1f20 nothing,
    0x1_404a_21f0 stand_ins::choose_path,
    0x1_404a_3100 stand_ins::begin_shot,
    0x1_404a_3510 stand_ins::end_shot,
    0x1_404a_3530 stand_ins::stand_at,
    0x1_404a_38a0 stand_ins::look_at,
    0x1_404a_4050 stand_ins::move_shot,
    0x1_404a_5480 stand_ins::stands_at,
    0x1_404a_54a0 stand_ins::looks_at,
    0x1_404a_54e0 nothing,
    0x1_404a_55c0 stand_ins::forget_shots,
    0x1_404a_55e0 stand_ins::new_path,
    0x1_404a_5600 stand_ins::keep_width,
    0x1_4124_9d70 stand_ins::eye,
    0x1_4124_a230 stand_ins::first_person,
    0x1_4124_ab10 stand_ins::camera_of_vats,
    0x1_4124_abb0 stand_ins::place_camera,
    0x1_4039_6840 stand_ins::picture,
    0x1_4039_6630 stand_ins::blend_picture,
    0x1_4039_6340 stand_ins::end_picture,
    0x1_4039_7d70 nothing,
    0x1_40fe_4ed0 stand_ins::light,
    0x1_40fc_e7d0 stand_ins::speed,
    0x1_40fc_eb10 stand_ins::hide_tracer,
    0x1_40fc_eb40 stand_ins::show_trail,
    0x1_4076_8700 stand_ins::location,
    0x1_4248_c5c0 nothing,
    0x1_4248_9fb0 nothing,
    0x1_4248_91f0 nothing,
    0x1_4248_91c0 nothing,
    0x1_4248_8da0 nothing,
    0x1_4248_9760 stand_ins::yes,
    0x1_4250_edb0 stand_ins::yes,
    0x1_424b_34d0 stand_ins::ground,
    0x1_424c_28b0 nothing,
    0x1_40d7_1b70 nothing,
    0x1_40d8_64d0 stand_ins::total,
    0x1_4077_b570 stand_ins::way_near,
    0x1_4078_e5e0 stand_ins::way_to_any_place,
    0x1_40da_ef70 stand_ins::ask_for_way,
    0x1_4000_c5a0 stand_ins::look_for_way,
    0x1_4000_c8f0 stand_ins::found_way,
    0x1_4249_d2e0 stand_ins::length,
    0x1_4249_df60 stand_ins::point,
    0x1_4076_9830 stand_ins::straight_way,
    // What concerns places, events and the picture of the player.
    0x1_403e_e090 nothing,
    0x1_4040_da90 nothing,
    0x1_4040_f290 nothing,
    0x1_40d7_7c50 nothing,
    0x1_40d5_e030 nothing,
    0x1_4034_a970 nothing,
    0x1_4034_a990 nothing,
    0x1_4043_56e0 nothing,
    0x1_4043_5710 nothing,
    0x1_4043_6010 nothing,
    0x1_4043_6040 nothing,
    0x1_40fc_9720 nothing,
    0x1_40fc_9730 nothing,
    0x1_40f4_35a0 nothing,
    0x1_40f4_3620 nothing,
    0x1_40fe_72b0 nothing,
    0x1_40fe_7350 nothing,
    0x1_40da_6600 stand_ins::yes,
];

/// Where the game has the paths of the plugins.
fn address_of_path(path: Link<CameraPath>) -> usize {
    PATHS.with_borrow(|paths| paths.iter().find(|(id, _)| *id == path.id).expect("a path of the plugins").1)
}

/// Lets the game read all paths and their shots.
fn read_paths(game: &Game) {
    /// Where a path has its first two shots, and a shot what it changes in the picture.
    const SHOTS_OF_PATH: usize = 0x28;
    const PICTURE: usize = 0x58;
    const NUMBER: usize = 0x14;

    let owned = owned();
    let read = |id: FormId| {
        let GameForm { address } = owned.read(game, id);
        // SAFETY: all forms have their number there.
        unsafe { ((address + NUMBER) as *mut u32).write(id.0) };
        address
    };
    let shots: Vec<_> = owned.forms.camera_shots.iter().map(|shot| (shot, read(shot.id))).collect();
    for (shot, address) in &shots {
        let picture = shot.data.image_modifier.map_or(0, |link| link.id.0 as usize);
        // SAFETY: the place of the link, which the game would set after reading all forms.
        unsafe { ((address + PICTURE) as *mut usize).write(picture) };
    }
    let paths = owned.forms.camera_paths.iter().map(|path: &Form<CameraPath>| {
        let address = read(path.id);
        let list = path.data.shots.iter().filter_map(|link| shots.iter().find(|(shot, _)| shot.id == link.id));
        let mut next = 0usize;
        let list: Vec<_> = list.map(|&(_, address)| address).collect();
        for (place, &shot) in list.iter().enumerate().rev() {
            let node = if place == 0 { address + SHOTS_OF_PATH } else { kept().address() };
            // SAFETY: a list has a form and the next part of the list.
            unsafe { (node as *mut [usize; 2]).write([shot, next]) };
            next = node;
        }
        if list.is_empty() {
            // SAFETY: as above.
            unsafe { ((address + SHOTS_OF_PATH) as *mut [usize; 2]).write([0; 2]) };
        }
        (path.id, address)
    });
    PATHS.set(paths.collect());
}

/// The game's side.
pub struct Theirs<'g> {
    pub game: &'g Game,
    pub vats: &'static mut Memory,
    context: &'static mut Memory,
}

/// What a command has, in numbers.
pub type Line = (u32, Option<usize>, Option<Aim>, u32, [u32; 5], [u32; 2], u16, u32);

impl<'g> Theirs<'g> {
    pub fn new(game: &'g Game, world: &World) -> Self {
        /// Where the game has V.A.T.S., the shots of cameras, the chance for the Stranger and their perk.
        const SINGLETON: usize = 0x1_458e_2a30;
        const SHOT_CONTEXT: usize = 0x1_436e_b8d0;
        const PERK: usize = 0x1_459d_c558;
        const CRITICAL: usize = 0x1_459d_c408;
        const HANDLE_OF_PLAYER: usize = 0x1_45aa_4390;
        const PROCESS: usize = 0x1_42c4_a2a8 + 0x28;
        const REQUEST: usize = 0x1_45ad_70e8;
        const MODE_OF_WAYS: usize = 0x1_45ad_7020;
        const PLACE_OF_WAY: usize = 0x1_45ad_70f8;

        PATHS.with_borrow(Vec::is_empty).then(|| read_paths(game));
        let of_people = functions(&[
            (0x280, nothing as *const c_void),
            (0x2d0, stand_ins::floats as *const c_void),
            (0x458, stand_ins::body as *const c_void),
            (0x460, stand_ins::model as *const c_void),
            (0x4a0, stand_ins::half_size as *const c_void),
            (0x510, nothing as *const c_void),
            (0x580, stand_ins::disable as *const c_void),
            (0x600, stand_ins::is_dead as *const c_void),
            (0x648, stand_ins::draw as *const c_void),
            (0x650, stand_ins::move_to as *const c_void),
            (0x7d8, nothing as *const c_void),
        ]);
        let of_values = functions(&[
            (0x8, stand_ins::value as *const c_void),
            (0x10, stand_ins::value as *const c_void),
            (0x30, stand_ins::spend as *const c_void),
            (0x40, stand_ins::restore as *const c_void),
        ]);
        let of_state = functions(&[(0x10, nothing as *const c_void)]);
        let of_shots = functions(&[(0x460, stand_ins::model_of_shot as *const c_void)]);
        let people: Vec<_> = (0..PEOPLE)
            .map(|_| {
                let person = kept();
                person.set(0, of_people);
                person.set(person::COUNT, MANY);
                person.set(person::VALUES, of_values);
                person.set(person::STATE, of_state);
                person.set(person::PROCESS, person.address());
                person
            })
            .collect();
        let shots = (0..SHOTS).map(|_| {
            let shot = kept();
            shot.set(0, of_shots);
            shot.set(person::COUNT, MANY);
            shot
        });
        let mut nodes = Vec::new();
        for who in (0..PEOPLE).map(key) {
            let aims = LIMBS.map(Some).into_iter().chain([None]).map(|part| Spot::Aim(Aim { at: who, part }));
            nodes.extend([Spot::Attacker(who), Spot::Weapon(who), Spot::Torso(who), Spot::Target(who)]);
            nodes.extend(aims);
        }
        nodes.extend((0..SHOTS).map(|shot| Spot::Projectile(shot_key(shot))));
        let nodes = nodes.into_iter().map(|spot| {
            let node = kept();
            node.set(8, MANY);
            (spot, node)
        });
        let [camera, picture, request, solution, vats, context] = [(); 6].map(|()| kept());
        request.set(0, functions(&[]));
        request.set(8, MANY);
        let chance = kept();
        set_player(game, people[PLAYER]);
        // SAFETY: the places of these in the image, and the function that `TESActionData` has for doing its action.
        unsafe {
            *game.global::<usize>(SINGLETON) = vats.address();
            *game.global::<usize>(SHOT_CONTEXT) = camera.address();
            *game.global::<usize>(PERK) = STRANGER_PERK;
            *game.global::<u32>(HANDLE_OF_PLAYER) = PLAYER as u32 + 1;
            *game.global::<usize>(CHANCE_OF_STRANGER) = chance.address();
            *game.global::<usize>(CRITICAL) = CRITICAL_PICTURE;
            *game.global::<*const c_void>(PROCESS) = stand_ins::process as *const c_void;
            *game.global::<usize>(REQUEST) = request.address();
            *game.global::<u8>(MODE_OF_WAYS) = 0;
            *game.global::<[f32; 3]>(PLACE_OF_WAY) = [f32::MAX; 3];
        }
        let (stranger, weapons) = (people[STRANGER].address(), (0..=PEOPLE).map(|_| kept()).collect());
        SCENE.set(Some(Scene {
            world: world.clone(),
            said: Vec::new(),
            people,
            weapons,
            shots: shots.collect(),
            nodes: nodes.collect(),
            spots: [0; 2],
            camera,
            picture,
            request,
            is_any_place: false,
            goal: (None, Vec3::ZERO),
            reach: 0.0,
            solution,
            warp: Vec3::ZERO,
            searches: false,
            has_visited: false,
        }));
        vats.set(layout::CONTEXT, context.address());
        vats.set(layout::STRANGER, stranger);
        VATS.set(vats.address());
        let mut this = Self { game, vats, context };
        for (place, action) in [(layout::RELOAD, 5u32), (layout::SIGHT, 11)] {
            let command = this.new_command();
            command.set(command::ACTION, action);
            this.vats.set(place, command.address());
        }
        // SAFETY: the signature of `VATSCameraContext::ClearContext`.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40fe_bbd0)(this.context.address()) };
        this.hear();
        this
    }

    /// What the game said since the last time.
    pub fn hear(&mut self) -> Vec<Said> {
        scene(|scene| std::mem::take(&mut scene.said))
    }

    /// Who was last in the middle of a changed picture, since the last time.
    pub fn center(&mut self) -> Option<usize> {
        scene(|scene| {
            let node = scene.picture.get::<usize>(CENTER);
            scene.picture.set(CENTER, 0usize);
            scene.spot(node).map(|spot| match spot {
                Spot::Attacker(who) => super::world::person(who),
                _ => panic!("{spot:?} is in the middle"),
            })
        })
    }

    /// Lets the game see the world as it is now.
    pub fn show(&mut self, world: &World, seconds: f32) {
        /// How long a frame is, for the world and in fact, and the factors of time.
        const FRAME: usize = 0x1_45b5_b6d0;
        const TIME: usize = 0x1_4384_57d0;

        // SAFETY: numbers in the image, and the chance for the Stranger.
        unsafe {
            *self.game.global::<[f32; 2]>(FRAME) = [seconds; 2];
            *self.game.global::<[f32; 2]>(TIME) = [world.time.factor, world.time.next];
            let chance = *self.game.global::<usize>(CHANCE_OF_STRANGER);
            ((chance + 0x30) as *mut f32).write(world.stranger_chance.unwrap_or(-1.0));
        }
        perks::set(world.perks);
        perks::SPELL.store(world.spell.map_or(0, |spell| spell.id.0 as usize), Relaxed);
        scene(|scene| {
            scene.world = world.clone();
            let Scene { people, weapons, shots, nodes, request, .. } = scene;
            for (who, (memory, person)) in people.iter_mut().zip(&world.people).enumerate() {
                // The stand-ins do not count who holds what, but the game gives it back.
                memory.set(person::COUNT, MANY);
                memory.set(person::TYPE, if person.body.is_actor { 0x41u8 } else { 0x2d });
                memory.set(person::POSITION, person.body.position);
                memory.set(person::SWING, u32::from(person.swing) << 25);
                let hands = u32::from(person.draw) << 1 | u32::from(person.gun) << 14;
                memory.set(person::HANDS, hands | u32::from(person.is_paired) << 21);
                if let Some(weapon) = person.weapon {
                    weapons[who].set(0x2a8, weapon.flags);
                    weapons[who].set(0x2cf, weapon.kind.map_or(0u8, |kind| kind as u8));
                }
            }
            for (shot, projectile) in shots.iter_mut().zip(&world.shots) {
                let flying = projectile.flying;
                let flags =
                    [(flying.is_line, 0), (flying.has_ended, 25), (flying.hides_trail, 26), (flying.is_near, 31)];
                let flags = flags.iter().map(|&(is_so, place)| u64::from(is_so) << place).sum::<u64>();
                shot.set(FLAGS_OF_SHOT, flags);
                shot.set(person::COUNT, MANY);
                shot.set(person::POSITION, flying.position);
            }
            for (spot, node) in nodes {
                node.set(8, MANY);
                node.set(PLACE_OF_NODE, world.place(*spot));
            }
            let goal = if let Way::Found { goal, .. } = world.way { goal } else { None };
            request.set(8, MANY);
            request.set(0x58, goal.unwrap_or(Vec3::MAX));
        });
    }

    fn new_command(&self) -> &'static mut Memory {
        let command = kept();
        // SAFETY: the signature of the constructor of `VATSCommand`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40fd_f800)(command) };
        command.set(0, MANY);
        command
    }

    /// Adds a command at the end.
    pub fn push(&mut self, ours: &Command) {
        let memory = self.new_command();
        memory.set(command::ACTION, action_number(ours.deed));
        memory.set(command::TARGET, ours.target.map_or(0, |target| super::world::person(target) as u32 + 1));
        let aim = ours.aim.map(Spot::Aim);
        memory.set(command::AIM, aim.map_or(0, |spot| scene(|scene| scene.node(spot))));
        memory.set(command::COST, ours.cost);
        memory.set(command::FAKE_PART, ours.fake_part);
        memory.set(command::DAMAGE, ours.damage_factor);
        memory.set(command::LOADED, ours.loaded);
        memory.set(command::SHOTS, ours.shots);
        memory.set(command::STATE, state_of(ours.state));
        let pointer = memory.address();
        // SAFETY: the signature of `BSTArray::Insert` for commands.
        unsafe {
            let insert = self.game.function::<unsafe extern "win64" fn(usize, u32, &usize)>(0x1_40fe_c8a0);
            insert(self.vats.address() + layout::COMMANDS, self.vats.get(layout::COMMAND_COUNT), &pointer);
        }
    }

    /// The commands that wait.
    pub fn commands(&self) -> Vec<usize> {
        let count: u32 = self.vats.get(layout::COMMAND_COUNT);
        let list: *const usize = self.vats.get(layout::COMMANDS);
        // SAFETY: the game's own array.
        (0..count as usize).map(|place| unsafe { *list.add(place) }).collect()
    }

    /// The same in numbers.
    pub fn lines(&self) -> Vec<Line> {
        let line = |address: usize| {
            let form = GameForm { address };
            // SAFETY: a command of the game has all of these.
            unsafe {
                let aim = scene(|scene| scene.spot(form.get(command::AIM)));
                let aim = aim.map(|spot| match spot {
                    Spot::Aim(aim) => aim,
                    _ => panic!("a command aims at {spot:?}"),
                });
                (
                    form.get(command::ACTION),
                    form.get::<u32>(command::TARGET).checked_sub(1).map(|who| who as usize),
                    aim,
                    form.get::<u32>(command::HIT) & 0b11_1000,
                    [command::COST, command::LEAST_SECONDS, command::DELAY, command::FAKE_PART, command::DAMAGE]
                        .map(|place| defined(form.get(place)).to_bits()),
                    [form.get(command::LOADED), form.get::<u8>(command::SHOTS).into()],
                    form.get::<u16>(command::STATE) & !LEFT_HAND,
                    form.get::<u32>(command::EFFECT),
                )
            }
        };
        self.commands().into_iter().map(line).collect()
    }

    /// Whoever acts, the target, and the first and the last projectile.
    pub fn who(&self) -> [Option<usize>; 4] {
        let [attacker, target] = [layout::ATTACKER, layout::TARGET].map(|place| self.vats.get::<usize>(place));
        let flying: [usize; 2] = self.vats.get(layout::FLYING);
        scene(|scene| {
            let [first, last] = flying.map(|shot| (shot != 0).then(|| scene.shot(shot)));
            [scene.maybe_who(attacker), scene.maybe_who(target), first, last]
        })
    }

    /// How long the shot is shown at most and at least, and its number.
    pub fn shot(&self) -> ([f32; 2], u32) {
        let shot: usize = self.context.get(layout::SHOT);
        // SAFETY: all forms have their number there.
        let id = if shot == 0 { 0 } else { unsafe { GameForm { address: shot }.get(0x14) } };
        (self.context.get(context::LEFT), id)
    }

    /// What was changed about the projectiles that just left a weapon.
    pub fn marks(&self) -> Vec<(usize, Mark)> {
        const MARKS: [(u64, Mark); 3] =
            [(0x12_0000, Mark::ForShow), (0x1000, Mark::AlwaysHits), (0x100_0000, Mark::Critical)];
        scene(|scene| {
            let mut marks = Vec::new();
            for (number, shot) in scene.shots.iter_mut().enumerate() {
                let flags: u64 = shot.get(FLAGS_OF_SHOT);
                let found = MARKS.iter().filter(|(mark, _)| flags & mark != 0);
                marks.extend(found.map(|&(_, mark)| (number, mark)));
                // The next time counts anew.
                shot.set(FLAGS_OF_SHOT, MARKS.iter().fold(flags, |flags, (mark, _)| flags & !mark));
            }
            marks
        })
    }

    /// Calls a function with this and up to three other numbers.
    pub fn call(&mut self, address: usize, arguments: [usize; 3]) -> bool {
        let [a, b, c] = arguments;
        // SAFETY: all that the tests call have such signatures.
        unsafe {
            let function = self.game.function::<unsafe extern "win64" fn(usize, usize, usize, usize) -> bool>(address);
            function(self.vats.address(), a, b, c)
        }
    }

    /// Tells a part of it that hears of something.
    pub fn call_part<T: ?Sized>(&mut self, part: usize, address: usize, event: &T) {
        // SAFETY: all of them have the signature of `BSTEventSink::ProcessEvent`.
        unsafe {
            let hear = self.game.function::<unsafe extern "win64" fn(usize, *const c_void, usize) -> u32>(address);
            hear(self.vats.address() + part, std::ptr::from_ref(event).cast(), 0);
        }
    }

    /// For how many different targets there are commands.
    pub fn count_targets(&self) -> u32 {
        // SAFETY: the signature of `GetQueuedTargetCountUnique`.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize) -> u32>(0x1_40fe_0e30)(self.vats.address()) }
    }

    /// Tells it what something that flew only for a test has hit, until it does not want to know more.
    pub fn hear_impacts(&mut self, address: usize, met: &[usize]) {
        /// Where a hit has whom it was.
        const WHOM: usize = 0x20;
        const GOES_ON: u32 = 1;
        let visitor = self.vats.address();
        for &who in met {
            let mut impact = Memory::new();
            impact.set(WHOM, who as u32 + 1);
            // SAFETY: the signature of what is done with each hit.
            let answer = unsafe {
                let hear = self.game.function::<unsafe extern "win64" fn(&usize, *const Memory) -> u32>(address);
                hear(&visitor, &*impact)
            };
            if answer != GOES_ON {
                return;
            }
        }
        say(Said::EndTest);
    }

    /// The address of somebody.
    pub fn person(&self, who: Option<usize>) -> usize {
        who.map_or(0, |who| scene(|scene| scene.people[who].address()))
    }

    /// The address of a projectile.
    pub fn projectile(&self, shot: usize) -> usize {
        scene(|scene| scene.shots[shot].address())
    }

    /// The weapon of somebody, or bare hands.
    pub fn weapon(&self, who: usize) -> usize {
        scene(|scene| {
            let has_weapon = scene.world.people[who].weapon.is_some();
            scene.weapons[if has_weapon { who } else { PEOPLE }].address()
        })
    }
}

/// Where the game has the chance for the Mysterious Stranger.
const CHANCE_OF_STRANGER: usize = 0x1_459d_bc00;

/// The flag of a command for the left hand, which nobody sets.
const LEFT_HAND: u16 = 1 << 2;

/// What is true of a command, as the game has it.
pub fn state_of(state: State) -> u16 {
    const PLACES: [State; 14] = [
        State::BY_STRANGER,
        State::HAS_EFFECT,
        State::empty(),
        State::WAITS,
        State::RUNS,
        State::CRITICAL_NEXT,
        State::COSTS_CHARGE,
        State::HITS,
        State::DONE_ONCE,
        State::CRITICAL,
        State::PAIRED,
        State::MAY_CHAIN,
        State::MAY_WARP,
        State::FROM_HIDING,
    ];
    let bits = PLACES.iter().enumerate();
    bits.filter(|(_, flag)| !flag.is_empty() && state.contains(**flag)).map(|(place, _)| 1 << place).sum()
}
