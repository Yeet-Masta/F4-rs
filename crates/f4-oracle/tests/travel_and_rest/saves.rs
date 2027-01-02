//! Places, markers, regions and music of the owner's saves go through the port and come back.

use std::{collections::HashSet, env, fs, path::PathBuf};

use f4_formats::save::Save;
use f4_forms::{FormId, Link};
use f4_gameplay::player::{
    SavedPlayer,
    region::{PlayerMusic, PlayerRegions},
    travel::{
        Finder, SafePlace, Space, Travel,
        markers::{PlayerMarker, TravelMarkers},
    },
};
use f4_save::{ChangedActor, FormNumbers, Part, PartContents, Reader, ReferenceChanges, Writer, actor::OnlyActor};
use f4_world::ReferenceKey;

use crate::{
    plugins::owned,
    scene::{key, number},
};

const PLAYER: FormId = FormId(0x14);

/// Everything is there: what is no world counts as a room, and references have their numbers as keys.
struct Everything {
    worlds: HashSet<FormId>,
}

impl Finder for Everything {
    fn space(&self, id: FormId) -> Option<Space> {
        let space = if self.worlds.contains(&id) { Space::World(Link::new(id)) } else { Space::Room(Link::new(id)) };
        (id.0 != 0).then_some(space)
    }

    fn key(&self, id: FormId) -> Option<ReferenceKey> {
        (id.0 != 0).then(|| key(id.0))
    }

    fn id(&self, key: ReferenceKey) -> Option<FormId> {
        Some(FormId(number(key)))
    }
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<(String, Vec<u8>)> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/saves")), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    files.iter().map(|path| (path.display().to_string(), fs::read(path).unwrap())).collect()
}

/// The player of a save, with the bytes that they were read from.
fn player(save: &Save<'_>, numbers: &FormNumbers) -> (SavedPlayer, Vec<u8>) {
    let is_player = |form: &[u8; 3], layout| Reader::new(form, numbers, layout).form().unwrap() == PLAYER;
    let form = save.changed_forms.iter().find(|form| is_player(&form.form, form.layout)).expect("a player");
    let contents = form.unpack().unwrap();
    let reader = Reader::new(&contents, numbers, form.layout);
    let actor = ChangedActor::read(PLAYER, ReferenceChanges::from_bits_retain(form.changes), reader).unwrap();
    let Some(OnlyActor::Thinking { unread, .. }) = actor.actor else { panic!("the player always thinks") };
    // Where the part of the player begins behind what others think is not known. Only one place fits.
    let fitting = (0..unread.len()).rev().find_map(|start| {
        let mut reader = Reader::new(&unread[start..], numbers, form.layout);
        let player = SavedPlayer::read(&mut reader).ok()?;
        reader.finish().ok()?;
        ((60.0..180.0).contains(&player.eye_height) && player.sex < 2).then_some((player, unread[start..].to_vec()))
    });
    fitting.expect("the part of the player")
}

#[test]
#[ignore = "needs the owner's saves and plugins in private/"]
fn places_of_saves_come_back() {
    let finder = Everything { worlds: owned().forms.worlds.iter().map(|world| world.id).collect() };
    let saves = saves();
    assert!(!saves.is_empty());
    let (mut markers, mut with_region, mut with_music) = (0, 0, 0);
    for (name, data) in saves {
        let save = Save::read(&data).unwrap();
        let mut numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        let (mut saved, bytes) = player(&save, &numbers);

        let travel = Travel::load(&saved, &finder);
        let safe = SafePlace::load(&saved);
        let marker = PlayerMarker::load(&saved, &finder);
        let shown = TravelMarkers::load(&saved, &finder);
        let mut regions = PlayerRegions::default();
        regions.load((saved.weather_region.0 != 0).then(|| Link::new(saved.weather_region)));
        let weather = (saved.region_weather.0 != 0).then(|| Link::new(saved.region_weather));
        assert!(shown.world().is_some_and(|world| finder.worlds.contains(&world.id)), "{name}: a world");
        assert!(safe.on_mesh.is_finite() && safe.on_mesh.length() > 1.0, "{name}: {}", safe.on_mesh);
        markers += u32::from(marker.place().is_some());
        with_region += u32::from(regions.around.weather.is_some());

        // Nothing of it stays, so that all has to come from the port.
        let fresh = SavedPlayer::default();
        (saved.marker, saved.marker_space) = (fresh.marker, fresh.marker_space);
        (saved.last_world, saved.last_world_position) = (fresh.last_world, fresh.last_world_position);
        (saved.last_walkable_place, saved.last_mount) = (fresh.last_walkable_place, fresh.last_mount);
        (saved.weather_region, saved.region_weather) = (fresh.weather_region, fresh.region_weather);
        saved.flight = None;
        travel.save(&mut saved, &finder);
        safe.save(&mut saved);
        marker.save(&mut saved);
        shown.save(&mut saved);
        let (region, of_region) = regions.saved(|_| weather);
        saved.weather_region = region.map_or(FormId(0), |region| region.id);
        saved.region_weather = of_region.map_or(FormId(0), |weather| weather.id);
        let mut writer = Writer::new(&mut numbers);
        saved.write(&mut writer);
        assert!(writer.finish() == bytes, "{name}");

        let part = [&save.first, &save.second, &save.third]
            .into_iter()
            .flatten()
            .find(|part| Part::from_number(part.number) == Some(Part::Audio))
            .expect("what sounds");
        let reader = Reader::new(part.contents, &numbers, save.layout);
        let PartContents::Audio(audio) = PartContents::read(Part::Audio, reader).unwrap() else { unreachable!() };
        let music = (audio.cell_music.0 != 0).then(|| Link::new(audio.cell_music));
        let mut ours = PlayerMusic::default();
        ours.load(music);
        with_music += u32::from(ours.of_cell().is_some());
        assert_eq!(ours.of_cell().map_or(FormId(0), |music| music.id), audio.cell_music);
    }
    println!("{markers} markers, {with_region} regions with weather, {with_music} times music");
}
