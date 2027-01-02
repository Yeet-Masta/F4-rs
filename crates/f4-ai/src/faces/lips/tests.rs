use f4_formats::face::Emotion;

use super::*;

/// The numbers of a file: the mark of its version, its flags, and what follows them.
fn file(version: [u8; 4], flags: u32, start: i32, shapes: u32, rows: &[Vec<f32>]) -> Lips {
    let mut bytes: Vec<u8> = version.into();
    let values: Vec<u8> = rows.iter().flatten().flat_map(|value| value.to_le_bytes()).collect();
    bytes.extend([values.len() as u32 + 12, flags, rows.len() as u32].iter().flat_map(|number| number.to_le_bytes()));
    bytes.extend(start.to_le_bytes());
    bytes.extend(shapes.to_le_bytes());
    bytes.extend(values);
    Lips::read(&bytes).unwrap()
}

/// A performed line in which each expression has the same strength in all frames.
fn performed(expressions: u32, frames: usize) -> Lips {
    file(*b"TOM3", 0, 0, expressions, &vec![vec![0.5; expressions as usize]; frames])
}

/// A computed line with these strengths of a single sound.
fn computed(start: i32, sound: usize, strengths: &[f32]) -> Lips {
    let row = |&strength: &f32| (0..43).map(|index| if index == sound { strength } else { 0.0 }).collect();
    let rows: Vec<Vec<f32>> = strengths.iter().map(row).collect();
    file([1, 0, 0, 0], 8, start, 43, &rows)
}

fn look(name: &str, expression: usize, strength: f32) -> Emotion {
    let mut expressions = [0.0; EXPRESSIONS];
    expressions[expression] = strength;
    Emotion { name: name.into(), expressions, next: Vec::new() }
}

/// Men open the jaw for `AA`, and women less.
fn pronunciation(is_female: bool) -> Pronunciation {
    Pronunciation::new(&[look("AA", JAW, 1.0), look("FemaleAA", JAW, 0.5), look("aa", JAW, 0.1)], is_female)
}

/// The expression for an open jaw, and the sound that opens it.
const JAW: usize = 2;
const AA: usize = 5;
const MINUTE: Duration = Duration::from_secs(60);

fn strength(line: &Line, expression: usize) -> f32 {
    let (Speech::Line(shape) | Speech::Ended(shape)) = line.speech() else { panic!("a line is no silence") };
    shape[expression]
}

#[test]
fn faces_move_between_the_frames_ahead_of_the_sound() {
    // The jaw opens from the 30th frame to the 31st.
    let strengths: Vec<f32> = (0..90).map(|frame| if frame <= 30 { 0.0 } else { 1.0 }).collect();
    for (is_female, half) in [(false, 0.5), (true, 0.25)] {
        let mut line = Line::new(Some(computed(0, AA, &strengths)));
        // 0.917 seconds and 0.1 ahead are 30.5 frames.
        let playback = Playback::At(Duration::from_millis(917));
        line.update(0.01, playback, &pronunciation(is_female), &LipSettings::default());
        assert!((strength(&line, JAW) - half).abs() < 0.02, "{}", strength(&line, JAW));
    }
}

#[test]
fn frames_before_the_sound_are_skipped() {
    let strengths: Vec<f32> = (0..90).map(|frame| if frame < 40 { 0.0 } else { 1.0 }).collect();
    let mut line = Line::new(Some(computed(-10, AA, &strengths)));
    line.update(0.01, Playback::At(Duration::from_millis(860)), &pronunciation(false), &LipSettings::default());
    assert_eq!(strength(&line, JAW), 0.0);
    line.update(0.01, Playback::At(Duration::from_millis(940)), &pronunciation(false), &LipSettings::default());
    assert_eq!(strength(&line, JAW), 1.0);
}

#[test]
fn performed_lines_begin_and_end_slowly() {
    let mut line = Line::new(Some(performed(54, 90)));
    let mut at = |milliseconds| {
        let playback = Playback::At(Duration::from_millis(milliseconds));
        line.update(0.01, playback, &pronunciation(false), &LipSettings::default());
        strength(&line, JAW)
    };
    let strengths = [250, 500, 1500, 2750, 2990].map(&mut at);
    for (strength, wanted) in strengths.into_iter().zip([0.25, 0.5, 0.5, 0.25, 0.0]) {
        assert!((strength - wanted).abs() < 1e-5, "{strengths:?}");
    }
}

/// The original took the first number of the next frame for it, and read behind the file in the last one.
#[test]
fn an_expression_that_a_file_does_not_have_rests() {
    let mut line = Line::new(Some(performed(53, 90)));
    line.update(0.01, Playback::At(Duration::from_secs(1)), &pronunciation(false), &LipSettings::default());
    assert_eq!([strength(&line, 52), strength(&line, 53)], [0.5, 0.0]);
}

#[test]
fn a_line_waits_for_its_sound_and_goes_on_without_it() {
    let (settings, pronunciation) = (LipSettings::default(), pronunciation(false));
    let mut line = Line::new(Some(computed(0, AA, &[1.0; 30])));
    for _ in 0..100 {
        line.update(0.25, Playback::Waiting, &pronunciation, &settings);
        assert!(matches!(line.speech(), Speech::Line(_)));
    }
    line.update(0.25, Playback::At(Duration::from_millis(500)), &pronunciation, &settings);
    assert!(!line.is_over(Playback::Missing));
    let mut updates = 0;
    while !line.is_over(Playback::Missing) {
        line.update(0.25, Playback::Missing, &pronunciation, &settings);
        updates += 1;
    }
    // From 0.6 seconds to behind 1.0.
    assert_eq!(updates, 2);
    assert!(!line.is_over(Playback::Waiting));
}

#[test]
fn lines_without_movement_end_at_once() {
    let mut line = Line::new(None);
    line.update(0.1, Playback::At(MINUTE), &pronunciation(false), &LipSettings::default());
    assert!(matches!(line.speech(), Speech::Ended(shape) if *shape == [0.0; EXPRESSIONS]));
    assert_eq!(line.variables(), None);
}

/// The original does not remember the time of such faces. Once the sound was over, they went back to the start.
#[test]
fn graphs_get_the_variables_of_a_line_until_its_end() {
    let rows: Vec<Vec<f32>> = (0..60).map(|frame| vec![frame as f32, 1.0]).collect();
    let mut line = Line::new(Some(file([1, 0, 0, 0], 8, 0, 2, &rows)));
    let (settings, pronunciation) = (LipSettings::default(), pronunciation(false));
    line.update(0.1, Playback::At(Duration::from_millis(900)), &pronunciation, &settings);
    assert!(line.variables().is_some_and(|values| values.len() == 2 && (values[0] - 30.0).abs() < 1e-3));
    line.update(0.1, Playback::Missing, &pronunciation, &settings);
    assert!(line.variables().is_some_and(|values| (values[0] - 33.0).abs() < 1e-3));
}

#[test]
fn performed_lines_weaken_the_emotion_only_if_they_shall() {
    let emotion = [1.0; EXPRESSIONS];
    let mut line = Line::new(Some(performed(54, 90)));
    let mut left = |milliseconds, weakens_emotions| {
        let settings = LipSettings { weakens_emotions, ..LipSettings::default() };
        line.update(0.01, Playback::At(Duration::from_millis(milliseconds)), &pronunciation(false), &settings);
        let mut felt = [0.8; EXPRESSIONS];
        line.weaken_emotion(&mut felt, Some(&emotion), &settings);
        felt[0]
    };
    assert_eq!(left(125, false), 0.8);
    assert!((left(250, true) - 0.4).abs() < 1e-5);
    assert_eq!(left(1500, true), 0.0);
    // It comes back as the emotion itself.
    assert!((left(2750, true) - 0.5).abs() < 1e-5);
}

#[test]
fn things_open_with_the_strongest_movement() {
    let rows: Vec<Vec<f32>> = (0..60).map(|_| vec![0.25, 0.75, -1.0]).collect();
    let lips = file([1, 0, 0, 0], 8, 0, 3, &rows);
    assert_eq!(opening(&lips, Duration::from_secs(1), &pronunciation(false)), 0.75);
    assert_eq!(opening(&lips, MINUTE, &pronunciation(false)), 0.0);
}

#[test]
fn things_without_a_file_swing() {
    let mut swing = Swing::default();
    let mut time = 0.0;
    let times = [0.0; 6].map(|_| {
        time = swing.update(time, 1.0, 0.75);
        time
    });
    assert_eq!(times, [0.75, 1.0, 0.25, 0.0, 0.75, 1.0]);
}
