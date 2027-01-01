# 2-map-rest: a map of everything else

Nothing was ported, and there is no new dependency. This covers every ledger with open rows that no other map has: 51 ledgers with 36,621 open rows, 17,553 of them outside of the Flash player. They are in 45 slices, and 7,942 rows are closed by rules that look at the machine code. `game-ai` and `shared-ai` are in `2-ai-map.md`.

What matters most for the plan:

- **Of 17,553 rows, about 7,100 are different functions with work to do, and half of these are in the hands of a task already.** What nobody has, or only in part, are 23 slices: walking, obstacles, magic at work, weather, which sound plays, radio, water, limbs, and saving as the player sees it.
- **The earlier rule for "nothing refers to it" can be made sharper, in all ledgers.** It took every four bytes for a possible address, so chance kept functions alive, above all numbers that say how to unwind the stack. Reading instructions instead finds 20,361 rows that were `todo` in all ledgers and that the program cannot reach. 4,668 of them are here and closed. The others belong to the other maps; `tools/reading/map/` in the private repository finds them in 12 seconds.
- **No stage of ours has the settlements yet**, and **a paused frame has another order in the original** than ours. See section 5.
- **Six slices can start now**, and 17 follow when one of them or a task that runs is done.


## 1. Groups

Columns: **open** rows before this task; **marked** by it; **made** are left, but still come from the compiler, containers or start-up code, and need only a look; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once; **KB** is the machine code of these. Open = marked + made + small + the rows behind "real".

| Group | Slices | Open | Marked | Made | Small | Real | KB | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---:|---|---|
| Ways | 1, 2, 3, 25, 27, 26 | 2,695 | 1,217 | 318 | 109 | 1,041 | 432 | `bspathfinding`; `shared-tesforms`; `bshavok`; Walking; `shared-formcomponents` | `game-ai`; Walking; `shared-ai`; `shared-tesforms`; `bspathfinding` |
| Walking | 16, 22, 23, 24 | 1,936 | 744 | 152 | 291 | 749 | 186 | Ways; `gamebryo-corelibs`; `bsmain`; `bshavok`; `shared-animation` | `game-ai`; Ways; `shared-ai`; The frame; `shared-tesforms` |
| The frame | 39, 5, 40 | 1,214 | 480 | 166 | 99 | 469 | 125 | `game-ai`; `bsshader`; `shared-tesforms`; The world is loaded; `shared-misc` | `game-ai`; `game-interface`; `shared-tesforms`; Magic; `shared-misc` |
| The world is loaded | 4, 31, 32, 33 | 1,144 | 498 | 123 | 64 | 459 | 157 | `shared-tesforms`; `shared-misc`; `bsmain`; `shared-formcomponents`; `game-ai` | `shared-tesforms`; `game-ai`; The frame; `game-interface`; `game-script` |
| Magic | 6, 28, 29, 30 | 1,811 | 519 | 267 | 317 | 706 | 161 | `game-ai`; `shared-tesforms`; `game-savegame`; `shared-magic`; `shared-formcomponents` | `game-ai`; `shared-tesforms`; `game-script`; Things and events; `shared-magic` |
| Saves | 7, 21 | 616 | 244 | 58 | 39 | 275 | 96 | `game-savegame`; `shared-tesforms`; `game-ai`; The world is loaded; The frame | `game-interface`; `game-ai`; `shared-tesforms`; Magic; Things and events |
| Sound | 8, 34, 35 | 1,820 | 454 | 522 | 167 | 677 | 188 | `shared-tesforms`; `bsmenu`; `game-savegame`; `bsaudio`; Ways | `game-ai`; `shared-tesforms`; `game-interface`; Magic; What one sees |
| What one sees | 17, 36, 20, 10, 11, 9 | 1,787 | 723 | 161 | 117 | 764 | 351 | `shared-tesforms`; `gamebryo-corelibs`; `bshavok`; `bsshader`; `bsgraphics` | `game-ai`; `shared-distantterrain`; `shared-tesforms`; `bsshader`; The world is loaded |
| Things and events | 12, 13, 19 | 2,164 | 647 | 201 | 192 | 1,102 | 241 | `shared-extradata`; `game-savegame`; `shared-tesforms`; `game-ai`; `shared-formcomponents` | `shared-tesforms`; `game-ai`; `game-script`; `game-interface`; `bsscript` |
| People | 37, 38 | 499 | 199 | 67 | 24 | 207 | 64 | `shared-tesforms`; `game-ai`; Things and events; `shared-misc`; `shared-formcomponents` | `game-ai`; `game-interface`; `shared-facegen`; `shared-tesforms`; `game-script` |
| Files | 41, 18 | 1,513 | 456 | 307 | 183 | 567 | 154 | `gamebryo-corelibs`; `bsresource` | `game-interface`; `shared-tesforms`; The frame; `bsmain`; `bsanimation` |
| Machine and services | 14, 44, 45, 15, 42 | 354 | 226 | 20 | 31 | 77 | 17 | `bsgraphics`; Files; Sound; People; `Havok-common` | `game-interface`; The frame; `Havok-animation`; `game-ai`; Flash player |
| Flash player | 43 | 19,068 | 1,535 | 5,070 | 2,374 | 8,281 | 2,542 | - | `game-interface`; `bsmenu`; `Scaleform`; `shared-formcomponents`; What one sees |
| **All** | | 36,621 | 7,942 | 7,432 | 4,007 | 15,374 | 4,714 | | |

Calls are direct ones in the machine code, from functions with work to do. Calls through tables of virtual functions are not seen, nor are containers, strings, memory, and helpers from headers. Names in code marks are ledgers.

What each is for:

- **Ways.** Where one can walk, and the search for a way. The simple search is done (`1-paths`).
- **Walking.** From a path to a speed and a direction in each step. The slices 8, 9 and 12 of the AI build on it.
- **The frame.** What happens when, and how the program starts and ends.
- **The world is loaded.** Cells, questions about the land, making things, and the models for them.
- **Magic.** Spells, potions, perks and what they do and look like.
- **Saves.** The contents of a save, and saving as the player sees it.
- **Sound.** Mixing, and what plays when.
- **What one sees.** Weather, water, blood, land far away, and what is hidden.
- **Things and events.** What a reference carries, time, and events that start quests.
- **People.** The menu for looks, and questions about an actor that have no better place.
- **Files.** Reading of files, archives, threads and JSON.
- **Machine and services.** Keys, network, videos, and libraries of others.
- **Flash player.** Runs the menus. A crate may take its place as a whole.

The open rows by ledger:

| Ledger | Open before | Marked | Left |
|---|---:|---:|---:|
| `Scaleform` | 18,532 | 1,486 | 17,046 |
| `Umbra` | 145 | 6 | 139 |
| `bsaudio` | 951 | 59 | 892 |
| `bscompanion` | 93 | 28 | 65 |
| `bscore` | 43 | 20 | 23 |
| `bsdiag` | 15 | 15 | 0 |
| `bsmovie` | 47 | 7 | 40 |
| `bsmusic` | 37 | 22 | 15 |
| `bspathfinding` | 3,114 | 1,185 | 1,929 |
| `bsplatform` | 1 | 0 | 1 |
| `bsresource` | 541 | 148 | 393 |
| `bssystem` | 591 | 225 | 366 |
| `bssystemmonitor` | 74 | 66 | 8 |
| `bssystemutilities` | 148 | 48 | 100 |
| `crt` | 31 | 31 | 0 |
| `directx` | 48 | 0 | 48 |
| `facegen` | 87 | 12 | 75 |
| `game-audio` | 337 | 181 | 156 |
| `game-magic` | 1,210 | 353 | 857 |
| `game-misc` | 2,130 | 1,007 | 1,123 |
| `game-savegame` | 616 | 244 | 372 |
| `jsoncpp` | 439 | 140 | 299 |
| `lib-BSAnimation` | 2 | 0 | 2 |
| `lib-BSHavok` | 19 | 17 | 2 |
| `lib-BSMain` | 4 | 4 | 0 |
| `lib-BSShader` | 1 | 1 | 0 |
| `lib-MSVCRT` | 2 | 2 | 0 |
| `lib-NiCollision` | 3 | 2 | 1 |
| `lib-NiParticle` | 1 | 0 | 1 |
| `lib-NiSystem` | 5 | 5 | 0 |
| `lib-TheGame` | 28 | 28 | 0 |
| `lib-expat-2.1.0` | 258 | 13 | 245 |
| `lib-libpng-1.5.13` | 246 | 36 | 210 |
| `lib-pcre-8.21` | 32 | 0 | 32 |
| `nvapi` | 36 | 36 | 0 |
| `shared-audio` | 99 | 15 | 84 |
| `shared-camera` | 106 | 22 | 84 |
| `shared-distantterrain` | 494 | 238 | 256 |
| `shared-events` | 238 | 59 | 179 |
| `shared-extradata` | 1,473 | 289 | 1,184 |
| `shared-fileio` | 985 | 408 | 577 |
| `shared-formulas` | 81 | 33 | 48 |
| `shared-los` | 5 | 5 | 0 |
| `shared-magic` | 323 | 66 | 257 |
| `shared-pathfinding` | 1,517 | 776 | 741 |
| `shared-radiant-story` | 177 | 95 | 82 |
| `shared-regions` | 222 | 116 | 106 |
| `shared-sky` | 199 | 55 | 144 |
| `shared-speedtree` | 66 | 42 | 24 |
| `shared-tempeffects` | 519 | 186 | 333 |
| `shared-water` | 250 | 110 | 140 |

### How rows were sorted

A row belongs to the slice of its original file: the file in which its line is, if that is in the folder of its ledger, and otherwise the file that uses it. `Main` and `TES` were cut by what a function is about, by words in its name; their rows are in the appendix. All 36,621 rows are in exactly one slice: `slices.py` in the private repository stops and names them if one is not. Nobody read each function, so expect some in the wrong slice, and let the first one that needs a function take it.


## 2. What is done already

None of this was marked. To close a row, a test has to show it.

**The sky, and waves.** `f4_scene::sky` does the work of the largest functions of `shared-sky`, and the tests in `crates/f4-oracle/tests/sky` call the originals already. Their rows are still `todo`:

| Ours | Its test | Of the original | What ours leaves out |
|---|---|---|---|
| `f4_scene::sky::Sky::{color, ambient, image_space}` | `sky/main.rs::random_skies_are_the_same` | `Sky::UpdateColors` 0x14064ea90 | The blend of two weathers |
| `f4_scene::sky::Sky::fog` | the same | `Sky::UpdateFog` 0x14064f950 | The same |
| `f4_scene::sky::Sky::sun` and the disc and glare in `sky::seen` | the same, and `sky/seen.rs::what_is_seen_is_the_same` | `Sun::Update` 0x14065a8d0 | |
| `sky::seen`: the dome | `sky/seen.rs::what_is_seen_is_the_same` | `Atmosphere::Update` 0x140644bd0 | |
| `sky::seen`: clouds | the same | `Clouds::Update` 0x140645e20 | The blend of two weathers |
| `sky::seen`: stars | the same | `Stars::Update` 0x140658fd0 | |
| Waves of water (`f4_render::water_pass`) | the test in `layers/water.rs` that calls it | `TESWaterNormals::Update` 0x1407dc720 | Not looked at |

Before a row is closed, somebody has to read the whole original once: the test shows that the outputs which we use are the same, not that there are no others.

**Helpers of functions that are ported.** Only functions that the ledger has as `ported` reach these, so ours either does their work or does not need it. The test of the caller covers them as far as it goes that way:

| Ours | Test | Of the original |
|---|---|---|
| `f4_core::wildcard::matches` | `wildcard.rs::matches_the_same` * | WildCard::MakeString 0x141b46bc0 |
| `f4_formats::archive::Archive::open` | `archives.rs::every_file_can_be_unpacked` * | BSResource::Archive2::Manager::RegisterBSA 0x141b7a7b0, BSResource::ArchiveRegisteredEvent::ArchiveRegisteredEvent 0x141b7ce90, BSResource::ArchiveRegisteredEvent::~ArchiveRegisteredEvent 0x141b7cee0, BSResource::MemoryFileLocation::Install 0x141b8d010 |
| `f4_formats::archive::Archive::read` | `archives.rs::every_file_can_be_unpacked` * | BSResource::Archive2::ReaderStream::StandardContext::StandardContext 0x141b74be0, BSResource::Archive2::ReaderStream::StandardContext::BeginMultiplexed 0x141b774d0, BSResource::Archive2::ReaderStream::StandardContext::UpdateInput 0x141b7c8d0, BSResource::Archive2::ReaderStream::CreatePlatformContext 0x141b8ce70, BSResource::Archive2::ReaderStream::PlatformRead 0x141b8ce80 |
| `f4_formats::body::SegmentBones::new` | `small_files.rs::every_list_of_segments_can_be_read` * | Json::Value::get 0x1414963b0 |
| `f4_formats::face::FaceShape::read` | `faces.rs::every_face_can_be_read` * | RunLengthEncode 0x142935730, BSTArray::SetSize 0x1429365b0, BSTArray::SetSize 0x1429366b0 |
| `f4_formats::plugin::Record::data` | `plugins.rs::every_record_can_be_read` * | scrapMalloc 0x140133790, scrapFree 0x1401337f0 |
| `f4_formats::plugin::read` | `plugins.rs::every_record_can_be_read` * | TESFile::ClearMasterLists 0x140132930 |
| `f4_formats::save::read_header` | `saves.rs::the_game_reads_the_same_header_and_plugins` | BGSSaveLoadFileEntry::SetSaveTime 0x140cdacb0, BGSSaveLoadFileEntry::SetLocation 0x140ce9980, BGSSaveLoadFileEntry::SetPlayTime 0x140ce99e0, BGSSaveLoadFileEntry::SetPlayerName 0x140ce9a60, BGSSaveLoadFileEntry::SetRaceName 0x140ce9ac0 |
| `f4_formats::save::read_parts` | `saves.rs::the_game_reads_the_same_contents` | BGSSaveLoadGlobalData::LoadGlobalData 0x140ce4c90, LoadStorageWrapper::LoadStorageWrapper 0x140d0a620 |
| `f4_forms::cell::Cell` | `record_values/cells.rs::cells_mean_the_same` * | ExtraRegionList::ExtraRegionList 0x14007f200, ExtraCellMusicType::ExtraCellMusicType 0x14007f260, ExtraCellAcousticSpace::ExtraCellAcousticSpace 0x14007f2b0, ExtraCellSkyRegion::ExtraCellSkyRegion 0x14007f300, ExtraCellImageSpace::ExtraCellImageSpace 0x14007f350, ExtraCellWaterType::ExtraCellWaterType 0x14007f3a0, ExtraCellGodRays::ExtraCellGodRays 0x14007f4c0, ExtraDataList::Load 0x1400828f0, ExtraLockList::ExtraLockList 0x1400b85d0, ExtraRank::ExtraRank 0x1400b8670, ExtraLocation::ExtraLocation 0x1400b8ab0 |
| `f4_forms::cell::Ownership` | `record_values/cells.rs::cells_mean_the_same` * | ExtraOwnership::SetOwnerFormID 0x1400b8580 |
| `f4_forms::load_order::LoadOrder::new` | `load_order.rs::masters_come_first_as_in_the_game` * | TES::InitVars 0x1400f52e0, TESDataHandler::GenerateDefaultObjects 0x14010f010, TESDataHandler::ForEachCompiledFileInLoadOrder 0x140120c80, TESFile::MastersChanged 0x140130230 |
| `f4_forms::load_order::LoadOrder::new` | `load_order.rs::the_order_matches` | BSGameDataSystemUtility::GetCCFileCount 0x14292ba90, BSGameDataSystemUtility::GetCCFile 0x14292bb30 |
| `f4_forms::load_order::put_parents_first` | `load_order.rs::masters_come_first_as_in_the_game` * | TESFile::GetIndexCount 0x14012f9f0 |
| `f4_forms::magic::Ingestible` | `record_values/magic.rs::magic_means_the_same` * | TESFile::GetChunkFormID 0x14006a690 |
| `f4_forms::magic::Magic` | `record_values/magic.rs::magic_means_the_same` * | EffectItem::EffectItem 0x14006cce0 |
| `f4_forms::magic::MagicEffect` | `record_values/effects.rs::effects_mean_the_same` * | TESFile::GetChunkDataStructArrayStream 0x140070bd0 |
| `f4_forms::navigation::MeshInfo` | `record_values/navigation.rs::navigation_maps_mean_the_same` * | BSCompressedNavmeshBounds::BSCompressedNavmeshBounds 0x142510e30, BSCompressedNavmeshBounds::CopyTo 0x1425113c0 |
| `f4_forms::navigation::Navigation` | `record_values/navigation.rs::navigation_maps_mean_the_same` * | BSTScatterTableBase::ForEachImpl 0x14074ae20, NavMeshInfoMap::OnNavmeshDeleted 0x14074fa40 |
| `f4_forms::navigation::NavigationMap` | `record_values/navigation.rs::navigation_maps_mean_the_same` * | PrecomputedNavmeshInfoPathMap::PrecomputedNavmeshInfoPathMap 0x140754f70, BSNavmeshInfoMap::BSNavmeshInfoMap 0x142514040 |
| `f4_forms::placed::CurrentVelocity` | `record_values/placed.rs::placed_things_mean_the_same` * | ExtraWaterCurrentZoneData::ExtraWaterCurrentZoneData 0x1400aa320 |
| `f4_forms::placed::EnableParent` | `record_values/placed.rs::placed_things_mean_the_same` * | ExtraEnableStateParent::ExtraEnableStateParent 0x1400b9b70 |
| `f4_forms::placed::MapMarker` | `record_values/placed.rs::placed_things_mean_the_same` * | ExtraMapMarker::ExtraMapMarker 0x1400b8240 |
| `f4_forms::placed::Patrol` | `record_values/placed.rs::placed_things_mean_the_same` * | ExtraPatrolRefData::Clear 0x1400bdcb0 |
| `f4_forms::placed::Placed` | `record_values/placed.rs::placed_things_mean_the_same` * | AddUnique 0x1400a3ae0, ExtraOcclusionPlaneRefData::Clear 0x1400b21e0, ExtraRoomRefData::Clear 0x1400b2340, ExtraCount::ExtraCount 0x1400b86b0, ExtraHealth::ExtraHealth 0x1400b87e0, ExtraLeveledItemBase::ExtraLeveledItemBase 0x1400b9e40, ExtraSpawnContainer::ExtraSpawnContainer 0x1400bc610, ExtraAcousticParent::ExtraAcousticParent 0x1400bc670, ExtraEmittanceSource::ExtraEmittanceSource 0x1400bc6d0, ExtraMultiBoundData::ExtraMultiBoundData 0x1400bc740, ExtraMultiBoundRef::ExtraMultiBoundRef 0x1400bc800, ExtraIgnoredBySandbox::ExtraIgnoredBySandbox 0x1400bea90 |
| `f4_forms::placed::Radio` | `record_values/placed.rs::placed_things_mean_the_same` * | RADIO_DATA::Copy 0x1400bda30 |
| `f4_forms::placed::Teleport` | `record_values/placed.rs::placed_things_mean_the_same` * | ExtraTeleport::ExtraTeleport 0x1400b8140 |
| `f4_forms::region::Region` | `record_values/regions.rs::regions_mean_the_same` * | TESRegionDataGrass::TESRegionDataGrass 0x14028c5a0, TESRegionDataList::TESRegionDataList 0x14028d4e0, TESRegionDataList::Clear 0x14028d8c0, TESRegionDataMap::TESRegionDataMap 0x14028e650, TESRegionDataSound::TESRegionDataSound 0x14028f7d0, TESFile::GetChunkDataStructArrayStream 0x140290180, TESRegionDataWeather::TESRegionDataWeather 0x140290900, TESRegionPoint::TESRegionPoint 0x1402967b0, TESRegionPointList::TESRegionPointList 0x140297000, TESRegionPointList::~TESRegionPointList 0x140297040 |
| `f4_forms::story::StoryNode` | `record_values/story.rs::story_nodes_and_idles_mean_the_same` * | BGSStoryManagerBranchNode::RemoveChild 0x1407f12a0 |
| `f4_navigation::line::Search::line` | `paths.rs::ways_are_the_same` | TrianglePathWaterAndLedgeSplitter::~TrianglePathWaterAndLedgeSplitter 0x142494390, WaterPathRayValidator::WaterPathRayValidator 0x142557c10, GroundPathPathingNodeGenerator::GroundPathPathingNodeGenerator 0x142558150, WaterPathPathingNodeGenerator::WaterPathPathingNodeGenerator 0x1425583f0 |
| `f4_navigation::line::corners::Corners::find` | `paths.rs::ways_are_the_same` | BSPathSmootherPOVSearch::ClearPOVList 0x1424ccfe0 |
| `f4_navigation::line::corners::Corners::new` | `paths.rs::ways_are_the_same` | AStarSearch::AStarSearch 0x1424d3030 |
| `f4_navigation::line::corners::sides` | `paths.rs::ways_are_the_same` | BSNavmesh::GetEdge 0x1424aed10 |
| `f4_navigation::line::points::Search::points_of_leg` | `paths.rs::ways_are_the_same` | BSTArray::Insert 0x14255aa30 |
| `f4_navigation::line::room::open_edges` | `paths.rs::ways_are_the_same` | BSTArray::Insert 0x1407751b0, BSTArray::Insert 0x142498990 |
| `f4_navigation::line::split::Search::cut` | `paths.rs::ways_are_the_same` | MovementMessageJump::MovementMessageJump 0x142538a50 |
| `f4_navigation::locate::around` | `paths.rs::ways_are_the_same` | BSNavmeshGrid::GetTriangleDataForAABB 0x14250c520, HeapSort 0x14250da50 |
| `f4_navigation::meshes::Meshes::other_side` | `paths.rs::ways_are_the_same` | BSNavmesh::ResolvePortal 0x1424b8780 |
| `f4_navigation::open::Open::way_to` | `paths.rs::ways_are_the_same` | Reverse 0x140782860, Reverse 0x1407828c0 |
| `f4_platform::files::Files::add_all` | `files.rs::every_archived_file_is_found` * | BSResource::RegisterArchive2 0x141b7d970, BSResource::RegisterArchive2List 0x141b7da00 |
| `f4_platform::files::Files::add_archive` | `files.rs::every_archived_file_is_found` * | BSTSmallIndexScatterTable::BaseInsert 0x141b772f0, BSTSmallIndexScatterTable::Resize 0x141b7b740 |
| `f4_platform::files::Files::add_plugin` | `files.rs::every_archived_file_is_found` * | BSResource::RegisterArchive 0x141b7d900 |
| `f4_render::light::sun_shadows::SunPart::new` | `lights/sun.rs::shadows_of_the_sun_are_the_same` * | NiAVObject::GetWorldTransform 0x140043870, BSShaderManager::GetShadowSceneNode 0x140109f40, NiCamera::GetViewFrustum 0x14010a010, NiCullingProcess::SetUseCustomCullPlanes 0x14064b930 |
| `f4_save::buffer::Reader::version` | `crates/f4-save/src/reference.rs::broken_data_is_an_error` | BGSSaveLoadGame::GetCurrentMinorVersion 0x140cde480 |
| `f4_save::plugins::SavedPlugins::convert_all` | `crates/f4-save/src/plugins.rs::forms_that_are_gone_keep_their_places` | BGSSaveLoadFormIDMap::Clear 0x140cdafe0 |
| `f4_scene::distant::Distant::look_at` | `distant.rs::ways_through_the_commonwealth_show_the_same_blocks` | BGSTerrainNode::UpdateWaterVisibility 0x1407c6370 |
| `f4_scene::distant::Distant::update` | `distant.rs::ways_through_the_commonwealth_show_the_same_blocks` | TES::GetLoadedAreaRect 0x1400f7450, BGSDistantTreeBlock::AllocateStaticData 0x1407b0cf0, BGSTerrainChunk::AllocateStaticData 0x1407b9cd0 |
| `f4_scene::distant::changes::Layer::end` | `distant.rs::ways_through_the_commonwealth_show_the_same_blocks` | BGSDistantObjectBlock::UpdateLODFade 0x1407a7f20 |
| `f4_scene::distant::changes::Layer::leave` | `distant.rs::ways_through_the_commonwealth_show_the_same_blocks` | BSResource::RHandleType::operator= 0x1407b4020 |
| `f4_scene::distant::changes::Layer::make` | `distant.rs::ways_through_the_commonwealth_show_the_same_blocks` | BSResource::RHandleType::operator= 0x1407ca290, BSResource::RHandleType::operator= 0x1407ca320 |
| `f4_scene::distant::tree_files::read_tree_looks` | `distant.rs::looks_of_trees_are_the_same` | BGSDistantTreeBlock::AllocateStaticDataForTreeType 0x1407b0fd0 |
| `f4_scene::distant::tree_files::read_trees` | `distant.rs::trees_are_in_the_same_places` | BGSDistantTreeBlock::AddTree 0x1407afb00, BGSDistantTreeBlock::ClearTrees 0x1407afe80 |
| `f4_scene::distant::trees::Trees::update` | `distant.rs::missing_files_leave_the_same_blocks` | BGSBttDB::Request 0x1407af880, BGSDistantTreeBlock::Attach 0x1407b00b0, BGSDistantTreeBlock::Detach 0x1407b03a0, BGSDistantTreeBlock::UpdateShaderProperties 0x1407b0940, BGSDistantTreeBlock::UpdateTreeVisibility 0x1407b09c0 |
| `f4_scene::grass::bed::Bed::plants` | `grass.rs::the_same_grass_grows_in_real_cells` | TES::GetLandColor 0x1400fa190 |
| `f4_scene::grass::grow` | `grass.rs::the_same_grass_grows_in_real_cells` | BSResource::LooseFileLocation::DeleteFileA 0x141b84210 |
| `f4_scene::light::lamp` | `lights/main.rs::constants_match` * | ExtraDataList::GetLightFOV 0x140092430 |
| `f4_world::enabling::References::follow_enable_parent` | `extra_data.rs::references_come_and_go_with_the_same_ones` | ExtraEnableStateChildren::ExtraEnableStateChildren 0x1400b9bc0 |
| `f4_world::links::Links::add_child` | `extra_data.rs::references_have_the_same_links` | ExtraLinkedRefChildren::ExtraLinkedRefChildren 0x1400ba510 |

\* The row of the caller names no test, as it is older than that habit. This one fits by its subject; whether it goes through the function has to be looked at.

(129 rows; 271 more are reached only through these or through tables of theirs: `shared-regions` 67, `shared-extradata` 59, `game-misc` 24, `shared-radiant-story` 21, `shared-fileio` 15, `shared-pathfinding` 14, `bsaudio` 12, `shared-distantterrain` 10, `game-savegame` 10, `shared-magic` 8, `bspathfinding` 7, `shared-events` 5, `bsresource` 5, `game-audio` 4, `shared-audio` 3, `shared-speedtree` 2, `shared-formulas` 1, `shared-tempeffects` 1, `game-magic` 1, `jsoncpp` 1, `bssystem` 1)

**Finished tasks that are not in `main` yet.** Their rows are open here and were left alone: 664 by `2-mixer`, 208 by `2-statistics`, 176 by `2-path-builder`, 3 by `2-hardware`.

**Files.** `f4_platform::files` and `f4_formats::archive` take the place of `bsresource` and of most of `bssystem` as a whole, with other ideas inside: see the next section.


## 3. What nobody needs

Closed here, as every caller is gone or has an answer of ours:

| What | Rows | Why |
|---|---:|---|
| Functions that the program cannot reach | 4,668 | Callers have their code inlined, or the game stopped using them. Rule `unreached` |
| Functions that only dropped ones call | 41 | Cleaning up when memory is short, Umbra's reader of parts of a map, and what Steam's classes took from their parents: logins, awards, shops |
| zlib | 48 | `flate2`. They were filed under files of `bssystem` that have nothing to do with it |
| The C library | 32 | `std` |
| NvAPI | 16 | Extras for cards of one maker. `f4_render` draws without them |
| Timers for a monitor on another computer | 2 | Nothing connects to it |

**Not needed either, but left `todo`, as their callers are open in other ledgers.** Whoever closes the last caller can close these:

| What | Rows left | What answers instead |
|---|---:|---|
| Files, archives, caches, streams (`bsresource`, most of `bssystem`) | 758 | `f4_platform::files`, `f4_formats::archive`. Callers are mostly `bsmain`, `shared-tesforms` and menus. The readers of older archives (`ArchiveManager`) still exist beside the new ones |
| Jobs, thread stages, tasklets | in slice 39 | Stages of a frame (`f4_game::stage`) and scoped tasks. 84 functions in 13 ledgers use them |
| Deleting later (`DeferredDeleter`) | in slice 40 | `Drop`. But `ReferenceHandleProcessPolicy` also takes a reference out of the world: read that one |
| jsoncpp | 299 | `serde_json`, after slice 18 has compared the two. Most callers are menus, the phone app and regions of faces |
| Functions of consoles and Steam (`bssystemutilities`) | 100 | Most return at once. Which add-ons exist is answered by `f4_platform::files` |
| PlayStation gamepads, Bethesda.net | see slices 14 and 15 | Finished tasks close them |


## 4. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real", which says more about the effort than the number of functions.

- `walk-controller` has more than 250 functions, but small ones. `way-holes` (92 KB) needs two sessions. `places` and `radio` are small and can go with `objects` and `sounds`.
- Walking is in `f4-navigation`, as HANDOFF.md section 6 has it: it knows meshes and paths, but no actors. The slices 8, 9, 11 and 12 of the AI come above it and wait for 16, 22, 23 and 24.
- Files that do not exist yet are proposals. To avoid collisions, somebody should add them empty with their `mod` lines first, as `2-ai-crate` did for the AI.

**About the proofs.** "Stand alone" means: the machine code calls nothing through a table, and reaches at most ten functions, all of them in the executable. These are the candidates for C1 with made-up memory. They were found by reading the code and **none was called for this task**. "D" is play side by side, "B" the owner's files.
### A. Somebody has them

The table says who. What these tasks leave behind is for a last look, not for a slice.

| # | Slice | Real | Left | KB | Files of ours | Needs first | Who |
|---:|---|---:|---:|---:|---|---|---|
| 1 | **What a mesh can tell** (`way-mesh`) | 223 | 282 | 72 | `f4-navigation`: `locate.rs`, `meshes.rs`, `plane.rs` | - | `2-path-builder` |
| 2 | **From a goal to a path** (`way-build`) | 221 | 307 | 109 | `f4-navigation`: `path.rs`, `path/`, `curves.rs`, `avoid.rs` | way-mesh (1) | `2-path-builder` |
| 3 | **Meshes, doors and cells together** (`way-forms`) | 188 | 299 | 68 | `f4-navigation`: `map.rs`, `doors.rs` | way-mesh (1) | `2-path-builder`, for its larger part |
| 4 | **Cells around the player** (`cells`) | 119 | 132 | 40 | `f4-world`: `cells.rs`, `cells/` | - | `2-cells` |
| 5 | **Start, end and start again** (`start`) | 50 | 55 | 26 | `f4-game`: `start.rs`, `restart.rs` | `2-start`, cells (4) | `2-start`, for settings and files |
| 6 | **Spells, potions and effects as things** (`magic-items`) | 105 | 257 | 18 | `f4-gameplay`: `magic/` | - | `2-magic`, merged |
| 7 | **What is in a save** (`save-parts`) | 162 | 218 | 60 | `f4-save` | - | `2-save-forms`, `2-save-people` |
| 8 | **Mix sounds** (`mixer`) | 421 | 940 | 120 | `f4-audio` | - | `2-mixer`, which has closed most rows in its branch |
| 9 | **Keep the camera out of walls** (`camera`) | 53 | 84 | 34 | `f4-gameplay`: `camera/` | shapes (H3) | `2-camera` |
| 10 | **Land far away** (`far-land`) | 194 | 256 | 51 | `f4-scene`: `distant.rs` | - | `2-distant-land`, `2-far-draw` |
| 11 | **Join the maps of visibility** (`visibility-maps`) | 129 | 154 | 84 | `f4-render`: `visibility/join.rs` | - | `2-view-visibility` decides how much of it |
| 12 | **What a reference carries** (`extra-data`) | 840 | 1,107 | 176 | `f4-world`: `extra.rs` and others | - | `2-extra-data`, finished. Left are kinds that belong to quests, AI, animation and workshops, listed in its note |
| 13 | **Objects made of parts** (`object-parts`) | 59 | 70 | 15 | `f4-gameplay` | - | `2-weapons-made` |
| 14 | **Keys, mouse, gamepad** (`devices`) | 0 | 0 | 0 | `f4-platform`: `input/` | - | `2-input`, finished: closes every row |
| 15 | **Bethesda.net** (`service`) | 1 | 1 | 0 | - | - | `1-drops2`, finished: closes every row but one |

**1. What a mesh can tell.** Triangles, edges, bounds, cover along edges, grids for finding triangles, places on a mesh.
- Proof: C1 on the owner's meshes, as `paths.rs` does.
- 94 functions stand alone, such as `BSNavmeshBounds::DistanceFromPointToBounds` 0x142510820, `BSNavmesh::FindClosestOpenEdgeForLocation` 0x1424b2d30, `BSNavmeshCoverUtilities::GetCoverEdgeVertices` 0x1424faa00, `BSNavmeshMath::ClosestPointBetweenSegments` 0x1424c7ba0, `BSPathingLocation::GetNavMeshZRange` 0x142489490.
- Longest: `BSNavmesh::CreateGrid` 2,633 bytes, `BSNavmesh::GetOverlappedTriangleList_Priv` 2,416 bytes, `BSNavmesh::GetOverlappedTriangleList_Priv` 2,415 bytes.
- Original files, with rows left: bspathfinding/bsnavmesh 109; bspathfinding/bspathinglocation 47; bspathfinding/bsnavmeshmath 22; bspathfinding/bsnavmeshcoveredge 17; bspathfinding/bsvirtualpathingnode 13; bspathfinding/bsnavmeshinfo 12; bspathfinding/bspathingnode 10; bspathfinding/bsnavmeshgrid 8; bspathfinding/astarsearch 7; bspathfinding/bspathinggoal 7; bspathfinding/bsnavmeshbounds 7; bspathfinding/bsnavmeshinfomap 7; bspathfinding/bsnavmeshraycast 5; bspathfinding/bspathingactorattributes 3; and 6 more with 8.

**2. From a goal to a path.** The builder with its second tries, what a found path can tell (length, place after so many meters, direction), smooth curves, wandering a little, places to avoid.
- Proof: C1: the same path for the same request. The questions to a finished path stand alone and are functions of a list of nodes.
- 49 functions stand alone, such as `BSPathingSpline::FindPointOnSpline` 0x1424a1f60, `BSPathingSpline::FindPointOnSpline` 0x1424a1af0, `BSPathingSolution::FindPointOnPathImpl` 0x1424a1270, `BSPathingSolution::ComputeDistanceBetweenNodes` 0x14249d8e0, `BSPathingSolution::ComputeApproxLocationForDistance` 0x14249e9d0.
- Longest: `BSPathBuilder::ApplyMeanderSettings` 3,607 bytes, `BSPathBuilder::AddNodesFromNavMesh` 3,349 bytes, `BSPathingSolution::SmoothHeights` 2,878 bytes.
- Original files, with rows left: bspathfinding/bspathfind 66; bspathfinding/bspathingsolution 49; bspathfinding/bspathbuilder 48; bspathfinding/bspathingrequest 28; bspathfinding/bspathinglosgridmap 28; bspathfinding/bspathingsearchraycast 16; bspathfinding/bspathsmootherraycast 12; bspathfinding/bspathsmootherpov 11; bspathfinding/bspathingspline 7; bspathfinding/bsnavmeshinfosearch 7; bspathfinding/bsprecomputednavmeshinfopath 7; bspathfinding/bspathingavoidnode 7; bspathfinding/bspathinglosmap 7; bspathfinding/bspathingnodegenerator 7; and 3 more with 7.

**3. Meshes, doors and cells together.** Navigation meshes as forms, which meshes belong together (`NAVI`), doors with locks and keys, ways through doors into other cells, cover points.
- Proof: C1 for connections and for the search through doors, on records of the owner. Much of what loads and checks a mesh needs nothing any more: `f4_forms::navigation` reads it.
- 12 functions stand alone, such as `TeleportPath::ComputeLength` 0x140780160, `TeleportDoorSearch::IsGoalNode` 0x14077d090, `PathingSpace::PathingSpace` 0x14077bab0, `PathingDoor::PathingDoor` 0x1407779e0, `TeleportPath::TeleportPath` 0x14077ff40.
- Longest: `NavMesh::CheckNavMesh` 7,670 bytes, `Pathing::GetCoverPoints` 3,346 bytes, `NavMeshInfoMap::CheckMap` 2,982 bytes.
- Original files, with rows left: pathfinding/pathing/pathfind 87; pathfinding/navmesh/navmesh 63; pathfinding/pathing/teleportdoorsearch 25; pathfinding/pathing/pathingdoor 23; pathfinding/navmeshinfo/navmeshinfomap 20; pathfinding/pathing/pathingcell 18; pathfinding/navmesh/navmesh_loadsave 16; pathfinding/pathing/pathinglockdata 12; pathfinding/navmesh/navmesharray 10; pathfinding/pathing/pathingrequest 7; pathfinding/navmeshinfo/navmeshinfo 6; pathfinding/pathing/teleportpath 6; pathfinding/pathing/pathingspace 4; pathfinding/navmeshinfo/precomputednavmeshinfopath 2.

**4. Cells around the player.** Which cells are loaded, attached and kept; rooms; the loading screen; what is loaded early.
- Proof: C1 for which cells belong to the loaded area and which one is given up first.
- 20 functions stand alone, such as `TES::GetCellPriority` 0x1400f8b00, `TES::SortExteriorBuffer` 0x1400fb9d0, `TES::IsCellInLoadedArea` 0x1400f72b0, `TES::HasCellToFree` 0x1400f6e80, `TES::IsInteriorBuffered` 0x140100450.
- Longest: `TES::HandleQueuedLoadedAreaShift` 2,081 bytes, `TES::ShowCellNode` 1,700 bytes, `TES::UpdateMultiBoundVisibility` 1,563 bytes.
- Original files, with rows left: fileio/tes 132.

**5. Start, end and start again.** What is made when the program starts and in which order, the first cell, the player, going back to the main menu.
- Proof: C1 for the order of calls (each call replaced by one that writes down its name). The rest: D. Window messages come from `winit`.
- 6 functions stand alone, such as `BSGFxEventBuffer::BSGFxEventBuffer` 0x140d45490, `BGSInventoryInterface::BGSInventoryInterface` 0x140d45280, `BGSImpactManager::BGSImpactManager` 0x140d451c0, `HelpMessageManager::HelpMessageManager` 0x140d45750, `ActorEquipManager::ActorEquipManager` 0x140d45140.
- Longest: `Main::StartUp` 3,237 bytes, `Main::Shutdown` 2,514 bytes, `Main::InitSceneGraph` 2,377 bytes.
- Original files, with rows left: misc/main 55.

**6. Spells, potions and effects as things.** What an item does, how strong it is and what it costs.
- Proof: Done to a large part in `f4_gameplay::magic`. What is left is copying, comparing and loading, which need a look against `f4_forms::magic`.
- 32 functions stand alone, such as `BGSDualCastDataDEF::LoadFrom` 0x14006b480, `BSQueuedResourceCollection::DoGetBusyHandleCount` 0x14007b1a0, `IngredientItem::RevertSharedData` 0x140075a10, `MagicItem::HasScript` 0x140078a80, `EnchantmentItem::CopyMagicItemData` 0x140073cc0.
- Longest: `EffectSetting::InitItemImpl` 1,940 bytes, `EffectSetting::Copy` 818 bytes, `MagicItem::ForAllPreloadables` 671 bytes.
- Original files, with rows left: magic/alchemyitem 67; magic/magicitem 48; magic/effectsetting 29; magic/ingredientitem 24; magic/magicsystem 15; magic/bgsdualcastdata 14; magic/effectitem 13; magic/spellitem 13; magic/enchantmentitem 12; magic/scrollitem 12; magic/effectsettingcollection 7; magic/effectarchetype 2; magic/magicitemfindfunctor 1.

**7. What is in a save.** Changes of forms, first data of references, global data, lists of numbers, buffers.
- Proof: B: no unread bytes in the owner's saves, and C1 for numbers and bits.
- 24 functions stand alone, such as `BGSCellNumericIDArrayMap::RemoveReference` 0x140cfcb90, `BGSSaveLoadGame::CancelInitPackageLocations` 0x140ce0290, `BGSSaveLoadFormIDMap::Swap` 0x140cdb6b0, `BGSChangeFlags::ReduceToForcedChanges` 0x140cd76f0, `BGSSaveLoadInitialData::GetInitialDataType` 0x140ceaaa0.
- Longest: `BGSSaveLoadStatsMap::OutputStats` 5,193 bytes, `BGSSaveLoadGame::CleanupExpiredData` 3,365 bytes, `BGSChangeFlags::GetFlagName` 3,115 bytes.
- Original files, with rows left: savegame/bgssaveloadgame 60; savegame/bgssaveloadstructs 20; savegame/bgssaveloadglobaldata 18; savegame/bgssaveloadchangesmap 17; savegame/buffers/bgsloadgamesubbuffer 17; savegame/bgssaveloadreferencesmap 15; savegame/buffers/bgssaveloadstoragewrappers 15; savegame/bgssaveloadinitialdata 12; savegame/buffers/bgsunloadedformbuffer 9; savegame/buffers/bgssaveformbuffer 7; savegame/buffers/bgssavegamebuffer 6; savegame/buffers/bgsloadformbuffer 5; savegame/bgssaveloaddefines 4; savegame/bgschangeflags 3; and 4 more with 10.

**8. Mix sounds.** Many sounds into one stream, with distance, filters and reverb.
- Proof: C1: the matrices of XAudio2 and the effects stand alone.
- 104 functions stand alone, such as `OAPIPELINE::MatrixMixFromInt16QuadTo5Point1Safe` 0x141b05f90, `OAPIPELINE::MatrixMixFromFl32QuadTo5Point1Safe` 0x141b07f60, `OAPIPELINE::MatrixMixFromInt16StereoTo5Point1Safe` 0x141b06ec0, `OAPIPELINE::MatrixMixFromInt165Point1ToStereoSafe` 0x141b069f0, `OAPIPELINE::MatrixMixFromFl32StereoTo5Point1Safe` 0x141b08be0.
- Longest: `BSAudioManager::ProcessMessage` 10,196 bytes, `MixToSpeakerConfig` 4,744 bytes, `OAPIPELINE::MatrixMixFromInt16QuadTo5Point1Safe` 2,642 bytes.
- Original files, with rows left: bsaudio/bsaudiomanager 389; bsaudio/xaudio2/bsxaudio2audio 76; bsaudio/xaudio2/bsxaudio2datasrc 73; bsaudio/xaudio2/bsxaudio2gamesound 70; bsaudio/bsiaudioeffect 59; bsaudio/xaudio2/bsxaudio2audioeffect 56; bsaudio/bsgamesound 36; bsaudio/bssoundhandle 35; bsaudio/bsnullimplgamesound 26; directx/feb10/audio/xaudio2/leap/xapo/source/base/xapobase 25; directx/feb10/audio/oapipeline/source/core/oapmatrixmix 23; bsaudio/bsaudio 12; bsaudio/bssoundmessagecontainers 11; bsaudio/bsaudioutil 9; and 9 more with 40.

**9. Keep the camera out of walls.** Rays and balls around the camera, shaking, springs.
- Proof: C1: the spring stands alone. Walls need shapes. 9 of its KB are copies of Havok's own queries, which belong to H3.
- 5 functions stand alone, such as `BSSpring::SpringState::Simulate` 0x14082ca70, `TransitionState::CorrectQuaternion` 0x14082ec30, `TESCamera::TESCamera` 0x14082e640, `CameraCollisionRig::Reset` 0x140824740, `CameraCollisionRig::SetCollisionGroup` 0x140824710.
- Longest: `CameraCaster::KeepOutOfCharacter` 3,400 bytes, `hknpCastShapeFuncs::castShapeConvex` 3,003 bytes, `hknpClosestPointFuncs::convexVsConvex` 2,386 bytes.
- Original files, with rows left: camera/cameracaster 66; camera/camerashake 9; camera/tescamera 8; camera/tescamerastate 1.

**10. Land far away.** Blocks of land, buildings and trees by level.
- Proof: C1, in `distant.rs`. What is left are queues and caches of files, and the plane where near land begins.
- 21 functions stand alone, such as `BGSTerrainManager::RecomputeQuickCullData` 0x1407c2b00, `BGSTerrainNode::CheckBoxOnPositiveSideOfLine` 0x1407c75e0, `BGSTerrainNode::CheckNodeIntersectsViewFrustum2D` 0x1407c6f30, `BGSTerrainNode::GetChunkForPoint` 0x1407c6100, `BGSTerrainManager::RemoveFadeNode` 0x1407c2a60.
- Longest: `BGSTerrainManager::SetClipVolume` 1,778 bytes, `BSResource::Streamer::Reschedule` 997 bytes, `BSResource::Streamer::Reschedule` 997 bytes.
- Original files, with rows left: distantterrain/bgsdistantobjectblock 79; distantterrain/bgsterrainchunk 59; distantterrain/bgsdistanttreeblock 40; distantterrain/bgsterrainmanager 27; distantterrain/bgsterrainvisibilitydatadb 24; distantterrain/bgsterrainutils 12; distantterrain/bgsterrainnode 9; distantterrain/bgsterrainupdatemanager 3; distantterrain/bgsterrainvisibilitydata 3.

**11. Join the maps of visibility.** When cells come and go, Umbra joins their maps into one; shadows that nobody sees.
- Proof: C1: the same answers from a joined map. The three longest functions have 20 KB.
- 56 functions stand alone, such as `Umbra::ReceiverMaskCuller::init` 0x1428af4c0, `Umbra::ShadowUtils::getShadowClipPlanes` 0x14291a190, `Umbra::ShadowUtils::getLightSpaceAABB` 0x142919750, `Umbra::ShadowCullerExt::isAABBActive` 0x1428b11d0, `Umbra::ShadowUtils::getClipPlanes` 0x142918fd0.
- Longest: `Umbra::QueryExt::queryStaticShadowCasters` 9,810 bytes, `Umbra::RuntimeTomeGenerator::outputObjects` 5,446 bytes, `Umbra::RuntimeTomeGenerator::generateHeader` 4,513 bytes.
- Original files, with rows left: umbra/runtimetomegenerator 29; umbra/array 25; umbra/tomecollection 11; bssystemmonitor/bssystemmonitor 8; extradata/multiboundmarkerdata 7; umbra/runtimestructbuilder 7; umbra/shadowutils 7; umbra/umbra 5; umbra/receivermaskculler 4; umbra/hash 4; umbra/runtimespatialsubdivision 4; umbra/impshadowculler 3; umbra/queryext 3; umbra/kdtree 3; and 22 more with 34.

**12. What a reference carries.** About 200 kinds of data on references, cells and items.
- Proof: C1 and B. Most rows are one small function for each kind: make, compare, copy, set, get. They become fields, and a closer look can close them in groups.
- 196 functions stand alone, such as `BSSpline::Interpolate` 0x1400cec00, `ExtraRefrPath::SetupTranslation` 0x1400c2710, `ExtraRefrPath::SetupSpline` 0x1400c2ac0, `BSPathingSpline::SetKeys` 0x1400dce30, `BSSpline::BSSpline` 0x1400d24e0.
- Longest: `ExtraDataList::LoadGame` 15,022 bytes, `ExtraDataList::Load` 7,682 bytes, `ExtraDataList::AddExtraCopy` 5,597 bytes.
- Original files, with rows left: extradata/extradatalist 528; extradata/extradataobjects 517; extradata/extradatacell 23; extradata/extrainitactions 13; extradata/teleportdata 12; extradata/mapmarkerdata 11; extradata/containeritemextra 3.

**13. Objects made of parts.** Mods on a weapon or armor: add, remove, damage, their models.
- Proof: C1 for the list of parts and its order.
- 5 functions stand alone, such as `BGSObjectInstanceExtra::ForEachModIndexData` 0x140041220.
- Longest: `BGSObjectInstanceExtra::UpdateLimbSubsegmentDamage` 1,241 bytes, `BGSObjectInstanceExtra::AddMod` 1,071 bytes, `BGSObjectInstanceExtra::LoadAndAttach3D` 727 bytes.
- Original files, with rows left: extradata/bgsobjectinstanceextra 70.

**14. Keys, mouse, gamepad.** From a key to an action.
- Proof: C1, in `input.rs`.
- Longest: .
- Original files, with rows left: .

**15. Bethesda.net.** Not ported, as the owner decided.

### B. Can start now, all at once

They need only what is in `main`, and their files do not touch. Of `events`, take the calendar and the map of what one has seen: others have the rest.

| # | Slice | Real | Left | KB | Files of ours | Needs first | Who |
|---:|---|---:|---:|---:|---|---|---|
| 16 | **From a direction to a speed** (`walk-speeds`) | 164 | 237 | 52 | `f4-navigation`: `walk/speed.rs`, `walk/steering.rs`, `walk/correction.rs` | `f4-core` maths | - |
| 17 | **Weather that changes, and regions** (`sky`) | 180 | 250 | 76 | `f4-scene`: `sky/`; `f4-world`: `weather.rs` | - | - |
| 18 | **JSON as the game reads it** (`json`) | 176 | 299 | 75 | `f4-formats`: `json.rs` | - | - |
| 19 | **Time, events and stories** (`events`) | 203 | 340 | 50 | `f4-gameplay`: `calendar.rs`, `quests/story.rs`; `f4-world`: `seen.rs` | - | `2-quests` (story), `2-statistics` (statistics). Calendar and seen map are free |
| 20 | **Limbs that come off** (`limbs`) | 108 | 176 | 59 | `f4-scene`: `limbs.rs`, `limbs/` | - | - |
| 21 | **Save and load as the player sees it** (`save-manager`) | 113 | 154 | 36 | `f4-save`: `files.rs`; `f4-game`: `load.rs` | `1-saves`; for the order of loading, save-parts (7) | - |

**16. From a direction to a speed.** Smoothing of speed and direction, slow down before a goal or a turn, steer as the player wants, correct towards the place that an animation needs, choose an idle for a movement.
- Proof: C1, the best case here: most functions that stand alone are plain numbers (`MovementUtils`).
- 57 functions stand alone, such as `MovementUtils::DampenMovementVector` 0x1424eb720, `MovementTweenerAgentFixedDelta::SetCorrection` 0x1424f8ab0, `MovementLargeDelta::GenerateIdleSelectionEnums` 0x1424f34f0, `MovementUtils::DampenMovementVector` 0x1424eb490, `MovementUtils::QuadraticSmoothing` 0x1424ebff0.
- Longest: `MovementHandlerAgentStandard::UpdateSmallDelta` 4,172 bytes, `MovementSelectIdleUtils::SelectClosestIdleToMovementSelectionData::operator()` 3,003 bytes, `MovementHandlerAgentPlayerControls::UpdateSmallDelta` 2,715 bytes.
- Original files, with rows left: bspathfinding/movementutils 36; pathfinding/movement/movementhandleragentplayercontrols 24; bspathfinding/movementhandleragentstandard 21; bspathfinding/movementtweeneragenttargetposandvel 19; pathfinding/movement/movementhandleragentanimationdriven 17; bspathfinding/movementtweeneragentfixeddelta 17; bspathfinding/movementselectidleutils 16; bspathfinding/movementhandleragentstoreplanneroutput 14; bspathfinding/movementcorrection 13; pathfinding/movement/movementhandleragentgraphdrivenanimationdriven 12; bspathfinding/movementlargedelta 12; bspathfinding/movementhandleragentanglegain 8; bspathfinding/movementhandleragentspeedpassthrough 6; bspathfinding/movementhandleragentanglepassthrough 6; and 3 more with 16.

**17. Weather that changes, and regions.** Which weather comes next and how it blends, wind, lightning, sounds of rain, moons, rain and what it wets; regions with their border, weather, sounds and map names.
- Proof: C1: colors, fog, sun, clouds and stars are compared already (section 2). The blend of two weathers, wind and moons go the same way.
- 37 functions stand alone, such as `Sky::GetDirectionalAmbientColorsFromTemplate` 0x140653d40, `Sky::SetColor` 0x1406510f0, `Sky::UpdateWind` 0x140650190, `Sky::SetDirectionalAmbientBlend` 0x140652f40, `TESRegionPointList::IsInsideRegion` 0x1402982e0.
- Longest: `Sun::Update` 4,076 bytes, `Sky::UpdateColors` 3,755 bytes, `Sun::Init` 3,006 bytes.
- Original files, with rows left: sky/sky 76; sky/precipitation 30; regions/tesregiondatasound 12; regions/tesregion 11; regions/tesregionpoint 9; regions/tesregiondatagrass 8; regions/tesregiondatalandscape 8; regions/tesregiondatamanager 8; sky/clouds 8; regions/tesregiongrassobject 7; regions/tesregiongrassobjectlist 7; regions/tesregionlist 7; sky/moon 7; regions/tesregiondatalist 6; and 10 more with 46.

**18. JSON as the game reads it.** jsoncpp, for materials, segments, regions of faces, sizes of bones.
- Proof: C1: give the game's `Json::Reader` and `serde_json` the same texts: comments, commas at the end, numbers, broken files, keys that come twice. Then close all rows as `crate serde_json`, or write down what differs.
- 13 functions stand alone, such as `Json::OurReader::readNumber` 0x14149be90, `Json::Reader::readNumber` 0x14149bf60, `Json::Value::CZString::operator_lt` 0x14148c2e0, `Json::OurReader::readString` 0x14149d0f0, `Json::Reader::readString` 0x14149d140.
- Longest: `Json::OurReader::readObject` 2,278 bytes, `Json::Reader::readObject` 1,987 bytes, `Json::OurReader::decodeString` 1,924 bytes.
- Original files, with rows left: jsoncpp/lib_json 169; jsoncpp/src/lib_json/jsoncpp 129; jsoncpp/include/json/json 1.

**19. Time, events and stories.** Date and hours, events that start quests, which quest starts for an event, statistics, which part of the map one has seen.
- Proof: C1: dates, time spans and the map that one has seen stand alone. The choice of a quest: with made-up nodes.
- 33 functions stand alone, such as `SeenData::UpdateSeenData` 0x140d56cd0, `SeenData::GetPosForCoord` 0x140d56f90, `BGSStoryManagerQuestNode::GetQuestHoursUntilReset` 0x1407f51b0, `BGSStoryManagerBranchNode::RemoveChild` 0x1407f12a0, `SeenData::ShiftCoordToSeenPos` 0x140d56e80.
- Longest: `BGSStoryManagerQuestFinder::VisitQuestNode` 3,039 bytes, `BGSStoryTeller::UpdateRunningQuests` 1,631 bytes, `BGSStoryManagerQuestNode::InitItemImpl` 1,485 bytes.
- Original files, with rows left: events/bgsmiscevents 134; misc/testrackedevents 35; misc/calendar 28; radiant story/bgsstoryteller 27; events/bgsstoryeventmanager 17; radiant story/bgsstorymanagerquestnode 17; events/bgsstoryevent 13; events/bgscombatevents 12; misc/seendata 11; radiant story/bgsstorymanagereventnode 10; radiant story/bgsstorymanager 9; radiant story/bgsstorymanagerbranchnode 9; radiant story/bgsstorymanagerquestfinder 6; misc/miscstatssl 5; and 6 more with 7.

**20. Limbs that come off.** Cut a body at a plane, close the hole, throw pieces and blood.
- Proof: C1: cut the same mesh at the same plane, and compare vertices. `StoreTriData` and the search for the loop of a cut stand alone. Two functions hold 13 of 59 KB. When a limb comes off is up to slice 22 of the AI.
- 11 functions stand alone, such as `BSDismember::StoreTriData` 0x14029b0b0, `BGSDismembermentManager::FillConstantBuffer` 0x1402b00b0, `BSDismember::FindLoopFunctor::FindLoop` 0x1402a1460, `DISMEMBERMENT_CREATION_DATA::DISMEMBERMENT_CREATION_DATA` 0x1402ad630, `BSDismember::ExtractVertexData` 0x14029a720.
- Longest: `a closure` 9,041 bytes, `a closure` 3,661 bytes, `BGSDismembermentManager::ProcessDismemberedLimb` 2,630 bytes.
- Original files, with rows left: tempeffects/bsdismember 137; tempeffects/bsdismemberutils 39.

**21. Save and load as the player sees it.** List of saves by character, names of files, quicksave and autosave with their number, when one may save, the order of loading, what is thrown away before.
- Proof: C1: `FillDataFromFileName` and the order of the list, from made-up names. The order of loading: each step replaced by one that writes down its name.
- 2 functions stand alone, such as `BGSSaveLoadHistory::Swap` 0x140cea0a0, `BGSSaveLoadFile::GetFileName` 0x140cda5b0.
- Longest: `SavefileMetadata::FillDataFromFileName` 2,435 bytes, `BGSSaveLoadManager::DoLoadGame` 2,075 bytes, `BGSSaveLoadManager::EndLoadGame` 1,979 bytes.
- Original files, with rows left: savegame/bgssaveloadmanager 111; savegame/bgssaveloadfile 30; savegame/bgssaveloadhistory 10; savegame/bgssaveloadheader 3.

### C. After one of B, or after a task that runs

Slices can run side by side if "Needs first" allows it. Those of walking and of ways are in one crate, but in files of their own.

| # | Slice | Real | Left | KB | Files of ours | Needs first | Who |
|---:|---|---:|---:|---:|---|---|---|
| 22 | **Keep out of each other's way** (`walk-avoid`) | 118 | 176 | 31 | `f4-navigation`: `walk/avoid.rs`, `walk/obstacles.rs` | way-mesh (1), walk-speeds (16) | - |
| 23 | **Follow a path** (`walk-follow`) | 192 | 290 | 53 | `f4-navigation`: `walk/follow.rs`, `walk/follow/` | way-build (2), walk-speeds (16) | - |
| 24 | **The parts of a walker** (`walk-controller`) | 275 | 489 | 50 | `f4-navigation`: `walk.rs`, `walk/message.rs`, `walk/sets.rs` | walk-follow (23), walk-avoid (22) | - |
| 25 | **Searches with another goal** (`way-goals`) | 184 | 275 | 73 | `f4-navigation`: `goals.rs`, `goals/` | way-build (2) | - |
| 26 | **Holes and obstacles** (`way-holes`) | 138 | 193 | 92 | `f4-navigation`: `holes.rs`, `holes/` | way-mesh (1), shapes (H3) | - |
| 27 | **Who asks for paths, and when** (`way-manager`) | 87 | 122 | 18 | `f4-navigation`: `requests.rs`, `saved.rs` | way-build (2), `f4-save` | - |
| 28 | **Cast, and be hit by magic** (`casters`) | 229 | 317 | 66 | `f4-gameplay`: `magic/cast.rs`, `magic/active.rs`, `magic/made.rs` | `2-magic`, AI slices 2 and 21 | - |
| 29 | **What each kind of effect does** (`effects`) | 262 | 364 | 51 | `f4-gameplay`: `magic/effects/` | casters (28) | - |
| 30 | **How magic looks** (`effect-looks`) | 110 | 354 | 26 | `f4-scene`: `effects.rs`, `effects/` | casters (28), particles | - |
| 31 | **Questions about a place** (`places`) | 48 | 63 | 10 | `f4-world`: `places/ground.rs`, `nearby.rs` | cells (4) | - |
| 32 | **Make something while the game runs** (`objects`) | 128 | 197 | 64 | `f4-world`: `create.rs` | `2-extra-data`, cells (4) | - |
| 33 | **Models for what is in the world** (`models`) | 164 | 254 | 42 | `f4-scene`: `parts.rs`, `wind.rs` | `2-heads`, `2-weapons-made` | - |
| 34 | **Which sound plays** (`sounds`) | 167 | 285 | 39 | `f4-gameplay`: `sound.rs`, `sound/` | mixer (8), cells (4) | - |
| 35 | **Radio** (`radio`) | 89 | 141 | 29 | `f4-gameplay`: `radio.rs`, `radio/` | sounds (34); quests for its scenes | - |
| 36 | **Water and impacts** (`water`) | 100 | 144 | 47 | `f4-scene`: `water/`; `f4-gameplay`: `impact.rs` | physics, sounds (34) | - |
| 37 | **Change a face** (`faces`) | 111 | 172 | 43 | `f4-gameplay`: `looks.rs`; `f4-scene`: `head/` | `2-heads` | `2-heads`, for the files of FaceGen |
| 38 | **Questions about an actor, and the last formulas** (`actor-questions`) | 96 | 128 | 21 | `f4-gameplay`: `combat_values.rs`; `f4_core::formulas` | AI slice 2, `2-weapons-made` | - |

**22. Keep out of each other's way.** Which speeds lead into somebody or over an edge (velocity obstacles), and the best one that does not; boxes and places that all avoid.
- Proof: C1: obstacles and rays are plain geometry. Then a walk of two made-up walkers, step by step.
- 17 functions stand alone, such as `VelocityObstacle::Polygon::CheckRay` 0x142563670, `VelocityObstacle::ObstaclePolygon::ForEachEdge` 0x142549f90, `VelocityObstacle::ObstaclePolygon::CheckVelocity` 0x142563ed0, `VelocityObstacle::ObstacleMovingSphere::CheckVelocity` 0x142563bc0, `VelocityObstacle::Polygon::GetSide` 0x142563520.
- Longest: `MovementPathManagerAgentAvoidBox::Update` 1,920 bytes, `MovementAvoidBoxManager::CheckAvoidBox` 1,632 bytes, `VelocityObstacle::Utilities::AddVerticesForCorner` 1,310 bytes.
- Original files, with rows left: bspathfinding/movementagentactoravoider 35; bspathfinding/movementplanneragentnavmeshbounds 29; bspathfinding/velocityobstacle 26; bspathfinding/movementpathmanageragentavoidbox 24; bspathfinding/movementpathmanageragentstaticavoider 22; bspathfinding/movementpathmanageragentloadedareamonitor 11; bspathfinding/movementnavmeshboundsmanager 9; bspathfinding/movementavoidboxmanager 8; bspathfinding/movementactoravoidanceparameters 8; bspathfinding/movementavoidancepriority 2; bspathfinding/movementavoidboxquery 2.

**23. Follow a path.** Where on the path a walker is, which node is next, turn on the spot, play an idle at the end, take a shortcut, follow in the air.
- Proof: C1: give the game's follower a path, and compare node, distance and wanted direction after each step.
- 29 functions stand alone, such as `BSPathingFaceTarget::ComputeTargetAngle` 0x142534790, `MovementAgentPathFollowerFlight::GetLastNodeIndex` 0x142540c70, `MovementAgentPathFollowerStandard::ComputeDistanceToCurrentGoal` 0x14250a360, `IsAtGoalAngle` 0x142541e70, `BSPathEventManager::BSPathEventManager` 0x1425329c0.
- Longest: `MovementAgentPathFollowerStandard::PickPathEndIdle` 3,315 bytes, `MovementAgentPathFollowerStandard::UpdateSmallDelta` 1,868 bytes, `MovementAgentPathFollowerVirtual::ProcessFollowingVirtualPath` 1,615 bytes.
- Original files, with rows left: bspathfinding/movementagentpathfollowerstandard 120; bspathfinding/movementagentpathfollowerflight 46; bspathfinding/movementagentpathfollowervirtual 32; bspathfinding/movementstatetweener 16; bspathfinding/movementstatefollowpath 16; bspathfinding/pathfollowerstatefollowtoparameter 13; bspathfinding/pathfollowerstateplayidle 11; bspathfinding/pathfollowerstateshortcut 9; bspathfinding/bspathingfacetarget 6; bspathfinding/ipathfollowerstate 6; bspathfinding/pathfollowerstatekeeplastdirection 6; bspathfinding/pathfollowerstateturntoangle 5; bspathfinding/bspatheventmanager 4.

**24. The parts of a walker.** A controller holds agents of four kinds (plan, steer, smooth, move) and chooses among their answers; sets of agents are exchanged as a whole; 15 messages such as "blocked", "jump" or "new path".
- Proof: C1: which agents run in which order for each set, and what each message does. In Rust: one struct with a field for each part and one enum for messages. The names of agents are in saves (`RegisterSaveType`), so they stay as a table.
- 32 functions stand alone, such as `MovementPostUpdateArbiter::GetPredictedLocation` 0x142539980, `MovementPlannerArbiter::CheckVelocityAgainstMovingSpheres` 0x14253b780, `MovementMessageJump::Execute` 0x142538c60, `MovementPostUpdateArbiter::StateData::StateData` 0x142539d90, `MovementErrorTracker::IsActorStuck` 0x14256aa60.
- Longest: `MovementControllerAI::ActivateSet` 3,868 bytes, `MovementControllerAI::LoadSet` 2,621 bytes, `MovementPlannerArbiter::UpdateSmallDelta` 2,470 bytes.
- Original files, with rows left: bspathfinding/imovementstate 78; bspathfinding/movementpathmanagerarbiter 54; bspathfinding/movementplannerarbiter 41; bspathfinding/movementcontrollerai 34; bspathfinding/movementtweenerarbiter 32; bspathfinding/movementhandlerarbiter 28; bspathfinding/movementmessagenewpath 25; bspathfinding/movementagent 21; bspathfinding/movementpostupdatearbiter 20; bspathfinding/movementagentactorstate 19; bspathfinding/movementarbiter 19; bspathfinding/movementmessageactivatedoor 17; bspathfinding/movementagentsaveloadcompatibility 13; bspathfinding/movementerror 12; and 17 more with 76.

**25. Searches with another goal.** Flee, hide, take cover, come close, see a target, the best of several places; and flying: orbit, land, hover, take off.
- Proof: C1: whether a triangle is the goal and what it costs are small functions for each kind. Curves of flying stand alone (`CalculateTangents`, `SmoothPositions`). Write one search with a trait for goal and cost, not one search for each kind.
- 30 functions stand alone, such as `PathBuilderFlight::CalculateTangents` 0x1407a1670, `NavmeshSearchHideFilter::CanCrossEdge` 0x14078a730, `NavMeshSearchHide::IsGoalNode` 0x14078a3d0, `NavMeshSearchFlee::SetNodeData` 0x1407894c0, `NavMeshSearchClosePoint::SetNodeData` 0x140781020.
- Longest: `PathBuilderFlight::BuildFlightActionPath` 5,699 bytes, `PathBuilderFlight::BuildFlightOrbitPath` 4,867 bytes, `PathBuilderFlight::GetFlightPositions` 3,750 bytes.
- Original files, with rows left: pathfinding/builders/pathbuilderflight 31; pathfinding/pathing/questpathingrequest 19; pathfinding/searches/navmeshsearchclosepoint 18; pathfinding/searches/pathingrequestclosestgoal 15; pathfinding/searches/pathingrequestflyhover 12; pathfinding/searches/navmeshsearchfitsphere 11; pathfinding/searches/pathingrequestlos 11; pathfinding/searches/pathingrequestclosepoint 9; pathfinding/searches/pathingrequestfly 9; pathfinding/searches/pathingrequestflyorbit 9; pathfinding/searches/navmeshsearchlos 8; pathfinding/searches/pathingrequestcover 8; pathfinding/searches/pathingrequestflee 8; pathfinding/searches/pathingrequestflyaction 8; and 18 more with 99.

**26. Holes and obstacles.** Things that stand in the way cut the mesh: which objects do, their outline, cutting triangles, joining the rest, cover at new edges, doors that open and close.
- Proof: C1: cut a mesh of the owner with a made-up box in both, and compare triangles and links. The geometry of a cut stands alone. 92 KB in few functions: plan two sessions, the cutter first and the joining of meshes second.
- 17 functions stand alone, such as `BSNavmeshObstacleCutter::Segment::GetPosition` 0x14255ccd0, `BSNavmeshObstacleCutter::Plane::GetIntersection` 0x14255ced0, `IsPointInBox` 0x1424fb250, `BSNavmeshObstacleCutter::Segment::GetClosestPoint` 0x14255cbd0, `DisableTriangle` 0x1424deee0.
- Longest: `DynamicNavmesh::BuildThread::AppendNavmeshToNavmesh` 5,302 bytes, `BSNavmeshObstacleCutter::CutNavmesh` 4,931 bytes, `BSNavmeshObstacleCutter::CreateCoverEdges` 4,868 bytes.
- Original files, with rows left: pathfinding/obstacle/navmeshobstaclemanager 81; bspathfinding/bsdynamicnavmesh 57; bspathfinding/bsnavmeshobstaclecutter 25; pathfinding/obstacle/navmeshobstaclecovermanager 10; pathfinding/obstacle/navmeshobstacletask 10; bspathfinding/bsnavmeshobstacledata 10.

**27. Who asks for paths, and when.** The queue of requests, work on other threads, cancel, answers; and how requests and paths are written into a save.
- Proof: C1 for bytes of a request and of a path. The queue has no shape of its own in Rust: a job takes requests in the stage `Plans`, and the answers come in the order of the requests.
- 28 functions stand alone, such as `BSPathingStreamSimpleBufferWrite::DoWrite` 0x1424f98e0, `PathingStreamMasterFileRead::DoRead` 0x14077bfe0, `PathingStreamMasterFileRead::DoRead` 0x14077c0e0, `PathingStreamMasterFileRead::DoRead` 0x14077c120, `PathingStreamMasterFileRead::DoRead` 0x14077bf20.
- Longest: `PathingTaskData::Process` 2,214 bytes, `BSPathManager::BuildPath` 981 bytes, `PathManagerImpl::ProcessTaskletMessages` 871 bytes.
- Original files, with rows left: bspathfinding/bspathmanager 66; bspathfinding/bspathingstreamsimplebuffer 35; bspathfinding/bspathingstreamhelper 10; pathfinding/pathing/pathingstreammasterfile 9; bspathfinding/bspathingstream 2.

**28. Cast, and be hit by magic.** Who can cast, aim and find targets, concentration, traps that cast, which effects an actor has, dispel; potions and enchantments that the player made.
- Proof: C1 for strength, the end of an effect and which one replaces which, with the game's own effects. Targets: D until rays exist.
- 15 functions stand alone, such as `CalcEffectiveMagnitude` 0x140c6e4f0, `BGSCreatedObjectManager::BGSCreatedObjectManager` 0x140d139b0, `ActiveEffect::GetMagnitude` 0x140c4eb90, `MagicItemDataCollector::MagicItemDataCollector` 0x140c73c90, `ActiveEffect::IsExpired` 0x140c4f2c0.
- Longest: `MagicCaster::FindTargets` 3,916 bytes, `MagicCaster::DoExplosion` 1,930 bytes, `MagicCaster::FindPickTarget` 1,907 bytes.
- Original files, with rows left: magic/magictarget 82; magic/magiccaster 62; magic/activeeffect 60; magic/actormagiccaster 58; misc/bgscreatedobjectmanager 21; magic/nonactormagiccaster 14; magic/magicutilities 13; magic/nonactormagictarget 7.

**29. What each kind of effect does.** 36 classes, such as change a value, summon, guide, telekinesis, jetpack, slow time, run a script. `f4_gameplay::magic::archetype` has the kinds as an enum already.
- Proof: C1: start, update and end of one effect on a made-up target, and the changes of values. What moves things: D.
- 6 functions stand alone, such as `TelekinesisEffect::AdjustMoveVelocity` 0x140c89a80, `PeakValueModifierEffect::IsPeakValueMatch` 0x140c79e10, `SummonPlacementEffect::SummonPlacementEffect` 0x140c878c0, `CheckDispelEffectTarget` 0x140c5c320, `ReanimateEffect::ShouldDispelOnDeath` 0x140c7b5b0.
- Longest: `TelekinesisEffect::CreateSpring` 1,656 bytes, `GuideEffect::CreateGuide` 1,301 bytes, `ValueModifierEffect::ModifyActorValue` 1,105 bytes.
- Original files, with rows left: magic/summoncreatureeffect 32; magic/valuemodifiereffect 25; magic/enhanceweaponeffect 23; magic/targetvaluemodifiereffect 19; magic/scripteffect 16; magic/guideeffect 15; magic/lighteffect 15; magic/disguiseeffect 14; magic/jetpackeffect 14; magic/accumulatingvaluemodifiereffect 13; magic/slowtimeeffect 13; magic/commandeffect 12; magic/peakvaluemodifiereffect 12; magic/dualvaluemodifiereffect 11; and 23 more with 130.

**30. How magic looks.** Art and shaders that stick to an actor, where they sit, when they begin, turn and end; small effects that end by themselves.
- Proof: C1 for place and size from a made-up controller; the rest as `particles.rs`.
- 18 functions stand alone, such as `ShouldAddTriangle` 0x140732f40, `ShaderReferenceEffect::ShaderReferenceEffect` 0x140c7ffb0, `ITempEffectFactory::RegisterFactory` 0x14072e470, `ActiveEffectReferenceEffectController::EffectShouldFaceTarget` 0x140c7dae0, `ActiveEffectReferenceEffectController::GetScale` 0x140c7d810.
- Longest: `ModelReferenceEffect::UpdatePosition` 2,341 bytes, `BSResource::REntryCache::Acquire` 936 bytes, `ShaderReferenceEffect::Update` 903 bytes.
- Original files, with rows left: magic/referenceeffectcontrollers 94; magic/shaderreferenceeffect 40; magic/referenceeffect 34; tempeffects/bstempeffect 32; tempeffects/bstempeffectparticle 30; magic/modelreferenceeffect 29; tempeffects/bsterraineffect 27; tempeffects/bstempeffectgeometrydecal 22; tempeffects/bstempeffectspg 17; tempeffects/bstempeffectdebris 15; tempeffects/bstempeffectweaponblood 14.

**31. Questions about a place.** Height, slope, color and material of the land, height of water, cell of a point, the closest reference of a kind within a distance, how many of a kind have died.
- Proof: C1 on land of the owner, as `land.rs` reads it in the game already. Small: take it together with `objects`.
- 5 functions stand alone, such as `TES::LineVsRect` 0x1400f75a0, `bhkPickData::bhkPickData` 0x140105f20, `TES::ClearDeadCount` 0x1400f9630, `TES::GetDeadCount` 0x1400f95e0, `TESObjectCELL::GetChildNode` 0x140109d10.
- Longest: `TES::LineVsRect` 1,232 bytes, `TES::FilterRefsByRadius::operator()` 627 bytes, `TES::FilterRefsByRadius::operator()` 510 bytes.
- Original files, with rows left: fileio/tes 63.

**32. Make something while the game runs.** Create a reference, a projectile, an explosion or a hazard at a place; numbers for new forms; containers of traders; objects that the code asks for by name.
- Proof: C1 for numbers of new forms and for the contents of a trader. Reading of plugins in the same files is done (section 2). `GenerateDefaultObjects` (13.6 KB) is the table of names that the record `DFOB` has now.
- 12 functions stand alone, such as `BGSRelationship::ClearRelationshipMap` 0x140127920, `TESFileCollection::IsInCollection` 0x140129850, `TESFile::GetTypeForTransientFormID` 0x140132f90, `TESFile::GetTempOffsetForCell` 0x14012f470, `TESFile::GetInteriorOffsetForCell` 0x14012f4d0.
- Longest: `TESDataHandler::GenerateDefaultObjects` 13,581 bytes, `TESDataHandler::HotLoadPlugin` 5,734 bytes, `TESDataHandler::ConstructObject` 4,374 bytes.
- Original files, with rows left: fileio/tesdatahandler 134; fileio/tesfile 61; fileio/bgspluginsfile 2.

**33. Models for what is in the world.** From a reference to its files: model, animation, head, clothes, addons; the order in which they are loaded; branches that move in the wind.
- Proof: C1 for the list of files of a reference. `GetWindNoise` and the bending of branches stand alone. Queues and caches are ours.
- 18 functions stand alone, such as `UpdateBranchAnimations_Impl` 0x1406968e0, `GetWindNoise` 0x1406962f0, `GetDesiredDegradeLevel` 0x140d6a5b0, `AttachDistant3DTask::AttachDistant3DTask` 0x1400e9a80, `QueuedModel::GenerateKey` 0x1400e0e20.
- Longest: `UpdateBranchAnimations_Impl` 1,749 bytes, `QueuedReference::QueueAnimationData` 1,638 bytes, `GetWindNoise` 1,511 bytes.
- Original files, with rows left: fileio/modelloader 178; misc/texturemanager 45; speedtree/bstreemanager 22; fileio/tesmodeldb 7; speedtree/bstreemanager_win32 1; speedtree/bstreemanager_static 1.

**34. Which sound plays.** Sounds and music of a region, rooms with an echo, categories that get quieter when somebody talks, weapons, heartbeat, menus that pause sounds.
- Proof: C1: volumes of categories with made-up events; the descriptor for an attack or a room from the owner's records.
- 26 functions stand alone, such as `KeywordStringSearchTree::GetClosestMapping` 0x140831d80, `GetSliderSettingFor` 0x140c90440, `TESAudio::VoiceCategoryMgmt::IsInterestingScene` 0x140c91830, `RandomizeXZPosition` 0x140c8f4b0, `MenuModeHandler::IsSFXCategory` 0x140c90050.
- Longest: `TESAudio::UpdateRegionSounds` 2,361 bytes, `BGSWaterAudio::UpdateExteriorAutoWaterAudio` 1,554 bytes, `MenuModeHandler::InitSDM` 1,407 bytes.
- Original files, with rows left: audio/tesaudio 156; audio/bgsaudio 72; water/bgswateraudio 17; bsmusic/bsmusicmanager 15; misc/bgsacousticspacelistener 13; audio/bgsaudiomonitors 10; audio/bgsmusicutil 2.

**35. Radio.** Transmitters and receivers, how strong a station is at a place (also through doors), tuning, and a scene that all receivers play at the same moment.
- Proof: C1 for strength and range: `CalcSignalLevel` and `UpdateRangeInfo` with made-up transmitters.
- 15 functions stand alone, such as `IsAnyOtherDetected` 0x140cc5ea0, `GetFirstActiveReceiver` 0x140cc4a00, `StaticObjectCache::StaticObjectCache` 0x140ccdfb0, `ReceiverData::ActivelyReceives` 0x140cc3a70, `SceneChannel::GetBestHandles` 0x140cc3780.
- Longest: `RegisterRadioTransmitterImpl` 2,254 bytes, `ReceiverData::UpdateRangeInfo` 1,756 bytes, `RadioManager::RadioSound` 1,334 bytes.
- Original files, with rows left: misc/radiomanager 141.

**36. Water and impacts.** What floats or wades, splashes and ripples, reflections, water of a cell; and which mark, sound and effect a hit leaves on which material.
- Proof: C1 for the choice of impact by material and for who is in the water. Drawing of water exists in `f4_render::water_pass`.
- 15 functions stand alone, such as `BoundBuilder::Coalesce` 0x1407d2910, `ImageSpaceEffectDepthOfField::DoStandard` 0x1407e5200, `ImageSpaceEffectDepthOfField::DoFog` 0x1407e50e0, `BGSWaterCollisionManager::RefInWater::Remove` 0x1407dabd0, `BGSWaterCollisionManager::BGSWaterUpdateI::BGSWaterUpdateI` 0x1407d7800.
- Longest: `TESWaterSystem::UpdateWaterSystem` 3,339 bytes, `TESWaterSystem::AddWater` 3,050 bytes, `BGSImpactManager::PlayImpactEffect` 2,986 bytes.
- Original files, with rows left: water/teswater 64; water/bgswatercollisionmanager 46; misc/bgsimpactmanager 21; water/bgsautowater 13.

**37. Change a face.** What the menu for looks can change, with its sliders, colors and presets, undo; files of FaceGen.
- Proof: C1: the triangle of body weights, regions and their axes stand alone, and need records only.
- 39 functions stand alone, such as `BGSChargenUtils::ConvertTriangleCoordToWeight` 0x140cacea0, `RunLengthEncode` 0x142935730, `BGSChargenUtils::GetFacialRegionSupportsIntensity` 0x140caf1d0, `BGSChargenUtils::GetFacialBoneRegionSliderValue` 0x140cae550, `BGSChargenUtils::ConvertWeightToTriangleCoord` 0x140cad1b0.
- Longest: `BGSChargenUtils::Initialize` 4,583 bytes, `fanWriteFgToBuffer` 2,578 bytes, `fanReadFgFromBuffer` 2,531 bytes.
- Original files, with rows left: misc/chargenutils 97; facegen/fanfgfile 37; facegen/trifileio 20; facegen/binaryfile 12; facegen/lasterror 4; facegen/assert 2.

**38. Questions about an actor, and the last formulas.** May somebody heal whom, with what, resistances from clothes, chance to hit in V.A.T.S., damage per second, crippled limbs.
- Proof: C1, as `combat_formulas.rs` does today: these are the formulas that need an actor or a weapon as an object, which the first tasks left aside. Many have a formula of ours inside already.
- 16 functions stand alone, such as `BSSHA1::Generate` 0x14296e9b0, `ActorUtils::ApplyActorRotationInverse` 0x140ca6870, `BGSEquipSlot::ForEachBaseSlot` 0x140ca8870, `ActorUtils::ApplyActorRotation` 0x140ca67a0, `BGSEquipSlot::ConditionRequired` 0x140ca9f90.
- Longest: `CombatFormulas::GetVATSChanceToHit` 1,157 bytes, `CombatFormulas::CalcWeaponAttacksPerSecond` 891 bytes, `BSSHA1::Generate` 804 bytes.
- Original files, with rows left: misc/actorutils 57; formulas/combatformulas 35; formulas/aiformulas 8; bscore/bstimer 6; bscore/bscoremessage 6; bscore/bscore 4; formulas/menugamesettings 3; bscore/win32/bstimer_win32 2; bscore/bsthread 2; bscore/bssha1 2; formulas/magicformulas 1; bscore/bscoreutils 1; formulas/gameplayformulas 1.

### D. Grows with the others

No session of their own.

| # | Slice | Real | Left | KB | Files of ours | Needs first | Who |
|---:|---|---:|---:|---:|---|---|---|
| 39 | **One frame** (`frame`) | 188 | 388 | 40 | `f4-game`: `stage.rs`, `game.rs`, `clock.rs` | grows with each slice | - |
| 40 | **What waits for the main thread** (`later`) | 231 | 291 | 59 | `f4-gameplay`: `later.rs` | whoever owns the work | - |
| 41 | **Files, archives and threads** (`files`) | 391 | 758 | 79 | - | its callers | - |
| 42 | **Libraries and leftovers** (`library`) | 3 | 6 | 3 | - | - | - |

**39. One frame.** The main loop, its lists of jobs, and how threads wait for each other. See section 5.
- Proof: The order of jobs is data in the executable, and a test can read it there and compare it with `Stage::ORDER`. Nearly all rows are threads, queues and waiting, which have no counterpart: what each job calls belongs to its own slice.
- 11 functions stand alone, such as `Main::OnIdle_ScaleLOD` 0x140d39b30, `ShaderTimer` 0x140d40840, `TES::ForEachBufferedCell` 0x140d43890, `BSJobs::CountSetBits` 0x141b50790, `BSJobs::JobThread::SubmitRingBuffer::AdvanceCursor` 0x141b52bf0.
- Longest: `JobListManager::Init` 2,608 bytes, `Main::OnIdle` 2,416 bytes, `Main::DrawWorld_PreRender` 1,657 bytes.
- Original files, with rows left: misc/main 126; misc/joblistmanager 95; bssystem/bsjobs 49; misc/appresourcecaching 37; bssystem/win32/bswin32taskletmanager 16; bssystem/bstaskjobber 10; bssystem/bsthreadstages 10; misc/memorymanagerfile 9; misc/memorylevelmanager 7; bssystem/win32/bswin32taskletgroupdata 6; bssystem/bstaskletmanager 6; misc/scenegraph 4; misc/scenegraphutils 3; misc/screenshot 3; and 5 more with 7.

**40. What waits for the main thread.** 137 kinds of work that a job puts off: start combat, attach a model, equip, change physics. `TaskUnpackFunc` (12.8 KB) has one call for each. Beside them, things that are deleted later.
- Proof: C1: queue one of each kind, with its call replaced, and compare order and values. In Rust: `Drop` for deleting, and for the rest the lists of requests in `Engine`. Do not port 137 functions: each slice that owns the work adds its request.
- 13 functions stand alone, such as `DDQueueCollection::DDQueueCollection` 0x140d28ae0, `CleanupQueue::HasItems` 0x140d2f480, `CleanupQueue::HasItems` 0x140d2f500, `CleanupQueue::ItemCount` 0x140d2ff50, `CleanupQueue::ItemCount` 0x140d2ffc0.
- Longest: `TaskQueueInterface::TaskUnpackFunc` 12,816 bytes, `TaskQueueInterface::QueueCellTransformChildTask` 747 bytes, `CleanupQueue::PostCleanup` 523 bytes.
- Original files, with rows left: misc/taskqueueinterface 146; misc/deferreddeleter 143; bssystem/ideferreddeleter 2.

**41. Files, archives and threads.** Find, open, read, unpack, cache, wait.
- Proof: Nothing to port. `f4_platform::files` and `f4_formats::archive` answer all of it, and Rust has threads. One thing to prove once: which of two files wins (loose, later archive), which `files.rs` does for archives.
- 70 functions stand alone, such as `FilePathUtilities::Join` 0x141b456b0, `FilePathUtilities::SplitExt` 0x141b458a0, `FilePathUtilities::NormPath` 0x141b459d0, `FindLastSlash` 0x141b45e10, `BSSystemFileStreamer::Streamer::Schedule` 0x141b4def0.
- Longest: `BSSystemFileStreamer::Streamer::RunControl` 2,154 bytes, `BSSystemFileStreamer::Streamer::Enable` 1,516 bytes, `BSResource::Archive2::Manager::RegisterBSA` 1,417 bytes.
- Original files, with rows left: bsresource/bsresourcearchive2 98; bsresource/bsresource 95; bssystem/bssystemfilestreamer 74; bsresource/bsresourceloosefiles 68; bssystem/archive 43; bssystem/bsfile 34; bsresource/bsresourceentrydb 31; bsresource/bsresourcememoryfiles 28; bssystemutilities/bssavedatasystemutility 28; bsresource/bsresourcecachedrive 26; bssystem/win32/bssystemfile_win32 23; bssystemutilities/bsgamedatasystemutility 18; bssystemutilities/bssystemutility 16; bsresource/bsresourcestream 15; and 42 more with 161.

**42. Libraries and leftovers.** zlib, the C library, NvAPI. Closed here, but for a blend of poses (`hkaBlender`, for H2), a clock, and two registrations of NetImmerse.

### E. Waits for a decision


| # | Slice | Real | Left | KB | Files of ours | Needs first | Who |
|---:|---|---:|---:|---:|---|---|---|
| 43 | **The Flash player** (`flash`) | 8,281 | 17,533 | 2,542 | - | `1-ruffle` | `1-ruffle` |
| 44 | **The Pip-Boy on a phone** (`phone`) | 35 | 65 | 5 | `f4-ui`: `companion.rs` | Pip-Boy | - |
| 45 | **Videos** (`videos`) | 38 | 56 | 8 | - | a decoder | - |

**43. The Flash player.** Scaleform with expat, libpng and PCRE, which nothing else uses. Its parts are below.
- Proof: C1 (`f4_oracle::scaleform`), if it is ported at all.

**44. The Pip-Boy on a phone.** Be found in the network, connect, send what the Pip-Boy shows.
- Proof: C1 for the bytes that are sent. The app of 2015 is needed to try it.
- 1 functions stand alone, such as `BSCompanionSocket::BSCompanionSocket` 0x141b0cf80.
- Longest: `BSCompanionAutodiscover::RespondToRequest` 391 bytes, `BSCompanionConnection::SendRoutine` 353 bytes, `BSCompanionConnection::Receive` 301 bytes.
- Original files, with rows left: bscompanion/bscompanionconnection 24; bscompanion/bscompanionsocket 10; bscompanion/bscompaniondirectconnection 8; bscompanion/bscompanionautodiscover 7; bscompanion/bsbytebuffer 6; bscompanion/bscompanionthread 4; bscompanion/bscompaniondirectlistener 3; bscompanion/bsbinaryserializer 2; bscompanion/bscompanionilistener 1.

**45. Videos.** Play Bink files, as background and in a list.
- Proof: None without a decoder. HANDOFF.md says to skip videos until there is one.
- 3 functions stand alone, such as `Movie::AppendSuffixToFilename` 0x1424839f0, `Round_up_to_next_2_power` 0x142485a10, `Movie::GetPreloadSizeLimit` 0x142483af0.
- Longest: `Open_RAD_3D_image_pow2` 1,933 bytes, `Blit_RAD_3D_image_pow2` 930 bytes, `Movie::OpenBink` 506 bytes.
- Original files, with rows left: bsmovie/movieplayer 22; bsmovie/win32/movieplayer_win32 18; misc/bgsmovieplayer 16.

### The Flash player

| Part | Open | Marked | Made | Small | Real | KB |
|---|---:|---:|---:|---:|---:|---:|
| Memory, strings, files | 2,073 | 406 | 130 | 203 | 1,074 | 246 |
| Runs ActionScript | 3,353 | 296 | 162 | 375 | 1,049 | 381 |
| Classes that movies can use | 5,627 | 163 | 2,368 | 628 | 2,449 | 576 |
| Movies, text fields, loading, the values that the game sees | 2,273 | 259 | 217 | 481 | 1,313 | 397 |
| Draws shapes, text and filters | 3,196 | 341 | 363 | 633 | 1,809 | 657 |
| Draws with Direct3D | 2,010 | 21 | 1,830 | 25 | 130 | 53 |
| XML for ActionScript (expat) | 258 | 13 | 0 | 17 | 228 | 81 |
| Regular expressions (PCRE) | 32 | 0 | 0 | 0 | 32 | 73 |
| Pictures (libpng) | 246 | 36 | 0 | 12 | 198 | 78 |

If Ruffle runs the menus (M8.1, `1-ruffle`), all of it is closed at once as `crate ruffle`, but for what the game's own side calls: `GFx::Value` and its interface, which `f4_ui::Movie` answers. If Scaleform is ported, it needs a map of its own, and this table is where that begins: about 8,300 functions, more than all other slices here together. So nothing was cut here. Expat, libpng and PCRE are called by nothing else; one function of libpng is filed under `bsmovie`.


## 5. What the game does in each frame

`Main::OnIdle` (0x140d38e60) is the frame. While time goes on, it wakes a second thread that runs ten lists of jobs, one after the other (`JobListManager::ServingThread`), and meanwhile prepares and draws the picture of the frame before. The lists are tables of data in the executable, which `Stage` in `f4_game::stage` already follows.

### While time goes on

The main thread, in order:

1. Load a cell for a player who was moved, and hold the picture still if the meshes of a new cell are not there yet.
2. Work of saves that waits, then `PlayerCharacter::UpdateMainThread`.
3. The calendar goes on. Old sounds of impacts are forgotten.
4. **Wake the jobs.**
5. Ask which cells can be seen (Umbra), image space, timers of shaders, splatter on the screen.
6. Look whether the player is over another cell, and load its surroundings (`TES::UpdateCurrentGridCell`).
7. Decals, field of view, culling of rooms, and the order of nearby actors for shadows and plants.
8. `Main::Swap`: draw the world, then the menus.
9. **Wait for the jobs.** Then commands from the console, plants that bend, and the end of NvFlex.

The jobs beside it, with the stage of ours:

| Stage of ours | List of the original | Jobs in order | What they call |
|---|---|---|---|
| none | `DuringMainRenderJobList` | OkToRender; cleanup of faces, models, land, effects; side by side: of movies, lips, visibility, animations, materials; textures; JobListEnd | Only memory, except the last: `Workshop::Update` and `UpdateOffline`, **the settlements**, and the check whether memory is short |
| `Actors`, `Menus` | `ActorUpdateJobList`, filled at the end of the frame before | Each near actor; then combat of each fighter; animated things in cells; UI | `ProcessLists::QueueActorProcesses`, `CombatManager::QueueCombatJobs`, `TES::UpdateCellAnimations`. UI: input of menus, Pip-Boy, `UI::ProcessMessages`, `UI::AdvanceMenus` |
| `Minds` | `AfterActorUpdateJobList`, up to its signal | CombatManager; MiddleHighProcessLists; LowProcessLists with two helpers; TextureUpdate; VMUpdate | `CombatManager::Update`, `ProcessLists::UpdateProcessLists`, `UpdateLowList`, `GameVM::Update`, which turns waiting script work into jobs |
| `Senses` | the same, between signal and sync, side by side | SerializePipboyChanges; MovementAvoidBox; NonActorMagicCaster; HazardManager; RagdollAnim; WaterAudio; Detection; AutoAim_PickRef; ClonePools; Destructible | `DetectionManager::RunDetection`, `PlayerCharacter::UpdatePickRef`, `Hazard::Manager::Update`, `BGSDestructibleObjectForm::UpdateDestructibleObjects` and so on |
| `Plans` | the same, after the sync | LowMovementMessages; QuestsForEvents; ScriptClear; PathUpdates; AvoidanceManager; PlayerCharacterUpdateTimers; UpdateNearbyMapMarkers | `BGSStoryTeller::FindQuestsForEventsAndUpdate`; `DynamicNavmesh::Update`, `NavMeshObstacleManager::Update`, `BSPathManager::Update`, in this order; `MovementAvoidanceManager::Update` |
| `Physics` | `RagdollVelocityJobList` | Velocity of each ragdoll; UpdatePhysicsWorld | Contacts of ragdolls, `BGSWaterCollisionManager::Update`, changes that wait, then the step of the world |
| `Scripts` | `AfterPhysicsJobList` | The jobs that VMUpdate made; WaitDFComposite | The script machine, for as long as the settings allow |
| `Placement` | `Composite/AlphaRenderJobList` | ApplyActorFootIKResults; AudioUpdate; QueuedDetection; UpdateHUDDataModel; FillDynamicJobs; CellAttachJobs; RepopulatePipboyItemCards; JobListEnd | `BSMusicManager::Update`, `TESAudio::DoUpdates`; `GameUIModel::UpdateDataModels`. The last is `Main::OnIdle_AI`: who comes nearer, queues of greetings |
| `Streaming` | `PostMainRenderJobList` | UpdatePartialBGSTerrainManager; IO; Garbage; side by side: VMRenderSafe, PostSwap; NonRendersafeAI; BreakableFXManager; script work after the picture; ProcessListsRemoveStaleHandles | `BGSTerrainManager::Update`, `IOManager::UpdateQueue`, eyes and faces (PostSwap), `TES::RunReferenceMovement`, then work that waits (slice 40), `BGSStoryEventManager::ProcessEvents`, explosions, grass |
| `Streaming` | `CellAttachJobList` | Each model that goes into a cell; CellAttachJobListEnd | `TESObjectCELL::PerformQueuedChildAttaches` |
| `Surroundings` | `DynamicJobList` | Sky; animations after the picture; answers to rays; side by side: cells that wait; then particles; cloth; DynamicJobListEnd | `Sky::Update`, `CELLJobs::BuildParticleUpdateJobList`. The end waits for four lists, runs work that waits (slice 40) and **measures the time of the next frame** |
| `Effects` | `PostAllRenderJobList` | RunDeferredHavokPhysicsCommands; Dismemberments; side by side: TESAnim, Trees, AnimationObjects; then global effects, magic effects, AnimsAndEffects | `BGSDismembermentManager`, `Projectile::Manager::Update` with TESAnim, `ProcessLists::UpdateGlobalEffects`, `UpdateMagicEffects` |
| `Begin`, `Controls`, of the next frame | the last job of that list | `StartOfFrameUpdate`, `ActorAndCellUpdates` | Another cell if the player left theirs; scenes, formations; input; `Main::OnIdle_UpdatePlayer`; cloth of the player |
| `Picture` | `Main::Swap` on the main thread | | Draws what the frame before left |

The calendar belongs to `Begin`, though the main thread does it.

### While a menu stops the time

No job runs. `OnIdle` does this itself, in an order of its own:

1. Time, `StartOfFrameUpdate`.
2. The steps 1, 2 and 5 of the list above, without the player's movement.
3. Events for stories, quests that start for them, `GameVM::Update` and `UpdateTasklets` with a time of 0, `CombatManager::UpdateMainThread`, magic of the player with a time of 0, files.
4. Input, and what the HUD shows.
5. Things are deleted that wait for it.
6. The picture.
7. **Menus, after the picture**: their input, Pip-Boy, messages, `UI::AdvanceMenus`.
8. Music and sounds, paths, script work after the picture, and work that waits, with half of its time (slice 40). In the menu for looks, the face too.

The console can make a third state (`bFreezeTime`): no menu, but no time either. Then the same happens without step 1, and the player is updated only if the camera flies freely.

### What follows from it

- **Settlements** (`Workshop::Update`) have no stage. They run in the first list, before the actors. `Begin` is the closest one. This matters to `2-settlements`.
- **While paused, `Stage::Minds` runs in ours.** In the original only quests, scripts and the main part of combat do; nobody decides anything. Jobs of that stage have to look at `Pace`, as its comment allows.
- **While paused, menus come after the picture** in the original, and before it in ours. One sees a menu one frame earlier here. That is free to differ.
- **Input of the player** is read at the end of a frame in the original, and at the beginning here, so it is one frame younger.
- `Pace` has no third state for the console. DECISIONS.md left that open on purpose.
- Work that waits for the main thread runs at two places in each frame, `NonRendersafeAI` and `DynamicJobListEnd`, and not only once. Who ports a kind of it has to know between which stages it ran.


## 6. Rules for the ledger

As in `2-ai-map.md`, every rule looks at the machine code, together with the real name from the program database. A name alone never closes a row. Registers are followed through each function, so a rule knows whether memory that is written belongs to the object, the stack or something else.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| unreached | `dropped` | 4,668 | Nothing leads to it from the entry, the tables that run before `WinMain`, handlers for exceptions or exports. Functions and data with a name are the nodes. An edge is an operand of an instruction, an address in data, or four bytes that could be the end of a call, a jump or an address, wherever they are. Not an edge: numbers that unwind the stack, the middle of another instruction, text |
| lost | `dropped` | 41 | The same, if one takes away what is `dropped` |
| copy | `merged` | 1,086 | From the same line of the original source (or, without a line, the same member of the same template) as another open function of these ledgers, and the same code. Allowed to differ: tables of virtual functions, static data of a class with the same name, and a call to the method with the same name of another class, which keeps its own row |
| delete | `generated` | 849 | "Deleting destructors" that only do what the next rule allows |
| destroy | `generated` | 176 | Destructors that only call others, free memory, count down references, and set zeros or a table of functions in the object itself |
| exit | `generated` | 368 | What is handed to `atexit`, with the same conditions. Globals may be set to zero, as the program ends |
| start | `generated` | 288 | Start-up code that only makes an empty list, a lock or a name, or names a class for `NiRTTI` |
| create | `generated` | 68 | `Create` of a factory: allocate, then call a constructor or write zeros |
| container | `generated` | 298 | Members of arrays, hash tables, arenas and smart pointers, without functions given by the caller and without any number that is not zero, calling nothing but the like |
| libraries | `crate`, `dropped` | 98 | zlib, the C library, NvAPI and the timers of section 3. They were not sampled: all were read by name and place |
| header | `generated` | 2 | Two angles (`DEG_…`) that the rule of M1 about headers missed |

A row that is `merged` names one that is still `todo`. Whoever ports that one ports all its copies. Rows that a branch of another task changes were left out, and so were copies of them.

**What stays `todo` although it looks the same:** destructors that do something (leave a list, stop a sound, take a task back); everything that stores or loads a number that is not zero; start-up code that registers something with a number or a name, as the 46 effects of magic and the agents of walking do; and walks with a function of the caller.

### How the rules were checked

For each rule 50 random rows were drawn and read: all calls and every write to memory, for copies each difference to the other function, and for `unreached` every place in the file whose bytes could name the function. Another 50 were drawn when the rule was final. **All rows were right, in the first samples too**, so no rule was changed for a mistake in a sample. What changed between the samples and after them:

- `unreached` came after the first samples of the others and took rows from them, so the second ones are from fewer rows.
- `unreached` itself was wrong before its first sample: the tables that run before `WinMain` have names of their own, and were not seen as a beginning. That was found by comparing its rows with a scan of each byte. Then 1,200 rows came back to life. A third sample includes the Flash player.
- After the last samples, branches of other tasks closed more rows, mostly of `bsaudio` and the magic items, and the list of zlib and the C library came. So some addresses below now belong to them, and not to the rule that they were drawn for.

`lost` has 41 rows here. 122 were read, as the rule found more before `1-drops2` was taken into account. `merged.py` compared the machine code of all 1,086 merged rows once more: all are the same but for addresses.

**Limits.** An address that is computed while the game runs would not be seen. `1-drops` looked for such places in the source of its folders and found none; this task did not look. F4SE plugins may call a function that the game itself cannot reach. The survey of M11.0 will name these, and the reason in the ledger is easy to find.

### Samples

Addresses without the leading `0x`.
**unreached**

- first: 14003f8c0 14006bdd0 14008b5c0 140097000 1400a2f10 1400a32b0 1400a63b0 1401013f0 14012ca40 140281590 14028ec70 140298b40 14076be00 1407769c0 14078c5b0 1407b2190 1407c61e0 140c59570 140ca9db0 140cae320 140cb8ad0 140cec200 140cfc320 140d0ba20 140d0ffd0 140d356a0 140d4cc70 140d56170 141ae2ff0 141b529e0 141b6caa0 141b8c070 1424c5240 1424ca750 142510020 142518cc0 1425478f0 14254e560 142590bb0 142590f30 1425910b0 142591430 1425be3b0 1425dfff0 1425e6300 142929220 14293a830 142b554c0 142bdc660 142c055b0
- second: 1400a2b40 1400bb630 1400bcf80 1400ecd90 140120bb0 140129820 1406556f0 14065e880 140665a10 14073c0c0 1407703e0 14078ed80 140792ab0 1407ab1c0 1407cb5b0 140c4da80 140c59b00 140c927c0 140c94230 140c9b6f0 140caa200 140cbb930 140cf31d0 140cf9100 140d09800 140d2c980 140d6a6f0 1414851f0 141accac0 141ae4c40 141b0a450 141b60a00 141b8ae90 141b8b970 1424ba7b0 1424f2550 14250c530 142548990 142563330 1425e7cb0 1425f8280 142929160 1429436d0 142970ed0 142a96d90 142a9f010 142b44300 142bbe4e0 142bd81d0 142c05590
- final, with the Flash player: 14009a9c0 1400a6170 140100d70 140108650 140121280 140295870 140296600 140755980 1407ba400 1407cb5b0 1407ce640 1407fe360 14082e270 140c5a3f0 140cb2910 140d252d0 140d2e6e0 140d42bb0 14148c380 141ae2080 141b88c00 142181ca0 1421b19d0 14223cad0 142244850 142249da0 142265780 1422e2ed0 14232f850 1423e7e20 1423eb190 1423f0df0 1423ff550 1424047a0 1424887d0 1424f9e90 1425326a0 142539ef0 14254f330 142554df0 1425af9a0 1425be3f0 1425f89f0 14261b9b0 142622600 142928f60 14292a4f0 142b44ec0 142c01720 142c058d0

**copy**

- first: 14006bb60 14007e450 1400ee4d0 140101970 140103360 140103740 1401046b0 140292e80 14073a640 14074d280 1407664d0 1407822d0 1407f3830 1407fb230 140827560 140c56f10 140c57de0 140c599e0 140c82140 140c98530 140cda2c0 140d08540 140d35290 140d42bb0 140d54e30 141ad9bc0 141ae5850 141ae8e70 141aecc90 141af8d50 142497260 1424e5bd0 1424feb40 1424fed40 142579250 1425875b0 14258ae10 142590f70 1425968e0 1425a5da0 1425c0270 1425c08f0 1425ce240 1425d3b70 1425d7bd0 1425d7fe0 142b71a90 142bbe270 142bc0380 142bd5c40
- final: 140103ee0 14010b3d0 140282440 140698860 140738b30 140797ff0 1407a6b10 1407c9e30 140827fa0 140c9e710 140cd3980 140cd9720 140d27640 140d2bf70 140d2fe90 140d32960 140d52950 14148ecb0 14149eb50 141ae56b0 141ae9a80 141b7c730 14248c1f0 1424d6010 142517da0 1425701c0 142586d00 142586f60 14258cb80 142594df0 1425960f0 1425a5f00 1425b84d0 1425c1c30 1425caf20 1425cd2b0 1425ce000 1425ce1e0 1425d1570 1425d3180 1425d3a60 1425d5f50 1425d6500 1425d6f80 1425d7630 1425d82c0 1425d8690 1425db400 1425db5b0 1425dc880

**delete**

- first: 14007ad20 1400ae920 1400b0440 1400b05f0 1400d5f40 1400d63a0 1400d6500 1400d6740 1402833c0 14073d020 1407770a0 140779350 14078d320 140790260 1407947d0 140c59be0 140c997f0 140ccfbd0 140cf8880 140d044c0 140d2b130 140d2b2b0 140d2b570 140d673b0 140d67ae0 140d6ba60 14148cbf0 141b044f0 141b6ea80 142487e50 1424f7b80 1424f90c0 142501b40 14252f200 1425302b0 142536410 1425387d0 14253a0f0 14253e1f0 1425423bc 142547da0 14254e470 142551080 1425510d0 142554b70 142557610 142593d90 1425d5000 1425f3280 1428a33a0
- final: 1400af440 1400afb40 1400d6570 1400ecb20 140108be0 140733e80 14073d020 140774090 140779350 1407922d0 140796440 140797540 140799df0 1407cdc10 140c5af50 140c62c00 140c99f30 140caada0 140cf8c60 140d0e710 140d2b2b0 140d573f0 140d671d0 140d67630 140d67cc0 14148c760 14148caf0 141aed7d0 141b044f0 141b56450 141b810d0 14249a890 14249a980 1424f5940 142501cb0 14250bb80 142535ba0 142538fd0 14254e470 142550790 142566bb0 14257a150 142592f10 142593c00 142593cf0 1425bee40 1425d4d70 1425d5000 1425d52d0 1425dcdd0

**destroy**

- first: 14007f420 1400abf70 1400b8270 1400b8f70 1400ba550 1400bcae0 140124c70 14077e740 1407858b0 1407875d0 140790170 1407945b0 140c7d770 140d463d0 140d465e0 140d46e00 140d64f40 14148a030 14148a050 14148a280 14148a300 14148a490 141adec60 141aee0b0 141b1b2c0 141b48800 141b59630 141b62700 141b750e0 142499710 1424cc940 1424fc690 1424fd7d0 142501700 142528a50 142528ba0 1425337b0 142538a80 1425540c0 1425610b0 142567830 1425790d0 142590560 1425bd9d0 1425be210 1425be300 1425d36f0 1425d3820 14292d320 142935e00
- final: 1400b78e0 1400b8010 1400b8270 1400be080 1400eac10 140124870 140780030 14078d460 140790170 1407945b0 1408245e0 140c6c310 140c7cf30 140cce880 140cf8470 140d0dfa0 140d463d0 140d469a0 14148a230 14148a770 141adda50 141af8c80 141b09b80 141b0d480 141b47090 141b58f10 141b6ca10 141b6d1a0 141b750e0 141b806b0 141b88680 1424cc940 1424f0e40 1424f3b40 1424f5f60 1424f7ee0 142503a80 142510ea0 142520440 1425357d0 142536d40 14253a2f0 142567830 14257cc20 1425b18b0 1425be300 1425e6610 142928c90 14292d320 142935dc0

**exit**

- first: 142b543e0 142b545c0 142b556b0 142b56170 142b566c0 142b56940 142b61c00 142bbe210 142bbe350 142bbe570 142bbe5f0 142bd67d0 142bd6800 142bd6830 142bd6870 142bd68d0 142bd68e0 142bd7890 142bd7b10 142bd9190 142bd99b0 142bdc900 142bdc910 142bdc950 142bdca60 142bdcab0 142bdcae0 142bdcbd0 142bdcca0 142bfcbd0 142bfcd90 142bfce00 142bfde00 142bfebf0 142c01df0 142c022b0 142c025a0 142c026b0 142c03040 142c03050 142c032b0 142c03400 142c039d0 142c039f0 142c03cd0 142c03ce0 142c03e70 142c03e80 142c0bce0 142c0be30
- final: 142b55710 142b566c0 142b56a20 142b618c0 142bbda20 142bbe150 142bbe600 142bbe800 142bbeb50 142bbf220 142bbf330 142bbf590 142bc30b0 142bd67e0 142bd68d0 142bd68f0 142bd7ad0 142bd7be0 142bd91c0 142bd9220 142bd99b0 142bdc900 142bdc920 142bdc960 142bdc9a0 142bdca10 142bdcac0 142bdcb00 142bdcca0 142bdcd80 142bdcfa0 142bfcd80 142bfde00 142bfdef0 142bfdf60 142c01d70 142c021a0 142c021b0 142c022f0 142c025b0 142c02760 142c027c0 142c02cf0 142c031f0 142c03430 142c03620 142c03650 142c03cb0 142c03e90 142c0bde0

**start**

- first: 1429a5f10 1429a61f0 1429a9980 1429a9ab0 1429a9ac0 1429a9ad0 142a64070 142a67470 142a674e0 142a674f0 142a682b0 142a69930 142a69e40 142a95120 142a96930 142a971a0 142a971c0 142a97d70 142a97f10 142a97f60 142a99740 142a998c0 142a99b00 142a9b470 142a9bc10 142a9e350 142a9f5a0 142a9f5b0 142a9f5f0 142aa41a0 142aa41d0 142aa4260 142aa42a0 142aa42e0 142aa4300 142aa4350 142aa43b0 142aa4430 142aa4740 142aeb4c0 142aebdc0 142aec0a0 142aec170 142aec7d0 142af5570 142b398d0 142b3aaa0 142b3c8c0 142b3cb00 142b3cb10
- final: 1429a9aa0 1429a9ac0 1429bebd0 142a63d20 142a67320 142a67470 142a699c0 142a69c00 142a69c30 142a69c90 142a69cf0 142a69d50 142a69db0 142a69e40 142a97d50 142a99730 142a99750 142a99970 142a99980 142a99b00 142a9c450 142a9e580 142a9e9f0 142a9f5f0 142aa1cf0 142aa1ee0 142aa2010 142aa3e80 142aa41a0 142aa4250 142aa4290 142aa4310 142aa4350 142aa4390 142aa4400 142aa4410 142aa4760 142aa4780 142aebd90 142aebe00 142aebef0 142aebf30 142aec1b0 142aec220 142aec7a0 142aee5e0 142b398d0 142b3aaa0 142b3c8c0 142b3d100

**create**

- first: 14007d0c0 140282210 14072ef10 14072ef90 14072f010 140733ee0 14073d3a0 14077b9f0 14078ee70 140791d60 140794b50 140796540 1407976b0 1407f1cd0 140c76c50 140c82a90 140c87cb0 141af3500 1424a35d0 1424c3a80 1424e9210 1424f9280 1425020a0 142503570 14250c060 14252f4b0 142530510 142530580 1425305f0 142536ca0 142538450 142539140 14253a1b0 14253e940 14253faf0 1425425f0 142543ac0 142546900 1425479a0 142547ea0 142548400 142548a40 142548f30 14254acf0 14254d0c0 14254f3e0 1425508e0 142551230 142553f10 142555160
- final: 140282210 1402834e0 14028c0f0 14072ee90 14072ef90 140738600 14073d3a0 14077b9f0 14078ee70 140791d60 140793bf0 140794b50 140796540 1407976b0 1407f16c0 1407f1cd0 1407f7900 140c76c50 140c82a90 140c87cb0 141af3500 1424a35d0 1424e9210 1424f7cb0 1424f9280 1425020a0 14250c060 14252f4b0 142530510 142530580 142535670 142536580 142536ca0 142538450 142538970 142539140 14253a1b0 14253e940 14253faf0 1425425f0 142543ac0 1425479a0 142547ea0 142548f30 14254e620 14254f3e0 142551230 142553f10 142555080 1425550f0

**container**

- first: 140046a20 1400b3420 1400ed9a0 140106a20 1401091f0 140109a50 140136d80 1402bc4b0 1402bd210 1402bdb00 140656ee0 140697200 140746130 140783b10 1407991a0 1407aad40 1407b38d0 1407b4e00 1407b70f0 1407bda30 1407cd680 1407e5380 1407f38f0 140c9a990 140c9bc60 140cba1a0 140cf9100 140d057b0 140d2da90 140d2dd10 140d34b20 141add7a0 141adf3c0 141ae2120 141ae2e80 141ae4740 141ae48c0 141af9870 141b46410 141b765c0 141b8e0b0 142488050 1424bd240 1424d3150 1424e4a70 1424e5050 1424f1180 14252db00 1425465b0 1425a6850
- final: 1400eed40 140106ae0 140109a90 140128110 140136d80 1402822f0 1402bf190 1407455b0 1407455f0 140746130 140746240 140746340 140746f70 140753bd0 140774e00 140783c10 140787700 140797470 1407bc8d0 1407f7c50 140c5e7e0 140c9af50 140cb98d0 140cd1ea0 140cd1fa0 140cd2000 140cf8fa0 140cfea30 140d06210 140d0f750 140d28f30 140d29330 140d297c0 141add700 141adddf0 141ae2e80 141ae4570 141aff7a0 141b04870 141b4baa0 141b516c0 141b822d0 141b8b6a0 1424a3370 1424baee0 1424e3730 1424ef550 14251ea20 14255a9a0 142571e20

### For `DECISIONS.md`

> **Bulk rules for everything else (7,942 rows).** The rules of the AI's map hold for the other folders too. One is new: a function is `dropped` if nothing leads to it, where an address counts only if an instruction or data can hold it. Numbers for unwinding the stack and the middle of other instructions do not. The first rule of M1 counted both.

## Records

- **Marked** with `cargo xtask mark -`, from a list with 263 lines that `marks.py` writes: `dropped` with four reasons, `crate flate2`, `crate std`, `generated`, and `merged <address> <copies>...`. The ledger has the result, row by row.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`.
- **Tools** are on the branch `claude/2-map-rest` of the private repository, in `tools/reading/map/`, with a README.

## Not tested, and open

- No function of the executable was called. Which functions stand alone follows from their code.
- The numbers "real" and "left" follow from rules, not from reading. About 950 rows were read for the samples, and few others.
- The order of a frame was read in the machine code and in the tables of jobs. Nobody watched it run.
- The sizes of slices are estimates.

Questions for the owner:

1. **The Pip-Boy app for phones** (slice 44): is it wanted? If not, 65 rows here and the Pip-Boy's side of it in `game-interface` can be dropped.
2. **Videos** (slice 45) wait for a decoder for Bink. Should somebody look for one again, or is the program to go on without?

Questions for whoever plans:

1. Should the other maps take the rule `unreached` too? It would close some 14,800 rows more, above all in `shared-tesforms`, Havok and `game-interface`.
2. Is `f4-navigation` the right place for walking? The alternative is `f4-ai`, whose slices 8 and 9 join it with actors.

## Slices that should follow

**16 (`walk-speeds`)**, as it has the strongest proof and three slices wait for it; **17 (`sky`)**, which is half done; **18 (`json`)**, which is short and closes 299 rows. Then 19, 20 and 21.


## Appendix: rows of `Main` and `TES`

They belong to several slices, sorted by what a function is about. Each row left open, without the leading `0x14`:

- **5 start** (55): d35930 d35c10 d35e60 d360a0 d36d50 d36e50 d37830 d379e0 d37db0 d38b40 d38de0 d3b7a0 d3b7d0 d3b800 d3c220 d3c330 d3c380 d3c5a0 d3c770 d3c810 d3ce10 d3d1b0 d3dc10 d3e1c0 d3e620 d3e7d0 d3e910 d3ef60 d3eff0 d3f5c0 d3f900 d3fd10 d3fd60 d400c0 d40170 d40190 d421c0 d42310 d424d0 d45140 d451c0 d45280 d45490 d45750 d45920 d45af0 d45ed0 d48510 d4a130 d4ac50 d4bc00 d53350 d53580 d535f0 d53d10
- **39 frame** (126): d38700 d38af0 d38e60 d397e0 d398c0 d39910 d399c0 d39a60 d39b30 d39c60 d39c70 d39d50 d39db0 d39e00 d39e40 d3a090 d3a0a0 d3a330 d3a560 d3a5a0 d3a9c0 d3b4e0 d3b5c0 d3b790 d3bef0 d3bf50 d3c120 d3c320 d3c6b0 d3c8b0 d3c920 d3ca30 d3ca50 d3ca70 d3cb80 d3cb90 d3cba0 d3cbb0 d3cbc0 d3cbd0 d3cbe0 d3d590 d3e270 d3e480 d3e560 d3e590 d40840 d40910 d40c00 d40c10 d40d70 d40db0 d40eb0 d41170 d41330 d414f0 d41ab0 d42520 d42580 d43060 d43440 d43890 d43940 d43a50 d44f70 d467d0 d478b0 d47d80 d47e40 d47f60 d480d0 d48380 d48da0 d48e40 d4a270 d4aba0 d4ae10 d4b150 d4b600 d4b8e0 d4bdf0 d4bfb0 d4c240 d4c490 d4cce0 d4ce00 d4ce70 d4ce90 d4cf60 d4d170 d4d320 d51590 d515e0 d516d0 d51730 d51810 d51870 d51970 d519e0 d51a50 d51ac0 d51b30 d51b90 d51bd0 d51c30 d51c70 d51cd0 d52290 d52f40 d534e0 d536c0 d53720 2a9f580 2a9f600 2a9f6b0 2a9f720 2aa0b20 2bd98f0 2bd9910 2bd9930 2bd9950 2bd9970 2bd9990 2bd99c0 2bdb350 2bdbfe0
- **4 cells** (132): f4420 f45a0 f45c0 f4670 f46d0 f4700 f4cc0 f52e0 f5320 f5350 f5370 f5600 f57c0 f5d60 f6590 f67c0 f68f0 f69f0 f6d40 f6e80 f6f50 f6fc0 f70a0 f7200 f72b0 f73a0 f73d0 f7450 f7a80 f7a90 f7d50 f8250 f89c0 f8a60 f8b00 f8c40 f8cd0 f8e70 f8ef0 f8fd0 f90e0 f9310 f9340 f9360 f9460 f9840 f9930 fa9e0 faac0 face0 fad80 fb020 fb180 fb360 fb9d0 fbb00 fbd00 fc0d0 fc340 fc380 fc5f0 fc840 fccb0 fcd40 fcd90 fce20 fcf00 fcf10 fcf20 fcf40 fd050 fd120 fd350 fd390 fd740 fd7b0 fd940 fd980 fdaf0 fdcc0 fdd90 fdfd0 fe060 fe0f0 fe130 fe760 fe9e0 feb60 fecc0 ff410 ff560 ff750 ff970 ffca0 100140 1001e0 100330 100430 100450 100500 100520 100670 100720 1007a0 1008b0 100a60 100b60 100da0 100dd0 100e00 100e90 100f60 102f80 106830 106db0 107000 108430 109740 109b20 109b50 10a8d0 10b270 10b3c0 10c210 10c390 10c510 10c740 10ced0 10d0b0 10d2d0 10d840 10d8c0
- **31 places** (63): f75a0 f9190 f95e0 f9630 f9750 f9900 f9fe0 fa0a0 fa190 fa240 fa2e0 fa3f0 fa880 fa9b0 faa70 fae30 fbe70 fbf80 fbfe0 fde60 fde70 fdf30 fead0 fec00 fec90 feca0 fed60 fee20 feec0 ff050 ff0c0 ff130 ff1d0 ff360 ff400 101110 103da0 104160 105ad0 105f20 106170 107360 107450 1075f0 1076a0 1077c0 107b20 107f50 1080e0 108300 109260 109d10 109f40 10a010 10ab80 10ac40 10b740 10bdf0 10caf0 10cc60 10d530 10d770 10d9d0
