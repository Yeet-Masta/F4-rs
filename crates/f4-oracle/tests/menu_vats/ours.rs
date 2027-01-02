//! The rest of the game for our menu. It has the rules of `f4_gameplay::vats`, and writes down what the menu orders in the
//! words of the other side.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_gameplay::vats::{
    plan::{Boosts, MOST_ACTIONS, Plan, PlanSettings, Refusal, Step, Wish, health_left, places},
    targets::{Chooser, Target as Found, TargetSettings, Targets},
};
use f4_oracle::game::Game;
use f4_platform::input::{
    controls::Context,
    layers::{LayerId, Layers},
};
use f4_ui::{
    buttons::Request,
    menus::{
        lock::BarHost,
        vats::{
            Aim, Celebration, Critical, Dropped, Host, Insight, Look, Order, Part, Place, Planned, Playback, Player,
            Portrait, Push, Reason, Refused, Resistance, Search, Settings, Shown, Standing, Target, Use,
        },
    },
    objects::color::GameColors,
    stack::{Change, Surroundings},
};
use f4_world::{
    Message, MessageKind, Payload, ReferenceKey,
    message::{MeterKind, Order as HudOrder},
};
use glam::Vec3;

use super::{
    owned::owned,
    theirs::{self, kinds_of_resistances},
    world::{DAMAGE, THING, bodies, key, person, planned, world},
};

/// The charge of a critical hit.
const FULL: f32 = 100.0;

/// A part of the target: the node of the model where it is, and its kind.
#[derive(Clone, Debug)]
struct Limb {
    node: String,
    kind: Option<u8>,
}

#[derive(Default)]
pub struct Engine {
    log: Vec<String>,
    messages: Vec<Message>,
    settings: Settings,
    target_settings: TargetSettings,
    plan_settings: PlanSettings,
    colors: GameColors,
    layers: Layers,
    targets: Targets,
    target: Option<usize>,
    limbs: Vec<Limb>,
    plan: Plan,
    /// Whom the last search has found, and whether the player sees them.
    candidates: Vec<(usize, bool)>,
    pub announces_critical: bool,
    pub pushes: Vec<Push>,
    pub uses: Vec<Use>,
    pub allows_stimpaks: bool,
    pub pipboy_is_busy: bool,
    pub has_burst: bool,
    pub focus: Option<usize>,
    /// The chance of the attack that the player wanted last.
    pub chance: Option<f32>,
}

impl Engine {
    pub fn new(game: &Game, settings: Settings, colors: GameColors) -> Self {
        Self {
            settings,
            colors,
            target_settings: game.settings(0),
            plan_settings: game.settings(0),
            announces_critical: true,
            allows_stimpaks: theirs::allows_stimpaks(),
            ..Self::default()
        }
    }

    fn log(&mut self, text: impl Into<String>) {
        self.write_messages();
        self.log.push(text.into());
    }

    /// The key has looked for targets before the menu opens.
    pub fn assume_found(&mut self) {
        self.candidates = world(|world| world.found.clone());
    }

    pub fn forget_search(&mut self) {
        self.candidates.clear();
    }

    /// Messages count as sent before whatever comes next.
    fn write_messages(&mut self) {
        for Message { menu, kind, payload } in std::mem::take(&mut self.messages) {
            self.log.push(match payload {
                Payload::Hud(HudOrder::SetMode { mode, is_on }) => {
                    assert_eq!(&*mode, "VATS");
                    format!("mode {is_on}")
                }
                Payload::Hud(HudOrder::KeepMeter { meter, is_kept }) => {
                    let number = MeterKind::ALL.iter().position(|other| *other == meter).unwrap();
                    format!("meter {number} {is_kept}")
                }
                Payload::None => {
                    let kind = match kind {
                        MessageKind::Show => 1,
                        MessageKind::Hide => 3,
                        other => panic!("the menu sends {other:?}"),
                    };
                    format!("send {menu} {kind}", menu = &*menu)
                }
                Payload::Bool(true) => format!("send {menu} 1 around", menu = &*menu),
                other => panic!("the menu sends {other:?}"),
            });
        }
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.write_messages();
        std::mem::take(&mut self.log)
    }

    /// What the layers allow now, in the numbers of the game.
    pub fn allowed(&self) -> [u32; 2] {
        let allowed = self.layers.allowed_by(LayerId(0));
        [allowed.actions.bits(), allowed.features.bits()]
    }

    fn change_keys(&mut self, context: Context, is_on: bool) {
        let number = match context {
            Context::Vats => 13,
            Context::VatsPlayback => 14,
            other => panic!("the menu has nothing to do with {other:?}"),
        };
        self.log(format!("keys {number} {is_on}"));
    }

    /// Who the target is.
    fn who(&self) -> Option<usize> {
        self.target
    }

    fn distance(target: ReferenceKey) -> f32 {
        world(|world| (world.player - world.people[person(target)].position).length())
    }

    fn reach(&self) -> f32 {
        let perks = world(|world| world.perks);
        self.plan_settings.reach(|place, number| perks.change(place, number))
    }

    fn wish(&self, part: usize, chance: f32) -> Option<Wish> {
        Some(Wish { target: key(self.target?), part: self.limbs.get(part)?.kind, chance })
    }

    /// Where the first attack of the plan goes.
    fn first_aim(&self) -> String {
        let first = self.plan.steps().find(|step| step.action.is_attack()).expect("something is planned");
        let who = person(first.target);
        let body = bodies()[world(|world| world.people[who].body)];
        let node = first.part.and_then(|kind| body.part(kind)?.target.clone());
        format!("aim at {} of {who}", node.unwrap_or_default().to_lowercase())
    }

    fn name_of(&self, part: usize) -> String {
        format!("{} of {}", self.limbs[part].node.to_lowercase(), self.target.expect("somebody has the part"))
    }
}

fn number_of(targets: &Targets) -> Option<usize> {
    let chosen = targets.chosen()?.key;
    targets.list().iter().position(|target| target.key == chosen)
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, context: Context) {
        self.change_keys(context, true);
    }

    fn remove_keys(&mut self, context: Context) -> bool {
        self.change_keys(context, false);
        true
    }

    fn has_button_for(&self, _: Name) -> bool {
        false
    }

    fn uses_gamepad(&self) -> bool {
        world(|world| world.uses_gamepad)
    }

    fn tell(&mut self, _: Change) {}
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        self.colors
    }

    fn ask_bar(&mut self, _: Request) {}
}

impl Host for Engine {
    fn settings(&self) -> &Settings {
        &self.settings
    }

    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }

    fn play(&mut self, sound: &'static str) {
        self.log(format!("play {sound}"));
    }

    fn order(&mut self, order: Order) {
        let text = match order {
            Order::EndCommand => "end command".to_owned(),
            Order::Light(is_on) => format!("light {is_on}"),
            Order::LightTarget(target) => format!("light {}", person(target)),
            Order::EndSighting => "end sighting".to_owned(),
            Order::LoadIfEmpty => {
                let is_empty = world(|world| {
                    world.has_ammo && world.loaded == 0 && world.weapon.is_some_and(|weapon| weapon.flags & 1 << 3 == 0)
                });
                if !is_empty {
                    return;
                }
                "load".to_owned()
            }
            Order::HoldCamera => {
                self.log("camera follows false");
                self.log("arms true");
                "body hidden true true".to_owned()
            }
            Order::ReleaseCamera => {
                self.log("look at nothing within 0");
                "camera follows true".to_owned()
            }
            Order::ShowPlayer => "arms false".to_owned(),
            Order::HandOverCamera { shows_attacks } => {
                self.log("camera follows true");
                if !shows_attacks {
                    return;
                }
                "camera shows attacks".to_owned()
            }
            Order::Advance(_) => return,
            Order::Look(look, seconds) => {
                let what = match look {
                    Look::Target(target) => format!("target {}", person(target)),
                    Look::Part(part) => self.name_of(part),
                    Look::Around { closer } => {
                        assert_eq!(closer, self.settings.closer);
                        "around".to_owned()
                    }
                };
                format!("look at {what} within {seconds}")
            }
            Order::AimAtPlan => self.first_aim(),
            Order::TurnPlayer => "turn player".to_owned(),
            Order::RestoreRate(rate) => format!("rate {}", rate.unwrap_or(100.0)),
            Order::Calm => "calm".to_owned(),
            Order::SlowTime(Some(factor)) => format!("time {factor} 1"),
            Order::SlowTime(None) => "time 0 0".to_owned(),
            Order::BeginPicture(seconds) => format!("picture begins {seconds}"),
            Order::EndPicture(seconds) => format!("picture ends {seconds}"),
            Order::Focus(target) => {
                self.focus = Some(person(target));
                return;
            }
            Order::ShowCritical => "critical".to_owned(),
            Order::Highlight(part) => format!("glow {part:?}"),
            Order::Burst => {
                self.has_burst = true;
                return;
            }
            Order::Measure => {
                (0..self.limbs.len()).for_each(|_| self.log("measure"));
                return;
            }
            Order::ShowWay(is_shown) => format!("way {is_shown}"),
            Order::AllowStimpaks(allows) => {
                self.allows_stimpaks = allows;
                return;
            }
            Order::Pay(cost) => format!("pay {cost}"),
            Order::FlashActionPoints => "flash".to_owned(),
            Order::MarkCosts { is_planning } => {
                const MOST: usize = 16;
                let most = world(|world| world.action_points[1]);
                let steps = self.plan.steps().filter(|_| is_planning).take(MOST);
                format!("costs {:?}", steps.map(|step| step.cost * (1.0 / most)).collect::<Vec<_>>())
            }
            Order::ShowTarget(target) => format!("hud target {:?}", target.map(person)),
            Order::ShowHealth(percent) => {
                format!("hud health {:?}", percent.map(|percent| (percent * 100.0).round() / 100.0))
            }
            Order::Tell(notice) => {
                let text = match notice.setting() {
                    "sVATSFollowerTarget" => "Invalid Target.",
                    "sNoAmmo" => "Missing required ammo.",
                    "sVATSMessageZeroChance" => "You have zero chance to hit.",
                    "sVATSMsgRemoveMeleeCommand" => "Melee target out of range. Removing attack commands.",
                    other => panic!("no such text: {other}"),
                };
                format!("tell {text}")
            }
            Order::Celebrating(is_celebrating) => format!("celebrates {is_celebrating}"),
        };
        self.log(text);
    }

    fn standing(&self) -> Option<Standing> {
        // The game's own question is asked in a test of its own.
        world(|world| world.can_choose.then(Standing::default))
    }

    fn pipboy_is_busy(&self) -> bool {
        self.pipboy_is_busy
    }

    fn player(&self) -> Player {
        world(|world| Player {
            strikes: world.strikes(),
            peeks: world.peeks,
            is_sighted: world.is_sighted,
            action_points: world.action_points[0],
            most_action_points: world.action_points[1],
        })
    }

    fn time_factor(&self) -> f32 {
        world(|world| world.time_factor)
    }

    fn screen(&self) -> [u32; 2] {
        world(|world| world.screen)
    }

    fn take_pushes(&mut self) -> Vec<Push> {
        std::mem::take(&mut self.pushes)
    }

    fn take_uses(&mut self) -> Vec<Use> {
        std::mem::take(&mut self.uses)
    }

    fn take_celebration(&mut self) -> Option<Celebration> {
        world(|world| world.celebration.take())
    }

    fn announces_critical(&mut self) -> &mut bool {
        &mut self.announces_critical
    }

    fn sees_target(&self) -> bool {
        world(|world| world.sees_somebody)
    }

    fn search(&mut self, only_drawn: bool) {
        self.log(format!("search {only_drawn}"));
        self.candidates = world(|world| world.found.clone());
    }

    fn search_state(&mut self) -> Search {
        if self.candidates.is_empty() {
            Search::Empty
        } else if world(|world| world.is_waiting) {
            Search::Waiting
        } else {
            Search::Done { sees_anybody: self.candidates.iter().any(|(_, is_seen)| *is_seen) }
        }
    }

    fn end_search(&mut self) {
        self.candidates.clear();
        self.log("end search");
    }

    fn take_targets(&mut self, chosen: Option<ReferenceKey>) -> Vec<Target> {
        let found = std::mem::take(&mut self.candidates);
        let is_planned = |who| self.plan.steps().any(|step| step.target == key(who));
        let is_kept = |&(who, is_seen): &(usize, bool)| {
            (is_seen || chosen == Some(key(who)) || is_planned(who)) && world(|world| world.people[who].is_valid)
        };
        let list: Vec<_> = found.into_iter().filter(is_kept).map(|(who, _)| who).collect();
        let (player, heading) = world(|world| (world.player, world.heading));
        let of_world = list.iter().map(|&who| {
            let somebody = world(|world| world.people[who].clone());
            let is_peaceful = who != THING && !somebody.is_hostile;
            Found { key: key(who), position: somebody.position, middle: somebody.middle, is_peaceful }
        });
        self.targets = Targets::new(of_world, player, heading);
        let place = |target: &Found| list.iter().position(|&who| key(who) == target.key).unwrap();
        self.targets.list().iter().map(|target| Target { key: target.key, found: place(target) }).collect()
    }

    fn is_valid(&self, target: ReferenceKey) -> bool {
        world(|world| world.people[person(target)].is_valid)
    }

    fn first_target(&self) -> Option<usize> {
        let mut targets = self.targets.clone();
        targets.choose_first(&self.target_settings, &world(|world| world.view));
        number_of(&targets)
    }

    fn faced_target(&self) -> Option<usize> {
        let mut targets = self.targets.clone();
        targets.choose_again(Some(key(self.target?)));
        targets.choose_faced(&world(|world| world.view));
        number_of(&targets)
    }

    fn target_towards(&self, chosen: usize, direction: [f32; 2]) -> Option<usize> {
        let mut targets = self.targets.clone();
        targets.choose_again(targets.list().get(chosen).map(|target| target.key));
        let is_there = targets.choose_towards(&self.target_settings, &world(|world| world.view), direction);
        number_of(&targets).filter(|_| is_there)
    }

    fn target_at(&self, _: [i32; 2]) -> Option<usize> {
        let depth = |target: &Found| {
            let who = person(target.key);
            world(|world| world.people[who].is_at_mouse.then(|| world.spot(who, "").z))
        };
        let depths = self.targets.list().iter().enumerate().filter_map(|(place, target)| Some((place, depth(target)?)));
        depths.reduce(|best, next| if next.1 < best.1 { next } else { best }).map(|(place, _)| place)
    }

    fn describe(&mut self, target: ReferenceKey) -> Portrait {
        const NAMES: [&str; 6] = ["Anna", "Bert", "Carl", "Dora", "Emil", "Mine"];

        let who = person(target);
        let somebody = world(|world| world.people[who].clone());
        let (strikes, has_insight) = world(|world| (world.strikes(), world.has_insight));
        let has_node = |name: &str| world(|world| world.has_node(who, name));
        self.target = Some(who);
        let parts = if who == THING {
            Vec::new()
        } else {
            let chooser = Chooser {
                strikes,
                is_restricted: somebody.is_restricted,
                is_lost: &|limb| somebody.lost >> limb & 1 != 0,
                has_node: &has_node,
            };
            chooser.parts(bodies()[somebody.body], &owned().forms)
        };
        let whole = Limb { node: String::new(), kind: None };
        let has_condition = |kind: u8| {
            f4_gameplay::vats::targets::limbs_for_blows(bodies()[somebody.body], &owned().forms)
                .iter()
                .any(|&(limb, _)| limb == kind)
        };
        let limbs = parts.iter().map(|part| {
            let part = part.part.expect("bodies have parts");
            let node = part.target.clone().expect("one can aim at it");
            (Limb { node, kind: Some(part.numbers.kind) }, part.title.clone())
        });
        let limbs: Vec<_> = if who == THING { vec![(whole, None)] } else { limbs.collect() };
        let shown = limbs.iter().map(|(limb, title)| Part {
            kind: limb.kind,
            name: match title {
                Some(title) if !strikes => title.as_str().into(),
                None if !strikes && who != THING => Arc::default(),
                _ => NAMES[who].into(),
            },
            health: limb.kind.filter(|&kind| has_condition(kind)).map_or(1.0, |_| somebody.limb_health),
        });
        let parts = shown.collect();
        self.limbs = limbs.into_iter().map(|(limb, _)| limb).collect();

        let mut resistances: Vec<Resistance> = Vec::new();
        for (place, kind) in kinds_of_resistances().into_iter().enumerate() {
            let amount = somebody.resistances[place];
            let is_immune = somebody.immune >> place & 1 != 0;
            match resistances.iter_mut().find(|other| other.kind == kind) {
                Some(other) => (other.amount, other.is_immune) = (other.amount + amount, is_immune),
                None => resistances.push(Resistance { kind, amount, is_immune }),
            }
        }
        resistances.retain(|resistance| resistance.amount != 0.0 || resistance.is_immune);
        let insight = (has_insight && who != THING).then(|| Insight { level: somebody.level.into(), resistances });
        Portrait { is_restricted: somebody.is_restricted, is_hostile: somebody.is_hostile, parts, insight }
    }

    fn place_of(&self, part: usize) -> Option<Place> {
        let (who, limb) = (self.target?, self.limbs.get(part)?);
        let Vec3 { x, y, z } = world(|world| world.spot(who, &limb.node));
        Some(Place { position: [x, y], is_ahead: z > 0.0 })
    }

    fn nearness(&self, part: usize, place: [i32; 2]) -> f32 {
        let who = self.target.expect("somebody has the part");
        world(|world| world.spot(who, &self.limbs[part].node).normalize().dot(world.mouse_ray(place)))
    }

    fn aim(&mut self, part: usize) -> Aim {
        let (Some(who), kind) = (self.who(), self.limbs[part].kind) else { return Aim::default() };
        let (somebody, perks, strikes) = world(|world| (world.people[who].clone(), world.perks, world.strikes()));
        let ((visible, chance), is_free) = world(|world| (world.sight(who, kind), world.is_free(who, kind)));
        let chance = world(|world| world.owned_chance(who, kind)).unwrap_or(chance);
        let is_measured = visible >= 0.0;
        let is_near = !strikes
            || somebody.is_attached
                && self.plan_settings.can_reach(self.reach(), Self::distance(key(who)), somebody.way);
        let bonus = if strikes {
            0.0
        } else {
            let count = self.plan.attacks_in_a_row(key(who), kind);
            let each = perks.change(places::CHANCE_FOR_SAME_LIMB, 0.0).max(0.0) * 0.01;
            each * count as f32
        };
        let can_aim = is_measured && is_free && is_near;
        Aim { is_measured, chance: can_aim.then_some(chance + bonus), bonus }
    }

    fn plan(&mut self, part: usize, chance: f32) -> Result<(), Refused> {
        let (arsenal, seed) = world(|world| (world.arsenal(), world.seed));
        let wish = self.wish(part, chance).expect("there is a target");
        let before = self.plan.groups().len();
        self.chance = (before < MOST_ACTIONS).then_some(chance);
        match self.plan.add(&self.plan_settings, &arsenal, &wish, &mut Random::new(seed)) {
            Ok(()) => {
                let steps = self.plan.groups()[before].clone();
                steps.iter().for_each(|step| self.log(planned(&step.command(&self.plan_settings))));
                Ok(())
            }
            Err(Refusal::Full) => Err(Refused { reason: Some(Reason::Full), is_too_expensive: false }),
            Err(Refusal::TooExpensive) => Err(Refused { reason: None, is_too_expensive: true }),
            Err(refusal) => {
                let reason = if refusal == Refusal::NoBullets { Reason::NoBullets } else { Reason::NoChance };
                // The original looks at the price of the attack alone then, without loading.
                let cost = single_cost(&self.plan, &self.plan_settings, refusal);
                Err(Refused { reason: Some(reason), is_too_expensive: cost > arsenal.action_points })
            }
        }
    }

    fn take_back(&mut self) -> bool {
        let group = self.plan.take_back();
        group.iter().flatten().for_each(|_| self.log("plan less"));
        group.is_some()
    }

    fn drop_lost(&mut self) -> Dropped {
        let list: Vec<_> = self.targets.list().iter().map(|target| target.key).collect();
        let reach = world(|world| world.strikes()).then(|| self.plan_settings.reach_of_plans(self.reach()));
        let firsts = self.plan.groups().iter().map(|group| group[0].target);
        let is_far =
            |target: &ReferenceKey| list.contains(target) && reach.is_some_and(|reach| Self::distance(*target) > reach);
        let too_far = firsts.filter(is_far).count();
        let [is_any, _] = self.plan.check(|target| list.contains(&target), reach, Self::distance);
        Dropped { is_any, too_far }
    }

    fn planned(&self) -> Vec<Planned> {
        let attacks = self.plan.groups().iter().filter_map(|group| group.iter().find(|step| step.action.is_attack()));
        attacks.map(|step| Planned { target: step.target, part: step.part }).collect()
    }

    fn costs(&self) -> Vec<f32> {
        self.plan.steps().map(|step| step.cost).collect()
    }

    fn foresee(&mut self, next: Option<usize>) -> f32 {
        let (perks, strikes, has_weapon) = world(|world| (world.perks, world.strikes(), world.weapon.is_some()));
        let change = |place, number| perks.change(place, number);
        let boosts = if strikes { Boosts::of_blows(&self.plan_settings, change) } else { Boosts::of_shots(change) };
        assert!(strikes || has_weapon, "bare hands strike");
        self.plan.strengthen(&boosts, Self::distance);
        let who = self.target.expect("somebody is the target");
        let harm = |factor: f32, is_critical| DAMAGE * factor * if is_critical { 2.0 } else { 1.0 };
        let to_target = |step: &&Step| step.action.is_attack() && step.target == key(who);
        let steps = self.plan.steps().filter(to_target);
        let mut damage: f32 = steps.map(|step| harm(step.damage_factor, step.is_critical)).sum();
        if let Some(next) = next {
            let (factor, is_critical) = self.plan.boost_of_next(&boosts, key(who), self.limbs[next].kind);
            damage += harm(factor, is_critical);
        }
        let [health, full] = world(|world| world.people[who].health);
        health_left(health, full, damage) * 100.0
    }

    fn begin_playback(&mut self, peeks: bool) {
        self.log("plan nothing");
        let (arsenal, limbs) = (world(|world| world.arsenal()), [(0, 1)]);
        let commands = self.plan.commands(&self.plan_settings, &arsenal, |_| limbs.to_vec(), &mut Random::new(1));
        commands.iter().for_each(|command| self.log(planned(command)));
        self.log("light false");
        self.log(format!("first person {peeks}"));
        if peeks {
            self.log("body hidden true false");
        }
        self.log("vats 1");
    }

    fn clear_plan(&mut self) {
        self.plan = Plan::default();
    }

    fn playback(&self) -> Playback {
        world(|world| {
            let is_useful =
                |waiting: &&super::world::Waiting| waiting.action.is_attack() && !world.people[waiting.target].is_dead;
            Playback {
                shown: world.queue.first().map(|waiting| Shown {
                    number: waiting.number,
                    target: Some(key(waiting.target)),
                    is_free_critical: waiting.action.is_attack() && waiting.is_critical && !waiting.costs_charge,
                }),
                count: world.queue.len(),
                useful: world.queue.iter().filter(is_useful).count(),
                can_be_critical: world.queue.iter().any(|waiting| waiting.can_be_critical),
            }
        })
    }

    fn quit_playback(&mut self) {
        self.log("quit");
    }

    fn critical(&self) -> Critical {
        world(|world| Critical { charge: world.charge, saved: world.saved, full: FULL })
    }

    fn use_critical(&mut self) -> bool {
        let has = world(|world| world.has_critical);
        if has {
            self.log("use critical");
            world(
                |world| {
                    if world.charge >= FULL { world.charge = 0.0 } else { world.saved = world.saved.saturating_sub(1) }
                },
            );
        }
        has
    }
}

/// What the original compares with the player's action points when an attack cannot be planned anyway.
fn single_cost(plan: &Plan, settings: &PlanSettings, refusal: Refusal) -> f32 {
    let (arsenal, strikes) = world(|world| (world.arsenal(), world.strikes()));
    let used: u32 = plan.steps().filter(|step| step.action.is_attack()).map(|step| step.shots).sum();
    let all = settings.shots_of(arsenal.weapon.as_ref());
    let shots = match arsenal.bullets {
        Some(bullets) => bullets.saturating_sub(used).min(all),
        None if strikes
            && arsenal.weapon.is_some_and(|weapon| weapon.flags & f4_forms::equipment::Weapon::IS_AUTOMATIC != 0) =>
        {
            all
        }
        None => 1,
    };
    debug_assert!(refusal != Refusal::TooExpensive);
    plan.cost() + shots as f32 * (arsenal.cost / all.max(1) as f32)
}
