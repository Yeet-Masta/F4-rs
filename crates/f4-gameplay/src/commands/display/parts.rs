//! The parts of the game that one can switch on and off in the console.

use bitflags::bitflags;

bitflags! {
    /// Parts of what one sees and hears, and of what goes on by itself.
    ///
    /// The last ones are not switched, but changed in some other way. They are here, so that
    /// [`followed`](super::Display::followed) can name them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Parts: u64 {
        /// All menus, also those that are always there.
        const MENUS = 1;
        /// The sky with the weather in it.
        const SKY = 1 << 1;
        /// Grass.
        const GRASS = 1 << 2;
        /// Trees, which are things of the type `TREE`.
        const TREES = 1 << 3;
        /// Water near the player.
        const WATER = 1 << 4;
        /// Water of what is far away.
        const FAR_WATER = 1 << 5;
        /// Marks of hits, and others that lie on things.
        const MARKS = 1 << 6;
        /// What is done to the picture when all is drawn, such as getting used to light.
        const FINISH = 1 << 7;
        /// That things are left out of which was worked out before that one cannot see them from here.
        const PREPARED_SIGHT = 1 << 8;
        /// What stops and carries the player.
        const COLLISION = 1 << 9;
        /// Scripts.
        const SCRIPTS = 1 << 10;
        /// That the gamepad shakes.
        const SHAKING = 1 << 11;
        /// A camera from behind that animators use: it never turns back by itself.
        const ANIMATOR_CAMERA = 1 << 12;
        /// Lines around each cell.
        const BORDERS = 1 << 13;
        /// The world as wires.
        const WIREFRAME = 1 << 14;
        /// The world in one flat color for each thing.
        const LITE_BRITE = 1 << 15;
        /// Light that goes through skin.
        const SKIN_LIGHT = 1 << 16;
        /// Beams around the sun.
        const SUNBEAMS = 1 << 17;
        /// That people move.
        const MOVEMENT = 1 << 18;
        /// That people play their animations.
        const ANIMATIONS = 1 << 19;
        /// That the graphics card says what is hidden.
        const OCCLUSION_QUERIES = 1 << 20;
        /// That marks are drawn a little nearer than what they lie on.
        const MARKS_IN_FRONT = 1 << 21;
        /// What was not seen yet on the map of the surroundings is dark.
        const UNSEEN_ON_MAP = 1 << 22;
        /// Numbers about magic over the picture.
        const MAGIC_NUMBERS = 1 << 23;
        /// Effects that change the whole picture (`IMAD`).
        const PICTURE_EFFECTS = 1 << 24;
        /// Dust and the like that the weather lets float in the air.
        const FLOATING_PARTICLES = 1 << 25;

        /// What is drawn of everything that is far away: [`hidden_far`](super::Display::hidden_far).
        const FAR = 1 << 32;
        /// Where the fog is: [`fog`](super::Display::fog).
        const FOG = 1 << 33;
        /// How far one sees: [`farthest`](super::Display::farthest).
        const FARTHEST = 1 << 34;
        /// How bright and colorful the picture is: [`look`](super::Display::look).
        const LOOK = 1 << 35;
        /// Things that one goes through: [`passable`](super::Display::passable).
        const PASSABLE = 1 << 36;
        /// Time that stands still: [`is_frozen`](super::Display::is_frozen).
        const TIME = 1 << 37;
        /// The camera that flies: [`flies`](super::Display::flies).
        const FLYING = 1 << 38;
        /// [`Wish::Leave`](super::Wish::Leave).
        const LEAVING = 1 << 39;
        /// [`Wish::TakePicture`](super::Wish::TakePicture).
        const PICTURES = 1 << 40;
        /// [`Wish::ForgetLight`](super::Wish::ForgetLight).
        const LIGHT_OF_EYE = 1 << 41;
        /// [`Wish::PushSounds`](super::Wish::PushSounds) and [`Wish::RemoveSounds`](super::Wish::RemoveSounds).
        const SOUNDS = 1 << 42;
        /// An image in place of the picture: [`inner_image`](super::Display::inner_image).
        const INNER_IMAGES = 1 << 43;
        /// [`Wish::PlayShot`](super::Wish::PlayShot).
        const SHOTS = 1 << 44;
    }
}

impl Parts {
    /// Those that are on when the game starts.
    pub const AT_START: Self = Self::MENUS
        .union(Self::SKY)
        .union(Self::GRASS)
        .union(Self::TREES)
        .union(Self::WATER)
        .union(Self::FAR_WATER)
        .union(Self::MARKS)
        .union(Self::FINISH)
        .union(Self::PREPARED_SIGHT)
        .union(Self::COLLISION)
        .union(Self::SCRIPTS)
        .union(Self::SHAKING)
        .union(Self::SKIN_LIGHT)
        .union(Self::MOVEMENT)
        .union(Self::ANIMATIONS)
        .union(Self::MARKS_IN_FRONT)
        .union(Self::UNSEEN_ON_MAP)
        .union(Self::PICTURE_EFFECTS)
        .union(Self::FLOATING_PARTICLES);
}
