//! The player, as one sees them from outside.

use anyhow::{Context, Result};
use f4_forms::inheritance::People;
use f4_game::{Body, body::PERSON};
use f4_scene::{
    actor::{self, Actor},
    model::Appearance,
};
use glam::Vec3;

use super::{
    draw::{Painter, Things},
    figure::{Dressing, Figure},
    library::Library,
    load::Game,
    people::Heads,
};

/// What one sees of the player. They look as the plugins have them, and not yet as somebody made them.
pub struct Player<'a>(Figure<'a>);

impl<'a> Player<'a> {
    /// The player with their head and their clothes, on a copy of these bones.
    pub fn new(game: &'a Game, people: &People<'_>, library: &Library<'a>, bones: &Actor) -> Result<Self> {
        let person = people.get(PERSON).context("nobody knows who the player is")?;
        let parts = actor::Body::of_person(&person.data, &game.forms).context("the player has no body")?;
        let mut dressing = Dressing::new(Painter::new(library.clone()), bones.clone());
        for look in parts.models.iter().filter_map(|look| Appearance::of_model(look, &game.forms)) {
            if let Some(model) = library.model(look.path) {
                dressing.put_on(&look, &model, false);
            }
        }
        // One file of a mod that is broken is no reason to show nothing at all.
        if let Err(error) = Heads::new(game, people).put_on(&mut dressing, PERSON) {
            library.note(format!("the head of the player: {error}"));
        }
        Ok(Self(dressing.finish()))
    }

    /// Takes the pose and the place of their body.
    pub fn follow(&mut self, body: &Body) {
        self.0.actor.take(body.pose());
        self.0.actor.move_to(body.actor().place());
        self.0.follow();
    }

    /// Where they stand.
    pub fn place(&self) -> Vec3 {
        self.0.actor.place().translation
    }

    /// What there is to draw.
    pub fn things(&self) -> &Things<'a> {
        &self.0.things
    }
}

#[cfg(test)]
mod tests {
    use std::{
        f32::consts::{FRAC_PI_2, TAU},
        io,
        path::Path,
    };

    use f4_core::{maths::Transform, name::Name};
    use f4_game::{Body, Game as Running, Viewpoint};
    use f4_gameplay::camera::Eye;
    use f4_physics::{Ray, Sought};
    use glam::Vec3;

    use crate::view::{
        Start, Wish,
        load::Game,
        script::{self, Keys, button, follow},
        tests::{Blind, NoSettings, play},
    };

    const FEET: [&str; 2] = ["LLeg_Foot", "RLeg_Foot"];

    /// How fast a foot moves over the ground while it stands there and somebody goes ahead at a speed, on average.
    fn slide(body: &mut Body, speed: f32) -> f32 {
        const FRAME: f32 = 1.0 / 60.0;
        /// How many frames it takes until they walk evenly, and how many are looked at.
        const FRAMES: [u32; 2] = [90, 180];
        /// A foot stands if it is at most this much higher than at its lowest. Who runs is in the air between steps.
        const STANDS: f32 = 1.0;
        let mut at = 0.0;
        let mut walk = |body: &mut Body| {
            at += speed * FRAME;
            body.go_on(Transform { translation: Vec3::Y * at, ..Transform::IDENTITY }, speed, FRAME);
            FEET.map(|foot| {
                let actor = body.actor();
                actor.bone(actor.find(Name::new(foot)).unwrap()).translation
            })
        };
        (0..FRAMES[0]).for_each(|_| _ = walk(body));
        let steps: Vec<_> = (0..FRAMES[1]).map(|_| walk(body)).collect();
        let lowest = steps.as_flattened().iter().map(|foot| foot.z).fold(f32::MAX, f32::min);
        let pairs = steps.array_windows().flat_map(|[before, now]| before.iter().zip(now));
        let standing = pairs.filter(|(before, now)| before.z.max(now.z) < lowest + STANDS);
        let ways: Vec<_> = standing.map(|(before, now)| (now - before).truncate().length() / FRAME).collect();
        ways.iter().sum::<f32>() / ways.len() as f32
    }

    #[test]
    #[ignore = "needs the owner's game files"]
    fn feet_that_stand_on_the_ground_stay_there() {
        let folder = NoSettings::new("feet");
        let wish = Wish {
            options: folder.options(),
            start: Start::Cell("Vault111Cryo"),
            from: None,
            hour: None,
            guest: None,
            hits: None,
        };
        let game = Game::load(&wish.options).unwrap();
        let mut running = wish.begin(&mut Vec::new(), &game).unwrap();
        let body = running.body.as_mut().unwrap();
        for speed in [80.0, 120.0, 230.0, 370.0, 400.0] {
            let slide = slide(body, speed);
            println!("{speed} in a second: feet on the ground slide {slide:.1}");
            assert!(slide < speed * 0.25, "{speed}: {slide}");
        }
        assert!(slide(body, 0.0) < 2.0);
        // Who begins again does it at the speed that the graph heard last, and hears of no other.
        let again = slide(body, 400.0);
        assert!(again < 100.0, "{again}");
    }

    #[test]
    #[ignore = "needs the owner's game files"]
    fn walls_of_a_room_keep_the_camera_in_it() {
        const DIRECTIONS: u8 = 12;
        const FRAME: f32 = 1.0 / 60.0;
        /// How many frames they walk in each direction.
        const FRAMES: u32 = 240;
        /// Walls and other things that never move.
        const STATIC: u64 = 1 << 1;
        let folder = NoSettings::new("camera-in-a-room");
        let wish = Wish {
            options: folder.options(),
            start: Start::Cell("Vault111Cryo"),
            from: None,
            hour: None,
            guest: None,
            hits: None,
        };
        let game = Game::load(&wish.options).unwrap();
        let mut running = wish.begin(&mut Vec::new(), &game).unwrap();
        let start = running.viewpoint;
        let pass = |running: &mut Running, key: Option<&str>| {
            let mut keys = Keys::with(key.map(|key| button(key).unwrap()).into_iter().collect());
            running.frame(FRAME, &mut keys, &mut Blind).unwrap();
        };
        pass(&mut running, Some("V"));
        pass(&mut running, None);
        let (mut blocked, mut nearest, mut farthest) = (0, f32::MAX, 0.0_f32);
        for direction in 0..DIRECTIONS {
            running.put(Viewpoint { heading: f32::from(direction) / f32::from(DIRECTIONS) * TAU, pitch: 0.0, ..start });
            for _ in 0..FRAMES {
                pass(&mut running, Some("W"));
                let (from, to) = (running.viewpoint.place, running.camera.eye().position);
                let sought = Sought { layers: Some(STATIC), ..Sought::default() };
                blocked += u32::from(running.solids.world.ray(&Ray { from, to, sought }).is_some());
                nearest = nearest.min(from.distance(to));
                farthest = farthest.max(from.distance(to));
            }
        }
        println!(
            "{blocked} of {} frames from behind a wall, {nearest:.0} to {farthest:.0} away",
            FRAMES * u32::from(DIRECTIONS)
        );
        assert!(running.camera.is_behind());
        assert_eq!(blocked, 0);
    }

    #[test]
    #[ignore = "needs the owner's game files and a graphics card with Vulkan"]
    fn one_sees_the_player_from_behind() {
        /// Beard, hair, hairline, the back of the head, mouth, face, the shadow in the mouth, eyes, lashes, and two
        /// shapes around the eyes. The twelfth part is what is inside of the neck.
        const HEAD: usize = 11;
        /// Three shapes of the suit, the hands, and eight of the Pip-Boy. The glow of its screen is switched off.
        const CLOTHES: usize = 12;

        play("player", ("SanctuaryExt02", None), |running, screen| {
            let mut keys = |list: &str| {
                let steps = script::read(list).unwrap();
                follow(&mut io::sink(), &steps, running, screen, Path::new("")).unwrap();
                let body = running.body.as_ref().unwrap().actor().place();
                let parts = screen.viewer.seen_player(running.camera.shows_player());
                let parts = parts.map_or(0, |things| things.solid.len() + things.clear.len() + things.effects.len());
                (running.camera.eye(), body, parts)
            };
            let (_, _, parts) = keys("hold 0.1");
            assert_eq!(parts, 0);
            let (Eye { position, turn }, body, parts) = keys("hold 0.05 V\nhold 1");
            assert_eq!(parts, HEAD + CLOTHES);
            // The camera looks over their right shoulder.
            let head = body.translation + Vec3::Z * 120.0;
            let way = (head - position).normalize();
            assert!(head.distance(position) > 40.0, "{}", head.distance(position));
            let ahead = turn * Vec3::Y;
            assert!(ahead.angle_between(way) < 0.5, "{position} {head}");
            assert!(ahead.angle_between(body.rotation * Vec3::Y) < 0.1, "{ahead}");
            let (_, turned, _) = keys("hold 1 D");
            let angle = (body.rotation * Vec3::Y).angle_between(turned.rotation * Vec3::Y);
            assert!((angle - FRAC_PI_2).abs() < 0.1, "{angle}");
            let (_, _, parts) = keys("hold 0.05 V\nhold 1");
            assert_eq!(parts, 0);
        });
    }
}
