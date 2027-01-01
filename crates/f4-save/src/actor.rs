//! What changed about an actor.

use f4_formats::Result;
use f4_forms::FormId;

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

/// What only actors have, as far as it is known.
///
/// It can end with bytes, in which forms are named by their places in the save's [list](crate::FormNumbers).
#[derive(Clone, Debug, PartialEq)]
pub enum OnlyActor {
    /// They think. What they think is not known yet, and neither is anything behind it.
    Thinking {
        /// When they thought last.
        last: LastThought,
        /// The rest.
        unread: Vec<u8>,
    },
    /// They do not think, but something still controls how they move. That is not known yet, and neither is anything
    /// behind it.
    Moving {
        /// How they are.
        condition: Box<Condition>,
        /// How they move, and the rest.
        unread: Vec<u8>,
    },
    /// They do not think, but fight. That is not known yet, and neither is anything behind it.
    Fighting {
        /// How they are.
        condition: Box<Condition>,
        /// What the running game notes about them. The bits are not known yet.
        flags: u32,
        /// How they fight, and the rest.
        unread: Vec<u8>,
    },
    /// Everything is known.
    Idle {
        /// How they are.
        condition: Box<Condition>,
        /// What the running game notes about them. The bits are not known yet.
        flags: u32,
        /// The rest.
        circumstances: Box<Circumstances>,
    },
}

fields! {
    /// When an actor thought last.
    pub struct LastThought {
        /// The hour of the day, or -1.
        pub hour: f32,
        /// The day. Where its numbers begin is not known yet.
        pub day: u32,
    }

    /// How an actor is. Times are in seconds.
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
            None => Some(OnlyActor::read(attention.is_some(), &mut reader)?),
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
    fn read(is_thinking: bool, reader: &mut Reader<'_>) -> Result<Self> {
        if is_thinking {
            return Ok(Self::Thinking { last: Field::read(reader)?, unread: reader.rest().to_vec() });
        }
        let condition = Box::new(Field::read(reader)?);
        if Field::read(reader)? {
            return Ok(Self::Moving { condition, unread: reader.rest().to_vec() });
        }
        let flags = reader.read()?;
        if Field::read(reader)? {
            return Ok(Self::Fighting { condition, flags, unread: reader.rest().to_vec() });
        }
        Ok(Self::Idle { condition, flags, circumstances: Box::new(Field::read(reader)?) })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Thinking { last, unread } => {
                last.write(writer);
                writer.bytes(unread);
            }
            Self::Moving { condition, unread } => {
                condition.write(writer);
                true.write(writer);
                writer.bytes(unread);
            }
            Self::Fighting { condition, flags, unread } => {
                condition.write(writer);
                false.write(writer);
                flags.write(writer);
                true.write(writer);
                writer.bytes(unread);
            }
            Self::Idle { condition, flags, circumstances } => {
                condition.write(writer);
                false.write(writer);
                flags.write(writer);
                false.write(writer);
                circumstances.write(writer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{Attention, ChangedActor, LastThought, Modifiers, OnlyActor};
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
        let Some(OnlyActor::Idle { condition, flags, circumstances }) = actor.actor else { panic!("not idle") };
        assert_eq!((condition.killer, condition.state.life), (FormId(0x14), 2));
        assert_eq!(condition.health, Modifiers { damage: -30.0, ..Modifiers::default() });
        let casts = condition.casters.0.each_ref().map(|caster| caster.as_ref().map(|caster| caster.magic.spell));
        assert_eq!(casts, [None, None, None, Some(FormId(0x0f))]);
        assert_eq!(condition.added_spells.0, [FormId(0x0f)]);
        assert_eq!((flags, circumstances.persuaded_day, circumstances.used_powers.0[0].left), (5, 9, 1.0));
        assert_eq!(circumstances.perks.unwrap().ranks[0].rank, 2);
    }

    #[test]
    fn what_actors_think_and_how_they_move_and_fight_stays_as_bytes() {
        let thinking = [&12.5f32.to_le_bytes()[..], &[7, 0, 0, 0], &[1, 2, 3]].concat();
        let actor = read(3, &thinking);
        assert_eq!(actor.attention, Some(Attention::Low));
        let expected = OnlyActor::Thinking { last: LastThought { hour: 12.5, day: 7 }, unread: vec![1, 2, 3] };
        assert_eq!(actor.actor, Some(expected));

        let moving = [&condition()[..], &[1], &[1, 2, 3]].concat();
        let Some(OnlyActor::Moving { unread, .. }) = read(-1, &moving).actor else { panic!("not moving") };
        assert_eq!(unread, [1, 2, 3]);

        let fighting = [&condition()[..], &[0, 5, 0, 0, 0, 1], &[1, 2, 3]].concat();
        let Some(OnlyActor::Fighting { flags, unread, .. }) = read(-1, &fighting).actor else { panic!("no fight") };
        assert_eq!((flags, &unread[..]), (5, &[1, 2, 3][..]));
    }

    #[test]
    fn an_actor_with_something_that_cannot_be_is_an_error() {
        let numbers = FormNumbers::default();
        let read = |data: &[u8]| ChangedActor::read(ACTOR, ReferenceChanges::empty(), Reader::new(data, &numbers, 68));
        assert!(read(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).is_err(), "a level of thinking");

        let start = [&[0xff; 4][..], &[0; 4]].concat();
        let valid = [&start[..], &condition(), &[1]].concat();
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
