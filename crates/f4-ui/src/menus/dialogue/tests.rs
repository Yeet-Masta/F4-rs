use f4_core::{formulas::persuasion::Challenge, name::Name, random::Random};
use f4_forms::{FormId, Link, scene};
use f4_world::ReferenceKey;

use super::{ChallengeTints, Choice, Conversation, Cue, Looking, Patience, Person, Scene, Surroundings, Talk};

/// An edge is a fifth of 1000 pixels wide, and the one below a tenth of 500.
#[test]
fn the_camera_turns_at_the_edges_of_the_screen() {
    let speed = |x, y| Looking::default().speed([x, y], [1000, 500]);
    assert_eq!(speed(500.0, 250.0), [0.0, 0.0]);
    assert_eq!(speed(0.0, 0.0), [-10.0, 10.0]);
    assert_eq!(speed(100.0, 50.0), [-5.0, 5.0]);
    assert_eq!(speed(900.0, 475.0), [5.0, -5.0]);
    assert_eq!(speed(1000.0, 500.0), [10.0, -10.0]);
}

#[test]
fn hard_answers_are_red() {
    let color = |challenge| ChallengeTints::default().color(challenge).map(|part| (part * 255.0).round());
    assert_eq!(color(Challenge::Easy), [240.0, 255.0, 57.0]);
    assert_eq!(color(Challenge::Hard), [238.0, 86.0, 55.0]);
}

/// Somebody in a scene with the player, where there is something to choose.
struct World {
    who: ReferenceKey,
    /// Whether they are not there any more.
    is_gone: bool,
    person: Person,
    scene: Scene,
    own: Option<Link<scene::Scene>>,
    cues: Vec<Cue>,
}

const SCENE: FormId = FormId(1);

impl World {
    fn new() -> Self {
        let scene = Some(Link::new(SCENE));
        let person = Person { is_actor: true, has_process: true, has_model: true, scene, ..Person::default() };
        let who = ReferenceKey::default();
        let scene = Scene { is_with_player: true, has_choice: true, ..Scene::default() };
        Self { who, is_gone: false, person, scene, own: Some(Link::new(SCENE)), cues: Vec::new() }
    }

    /// What the player sees while they look at them.
    fn aim(&self) -> Surroundings {
        Surroundings { aim: Some(self.who), aims_to_talk: true, is_menu_open: true, ..Surroundings::default() }
    }

    /// The cues since the last time.
    fn take(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.cues)
    }
}

impl Talk for World {
    fn person(&self, who: ReferenceKey) -> Option<Person> {
        (who == self.who && !self.is_gone).then_some(self.person)
    }
    fn scene(&self, _: Link<scene::Scene>) -> Scene {
        self.scene
    }
    fn player_scene(&self) -> Option<Link<scene::Scene>> {
        self.own
    }
    fn is_player_talking(&self) -> bool {
        false
    }
    fn sees(&self, _: ReferenceKey) -> bool {
        true
    }
    fn shows_player(&self) -> bool {
        false
    }
    fn is_loading(&self) -> bool {
        false
    }
    fn center(&self, _: Link<scene::Scene>) -> ([f32; 3], u32) {
        ([1.0, 2.0, 3.0], 2)
    }
    fn patience(&self) -> Patience {
        Patience::default()
    }
    fn tell(&mut self, cue: Cue) {
        self.cues.push(cue);
    }
}

/// Begins a talk in which the player can choose.
fn begun(world: &mut World) -> Conversation {
    let mut talk = Conversation::default();
    talk.begin(Some(world.who), false, &world.aim(), world);
    talk.allow_skipping(true, world);
    talk.update(0.1, &world.aim(), world);
    talk
}

#[test]
fn a_talk_begins_and_offers_answers() {
    let world = &mut World::new();
    let mut talk = begun(world);
    let cues = world.take();
    assert!(cues.contains(&Cue::OpenMenu) && cues.ends_with(&[Cue::GoOn(world.who), Cue::ShowAnswers(true)]));
    assert!(talk.is_open() && talk.can_choose());
    assert_eq!((talk.center, talk.people), ([1.0, 2.0, 3.0], 2));

    talk.choose(Choice::Question, &mut Random::new(1), world);
    let chosen = [Cue::Choose(Some(Choice::Question)), Cue::AllowSkipping(false), Cue::ShowAnswers(false)];
    assert_eq!(world.take(), chosen);
    assert!(!talk.can_choose());
}

#[test]
fn answers_go_while_the_player_looks_away() {
    let world = &mut World::new();
    let mut talk = begun(world);
    world.take();
    let away = Surroundings { is_menu_open: true, ..Surroundings::default() };
    talk.update(0.1, &away, world);
    assert_eq!(world.take(), [Cue::GoOn(world.who), Cue::LookAtSpeaker(false), Cue::ShowAnswers(false)]);

    // With a weapon ready, it takes a second until they are back.
    let armed = Surroundings { has_weapon_ready: true, ..world.aim() };
    for _ in 0..3 {
        talk.update(0.5, &armed, world);
    }
    assert!(!world.take().contains(&Cue::LookAtSpeaker(true)));
    talk.update(0.5, &armed, world);
    assert!(world.take().contains(&Cue::LookAtSpeaker(true)));
}

#[test]
fn nobody_is_interrupted_at_once() {
    let world = &mut World::new();
    world.scene.has_choice = false;
    let mut talk = begun(world);
    world.take();
    let dice = &mut Random::new(1);
    talk.choose(Choice::Negative, dice, world);
    assert_eq!(world.take(), []);
    talk.update(2.0, &world.aim(), world);
    world.take();
    talk.choose(Choice::Negative, dice, world);
    let who = world.who;
    let cues = [Cue::Say(Choice::Negative, who), Cue::Fade(Some(who)), Cue::InterruptGesture(who, false)];
    assert_eq!(world.take(), cues);
}

#[test]
fn walking_away_ends_the_scene() {
    let world = &mut World::new();
    let mut talk = begun(world);
    world.take();
    talk.player_was_moved(world);
    let cues = world.take();
    let scene = Link::new(SCENE);
    assert!(cues.contains(&Cue::LeaveScene(scene)) && cues.contains(&Cue::BeginWalkAway(scene)));
    assert_eq!(cues.last(), Some(&Cue::CloseMenu));
    assert!(talk.is_closing() && !talk.is_open());
}

#[test]
fn a_talk_waits_for_other_menus() {
    let world = &mut World::new();
    let talk = begun(world);
    world.take();
    let who = world.who;
    talk.menu_changed(Name::new("PauseMenu"), true, world);
    talk.menu_changed(Name::new("PauseMenu"), false, world);
    talk.menu_changed(Name::new("BookMenu"), true, world);
    assert_eq!(world.take(), [Cue::Pause(who, true), Cue::Pause(who, false)]);
    talk.menu_changed(Name::new("BarterMenu"), false, world);
    assert_eq!(world.take(), [Cue::Silence(who), Cue::Pause(who, false)]);
}

#[test]
fn a_save_without_the_speaker_has_no_talk() {
    let world = &mut World::new();
    let kept = begun(world).kept();
    assert_eq!(kept.speaker, Some(world.who));
    let mut loaded = Conversation::loaded(kept);
    world.take();
    loaded.finish_loading(world);
    assert_eq!(world.take(), [Cue::Choose(None), Cue::JoinScene(world.person.scene)]);
    world.is_gone = true;
    loaded.finish_loading(world);
    assert!(!loaded.is_open());
}
