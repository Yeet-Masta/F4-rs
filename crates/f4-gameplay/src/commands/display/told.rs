//! Commands that tell others to do something once: menus, sounds, the gamepad, and whoever has the window.

use f4_core::name::Name;
use f4_forms::{FormId, Link, acoustics::SoundSnapshot, camera::CameraShot};
use f4_script::console::{Argument, Call};
use f4_world::{Message, MessageKind, Payload};

use super::{Parts, need, number, text, whole};
use crate::commands::Running;

/// Something to do once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// End the game, without asking.
    Leave,
    /// Keep the next picture in a file.
    TakePicture,
    /// Let the eye get used to the light anew, as if it had just been opened.
    ForgetLight,
    /// Shake the gamepad. Each motor has its strength, up to 1, and its time in seconds.
    Shake {
        /// The one that shakes fast and weakly.
        light: [f32; 2],
        /// The one that shakes slowly and strongly.
        heavy: [f32; 2],
    },
    /// Put volumes for some kinds of sounds over those that there are.
    PushSounds {
        /// The volumes.
        sounds: Link<SoundSnapshot>,
        /// How long that takes, in seconds.
        seconds: f32,
    },
    /// Take these volumes away again.
    RemoveSounds(Link<SoundSnapshot>),
    /// Let the camera of dialogues show something in this way, which also is where it stands.
    PlayShot {
        /// The way.
        shot: Link<CameraShot>,
        /// What it shows.
        about: FormId,
    },
}

/// Adds a wish, if somebody looks for such wishes.
fn wish(game: &mut Running<'_>, call: &Call<'_>, part: Parts, wish: Wish) -> Option<()> {
    need(game, call, part)?;
    game.engine.display.wishes.push(wish);
    Some(())
}

/// Sends a menu a message.
fn tell(game: &mut Running<'_>, menu: &str, kind: MessageKind) {
    game.engine.messages.push(Message { menu: Name::new(menu), kind, payload: Payload::None });
}

/// `ShowMenu`.
pub(super) fn show_menu(game: &mut Running<'_>, call: &Call<'_>) {
    tell(game, text(call, 0), MessageKind::Show);
}

/// `HideMenu`. With a 1, the menu closes for good, also if it is kept as a rule.
pub(super) fn hide_menu(game: &mut Running<'_>, call: &Call<'_>) {
    let kind = if whole(call, 1) == Some(1) { MessageKind::ForceHide } else { MessageKind::Hide };
    tell(game, text(call, 0), kind);
}

/// `ShowSPECIALMenu`: the menu in which one chooses strength, perception and the others.
pub(super) fn show_special(game: &mut Running<'_>) {
    tell(game, "SPECIALMenu", MessageKind::Show);
}

/// `QuitGame`, or `qqq`.
pub(super) fn leave(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    wish(game, call, Parts::LEAVING, Wish::Leave)?;
    game.lines.push("Bye.".to_owned());
    Some(())
}

/// `Screenshot`.
pub(super) fn take_picture(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    wish(game, call, Parts::PICTURES, Wish::TakePicture)?;
    game.lines.push("Taking screenshot.".to_owned());
    Some(())
}

/// `ClearAdaptedLight`.
pub(super) fn forget_light(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    wish(game, call, Parts::LIGHT_OF_EYE, Wish::ForgetLight)
}

/// `PlayEventCamera`. Without words, it fails if what was typed is no shot.
pub(super) fn play_shot(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    need(game, call, Parts::SHOTS)?;
    let form = |place| match call.arguments.get(place) {
        Some(Argument::Form(form)) => Some(form.id),
        _ => None,
    };
    let shot = form(0).filter(|&shot| game.engine.forms.camera_shots.get(shot).is_some())?;
    // The camera of the original does nothing without something to show.
    if let Some(about) = form(1) {
        wish(game, call, Parts::SHOTS, Wish::PlayShot { shot: Link::new(shot), about })?;
    }
    Some(())
}

/// `RumbleManager`: strength and time of the light motor, then of the heavy one.
pub(super) fn shake(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let [light, heavy] = [[0, 1], [2, 3]].map(|places| places.map(|place| number(call, place)));
    wish(game, call, Parts::SHAKING, Wish::Shake { light, heavy })
}

/// The volumes that somebody has typed. Otherwise, the command says what it wants, and fails.
fn sounds(game: &mut Running<'_>, call: &Call<'_>) -> Option<Link<SoundSnapshot>> {
    need(game, call, Parts::SOUNDS)?;
    let sounds = match call.arguments.first() {
        Some(Argument::Form(form)) => Some(form.id),
        _ => None,
    };
    let sounds = sounds.filter(|&sounds| game.engine.forms.sound_snapshots.get(sounds).is_some());
    if sounds.is_none() {
        game.lines.push("Parameter must be a Sound Category Snapshot form.".to_owned());
    }
    sounds.map(Link::new)
}

/// `PushSoundCategorySnapshot`.
pub(super) fn push_sounds(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    /// How long it takes if nobody says so, in seconds.
    const USUAL: f32 = 1.0;

    let sounds = sounds(game, call)?;
    let seconds = if call.arguments.len() > 1 { number(call, 1) } else { USUAL };
    wish(game, call, Parts::SOUNDS, Wish::PushSounds { sounds, seconds })
}

/// `RemoveSoundCategorySnapshot`.
pub(super) fn remove_sounds(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let sounds = sounds(game, call)?;
    wish(game, call, Parts::SOUNDS, Wish::RemoveSounds(sounds))
}
