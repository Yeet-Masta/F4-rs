//! Explores.
use f4_oracle::{
    game::game,
    player::Message,
    scaleform::{Files, MENUS},
};
use ruffle_experiment::{Movie, compare};
fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    let most: usize = std::env::args().nth(2).map_or(8, |n| n.parse().unwrap());
    let files = Files::open(&[
        "Fallout4 - Interface.ba2",
        "DLCRobot - Main.ba2",
        "DLCCoast - Main.ba2",
        "DLCNukaWorld - Main.ba2",
    ]);
    game().with_scaleform(files.clone(), |scaleform| {
        for menu in MENUS.iter().filter(|menu| menu.name.contains(&filter)) {
            let functions = scaleform.functions(menu);
            let mut theirs = match scaleform.open_menu(menu) {
                Ok(movie) => movie,
                Err(e) => {
                    println!("{}: game {e:?}", menu.name);
                    continue;
                }
            };
            let mut ours = match Movie::open_menu(&files, menu, functions) {
                Ok(movie) => movie,
                Err(e) => {
                    println!("{}: ruffle {e}", menu.name);
                    continue;
                }
            };
            let mut done = 0;
            for at in [0, 1, 30] {
                while done < at {
                    theirs.advance(1.0 / 30.0);
                    ours.advance(1.0 / 30.0);
                    done += 1;
                }
                let game = theirs.shown().unwrap();
                let d = compare::shown(&game, &ours.shown());
                println!("== {} frame {at}: {} things, {} differences", menu.name, game.count(), d.len());
                for d in d.iter().take(most) {
                    println!("   {}", d.chars().take(300).collect::<String>());
                }
            }
            let (a, b) = (theirs.take_calls(), ours.take_calls());
            let [x, y] = compare::calls(&a, &b);
            println!(
                "   calls {} {}, only game {:?}, only ruffle {:?}",
                a.len(),
                b.len(),
                &x[..x.len().min(3)],
                &y[..y.len().min(3)]
            );
            let (a, b) = (theirs.take_messages(), ours.take_messages());
            let n = |m: &[Message]| {
                [
                    m.iter().filter(|m| matches!(m, Message::Trace(_))).count(),
                    m.iter().filter(|m| matches!(m, Message::Error(_))).count(),
                    m.iter().filter(|m| matches!(m, Message::Player(_))).count(),
                ]
            };
            println!("   trace/error/player {:?} {:?}", n(&a), n(&b));
            let mut seen = Vec::new();
            for m in b {
                if !matches!(m, Message::Trace(_)) && !seen.contains(&m) {
                    seen.push(m);
                }
            }
            for m in seen.iter().take(most) {
                println!("   {}", format!("{m:?}").chars().take(400).collect::<String>());
            }
            let p = |r: Vec<f4_oracle::scaleform::Request>| {
                r.into_iter()
                    .skip(1)
                    .map(|r| format!("{}{}", r.path.replace('/', "\\"), if r.is_found { "" } else { "!" }))
                    .collect::<Vec<_>>()
            };
            println!("   files {:?} {:?}", p(theirs.take_requests()), p(ours.take_requests()));
        }
    });
}
