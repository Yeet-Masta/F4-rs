use f4_core::random::Random;

use super::{
    Answer, Dictionary, Direction, Hacking, Pointed, Rules,
    board::{self, LETTERS},
    tries,
};

const RULES: Rules = Rules { words: 3, length: 4, tries: 4, address: 0xfff8 };

fn words() -> Dictionary {
    Dictionary::read(b"SAND LAND\r\nHAND BEAR\nVAULT\n\n  BAND\0CODE")
}

/// A game with the words as they lie.
fn game(seed: u32) -> Hacking {
    Hacking::new(RULES, &mut words(), &mut Random::new(seed))
}

#[test]
fn a_file_has_words_by_their_length() {
    let words = words();
    let of = |length| words.words(length).iter().map(|word| str::from_utf8(word).unwrap()).collect::<Vec<_>>();
    assert_eq!(of(4), ["SAND", "LAND", "HAND", "BEAR", "BAND"]);
    assert_eq!(of(5), ["VAULT"]);
    assert!(of(6).is_empty());
}

#[test]
fn the_screen_has_addresses_in_front_of_lines() {
    let game = game(1);
    let text = game.board().text();
    let lines: Vec<_> = text.split(|byte| *byte == b'\n').collect();
    assert_eq!(text.len(), 16 * 40);
    assert_eq!(&lines[0][..7], b"0xFFF8 ");
    assert_eq!(&lines[1][..7], b"0x0004 ");
    // The right column goes on where the left one ends: 16 lines of 12 letters are 0xC0.
    assert_eq!(&lines[0][19..27], b" 0x00B8 ");
    for place in 0..LETTERS {
        let in_text = board::place_in_text(place);
        assert_eq!(text[in_text], game.board().letters()[place]);
        assert_eq!(board::place_at(in_text, in_text / 40), Some(place));
    }
    // Addresses, the space between the columns, the end of a line, and what is in another line.
    for (in_text, line) in [(0, 0), (6, 0), (19, 0), (39, 0), (47, 0), (7, 1), (647, 16), (7, usize::MAX)] {
        assert_eq!(board::place_at(in_text, line), None, "{in_text} in {line}");
    }
}

#[test]
fn corners_of_the_board_have_no_way_out() {
    let mut game = Hacking::new(Rules { words: 0, ..RULES }, &mut words(), &mut Random::new(1));
    let mut go = |from, direction| {
        game.point_at(from);
        game.step(direction);
        game.place()
    };
    assert_eq!([go(0, Direction::Up), go(0, Direction::Left), go(0, Direction::Down)], [0, 0, 12]);
    assert_eq!([go(11, Direction::Right), go(192, Direction::Left)], [192, 11]);
    assert_eq!([go(383, Direction::Right), go(383, Direction::Down), go(192, Direction::Up)], [383, 383, 192]);
    game.point_at(LETTERS);
    assert_eq!(game.place(), 192);
}

#[test]
fn wrong_words_cost_tries_until_none_is_left() {
    let mut random = Random::new(5);
    let mut game = game(5);
    let wrong = (0..LETTERS)
        .find(|&place| {
            game.point_at(place);
            matches!(game.pointed(), Pointed::Word(word) if word != game.password)
        })
        .expect("three words, of which one is the password");
    game.point_at(wrong);
    for left in [3, 2, 1] {
        assert!(matches!(game.choose(&mut random), Answer::Denied { likeness: 0..4 }));
        assert_eq!(game.tries(), left);
    }
    assert_eq!(game.choose(&mut random), Answer::LockedOut);
}

#[test]
fn brackets_help_once() {
    let mut random = Random::new(1);
    let (mut helped, mut resets) = (0, 0);
    for seed in 1..200 {
        let mut game = game(seed);
        for place in 0..LETTERS {
            game.point_at(place);
            let Pointed::Brackets { end } = game.pointed() else { continue };
            assert_eq!((place / 12, game.lit()), (end / 12, place..end + 1));
            resets += u32::from(game.choose(&mut random) == Answer::TriesReset);
            helped += 1;
            assert_eq!(game.choose(&mut random), Answer::Error);
        }
        assert!(resets <= seed, "once in each game");
        // Two duds and one reset.
        assert!(helped <= 3 * seed);
    }
    assert!(helped > 100 && resets > 10);
}

#[test]
fn without_words_there_is_only_garbage() {
    let mut random = Random::new(1);
    let mut game = Hacking::new(RULES, &mut Dictionary::default(), &mut random);
    assert!(game.board().letters().iter().all(|letter| board::GARBAGE.contains(letter)));
    assert_eq!(game.choose(&mut random), Answer::Error);
}

/// A mod may have such a word. The longest that fits leaves no place for another.
#[test]
fn words_have_to_fit_on_the_board() {
    let word_of = |length| vec![b'A'; length].into_boxed_slice();
    for (length, expected) in [(LETTERS, LETTERS), (LETTERS + 1, 0)] {
        let rules = Rules { words: 2, length: length as u32, ..RULES };
        let game = Hacking::new(rules, &mut [word_of(length)].into_iter().collect(), &mut Random::new(1));
        assert_eq!(game.board().letters().iter().filter(|letter| **letter == b'A').count(), expected);
    }
}

#[test]
fn there_is_at_least_one_try_and_at_most_five() {
    assert_eq!([0.0, 0.9, 4.0, 5.9, 100.0, f32::NAN].map(tries), [1, 1, 4, 5, 5, 1]);
    assert_eq!(tries(-1.0), 5);
}
