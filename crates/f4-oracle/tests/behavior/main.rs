//! Prototype 2.

use f4_oracle::game::game;

#[test]
#[ignore = "needs the game's executable and files"]
fn proto() {
    let game = &mut *game();
    let b = game.behaviors();
    let p = std::env::var("P").unwrap_or(r"GenericBehaviors\OpenClose\OpenClose.hkx".into());
    let Some(mut g) = b.character(&p) else {
        eprintln!("REFUSED");
        return;
    };
    if std::env::var("SUB").is_ok() {
        let a = r"Actors\Character\Animations";
        eprintln!(
            "{:?}",
            g.add_graph(
                r"Actors\Character\Behaviors\MTBehavior.hkx",
                &[&format!(r"{a}\MT\Confident"), &format!(r"{a}\MT\Neutral"), a]
            )
        );
        eprintln!(
            "{:?}",
            g.add_graph(
                r"Actors\Character\Behaviors\WeaponBehavior.hkx",
                &[&format!(r"{a}\Weapon\MachineGun"), &format!(r"{a}\Paired"), a]
            )
        );
    }
    let show = |g: &f4_oracle::havok::Character| {
        eprintln!(
            "  states {:?}",
            g.states()
                .iter()
                .map(|s| format!("{}={}:{} {:.2} t{}", s.machine, s.id, s.name, s.time, s.transitions))
                .collect::<Vec<_>>()
        );
        eprintln!(
            "  clips {:?}",
            g.clips()
                .iter()
                .map(|s| format!(
                    "{}={} x{} w{} m{} @{}",
                    s.name, s.animation, s.speed, s.weight, s.motion_weight, s.time
                ))
                .collect::<Vec<_>>()
        );
    };
    for _ in 0..3 {
        eprintln!("{:?}", g.step(1.0 / 30.0));
        show(&g);
    }
    for e in std::env::var("E").unwrap_or_default().split(',').filter(|e| !e.is_empty()) {
        if let Some((n, v)) = e.split_once('=') {
            eprintln!(
                "{n}: {:?} set {}",
                g.real(n),
                if let Ok(i) = v.parse() { g.set_integer(n, i) } else { g.set_real(n, v.parse().unwrap()) }
            );
            continue;
        }
        eprintln!("SEND {e} {}", g.send(e));
        for _ in 0..3 {
            eprintln!("{:?}", g.step(1.0 / 30.0));
            show(&g);
        }
    }
    let pose = g.pose();
    eprintln!("{} {:?}", pose.len(), &pose[..pose.len().min(3)]);
    eprintln!("{:?}", g.classes());
    eprintln!("DONE {} events", g.events().len());
}
