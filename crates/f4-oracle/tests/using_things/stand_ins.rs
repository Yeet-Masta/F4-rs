//! What the game calls while something is used and what is not under test. Each stand-in gives an [answer](super::answers),
//! or writes down what the game did.

use std::{
    ffi::{c_char, c_void},
    sync::OnceLock,
};

use f4_oracle::game::{Game, text};

use super::{
    answers::{self, Question, log, one_in},
    stage::{self, Object, id_of, read, write},
};

macro_rules! note {
    ($($part:tt)*) => { log().push(format!($($part)*)) };
}

/// Who thinks with a mind of the game. The stage makes minds that begin with the number of their owner.
fn mind_of(mind: Object) -> u32 {
    read(mind, 0)
}

/// Gives an address that is not nothing. The game only passes it on.
extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn fade(mind: Object) -> u32 {
    answers::fade(mind_of(mind))
}
extern "win64" fn camera_is(_: Object, _: u32) -> bool {
    stage::player_facts().cannot_use_anything
}
extern "win64" fn commanded(_: Object) -> Object {
    if stage::player_facts().has_companion { stage::actor(stage::COMPANION) } else { 0 }
}
extern "win64" fn is_in_reach(_: Object, thing: Object) -> bool {
    one_in(2, Question::InReach, id_of(thing), 0)
}
extern "win64" fn can_be_taken(_: Object, thing: Object) -> bool {
    one_in(2, Question::TakenFromHere, id_of(thing), 0)
}
extern "win64" fn command(_: Object, thing: Object) {
    note!("command {:x}", id_of(thing));
}
extern "win64" fn occupied(mind: Object, handle: &mut u32) -> &mut u32 {
    *handle = answers::furniture(mind_of(mind)).map_or_else(stage::no_handle, stage::handle);
    handle
}
extern "win64" fn activated(thing: &Object, by: &Object) {
    note!("activated {:x} {:x}", id_of(*thing), id_of(*by));
}
extern "win64" fn left(thing: &Object, by: &Object) {
    note!("left {:x} {:x}", id_of(*thing), id_of(*by));
}
extern "win64" fn used(who: Object, thing: Object, item: Object, count: i32, only_scripts: bool) {
    note!("used {:x} {:x} {:x} {count} {only_scripts}", id_of(who), id_of(thing), id_of(item));
}
extern "win64" fn command_type(mind: Object) -> u32 {
    const TAKE: u32 = 6;
    if one_in(2, Question::ToldToTake, mind_of(mind), 0) { TAKE } else { 1 }
}
/// Whether a thing has a label. The game passes the part of the thing that has the labels.
extern "win64" fn has_label(labels: Object, label: Object, _: Object) -> bool {
    answers::has_label(id_of(labels - 0x50), id_of(label))
}
extern "win64" fn guards(_: Object, thing: Object, by: Object, _: bool) {
    note!("guards {:x} {:x}", id_of(thing), id_of(by));
}
extern "win64" fn is_furniture(thing: Object) -> bool {
    one_in(2, Question::IsFurniture, id_of(thing), 0)
}
extern "win64" fn dispel(who: Object, _: u32) {
    note!("dispel {:x}", id_of(who));
}
extern "win64" fn finished(_: Object, event: &[Object; 2]) {
    note!("finish {:x}", id_of(event[1]));
}
extern "win64" fn look(_: Object, _: Object) {
    note!("look");
}
extern "win64" fn quests(_: Object, who: Object) {
    note!("quests {:x}", id_of(who));
}
extern "win64" fn may_use(thing: Object, who: Object, by_faction: bool, needs_owner: bool) -> bool {
    assert!(by_faction);
    answers::may_use(id_of(who), id_of(thing), needs_owner)
}
/// Somebody says something, if they have a line for it.
extern "win64" fn say(_: Object, _: Object, kind: i32, what: i32, about: Object) -> bool {
    const TO_COMPANION: i32 = 4;
    const GREETING: i32 = 0x58;
    if kind == TO_COMPANION {
        return true;
    }
    if what != GREETING {
        note!("say {what:x} {:x}", id_of(about));
    }
    one_in(2, Question::CanAddress, id_of(about), 0)
}
extern "win64" fn cell_behind(_: Object) -> Object {
    stage::cell_behind()
}
extern "win64" fn cell_owner(_: Object) -> bool {
    !one_in(3, Question::CellOwner, stage::THING, 0)
}
extern "win64" fn is_cell_public(_: Object) -> bool {
    one_in(3, Question::CellPublic, stage::THING, 0)
}
extern "win64" fn is_cell_for(_: Object, _: Object) -> bool {
    one_in(3, Question::CellForPlayer, stage::THING, 0)
}
extern "win64" fn can_pass(door: Object, who: Object, is_using: bool, _: bool) -> bool {
    answers::can_pass(id_of(who), id_of(door), is_using)
}
extern "win64" fn has_objects(who: Object, item: Object) -> bool {
    answers::has_item(id_of(who), id_of(item))
}
extern "win64" fn has_id(who: Object, item: u32, _: bool) -> bool {
    answers::has_item(id_of(who), item)
}
extern "win64" fn detection(_: Object, who: Object, _: Object) -> i32 {
    one_in(2, Question::IsSeen, id_of(who), 0).into()
}
extern "win64" fn trespass(who: Object, thing: Object, _: Object, _: i32) {
    note!("trespass {:x} {:x}", id_of(who), id_of(thing));
}
extern "win64" fn steal(who: Object, from: Object, item: &Object, count: i32) {
    note!("steal {:x} {:x} {:x} {count}", id_of(who), id_of(from), id_of(*item));
}
/// Sounds are their numbers here, as nobody looked for the forms.
extern "win64" fn sound(sound: Object, thing: Object) {
    note!("sound {sound:x} {:x}", id_of(thing));
}
extern "win64" fn menu_sound(sound: Object, _: bool) {
    note!("menu sound {sound:x}");
}
extern "win64" fn door_sound(_: Object, _: Object, sound: Object, _: f32, _: u32, _: u32) -> bool {
    /// Where a sound has the part that describes it.
    const DESCRIPTION: usize = 0x20;
    note!("door sound {:x}", sound - DESCRIPTION);
    true
}
extern "win64" fn cast_water(_: Object, thing: Object, by: Object, _: Object, _: i32) -> bool {
    note!("water {:x} {:x}", id_of(thing), id_of(by));
    true
}
extern "win64" fn swing(thing: Object, by: Object) {
    note!("swing {:x} {:x}", id_of(thing), id_of(by));
}
extern "win64" fn is_radio_on(thing: Object) -> bool {
    one_in(2, Question::RadioOn, id_of(thing), 0)
}
extern "win64" fn set_radio(thing: Object, is_on: bool) {
    note!("radio {:x} {is_on}", id_of(thing));
}
pub const RADIO_ON: usize = 0x51;
pub const RADIO_OFF: usize = 0x52;
extern "win64" fn radio_on_sound() -> usize {
    RADIO_ON
}
extern "win64" fn radio_off_sound() -> usize {
    RADIO_OFF
}
extern "win64" fn lock_changed(thing: &Object) {
    note!("lock {:x}", id_of(*thing));
}
extern "win64" fn show(message: *const c_char, _: *const c_char, _: bool, _: bool) {
    // SAFETY: the game passes text that ends with a zero.
    note!("show {}", unsafe { text(message.cast()) });
}
extern "win64" fn can_pick(difficulty: u32) -> bool {
    one_in(2, Question::CanPick, difficulty, 0)
}
extern "win64" fn can_hack(difficulty: u32) -> bool {
    one_in(2, Question::CanHack, difficulty, 0)
}
extern "win64" fn pick_lock(thing: Object) {
    note!("pick {:x}", id_of(thing));
}
extern "win64" fn level(thing: Object, _: bool) -> u16 {
    answers::level(id_of(thing))
}
extern "win64" fn level_of_player(_: Object) -> u16 {
    answers::level(stage::PLAYER)
}
extern "win64" fn open_container(thing: Object, _: u32, waits: bool) {
    note!("container {:x} {waits}", id_of(thing));
}
extern "win64" fn set_open(thing: Object, is_open: bool, at_once: bool) -> bool {
    note!("open {:x} {is_open} {at_once}", id_of(thing));
    true
}
extern "win64" fn take_out<'a>(thing: Object, handle: &'a mut u32, item: &Object) -> &'a mut u32 {
    /// Places in the description of what is taken out.
    const ITEM: usize = 0x20;
    const COUNT: usize = 0x28;
    *handle = stage::no_handle();
    let data = std::ptr::from_ref(item).expose_provenance();
    let item = read::<Object>(data, ITEM);
    note!("take out {:x} {:x} {}", id_of(thing), id_of(item), read::<i32>(data, COUNT));
    handle
}
extern "win64" fn has_something_to_modify(thing: Object) -> bool {
    one_in(2, Question::CanModify, id_of(thing), 0)
}
extern "win64" fn is_used_by_others(thing: Object, _: Object, _: bool) -> bool {
    one_in(3, Question::UsedByOthers, id_of(thing), 0)
}
extern "win64" fn ask_about_jail() {
    note!("jail");
}
extern "win64" fn can_pass_time(_: Object) -> bool {
    stage::player_facts().can_pass_time
}
extern "win64" fn sleep(handle: &u32, _: bool) {
    note!("sleep {:x}", stage::thing_of(*handle));
}
extern "win64" fn sit_down(_: Object, thing: Object) -> bool {
    note!("sit {:x}", id_of(thing));
    one_in(2, Question::SitsDown, id_of(thing), 0)
}
extern "win64" fn animate() -> usize {
    note!("animate");
    0
}
extern "win64" fn stop_waiting() {
    note!("stop waiting");
}
extern "win64" fn use_workbench(thing: &Object) {
    note!("workbench {:x}", id_of(*thing));
}
extern "win64" fn show_at_furniture(_: Object, thing: Object) {
    note!("camera {:x}", id_of(thing));
}
extern "win64" fn has_free_place(thing: Object, _: bool) -> bool {
    one_in(2, Question::HasFreePlace, id_of(thing), 0)
}
extern "win64" fn is_locked_out(_: Object, handle: &u32) -> bool {
    one_in(4, Question::LockedOut, stage::thing_of(*handle), 0)
}
extern "win64" fn greeting_pause(_: Object) -> f32 {
    stage::player_facts().greeting_pause
}
extern "win64" fn hush(thing: Object, _: bool) {
    note!("hush {:x}", id_of(thing));
}
extern "win64" fn face(_: Object, _: Object, handle: &u32) {
    note!("face {:x}", stage::thing_of(*handle));
}
extern "win64" fn talk(thing: Object) -> bool {
    note!("talk {:x}", id_of(thing));
    true
}
extern "win64" fn harvested(_: Object, event: &[Object; 3]) {
    note!("harvest {:x} {:x} {:x}", id_of(event[2]), id_of(event[1]), id_of(event[0]));
}
extern "win64" fn harvest_count(_: u32, who: Object, item: &Object, count: &mut f32) -> bool {
    *count = answers::harvest_count(id_of(who), id_of(*item));
    true
}
/// Draws from a list of items: always the same one, as often as was asked for.
extern "win64" fn draw(_: Object, _: u32, count: u16, drawn: Object) {
    // The list has room for as many already.
    let first: Object = read(drawn, 0x8);
    for place in (0..0x58).step_by(8) {
        write(first, place, 0_usize);
    }
    write(first, 0, stage::item());
    write(first, 0x10, i32::from(count));
    write(drawn, 0x18, 1_u32);
}
extern "win64" fn give_list(who: Object) {
    note!("give list {:x}", id_of(who));
}
extern "win64" fn give(who: Object, item: Object, extra: &Object, count: u32, _: Object) {
    // The list of the new items is there only if they belong to somebody.
    note!("give {:x} {:x} {count} {}", id_of(who), id_of(item), *extra != 0);
}
extern "win64" fn redraw(thing: Object) {
    note!("redraw {:x}", id_of(thing));
}
extern "win64" fn read_book(_: Object, _: Object, thing: Object) {
    note!("read {:x}", id_of(thing));
}
extern "win64" fn is_featured(_: Object) -> bool {
    one_in(2, Question::Featured, stage::THING, 0)
}
extern "win64" fn take_note(_: Object, thing: Object) {
    note!("note {:x}", id_of(thing));
}
extern "win64" fn is_riding(who: Object) -> bool {
    one_in(8, Question::Riding, id_of(who), 0)
}
extern "win64" fn is_asleep(_: Object) -> bool {
    stage::player_facts().is_asleep
}
extern "win64" fn how_far_away(who: Object) -> u32 {
    one_in(4, Question::Near, id_of(who), 0).into()
}
extern "win64" fn go_through(who: Object) {
    note!("through {:x}", id_of(who));
}
extern "win64" fn fade_out(_: Object, who: Object, door: Object, _: bool) {
    note!("fade {:x} {:x}", id_of(who), id_of(door));
}
extern "win64" fn show_way(door: Object) {
    note!("way {:x}", id_of(door));
}
extern "win64" fn is_on_the_way(_: Object, door: Object) -> bool {
    note!("way {:x}", id_of(door));
    false
}
extern "win64" fn place_player(_: Object, target: Object) {
    const POSITION: usize = 0x18;
    const WALKS_OUT_OF: usize = 0x30;
    const CAN_SAVE: usize = 0x55;
    stage::add_arrival(read(target, POSITION));
    let can_save: bool = read(target, CAN_SAVE);
    note!("place {:x} {can_save}", id_of(read(target, WALKS_OUT_OF)));
}
extern "win64" fn looking(who: Object) -> f32 {
    read(who, stage::ANGLE)
}
extern "win64" fn escape(_: Object, begins: bool, is_over: bool) {
    assert_ne!(begins, is_over);
    note!("escape {is_over}");
}
/// The thing whose animations the game looks for. Meshes are the things themselves here.
extern "win64" fn mesh(thing: Object) -> Object {
    let node = stage::node();
    if node != 0 {
        return node;
    }
    if answers::movement(id_of(thing)).is_some() { thing } else { 0 }
}
extern "win64" fn animations(mesh: Object) -> Object {
    mesh
}
/// One of the two animations of a thing. Only whether it plays counts.
extern "win64" fn animation(manager: Object, name: &Object) -> Object {
    const PLAYS: usize = 0x68;
    /// Where the game has the names of both.
    const OPENING: Object = 0x1_458d_4e98;
    let opens = std::ptr::from_ref(name).addr() == OPENING;
    let sequence = stage::zeroed(0x100);
    let wanted = if opens { 1 } else { 2 };
    write(sequence, 0, wanted);
    write(sequence, PLAYS, u32::from(answers::movement(id_of(manager)) == Some(wanted)));
    sequence
}
extern "win64" fn is_empty(thing: Object, _: bool, _: bool) -> i32 {
    (!one_in(2, Question::IsEmpty, id_of(thing), 0)).into()
}
extern "win64" fn dropped_weapon(_: Object, weapon: &mut Object, _: Object) {
    *weapon = if one_in(2, Question::HasDropped, stage::COMPANION, 0) { stage::new_reference() } else { 0 };
}
extern "win64" fn dropped_shield(_: Object, _: &mut Object) {}
extern "win64" fn ashes_of(_: Object, handle: &mut u32) -> &mut u32 {
    *handle = stage::body().map_or_else(stage::no_handle, stage::handle);
    handle
}
extern "win64" fn place_behind(_: Object) -> Object {
    stage::place_behind()
}
extern "win64" fn sit_state(state: Object) -> u32 {
    /// Where somebody has their state.
    const STATE: usize = 0x128;
    one_in(4, Question::Seated, id_of(state - STATE), 0).into()
}
extern "win64" fn is_in_combat(who: Object) -> bool {
    one_in(3, Question::InCombat, id_of(who), 0)
}
extern "win64" fn take(who: Object, thing: Object, count: i32, _: bool) {
    note!("take {:x} {:x} {count}", id_of(who), id_of(thing));
}
extern "win64" fn get_up(who: Object) {
    note!("get up {:x}", id_of(who));
}
extern "win64" fn is_upright(thing: Object) -> bool {
    !one_in(3, Question::Upright, id_of(thing), 0)
}
extern "win64" fn skill(values: Object, _: Object) -> f32 {
    /// Where somebody has their actor values.
    const VALUES: usize = 0x58;
    stage::skill(id_of(values - VALUES))
}
extern "win64" fn race(who: Object) -> Object {
    read(who, stage::RACE)
}
extern "win64" fn collect_animations(_: Object, _: u32, _: bool, _: u32, _: u32, who: Object) -> bool {
    !one_in(3, Question::KnowsHow, id_of(who), 0)
}

// What only happens when something opens or breaks.

extern "win64" fn add_change(thing: Object, changes: u32) -> bool {
    stage::change(id_of(thing), changes, true);
    true
}
extern "win64" fn remove_change(thing: Object, changes: u32) {
    stage::change(id_of(thing), changes, false);
}
extern "win64" fn has_change(_: Object, thing: Object, changes: u32) -> bool {
    stage::changes_of(id_of(thing)) & changes != 0
}
extern "win64" fn play(thing: Object, _: Object, sequence: Object, _: Object, at_once: bool) {
    assert_ne!(thing, 0);
    note!("play {} {at_once}", read::<u32>(sequence, 0) == 1);
}
extern "win64" fn has_graph(_: Object) -> bool {
    stage::model().is_some()
}
extern "win64" fn graph_moves(_: Object, _: bool) -> bool {
    stage::model() == Some(true)
}
extern "win64" fn is_in_workshop(_: Object) -> bool {
    stage::is_in_workshop()
}
extern "win64" fn opened(thing: &Object, by: &Object, is_open: bool) {
    note!("opened {:x} {:x} {is_open}", id_of(*thing), id_of(*by));
}
extern "win64" fn alert(_: Object, _: Object) {
    note!("alert");
}
extern "win64" fn enter_in_the_dark(_: bool, _: f32, callback: Object) {
    note!("enter true{}", if callback == 0 { " without a callback" } else { "" });
}
extern "win64" fn enter(_: Object, handle: &u32) {
    assert_ne!(stage::thing_of(*handle), 0);
    note!("enter false");
}
extern "win64" fn view(door: u32, is_open: bool) {
    note!("view {door:x} {is_open}");
}
extern "win64" fn sound_at(thing: Object, sound: Object) {
    note!("sound {sound:x} {:x}", id_of(thing));
}
extern "win64" fn close_later(thing: Object) {
    note!("close later {:x}", id_of(thing));
}
extern "win64" fn light_on(thing: Object) {
    note!("light {:x} true", id_of(thing));
}
extern "win64" fn light_off(thing: Object) {
    note!("light {:x} false", id_of(thing));
}
extern "win64" fn show_damage(_: Object, number: u32) {
    note!("shows {number}");
}
extern "win64" fn replace_model(_: Object, model: Object) {
    note!("model {}", stage::stage_of_model(model));
}
extern "win64" fn disable(_: Object, _: bool) {
    note!("disable");
}
extern "win64" fn destroy(thing: Object, is_destroyed: bool) {
    assert!(is_destroyed);
    note!("destroy {:x}", id_of(thing));
}
extern "win64" fn debris(_: Object, _: Object, debris: Object, marks: u32, _: Object, count: u32) -> u32 {
    note!("debris {debris:x} {count} {marks}");
    1
}
extern "win64" fn explode(_: Object, _: Object, explosion: Object, marks: u32) -> u32 {
    note!("explode {:x} {marks}", id_of(explosion));
    1
}
/// What something has in its own table for playing an animation of its behavior graph.
pub extern "win64" fn animates(_: Object, name: &Object) -> bool {
    /// Where the letters begin in text that the game shares.
    const LETTERS: usize = 0x18;
    // SAFETY: the text of the game ends with a zero.
    let name = unsafe { text((name + LETTERS) as *const u8) };
    note!("animate {name}");
    true
}
extern "win64" fn moves() {
    note!("moves");
}
extern "win64" fn damages_itself(_: Object, _: Object, damage: u32) -> bool {
    note!("itself {damage}");
    true
}
extern "win64" fn damages_itself_no_more(_: Object, _: Object) -> bool {
    note!("itself 0");
    true
}
extern "win64" fn is_threat(_: Object, _: Object, explosion: Object, time: f32) {
    note!("threat {:x} {time}", id_of(explosion));
}
extern "win64" fn is_no_threat(_: Object, _: Object) {
    note!("no threat");
}
extern "win64" fn is_broken(_: &Object, from: u32, to: u32) {
    note!("stages {from} {to}");
}
extern "win64" fn will_explode(_: Object, explosion: Object, time: f32) {
    note!("soon {:x} {time}", id_of(explosion));
}

/// What stands in when something opens or closes, or breaks. The functions of the game for both are then its own again.
const BY_THEMSELVES: &[(usize, *const c_void)] = &[
    (0x1_4014_3f60, play as *const c_void),
    (0x1_4081_cdb0, has_graph as *const c_void),
    (0x1_4014_4150, graph_moves as *const c_void),
    (0x1_401f_2e00, is_in_workshop as *const c_void),
    (0x1_4043_6b30, opened as *const c_void),
    (0x1_40d5_a190, nothing as *const c_void),
    (0x1_403e_dd20, nothing as *const c_void),
    (0x1_4014_4e00, nothing as *const c_void),
    (0x1_4075_7450, nothing as *const c_void),
    (0x1_4075_75b0, nothing as *const c_void),
    (0x1_41b9_7e00, nothing as *const c_void),
    (0x1_40d5_fe90, alert as *const c_void),
    (0x1_412b_96c0, enter_in_the_dark as *const c_void),
    (0x1_4033_cd30, enter as *const c_void),
    (0x1_427b_0320, view as *const c_void),
    (0x1_4041_08a0, sound_at as *const c_void),
    (0x1_4014_35d0, close_later as *const c_void),
    (0x1_403f_8eb0, light_on as *const c_void),
    (0x1_403f_9030, light_off as *const c_void),
    (0x1_4013_be80, show_damage as *const c_void),
    (0x1_4009_5870, replace_model as *const c_void),
    (0x1_404e_4420, disable as *const c_void),
    (0x1_403f_3cf0, nothing as *const c_void),
    (0x1_4015_4110, destroy as *const c_void),
    (0x1_4013_bc50, debris as *const c_void),
    (0x1_4013_b930, explode as *const c_void),
    (0x1_41d7_0e90, moves as *const c_void),
    (0x1_4013_f0e0, damages_itself as *const c_void),
    (0x1_4013_ef20, damages_itself_no_more as *const c_void),
    (0x1_410a_82a0, is_threat as *const c_void),
    (0x1_410a_7d50, is_no_threat as *const c_void),
    (0x1_4043_58e0, is_broken as *const c_void),
    (0x1_4013_dbb0, will_explode as *const c_void),
    (0x1_4013_c2e0, nothing as *const c_void),
    (0x1_4013_ca90, nothing as *const c_void),
    (0x1_4040_4b30, nothing as *const c_void),
    (0x1_4010_d770, nothing as *const c_void),
    (0x1_400f_aac0, nothing as *const c_void),
    (0x1_41d7_10f0, nothing as *const c_void),
    (0x1_4281_01e0, nothing as *const c_void),
    (0x1_4041_06d0, nothing as *const c_void),
];

/// The functions of the game that open and close things, which stand-ins replace only while things are used.
const OPENERS: [usize; 2] = [0x1_4014_2c10, 0x1_4014_3720];
/// How many bytes a stand-in overwrites.
type Start = [u8; 12];

/// Functions of the game and their stand-ins.
pub const REPLACED: &[(usize, *const c_void)] = &[
    (0x1_40e4_4ad0, fade as *const c_void),
    (0x1_4124_e7f0, camera_is as *const c_void),
    (0x1_40eb_5ce0, commanded as *const c_void),
    (0x1_40eb_71f0, is_in_reach as *const c_void),
    (0x1_40eb_7140, can_be_taken as *const c_void),
    (0x1_40eb_5fc0, command as *const c_void),
    (0x1_40eb_63a0, nothing as *const c_void),
    (0x1_40eb_6050, nothing as *const c_void),
    (0x1_40e7_53a0, occupied as *const c_void),
    (0x1_40e7_5370, occupied as *const c_void),
    (0x1_4043_4960, activated as *const c_void),
    (0x1_4043_4a60, left as *const c_void),
    (0x1_40db_0950, used as *const c_void),
    (0x1_40e3_b0b0, command_type as *const c_void),
    (0x1_403f_6db0, has_label as *const c_void),
    (0x1_4009_77e0, guards as *const c_void),
    (0x1_4047_c9a0, is_furniture as *const c_void),
    (0x1_40e1_55b0, dispel as *const c_void),
    (0x1_4042_c8c0, finished as *const c_void),
    (0x1_4016_4320, look as *const c_void),
    (0x1_40ea_4b10, quests as *const c_void),
    (0x1_4047_f770, may_use as *const c_void),
    (0x1_40e3_a4d0, say as *const c_void),
    (0x1_400d_ffb0, cell_behind as *const c_void),
    (0x1_403b_3220, cell_owner as *const c_void),
    (0x1_403b_55c0, is_cell_public as *const c_void),
    (0x1_403a_f7b0, is_cell_for as *const c_void),
    (0x1_4033_dee0, can_pass as *const c_void),
    (0x1_40d9_0410, has_objects as *const c_void),
    (0x1_403f_b1a0, has_id as *const c_void),
    (0x1_40f0_f190, detection as *const c_void),
    (0x1_40d8_4a60, trespass as *const c_void),
    (0x1_40d8_28f0, steal as *const c_void),
    (0x1_4032_9a50, sound as *const c_void),
    (0x1_412b_e3f0, menu_sound as *const c_void),
    (0x1_41ac_a5d0, door_sound as *const c_void),
    (0x1_4048_b110, cast_water as *const c_void),
    (0x1_4014_2c10, swing as *const c_void),
    (0x1_4047_d990, is_radio_on as *const c_void),
    (0x1_4047_d740, set_radio as *const c_void),
    (0x1_4082_fad0, radio_on_sound as *const c_void),
    (0x1_4082_faf0, radio_off_sound as *const c_void),
    (0x1_4043_6740, lock_changed as *const c_void),
    (0x1_40ae_1e90, show as *const c_void),
    (0x1_4066_47f0, can_pick as *const c_void),
    (0x1_4066_48f0, can_hack as *const c_void),
    (0x1_4129_cb70, pick_lock as *const c_void),
    (0x1_4047_f570, level as *const c_void),
    (0x1_40d7_9e90, level_of_player as *const c_void),
    (0x1_4126_4f40, open_container as *const c_void),
    (0x1_4014_3720, set_open as *const c_void),
    (0x1_403f_9830, take_out as *const c_void),
    (0x1_412c_0c10, has_something_to_modify as *const c_void),
    (0x1_4047_c800, is_used_by_others as *const c_void),
    (0x1_412a_da60, ask_about_jail as *const c_void),
    (0x1_40e9_c1e0, can_pass_time as *const c_void),
    (0x1_412b_1510, sleep as *const c_void),
    (0x1_40ea_1400, sit_down as *const c_void),
    (0x1_405a_b070, animate as *const c_void),
    (0x1_412b_02c0, stop_waiting as *const c_void),
    (0x1_4043_8bf0, use_workbench as *const c_void),
    (0x1_4124_b180, show_at_furniture as *const c_void),
    (0x1_4047_c3f0, has_free_place as *const c_void),
    (0x1_40eb_a4e0, is_locked_out as *const c_void),
    (0x1_40e3_ce70, greeting_pause as *const c_void),
    (0x1_403f_8220, hush as *const c_void),
    (0x1_40e2_a2a0, face as *const c_void),
    (0x1_40e3_ce90, nothing as *const c_void),
    (0x1_407f_a8e0, nothing as *const c_void),
    (0x1_403e_f150, talk as *const c_void),
    (0x1_40ec_2130, nothing as *const c_void),
    (0x1_40ec_2180, nothing as *const c_void),
    (0x1_4014_6f40, nothing as *const c_void),
    (0x1_4016_4020, harvested as *const c_void),
    (0x1_4056_0d00, harvest_count as *const c_void),
    (0x1_4015_bdb0, draw as *const c_void),
    (0x1_403f_cbb0, give_list as *const c_void),
    (0x1_403f_9750, give as *const c_void),
    (0x1_4015_2950, add_change as *const c_void),
    (0x1_4015_29b0, remove_change as *const c_void),
    (0x1_40cd_cf40, has_change as *const c_void),
    (0x1_4016_26d0, redraw as *const c_void),
    (0x1_4125_8680, read_book as *const c_void),
    (0x1_4014_faf0, nothing as *const c_void),
    (0x1_4004_9c00, is_featured as *const c_void),
    (0x1_40eb_3920, take_note as *const c_void),
    (0x1_4002_4370, is_riding as *const c_void),
    (0x1_40e9_9520, is_asleep as *const c_void),
    (0x1_40db_8920, how_far_away as *const c_void),
    (0x1_4040_d170, go_through as *const c_void),
    (0x1_40d8_5f40, nothing as *const c_void),
    (0x1_40d7_7690, nothing as *const c_void),
    (0x1_4008_fbc0, nothing as *const c_void),
    (0x1_40da_7080, nothing as *const c_void),
    (0x1_400f_73a0, nothing as *const c_void),
    (0x1_400e_00d0, nothing as *const c_void),
    (0x1_40e4_4b80, fade_out as *const c_void),
    (0x1_4033_e510, show_way as *const c_void),
    (0x1_4033_e320, is_on_the_way as *const c_void),
    (0x1_40e9_c100, place_player as *const c_void),
    (0x1_40d9_8240, looking as *const c_void),
    (0x1_4040_f290, nothing as *const c_void),
    (0x1_40eb_5740, escape as *const c_void),
    (0x1_4040_5e50, mesh as *const c_void),
    (0x1_41c0_f840, animations as *const c_void),
    (0x1_4013_ec10, animation as *const c_void),
    (0x1_41ac_81f0, nothing as *const c_void),
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_cf10, nothing as *const c_void),
    (0x1_41ac_8680, nothing as *const c_void),
    (0x1_41ac_8040, nothing as *const c_void),
    (0x1_4008_78f0, nothing as *const c_void),
    (0x1_403f_b4e0, is_empty as *const c_void),
    (0x1_4008_cf20, dropped_weapon as *const c_void),
    (0x1_4008_d170, dropped_shield as *const c_void),
    (0x1_4008_db30, ashes_of as *const c_void),
    (0x1_4008_b8c0, place_behind as *const c_void),
    (0x1_4047_bb90, is_upright as *const c_void),
    (0x1_40e3_9090, nothing as *const c_void),
    (0x1_40d7_4630, nothing as *const c_void),
    (0x1_4019_9140, collect_animations as *const c_void),
    (0x1_405b_6050, nothing as *const c_void),
];

/// The same for functions that the game finds in the tables of an actor: where the table is in the actor, the place in it,
/// and the stand-in.
pub const OF_ACTORS: &[(usize, usize, *const c_void)] = &[
    (0x0, 0x760, take as *const c_void),
    (0x0, 0x7c8, get_up as *const c_void),
    (0x0, 0x7f0, is_in_combat as *const c_void),
    (0x0, 0x488, race as *const c_void),
    (0x0, 0x308, hush as *const c_void),
    (0x0, 0x650, nothing as *const c_void),
    (0x0, 0x460, nothing as *const c_void),
    (0x58, 0x8, skill as *const c_void),
    (0x128, 0x120, sit_state as *const c_void),
];

/// What the game's [`OPENERS`] begin with.
static ORIGINALS: OnceLock<[Start; 2]> = OnceLock::new();

/// Puts all of them in the place of the game's functions.
pub fn put_in(game: &mut Game) {
    // SAFETY: these are functions of the game, which are longer.
    ORIGINALS.get_or_init(|| OPENERS.map(|address| unsafe { *game.global::<Start>(address) }));
    for &(address, stand_in) in REPLACED.iter().chain(BY_THEMSELVES) {
        // SAFETY: each stand-in takes what the original does, or less of it, and all tests of this program want them.
        unsafe { game.replace(address, stand_in) };
    }
}

/// Gives the game its own functions for opening and closing back, until [`put_in`] is called again.
pub fn let_things_open(game: &mut Game) {
    for (address, start) in OPENERS.into_iter().zip(ORIGINALS.get().unwrap()) {
        // SAFETY: the bytes were there, and nothing else runs in the game.
        unsafe { *game.global::<Start>(address) = *start };
    }
}
