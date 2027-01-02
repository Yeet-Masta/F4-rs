//! The meters, counters and pictures of effects, as parts of the HUD in `movie`.

use std::{
    ffi::c_void,
    sync::{LazyLock, Mutex},
};

use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_ui::hud::{
    Place,
    ammo::{Ammunition, Reloaded, Showing, ThrowableKind, Throwables, WeaponState},
    crosshair::Aim,
    effects::{Cause, Choice, Colors, EffectIcons, ShownEffect, Urgency},
    facts::Facts,
    message::{MeterKind, Order, set_mode},
    meter::Amount,
    meters::{self, ActionPointCosts, EnemyHealth, MeleeReleased, TooTired, Vitals},
    notifications::Gain,
    radiation::{Appearing, Radiation, RadiationShare},
    values::Fact,
};
use f4_ui::objects::color::GameColors;
use proptest::prelude::*;

use super::{
    models::{Comes, Event},
    player::Replaced,
    world::{Address, World, call, lock, memory, name, set},
};

/// The actor values that the meters show.
const HEALTH: FormId = FormId(0x2d4);
const ACTION_POINTS: FormId = FormId(0x2d5);

/// What the game's classes call for their parts, `HUDMenu::AddHUDObject`.
pub const PARTS: [(usize, Place); 10] = [
    (0x1_4127_f080, Place::ExperienceMeter),
    (0x1_4127_ef20, Place::EnemyHealthMeter),
    (0x1_4128_0410, Place::RadiationMeter),
    (0x1_4127_fd30, Place::HealthMeter),
    (0x1_4127_ec60, Place::CriticalMeter),
    (0x1_4127_e6e0, Place::ActionPointsMeter),
    (0x1_4127_e840, Place::ActiveEffects),
    (0x1_4127_e9a0, Place::Ammunition),
    (0x1_4127_f1e0, Place::ExplosiveAmmunition),
    (0x1_4127_f340, Place::FatigueWarning),
];

/// Something that happens to both.
#[derive(Clone, Debug)]
pub enum Step {
    Vitals(Vitals),
    Share(Option<RadiationShare>),
    Radiation(Option<Radiation>),
    Release,
    Costs(ActionPointCosts),
    Enemy(Option<EnemyHealth>),
    Tire,
    Ammunition(Option<Ammunition>),
    Throwables(Throwables),
    Reload,
    Weapon(Option<WeaponState>),
    Effects(Option<Vec<ShownEffect>>),
}

fn choose<T: Clone + std::fmt::Debug + 'static>(values: &[T]) -> impl Strategy<Value = T> + Clone + use<T> {
    prop::sample::select(values.to_vec())
}

pub fn any_vitals() -> impl Strategy<Value = Vitals> {
    let amount = choose(&[(100.0, 0.0), (100.0, 0.0), (55.5, -44.5), (20.0, -90.0), (-5.0, -105.0), (0.0, 0.0)])
        .prop_map(|(value, damage)| Amount { value, damage });
    let coming = choose(&[0.0, 0.0, 0.25, 1.5, -0.5, f32::NAN]);
    let fatigue = choose(&[0.0, 0.0, 250.0, 1000.0, 1200.0, -10.0, f32::NAN]);
    let critical = choose(&[0.0, 30.0, 99.9, 100.0, 120.0]);
    (amount.clone(), coming, amount, fatigue, critical, 0..4_u32, 1..5_u32, 1..90_u16).prop_map(
        |(health, coming_health, action_points, fatigue, critical, critical_hits, most_critical_hits, level)| Vitals {
            health,
            coming_health,
            action_points,
            fatigue,
            critical,
            critical_hits,
            most_critical_hits,
            level,
        },
    )
}

fn any_enemy() -> impl Strategy<Value = EnemyHealth> {
    let name = choose(&["Raider", "Glowing Deathclaw", "", "Sentry Bot"]);
    (name, 0.0..=100.0_f32, 0.0..=100.0_f32, any::<[bool; 3]>()).prop_map(
        |(name, percent, percent_behind, [warns, is_legendary, is_strong])| EnemyHealth {
            name: name.into(),
            percent,
            percent_behind,
            warns,
            is_legendary,
            is_strong,
        },
    )
}

fn any_effect() -> impl Strategy<Value = ShownEffect> {
    let cause = choose(&[
        Cause::Other,
        Cause::Addiction,
        Cause::Ingestible(Urgency::None),
        Cause::Ingestible(Urgency::Low),
        Cause::Ingestible(Urgency::Medium),
        Cause::Ingestible(Urgency::High),
    ]);
    (0..49_u32, cause, any::<bool>()).prop_map(|(icon, cause, is_detrimental)| ShownEffect {
        icon,
        cause,
        is_detrimental,
    })
}

/// Orders that only some of these parts take.
pub fn any_order() -> impl Strategy<Value = Order> {
    prop_oneof![
        2 => (prop::sample::select(MeterKind::ALL), any::<bool>())
            .prop_map(|(meter, is_kept)| Order::KeepMeter { meter, is_kept }),
        3 => choose(&[HEALTH, ACTION_POINTS, ACTION_POINTS]).prop_map(Order::FlashMeter),
        1 => Just(Order::RefreshMeters),
    ]
}

pub fn any_step() -> impl Strategy<Value = Step> {
    use prop::option::weighted;
    let radiation = choose(&[0.0, 0.3, 1.0, 7.9, 500.0, 9999.0, 123_456.0, -3.0]).prop_map(Radiation);
    let count = || choose(&[0, 0, 1, 30, 999, 1000, u32::MAX]);
    let ammunition = (count(), count()).prop_map(|(loaded, reserve)| Ammunition { loaded, reserve });
    let throwables = (choose(&[ThrowableKind::Grenade, ThrowableKind::Mine]), choose(&[0, 5, 99, 100]))
        .prop_map(|(kind, count)| Throwables { kind, count });
    let weapon = choose(&[
        WeaponState::Away,
        WeaponState::WantsOut,
        WeaponState::Drawing,
        WeaponState::Drawn,
        WeaponState::WantsAway,
        WeaponState::PuttingAway,
    ]);
    prop_oneof![
        5 => any_vitals().prop_map(Step::Vitals),
        1 => weighted(0.8, (0.0..=1.0_f32).prop_map(RadiationShare)).prop_map(Step::Share),
        3 => weighted(0.7, radiation).prop_map(Step::Radiation),
        1 => Just(Step::Release),
        1 => prop::collection::vec(1.0..60.0_f32, 0..4).prop_map(|costs| Step::Costs(ActionPointCosts(costs))),
        3 => weighted(0.8, any_enemy()).prop_map(Step::Enemy),
        1 => Just(Step::Tire),
        4 => weighted(0.9, ammunition).prop_map(Step::Ammunition),
        2 => throwables.prop_map(Step::Throwables),
        1 => Just(Step::Reload),
        3 => weighted(0.9, weapon).prop_map(Step::Weapon),
        3 => weighted(0.9, prop::collection::vec(any_effect(), 0..8)).prop_map(Step::Effects),
    ]
}

/// What the game has sent to everybody at the beginning, as nobody knows these values yet.
pub fn beginning() -> Vec<Step> {
    vec![
        Step::Vitals(Vitals::default()),
        Step::Share(None),
        Step::Radiation(None),
        Step::Enemy(None),
        Step::Ammunition(None),
        Step::Weapon(None),
        Step::Effects(None),
    ]
}

/// A `BSTOptional` whose flag is at `flag`, if there is a value.
fn event(flag: usize, is_known: bool, write: impl FnOnce(Address)) -> Address {
    let event = memory(0x30);
    if is_known {
        write(event);
    }
    set(event, flag, is_known);
    event
}

fn number<T>(number: Option<T>) -> Address {
    event(4, number.is_some(), |event| {
        if let Some(number) = number {
            set(event, 0, number);
        }
    })
}

/// Tells or clears.
pub fn tell<T: Clone>(fact: &mut Fact<T>, value: Option<&T>) {
    match value {
        Some(value) => fact.tell(value.clone()),
        None => fact.clear(),
    }
}

/// Lets both know of a step. `sink` calls a function of the game for what a part has at a distance from its start.
pub fn tell_both(step: &Step, ours: &mut Facts, world: &World, sink: &dyn Fn(Place, usize, usize, Address)) {
    match step {
        Step::Vitals(vitals) => {
            ours.present.vitals = *vitals;
            give_vitals(vitals, world);
        }
        Step::Share(share) => {
            tell(&mut ours.exposure.share, share.as_ref());
            sink(Place::HealthMeter, 0x4d0, 0x1_40a8_3470, number(share.map(|RadiationShare(share)| share)));
        }
        Step::Radiation(radiation) => {
            tell(&mut ours.exposure.radiation, radiation.as_ref());
            sink(Place::RadiationMeter, 0x328, 0x1_40aa_93e0, number(radiation.map(|Radiation(radiation)| radiation)));
        }
        Step::Release => {
            ours.released.tell(MeleeReleased);
            sink(Place::ActionPointsMeter, 0x408, 0x1_40a0_3a70, memory(0x10));
        }
        // `HUDActionPointData` comes as a message.
        Step::Costs(costs) => ours.costs.tell(costs.clone()),
        Step::Enemy(enemy) => {
            tell(&mut ours.chooser.shown, enemy.as_ref());
            let event = event(0x18, enemy.is_some(), |event| {
                let Some(EnemyHealth { name: title, percent, percent_behind, warns, is_legendary, is_strong }) = enemy
                else {
                    return;
                };
                set(event, 0, name(title));
                set(event, 8, [*percent, *percent_behind]);
                set(event, 0x10, [*warns, *is_legendary, *is_strong]);
            });
            sink(Place::EnemyHealthMeter, 0x330, 0x1_40a2_d770, event);
        }
        Step::Tire => {
            ours.tired.tell(TooTired);
            // `SendHUDMessage::ShowFatigueWarningOnHUD`, which reaches the part by itself, as the next ones do.
            call!(0x1_40ae_2cf0, (),);
        }
        Step::Ammunition(ammunition) => {
            tell(&mut ours.supply.ammunition, ammunition.as_ref());
            let event = event(8, ammunition.is_some(), |event| {
                if let Some(Ammunition { loaded, reserve }) = *ammunition {
                    set(event, 0, [loaded, reserve]);
                }
            });
            sink(Place::Ammunition, 0x1b8, 0x1_40a1_7610, event);
        }
        Step::Throwables(Throwables { kind, count }) => {
            ours.supply.throwables.tell(Throwables { kind: *kind, count: *count });
            let event = memory(0x10);
            set(event, 0, [throwable_number(*kind), *count]);
            sink(Place::ExplosiveAmmunition, 0xf8, 0x1_40a0_ed60, event);
        }
        Step::Reload => {
            ours.reloaded.tell(Reloaded);
            // `SendHUDMessage::OnPlayerReloaded`
            call!(0x1_40ae_20c0, (),);
        }
        Step::Weapon(weapon) => {
            tell(&mut ours.weapon, weapon.as_ref());
            if let Some(weapon) = *weapon {
                // `SendHUDMessage::OnPlayerSetWeaponState` asks the player, who has it behind the lowest bit.
                set(world.player, 0x134, (weapon as u32) << 1);
                call!(0x1_40ae_2110, (),);
            } else {
                sink(Place::Ammunition, 0x210, 0x1_40a1_7750, number::<u32>(None));
            }
        }
        Step::Effects(effects) => {
            let icons = effects.as_ref().map(|effects| EffectIcons::new(effects.iter().copied(), &Choice::default()));
            tell(&mut ours.icons, icons.as_ref());
            let event = event(0x20, effects.is_some(), |event| {
                set(event, 0, bits(effects.as_deref().unwrap_or_default()));
            });
            sink(Place::ActiveEffects, 0xf8, 0x1_40a0_9490, event);
        }
    }
}

/// `ExplosiveAmmoType`
fn throwable_number(kind: ThrowableKind) -> u32 {
    match kind {
        ThrowableKind::Grenade => 1,
        ThrowableKind::Mine => 2,
    }
}

/// A `PlayerActiveEffectIcons`: a bit for each picture, in the word of its color.
fn bits(effects: &[ShownEffect]) -> [u64; 4] {
    let mut words = [0; 4];
    for effect in effects {
        let word = match effect.cause {
            Cause::Other | Cause::Ingestible(Urgency::None) => 0,
            Cause::Ingestible(Urgency::Low) => 1,
            Cause::Ingestible(Urgency::Medium) => 2,
            Cause::Ingestible(Urgency::High) | Cause::Addiction => 3,
        };
        words[word] |= 1_u64 << effect.icon;
    }
    words
}

/// The `HUDActionPointData` of V.A.T.S.
pub fn costs_data(costs: &ActionPointCosts) -> Address {
    /// `HUD_ACTION_POINT_DATA`, and the bit of a small list that it is in the object itself.
    const CLASS: u32 = 2;
    const IS_INSIDE: u32 = 0x8000_0000;
    let data = memory(0x80);
    set(data, 0x18, name("made up"));
    set(data, 0x20, CLASS);
    set(data, 0x28, IS_INSIDE);
    for (index, cost) in costs.0.iter().enumerate() {
        set(data, 0x30 + index * 4, *cost);
    }
    set(data, 0x70, costs.0.len() as u32);
    data
}

/// What the game asks besides its `World`.
#[derive(Default)]
struct Answers {
    coming_health: f32,
    level: u16,
    levels: u32,
}

static ANSWERS: LazyLock<Mutex<Answers>> = LazyLock::new(Mutex::default);

/// The `ActorValue` with what it has of the meters, as addresses.
static VALUES: LazyLock<[usize; 4]> = LazyLock::new(|| {
    let (all, [health, points, fatigue]) = (memory(0x800), [(); 3].map(|()| memory(0x190)));
    for (place, value, id) in [(0xd8, health, HEALTH), (8, points, ACTION_POINTS), (0x1e0, fatigue, FormId(0x2d6))] {
        set(value, 0x14, id.0);
        set(all, place, value);
    }
    [all, health, points, fatigue].map(|object| object as usize)
});

/// `BSTSingletonImplicit<ActorValue>::QInstance`
extern "win64" fn actor_values() -> usize {
    VALUES[0]
}

/// `Actor::GetActionCostActorValue`
extern "win64" fn action_points() -> usize {
    VALUES[2]
}

/// `UIUtils::GetPlayerHPGain`
extern "win64" fn coming_health() -> f32 {
    lock(&ANSWERS).coming_health
}

/// `Actor::GetLevel`
extern "win64" fn level() -> u16 {
    lock(&ANSWERS).level
}

/// `nsLevelUpMenu::OnLevelUpMessageDisplayed`
extern "win64" fn level_shown() {
    lock(&ANSWERS).levels += 1;
}

fn give_vitals(vitals: &Vitals, world: &World) {
    let Vitals { health, coming_health, action_points, fatigue, critical, critical_hits, most_critical_hits, level } =
        *vitals;
    let [_, health_info, points_info, fatigue_info] = *VALUES;
    world.change(|given| {
        given.values.insert(health_info, (health.value, health.damage));
        given.values.insert(points_info, (action_points.value, action_points.damage));
        given.values.insert(fatigue_info, (fatigue, 0.0));
    });
    set(world.player, 0xd48, critical);
    set(world.player, 0xd4c, [critical_hits, most_critical_hits]);
    let mut answers = lock(&ANSWERS);
    (answers.coming_health, answers.level) = (coming_health, level);
}

/// How many new levels were shown since this was last asked.
pub fn take_levels() -> u32 {
    std::mem::take(&mut lock(&ANSWERS).levels)
}

/// Lets the game ask for what is made up here, until this is dropped. Its settings are the usual ones, and ours have the
/// same names and values.
pub fn stand_ins(game: &mut Game) -> Replaced {
    let _: (meters::Tuning, Appearing, Showing) = (game.settings(0), game.settings(0), game.settings(0));
    let _: (Colors, Choice) = (game.settings(0), game.settings(0));
    *lock(&ANSWERS) = Answers::default();
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_4006_b1f0, actor_values as *const c_void),
                (0x1_40df_7770, action_points as *const c_void),
                (0x1_412c_1680, coming_health as *const c_void),
                (0x1_40d7_9e90, level as *const c_void),
                // `nsLevelUpMenu::OnLevelUpMessageDisplayed`
                (0x1_40b3_a6c0, level_shown as *const c_void),
            ],
        )
    }
}

/// Series for what is rare by chance.
pub fn chosen_steps() -> Vec<Vec<super::movie::Step>> {
    use super::movie::{Sight, Step as Any};
    let meters = Any::Meters;
    let hurt = Amount { value: 40.0, damage: -60.0 };
    let whole = Amount { value: 100.0, damage: 0.0 };
    let vitals = Vitals { health: hurt, action_points: hurt, ..Vitals::default() };
    let well = Vitals { health: whole, action_points: whole, ..vitals };
    let flash = || Any::Order(Order::FlashMeter(ACTION_POINTS));
    let keep = |meter, is_kept| Any::Order(Order::KeepMeter { meter, is_kept });
    let critical = |critical, critical_hits| {
        meters(Step::Vitals(Vitals { critical, critical_hits, most_critical_hits: 3, ..well }))
    };
    let aim = |aim| Any::Sight(Sight::Aim(Some(aim)));
    let gun = [
        meters(Step::Ammunition(Some(Ammunition { loaded: 10, reserve: 70 }))),
        meters(Step::Weapon(Some(WeaponState::Drawn))),
        aim(Aim::Gun),
    ];
    let with_gun = |steps: Vec<Any>| gun.iter().cloned().chain(steps).collect::<Vec<_>>();
    let gain = |before| Gain { level: 1, before, points: 40.0, comes_with_news: false };
    vec![
        // The sound for too few action points is heard again only after the button was let go.
        vec![
            meters(Step::Vitals(vitals)),
            flash(),
            flash(),
            meters(Step::Release),
            flash(),
            Any::Wait(30, 33),
            flash(),
        ],
        // Pictures of effects get the new color of the HUD, and keep those that are of their own.
        vec![
            meters(Step::Effects(Some(vec![
                ShownEffect { icon: 3, cause: Cause::Other, is_detrimental: false },
                ShownEffect { icon: 4, cause: Cause::Ingestible(Urgency::Low), is_detrimental: false },
            ]))),
            Any::Recolor(GameColors { hud: [0.1, 0.5, 0.9], ..GameColors::default() }),
        ],
        // A meter that is kept stays, and goes at last.
        vec![
            keep(MeterKind::Health, true),
            keep(MeterKind::Critical, true),
            Any::Wait(5, 1250),
            keep(MeterKind::Health, false),
            keep(MeterKind::Critical, false),
            // It goes at once, and not after its usual time.
            Any::Wait(1, 1250),
            Any::Wait(6, 1250),
        ],
        // A critical hit is filled and used.
        vec![critical(50.0, 0), critical(100.0, 1), Any::Wait(10, 33), critical(0.0, 0), Any::Wait(4, 1250)],
        // Ammunition goes after ten seconds, and comes again with each reason to show it.
        with_gun(vec![
            Any::Wait(10, 1250),
            meters(Step::Reload),
            Any::Wait(10, 1250),
            aim(Aim::Sights),
            Any::Wait(10, 1250),
            aim(Aim::Activate),
            meters(Step::Ammunition(Some(Ammunition { loaded: 9, reserve: 70 }))),
            Any::Wait(10, 1250),
            meters(Step::Ammunition(Some(Ammunition { loaded: 0, reserve: 0 }))),
            Any::Wait(10, 1250),
        ]),
        // The player reloads while the weapon is hidden, which counts afterwards.
        with_gun(vec![
            Any::Wait(10, 1250),
            aim(Aim::Fists),
            meters(Step::Ammunition(Some(Ammunition { loaded: 9, reserve: 70 }))),
            Any::Wait(3, 33),
            meters(Step::Reload),
            aim(Aim::Activate),
            Any::Wait(3, 33),
        ]),
        // Nobody has reloaded yet, and another crosshair is no reason to show ammunition.
        vec![
            meters(Step::Ammunition(Some(Ammunition { loaded: 0, reserve: 1 }))),
            meters(Step::Weapon(Some(WeaponState::Away))),
            aim(Aim::Command),
            Any::Wait(3, 33),
        ],
        // One reads for a second that the player is tired.
        vec![meters(Step::Tire), Any::Wait(9, 100), Any::Wait(1, 120), Any::Wait(1, 120), Any::Wait(3, 33)],
        // Experience for a place goes slowly with the news about it, and other experience goes at once.
        vec![
            Any::News(Event::Place(0, Gain { comes_with_news: true, ..gain(10.0) }, Comes::Before)),
            Any::Look(50),
            Any::News(Event::Gain(gain(50.0))),
            Any::Look(25),
        ],
        // The player gets a new level, which the corner says as well.
        vec![Any::News(Event::Gain(gain(980.0))), Any::Wait(220, 33)],
        // The number for radiation comes and goes with speeds of its own.
        vec![
            meters(Step::Radiation(Some(Radiation(3.5)))),
            Any::Wait(8, 7),
            meters(Step::Radiation(None)),
            Any::Wait(12, 7),
        ],
    ]
}

/// Series in which a wide subtitle takes the place of meters.
pub fn steps_beside_subtitles() -> Vec<Vec<super::movie::Step>> {
    use super::movie::{Step as Any, WIDE_TEXT};
    let meters = Any::Meters;
    let hurt = Amount { value: 40.0, damage: -60.0 };
    let vitals = Vitals { health: hurt, action_points: hurt, ..Vitals::default() };
    let flash = || Any::Order(Order::FlashMeter(ACTION_POINTS));
    let subtitles = |text| Any::Subtitle(Some(("Codsworth", text)));
    let mode = |mode, is_on| Any::Order(set_mode(mode, is_on));
    vec![
        // Subtitles need the place, and the modes change meanwhile.
        vec![
            meters(Step::Vitals(vitals)),
            Any::Wait(4, 33),
            subtitles(WIDE_TEXT.as_str()),
            mode(f4_ui::hud::modes::Mode::ActivateType, true),
            Any::Wait(6, 33),
            subtitles("Hello."),
            Any::Wait(6, 33),
        ],
        // The modes change just after a subtitle needs the place, and after it does not any more.
        vec![
            meters(Step::Vitals(vitals)),
            meters(Step::Tire),
            subtitles(WIDE_TEXT.as_str()),
            mode(f4_ui::hud::modes::Mode::ActivateType, true),
            subtitles("Hello."),
            mode(f4_ui::hud::modes::Mode::ActivateType, false),
        ],
        // That the player is tired makes room as well.
        vec![meters(Step::Tire), Any::Wait(4, 33), subtitles(WIDE_TEXT.as_str()), Any::Look(1)],
        // One hears that there are too few action points, although a subtitle is in front of the meter.
        vec![meters(Step::Vitals(vitals)), subtitles(WIDE_TEXT.as_str()), flash()],
    ]
}

/// The player has too few action points in power armor, where one hears that although another meter shows them.
pub fn steps_in_power_armor() -> Vec<super::movie::Step> {
    use super::movie::Step as Any;
    let flash = || Any::Order(Order::FlashMeter(ACTION_POINTS));
    vec![flash(), flash(), Any::Meters(Step::Release), flash(), Any::Wait(3, 33)]
}
