//! Runs all movies of the game for a second: `movies [<which part> <of how many>]`.

use f4_oracle::{player::Message, scaleform::Files};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::GAME,
};

fn main() {
    let numbers: Vec<usize> = std::env::args().skip(1).map(|number| number.parse().expect("a number")).collect();
    let (part, parts) = (numbers.first().copied().unwrap_or(0), numbers.get(1).copied().unwrap_or(1));
    let files = Files::open(&GAME);
    let paths: Vec<_> = files.movies().into_iter().map(str::to_owned).collect();
    with_scaleform(&files, |scaleform| {
        for path in paths.iter().skip(part).step_by(parts) {
            let mut both = match Both::open(scaleform, &files, path) {
                Ok(both) => both,
                Err(error) => {
                    println!("{path}: not opened by {error}");
                    continue;
                }
            };
            both.run(30);
            let (count, differences) = both.shown();
            let unknown: Vec<_> = differences.iter().filter(|difference| difference.reason().is_none()).collect();
            let [game, ruffle] = both.take_calls();
            let calls = compare::calls(&game, &ruffle).map(|calls| calls.len());
            let is_error = |message: &Message| matches!(message, Message::Error(_));
            let errors = both.take_messages().map(|messages| messages.into_iter().filter(is_error).collect::<Vec<_>>());
            let numbers = [errors[0].len(), errors[1].len()];
            println!(
                "{path}: {count} things, {} unknown differences, calls {calls:?}, errors {numbers:?}",
                unknown.len()
            );
            for difference in unknown.iter().take(4) {
                println!("  {}", difference.to_string().chars().take(300).collect::<String>());
            }
            if numbers[0] != numbers[1] {
                println!("  {:?}", errors[1].first());
            }
        }
    });
}
