//! What effects do to the world, apart from actor values.

use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    explosion::Explosion,
    magic::{Archetype, SpellKind},
};
use f4_world::{ActorKey, ReferenceKey, lock::Lock};
use glam::Vec3;

use crate::magic::active::{EffectKey, Hit};

/// Everything that kinds of effects do or ask, apart from what all effects need.
///
/// Nothing here decides: the [kinds](super) do that. What is asked can depend on what was done a moment ago.
pub trait Deeds {
    // Values.

    /// How much of a value is gone through damage, which is below 0, or how much there is beyond it.
    fn damage(&self, who: ActorKey, value: Link<ActorValue>) -> f32;

    /// How strong the wards of somebody can get. It is not above 0 if nothing says so.
    fn ward_limit(&self, who: ActorKey) -> f32;

    /// Changes how strong the wards of somebody can get.
    fn set_ward_limit(&mut self, who: ActorKey, limit: f32);

    // How people feel, and whom they fight.

    /// They stop fighting, with the music and the alarm that belong to it.
    fn stop_fighting(&mut self, who: ActorKey);

    /// Nobody fights them any more.
    fn make_peace_with(&mut self, who: ActorKey);

    /// Whether they run away because of a fight, for which they broke off what they did.
    fn is_fleeing(&self, who: ActorKey) -> bool;

    /// They stop running away and go on with what they did before.
    fn stop_fleeing(&mut self, who: ActorKey);

    /// Nobody near flees from them any more.
    fn forget_fear_of(&mut self, who: ActorKey);

    /// Whether they think at the moment. People who are far away do not.
    fn thinks(&self, who: ActorKey) -> bool;

    /// Whether two are in a fight with each other.
    fn is_fighting_with(&self, who: ActorKey, enemy: ActorKey) -> bool;

    /// Whether they are human, or look like it.
    fn is_human(&self, who: ActorKey) -> bool;

    /// Whether their kind of creature is undead.
    fn is_undead(&self, who: ActorKey) -> bool;

    // What their body does.

    /// Most magic passes them from now on, or does not any more.
    fn set_ghost(&mut self, who: ActorKey, is_ghost: bool);

    /// They stagger. The levels of both and their perks still change how much.
    fn stagger(&mut self, who: ActorKey, by: Option<ActorKey>, strength: i32);

    /// Whether they stagger at the moment.
    fn is_staggering(&self, who: ActorKey) -> bool;

    /// Whether they hold a weapon that they can lose.
    fn can_be_disarmed(&self, who: ActorKey) -> bool;

    /// Their weapon falls to the ground.
    fn disarm(&mut self, who: ActorKey, by: Option<ActorKey>);

    /// Whether they can fall over and lie still: nobody who is dying, who lies there already, or is too large.
    fn can_be_paralyzed(&self, who: ActorKey) -> bool;

    /// They fall over and lie still.
    fn paralyze(&mut self, who: ActorKey);

    /// They break off what they say.
    fn stop_talking(&mut self, who: ActorKey);

    /// They do not count as having fallen any more, so that it does not hurt when they get up.
    fn forget_fall(&mut self, who: ActorKey);

    /// Whether there is anything about them that a trap for souls could take.
    fn has_soul(&self, who: ActorKey) -> bool;

    /// Whether they cannot be killed, by others than the player if not `by_player`.
    fn is_essential(&self, who: ActorKey, by_player: bool) -> bool;

    // How they look.

    /// How much of them one sees, where 1 is all.
    fn set_opacity(&mut self, who: ActorKey, opacity: f32);

    /// How much the air bends around them, where 0 is not at all.
    fn set_refraction(&mut self, who: ActorKey, strength: f32);

    /// Shows them as they are, after nothing bends the air any more.
    fn end_refraction(&mut self, who: ActorKey);

    /// How much light falls on them, where 1 is all that there is. Without a model nothing happens.
    fn set_darkness(&mut self, who: ActorKey, light: f32);

    /// Whether they carry a light from magic.
    fn is_lit_by_magic(&self, who: ActorKey) -> bool;

    /// How many lights from magic there are in the whole world.
    fn count_magic_lights(&self) -> i32;

    /// Puts a light on them where the art of the effect sits. Gives whether there was such a place.
    fn light_up(&mut self, who: ActorKey, light: Link<Any>) -> bool;

    /// Takes the light from magic away from them.
    fn put_out(&mut self, who: ActorKey);

    /// Who is lit by a spell of somebody else. There can only be one.
    fn light_target(&self) -> Option<ActorKey>;

    /// Changes who that is.
    fn set_light_target(&mut self, who: Option<ActorKey>);

    // The effects of others.

    /// Everybody who is close enough to somebody, who can be among them.
    fn people_within(&mut self, center: ReferenceKey, radius: f32) -> Vec<ActorKey>;

    /// Lets an effect hit somebody else, and gives whether it did something. See
    /// [`Affected::hit`](crate::magic::active::Affected::hit).
    fn pass_on(&mut self, target: ActorKey, hit: &Hit) -> bool;

    /// Ends all effects of an archetype that somebody else has. See
    /// [`Affected::dispel_archetype`](crate::magic::active::Affected::dispel_archetype).
    fn end_effects_of(&mut self, who: ActorKey, archetype: Archetype, caster: Option<ActorKey>);

    /// Ends one effect of some magic that somebody else has. See
    /// [`Affected::dispel_place`](crate::magic::active::Affected::dispel_place).
    fn end_place_of(&mut self, who: ActorKey, magic: FormId, place: usize, caster: Option<ActorKey>);

    /// The clock of the computer, in milliseconds.
    fn milliseconds(&self) -> u64;

    // Who obeys whom.

    /// Whether they are dead and can stand up again: they still have their head and legs, and are no pile of ash.
    fn can_be_reanimated(&self, who: ActorKey) -> bool;

    /// Brings somebody dead back to life, who then gets up. Until that, they do nothing else.
    fn reanimate(&mut self, who: ActorKey, by: ActorKey, magic: FormId);

    /// Whether they have got up after they were reanimated.
    fn has_risen(&self, who: ActorKey) -> bool;

    /// They die again. Whoever killed them the first time is to blame.
    fn kill_again(&mut self, who: ActorKey);

    /// They fall down again while they still get up.
    fn collapse(&mut self, who: ActorKey);

    /// They are not somebody any more who was brought back to life.
    fn end_reanimation(&mut self, who: ActorKey);

    /// Whom they obey.
    fn commander(&self, who: ActorKey) -> Option<ActorKey>;

    /// They obey somebody from now on, and defend them.
    fn command(&mut self, who: ActorKey, commander: ActorKey);

    /// They obey as before. Somebody who forgot it does again.
    fn keep_commanding(&mut self, who: ActorKey, commander: ActorKey);

    /// They obey nobody any more.
    fn release(&mut self, who: ActorKey);

    /// They obey somebody else, whose effect it is from now on.
    fn hand_over(&mut self, who: ActorKey, commander: Option<ActorKey>);

    /// The commander forgets an effect by which somebody obeyed.
    fn forget_command(&mut self, commander: ActorKey);

    /// They stay in the world although nobody is near, as `owner` needs them, or any effect if there is none.
    fn keep(&mut self, who: ActorKey, owner: Option<ActorKey>);

    /// They need not stay any more.
    fn let_go(&mut self, who: ActorKey, owner: Option<ActorKey>);

    // People who are summoned.

    /// Ends the effect that summoned somebody. Gives whether there was one.
    fn send_back(&mut self, who: ActorKey) -> bool;

    /// Where somebody is, and where they look to, as angles.
    fn stance(&self, who: ActorKey) -> (Vec3, Vec3);

    /// Whether they fly.
    fn is_flying(&self, who: ActorKey) -> bool;

    /// Whom they fight.
    fn enemy(&self, who: ActorKey) -> Option<ActorKey>;

    /// How large somebody is who stands at a place, and where that is on the ground.
    fn footing(&mut self, who: ActorKey) -> Footing;

    /// How wide somebody with this record is. Nothing if it is not a record of something that can stand in the world.
    fn width(&self, base: Link<Any>) -> Option<f32>;

    /// How far one can walk from the ground under somebody straight to a place, for somebody small or large.
    fn walk_straight(&mut self, from: ActorKey, to: Vec3, is_large: bool) -> Vec3;

    /// The place on the ground that is closest to `room.near` and has enough room.
    fn find_ground(&mut self, room: &Room) -> Option<Vec3>;

    /// Begins to show that somebody is about to appear because of an effect, which stands in the list of the first.
    fn begin_arrival(&mut self, of: (ReferenceKey, EffectKey), at: Vec3);

    /// How far that is.
    fn arrival(&self, of: (ReferenceKey, EffectKey)) -> Arrival;

    /// Puts what shows it into the cell of somebody.
    fn show_arrival(&mut self, of: (ReferenceKey, EffectKey), summoner: ActorKey);

    /// What shows it need not wait for its effect any more, and ends by itself.
    fn end_arrival(&mut self, of: (ReferenceKey, EffectKey));

    /// Goes on to show what was shown when the game was saved.
    fn resume_arrival(&mut self, of: (ReferenceKey, EffectKey));

    /// Makes somebody new.
    fn summon(&mut self, summons: &Summons) -> Option<ActorKey>;

    /// Whether their model is there completely.
    fn is_whole(&self, who: ActorKey) -> bool;

    /// They come out of the ground, or however their kind appears.
    fn appear(&mut self, who: ActorKey);

    /// They know whom they obey, but do not do anything for it yet.
    fn set_commander(&mut self, who: ActorKey, commander: ActorKey);

    /// Whether somebody rides on them.
    fn is_ridden(&self, who: ActorKey) -> bool;

    /// Whether they were taken out of the world.
    fn is_removed(&self, who: ActorKey) -> bool;

    /// Whether they are near enough for everything about them to go on.
    fn is_near(&self, who: ActorKey) -> bool;

    /// They die, and nobody is to blame.
    fn kill(&mut self, who: ActorKey);

    /// They fade away before the eyes of everybody, and are taken out of the world then.
    fn fade_away(&mut self, who: ActorKey);

    /// Takes them out of the world at once.
    fn remove(&mut self, who: ActorKey);

    // Things.

    /// Where something is.
    fn place(&self, what: ReferenceKey) -> Vec3;

    /// Whether something is a door or a container.
    fn can_have_lock(&self, what: ReferenceKey) -> bool;

    /// The lock of something, or of the door that it leads to.
    fn lock(&self, what: ReferenceKey) -> Option<Lock>;

    /// How hard the lock is here: see [`Lock::level_at`].
    fn lock_level(&self, what: ReferenceKey) -> i32;

    /// Gives something this lock.
    fn set_lock(&mut self, what: ReferenceKey, lock: Lock);

    /// Opens the lock of something.
    fn unlock(&mut self, what: ReferenceKey);

    /// Puts a hazard, such as a fire, on the ground. Gives nothing if it does not come there.
    fn place_hazard(&mut self, hazard: &Spill) -> Option<ReferenceKey>;

    /// Ends a hazard, if it is still there.
    fn end_hazard(&mut self, hazard: ReferenceKey);

    /// Whether something came out of an explosion of this kind that somebody is to blame for.
    fn came_from(&self, what: ReferenceKey, explosion: Link<Explosion>, owner: Option<ActorKey>) -> bool;

    // What only the player does.

    /// How far the places are that the quests lead to which the player follows.
    fn quest_goals(&mut self) -> Vec<Goal>;

    /// The marker that the player put on the map.
    fn map_marker(&mut self) -> Option<ReferenceKey>;

    /// A way for the player to something.
    fn find_way(&mut self, to: ReferenceKey) -> Option<Box<dyn Way>>;

    /// The player reads something on the screen.
    fn say(&mut self, message: Message);

    /// How much slower than usual time goes by: 1 is as usual.
    fn time_speed(&self) -> f32;

    /// How much time already slows down through magic, or 0.
    fn slowdown(&self) -> f32;

    /// Slows time down, where 0 is not at all. The player is slowed down by another factor.
    fn slow_time(&mut self, strength: f32, for_player: f32);

    /// Something that one hears of slow time.
    fn sound_of_slow_time(&mut self, begins: bool);

    /// Everybody near who lives checks whether they see the player. Gives whether anybody does, or nothing if the
    /// answer comes [later](crate::magic::active::Affected::player_was_looked_for).
    fn look_for_player(&mut self) -> Option<bool>;

    /// Whom the player pretends to be.
    fn disguise(&self) -> Option<ActorKey>;

    /// The player pretends to be somebody.
    fn put_on_disguise(&mut self, who: ActorKey);

    /// The player does not pretend to be them any more.
    fn take_off_disguise(&mut self, who: ActorKey);

    /// The player hears that magic of this kind failed.
    fn sound_of_failure(&mut self, kind: Option<SpellKind>);

    // Jetpacks.

    /// How the target moves, or nothing if they cannot.
    fn motion(&self, who: ActorKey) -> Option<Motion>;

    /// Whether they wear power armor.
    fn wears_power_armor(&self, who: ActorKey) -> bool;

    /// The value that says how much more power everything takes.
    fn power_drain_rate(&self) -> Option<Link<ActorValue>>;

    /// The jetpack begins to push, with its animation and its sound.
    fn start_thrust(&mut self, who: ActorKey);

    /// The jetpack stops to push. `fall` is there if they were flying with it: how long they count as having fallen, in
    /// seconds. They fall from where they are now.
    fn stop_thrust(&mut self, who: ActorKey, fall: Option<f32>);

    /// How fast a jetpack moves somebody up during the next step, in game units per second.
    fn push_up(&mut self, who: ActorKey, speed: f32, seconds: f32);

    /// They count as falling from where they are now.
    fn fall_from_here(&mut self, who: ActorKey);

    // Telekinesis.

    /// What the player looks at and can move by telekinesis.
    fn telekinesis_target(&mut self) -> Option<ReferenceKey>;

    /// Whether something is loose and light enough for it.
    fn can_be_moved(&mut self, what: ReferenceKey) -> bool;

    /// What lies around something, the closest first. The thing itself can be among it.
    fn things_near(&mut self, what: ReferenceKey) -> Vec<ReferenceKey>;

    /// Lets go of everything that the player holds.
    fn drop_all(&mut self);

    /// The player holds something, as far away as it is or at a distance. Gives whether that works.
    fn grab(&mut self, what: ReferenceKey, distance: Option<f32>) -> bool;

    /// Something was moved by the player. Its owner may mind.
    fn disturb(&mut self, what: ReferenceKey);

    /// Where the eyes of the player are, and where they look.
    fn eyes(&mut self) -> (Vec3, Vec3);

    /// Where the thing is held that the player grabbed first.
    fn held_at(&self) -> Option<Vec3>;

    /// Whether the player still holds this by telekinesis, in the cell where they are.
    fn holds_by_telekinesis(&self, what: Option<ReferenceKey>) -> bool;

    /// How far away the player holds things, and how far that can be at most.
    fn hold(&self) -> Hold;

    /// Changes how far away the player holds things.
    fn set_hold(&mut self, distance: f32);

    /// What is held goes to where it has to be.
    fn move_held(&mut self);

    /// What the player holds hurts whom it hits from now on. It falls, or flies away to where they look with this speed,
    /// in game units per second.
    fn let_fly(&mut self, damage_factor: f32, speed: Option<f32>);

    /// Something that one hears of telekinesis, when it begins.
    fn sound_of_telekinesis(&mut self);

    // Enchanted weapons.

    /// Whether they have a weapon out.
    fn has_weapon_out(&self, who: ActorKey) -> bool;

    /// The weapons that they hold, by the number of the slot that each is in.
    fn weapons(&self, who: ActorKey) -> Vec<Held>;

    /// Changes the enchantment of a weapon that they hold.
    fn enchant(&mut self, who: ActorKey, slot: u32, enchantment: Option<FormId>);
}

/// How somebody stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// The ground under them.
    pub ground: Vec3,
    /// How much room they take, as a radius.
    pub radius: f32,
    /// Where they look to, in radians from north.
    pub facing: f32,
}

/// What somebody needs who is about to appear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Around this place.
    pub near: Vec3,
    /// How far away it can be at most.
    pub search_radius: f32,
    /// How much room there has to be, as a radius.
    pub radius: f32,
    /// Who summons them, and stands at a place that is taken.
    pub summoner: ActorKey,
    /// The ground under that person.
    pub taken: Vec3,
    /// How much room is taken there, as a radius.
    pub taken_radius: f32,
}

/// How far that is which shows that somebody appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// Its art is still being loaded.
    Loading,
    /// It is there.
    Shows,
    /// Its animation is over.
    Over,
}

/// Somebody who is to appear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summons {
    /// Their record.
    pub base: Link<Any>,
    /// Who summons them, in whose cell they appear. They hear it loud where it happens.
    pub summoner: ActorKey,
    /// Where.
    pub place: Vec3,
    /// Where they look to, as angles.
    pub rotation: Vec3,
}

/// A hazard that comes onto the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spill {
    /// Its record.
    pub hazard: Link<Any>,
    /// Near what, whose cell it is in.
    pub at: ReferenceKey,
    /// Where.
    pub place: Vec3,
    /// Where it points to on even ground. Otherwise it lies as its model does.
    pub direction: Option<Vec3>,
    /// Who is to blame for it.
    pub owner: Option<ActorKey>,
    /// How strong it is.
    pub magnitude: f32,
    /// How long it lasts, in seconds. 0 is as long as its record says.
    pub duration: f32,
    /// How wide it is. 0 is as wide as its record says.
    pub radius: f32,
    /// Whether it lasts until somebody ends it. Such a hazard does not come where there is one of its kind already.
    pub lasts: bool,
}

/// Somewhere that the player wants to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// What is there.
    pub reference: ReferenceKey,
    /// How far the player has to go there, in game units.
    pub walk: f32,
}

/// A way on the ground, on which one goes along.
pub trait Way {
    /// Goes on by this much. Gives where that is, and where the way leads to there.
    fn advance(&mut self, distance: f32) -> (Vec3, Vec3);
}

/// Something that the player reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// There is nothing that a guide could lead to (`sMagicGuideNoMarker`).
    NoGoal,
    /// There is no way for a guide (`sMagicGuideNoPath`).
    NoWay,
}

/// How somebody moves through the air or on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// What holds them up.
    pub state: MotionState,
    /// Whether they count as falling.
    pub is_falling: bool,
    /// How fast they move up, in game units per second.
    pub climb: f32,
    /// How far they have fallen.
    pub fallen: f32,
}

/// What holds somebody up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionState {
    /// The ground.
    OnGround,
    /// A jetpack.
    OnJetpack,
    /// Something else, or nothing.
    Other,
}

/// How far away something is that the player holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// How far away.
    pub distance: f32,
    /// How far away it can be at most.
    pub reach: f32,
}

/// A weapon in somebody's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// The number of its slot. The first one is that of the right hand.
    pub slot: u32,
    /// Its enchantment.
    pub enchantment: Option<FormId>,
}
