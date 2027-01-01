//! Tells where two players differ.

use f4_oracle::player::{Call, Data, Shown};

/// Both round the widths of letters and words, but not in the same way: the sums differ by half a pixel.
const PLACE: f64 = 0.6;
/// The same for sizes, which Scaleform gets back out of a matrix with 32 bits.
const SCALE: f64 = 1e-3;
const ANGLE: f64 = 0.1;
/// Flash keeps transparency in 256 steps.
const ALPHA: f64 = 1.0 / 256.0 + 1e-6;

/// What differs between two trees, a line for each thing: its path, and the game's value before Ruffle's.
pub fn shown(game: &Shown, ruffle: &Shown) -> Vec<String> {
    let mut differences = Vec::new();
    compare(game, ruffle, "stage", &mut differences);
    differences
}

fn compare(game: &Shown, ruffle: &Shown, path: &str, differences: &mut Vec<String>) {
    let mut differ = |what: &str, game: &dyn std::fmt::Debug, ruffle: &dyn std::fmt::Debug| {
        differences.push(format!("{path} {what}: {game:?} {ruffle:?}"));
    };
    if !is_made_up(&game.name) && game.name != ruffle.name && path != "stage" {
        differ("name", &game.name, &ruffle.name);
    }
    if game.class != ruffle.class {
        differ("class", &game.class, &ruffle.class);
    }
    if game.is_visible != ruffle.is_visible {
        differ("visible", &game.is_visible, &ruffle.is_visible);
    }
    if game.text != ruffle.text {
        differ("text", &game.text, &ruffle.text);
    }
    // A clip that a script has made is in its first frame for Scaleform, and in none for Flash.
    if game.frame != ruffle.frame.map(|frame| frame.max(1)) {
        differ("frame", &game.frame, &ruffle.frame);
    }
    let [g, r] = [game.place, ruffle.place];
    for (what, game, ruffle, tolerance) in [
        ("x", g.x, r.x, PLACE),
        ("y", g.y, r.y, PLACE),
        ("scaleX", g.scale_x, r.scale_x, SCALE),
        ("scaleY", g.scale_y, r.scale_y, SCALE),
        ("rotation", g.rotation, r.rotation, ANGLE),
        ("alpha", g.alpha, r.alpha, ALPHA),
    ] {
        // Written so that what is not a number differs.
        if !((game - ruffle).abs() <= tolerance) {
            differ(what, &game, &ruffle);
        }
    }
    if game.children.len() != ruffle.children.len() {
        let names = |shown: &Shown| shown.children.iter().map(|child| child.name.clone()).collect::<Vec<_>>();
        differ("children", &names(game), &names(ruffle));
        return;
    }
    for (game, ruffle) in game.children.iter().zip(&ruffle.children) {
        let name = if is_made_up(&game.name) { &game.class } else { &game.name };
        compare(game, ruffle, &format!("{path}.{name}"), differences);
    }
}

/// Whether the player gave this name to something that has none. Both count them in their own order.
fn is_made_up(name: &str) -> bool {
    name.strip_prefix("instance").is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The calls of each player that the other does not have, in their order.
pub fn calls<'a>(game: &'a [Call], ruffle: &'a [Call]) -> [Vec<&'a Call>; 2] {
    let without = |calls: &'a [Call], others: &[Call]| {
        let mut others: Vec<_> = others.iter().collect();
        let mut rest = Vec::new();
        for call in calls {
            match others.iter().position(|other| same_call(call, other)) {
                Some(index) => drop(others.remove(index)),
                None => rest.push(call),
            }
        }
        rest
    };
    [without(game, ruffle), without(ruffle, game)]
}

fn same_call(left: &Call, right: &Call) -> bool {
    left.name == right.name
        && left.arguments.len() == right.arguments.len()
        && left.arguments.iter().zip(&right.arguments).all(|(left, right)| same(left, right))
}

/// Whether two values are the same, apart from names that players make up.
pub fn same(left: &Data, right: &Data) -> bool {
    match (left, right) {
        (Data::Shown(left), Data::Shown(right)) => left == right || (is_made_up(left) && is_made_up(right)),
        (Data::Number(left), Data::Number(right)) => (left - right).abs() <= 1e-6 * left.abs().max(1.0),
        (Data::List(left), Data::List(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        (Data::Object(left), Data::Object(right)) => {
            left.len() == right.len()
                && left.iter().zip(right).all(|((name, left), (other, right))| name == other && same(left, right))
        }
        _ => left == right,
    }
}
