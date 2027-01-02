//! Files in `AnimTextData` that are made up, in every version that the game reads. Its own files are all of the last one.

use f4_animation::library::{Clips, GraphId};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::game;

use crate::clips::{compare, load_behavior, load_graph};

/// Writes a file, whose numbers and names are either lines or bytes.
struct Writer {
    is_text: bool,
    data: Vec<u8>,
}

impl Writer {
    fn new(version: u32) -> Self {
        Self { is_text: version < 3, data: format!("V{version}\n").into_bytes() }
    }

    fn line(&mut self, line: &str) {
        self.data.extend(line.bytes());
        self.data.push(b'\n');
    }

    fn name(&mut self, name: &str) {
        if self.is_text {
            return self.line(name);
        }
        self.data.push(u8::try_from(name.len() + 1).unwrap());
        self.data.extend(name.bytes());
        self.data.push(0);
    }

    fn whole(&mut self, number: usize) {
        if self.is_text { self.line(&number.to_string()) } else { self.data.extend((number as u32).to_le_bytes()) }
    }

    fn flag(&mut self, flag: bool) {
        if self.is_text { self.line(if flag { "1" } else { "0" }) } else { self.data.push(flag.into()) }
    }

    fn reals(&mut self, numbers: &[f32]) {
        if self.is_text {
            let numbers: Vec<_> = numbers.iter().map(ToString::to_string).collect();
            self.line(&numbers.join(" "));
        } else {
            self.data.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        }
    }
}

const NAMES: [&str; 6] = ["Walk", "walk", "Run Fast", "Jump", "Stop", ""];

fn any_name(random: &mut Random) -> &'static str {
    NAMES[random.below(NAMES.len() as u32) as usize]
}

/// Clips of a behavior graph. Some names are there twice, and some animations are called like a path.
fn clips(version: u32, behavior: &str, folder: &str, random: &mut Random) -> Vec<u8> {
    let mut file = Writer::new(version);
    if version >= 4 {
        file.name(behavior);
    }
    let count = random.below(6) as usize;
    file.whole(count);
    for _ in 0..count {
        file.name(any_name(random));
        let animation = any_name(random);
        file.name(&if random.below(3) == 0 { format!("{folder}{animation}") } else { animation.to_owned() });
        for _ in 0..3 {
            file.reals(&[random.between(-1.0, 3.0)]);
        }
        file.flag(random.below(2) == 1);
        if version >= 2 {
            file.flag(random.below(3) == 0);
        }
        let events = random.below(5) as usize;
        file.whole(events);
        for _ in 0..events {
            let (name, time) = (any_name(random), random.between(-1.0, 2.0));
            if file.is_text {
                file.line(&if random.below(8) == 0 { name.to_owned() } else { format!("{name}:{time}") });
                continue;
            }
            file.name(name);
            file.reals(&[time]);
            if version >= 4 {
                file.flag(random.below(2) == 1);
            }
        }
    }
    file.data
}

/// Animations of a graph. Their paths start with `folder`.
fn graph(version: u32, behavior: &str, folder: &str, random: &mut Random) -> Vec<u8> {
    let mut file = Writer::new(version);
    if version >= 4 {
        file.name(behavior);
        let count = random.below(8) as usize;
        file.whole(count);
        for _ in 0..count {
            file.name(any_name(random));
            file.name(&format!("{folder}{}", any_name(random)));
        }
    }
    let count = random.below(8) as usize;
    file.whole(count);
    for _ in 0..count {
        file.name(&format!("{folder}{}", any_name(random)));
        file.reals(&[random.between(0.0, 3.0)]);
        for width in [3, 4] {
            let steps = random.below(4) as usize;
            file.whole(steps);
            let mut time = 0.0;
            for _ in 0..steps {
                time += random.unit();
                // One step without any movement means that there is none.
                let is_still = random.below(3) == 0;
                let mut numbers: Vec<_> = (0..width).map(|_| if is_still { 0.0 } else { random.unit() }).collect();
                if width == 4 {
                    numbers[3] = 1.0;
                    let length = numbers.iter().map(|number| number * number).sum::<f32>().sqrt();
                    numbers.iter_mut().for_each(|number| *number /= length);
                }
                file.reals(&[&[time][..], &numbers].concat());
            }
        }
        if version >= 2 {
            let events = random.below(5) as usize;
            file.whole(events);
            for _ in 0..events {
                let (time, name) = (random.between(0.0, 3.0), any_name(random));
                if file.is_text {
                    // The original reads a bad address for an event without a name.
                    file.line(&format!("{time} {}", if name.is_empty() { "Nothing" } else { name }));
                } else {
                    file.reals(&[time]);
                    file.name(name);
                }
            }
        }
    }
    file.data
}

#[test]
#[ignore = "needs the game and its files"]
fn all_versions_of_files_say_the_same() {
    let game = &mut *game();
    game.behaviors();
    let mut random = Random::new(11);
    let mut found = [0; 4];
    for round in 0..2000 {
        let (behavior, folder) = (format!("MadeUp{round}.hkx"), format!(r"MadeUp{round}\"));
        let version = random.below(4) + 1;
        // Old files do not name their graph, and do not say where its animations are.
        let graph_version = if version >= 4 { 4 } else { random.below(4) + 1 };
        let id = GraphId(1_000_000 + round);
        let mut ours = Clips::default();
        let data = clips(version, &behavior, &folder, &mut random);
        ours.add_behavior(&data).unwrap();
        assert!(load_behavior(game, &data));
        let data = graph(graph_version, &behavior, &folder, &mut random);
        ours.add_graph(id, &data).unwrap();
        assert!(load_graph(game, id, &data));
        for name in NAMES {
            // Clips that play what they are told to can get any animation, or none.
            let chosen = format!("{folder}{}", any_name(&mut random));
            let chosen = if random.below(3) == 0 { String::new() } else { chosen };
            let is_found = compare(game, &ours, &mut random, id, Name::new(name), &chosen);
            found[version as usize - 1] += usize::from(is_found);
        }
    }
    println!("clips found in each version: {found:?}");
    assert!(found[1..].iter().all(|&count| count > 50), "{found:?}");
}
