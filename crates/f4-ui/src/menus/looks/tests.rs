use f4_core::name::Name;
use f4_forms::{
    FormId, Link,
    color::ColorForm,
    condition::Conditions,
    head::HeadPart,
    person::{BoneShape, Looks, Person},
    race::{Head, TintChoice, TintColor, TintFiles, TintGroup},
};
use f4_platform::input::layers::{Actions, Layers};
use f4_world::{Message, MessageKind, Payload};
use glam::{Mat3, Vec3};

use super::{
    Axis, Change, Choices, Editor, HeadPlace, Host, Mapping, Mode, Named, Opening, Pick, Pose, Question, Redraw,
    Region, Repeating, Stick, Turning, Work, answered,
    choices::{Shape, Shapes, Tints, slot},
    kind,
    lists::Feature,
    opening,
};
use crate::{
    Movie,
    menu::Action,
    menus::level_up::testing::{Basics, Stage, Tree, basics},
    movie::{Input, Value},
};

const NOSE: u32 = 5;
const EYES: u32 = 6;
const RED: [u8; 4] = [200, 0, 0, 0];

fn part(number: u32) -> Link<HeadPart> {
    Link::new(FormId(number))
}

fn named<T>(value: T, name: &str) -> Named<T> {
    Named { value, name: name.into() }
}

fn tint(id: u16, slot: u16, look: TintFiles) -> TintChoice {
    TintChoice { id, slot, title: format!("Tint {id}"), conditions: Conditions::default(), flags: 2, look }
}

/// A face with a nose that has two shapes and a slider, eyes, two scars, and a lip color.
fn choices() -> Choices {
    let scar = |id| tint(id, 21, TintFiles::Textures { files: Default::default(), mixing: 0, strength: 0.0 });
    let color = Link::<ColorForm>::new(FormId(70));
    let red = TintColor { color: Some(color), strength: 0.75, id: 3, ..TintColor::default() };
    let lips = tint(30, slot::FIRST_SEEN, TintFiles::Palette { file: String::new(), colors: vec![red], first: -1 });
    let groups = [vec![scar(20), scar(21)], vec![lips]];
    let shape = |id, name: &str| Shape { id, title: name.into(), shape: name.to_owned(), textures: None };
    let nose = Region {
        id: NOSE,
        name: "Nose".into(),
        axes: Axis::MoveX.bit() | Axis::MoveZ.bit(),
        shapes: Some("Noses".into()),
        sliders: vec![9],
        ..Region::default()
    };
    Choices {
        presets: vec![Link::new(FormId(80)), Link::new(FormId(81))],
        hair_colors: vec![named(Link::new(FormId(60)), "Black"), named(Link::new(FormId(61)), "Blond")],
        parts: std::array::from_fn(|kind| match kind {
            2 => vec![Some(named(part(40), "Blue")), Some(named(part(41), "Green"))],
            3 => vec![Some(named(part(50), "Bald")), Some(named(part(51), "Long"))],
            4 => vec![None, Some(named(part(55), "Beard"))],
            _ => Vec::new(),
        }),
        // Long hair has a second half.
        extra_parts: vec![(part(51), vec![part(52)])],
        kinds: [(40, 2), (41, 2), (50, 3), (51, 3), (52, 0), (55, 4)].map(|(id, kind)| (part(id), kind)).to_vec(),
        regions: vec![nose, Region { id: EYES, part: Some(Choices::EYES), ..Region::default() }],
        own_regions: 2,
        has_face: true,
        mapping: Mapping::read(
            "Region\t5\t-X\tY\tZ\tX\tY\tZ\t100\nRegion\t6\tX\tY\tZ\tX\tY\tZ\t110\nSlider\t9\t2",
            |_| true,
        ),
        shapes: vec![Shapes {
            name: "noses".into(),
            choices: vec![shape(1, "Usual"), shape(2, "Broad"), shape(3, "Crooked")],
        }],
        sliders: vec![(9, ["Short".to_owned(), "Long".to_owned()])],
        details: groups
            .iter()
            .enumerate()
            .map(|(group, choices)| Tints { name: format!("Group {group}").into(), group, choices: choices.clone() })
            .collect(),
        head: Head {
            tints: groups.map(|choices| TintGroup { choices, ..TintGroup::default() }).to_vec(),
            ..Head::default()
        },
        colors: vec![named((color, RED), "Red")],
        ..Choices::default()
    }
}

fn editor() -> Editor {
    let mut looks = Looks::default();
    looks.head_parts = [40, 50].map(|id| Some(part(id))).to_vec();
    Editor::new(choices(), looks, true)
}

#[test]
fn what_is_as_usual_is_not_kept() {
    let mut editor = editor();
    // To the right for the player is to the left in the face.
    editor.set_region(NOSE, Axis::MoveX, 0.5);
    assert_eq!(editor.looks.face_bones, [(NOSE, BoneShape { position: [-0.5, 0.0, 0.0], ..BoneShape::default() })]);
    assert_eq!(editor.region(NOSE, Axis::MoveX), 0.5);
    assert!(editor.can_change(NOSE, Axis::MoveX) && !editor.can_change(NOSE, Axis::MoveY));
    editor.set_region(NOSE, Axis::MoveX, 0.0);
    assert!(editor.looks.face_bones.is_empty());
    editor.set_region(99, Axis::MoveX, 1.0);
    assert!(editor.looks.face_bones.is_empty());
    assert_eq!(editor.take_redraws(true, false), [Redraw::Bones]);
    assert_eq!(editor.take_redraws(true, false), []);
}

#[test]
fn a_region_has_one_shape() {
    let mut editor = editor();
    assert_eq!(editor.chosen_shape(NOSE), (0, 0.0));
    editor.choose_shape(NOSE, 1, 1.0);
    editor.choose_shape(NOSE, 2, 0.25);
    assert_eq!((editor.chosen_shape(NOSE), editor.looks.face_shapes.clone()), ((2, 0.25), vec![(3, 0.25)]));
    let [Redraw::Shapes(shapes)] = &editor.take_redraws(true, false)[..] else { panic!("only shapes") };
    let amount = |name: &str| shapes.iter().find(|(other, _)| other == name).map(|(_, amount)| *amount);
    assert_eq!([amount("Broad"), amount("Crooked")], [Some(0.0), Some(0.25)]);
}

#[test]
fn a_slider_goes_from_one_shape_to_the_opposite_one() {
    let mut editor = editor();
    assert!(editor.has_slider(NOSE, Axis::MoveY) && !editor.has_slider(NOSE, Axis::MoveX));
    editor.set_slider(NOSE, Axis::MoveY, -0.5);
    assert_eq!(editor.take_redraws(true, false), [Redraw::Shapes(vec![("Short".to_owned(), 0.5)])]);
    editor.set_slider(NOSE, Axis::MoveY, 1.0);
    let both = vec![("Short".to_owned(), -0.5), ("Long".to_owned(), 1.0)];
    assert_eq!(editor.take_redraws(true, false), [Redraw::Shapes(both)]);
    assert_eq!(editor.slider_amount(NOSE, Axis::MoveY), 1.0);
}

#[test]
fn parts_of_heads_bring_others() {
    let mut editor = editor();
    editor.set_part(Choices::HAIR, 1);
    assert_eq!(editor.looks.head_parts, [51, 52, 40].map(|id| Some(part(id))));
    editor.set_part(Choices::HAIR, 0);
    assert_eq!(editor.looks.head_parts, [50, 40].map(|id| Some(part(id))));
    assert_eq!(editor.take_redraws(true, false), [Redraw::Everything]);
    // For other eyes, the rest of the head stays.
    editor.set_part(Choices::EYES, 1);
    assert_eq!(editor.take_redraws(true, false), [Redraw::Part { before: Some(part(40)), now: Some(part(41)) }]);
    assert_eq!(editor.part(Choices::BEARD), Some(0), "nothing stands for no beard");
}

#[test]
fn a_detail_that_is_tried_goes_with_the_next_one() {
    let mut editor = editor();
    editor.set_detail(0, 0, 1.0, true);
    editor.set_detail(0, 1, 1.0, true);
    assert_eq!(editor.looks.tints.iter().map(|tint| tint.id).collect::<Vec<_>>(), [21]);
    assert_eq!([false, true].map(|with_tried| editor.detail_strength(0, 1, with_tried)), [0.0, 1.0]);
    editor.end_trial(0);
    assert!(!editor.has_details());
    // A color has its own strength, whatever was asked for before.
    editor.set_detail(1, 0, 0.5, false);
    assert_eq!((editor.detail_strength(1, 0, false), editor.detail_color(1, 0)), (0.5, None));
    editor.set_detail_color(1, 0, 0);
    assert_eq!((editor.detail_strength(1, 0, false), editor.detail_color(1, 0)), (0.75, Some(0)));
    editor.clear_details();
    assert!(editor.looks.tints.is_empty());
}

#[test]
fn textures_wait_while_a_head_is_made() {
    let mut editor = editor();
    editor.set_detail(0, 0, 1.0, false);
    assert_eq!(editor.take_redraws(true, true), []);
    assert_eq!(editor.take_redraws(true, false), [Redraw::Textures]);
    editor.set_region(NOSE, Axis::MoveX, 0.5);
    assert_eq!(editor.take_redraws(false, false), [Redraw::Everything], "no bones to move");
    editor.set_weight([1.0, 0.0, 0.0]);
    assert_eq!(editor.take_redraws(true, false), [Redraw::Body]);
}

#[test]
fn what_does_not_exist_changes_nothing() {
    let mut editor = editor();
    let original = editor.looks.clone();
    editor.choose_shape(NOSE, 3, 1.0);
    editor.choose_shape(EYES, 0, 1.0);
    editor.set_slider(NOSE, Axis::MoveX, 1.0);
    editor.set_detail(0, 2, 1.0, false);
    editor.set_detail(2, 0, 1.0, false);
    editor.set_detail_color(1, 0, 1);
    editor.set_hair_color(2);
    editor.set_skin(0);
    editor.set_face_part(0, 0, 1.0);
    assert_eq!((editor.looks.clone(), editor.take_redraws(true, false)), (original, Vec::new()));
    // The movie gets the last color if somebody has another one.
    editor.looks.hair_color = Some(Link::new(FormId(99)));
    assert_eq!((editor.hair_color(), editor.chosen(Feature::HairColor)), (None, Some(1)));
}

#[test]
fn everything_can_be_undone() {
    let mut editor = editor();
    let original = editor.looks.clone();
    let works = [Work::Build, Work::Sculpting, Work::HairStyle, Work::Details, Work::Color, Work::Shape];
    for work in works {
        let before = editor.remember(work, if work == Work::Color { EYES } else { NOSE });
        match work {
            Work::Build => editor.set_weight([0.0, 1.0, 0.0]),
            Work::Sculpting => editor.set_region(NOSE, Axis::MoveZ, 1.0),
            Work::HairStyle => editor.set_part(Choices::HAIR, 1),
            Work::Details => editor.set_detail(0, 1, 0.5, false),
            Work::Color => editor.set_part(Choices::EYES, 1),
            _ => editor.choose_shape(NOSE, 2, 1.0),
        }
        assert_ne!(editor.looks, original, "{work:?}");
        editor.go_back(&before);
        // The part that was put back is the first one now.
        editor.looks.head_parts.sort();
        assert_eq!(editor.looks, original, "{work:?}");
    }
}

#[derive(Default)]
struct Engine {
    basics: Basics,
    opening: Opening,
    layers: Layers,
    is_loading: bool,
    is_moving: bool,
    camera: f32,
    pick: Option<Pick>,
    sticks: Vec<Stick>,
    held: Vec<Action>,
    asked: Vec<Question>,
    changes: Vec<Change>,
}

basics!(Engine);

impl Host for Engine {
    fn opening(&mut self) -> Opening {
        self.opening.clone()
    }

    fn looks_of(&self, preset: Link<Person>) -> Option<Looks> {
        let mut looks = Looks::default();
        looks.weight = [0.0, 0.0, preset.id.0 as f32];
        looks.height = [9.0; 2];
        Some(looks)
    }

    fn is_ready(&self) -> bool {
        true
    }

    fn is_loading(&self, _: usize) -> bool {
        self.is_loading
    }

    fn can_move_bones(&self, _: usize) -> bool {
        true
    }

    fn is_moving(&self) -> bool {
        self.is_moving
    }

    fn head(&self, _: usize) -> Option<HeadPlace> {
        Some(HeadPlace { eyes: Vec3::ZERO, rotation: Mat3::IDENTITY })
    }

    fn camera(&self) -> f32 {
        self.camera
    }

    fn take_pick(&mut self) -> Option<Pick> {
        self.pick.take()
    }

    fn screen(&self) -> [u32; 2] {
        [1000, 500]
    }

    fn turning(&self) -> Turning {
        Turning::default()
    }

    fn repeating(&self) -> Repeating {
        Repeating::default()
    }

    fn take_sticks(&mut self) -> Vec<Stick> {
        std::mem::take(&mut self.sticks)
    }

    fn take_held(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.held)
    }

    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }

    fn ask(&mut self, question: Question) {
        self.asked.push(question);
    }

    fn change(&mut self, change: Change) {
        if let Change::TurnCamera(place) = change {
            self.camera = place;
        }
        self.changes.push(change);
    }
}

fn stage(mode: Mode) -> Stage<Engine> {
    let mut movie = Tree::default();
    movie.put("root1.LooksMenu_mc.cursorRadius", 10.into());
    let list = movie.create_array(&[]);
    movie.put("root1.LooksMenu_mc.FacialBoneRegions", list);
    let people = [Some(editor()), (mode == Mode::Beginning).then(editor)];
    let opened = Opening { mode, people, is_female: false };
    let mut stage = Stage::new(&kind(), movie, Engine { opening: opened, ..Engine::default() });
    stage.receive(&opening(mode, true).unwrap());
    stage.update(1.0);
    stage.engine.changes.clear();
    stage
}

fn read(stage: &mut Stage<Engine>, name: &str) -> Value {
    stage.movie.variable(&format!("root1.LooksMenu_mc.{name}"))
}

#[test]
fn a_barber_only_works_on_who_sits_there() {
    assert!(opening(Mode::Hair, false).is_none() && opening(Mode::Face, false).is_none());
    assert!(opening(Mode::Everything, false).is_some());
}

#[test]
fn the_movie_hears_of_regions() {
    let mut stage = stage(Mode::Everything);
    assert_eq!(read(&mut stage, "visible"), Value::Bool(true));
    assert_eq!(read(&mut stage, "FacialBoneRegions.0.0.name"), "Nose".into());
    assert_eq!(read(&mut stage, "FacialBoneRegions.0.0.presetCount"), Value::Unsigned(3));
    assert_eq!(read(&mut stage, "FacialBoneRegions.0.1.headPart"), Value::Unsigned(Choices::EYES));
    // The second axis of the nose only has a pair of shapes, and cannot be moved.
    assert_eq!(read(&mut stage, "FacialBoneRegions.0.0.axisArray.1.isSlider"), Value::Bool(true));
    assert_eq!(read(&mut stage, "FacialBoneRegions.0.0.axisArray.1.isScalingAxis"), Value::Undefined);
}

#[test]
fn what_the_cursor_is_on_shines() {
    let mut stage = stage(Mode::Everything);
    stage.engine.pick = Some(Pick::Face(100));
    stage.update(0.01);
    assert!(stage.engine.changes.contains(&Change::LightRegion { person: 0, region: Some(NOSE) }));
    assert_eq!(read(&mut stage, "currentBoneRegionID"), Value::Unsigned(NOSE));
    // The same function is about the color of the eyes there, and about that of the skin elsewhere.
    stage.engine.pick = Some(Pick::Eyes);
    stage.update(0.01);
    assert_eq!(stage.call("GetStepperMax", &[5.into()]), Value::Unsigned(2));
    stage.engine.pick = Some(Pick::Nothing);
    stage.update(0.01);
    assert_eq!(read(&mut stage, "currentBoneRegionID"), Value::Unsigned(u32::MAX));
    assert_eq!(stage.call("GetStepperMax", &[5.into()]), Value::Unsigned(0));
}

#[test]
fn changes_wait_until_the_head_is_made() {
    let mut stage = stage(Mode::Everything);
    stage.engine.is_loading = true;
    for place in [1, 0, 1] {
        stage.call("ChangeHairStyle", &[place.into()]);
    }
    stage.update(1.0);
    assert!(stage.engine.changes.is_empty());
    assert_eq!(stage.call("ConfirmAndCloseMenu", &[]), Value::Bool(false));
    stage.engine.is_loading = false;
    stage.update(1.0);
    let [Change::Show { person: 0, looks, redraws }] = &stage.engine.changes[..] else { panic!("one change") };
    assert_eq!((looks.head_parts[0], &redraws[..]), (Some(part(51)), &[Redraw::Everything][..]));
}

#[test]
fn a_finished_person_is_not_taken_without_asking() {
    let mut stage = stage(Mode::Everything);
    stage.movie.put("root1.LooksMenu_mc.dirty", true.into());
    stage.call("ChangeCharacterPreset", &[true.into()]);
    assert_eq!(stage.engine.asked, [Question::Preset(1)]);
    assert_eq!(answered(Question::Preset(1), 1), None);
    stage.receive(&answered(Question::Preset(1), 0).unwrap());
    assert_eq!(stage.movie.last("onCommitCharacterPresetChange"), Some(&[Value::Unsigned(1)][..]));
    stage.update(1.0);
    let Some(Change::Show { looks, .. }) = stage.engine.changes.last() else { panic!("they look different") };
    assert_eq!((looks.weight[2], looks.height), (81.0, Looks::default().height), "only the size stays");
}

#[test]
fn the_wife_can_become_the_player() {
    let mut stage = stage(Mode::Beginning);
    stage.call("WeightPointChange", &[1.0.into(), 0.866.into()]);
    stage.engine.is_moving = true;
    stage.call("ChangeSex", &[]);
    assert!(!stage.engine.changes.contains(&Change::Choose { person: 1 }));
    stage.engine.is_moving = false;
    stage.call("ChangeSex", &[]);
    assert!(stage.engine.changes.contains(&Change::Choose { person: 1 }));
    let Some(Change::Marry(husband)) = stage.engine.changes.last() else { panic!("there is a husband") };
    assert!(husband.weight[2] > 0.9);
    assert_eq!(read(&mut stage, "isFemale"), Value::Bool(true));

    stage.receive(&Message { menu: Name::new("LooksMenu"), kind: MessageKind::Hide, payload: Payload::None });
    assert!(stage.engine.changes.iter().any(|change| matches!(change, Change::Finish { person: 1, .. })));
    assert!(stage.engine.layers.allow_actions(Actions::POINT_OF_VIEW) && stage.engine.basics.keys.is_empty());
}

#[test]
fn the_body_has_its_own_place() {
    let mut stage = stage(Mode::Beginning);
    assert_eq!(stage.call("StartBodyEdit", &[]), Value::Bool(true));
    let changes = &stage.engine.changes;
    assert!(changes.contains(&Change::Pose(Pose::Body)) && changes.contains(&Change::TurnCamera(0.5)));
    stage.movie.put("root1.LooksMenu_mc.menuMode", 2.into());
    stage.with(|menu, reach| {
        menu.point(Input::MouseButton { button: 1, is_down: true }, reach);
        menu.point(Input::MouseMoved([100.0, 0.0]), reach)
    });
    // By 0.001 for each pixel, to the other side.
    assert_eq!(stage.engine.camera, 0.4);
    stage.call("EndBodyEdit", &[]);
    stage.update(0.01);
    assert!(stage.engine.changes.contains(&Change::Follow { person: 0, is_on: true }));
}

#[test]
fn the_cursor_stays_on_the_screen() {
    let mut stage = stage(Mode::Everything);
    stage.movie.answers.insert("ShouldMoveCursor", true.into());
    stage.with(|menu, reach| menu.point(Input::MouseMoved([5000.0, -3.0]), reach));
    assert_eq!(stage.engine.changes, [Change::PickAt { place: [989.0, 10.0], with_hair: true }]);
    assert_eq!(stage.movie.last("SetCursorPosition"), Some(&[0.989_f32.into(), 0.02_f32.into()][..]));
}
