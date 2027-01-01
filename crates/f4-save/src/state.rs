//! What is in each part of a save that belongs to no form.

use f4_formats::Result;
use f4_forms::FormId;

use crate::{
    Part, Reader, Writer,
    cell::{LoadedCells, PlayerPlace, SkyCell},
    fields::Field,
    item::CreatedMagic,
    location::SharedLocations,
    people::{ActorCauses, AnimationObjects, Explosions, Formations, PairedAnimations, SceneFillers},
    player::{
        Conversation, Globals, InputLayers, Interface, KnownIngredients, KnownStations, PlayerControls, SlowTime,
        SpokenLines, Statistics,
    },
    quest::{SharedQuests, StoryEvents, StoryTeller},
    reference::check_layout,
    sky::{Audio, ScreenEffects, Weather},
};

/// Declares what each part has in it. Those without a type are kept as bytes.
macro_rules! parts {
    ($($(#[$about:meta])* $name:ident $(($type:ty))?,)*) => {
        /// What is in a part of a save. Each variant is that of the same [`Part`].
        ///
        /// Some are not known yet. They are kept as bytes, in which forms are named by their places in the save's
        /// [list](crate::FormNumbers).
        #[derive(Clone, Debug, PartialEq)]
        pub enum PartContents {
            $($(#[$about])* $name(parts!(@type $($type)?)),)*
        }

        impl PartContents {
            /// The part whose contents these are.
            pub const fn part(&self) -> Part {
                match self {
                    $(Self::$name(_) => Part::$name,)*
                }
            }

            /// Reads all contents of a part. Its layout has the version of the whole save.
            ///
            /// # Errors
            ///
            /// If the data is broken, or older than [`OLDEST_LAYOUT`](crate::reference::OLDEST_LAYOUT).
            pub fn read(part: Part, mut reader: Reader<'_>) -> Result<Self> {
                check_layout(&reader)?;
                let contents = match part {
                    $(Part::$name => Self::$name(parts!(@read reader $($type)?)),)*
                };
                reader.finish()?;
                Ok(contents)
            }

            /// Writes it.
            pub fn write(&self, writer: &mut Writer<'_>) {
                match self {
                    $(Self::$name(contents) => parts!(@write contents writer $($type)?),)*
                }
            }
        }
    };
    (@type) => { Vec<u8> };
    (@type $type:ty) => { $type };
    (@read $reader:ident) => { $reader.rest().to_vec() };
    (@read $reader:ident $type:ty) => { <$type as Field>::read(&mut $reader)? };
    (@write $contents:ident $writer:ident) => { $writer.bytes($contents) };
    (@write $contents:ident $writer:ident $type:ty) => { Field::write($contents, $writer) };
}

parts! {
    /// What the player did so far, in numbers.
    Statistics(Statistics),
    /// Where the player is.
    PlayerLocation(PlayerPlace),
    /// Which cells are loaded.
    Cells(LoadedCells),
    /// The values of globals.
    Globals(Globals),
    /// Magic that the game made.
    CreatedObjects(CreatedMagic),
    /// Changes of the whole picture that are going on.
    ScreenEffects(ScreenEffects),
    /// The sky and the weather.
    Weather(Box<Weather>),
    /// What sounds.
    Audio(Audio),
    /// The cells for what is in the sky of each world.
    SkyCells(Vec<SkyCell>),
    /// What scripts forbid the player to do.
    InputLayers(InputLayers),
    /// Which quests start when something happens.
    StoryTeller(Box<StoryTeller>),
    /// Forms that the game made and that are not loaded, so that nothing else gets their numbers.
    UnloadedForms(Vec<FormId>),
    /// What actors do. It belongs to what they think, and is not known yet.
    Processes,
    /// Who fights whom. It belongs to what actors think, and is not known yet.
    Combat,
    /// What menus remember.
    Interface(Box<Interface>),
    /// Who is to blame for what.
    ActorCauses(ActorCauses),
    /// What all locations share.
    Locations(SharedLocations),
    /// What all quests share.
    Quests(SharedQuests),
    /// What the player's hands and feet do.
    PlayerControls(PlayerControls),
    /// What happened and waits for the story teller.
    StoryEvents(StoryEvents),
    /// What the player knows about ingredients.
    Ingredients(KnownIngredients),
    /// The conversation with the player.
    Dialogue(Conversation),
    /// Who takes the empty places of scenes.
    SceneFillers(SceneFillers),
    /// Where groups of people stand.
    Formations(Formations),
    /// What people hold during an animation.
    AnimationObjects(AnimationObjects),
    /// What is on the radio.
    Radio(KnownStations),
    /// Effects that end by themselves, such as bullet holes. They have parts of meshes and states of animations in them,
    /// which are not known yet.
    TemporaryEffects,
    /// The script machine with everything that runs in it. It is not known yet.
    Scripts,
    /// How objects of animations are moving. It has states of animations in it, which are not known yet.
    AnimationObjectPoses,
    /// V.A.T.S.
    Vats(SlowTime),
    /// Animations of several people that belong together.
    PairedAnimations(PairedAnimations),
    /// What the main loop itself remembers, which is nothing.
    MainLoop(()),
    /// Which lines were spoken.
    SpokenLines(SpokenLines),
    /// Explosions that go on.
    Explosions(Explosions),
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::PartContents;
    use crate::{FormNumbers, Part, Reader, Writer, sky::EffectController};

    /// Reads a part, and checks that it gives the same bytes again.
    fn read(part: Part, data: &[&[u8]]) -> PartContents {
        let data = data.concat();
        let mut numbers = FormNumbers::default();
        let contents = PartContents::read(part, Reader::new(&data, &numbers, 68)).unwrap();
        assert_eq!(contents.part(), part);
        let mut writer = Writer::new(&mut numbers);
        contents.write(&mut writer);
        assert_eq!(writer.finish(), data);
        contents
    }

    #[test]
    fn every_part_has_contents_of_its_own() {
        // All 0 is valid for each of them, in some length.
        for part in Part::ALL {
            let numbers = FormNumbers::default();
            let contents =
                (0..200).find_map(|length| PartContents::read(part, Reader::new(&vec![0; length], &numbers, 68)).ok());
            assert_eq!(contents.unwrap().part(), part);
        }
    }

    #[test]
    fn effects_of_the_weather_are_there_if_their_bits_are() {
        let sky = [0; 6 * 3 + 11 * 4];
        let start =
            [&2.0f32.to_le_bytes()[..], &1.0f32.to_le_bytes(), &[1], &[9, 0, 0, 0], &[0], &[0x40, 0, 1]].concat();
        let end: &[u8] = &[0x40, 0, 2, 68, 1 << 2, 0xaa, 8, 0, 0, 0];
        let controller = [0x40, 0, 3, 0x40, 0, 4, 0x40, 0, 5, 0x40, 0, 6];
        let data: [&[u8]; _] = [&sky, &[0b10], &start, &[2, 1], &controller, end];
        let PartContents::Weather(weather) = read(Part::Weather, &data) else { panic!("no weather") };
        assert_eq!(weather.effect, None);
        let effect = weather.last_effect.unwrap();
        assert_eq!((effect.lifetime, effect.number, effect.art, effect.flags), (2.0, 9, FormId(2), 8));
        assert_eq!(effect.animation.contents, [0xaa]);
        let EffectController::Camera { turns: true, controller } = effect.controller else {
            panic!("{:?}", effect.controller)
        };
        assert_eq!((controller.target, controller.facing), (FormId(3), FormId(6)));

        let numbers = FormNumbers::default();
        let other_bit = [&sky[..], &[0b100]].concat();
        assert!(PartContents::read(Part::Weather, Reader::new(&other_bit, &numbers, 68)).is_err());
    }

    #[test]
    fn states_of_an_animation_stand_behind_all_who_take_part() {
        let data: [&[u8]; _] = [
            &[1, 0, 0, 0],                // one animation
            &0.5f32.to_le_bytes(),        //
            &[2, 0, 0, 0, 2, 0, 0, 0],    // two people
            &[0x40, 0, 1, 1, 0, b'A', 1], // the first one
            &[0x40, 0, 2, 1, 0, b'B', 0], // the second one
            &[7, 0, 0, 0, 8, 0, 0, 0],    // their states
        ];
        let PartContents::PairedAnimations(paired) = read(Part::PairedAnimations, &data) else { panic!("none") };
        let people = &paired.animations.0[0].participants;
        assert_eq!((people[0].0.reference, people[0].1), (FormId(1), 7));
        assert_eq!((people[1].0.reference, people[1].1), (FormId(2), 8));
    }

    #[test]
    fn loaded_cells_are_a_square() {
        let data: [&[u8]; _] = [
            &[1 << 2, 0x40, 0, 9, 2, 1], // 258 deaths
            &[2, 0, 0, 0],
            &[0, 0, 0, 0x80, 0, 1, 0, 0, 0, 0x80, 0, 2],
            &[1 << 2, 0x40, 0, 5],
        ];
        let PartContents::Cells(cells) = read(Part::Cells, &data) else { panic!("no cells") };
        assert_eq!(cells.deaths[0].count, 258);
        assert_eq!(cells.created, [0, 0xff00_0001, 0, 0xff00_0002].map(FormId));
        assert_eq!(cells.waiting, [FormId(5)]);

        let numbers = FormNumbers::default();
        for side in [0x7fff, 0xffff_ffffu32] {
            let broken = [&[0][..], &side.to_le_bytes(), &[0; 20]].concat();
            assert!(PartContents::read(Part::Cells, Reader::new(&broken, &numbers, 68)).is_err(), "{side}");
        }
    }

    #[test]
    fn layers_of_input_have_their_names() {
        let data: [&[u8]; _] =
            [&[1, 0], &[4, 0, 0, 0, 1, 0, 0, 0], &[4, 0, 0, 0], &[0xfe, 0xff, 0xff, 0xff, 3, 0, 0, 0], &[2, 0], b"Hi"];
        let PartContents::InputLayers(layers) = read(Part::InputLayers, &data) else { panic!("no layers") };
        let layer = &layers.layers.0[0];
        assert_eq!((layers.highest, layer.number, layer.controls, layer.others), (4, 4, 0xffff_fffe, 3));
        assert_eq!(&*layer.name.0, b"Hi");
    }

    #[test]
    fn what_is_not_known_stays_as_bytes() {
        assert_eq!(read(Part::Combat, &[&[1, 2, 3]]), PartContents::Combat(vec![1, 2, 3]));
        assert_eq!(read(Part::MainLoop, &[]), PartContents::MainLoop(()));
        let numbers = FormNumbers::default();
        assert!(PartContents::read(Part::MainLoop, Reader::new(&[0], &numbers, 68)).is_err());
        assert!(
            PartContents::read(Part::MainLoop, Reader::new(&[], &numbers, 65)).is_err(),
            "a layout that is too old"
        );
    }
}
