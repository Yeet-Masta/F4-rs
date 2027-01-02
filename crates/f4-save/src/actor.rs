//! What changed about an actor.

pub mod fight;
pub mod mind;
pub mod movement;
pub mod player;

use f4_formats::Result;
use f4_forms::FormId;

pub use self::{
    fight::Fight,
    mind::{LastThought, Mind},
    movement::Movement,
    player::SavedPlayer,
};
use crate::{
    Reader, ReferenceChanges, Writer,
    extra::{ActorValues, Magic},
    fields::{self, Field, LongList, fields, read_part, write_part},
    reference::{ACTOR_EXTRA, Block, ChangedPlace, ChangedReference, check_layout},
};

/// What a save says about an actor.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedActor {
    /// Where they are.
    pub place: ChangedPlace,
    /// How closely the game looks at them. Nothing means that they do not think at all.
    pub attention: Option<Attention>,
    /// What the running game notes about them. The bits are not known yet.
    pub flags: u32,
    /// What they share with objects.
    pub reference: ChangedReference,
    /// What only actors have. It is missing if something in front of it is not [known](ChangedReference::unread).
    pub actor: Option<OnlyActor>,
}

/// How closely the game looks at what an actor does, from near to far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Attention {
    /// They do everything.
    High = 0,
    /// They do nearly everything.
    MiddleHigh = 1,
    /// They do a little.
    MiddleLow = 2,
    /// They only get to where they should be.
    Low = 3,
}

/// What only actors have, in the order of the file. Its default is somebody who does not think and stands still.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnlyActor {
    /// What they think, if they do.
    pub mind: Option<Box<Mind>>,
    /// How they are.
    pub condition: Box<Condition>,
    /// How they move, if something controls that.
    pub movement: Option<Box<Movement>>,
    /// What the running game notes about them. The bits are not known yet.
    pub flags: u32,
    /// How they fight, if they do.
    pub fight: Option<Box<Fight>>,
    /// What else there is about them.
    pub circumstances: Box<Circumstances>,
    /// What only the player has.
    pub player: Option<Box<SavedPlayer>>,
}

fields! {
    /// How an actor is. Times are in seconds.
    #[derive(Default)]
    pub struct Condition {
        /// Which sounds tell the actor when they end.
        pub sounds: u8,
        /// Until they look for targets again.
        pub target_timer: f32,
        /// For what they say.
        pub voice_timer: f32,
        /// How long ago they were updated.
        pub since_update: f32,
        /// Until others look at the dead body.
        pub body_timer: f32,
        /// What their action has to do with. It depends on the action.
        pub action_value: u32,
        /// For their action.
        pub action_timer: f32,
        /// How far they are in falling to ash or to goo.
        pub critical_stage: u32,
        /// When they stole last.
        pub theft_time: u32,
        /// When they were seen last.
        pub seen_time: u32,
        /// How thin, muscular and fat they are.
        pub weight: [f32; 3],
        /// Who killed them.
        pub killer: FormId,
        /// What they are doing with their body.
        pub state: ActorState,
        /// What they cast.
        pub casters: Casters,
        /// What they would cast, by where it comes from as in [`Casters`].
        pub chosen_spells: [FormId; 4],
        /// Which power they would use.
        pub chosen_power: FormId,
        /// How health differs from its base.
        pub health: Modifiers,
        /// How action points differ from their base.
        pub action_points: Modifiers,
        /// How stamina, which the engine still knows, differs from its base.
        pub stamina: Modifiers,
        /// How radiation differs from its base.
        pub radiation: Modifiers,
        /// The other actor values.
        pub values: ActorValues,
        /// Spells that their base does not have.
        pub added_spells: LongList<FormId>,
    }

    /// What an actor is doing with their body. The numbers are those of the running game.
    #[derive(Default)]
    pub struct ActorState {
        /// How they move. The bits are not known yet.
        pub movement: u16,
        /// Whether they fly, take off and so on.
        pub flying: u8,
        /// Whether they live: 0 alive, 1 dying, 2 dead, 3 unconscious, 6 restrained, 7 down but essential, 8
        /// bleeding out.
        pub life: u8,
        /// Whether something knocked them down.
        pub knocked: u8,
        /// How far they are in a blow.
        pub melee_attack: u8,
        /// Whether they talk to the player.
        pub is_talking_to_player: bool,
        /// Whether they always run.
        pub is_forced_to_run: bool,
        /// Whether they always sneak.
        pub is_forced_to_sneak: bool,
        /// Whether they look at something.
        pub is_tracking: bool,
        /// Whether they are coming back to life.
        pub is_reanimating: bool,
        /// Whether their weapon is drawn.
        pub weapon: u8,
        /// Whether they want to block.
        pub wants_to_block: bool,
        /// How they recoil.
        pub recoil: u8,
        /// Whether they may fly.
        pub may_fly: bool,
        /// Whether they stagger.
        pub is_staggered: bool,
        /// Whether something is in the way of their flight.
        pub is_flight_blocked: bool,
        /// How they stand.
        pub stance: u8,
        /// Whether their gun is down, ready, firing and so on.
        pub gun: u8,
        /// Whether they use something, such as furniture.
        pub interacting: u8,
        /// Whether their body turns with their look.
        pub is_turning_to_look: bool,
        /// Whether they share an animation with somebody.
        pub is_paired: bool,
    }

    /// Something that an actor casts.
    pub struct Caster {
        /// What they cast.
        pub magic: Magic,
        /// What it cost so far.
        pub charged: f32,
        /// What is seen before it begins.
        pub art: FormId,
        /// The bits are not known yet.
        pub flags: u32,
        /// How it is animated.
        pub animation: Block,
    }

    /// What else there is about an actor.
    #[derive(Default)]
    pub struct Circumstances {
        /// Powers that they used, which have to wait before the next time.
        pub used_powers: LongList<UsedPower>,
        /// The day on which somebody last frightened or bribed them.
        pub persuaded_day: u32,
        /// How long they have been under water, in seconds.
        pub under_water: f32,
        /// The branch of dialogue that they are in, and do not leave.
        pub dialogue_branch: FormId,
        /// Whether they are about to change their race.
        pub is_changing_race: bool,
        /// More of what the running game notes about them. The bits are not known yet.
        pub more_flags: u32,
        /// Perks, if they ever had any.
        pub perks: Option<Perks>,
        /// How their face moves while they speak.
        pub speaking_face: FormId,
    }

    /// A power that was used.
    pub struct UsedPower {
        /// The power.
        pub power: FormId,
        /// Until it can be used again. In which unit is not known yet.
        pub left: f32,
    }

    /// The perks of an actor.
    pub struct Perks {
        /// Perks with their ranks.
        pub ranks: Vec<PerkRank>,
        /// Perks for good.
        pub permanent: Vec<FormId>,
        /// Perks that something gives them as long as it is there.
        pub temporary: Vec<TemporaryPerk>,
    }

    /// A perk with its rank.
    pub struct PerkRank {
        /// The perk.
        pub perk: FormId,
        /// The rank.
        pub rank: u8,
    }

    /// A perk that something gives.
    pub struct TemporaryPerk {
        /// The perk.
        pub perk: FormId,
        /// How many things give it.
        pub givers: u32,
    }
}

/// How an actor value differs from its base.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Modifiers {
    /// For good.
    pub permanent: f32,
    /// For a time.
    pub temporary: f32,
    /// What was used up, such as lost health.
    pub damage: f32,
}

impl Modifiers {
    /// How many there are. Saves say it each time.
    const COUNT: u32 = 3;
}

impl Field for Modifiers {
    fn read(reader: &mut Reader<'_>) -> fields::Result<Self> {
        let count: u32 = reader.read()?;
        if count != Self::COUNT {
            return Err(reader.invalid(format!("{count} modifiers of an actor value")).into());
        }
        let [permanent, temporary, damage] = reader.read()?;
        Ok(Self { permanent, temporary, damage })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        Self::COUNT.write(writer);
        [self.permanent, self.temporary, self.damage].write(writer);
    }
}

/// What an actor casts with the left hand, the right hand, otherwise, and at once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Casters(pub [Option<Caster>; 4]);

impl Field for Casters {
    fn read(reader: &mut Reader<'_>) -> fields::Result<Self> {
        let used: u8 = reader.read()?;
        let mut casters = Self::default();
        if used >> casters.0.len() != 0 {
            return Err(reader.invalid(format!("the bits {used:#04x} for what an actor casts with")).into());
        }
        for (index, caster) in casters.0.iter_mut().enumerate() {
            *caster = read_part(reader, used >> index & 1 != 0)?;
        }
        Ok(casters)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let used =
            (0..).zip(&self.0).filter(|(_, caster)| caster.is_some()).fold(0u8, |used, (index, _)| used | 1 << index);
        used.write(writer);
        self.0.iter().for_each(|caster| write_part(caster, writer));
    }
}

impl Attention {
    /// What saves have for an actor who does not think.
    const NONE: i32 = -1;

    fn from_number(number: i32) -> Option<Self> {
        [Self::High, Self::MiddleHigh, Self::MiddleLow, Self::Low].into_iter().find(|&level| level as i32 == number)
    }
}

impl ChangedActor {
    /// Reads all contents of the changed form `form`.
    ///
    /// # Errors
    ///
    /// If the data is broken, or older than [`OLDEST_LAYOUT`](crate::reference::OLDEST_LAYOUT).
    pub fn read(form: FormId, changes: ReferenceChanges, mut reader: Reader<'_>) -> Result<Self> {
        check_layout(&reader)?;
        let place = ChangedPlace::read(form, changes, &mut reader)?;
        let attention = match reader.read()? {
            Attention::NONE => None,
            number => Some(
                Attention::from_number(number)
                    .ok_or_else(|| reader.invalid(format!("no process has the level {number}")))?,
            ),
        };
        let flags = reader.read()?;
        let reference = ChangedReference::read(changes, ACTOR_EXTRA, &mut reader)?;
        let actor = match &reference.unread {
            None => Some(OnlyActor::read(form, attention, &mut reader)?),
            Some(_) => None,
        };
        reader.finish()?;
        Ok(Self { place, attention, flags, reference, actor })
    }

    /// Writes it. Whoever does that also says which bits are set, and each bit needs its part.
    pub fn write(&self, writer: &mut Writer<'_>) {
        self.place.write(writer);
        self.attention.map_or(Attention::NONE, |attention| attention as i32).write(writer);
        self.flags.write(writer);
        self.reference.write(writer);
        if let Some(actor) = &self.actor {
            actor.write(writer);
        }
    }
}

impl OnlyActor {
    /// The player, as a form.
    const PLAYER: FormId = FormId(0x14);

    fn read(form: FormId, attention: Option<Attention>, reader: &mut Reader<'_>) -> fields::Result<Self> {
        Ok(Self {
            mind: attention.map(|attention| Mind::read(attention, reader).map(Box::new)).transpose()?,
            condition: Field::read(reader)?,
            movement: Field::read(reader)?,
            flags: Field::read(reader)?,
            fight: Field::read(reader)?,
            circumstances: Field::read(reader)?,
            player: (form == Self::PLAYER).then(|| SavedPlayer::read(reader).map(Box::new)).transpose()?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        if let Some(mind) = &self.mind {
            mind.write(writer);
        }
        self.condition.write(writer);
        self.movement.write(writer);
        self.flags.write(writer);
        self.fight.write(writer);
        self.circumstances.write(writer);
        if let Some(player) = &self.player {
            player.write(writer);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{Attention, ChangedActor, LastThought, Modifiers, OnlyActor, SavedPlayer, mind::Depth};
    use crate::{FormNumbers, Reader, ReferenceChanges, Writer};

    const ACTOR: FormId = FormId(0x0100_0800);

    /// Reads an actor without changes of a reference, and checks that it gives the same bytes again.
    fn read(attention: i32, rest: &[u8]) -> ChangedActor {
        let data = [&attention.to_le_bytes()[..], &[0x10, 0, 0, 0], rest].concat();
        let mut numbers = FormNumbers::default();
        let actor = ChangedActor::read(ACTOR, ReferenceChanges::empty(), Reader::new(&data, &numbers, 68)).unwrap();
        let mut writer = Writer::new(&mut numbers);
        actor.write(&mut writer);
        assert_eq!(writer.finish(), data);
        assert_eq!(actor.flags, 0x10);
        actor
    }

    /// How an actor is who casts something at once, lost 30 of the health and has one more spell.
    fn condition() -> Vec<u8> {
        let modifiers = |damage: f32| [&[3, 0, 0, 0][..], &[0; 8], &damage.to_le_bytes()].concat();
        [
            &[0; 1 + 9 * 4 + 12][..],
            &[0x40, 0, 0x14],             // the killer
            &[0, 0, 0, 2],                // neither moving nor flying, but dead
            &[0; 18],                     // the rest of the state
            &[0b1000],                    // casts at once
            &[2, 0, 0, 0],                // the state of that
            &[0x40, 0, 0x0f],             // the spell
            &[0; 8 + 3 + 4],              // times, costs and the target
            &[0; 4 + 3 + 4],              // what only actors have
            &[68, 0],                     // no animation
            &[0; 5 * 3],                  // chosen spells
            &modifiers(-30.0),            // health
            &modifiers(0.0),              // action points
            &modifiers(0.0),              // stamina
            &modifiers(0.0),              // radiation
            &[0, 0],                      // no other values
            &[1, 0, 0, 0, 0x40, 0, 0x0f], // one more spell
        ]
        .concat()
    }

    #[test]
    fn an_idle_actor_is_known_completely() {
        let rest = [
            &condition()[..],
            &[0, 5, 0, 0, 0, 0],                               // not moving, flags, not fighting
            &[1, 0, 0, 0, 0x40, 0, 0x0f, 0, 0, 0x80, 0x3f],    // a power for 1 more
            &[9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], // persuaded on day 9
            &[1],                                              // has perks
            &[1 << 2, 0x40, 0, 0x0f, 2],                       // one with its rank
            &[0, 0],                                           // no others
            &[0, 0, 0],                                        // no face
        ]
        .concat();
        let actor = read(-1, &rest);
        assert_eq!(actor.attention, None);
        let OnlyActor { mind: None, condition, movement: None, flags, fight: None, circumstances, player: None } =
            actor.actor.unwrap()
        else {
            panic!("not idle")
        };
        assert_eq!((condition.killer, condition.state.life), (FormId(0x14), 2));
        assert_eq!(condition.health, Modifiers { damage: -30.0, ..Modifiers::default() });
        let casts = condition.casters.0.each_ref().map(|caster| caster.as_ref().map(|caster| caster.magic.spell));
        assert_eq!(casts, [None, None, None, Some(FormId(0x0f))]);
        assert_eq!(condition.added_spells.0, [FormId(0x0f)]);
        assert_eq!((flags, circumstances.persuaded_day, circumstances.used_powers.0[0].left), (5, 9, 1.0));
        assert_eq!(circumstances.perks.unwrap().ranks[0].rank, 2);
    }

    /// Nothing after how somebody is: not moving, not fighting, and nothing else about them.
    const NOTHING_ELSE: [u8; 1 + 4 + 1 + 4 + 4 + 4 + 3 + 1 + 4 + 1 + 3] = [0; 30];

    /// What somebody thinks who has nothing to do.
    fn mind() -> Vec<u8> {
        [
            &12.5f32.to_le_bytes()[..],
            &[7, 0, 0, 0],                        // the day
            &[0],                                 // no sizes
            &[0; 3],                              // no package
            &[0x21],                              // flags
            &[0; 4 + 3],                          // not down, and uses nothing
            &(-2i32).to_le_bytes(),               // things to activate
            &[0; 4 + 4 + 1],                      // times and damage
            &[3, 0],                              // the third target
            &[0; 8 + 3],                          // no delay, no list
            &[2 << 2, 0x40, 0, 0x14, 0x40, 0, 7], // two places
            &[1],                                 // no fights
            &[0; 3 + 1],                          // no topic, and in their place
        ]
        .concat()
    }

    #[test]
    fn what_somebody_thinks_depends_on_how_closely_the_game_looks() {
        let low = [&mind()[..], &condition(), &NOTHING_ELSE].concat();
        let actor = read(3, &low);
        assert_eq!(actor.attention, Some(Attention::Low));
        let mind_of_low = actor.actor.unwrap().mind.unwrap();
        assert_eq!((mind_of_low.attention(), &mind_of_low.depth), (Attention::Low, &Depth::Low));
        let basics = &mind_of_low.basics;
        assert_eq!(basics.last, LastThought { hour: 12.5, day: 7 });
        assert_eq!((basics.flags, basics.activations, basics.target_place), (0x21, -2, 3));
        assert_eq!(basics.places, [FormId(0x14), FormId(7)]);
        assert!(basics.ignores_combat);

        let middle = [&mind()[..], &(-1i32).to_le_bytes(), &condition(), &NOTHING_ELSE].concat();
        let mind_of_middle = read(2, &middle).actor.unwrap().mind.unwrap();
        assert_eq!(mind_of_middle.depth, Depth::MiddleLow { package_hour: -1 });
        assert_eq!(mind_of_middle.basics, mind_of_low.basics);
    }

    #[test]
    fn somebody_who_moves_has_helpers() {
        let moving = [
            &condition()[..],
            &[1],                               // moves
            &[0; 4 + 4],                        // nothing waits
            &[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1], // by an animation, flying, on a path that stays
            &[0; 4 + 4],                        // no helpers
            &[0],                               // no animations of them in a save
            &NOTHING_ELSE[1..],
        ]
        .concat();
        let movement = read(-1, &moving).actor.unwrap().movement.unwrap();
        assert_eq!((movement.kind, movement.is_flying, movement.has_helpers), (2, true, false));
        assert!(movement.is_path_static && movement.idle.is_none());
    }

    #[test]
    fn only_the_player_has_a_part_of_their_own() {
        let contents = |rest: &[u8]| [&[0xff; 4][..], &[0; 4], &condition(), &NOTHING_ELSE, rest].concat();
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        SavedPlayer::default().write(&mut writer);
        let data = contents(&writer.finish());
        let read = |form, data: &[u8]| {
            ChangedActor::read(form, ReferenceChanges::empty(), Reader::new(data, &numbers, 68)).ok()?.actor
        };
        let player = read(FormId(0x14), &data).expect("the player");
        assert_eq!(player.player.as_deref(), Some(&SavedPlayer::default()));
        assert!(read(ACTOR, &data).is_none(), "somebody else has it too");
        assert!(read(FormId(0x14), &contents(&[])).is_none(), "the player has none");
        assert!(read(ACTOR, &contents(&[])).expect("somebody else").player.is_none());
    }

    #[test]
    fn an_actor_with_something_that_cannot_be_is_an_error() {
        let numbers = FormNumbers::default();
        let read = |data: &[u8]| ChangedActor::read(ACTOR, ReferenceChanges::empty(), Reader::new(data, &numbers, 68));
        assert!(read(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).is_err(), "a level of thinking");

        let start = [&[0xff; 4][..], &[0; 4]].concat();
        let valid = [&start[..], &condition(), &NOTHING_ELSE].concat();
        assert!(read(&valid).is_ok());
        let casters = start.len() + 1 + 9 * 4 + 12 + 3 + 22;
        let modifiers = casters + 1 + 22 + 11 + 2 + 15;
        for (place, value) in [(casters, 0b1_1000), (modifiers, 2)] {
            let mut broken = valid.clone();
            broken[place] = value;
            assert!(read(&broken).is_err(), "{value} at {place}");
        }
    }
}
