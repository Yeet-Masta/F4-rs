//! Where the ways into all furniture of the owner begin, and where those out of it end, from the files on.

use std::{
    collections::{HashMap, HashSet},
    f32::consts::TAU,
    ffi::c_void,
};

use f4_animation::{
    idles::{
        IdleTrees,
        files::{Course, Known},
        interactions::{Files, Graph, Interaction, Sex, find, own_graphs, sets_for},
    },
    library::{AnimationSet, FileList, GraphId, Role, files::Owner},
};
use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, activator::Marker, race::Race};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_world::furniture::{Place, Site, Steps, Way};
use glam::Vec3;

use crate::{
    original::{Address, Replaced, Scrap, field, functions},
    plugins::{Seat, plugins},
    stage::{ACTIONS, OriginalRace, Stage, holds, labeled},
    world::{Label, world},
};

/// Where something in the world has its heading, its position, its base and its size in hundredths.
const HEADING: usize = 0xc8;
const POSITION: usize = 0xd0;
const BASE: usize = 0xe0;
const SCALE: usize = 0x108;

extern "win64" fn size(_: Address) -> f32 {
    64.0
}

extern "win64" fn yes() -> bool {
    true
}

/// Stands for `SphereCast`: nothing is in the way.
extern "win64" fn is_in_the_way() -> bool {
    false
}

/// An `EntryPoint`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Point {
    position: [f32; 4],
    idle: Address,
    graph: GraphId,
    heading: f32,
    left: f32,
    right: f32,
    _a: u32,
}

/// A `MarkerData`: the number of the marker, and a list of points.
#[repr(C)]
#[derive(Clone, Copy)]
struct Points {
    marker: u32,
    _a: u32,
    list: [Address; 4],
}

const _: () = assert!(size_of::<Point>() == 0x30 && size_of::<Points>() == 0x28);

impl Points {
    fn read(&self) -> Vec<Point> {
        // SAFETY: the game has made this list, with its items at 8 and their number at 0x18.
        unsafe {
            let list = std::ptr::from_ref(&self.list).addr();
            let (items, count): (Address, u32) = (field(list, 8), field(list, 0x18));
            (0..count as usize).map(|index| field(items, index * size_of::<Point>())).collect()
        }
    }
}

/// The idle of a way, and the graph that plays it.
type Player = (FormId, GraphId);

/// Whether two angles are nearly the same. The game has fast stand-ins for the sine and the arc tangent.
fn is_same_angle(one: f32, other: f32) -> bool {
    let between = (one - other).rem_euclid(TAU);
    between.min(TAU - between) < 0.002
}

fn check(stage: &Stage, site: &Site<'_>, ours: &[Place<Player>], theirs: &[Points]) {
    let markers: Vec<_> = theirs.iter().map(|points| points.marker as usize).collect();
    assert_eq!(ours.iter().map(|place| place.marker).collect::<Vec<_>>(), markers);
    for (place, theirs) in ours.iter().zip(theirs) {
        let points = theirs.read();
        let players: Vec<Player> = points.iter().map(|point| (stage.idle(point.idle), point.graph)).collect();
        assert_eq!(place.entries.iter().map(|entry| entry.idle).collect::<Vec<_>>(), players);
        for (entry, point) in place.entries.iter().zip(&points) {
            let position = Vec3::from_slice(&point.position);
            // Small differences of angles count more, the longer the ways are to the marker and from there.
            let marker = Vec3::from_array(site.furniture.markers[place.marker].position).length();
            let tolerance = 0.02 + 0.001 * (position.distance(site.position) + 2.0 * marker);
            assert!(entry.position.abs_diff_eq(position, tolerance), "{entry:?} {point:?}");
            assert!(is_same_angle(entry.heading, point.heading), "{entry:?} {point:?}");
            let steps = [entry.steps.left, entry.steps.right].map(|time| time.unwrap_or(f32::MAX));
            assert_eq!(steps, [point.left, point.right], "{entry:?}");
        }
    }
}

/// The graph of a whole body, by the path of its project. `roots` has the first graph of each project.
fn body(project: &str, roots: &[(String, String)]) -> Option<Graph> {
    let (folder, file) = project.rsplit_once('\\').unwrap_or(("", project));
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let (_, root) = roots.iter().find(|(known, _)| known.eq_ignore_ascii_case(name))?;
    let behavior = Name::new(&format!(r"{folder}\{root}"));
    Some(Graph { id: GraphId::new::<&str>(project, &[]), behavior, idles: behavior, folders: Vec::new() })
}

/// Somebody of a race who can use furniture.
struct User<'a> {
    id: FormId,
    race: &'a Race,
    labels: Vec<Label>,
    sex: Sex,
}

impl User<'_> {
    fn has_sets_for(&self, used: &[Label]) -> bool {
        !self.sets_for(used).is_empty()
    }

    fn sets_for(&self, used: &[Label]) -> Vec<&'static AnimationSet<Label>> {
        sets_for(&world().races, self.id, Role::Furniture, false, Some(&self.labels), Some(used))
    }

    /// Their own graphs, and those that they get for a thing.
    fn graphs(&self, stage: &Stage, used: &[Label], roots: &[(String, String)]) -> Vec<Graph> {
        /// The flag of races whose men and women move alike.
        const MOVE_ALIKE: u32 = 1 << 9;
        let bodies = self.race.behaviors.each_ref().map(|model| body(model.path.as_deref()?, roots));
        let move_alike = self.race.numbers.flags & MOVE_ALIKE != 0;
        let mut graphs = own_graphs(bodies.each_ref().map(Option::as_ref), move_alike, Some(self.sex));
        graphs
            .extend(self.sets_for(used).into_iter().map(|set| Graph::of_set(set, stage.events.idles_of(set.behavior))));
        graphs
    }
}

/// A way that somebody takes with an idle, out of what the files say about its clip.
fn way(stage: &Stage, found: &Interaction<FormId>) -> Option<Way<Player>> {
    let animation = found.animation.as_deref().map(|path| Name::new(path.trim_end_matches(".hkx")));
    let course = Course(stage.clips.find(found.graph, found.clip, animation)?);
    let (end, turn) = course.end();
    let [left, right] = course.steps();
    Some(Way { idle: (found.idle, found.graph), end, turn, steps: Steps { left, right } })
}

/// Somebody and furniture in the world of the game.
struct Scene {
    user: Box<Memory>,
    furniture: Box<Memory>,
    _replaced: Replaced,
}

impl Scene {
    fn new(game: &mut Game) -> Self {
        let sizes = [(0x338, size as *const c_void), (0x340, size as *const _)];
        // SAFETY: these stand for `IsFurniture` and `SphereCast`, of whose arguments they need none.
        let _replaced = unsafe {
            Replaced::new(game, &[(0x1_4047_c9a0, yes as *const _), (0x1_4019_a200, is_in_the_way as *const _)])
        };
        Self { user: labeled(0, functions(&sizes)), furniture: labeled(1, functions(&[])), _replaced }
    }

    fn places(&self, game: &Game, race: &OriginalRace, sex: Sex, is_entry: bool) -> Scrap<Points> {
        type Places = unsafe extern "win64" fn(Address, Address, i32, bool, bool, Address, *mut Scrap<Points>) -> bool;
        /// The functions that find all ways in and all ways out.
        const WAYS: [Address; 2] = [0x1_4019_b1c0, 0x1_4019_b2d0];
        let mut found = Scrap::empty();
        // SAFETY: the signature of both functions.
        unsafe {
            let find: Places = game.function(WAYS[usize::from(!is_entry)]);
            let (user, furniture) = (self.user.address(), self.furniture.address());
            find(user, race.race.address(), sex as i32, false, false, furniture, &raw mut found);
        }
        found
    }
}

/// The projects with their first graphs.
fn roots(game: &mut Game) -> Vec<(String, String)> {
    let behaviors = game.behaviors();
    let is_list =
        |path: &&str| path.starts_with(r"meshes\animtextdata\animationfiledata\") && !path.ends_with("dirlist.txt");
    let lists = behaviors.files().into_iter().filter(is_list);
    let lists = lists.map(|path| FileList::read("", &behaviors.file(path).unwrap()).unwrap());
    lists
        .filter_map(|list| match &list.owner {
            Owner::Project(name) => Some((name.clone(), list.root_behavior()?.to_owned())),
            Owner::Graph(_) => None,
        })
        .collect()
}

/// Everybody who has animations for furniture: each race with each group of labels that such a set wants.
fn users() -> Vec<User<'static>> {
    let world = world();
    let mut users = Vec::new();
    for race in &world.forms.races {
        let own: Vec<Label> = race.data.keywords.0.iter().map(|label| label.id.0).collect();
        let mut groups: Vec<Vec<Label>> = vec![Vec::new()];
        let sets = world.races.sets_of(race.id).filter(|set| set.role == Role::Furniture);
        let mut has_any = false;
        for set in sets {
            has_any = true;
            if !groups.contains(&set.labels) {
                groups.push(set.labels.clone());
            }
        }
        if !has_any {
            continue;
        }
        for (index, group) in groups.into_iter().enumerate() {
            let labels: Vec<Label> = own.iter().copied().chain(group).collect::<HashSet<_>>().into_iter().collect();
            assert!(labels.len() <= 32, "the game has no room for more");
            let sex = if index % 2 == 0 { Sex::Male } else { Sex::Female };
            users.push(User { id: race.id, race: &race.data, labels, sex });
        }
    }
    users
}

/// Lets both find all ways, and gives the number of points.
fn compare(
    game: &Game,
    (stage, trees): (&Stage, &IdleTrees<FormId, FormId>),
    (scene, files): (&Scene, &impl Files),
    (race, sex, graphs): (&OriginalRace, Sex, &[Graph]),
    (site, labels, seed): (&Site<'_>, &[Label], u32),
) -> usize {
    let mut count = 0;
    for (is_entry, (action, _)) in [true, false].into_iter().zip(ACTIONS) {
        let theirs = scene.places(game, race, sex, is_entry);
        let has = |label: f4_forms::Link<f4_forms::keyword::Keyword>| labels.contains(&label.id.0);
        let ways = |_, marker: &Marker| {
            let found = find(trees, graphs, action, files, |idle| holds(seed, marker.entries, idle));
            found.iter().filter_map(|found| way(stage, found)).collect()
        };
        let ours = if is_entry { site.entries(has, ways, |_| false) } else { site.exits(has, ways, |_| false) };
        check(stage, site, &ours, theirs.items());
        count += ours.iter().map(|place| place.entries.len()).sum::<usize>();
    }
    count
}

#[test]
#[ignore = "needs the game and its files"]
fn ways_into_all_furniture_are_the_same() {
    let mut game = game();
    let mut stage = Stage::new(&mut game);
    let roots = roots(&mut game);
    let paths: HashSet<String> = game.behaviors().files().into_iter().map(str::to_owned).collect();
    let exists = |path: &str| {
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        paths.contains(&format!(r"meshes\{}.hkx", stem.to_ascii_lowercase()))
    };
    let trees = plugins().trees();
    let mut scene = Scene::new(&mut game);
    let seats: Vec<(&Seat, Address)> =
        plugins().seats.iter().map(|seat| (seat, game.load_form(seat.tag, seat.version, &seat.data).address)).collect();
    let random = &mut Random::new(36);
    let (mut points, mut used, mut pairs) = (0, HashSet::new(), 0);
    let users = users();
    let races: HashMap<FormId, OriginalRace> =
        users.iter().map(|user| (user.id, OriginalRace::new(user.id, user.race))).collect();
    let people_at_each = if std::env::var_os("F4_ALL_CLIPS").is_some() { 100 } else { 3 };
    let mut able_users: HashMap<Vec<Label>, Vec<&User>> = HashMap::new();
    for &(seat, form) in &seats {
        let labels: Vec<Label> = seat.record.activator.keywords.0.iter().map(|label| label.id.0).collect();
        // Those who have animations for it come first, and then a few who may not.
        // Much furniture has the same labels.
        let able = able_users
            .entry(labels.clone())
            .or_insert_with(|| users.iter().filter(|user| user.has_sets_for(&labels)).collect::<Vec<_>>());
        let first = random.below(able.len().max(1) as u32) as usize;
        let anybody = &users[random.below(users.len() as u32) as usize];
        let able = able.iter().copied().cycle().skip(first).take(able.len().min(people_at_each));
        for user in able.chain([anybody]) {
            // Half of the time, all conditions that are asked are true.
            let seed = random.below(200).saturating_sub(100);
            stage.set(seed, &user.labels, &labels);
            let mut number = |most: f32| random.between(-most, most).round();
            let (position, heading) = (Vec3::new(number(4000.0), number(4000.0), number(900.0)), number(6.0) / 2.0);
            let user_scale = if pairs % 2 == 0 { 1.0 } else { 1.25 };
            scene.furniture.set(BASE, form);
            scene.furniture.set(HEADING, heading);
            scene.furniture.set(POSITION, position);
            scene.user.set(SCALE, (user_scale * 100.0) as u16);
            let site = Site { furniture: &seat.record, position, heading, user_scale };
            let graphs = user.graphs(&stage, &labels, &roots);
            let files = Known { events: &stage.events, clips: &stage.clips, exists };
            let found = compare(
                &game,
                (&stage, &trees),
                (&scene, &files),
                (&races[&user.id], user.sex, &graphs),
                (&site, &user.labels, seed),
            );
            pairs += 1;
            points += found;
            if found > 0 {
                used.insert(form);
            }
        }
    }
    println!(
        "{} kinds of people, {pairs} times at furniture, {} of {} used, {points} points",
        users.len(),
        used.len(),
        seats.len()
    );
    assert!(used.len() > 1_500 && points > 10_000);
}
