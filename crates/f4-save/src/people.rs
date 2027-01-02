//! What a save says about several actors or references together.

use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, Text, fields},
};

fields! {
    /// Who is to blame for what ([`Part::ActorCauses`](crate::Part::ActorCauses)).
    pub struct ActorCauses {
        /// The number of the next one.
        pub next: u32,
        /// Everybody who is to blame for something that still goes on.
        pub causes: Vec<ActorCause>,
    }

    /// Somebody who is to blame for something, such as a fire that spreads.
    pub struct ActorCause {
        /// Where it began, in game units.
        pub origin: [f32; 3],
        /// Its number.
        pub number: i32,
        /// Who it was.
        pub actor: FormId,
    }

    /// Who takes the empty places of scenes ([`Part::SceneFillers`](crate::Part::SceneFillers)). The original adds
    /// nobody, so there are none in any save.
    pub struct SceneFillers {
        /// The people.
        pub people: Vec<SceneFiller>,
    }

    /// Somebody who takes an empty place of a scene.
    pub struct SceneFiller {
        /// Who it is.
        pub actor: FormId,
        /// When they were seen last, in seconds from the moment of saving.
        pub seen_time: f32,
        /// Whether they do something else for now.
        pub is_suspended: bool,
    }

    /// Where groups of people stand ([`Part::Formations`](crate::Part::Formations)).
    pub struct Formations {
        /// Those who follow.
        pub followers: Vec<Follower>,
        /// Those who are followed.
        pub leaders: Vec<Leader>,
    }

    /// Somebody who follows in a group.
    pub struct Follower {
        /// Who it is.
        pub actor: FormId,
        /// Until when this counts, in seconds from the moment of saving.
        pub expiration: f32,
        /// Their group among those who follow.
        pub group: i32,
        /// How far their row is from the next one.
        pub relative_spacing: f32,
        /// That of all rows up to theirs together.
        pub absolute_spacing: f32,
        /// How far they go to the side, which is 1 at first. What it is compared with is not known yet.
        pub side_offset: f32,
    }

    /// Somebody who is followed by a group.
    pub struct Leader {
        /// Who it is.
        pub actor: FormId,
        /// Until when this counts, in seconds from the moment of saving.
        pub expiration: f32,
        /// Who follows.
        pub followers: Vec<FormId>,
    }

    /// What people hold during an animation ([`Part::AnimationObjects`](crate::Part::AnimationObjects)).
    pub struct AnimationObjects {
        /// The number of what it forbids the player to do, in [`Part::InputLayers`](crate::Part::InputLayers), or
        /// `7FFFFFFF`.
        pub input_layer: u32,
        /// The things.
        pub objects: LongList<AnimationObject>,
    }

    /// Something that somebody holds during an animation.
    pub struct AnimationObject {
        /// Who holds it.
        pub holder: FormId,
        /// What it is.
        pub object: FormId,
        /// Whether it is seen.
        pub is_visible: bool,
    }

    /// Animations of several people that belong together
    /// ([`Part::PairedAnimations`](crate::Part::PairedAnimations)).
    pub struct PairedAnimations {
        /// The animations.
        pub animations: LongList<PairedAnimation>,
    }

    /// Somebody who takes part in an animation.
    pub struct Participant {
        /// Who it is.
        pub reference: FormId,
        /// The event that begins their animation.
        pub event: Text,
        /// Whether the camera had to go behind the player for it.
        pub changed_camera: bool,
    }

    /// Explosions that go on ([`Part::Explosions`](crate::Part::Explosions)).
    pub struct Explosions {
        /// References that are only there for a short time.
        pub references: Vec<ShortReference>,
    }

    /// A reference that is only there for a short time.
    pub struct ShortReference {
        /// The reference.
        pub reference: FormId,
        /// How long it still stays, in seconds.
        pub timer: f32,
    }
}

/// An animation that several people do together.
#[derive(Clone, Debug, PartialEq)]
pub struct PairedAnimation {
    /// How far it is. In which unit is not known yet.
    pub time_offset: f32,
    /// How many people are in it now.
    pub present: u32,
    /// Who takes part, and for each of them how far they are. Which number means what is not known yet.
    pub participants: Vec<(Participant, u32)>,
}

impl Field for PairedAnimation {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let (time_offset, present) = (Field::read(reader)?, Field::read(reader)?);
        // First come all people, and then how far each of them is.
        let LongList(people) = Field::read(reader)?;
        let participants =
            people.into_iter().map(|person| Ok((person, Field::read(reader)?))).collect::<Result<_>>()?;
        Ok(Self { time_offset, present, participants })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.time_offset.write(writer);
        self.present.write(writer);
        // No save has room for a list that is longer.
        u32::try_from(self.participants.len()).unwrap_or(u32::MAX).write(writer);
        self.participants.iter().for_each(|(person, _)| person.write(writer));
        self.participants.iter().for_each(|(_, state)| state.write(writer));
    }
}
