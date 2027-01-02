//! What smooth edges do to pictures of a made-up place.

use f4_core::maths::Transform;
use f4_formats::shader::ShaderGroup;
use f4_render::{
    Frame, FrameBuffer, View,
    finish_pass::smooth::{History, SmoothPass, Smoothing},
    frame::Fog,
    geometry_pass::Targets,
};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use half::f16;
use wgpu::Texture;

use super::{
    card::{Card, with_shaders},
    scene::{SIZE, Scene, Square, view_from},
};

type Pixels = Vec<[u8; 4]>;

/// Draws one picture after the other with smooth edges.
struct Film<'a> {
    card: &'a Card,
    scene: Scene<'a>,
    pass: SmoothPass<'a>,
    history: History,
    smoothing: Smoothing,
    /// Whether everything in the picture is marked as water.
    is_water: bool,
}

impl<'a> Film<'a> {
    fn new(
        card: &'a Card,
        groups: &'a [ShaderGroup<'a>],
        frame: &FrameBuffer,
        squares: &[Square],
        smoothing: Smoothing,
    ) -> Self {
        let pass = SmoothPass::new(&card.device, &card.queue, groups, frame).unwrap();
        let scene = Scene::new(card, groups, frame, squares);
        Self { card, scene, pass, history: History::default(), smoothing, is_water: false }
    }

    /// The next picture, before and after its edges got smooth.
    fn next(&mut self, view: View) -> [Pixels; 2] {
        self.next_of(view, None)
    }

    /// The same with other colors, from a formula for [`Card::paint`].
    fn next_of(&mut self, view: View, colors: Option<&str>) -> [Pixels; 2] {
        let card = self.card;
        let mut commands = card.commands();
        let frame = self.history.begin(&Frame::still(&view, Fog::default()), [SIZE; 2], self.smoothing);
        let mut drawn = self.scene.draw(&mut commands, &frame, Vec3::ZERO);
        if self.is_water {
            const WATER: &str = "vec4<f32>(0.0, 0.0, 0.0, 2.0 / 255.0)";
            let material = &mut drawn.images[3];
            *material = card.paint(&mut commands, [SIZE; 2], material.format(), WATER);
        }
        self.pass.move_sky(&mut commands, &drawn, &frame);
        let picture = match colors {
            Some(colors) => card.paint(&mut commands, [SIZE; 2], wgpu::TextureFormat::Rgba8Unorm, colors),
            None => self.scene.colors(&mut commands, &drawn),
        };
        let smooth = self.pass.draw(&mut commands, &mut self.history, &picture, &drawn).unwrap();
        let smooth = card.pixels(commands, &smooth);
        // Nothing of a screen is clear, whatever the last part says.
        [card.pixels(card.commands(), &picture), smooth]
            .map(|pixels| pixels.into_iter().map(|[red, green, blue, _]| [red, green, blue, 255]).collect())
    }
}

/// A camera at a place ahead, up and to the right of the usual one.
fn at(ahead: f32, up: f32, right: f32) -> View {
    view_from(Transform { translation: Vec3::new(ahead, up, right), ..Transform::IDENTITY })
}

const DARK: [u8; 3] = [30, 40, 20];
const BRIGHT: [u8; 3] = [200, 190, 170];

/// How much larger and further away the fence is than its numbers say: as far as trees in a street.
const FAR: f32 = 6.0;

/// Bars that are up to two pixels wide, and leaves, in front of a bright wall. The upper quarter is sky.
fn fence() -> Vec<Square> {
    let wall = Square { middle: Vec3::new(600.0, -75.0, 0.0), half: [400.0, 225.0], color: BRIGHT, has_holes: false };
    let bars = (0..12).map(|bar| {
        let (right, half) = (-90.0 + bar as f32 * 8.3, 0.2 + bar as f32 * 0.05);
        Square { middle: Vec3::new(200.0, 0.0, right), half: [half, 90.0], color: DARK, has_holes: false }
    });
    let leaves = (0..3).map(|branch| Square {
        middle: Vec3::new(150.0 + branch as f32 * 40.0, 0.0, 45.0),
        half: [25.0, 60.0],
        color: [60, 110, 40],
        has_holes: true,
    });
    let all = [wall].into_iter().chain(bars).chain(leaves);
    all.map(|square| Square { middle: square.middle * FAR, half: square.half.map(|half| half * FAR), ..square })
        .collect()
}

fn brightness([red, green, blue, _]: [u8; 4]) -> f32 {
    Vec3::new(red.into(), green.into(), blue.into()).dot(Vec3::new(0.299, 0.587, 0.114))
}

/// How many pixels get brighter and darker again, or the other way around, by more than 25 of 255.
fn flickering(pictures: &[Pixels]) -> usize {
    const MUCH: f32 = 25.0;
    let turns = |pixel: usize, sign: f32| {
        let values: Vec<_> = pictures.iter().map(|picture| sign * brightness(picture[pixel])).collect();
        (1..values.len() - 1).any(|middle| {
            let least = |values: &[f32]| values.iter().copied().fold(f32::INFINITY, f32::min);
            values[middle] - least(&values[..middle]) > MUCH && values[middle] - least(&values[middle + 1..]) > MUCH
        })
    };
    (0..pictures[0].len()).filter(|&pixel| turns(pixel, 1.0) || turns(pixel, -1.0)).count()
}

/// What a picture would look like if each pixel were the mean of 64 places in it.
fn ideal(film: &mut Film<'_>, view: View) -> Pixels {
    const SIDE: usize = 8;
    let mut sums = vec![Vec3::ZERO; (SIZE * SIZE) as usize];
    for index in 0..SIDE * SIDE {
        let card = film.card;
        let place = Vec2::new((index % SIDE) as f32, (index / SIDE) as f32) + 0.5;
        let shift = (place / SIDE as f32 * 2.0 - 1.0) / SIZE as f32;
        let mut frame = Frame::still(&view, Fog::default());
        frame.view.projection = Mat4::from_translation(shift.extend(0.0)) * view.projection;
        let mut commands = card.commands();
        let drawn = film.scene.draw(&mut commands, &frame, Vec3::ZERO);
        let picture = film.scene.colors(&mut commands, &drawn);
        for (sum, [red, green, blue, _]) in sums.iter_mut().zip(card.pixels(commands, &picture)) {
            *sum += Vec3::new(red.into(), green.into(), blue.into());
        }
    }
    let color = |sum: Vec3| (sum / (SIDE * SIDE) as f32).round().to_array().map(|part| part as u8);
    sums.into_iter().map(|sum| [color(sum), [255; 3]].concat()[..4].try_into().unwrap()).collect()
}

/// How far the brightness of a picture is from that of another, on average.
fn difference(picture: &Pixels, other: &Pixels) -> f32 {
    let differences = picture.iter().zip(other).map(|(&pixel, &other)| (brightness(pixel) - brightness(other)).abs());
    differences.sum::<f32>() / picture.len() as f32
}

/// Five pictures of somebody who has walked for some time already, as many units with each picture.
fn walk(film: &mut Film<'_>, step: Vec3) -> Vec<Pixels> {
    let mut next = |picture| film.next(after(step, picture))[1].clone();
    let pictures: Vec<_> = (0..BEFORE + 5).map(&mut next).collect();
    pictures[BEFORE..].to_vec()
}

/// How many pictures there are before those that count.
const BEFORE: usize = 10;

/// What a camera sees after so many steps.
fn after(step: Vec3, pictures: usize) -> View {
    let place = step * pictures as f32;
    at(place.x, place.y, place.z)
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn walking_flickers_less() {
    with_shaders(|card, groups, frame| {
        // As fast as somebody walks: about 100 units in a second with 60 pictures.
        for (step, least) in [(Vec3::X * 1.7, 1.4), (Vec3::new(1.2, 0.0, 1.2), 3.0), (Vec3::Z * 1.7, 7.0)] {
            let [off, alone, over_time] = [Smoothing::Off, Smoothing::Alone, Smoothing::OverTime]
                .map(|smoothing| flickering(&walk(&mut Film::new(card, groups, frame, &fence(), smoothing), step)));
            println!("{step}: {off} pixels flicker, {alone} with each picture alone, and {over_time} over time");
            assert!(over_time as f32 * least < off as f32, "{step}: {over_time} instead of {off}");
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn smooth_pictures_are_closer_to_the_ideal() {
    let step = Vec3::X * 1.7;
    with_shaders(|card, groups, frame| {
        let [off, over_time] = [Smoothing::Off, Smoothing::OverTime].map(|smoothing| {
            let mut film = Film::new(card, groups, frame, &fence(), smoothing);
            let last = walk(&mut film, step).pop().unwrap();
            difference(&last, &ideal(&mut film, after(step, BEFORE + 4)))
        });
        println!("{over_time} instead of {off} of 255 from the ideal picture");
        assert!(over_time < off * 0.85, "{over_time} instead of {off}");
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn nothing_changes_without_smoothing() {
    with_shaders(|card, groups, frame| {
        let mut film = Film::new(card, groups, frame, &fence(), Smoothing::Off);
        for picture in 0..3 {
            let view = at(picture as f32, 0.0, 0.0);
            let [before, after] = film.next(view);
            assert_eq!(before, after);
            // The picture is that of a camera that never shakes.
            let mut commands = card.commands();
            let drawn = film.scene.draw(&mut commands, &Frame::still(&view, Fog::default()), Vec3::ZERO);
            let still = film.scene.colors(&mut commands, &drawn);
            let still = card.pixels(commands, &still);
            assert!(still.iter().zip(&before).all(|(still, before)| still[..3] == before[..3]));
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn nothing_is_left_of_another_place() {
    with_shaders(|card, groups, frame| {
        let mut film = Film::new(card, groups, frame, &fence(), Smoothing::OverTime);
        // There is nothing before the first picture.
        let [before, after] = film.next(at(0.0, 0.0, 0.0));
        assert_eq!(before, after);
        let [before, after] = film.next(at(0.0, 0.0, 0.0));
        assert_ne!(before, after);
        film.history.forget();
        let [before, after] = film.next(at(50.0, 0.0, 30.0));
        assert_eq!(before, after);
    });
}

/// How far the edge of [`edge`] is from the middle, in pixels. It covers a quarter of that pixel.
const EDGE: f32 = 20.25;

/// A dark square in front of a bright one.
fn edge() -> [Square; 2] {
    const DISTANCE: f32 = 256.0;
    let unit = DISTANCE / SIZE as f32;
    [
        Square { middle: Vec3::new(400.0, 0.0, 0.0), half: [300.0; 2], color: BRIGHT, has_holes: false },
        Square {
            middle: Vec3::new(DISTANCE, 0.0, (EDGE - 200.0) * unit),
            half: [200.0 * unit; 2],
            color: DARK,
            has_holes: false,
        },
    ]
}

/// The pixel in the middle row that is so far to the right of the middle.
fn beside(picture: &Pixels, right: u32) -> [u8; 4] {
    picture[(SIZE / 2 * SIZE + SIZE / 2 + right) as usize]
}

/// The pixel on that edge in pictures of somebody who stands still, from 0 as dark to 1 as bright. It had time to come to
/// rest.
fn on_edge(pictures: &[Pixels]) -> Vec<f32> {
    let [dark, bright] = [DARK, BRIGHT].map(|[red, green, blue]| brightness([red, green, blue, 255]));
    let share = |picture| (brightness(beside(picture, EDGE as u32)) - dark) / (bright - dark);
    pictures[24..].iter().map(share).collect()
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn edges_get_colors_between_their_sides() {
    with_shaders(|card, groups, frame| {
        let solid = |[red, green, blue]: [u8; 3]| [red, green, blue, 255];
        for smoothing in [Smoothing::OverTime, Smoothing::OverTimeInMenu] {
            let mut film = Film::new(card, groups, frame, &edge(), smoothing);
            let pictures: Vec<_> = (0..40).map(|_| film.next(at(0.0, 0.0, 0.0))[1].clone()).collect();
            // Away from the edge, nothing changes.
            for picture in &pictures {
                assert_eq!(
                    [0, 17, 24, 60].map(|right| beside(picture, right)),
                    [DARK, DARK, BRIGHT, BRIGHT].map(solid)
                );
            }
            // On it, the color comes to rest between both, closer to the side that covers more of it.
            let last = on_edge(&pictures);
            let middle = last.iter().sum::<f32>() / last.len() as f32;
            println!("{smoothing:?}: {middle} of the bright side, {last:?}");
            assert!((0.55..0.95).contains(&middle), "{smoothing:?}: {middle}");
            assert!(last.iter().all(|share| (share - middle).abs() < 0.15), "{smoothing:?}: {last:?}");
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn waves_of_water_leave_no_trail() {
    // For the shader, water is near up to 40 times as far away as the camera sees at the least.
    let wall = Square { middle: Vec3::new(20.0, 0.0, 0.0), half: [30.0; 2], color: BRIGHT, has_holes: false };
    with_shaders(|card, groups, frame| {
        // Soft waves that go to the side, which the image of movement does not know.
        let [solid, water] = [false, true].map(|is_water| {
            let mut film = Film::new(card, groups, frame, &[wall], Smoothing::OverTime);
            film.is_water = is_water;
            let changes = (0..BEFORE + 5).map(|picture| {
                let waves = format!("vec4<f32>(vec3<f32>(0.5 + 0.3 * sin(place.x * 60.0 + {picture}.0 * 0.5)), 1.0)");
                let [before, smooth] = film.next_of(at(0.0, 0.0, 0.0), Some(&waves));
                difference(&before, &smooth)
            });
            changes.skip(BEFORE).sum::<f32>() / 5.0
        });
        println!("smoothing changes water by {water} of 255, and solid things by {solid}");
        assert!(water < solid * 0.5, "{water}, and {solid}");
    });
}

/// The movement in an image, as parts of its width and height.
fn movement(card: &Card, commands: wgpu::CommandEncoder, image: &Texture) -> Vec<Vec2> {
    let pixels = card.pixels(commands, image).into_iter();
    pixels
        .map(|[a, b, c, d]| Vec2::new(f16::from_le_bytes([a, b]).to_f32(), f16::from_le_bytes([c, d]).to_f32()))
        .collect()
}

/// Where something in the world is in the picture of a camera, from 0 to 1 to the right and down.
fn in_picture(view: &View, place: Vec4) -> Vec2 {
    let place = view.combined() * place;
    Vec2::new(place.x, -place.y) / place.w * 0.5 + 0.5
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn everything_says_how_it_moved() {
    // A wall covers the lower half.
    let wall = Square { middle: Vec3::new(300.0, -200.0, 0.0), half: [400.0, 200.0], color: BRIGHT, has_holes: false };
    let moved = Vec3::new(5.0, 0.0, -7.0);
    let turned = |angle: f32, tilt: f32| {
        let rotation = Mat3::from_rotation_y(angle) * Mat3::from_rotation_z(tilt);
        view_from(Transform { rotation, translation: Vec3::new(0.0, 3.0, 20.0 * angle), scale: 1.0 })
    };
    with_shaders(|card, groups, frame| {
        let mut film = Film::new(card, groups, frame, &[wall], Smoothing::OverTime);
        let [before, now] = [turned(0.0, 0.0), turned(0.06, -0.03)];
        film.next(before);
        let mut commands = card.commands();
        let frame = film.history.begin(&Frame::still(&now, Fog::default()), [SIZE; 2], Smoothing::OverTime);
        let drawn = film.scene.draw(&mut commands, &frame, moved);
        film.pass.move_sky(&mut commands, &drawn, &frame);
        let shown = movement(card, commands, &drawn.images[5]);

        let back = (frame.view.combined()).inverse();
        let mut counts = [0; 2];
        for (index, &shown) in shown.iter().enumerate() {
            let place = Vec2::new((index as u32 % SIZE) as f32, (index as u32 / SIZE) as f32) + 0.5;
            let place = (place / SIZE as f32 * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
            // The direction from the camera to what one sees there, and how far along it the wall is.
            let direction = (back * place.extend(1.0).extend(1.0)).truncate();
            let camera = now.position - super::scene::ORIGIN;
            let on_wall = camera + direction * ((wall.middle.x - camera.x) / direction.x);
            if on_wall.y.abs() < 1.0 {
                continue;
            }
            let is_sky = on_wall.y > 0.0;
            let was = if is_sky {
                in_picture(&before, direction.extend(0.0))
            } else {
                in_picture(&before, (on_wall - moved + super::scene::ORIGIN - before.position).extend(1.0))
            };
            let steady = View { projection: frame.steady_projection, ..frame.view };
            let ours = was - in_picture(&steady, direction.extend(0.0));
            counts[usize::from(is_sky)] += 1;
            // Numbers with 16 bits have steps of up to a two-thousandth of their size.
            assert!(shown.abs_diff_eq(ours, 3e-4), "{place}, sky {is_sky}: {shown} is not {ours}");
        }
        assert!(counts.iter().all(|&count| count > 10_000), "{counts:?}");
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn single_pictures_get_smooth_edges() {
    with_shaders(|card, groups, frame| {
        // An edge that goes down by one pixel every 16, such as on a roof.
        let bright = |x: u32, y: u32| y > 100 + x / 16;
        let color = |is_bright: bool| if is_bright { [220, 220, 220, 255] } else { [20, 20, 20, 255] };
        let pixels: Vec<_> = (0..SIZE * SIZE).map(|index| color(bright(index % SIZE, index / SIZE))).collect();
        let picture = card.image([SIZE; 2], wgpu::TextureFormat::Rgba8Unorm, pixels.as_flattened());
        let mut film = Film::new(card, groups, frame, &[], Smoothing::Alone);
        let mut commands = card.commands();
        let still = Frame::still(&at(0.0, 0.0, 0.0), Fog::default());
        let frame = film.history.begin(&still, [SIZE; 2], Smoothing::Alone);
        assert_eq!(frame.view, still.view);
        let drawn = film.scene.draw(&mut commands, &frame, Vec3::ZERO);
        let smooth = film.pass.draw(&mut commands, &mut film.history, &picture, &drawn).unwrap();
        let smooth = card.pixels(commands, &smooth);
        for x in 40..200 {
            let at = |y: u32| (y * SIZE + x) as usize;
            let edge = 100 + x / 16;
            assert_eq!([edge - 4, edge + 5].map(|y| smooth[at(y)]), [edge - 4, edge + 5].map(|y| pixels[at(y)]), "{x}");
            // Close to a step, the pixels beside the edge are between both.
            let changed = [edge, edge + 1].map(|y| (30..210).contains(&smooth[at(y)][0]));
            if [0, 15].contains(&(x % 16)) {
                assert!(changed.contains(&true), "{x}: {:?}", [edge, edge + 1].map(|y| smooth[at(y)]));
            }
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe, and says how long each takes"]
fn smoothing_takes_little_time() {
    const SIDE: u32 = 1024;
    with_shaders(|card, groups, frame| {
        let pass = SmoothPass::new(&card.device, &card.queue, groups, frame).unwrap();
        for smoothing in [Smoothing::Alone, Smoothing::OverTime] {
            let mut commands = card.commands();
            // Slanted bars, as edges cost more than what is flat.
            const BARS: &str = "vec4<f32>(vec3<f32>(step(0.5, fract(place.x * 60.0 + place.y * 9.0))), 1.0)";
            let picture = card.paint(&mut commands, [SIDE; 2], wgpu::TextureFormat::Rgba8Unorm, BARS);
            let drawn = Targets::new(&card.device, SIDE, SIDE);
            let mut history = History::default();
            let mut next = |mut commands| {
                let view = history.begin(&Frame::still(&at(0.0, 0.0, 0.0), Fog::default()), [SIDE; 2], smoothing);
                pass.move_sky(&mut commands, &drawn, &view);
                pass.draw(&mut commands, &mut history, &picture, &drawn).unwrap();
                card.time(commands) * 1000.0
            };
            next(commands);
            println!("{smoothing:?}: {:.1} ms for {SIDE} by {SIDE} pixels", next(card.commands()));
        }
    });
}
