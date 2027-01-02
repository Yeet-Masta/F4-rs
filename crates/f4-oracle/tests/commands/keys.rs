//! What only commands ask about the made-up world. Each key is the address of the game's function, or stands for a field.

pub const LINK: usize = 0x1_4048_1000;
pub const USER: usize = 0x1_403f_9360;
pub const ENABLE_PARENT: usize = 0x1_4048_1b10;
pub const OWNER: usize = 0x1_4008_b090;
pub const HAS_OWNER: usize = 0x1_4008_b0d0;
pub const LEVEL: usize = 0x1_4047_f570;
pub const CRIME: usize = 0x1_40f0_a9b0;
pub const LIKING: usize = 0x1_405a_5970;
pub const PACKAGE_TARGET: usize = 0x1_40d7_f750;
pub const BRIBE: usize = 0x1_40d8_bdc0;
pub const OBJECTIVE: usize = 0x1_405d_5fc0;
pub const ANIMATIONS: usize = 0x1_41c0_f840;
pub const ANIMATION_BY_NAME: usize = 0x1_4013_ec10;
pub const CAST: usize = 0x1_4293_6c62;
pub const NAME_OF_BASE: usize = 0x1_4040_bc60;

// Fields.
pub const FLAGS: usize = 0x10;
pub const STATE: usize = 0x130;
pub const ACTOR_FLAGS: usize = 0x2d0;
pub const GRABBED: usize = 0xb5c;
pub const SECONDS_OF_SLEEP: usize = 0xb6c;
pub const MODIFIER: usize = 0x28;
pub const BUTTON: usize = 1;
