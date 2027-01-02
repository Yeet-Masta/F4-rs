//! Somebody who shoots, hits, sits and holds a cup, step by step.

use f4_ai::{
    combat::attacks::{AttackState, EquipIndex},
    life::{Gun, Interacting, Posture},
    packages::tree::use_object::activation::Rest,
};
use f4_core::name::Name;
use f4_forms::{FormId, Link, furnishing::AnimationObject};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use slotmap::SlotMap;

use super::{
    Animated, Animation, Body, Casting, Channel, Deed, Furniture, Others, Prey, Rules, Trigger, View, Weapon,
    props::{Prop, Props, Stage},
};

/// Who remembers what they were told to do, and has a gun in the first slot.
#[derive(Default)]
struct Notes {
    deeds: Vec<Deed>,
    gun: Option<Weapon>,
    furniture: Option<Furniture>,
}

impl Others for Notes {
    fn act(&mut self, deed: Deed) {
        if let (Deed::SetAttack(EquipIndex(0), state), Some(gun)) = (deed, &mut self.gun) {
            gun.attack = state;
        }
        self.deeds.push(deed);
    }

    fn animate(&mut self, _: Animation) -> bool {
        true
    }

    fn weapon(&self, slot: EquipIndex) -> Option<Weapon> {
        self.gun.filter(|_| slot == EquipIndex(0))
    }

    fn weapons(&self) -> Vec<Weapon> {
        self.gun.into_iter().collect()
    }

    fn attack_state(&self, slot: EquipIndex) -> AttackState {
        self.weapon(slot).map_or(AttackState::None, |gun| gun.attack)
    }

    fn bow_zoom(&mut self, _: EquipIndex) -> f32 {
        0.0
    }

    fn casting(&self, _: Channel) -> Option<Casting> {
        None
    }

    fn release(&mut self, _: Channel) -> bool {
        false
    }

    fn reserved(&self) -> Option<Furniture> {
        self.furniture.clone()
    }

    fn occupied(&self) -> Option<Furniture> {
        self.furniture.clone()
    }

    fn interacts_with(&self) -> Option<ReferenceKey> {
        None
    }

    fn hide_bone(&mut self, _: ReferenceKey, _: Name, _: bool) -> bool {
        false
    }

    fn has_node(&self, _: ReferenceKey, _: Name) -> bool {
        false
    }

    fn hide_weapons(&mut self, _: bool) -> bool {
        false
    }

    fn prey(&self, _: Name) -> Option<Prey> {
        None
    }

    fn object(&self, _: Name) -> Option<Link<AnimationObject>> {
        None
    }

    fn heal_target(&mut self) -> bool {
        false
    }
}

/// Triggers this, and gives back what had to be done and whether that answered the event.
fn deeds(notes: &mut Notes, body: &Body, posture: &mut Posture, trigger: Trigger, payload: &str) -> (Vec<Deed>, bool) {
    let rules = Rules::default();
    let answered = Animated { rules: &rules, body, posture, others: notes }.trigger(trigger, payload);
    (std::mem::take(&mut notes.deeds), answered)
}

#[test]
fn a_gun_is_raised_fired_and_lowered() {
    const SLOT: EquipIndex = EquipIndex(0);
    let mut notes = Notes { gun: Some(Weapon { is_automatic: true, ..Weapon::default() }), ..Notes::default() };
    let body = Body { attention: Some(Attention::High), ..Body::default() };
    let mut posture = Posture { gun: Gun::Aiming, ..Posture::default() };
    let mut next = |trigger, payload| deeds(&mut notes, &body, &mut posture, trigger, payload).0;

    assert_eq!(next(Trigger::AttackState, "Enter"), [Deed::SetAttack(SLOT, AttackState::Fire), Deed::NoteGun]);
    let firing = [Deed::SetAttack(SLOT, AttackState::Firing), Deed::Fire(SLOT), Deed::ShowDebris(SLOT)];
    assert_eq!(next(Trigger::WeaponFire, ""), firing);
    assert_eq!(next(Trigger::WeaponFire, "0"), firing[1..]);
    assert_eq!(next(Trigger::WeaponFire, "1"), []);
    assert_eq!(next(Trigger::AttackState, "Exit"), [Deed::SetAttack(SLOT, AttackState::None), Deed::NoteGun]);
    assert_eq!(posture.gun, Gun::Aiming);
}

#[test]
fn a_blow_only_answers_if_it_was_on_its_way() {
    const SLOT: EquipIndex = EquipIndex(0);
    let swinging = Weapon { attack: AttackState::Swing, ..Weapon::default() };
    let mut notes = Notes { gun: Some(swinging), ..Notes::default() };
    let (alive, mut posture) = (Body::default(), Posture::default());
    let (done, answered) = deeds(&mut notes, &alive, &mut posture, Trigger::HitFrame, "");
    assert_eq!(done, [Deed::Strike(SLOT), Deed::SetAttack(SLOT, AttackState::Hit)]);
    assert!(answered);
    let (done, answered) = deeds(&mut notes, &alive, &mut posture, Trigger::HitFrame, "");
    assert_eq!(done, [Deed::Strike(SLOT)]);
    assert!(!answered);
    let dead = Body { is_dead: true, ..alive };
    assert_eq!(deeds(&mut notes, &dead, &mut posture, Trigger::HitFrame, ""), (vec![], false));
}

#[test]
fn the_player_sits_down() {
    let mut keys = SlotMap::<ActorKey, ()>::with_key();
    let key: ReferenceKey = keys.insert(()).into();
    let chair = Furniture {
        key,
        is_power_armor: false,
        is_terminal: false,
        view: View::FirstPerson,
        allows_other_view: false,
        limits_controls: true,
        allows_combat: false,
        waits_until_full: false,
        has_free_place: true,
        users: Vec::new(),
    };
    let mut notes = Notes { furniture: Some(chair), ..Notes::default() };
    let body = Body { is_player: true, attention: Some(Attention::High), ..Body::default() };
    let mut posture = Posture::default();
    // Nobody sits down who is not on the way.
    assert_eq!(deeds(&mut notes, &body, &mut posture, Trigger::PlayerSits, ""), (vec![], true));
    posture.interacting = Interacting::Beginning;
    let expected = [
        Deed::EndFurnitureCamera { has_entered: true },
        Deed::OfferWait(key),
        Deed::EaseControls { furniture: key, allows_other_view: false },
        Deed::ForbidFighting(key),
        Deed::Rest { rest: Rest::Sits, is_near: true },
        Deed::FreePlayer,
    ];
    assert_eq!(deeds(&mut notes, &body, &mut posture, Trigger::PlayerSits, "").0, expected);
}

/// What happened to things, in short.
#[derive(Default)]
struct Hands(Vec<&'static str>);

impl Stage for Hands {
    fn is_player(&self, _: ReferenceKey) -> bool {
        true
    }

    fn exists(&self, _: ReferenceKey) -> bool {
        true
    }

    fn has_model(&self, _: ReferenceKey) -> bool {
        true
    }

    fn unload_event(&self, object: Link<AnimationObject>) -> Option<Name> {
        (object.id == FormId(1)).then(|| Name::new("idleStop"))
    }

    fn load(&mut self, _: Prop, _: bool) {
        self.0.push("load");
    }

    fn attach(&mut self, prop: Prop) {
        self.0.push(if prop.is_visible { "attach" } else { "attach hidden" });
    }

    fn show(&mut self, _: Prop) {
        self.0.push("show");
    }

    fn take(&mut self, _: Prop) {
        self.0.push("take");
    }

    fn lock_view(&mut self, known: Option<u32>) -> u32 {
        self.0.push("lock");
        known.unwrap_or(9)
    }

    fn unlock_view(&mut self) {
        self.0.push("unlock");
    }
}

#[test]
fn the_player_cannot_change_the_view_while_holding_anything() {
    let holder = ReferenceKey::default();
    let [cup, pipe] = [1, 2].map(|id| Link::new(FormId(id)));
    let (mut props, mut hands) = (Props::default(), Hands::default());
    for object in [cup, cup, pipe] {
        props.load(holder, object, &mut hands);
    }
    props.draw(holder, cup, &mut hands);
    props.arrive(holder, cup, false, &mut hands);
    props.arrive(holder, pipe, false, &mut hands);
    props.draw(holder, pipe, &mut hands);
    assert_eq!(hands.0, ["load", "load", "attach", "lock", "attach hidden", "show"]);
    assert_eq!(props.save(|_| FormId(0x14)).input_layer, 9);

    hands.0.clear();
    // The pipe is still there.
    props.hear(holder, Name::new("IdleStop"), &mut hands);
    assert_eq!(hands.0, ["take"]);
    props.release(holder, &mut hands);
    assert_eq!(hands.0, ["take", "take", "unlock"]);
    assert_eq!(props.held().count(), 0);
    assert_eq!(props.save(|_| FormId(0x14)).input_layer, 0x7fff_ffff);
}
