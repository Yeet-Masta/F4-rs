//! The list of debris, `nvdebris.txt` in the folder of the game: which pieces there are of each [`Kind`], how many of them
//! explosions and the weapons of creatures make, and how fast they are.
//!
//! Each line has values between commas or `=`. Lines that begin with `#` are comments, and blanks do not count, not even
//! within names.

use std::str::FromStr;

use f4_core::random::Random;

use super::Kind;

/// Everything that the file says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// The pieces of all kinds, in the order of the file.
    pub pieces: Vec<Design>,
    /// What explosions do. The first one counts for all that are not in the list.
    pub explosions: Vec<Blast>,
    /// What comes out of the weapons of creatures.
    pub creatures: Vec<Shower>,
}

/// A kind of piece: `<kind>, <model>, <scale>, <frequency>, <speed>, <spread>, <spacing>, <lifetime>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    /// What it is made of.
    pub kind: Kind,
    /// Its model.
    pub model: String,
    /// The size of the model.
    pub scale: f32,
    /// How often it is taken among those of its kind, where all of them together have 1.
    pub frequency: f32,
    /// How fast it leaves a surface.
    pub speed: f32,
    /// How much faster or slower it can be along each axis.
    pub spread: f32,
    /// How far apart the balls are that it is made of, compared with the usual.
    pub spacing: f32,
    /// After how many seconds it goes.
    pub lifetime: f32,
}

/// What explosions of a weapon do to debris: `<weapon>, <least>, <most>, <lift>, <radius>, <fewest>, <most>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Blast {
    /// The name of the weapon, without blanks.
    pub weapon: String,
    /// How hard it pushes at its border and at its center, compared with the force of the explosion.
    pub strengths: [f32; 2],
    /// How much it lifts, compared with others.
    pub lift: f32,
    /// How far it reaches, compared with the explosion itself.
    pub radius: f32,
    /// How many pieces it makes: at least this many, and fewer than the second number.
    pub count: [i32; 2],
}

/// What comes out of a weapon that somebody of a class fires:
/// `CREATURE, <class>, <projectile>, <kind>, <slowest>, <fastest>, <fewest>, <most>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Shower {
    /// The name of the class, without blanks.
    pub class: String,
    /// The number of the only projectile that it counts for, or 0 for any.
    pub projectile: u32,
    /// What it is made of.
    pub kind: Kind,
    /// The lowest and the highest speed, compared with the projectile.
    pub speeds: [f32; 2],
    /// How many pieces there are: at least this many, and fewer than the second number.
    pub count: [i32; 2],
}

impl List {
    /// Reads the file. Like the original, it passes over lines that it does not understand.
    pub fn read(text: &str) -> Self {
        let mut list = Self::default();
        for line in text.lines() {
            let line = without_blanks(line);
            let mut words = line.split(' ').filter(|word| !word.is_empty());
            let Some(first) = words.next().filter(|_| !line.starts_with('#')) else { continue };
            if let Some(kind) = Kind::named(first) {
                list.pieces.extend(Design::read(kind, words));
            } else if first.get(..8).is_some_and(|start| start.eq_ignore_ascii_case("CREATURE")) {
                list.creatures.extend(Shower::read(words));
            } else {
                list.explosions.extend(Blast::read(first, words));
            }
        }
        list
    }

    /// What explosions of a weapon do. Without one in the list, they do nothing to debris.
    pub fn blast(&self, weapon: &str) -> Option<&Blast> {
        let weapon = without_blanks(weapon);
        self.explosions.iter().find(|blast| blast.weapon.eq_ignore_ascii_case(&weapon)).or(self.explosions.first())
    }

    /// What comes out of the weapon of somebody of a class.
    pub fn shower(&self, class: &str) -> Option<&Shower> {
        let class = without_blanks(class);
        self.creatures.iter().find(|shower| shower.class.eq_ignore_ascii_case(&class))
    }

    /// Takes any piece of a kind, and returns its place in [`pieces`](Self::pieces).
    ///
    /// The last one of the kind comes up more often with a higher `range`, which is 1 if nothing is special.
    pub fn any(&self, kind: Kind, range: f32, random: &mut Random) -> Option<usize> {
        let mut of_kind = self.pieces.iter().enumerate().filter(|(_, piece)| piece.kind == kind).peekable();
        of_kind.peek()?;
        let mut chance = random.between(0.0, range);
        let mut last = None;
        for (place, piece) in of_kind {
            last = Some(place);
            chance -= piece.frequency;
            if chance < 0.0 {
                break;
            }
        }
        last
    }
}

impl Design {
    fn read<'a>(kind: Kind, mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let model = words.next()?.to_owned();
        let mut numbers = Numbers(words);
        // A size or a frequency that is missing could be anything in the original.
        let (scale, frequency) = (numbers.real()?, numbers.real()?);
        Some(Self {
            kind,
            model,
            scale,
            frequency,
            speed: numbers.real().unwrap_or(50.0),
            spread: numbers.real().unwrap_or(1.0),
            spacing: numbers.real().unwrap_or(1.0),
            lifetime: numbers.real().unwrap_or(f32::MAX),
        })
    }
}

impl Blast {
    fn read<'a>(weapon: &str, words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut numbers = Numbers(words);
        let least = numbers.real()?;
        Some(Self {
            weapon: weapon.to_owned(),
            strengths: [least, numbers.real().unwrap_or(1.0)],
            lift: numbers.real().unwrap_or(1.0),
            radius: numbers.real().unwrap_or(1.0),
            count: [(); 2].map(|()| numbers.whole().unwrap_or(0)),
        })
    }
}

impl Shower {
    fn read<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let class = words.next()?.to_owned();
        let projectile = Numbers(words.by_ref()).whole()?;
        let kind = Kind::named(words.next()?)?;
        let mut numbers = Numbers(words);
        Some(Self {
            class,
            projectile: projectile.cast_unsigned(),
            kind,
            speeds: [(); 2].map(|()| numbers.real().unwrap_or(1.0)),
            count: [(); 2].map(|()| numbers.whole().unwrap_or(0)),
        })
    }
}

/// The numbers in a line. Like the original, it takes the 5 out of `5f`, and none after that.
struct Numbers<I>(I);

impl<'a, I: Iterator<Item = &'a str>> Numbers<I> {
    fn real(&mut self) -> Option<f32> {
        self.next(|letter| letter.is_ascii_digit() || "+-.eE".contains(letter))
    }

    fn whole(&mut self) -> Option<i32> {
        self.next(|letter| letter.is_ascii_digit() || "+-".contains(letter))
    }

    fn next<T: FromStr>(&mut self, belongs: impl Fn(char) -> bool) -> Option<T> {
        let word = self.0.next()?;
        let mut end = word.find(|letter| !belongs(letter)).unwrap_or(word.len());
        let number = loop {
            match word.get(..end)?.parse() {
                Ok(number) => break number,
                Err(_) if end == 0 => break None?,
                Err(_) => end -= 1,
            }
        };
        if end < word.len() {
            // Nothing after this is a number.
            self.0.by_ref().for_each(drop);
        }
        Some(number)
    }
}

/// Text without blanks, in which commas and `=` have become some.
fn without_blanks(text: &str) -> String {
    let is_blank = |letter: char| letter.is_ascii_whitespace() || letter == '\x0b';
    text.chars().filter(|&letter| !is_blank(letter)).map(|it| if matches!(it, ',' | '=') { ' ' } else { it }).collect()
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::{Kind, List};

    const TEXT: &str = "# a comment, with = signs\n\n\
        DT_STONE, meshes\\a b.nif, 1.5, 0.25\n\
        DT_STONE = meshes\\c.nif , 2 , 0.5 , 80 , 20 , 1.25 , 6.5f, 9\n\
        DT_STONE, meshes\\none.nif\n\
        dt_wood, 1, 2, 3, 4, 5, 6\n\
        Fat Man, 0.5, 2, 3, 4, 5, 9\n\
        Creature, Mole Rat, 1234, DT_DIRT, 0.5, 2, 3, 7\n\
        CREATURE, Nobody, 0, DT_NOTHING\n\
        Alone";

    #[test]
    fn lines_say_what_there_is() {
        let list = List::read(TEXT);
        assert_eq!(list.pieces.len(), 2);
        let [first, second] = &list.pieces[..] else { panic!("two pieces") };
        assert_eq!(
            (first.kind, &*first.model, first.scale, first.frequency),
            (Kind::Stone, r"meshes\ab.nif", 1.5, 0.25)
        );
        assert_eq!((first.speed, first.spread, first.spacing, first.lifetime), (50.0, 1.0, 1.0, f32::MAX));
        assert_eq!((second.speed, second.spread, second.spacing, second.lifetime), (80.0, 20.0, 1.25, 6.5));
        // Names of kinds have to be in capitals. This one is taken for a weapon.
        assert_eq!(list.explosions.len(), 2);
        let blast = &list.explosions[1];
        assert_eq!((&*blast.weapon, blast.strengths, blast.lift, blast.radius), ("FatMan", [0.5, 2.0], 3.0, 4.0));
        assert_eq!(blast.count, [5, 9]);
        let [shower] = &list.creatures[..] else { panic!("one creature") };
        assert_eq!((&*shower.class, shower.projectile, shower.kind), ("MoleRat", 1234, Kind::Dirt));
        assert_eq!((shower.speeds, shower.count), ([0.5, 2.0], [3, 7]));
    }

    #[test]
    fn names_are_found_without_blanks_and_case() {
        let list = List::read(TEXT);
        assert_eq!(list.blast("fat man").unwrap().weapon, "FatMan");
        assert_eq!(list.blast("Missile Launcher").unwrap().weapon, "dt_wood");
        assert!(list.shower("MOLE RAT").is_some() && list.shower("Ghoul").is_none());
        assert_eq!(List::default().blast("Fat Man"), None);
    }

    #[test]
    fn frequent_pieces_come_up_often() {
        let list = List::read(TEXT);
        let mut random = Random::new(1);
        let mut firsts = |range| (0..4000).filter(|_| list.any(Kind::Stone, range, &mut random) == Some(0)).count();
        assert!((900..1100).contains(&firsts(1.0)) && (430..570).contains(&firsts(2.0)));
        assert_eq!(list.any(Kind::Wood, 1.0, &mut random), None);
    }
}
