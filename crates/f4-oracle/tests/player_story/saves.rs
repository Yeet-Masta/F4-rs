//! What saves say about the player, against real saves and the game's own functions that read and write it.

use std::{collections::BTreeMap, env, fs, path::PathBuf};

use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::FormId;
use f4_gameplay::player::{
    SavedPlayer,
    saved::{
        Action, Bounty, Destination, DialogueView, FactionFriends, FirstPersonView, FreeView, HeldItem, JournalEntry,
        JournalObjective, LoadedWeapon, LockedTerminal, MountedView, ResistedCrime, SaidLine, Theft, ThirdPersonView,
        Velocity, Views,
    },
};
use f4_save::{
    ChangedActor, FormNumbers, LongList, Reader, ReferenceChanges, Text, Writer, actor::OnlyActor, base_actor::Tint,
};

use crate::original::Original;

/// The player.
const PLAYER: FormId = FormId(0x14);

/// What a save has of the player behind everything that is known of every actor, and the list of its forms.
struct Behind {
    name: String,
    layout: u8,
    numbers: FormNumbers,
    bytes: Vec<u8>,
}

/// The player in each save of `private/saves`, or of the folder that `F4_SAVES` names. Tests only read them.
fn players() -> Vec<Behind> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/saves")), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files
        .iter()
        .map(|path| {
            let data = fs::read(path).unwrap();
            let save = Save::read(&data).unwrap();
            let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
            let is_player = |form: &[u8; 3], layout| Reader::new(form, &numbers, layout).form().unwrap() == PLAYER;
            let form = save.changed_forms.iter().find(|form| is_player(&form.form, form.layout)).expect("a player");
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let actor = ChangedActor::read(PLAYER, ReferenceChanges::from_bits_retain(form.changes), reader).unwrap();
            let Some(OnlyActor::Thinking { unread, .. }) = actor.actor else { panic!("the player always thinks") };
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            Behind { name, layout: form.layout, bytes: unread, numbers }
        })
        .collect()
}

/// Reads the player from `start` on, if that leaves nothing and gives the same bytes again.
fn read_from(behind: &Behind, start: usize) -> Option<SavedPlayer> {
    let mut reader = Reader::new(&behind.bytes[start..], &behind.numbers, behind.layout);
    let player = SavedPlayer::read(&mut reader).ok()?;
    reader.finish().ok()?;
    let mut numbers = behind.numbers.clone();
    let mut writer = Writer::new(&mut numbers);
    player.write(&mut writer);
    (writer.finish() == behind.bytes[start..]).then_some(player)
}

/// The player in a save, and where they begin in [`Behind::bytes`].
///
/// What actors think stands in front of it, and nobody can read that yet. So every place is tried. Only one may fit.
fn only_player(behind: &Behind) -> (usize, SavedPlayer) {
    let mut found: Vec<_> =
        (0..behind.bytes.len()).filter_map(|start| Some((start, read_from(behind, start)?))).collect();
    let places: Vec<_> = found.iter().map(|(start, _)| start).collect();
    assert_eq!(found.len(), 1, "{}: the player can begin at {places:?}", behind.name);
    found.remove(0)
}

#[test]
#[ignore = "needs saves of the game"]
fn players_are_read_and_written_again() {
    for behind in players() {
        let (start, player) = only_player(&behind);
        println!("{}: {} of {} bytes", behind.name, behind.bytes.len() - start, behind.bytes.len());
        // What nobody would believe if a field had changed places.
        assert!((60.0..180.0).contains(&player.eye_height), "{}", player.eye_height);
        assert!((1..1_000_000_000).contains(&player.play_time), "{}", player.play_time);
        assert!(player.race != FormId(0) && player.sex < 2);
        assert!((20.0..=160.0).contains(&player.views.field_of_view), "{}", player.views.field_of_view);
        assert!(player.views.current < 13);
        assert!(player.tints.0.iter().all(|tint| (0.0..=1.0).contains(&tint.strength)));
        assert!(player.critical_charge >= 0.0 && player.radio_frequency < 200.0);
    }
}

/// Numbers of forms are their places here, so that the game needs no list.
fn plain_numbers() -> FormNumbers {
    FormNumbers::new((1..=0x3000).map(FormId).collect())
}

fn write(player: &SavedPlayer, numbers: &mut FormNumbers) -> Vec<u8> {
    let mut writer = Writer::new(numbers);
    player.write(&mut writer);
    writer.finish()
}

#[test]
#[ignore = "needs the game's executable"]
fn a_new_player_is_the_same() {
    let bytes = Original::new().save();
    let numbers = plain_numbers();
    let mut reader = Reader::new(&bytes, &numbers, crate::original::LAYOUT);
    let original = SavedPlayer::read(&mut reader).unwrap();
    reader.finish().unwrap();
    // The clock of the test process stands at 0, which the seed comes from.
    let (ours, original) = (format!("{:#?}", SavedPlayer::default()), format!("{original:#?}"));
    let differences: Vec<_> = ours.lines().zip(original.lines()).filter(|(ours, original)| ours != original).collect();
    assert!(ours == original, "{differences:#?}");
}

/// Made-up players. Only what the game can hold is made up: what it keeps in tables has different keys, and numbers that
/// stand for something are some that exist.
struct Maker(Random);

impl Maker {
    fn flag(&mut self) -> bool {
        self.0.below(2) == 1
    }

    fn whole(&mut self) -> u32 {
        // Now and then any number, otherwise a small one.
        if self.0.below(8) == 0 { self.0.number() } else { self.0.below(100) }
    }

    fn signed(&mut self) -> i32 {
        self.whole().cast_signed()
    }

    fn float(&mut self) -> f32 {
        if self.0.below(4) == 0 { 0.0 } else { self.0.between(-5_000.0, 5_000.0) }
    }

    fn place(&mut self) -> [f32; 3] {
        [(); 3].map(|()| self.float())
    }

    /// Any form, or none.
    fn form(&mut self) -> FormId {
        if self.0.below(4) == 0 { FormId(0) } else { self.some_form() }
    }

    fn some_form(&mut self) -> FormId {
        FormId(1 + self.0.below(0x3000))
    }

    fn list<T>(&mut self, make: impl Fn(&mut Self) -> T) -> Vec<T> {
        let count = self.0.below(4);
        (0..count).map(|_| make(self)).collect()
    }

    /// A list with different forms, sorted by them.
    fn table<T>(&mut self, make: impl Fn(&mut Self, FormId) -> T) -> Vec<T> {
        let forms: BTreeMap<_, _> = (0..self.0.below(6)).map(|_| (self.some_form(), ())).collect();
        forms.into_keys().map(|form| make(self, form)).collect()
    }

    fn said(&mut self, line: FormId) -> SaidLine {
        SaidLine { line, date: self.whole(), hour: self.float() }
    }

    /// What the player did. Each kind is only there once, as only its last time counts.
    fn actions(&mut self) -> Vec<Action> {
        let mut kinds: Vec<_> = (1..15).collect();
        let count = self.0.below(5);
        (0..count)
            .map(|_| {
                let kind = kinds.swap_remove(self.0.below(kinds.len() as u32) as usize);
                Action { kind, seconds: self.float(), target: self.form() }
            })
            .collect()
    }

    fn behind(&mut self) -> ThirdPersonView {
        ThirdPersonView {
            shoulder: self.place(),
            zoom: self.float(),
            turn: [self.float(), self.float()],
            turns_freely: self.flag(),
            zoom_before: self.float(),
            followed_bone: Text(["Pelvis", "Camera Control", "Head"][self.0.below(3) as usize].as_bytes().into()),
            used_screen_space: self.flag(),
        }
    }

    fn views(&mut self) -> Views {
        /// Those that the game leaves while it saves, or that need more of it than is there: a pause, flying around,
        /// and the one of a menu.
        const LEFT: [u32; 3] = [1, 3, 6];
        let current = self.0.below(13);
        let current = if LEFT.contains(&current) { 0 } else { current };
        Views {
            allows_vanity: self.flag(),
            can_turn_freely: self.flag(),
            field_of_view: self.float(),
            field_of_view_of_hands: self.float(),
            ignored: self.form(),
            ignored_furniture: self.whole(),
            first_person: FirstPersonView {
                sitting_turn: self.float(),
                sitting_pitch: self.float(),
                pitch_offset_share: self.float(),
                last_pitch_offset_share: self.float(),
                is_led: self.flag(),
                is_pitch_led: self.flag(),
                offsets_pitch: self.flag(),
            },
            third_person: self.behind(),
            free: FreeView {
                position: self.place(),
                rotation: [self.float(), self.float()],
                rise: [self.float(), self.float()],
                vertical_direction: self.whole() as u16,
                is_fast: self.flag(),
                keeps_height: self.flag(),
            },
            furniture: self.behind(),
            mounted: MountedView {
                behind: self.behind(),
                is_at_limit: self.flag(),
                mount: self.form(),
                heading: self.float(),
            },
            bleeding_out: self.behind(),
            animated: self.behind(),
            dialogue: DialogueView { behind: self.behind(), input_layer: self.whole() },
            current,
            returns_to: LongList(self.list(|maker| maker.0.below(13))),
            leveling_seconds: self.float(),
            leveling_from: self.float(),
            is_leveling: self.flag(),
        }
    }

    fn held(&mut self) -> HeldItem {
        HeldItem {
            base: self.form(),
            // Only things with data of their own have one, which the game finds in the inventory.
            stack: u32::MAX,
            slot: self.form(),
            equip_index: self.0.below(3),
            weapon: self.flag().then(|| LoadedWeapon { ammo: self.form(), shots: self.whole(), state: self.signed() }),
        }
    }

    #[expect(clippy::too_many_lines, reason = "one line for each field")]
    fn player(&mut self) -> SavedPlayer {
        let chosen_race = self.some_form();
        SavedPlayer {
            shows_body: self.flag(),
            rest_seconds: self.whole(),
            is_in_sneak_range: self.flag(),
            is_greeted: self.flag(),
            greeting_seconds: self.float(),
            hours_to_sleep: self.signed(),
            is_murderer: self.whole() as u8,
            stolen_goods_sold: self.signed(),
            was_attacked: self.flag(),
            sitting_turn: self.float(),
            marker: self.place(),
            eye_height: self.float(),
            trainings: self.whole(),
            is_resting: self.flag(),
            creation: self.whole() as u8,
            play_time: u64::from(self.whole()) << 7 | u64::from(self.whole()) << 33,
            is_chased: self.flag(),
            hold_kind: self.signed(),
            held_weight: self.float(),
            held_distance: self.float(),
            shows_quest_items: self.flag(),
            seed: self.whole(),
            combat_seconds: self.float(),
            yield_seconds: self.float(),
            stealing_warnings: self.signed(),
            stealing_warning_seconds: self.float(),
            pickpocket_warnings: self.signed(),
            pickpocket_warning_seconds: self.float(),
            told_to_leave: self.float(),
            is_speaking: self.flag(),
            is_detected_by_enemy: self.flag(),
            vampire_detection: self.signed(),
            crimes: [(); 7].map(|()| self.signed()),
            last_walkable_place: self.place(),
            velocity: self.place(),
            velocity_time: self.float(),
            velocities: self.list(|maker| Velocity { velocity: maker.place(), time: maker.float() }),
            flight: self.flag().then(|| Destination {
                world: self.form(),
                position: self.place(),
                rotation: self.place(),
                furniture: self.form(),
                marker: self.form(),
                resets_weather: self.flag(),
                allows_saving: self.flag(),
                hides_loading: self.flag(),
                blends_sky: self.flag(),
            }),
            first_class: self.form(),
            marker_space: self.form(),
            // Without a region there is no weather of one.
            weather_region: self.some_form(),
            region_weather: self.some_form(),
            nearest_talk: self.form(),
            running_talk: self.form(),
            held: self.form(),
            aimed_at: self.form(),
            actions: self.actions(),
            journal: self.list(|maker| JournalEntry {
                quest: maker.some_form(),
                stage: maker.whole() as u16,
                number: maker.whole() as u8,
            }),
            objectives: self.list(|maker| JournalObjective {
                quest: maker.some_form(),
                objective: maker.0.below(0x1_0000),
                instance: maker.whole(),
                state: maker.0.below(6),
            }),
            combat_group: self.0.below(5),
            shaking: self.float(),
            shaking_seconds: self.float(),
            views: self.views(),
            bounties: self.table(|maker, faction| Bounty {
                faction,
                peaceful: maker.float(),
                violent: maker.float(),
                peaceful_infamy: maker.float(),
                violent_infamy: maker.float(),
            }),
            commanded: self.form(),
            telekinesis_distance: self.float(),
            thefts: self.table(|maker, faction| Theft { faction, unseen: maker.signed(), seen: maker.signed() }),
            tried_to_yield: self.flag(),
            resisted_crime: ResistedCrime(self.flag().then(|| (self.0.below(7) as u8, self.whole() as u16))),
            last_world: self.form(),
            last_world_position: self.place(),
            flight_center: self.place(),
            command_seconds: self.float(),
            last_mount: self.form(),
            wait_marker: self.form(),
            lit: self.form(),
            former_race: self.form(),
            chosen_race,
            race: self.form(),
            sex: self.0.below(2),
            tints: LongList(self.list(|maker| Tint {
                number: maker.whole() as u16,
                color: maker.whole().to_le_bytes(),
                strength: maker.float(),
            })),
            complexion: self.form(),
            jail_days: self.signed(),
            jailer: self.form(),
            friends: self
                .table(|maker, faction| FactionFriends { faction, counts: [(); 4].map(|()| maker.whole() as u16) }),
            is_escaping: self.flag(),
            crimes_are_reported: self.flag(),
            hides_hands: self.flag(),
            is_led_to: self.flag(),
            is_led_from: self.flag(),
            is_led_by_package: self.flag(),
            magic_crosshairs: self.list(Self::whole),
            last_held: self.list(Self::held),
            perk_points: self.whole() as u8,
            resting_lines: self.table(Self::said),
            power_attack_seconds: self.float(),
            knows_health: self.flag(),
            knows_magic: self.flag(),
            knows_stamina: self.flag(),
            finds_aim: self.flag(),
            reloads_by_itself: self.flag(),
            uses_scope: self.flag(),
            critical_charge: self.float(),
            critical_hits: self.whole(),
            most_critical_hits: self.whole(),
            rumors: LongList(self.list(Self::form)),
            tried_line: self.form(),
            is_rewarded_for_speech: self.flag(),
            arms_return_seconds: self.float(),
            arms_return: self.flag(),
            command_target: self.form(),
            radio_is_on: self.flag(),
            radio_frequency: self.float(),
            light_is_on: self.flag(),
            dialogue_camera_scene: self.form(),
            leaves_workbench: self.form(),
            left_workbench: self.form(),
            held_activation: self.form(),
            hello: self.form(),
            // Lists of things are compared where those of references are.
            ammo: LongList::default(),
            companions_are_silent: self.flag(),
            shot_seconds: self.float(),
            is_chatted: self.flag(),
            resting_persuasions: self.table(Self::said),
            locked_terminals: LongList(
                self.list(|maker| LockedTerminal { terminal: maker.some_form(), until: maker.float() }),
            ),
            last_power_armor: self.form(),
            last_thrown: self.form(),
            is_on_elevator: self.flag(),
            command_is_answered: self.flag(),
            queued_view: self.0.below(3) as i8,
            creation_hud: self.whole(),
            is_in_memory: self.flag(),
            was_modded: self.flag(),
        }
    }
}

/// Puts the tables into the order of their forms. The game has them in that of a hash table.
fn sort_tables(player: &mut SavedPlayer) {
    player.bounties.sort_by_key(|bounty| bounty.faction);
    player.thefts.sort_by_key(|theft| theft.faction);
    player.friends.sort_by_key(|friends| friends.faction);
    player.resting_lines.sort_by_key(|said| said.line);
    player.resting_persuasions.sort_by_key(|said| said.line);
}

/// What stands for a form in the bytes of a save.
fn place_of(form: FormId, numbers: &mut FormNumbers) -> u32 {
    let mut writer = Writer::new(numbers);
    writer.form(form);
    writer.finish().iter().fold(0, |place, &byte| place << 8 | u32::from(byte))
}

/// Lets the game load a player, and compares what it saves then.
fn compare(original: &mut Original, player: SavedPlayer) {
    let mut numbers = plain_numbers();
    let bytes = write(&player, &mut numbers);
    let races = [player.former_race, player.race].map(|race| place_of(race, &mut numbers));
    assert_eq!(original.load(&bytes, &player, races), bytes.len(), "{player:#?}");
    let space = place_of(player.marker_space, &mut numbers);
    assert_eq!(original.marker(), if space == 0 { ([0.0; 3], 0) } else { (player.marker, space) });

    let theirs = original.save();
    let mut reader = Reader::new(&theirs, &numbers, crate::original::LAYOUT);
    let mut theirs = SavedPlayer::read(&mut reader).unwrap();
    reader.finish().unwrap();
    sort_tables(&mut theirs);
    // The marker is a thing in the world, and paint needs a race with colors. Neither is there.
    let ours = SavedPlayer { marker: [0.0; 3], marker_space: FormId(0), tints: LongList::default(), ..player };
    let (ours, theirs) = (format!("{ours:#?}"), format!("{theirs:#?}"));
    let differences: Vec<_> = ours.lines().zip(theirs.lines()).filter(|(ours, theirs)| ours != theirs).collect();
    assert!(ours == theirs, "{differences:#?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_players_are_loaded_and_saved_the_same() {
    let mut maker = Maker(Random::new(59));
    for _ in 0..400 {
        compare(&mut Original::new(), maker.player());
    }
}

#[test]
#[ignore = "needs the game's executable and saves"]
fn the_game_loads_and_saves_real_players_the_same() {
    for behind in players() {
        let (_, mut player) = only_player(&behind);
        println!("{}: {} objectives, {} lines", behind.name, player.objectives.len(), player.resting_lines.len());
        sort_tables(&mut player);
        compare(&mut Original::new(), player);
    }
}
