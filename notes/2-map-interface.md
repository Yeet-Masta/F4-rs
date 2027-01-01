# 2-map-interface: a map of the menus, before anybody ports them

Nothing was ported, and there is no new dependency. `game-interface` had 9,763 open rows, `bsmenu` 734 and `game-dialogue` 70. This note says what they are, cuts them into 35 slices, and has the rules by which 5,596 rows were closed. It is made like `2-ai-map.md`.

| | `game-interface` | `bsmenu` | `game-dialogue` | All |
|---|---:|---:|---:|---:|
| Open before | 9,763 | 734 | 70 | 10,567 |
| `generated`: destructors, start-up code, factories, closures, containers | 3,293 | 167 | 5 | 3,465 |
| `merged`: copies of another instance of the same template | 1,907 | 21 | 13 | 1,941 |
| `dropped`: the shop of Bethesda.net, finding mods, and a reader for PNG | 190 | 0 | 0 | 190 |
| Open now | 4,373 | 546 | 52 | 4,971 |

**The 4,971 that are left are about 3,800 different functions with work to do.** The others are instances of one template, getters of a few bytes, and things of the compiler that no rule could prove.

What matters most for the plan:

- **Menus reach the rest of the game by name only.** The movie calls functions of `BGSCodeObj`, and the game sets variables and calls functions of the movie. All of these names must stay, as mods replace movies. They are texts in the executable: section 1 says where they are for each menu.
- **What the HUD finds out and what it draws are apart.** Models (`…Model::UpdateHUDModel`) look at the game and tell a value when it has changed. The parts that draw ask for a value once, when they are made, and then wait to be told. Some 130 types of events work like this, all with the same code. In Rust that is one generic type, and `hud-frame` (slice 9) writes it.
- **The Pip-Boy is a tree of named values** that eleven parts fill. The movie and the app for the phone both read it. So the parts can be ported and proven without a movie.
- **The list of items with the item's card is the piece that most others wait for** (slice 15): barter, the small list at a container, Pip-Boy, workbenches and settlements use it.
- **Rules belong into `f4-gameplay`, menus into `f4-ui`.** Trade, crafting, settlements, perks and dialogue have tasks of their own already (`2-crafting`, `2-settlements`, `2-progress`, `2-dialogue`). The slices here take the rules from there.
- **The names of functions are the real ones, and so are files and lines.** The owner's program database has the name of every open function here, and the line of four out of five. That is why the same source line could be used as evidence.


## 1. Groups

Columns: **open** rows before this task; **closed** by it; **made** are left, but still come from the compiler, containers or start-up code, and need only a look; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once in a slice. Open = closed + made + small + the rows behind "real".

| Group | Slices | Open | Closed | Made | Small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---|---|
| Foundation | 1, 2, 3, 4, 35 | 1,451 | 528 | 85 | 105 | 715 | `Scaleform`; `shared-tesforms`; `bsresource`; `bsdevices`; `bsgraphics` | HUD; Start, pause, load; Items; `game-ai`; Locks and terminals |
| Start, pause, load | 5, 6, 7, 8, 33 | 1,238 | 756 | 64 | 29 | 384 | Foundation; `Scaleform`; `shared-fileio`; `game-savegame`; `bssystemutilities` | `game-misc`; `game-script`; `game-ai`; `shared-tesforms`; HUD |
| HUD | 9, 10, 11, 12, 13, 14 | 3,209 | 2,165 | 66 | 73 | 678 | Foundation; `shared-ai`; `shared-tesforms`; `game-ai`; Items | `game-ai`; Start, pause, load; `shared-tesforms`; Items; `game-script` |
| Items | 15, 23, 24, 26 | 875 | 300 | 54 | 44 | 442 | `shared-misc`; `Scaleform`; Foundation; `shared-tesforms`; `shared-extradata` | Pip-Boy; HUD; Workbenches; Settlements; Start, pause, load |
| Pip-Boy | 17, 18, 19, 20, 21 | 1,734 | 1,078 | 25 | 46 | 560 | `Scaleform`; `shared-tesforms`; Foundation; `game-ai`; `shared-misc` | Items; Phone; `game-misc`; HUD; `shared-tesforms` |
| Dialogue | 16 | 97 | 27 | 1 | 8 | 61 | `game-ai`; Foundation; `shared-tesforms`; `shared-ai`; `game-savegame` | `shared-tesforms`; `game-ai`; `shared-extradata`; `game-savegame`; `shared-ai` |
| Locks and terminals | 22 | 222 | 84 | 13 | 7 | 111 | Foundation; `Scaleform`; `shared-tesforms`; `shared-extradata`; `shared-misc` | Items; `game-misc`; `game-ai` |
| Workbenches | 27, 28, 31 | 814 | 274 | 48 | 55 | 401 | `Scaleform`; `shared-tesforms`; `shared-misc`; `shared-extradata`; Foundation | The player's person; Foundation; HUD; `game-ai`; Settlements |
| Settlements | 29 | 199 | 81 | 8 | 4 | 99 | `shared-misc`; Foundation; `Scaleform`; `shared-tesforms`; Items | `bsscript`; `game-script`; `shared-misc`; `game-ai`; Items |
| V.A.T.S. | 30 | 198 | 78 | 14 | 4 | 96 | `game-ai`; Foundation; `shared-tesforms`; `shared-ai`; `Scaleform` | Foundation |
| The player's person | 25 | 185 | 74 | 5 | 10 | 95 | `Scaleform`; `game-misc`; Foundation; `game-ai`; `bsdevices` | Foundation; Settlements; `game-ai`; `bsdevices`; Pip-Boy |
| Console and tools | 32 | 162 | 61 | 11 | 10 | 79 | Foundation; `shared-tesforms`; `Scaleform`; `shared-extradata`; `shared-ai` | `shared-tesforms`; `game-misc`; Foundation; `shared-misc`; Items |
| Phone | 34 | 183 | 90 | 6 | 6 | 81 | `jsoncpp`; Pip-Boy; `bscompanion`; `shared-misc`; `game-ai` | `game-misc`; Pip-Boy |
| **All** | 1 to 35 | 10,567 | 5,596 | 400 | 401 | 3,802 | | |

Calls are direct ones in the machine code, from functions with work to do. Calls through tables of virtual functions are not seen, nor are memory, strings, locks and the C++ library. Names in code marks are ledgers.

What each is for:

- **Foundation.** Names of menus and modes, the stack of open menus, things inside of movies, keys, and what Scaleform itself needs.
- **Start, pause, load.** Main menu, pause with settings and saves, loading, questions, waiting, mods.
- **HUD.** What is shown while one plays.
- **Items.** Lists of things, containers, trade, favorites, books, and the models that turn in front of a menu.
- **Pip-Boy.** Its data, its pages, the arm.
- **Dialogue.** The four answers, and who talks to the player now.
- **Locks and terminals.** With the game of hacking.
- **Workbenches.** Weapons, armor, cooking, power armor, robots.
- **Settlements.** Building, and supply lines.
- **V.A.T.S.** Its menu: targets, parts, actions in a row.
- **The player's person.** Perks, SPECIAL, the face.
- **Console and tools.** The console, and text for who made the game.
- **Phone.** The Pip-Boy on a second screen.

### How rows were sorted

A row belongs to the slice of its original file, with all variants of it (`X.cpp`, `X.f4.cpp`, `X/`). One exception: the templates of events (classes `BSTEventSource`, `BSTEventSink`, `BSTGlobalEvent`, `BSTValueEvent…`, `BSTValueRequestEvent`, `BSTSingletonSDM…`) all belong to `hud-frame`, wherever the linker kept them. All 10,567 rows are in exactly one slice.

Some files hold helpers from headers that the whole game uses, only because the linker kept the copy there. Let the first slice that needs one take it.

### How a menu lives

From `UI::ProcessMessages` (0x142042430), read in the C++ and not run:

1. Once per frame the stack is sorted by depth, and each **registered** menu may run a function of its own, whether it is open or not. V.A.T.S. uses this.
2. Then messages are handled in order, in at most 16 rounds, as menus send new ones while they work. `TopMenu` stands for whatever is on top.
3. **Show:** the menu is made if it does not exist yet, and gets the message. If it answers "ignore", it does not open. Otherwise its features count from now on, its contexts of keys are added, and everybody is told. A menu that is open already gets "show again".
4. **Hide:** the menu may refuse here too. When it goes, all is taken back in the same order, and its movie is let go unless it stays in memory.
5. **Anything else** goes to the menu, and then to those below it until one takes it, or until one that lets nothing through. What the player does goes on all the same.
6. At the end the menu on top is told that time goes on.

Four things in there have no place in `f4_ui::Features` and `MenuKind` yet. They are shared types, so this is for whoever owns them, at the latest in slice 2: **the context of keys** that a menu adds (`IMenu::eInputContext`), **that it lets nothing through to those below** (flag 0x10), **that it is told about the time when it is on top** (flag 0x100), and **that keys for walking count as directions** (flag 0x8000000, by its counter's name). Flags for the processor of consoles, memory of Scaleform's drawing and the phone are not needed.

### Each menu

How many names its movie can call, with the function that has them, and who else sends it messages, which open or close it. Found in the machine code: whoever names the menu and adds a message. A name that comes in as a parameter is not seen.

| Menu | Functions for its movie | Who else sends it messages | Slice |
|---|---|---|---:|
| BarterMenu | 17, in 0x140b0a880 (`ContainerMenuBase`) | itself only | 24 |
| BookMenu | 1, in 0x141258550 | `PipboyManager::ProcessLoweringReason` | 23 |
| ButtonBarMenu | none of its own | itself only | 3 |
| Console | 2, in 0x14125b370 | `RunBatch` | 32 |
| ContainerMenu | 17, in 0x140b0a880 (`ContainerMenuBase`) | `HUDQuickContainerDataModel::ProcessEvent` | 15 |
| CookingMenu | 28, in 0x140b19360 (`ExamineMenu`) | `UIUtils::ShowCraftingMenu` | 27 |
| CreditsMenu | 3, in 0x14126a460 | `MainMenu::Call` | 6 |
| CursorMenu | none of its own | `IMenu::RefreshPlatform`, `UI::RefreshCursor` | 2 |
| DialogueMenu | 3, in 0x14126ba80 | `MultiActivateManager::ProcessEvent` | 16 |
| ExamineConfirmMenu | 2, in 0x140b14f90 | `ExamineMenu::AdvanceMovie` | 27 |
| ExamineMenu | 28, in 0x140b19360 | `UIUtils::ShowCraftingMenu` | 28 |
| FaderMenu | 1, in 0x14126d9b0 | `MenuControls::ForcePauseGame`, `SendUIMessage::SetImmediateWhiteFullFade`, `SendUIMessage::StartLoadingScreenFade`, `TES::HideLoadingMenu` | 7 |
| FavoritesMenu | 3, in 0x141271db0 | `ActorEquipManager::UseObject`, `PauseMenu::TogglePauseMenu` | 23 |
| GenericMenu | 3, in 0x140b335f0 | itself only | 8 |
| HUDMenu | 2, in 0x1412792f0 | `SendHUDMessage::CloseHUD`, `SendHUDMessage::ShowHUD`, `VATSMenuPrivate::VatsMenuObj::RefreshActionPoint`, `GenerateHUDMessage` | 9 |
| LevelUpMenu | 10, in 0x140b38800 | itself only | 25 |
| LoadingMenu | 1, in 0x141297ae0 | `MessageMenuManager::ShowMessages`, `SystemUtilityEventNotificationCallback`, `UI::DisplayLoadingText` | 7 |
| LockpickingMenu | none of its own | itself only | 22 |
| LooksMenu | 39, in 0x140b3ef70 | itself only | 25 |
| MainMenu | 12, in 0x1412a06c0 | `PauseMenu::Call`, `PauseMenu::ProcessMessage`, `SystemUtilityEventNotificationCallback`, `TES::HideLoadingMenu` | 6 |
| MessageBoxMenu | 2, in 0x1412ade40 | `MessageMenuManager::ShowMessages`, `TerminalMenu::OnButtonEventRelease` | 8 |
| MultiActivateMenu | 2, in 0x140b7ba10 | `MultiActivateManager::ProcessEvent` | 8 |
| PauseMenu | 5, in 0x140b7f630 | `MenuControls::ForcePauseGame`, `SystemUtilityEventNotificationCallback`, `TES::HideLoadingMenu` | 5 |
| PipboyHolotapeMenu | 17, in 0x140b82720 (`HolotapeMenu`) | `HolotapeMenu::ShowHolotapeInPipboy`, `PipboyManager::OnPipboyOpened`, `PipboyManager::PlayPipboyLoadHolotapeAnim` | 23 |
| PipboyMenu | 39, in 0x140b93d30 | `PipboyHolotapeMenu::ProcessCancel`, `PipboyManager::OnPipboyOpenAnim`, `PipboyManager::OnPipboyOpened`, `PipboyManager::ProcessLoweringReason` | 17 |
| PlayBinkMenu | none of its own | itself only | 7 |
| PowerArmorHUDMenu | none of its own | `PowerArmorGeometry::UpdatePowerArmorHUD` | 9 |
| PowerArmorModMenu | 28, in 0x140b19360 (`ExamineMenu`) | `UIUtils::ShowCraftingMenu` | 27 |
| PromptMenu | 1, in 0x140ba91d0 | `WorkshopMenu::WorkshopMenu` | 8 |
| RobotModMenu | 28, in 0x140b19360 (`ExamineMenu`) | `UIUtils::ShowCraftingMenu`, `WorkbenchMenuBase::ProcessMessage` | 31 |
| SPECIALMenu | 9, in 0x140bb8dc0 | itself only | 25 |
| ScopeMenu | none of its own | `PlayerCharacter::FinishLoadGame` | 12 |
| SitWaitMenu | 1, in 0x1412b0080 | `PipboyManager::OnPipboyClosed`, `PipboyManager::PlayPipboyLoadHolotapeAnim` | 8 |
| SleepWaitMenu | 2, in 0x1412b1470 | itself only | 8 |
| StreamingInstallMenu | 1, in 0x140bc5e90 | itself only | 6 |
| TerminalHolotapeMenu | 17, in 0x140b82720 (`HolotapeMenu`) | `HolotapeMenu::ShowHolotapeInTerminal` | 23 |
| TerminalMenu | 13, in 0x140bc7340 | `HackingGame::Update`, `PipboyManager::OnPipboyOpened`, `PipboyManager::PlayPipboyLoadHolotapeAnim` | 22 |
| TitleSequenceMenu | none of its own | itself only | 6 |
| TutorialMenu | none of its own | itself only | 7 |
| VATSMenu | 8, in 0x140bd5d20 (`ASFunctionHandler`) | `MultiActivateManager::ProcessEvent`, `ScopeMenu::ProcessMessage`, `VATS::Update` | 30 |
| VertibirdMenu | 1, in 0x140be9740 | itself only | 8 |
| VignetteMenu | 1, in 0x140be9de0 | `BookMenu::BookMenu`, `BookMenu::~BookMenu`, `ContainerMenuBase::ContainerMenuBase`, `ContainerMenuBase::~ContainerMenuBase` | 8 |
| WorkshopMenu | none of its own | `DialogueMenuUtils::OpenMenu`, `SleepWaitMenu::ToggleOpenSleepWaitMenu`, `nsLevelUpMenu::ShowMenu` | 29 |
| Workshop_CaravanMenu | 3, in 0x140c00f20 | `nsWS_Caravan::ShowMenu` | 29 |

`PauseMenu` and `MainMenu` have the 52 names of `StartMenuBase` (0x140bbc050) besides. Lists that the game fills for the Pip-Boy have their names in start-up code, as `…KeySC`. Those rows are closed, and each name is used by a function that stays open, except for 38 names that nothing uses at all.


## 2. What looks done already

No open function of more than 24 bytes has the same machine code as one that is `ported`, but for six that `1-drops2` closes, and a search in a sorted list. What was found by reading, and by looking at who uses functions that are `ported`:

| Original | Ours | What a mark needs |
|---|---|---|
| `UIUtils::GetButtonHTMLFromUserEvent` 0x1412bea10 | `f4_platform::input::Input::label` | The test is there: `crates/f4-oracle/tests/input.rs::labels_are_the_same`. In `2-input`, which is not in `main` yet |
| `UIUtils::UpdateGamepadDependentButtonCodes` 0x1412c05b0 | `f4_platform::input::pictures::picture` | The same |
| `UserEvents::Q…`, 76 functions from one header, in 17 files here | Names of actions as `f4_core::name::Name`. `f4_platform::input` reads them from the game's own table | A test that calls each one, and finds its text in that table |
| `UI::RegisterMenu` 0x142043cf0, `UI::IsMenuRegistered` 0x142043e20 | `f4_ui::Menus::add`, and its lookup by name | A test with the game's `UI`. Until now there are only unit tests |
| `UIMessage::UIMessage` 0x142050220 and 0x1420502b0, `UIMessage::SetMenuAndType` 0x142050280 | `f4_world::Message` | The same |
| `SWFToCodeFunctionHandler::RegisterCodeObject` 0x1421100b0, `MapCodeMethodToASFunction` 0x142110390 | `MenuKind::functions`, `Menus::add_function` and `Movie::create_function` | A player behind `Movie` |
| `ModManager::CanInstallPlugin`, `FixModDependencies`, manifests: six rows | `f4_forms::load_order`, `f4_platform::mods` | Nothing: `1-drops2` marks them. They were left alone here |
| `ModManager::IsPluginBlacklisted` 0x140b6cfa0, `IsModBlacklisted` 0x140b6d030, `UninstallBlacklistedMods` 0x140b6c9f0 | No mod is banned (DECISIONS.md) | `dropped`, when slice 33 has done their callers |

Nothing of this was marked.

Parts of functions are done as well, and slices should call them: prices (`formulas::trade`), locks and the number of words when hacking (`formulas::locks`), points for a level (`formulas::experience`), health and ownership of things (`2-extra-data`), strength, time and text of effects (`2-magic`), layers, contexts, text input and rumble (`2-input`), numbers and strings in saves (`f4-save`).


## 3. What nobody needs

**Dropped, 190 rows**, with the reason "no Bethesda.net (the owner)". DECISIONS.md says what answers instead, in its groups 1, 4 and 6:

- All of the Creation Club's shop (`CreationClub::…`, `CreationClubMenu::…`).
- In the mod menu: signing in, searching, details, pictures, rating and downloading. Of the functions that DECISIONS.md lists, these stay `todo`, as they also do what has to stay: `StartInitModManager` 0x140b64dc0, `FinishInitModManager` 0x140b64fa0, `CloseModManager` 0x140b6ddf0 (it asks whether to start again), group 5, and `HandleAsyncCallbackResults` 0x140b70390.
- Both copies of the PNG reader (`stb_image`), which only the pictures of these two menus use.
- What is used by these and by nobody else. That was looked up in all code and all tables of the executable.

Each of the 190 was looked at by name and by who uses it. Where a caller stays open, it is in the mod menu, and DECISIONS.md has the answer that it gets.

**Not marked, as something that stays still calls them:**

| What | Why it can go | When |
|---|---|---|
| Slice 35: files, pictures, memory, threads and Direct3D for Scaleform, 144 rows | The Flash player does it | M8.2 |
| In `BSScaleformManager`: allocators (`BSScaleformAllocatorPaged`, `BSScaleformSysMemMapper`), no logging (`LoggingDisabler`), fonts | The same. The list of fonts itself (`ParseFontConfig` 0x1421113e0) has to be read by somebody | M8.2 |
| `LoginFunctions` in the main menu | Nobody signs in. Its callers are `MainMenu::ProcessMessage` and `Call` | Slice 6 |
| `StreamingInstallMenu` | Shows videos while a console installs. `Main::StartUp` opens it: find out on what condition first | Slice 6 |
| `ConsoleNativeUIMenu` | A stand-in while a console shows something of its own. `SystemUtilityEventNotificationCallback` opens it | Slice 32 |
| `SafeZoneMenu`, `TutorialMenu` | Their movies need ActionScript 2, which the game does not start (`1-scaleform-start`). What `TutorialMenu` keeps of shown tutorials is in saves, so that part stays | Slices 6, 7 |
| `DebugText` | Text for who made the game. `UI::ScreenSpace_RenderMenus` shows it, and `Console::DisplayRef` writes with it | Slice 32 |


## 4. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real", which says more about the effort than the number of functions.

- Paths without a crate are in `crates/f4-ui/src`. Every slice has files of its own. Before the first one, somebody should add all of them empty with their `mod` lines, as was done for `f4-ai`, so that slices do not collide there.
- `f4-ui` must not depend on `f4-gameplay`: a menu is generic over the engine (`Menu<E>`), and what it wants to know goes through a small trait of the slice, as in the other briefs.
- `barter` is just below 60 functions, and `weapon-bench`, `pipboy-items`, `workshop`, `item-lists` and `robots` are long (55 to 68 KB). Those may take two sessions.
- **To play at all, these come first:** HUD (9 to 14), containers (15), dialogue (16), Pip-Boy (17 to 21), pause, main menu and loading (5, 6, 7), all after the foundation (1 to 4).

**About the proofs.** "Stand alone" means: the machine code calls nothing through a table and nothing of Windows, and reaches at most ten functions, all of them in the executable. These are the candidates for C1 with made-up memory. They were found by reading the code and **none was called yet**. Few menus have any, as they talk to a movie all the time. So three ways of proof come back:

1. **The movie as a witness.** `f4_oracle::scaleform` runs the game's own movies and notes calls and values. The same script (`2-scaleform-answers`) then runs with our half of the menu in the place of the made-up game. What is compared is what the movie shows.
2. **The game's half with made-up answers.** The function runs in the executable, what it asks actors and the world is replaced with `Game::replace`, and the objects that it fills are read back. Scaleform's objects work in tests, those of a whole menu were not tried.
3. **Data without a movie:** the Pip-Boy's tree, lists of items, queues of messages, hacking.

D is play side by side.

### A. Foundation: first, as all others stand on it

`names`, `movie-objects` and, once `2-input` is merged, `keys` can run beside `stack`. Each has files of its own.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 1 | **Names and modes** (`names`) | 259 | 290 | 24 | `names.rs`, `hud/modes.rs`, `hud/markers.rs` | `f4_core::name` |
| 2 | **Which menus are open** (`stack`) | 137 | 200 | 30 | `menu.rs`, `stack.rs`, `cursor.rs` | names |
| 3 | **What the game does with things in a movie** (`movie-objects`) | 138 | 179 | 28 | `objects.rs`, `buttons.rs`, `translate.rs` | names, a player behind `Movie` (M8.2) |
| 4 | **Keys for menus** (`keys`) | 92 | 110 | 32 | `controls.rs`, `hints.rs` | stack, `2-input` |

**1. Names and modes.** The names of all menus (`InterfaceStrings`), the modes in which a part of the HUD is shown (`HUDModes`), and what stands for a marker on the compass and the map, with the formulas for its size and transparency by distance.
- Proof: C1. Each function that gives a name is called once, and its text compared with ours: 76 of `InterfaceStrings`, 67 functions of modes, and the symbols of markers through `HUDMarkerData::GetFlashSymbolNameForMapMarker`, for every kind of marker that the owner's plugins have. The formulas with random distances.
- 35 functions stand alone, such as `HUDMarkerData::CalculateLocationMarkerAlpha` 0x140a390d0, `HUDMarkerData::CalculateLocationMarkerScale` 0x140a39060, `nsHUDTypes::ObjectiveData::ObjectiveData` 0x140b37b50, `HUDMarkerData::HUDMarkerData` 0x140a38680, `ContainsHUDMode` 0x140a4ede0.
- Longest: `HUDMarkerData::GetFlashSymbolNameForMapMarker` 0x140a38b10 (1,252 bytes), `nsHUDTypes::NotificationInfo::NotificationInfo` 0x140b37bc0 (733 bytes), `HUDMarkerData::HUDMarkerData` 0x140a386e0 (591 bytes).
- Original files, with rows left: hud/HUDMarkerData 114; hud/HUDModes 95; bsmenu/InterfaceStrings 76; hud/HUDEvents 3; menus/HUDTypes 2.

**2. Which menus are open.** Messages that open, close and reach menus, the order of open menus, what the sum of them does to the game (time, saving, blur, mouse, context of keys), and the mouse. Section "How a menu lives" says what is in `UI::ProcessMessages`.
- Proof: C1: register made-up menus with `UI::RegisterMenu`, whose `ProcessMessage` answers from a table, send the same random messages to both, and compare the stack and the counters after each round. `f4_ui::menu` has the types already.
- 9 functions stand alone, such as `BSIdleInputWatcher::BSIdleInputWatcher` 0x1409e5f40, `BubbleSortMenus` 0x142045180, `MenuCursor::MenuCursor` 0x142113b00, `UIMessageQueue::UIMessageQueue` 0x14204cb10, `UIMessage::UIMessage` 0x142050220.
- Longest: `UI::ProcessMessages` 0x142042430 (4,333 bytes), `UI::RemoveMoviesQueuedForRemoval` 0x142044c80 (871 bytes), `UI::PreShutdown_ForceCloseAllMenus` 0x142041d60 (711 bytes).
- Original files, with rows left: bsmenu/UI 82; bsmenu/IMenu 31; UIMessageData 19; bsmenu/MenuCursor 16; menus/GameMenuBase 11; bsmenu/BSUIMessageData 8; bsmenu/UIMessageQueue 7; menus/CursorMenu 6; UIBlurManager 6; bsmenu/UIMessage 5; bsmenu/SWFToCodeFunctionHandler 5; BSIdleInputWatcher 4.

**3. What the game does with things in a movie.** Place, size, transparency, color and filters of something in a movie (`BSGFx…`), the bar with what the buttons do, opening a movie with its size and safe zone, and the files with translations, `Interface\Translate_*.txt`, which mods add to.
- Proof: C1 with `f4_oracle::scaleform`: the same calls on the same movie, compared as `Shown`. Translations: every key of the owner's files gives the same text as `BSScaleformTranslator::Translate`, also for texts with `{` and `}` in them (profile `base`).
- 17 functions stand alone, such as `BSScaleformManager::IsNameValidUTF8` 0x142111b60, `BSScaleformManager::IsNameValidANSI` 0x142111a90, `BSGFxDisplayObjectScopedUpdate::SetAlpha` 0x14210def0, `BSGFxShaderFXTarget::ApplyBackgroundColorFromType` 0x1420f2be0, `BSGFxDisplayObjectScopedUpdate::ScaleToHeight` 0x14210e1a0.
- Longest: `BSScaleformManager::ParseFontConfig` 0x1421113e0 (1,390 bytes), `BSScaleformManager::BSScaleformManager` 0x142110430 (1,325 bytes), `BSGFxShaderFXTarget::GetColorQuads` 0x1420f2360 (942 bytes).
- Original files, with rows left: menus/ButtonBarMenu 34; bsmenu/BSScaleformManager 33; bsmenu/components/BSGFxDisplayObject 32; bsmenu/components/BSGFxObject 31; bsmenu/components/BSGFxShaderFXTarget 27; components/ButtonHintBar 8; bsmenu/components/BSGFxFunctionHandler 6; bsmenu/BSScaleformTranslator 5; bsmenu/BSTranslator 3.

**4. Keys for menus.** Who gets a key: the menu on top, the one that opens the Pip-Boy, favorites or the pause menu, screenshots, and quicksaves. What a key is for Flash, changing keys in the settings, and many small helpers (`UIUtils`), among them which workbench opens which menu.
- Proof: C1: `GFxConvertHandler::GetGFxKeyboardEvent` for every key. The handlers with made-up events, `Game::replace` in place of opening a menu. `UIUtils::GetButtonHTMLFromUserEvent` and `UIUtils::UpdateGamepadDependentButtonCodes` are done in `2-input`, see section 2.
- 4 functions stand alone, such as `GFxConvertHandler::GetGFxKeyboardEvent` 0x1412aa4c0, `RobotSelectionCallback::RobotSelectionCallback` 0x1412c40e0, `UIUtils::GetMouseScreenPos` 0x1412c1780, `UIUtils::GetRefractionOffset` 0x1412c17d0.
- Longest: `UIUtils::GetButtonHTMLFromUserEvent` 0x1412bea10 (7,064 bytes), `GFxConvertHandler::HandleEvent` 0x1412aaa00 (1,360 bytes), `UIUtils::UpdateGamepadDependentButtonCodes` 0x1412c05b0 (1,332 bytes).
- Original files, with rows left: MenuControls 49; UIUtils 46; menus/StartMenu_InputMapping 15.

### B. Needed first to play

After A. Three rows of work that do not touch each other: **start** (5 to 8), **HUD** (9 to 14, where 10, 11 and 12 can run at once after 9) and **things and people** (15 to 21). `item-lists` is the one to begin with, as `hud-rollover`, `quick-container`, `pipboy-items` and all of C's workbenches wait for it.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 5 | **Pause, settings and saves** (`pause`) | 76 | 82 | 37 | `menus/pause.rs`, `menus/settings.rs`, `menus/saves.rs` | stack, movie-objects, `2-settings`, `f4-save` |
| 6 | **The main menu** (`main-menu`) | 79 | 99 | 25 | `menus/main.rs`, `menus/credits.rs` | stack, movie-objects, pause |
| 7 | **Loading, fading, help** (`loading`) | 62 | 78 | 25 | `menus/loading.rs`, `menus/fader.rs`, `menus/help.rs`, `menus/video.rs` | stack, movie-objects; its model needs menu-models |
| 8 | **Questions and waiting** (`boxes`) | 97 | 120 | 23 | `menus/message.rs`, `menus/prompt.rs`, `menus/wait.rs`, `menus/generic.rs` | stack, movie-objects |
| 9 | **The frame of the HUD, and values that are shown** (`hud-frame`) | 205 | 404 | 40 | `hud.rs`, `hud/values.rs`, `hud/colors.rs`, `hud/power_armor.rs` | names, stack, movie-objects |
| 10 | **Meters** (`hud-meters`) | 130 | 181 | 32 | `hud/meters.rs`, `hud/ammo.rs`, `hud/effects.rs`, `hud/radiation.rs` | hud-frame; values of actors |
| 11 | **What the HUD tells** (`hud-messages`) | 94 | 114 | 30 | `hud/messages.rs`, `hud/notifications.rs`, `hud/subtitles.rs` | hud-frame |
| 12 | **Compass, crosshair, hits** (`hud-compass`) | 78 | 104 | 28 | `hud/compass.rs`, `hud/crosshair.rs`, `hud/indicators.rs`, `menus/scope.rs` | hud-frame, markers of `names`; cells |
| 13 | **What one looks at** (`hud-rollover`) | 74 | 116 | 22 | `hud/rollover.rs` | hud-frame, item-lists |
| 14 | **The small list of a container** (`quick-container`) | 97 | 125 | 27 | `hud/quick_container.rs` | hud-rollover, item-lists |
| 15 | **Items as a menu sees them, and containers** (`item-lists`) | 139 | 187 | 56 | `items.rs`, `items/card.rs`, `menus/container.rs` | stack, movie-objects; items and extra data (`2-extra-data`), `f4_core::formulas` |
| 16 | **Dialogue** (`dialogue`) | 61 | 70 | 16 | `menus/dialogue.rs`, and `f4-gameplay`: `conversation.rs` | stack, movie-objects, `2-dialogue`, conversation of the AI's map |
| 17 | **The frame of the Pip-Boy** (`pipboy-frame`) | 129 | 156 | 35 | `pipboy.rs`, `pipboy/data.rs`, `pipboy/menu.rs` | stack, movie-objects, keys; raising the arm: M6 |
| 18 | **Status, perks, SPECIAL** (`pipboy-person`) | 115 | 129 | 46 | `pipboy/status.rs`, `pipboy/person.rs`, `pipboy/perks.rs` | pipboy-frame; values of actors, `2-magic` |
| 19 | **Things in the Pip-Boy** (`pipboy-items`) | 133 | 155 | 60 | `pipboy/items.rs` | pipboy-frame, item-lists; marks for favorites come with `favorites` |
| 20 | **Quests, settlements, radio, statistics** (`pipboy-quests`) | 71 | 79 | 35 | `pipboy/quests.rs`, `pipboy/workshops.rs`, `pipboy/radio.rs`, `pipboy/log.rs` | pipboy-frame; `2-quests`, `2-settlements`, `2-statistics` |
| 21 | **Maps** (`pipboy-map`) | 112 | 137 | 43 | `pipboy/map.rs`, and `f4-scene`: `local_map.rs` | pipboy-frame, names; cells |

**5. Pause, settings and saves.** The pause menu, its pages for settings (each entry with its kind, limits and setting), help topics, and lists of saves with character, place, time and picture.
- Proof: C1: the list of settings that `StartMenuBase::SendDisplayOptions`, `SendGameplayOptions` and `SendAudioOptions` put into a movie, entry by entry, and each setting after `OnSettingsValueChange`. Saves: the four of the profile `saves`.
- 2 functions stand alone, such as `StartMenuBase::GetMenuDifficultyLevel` 0x140bbd1e0, `UISaveLoadManager::OverwriteSave` 0x1412bcab0.
- Longest: `StartMenuBase::SendDisplayOptions` 0x140bc2040 (5,808 bytes), `StartMenuBase::SendGameplayOptions` 0x140bc1170 (3,774 bytes), `StartMenuBase::InitializeMovie` 0x140bbd520 (3,320 bytes).
- Original files, with rows left: menus/PauseMenu 28; menus/StartMenuBase 23; UISaveLoadManager 21; menus/StartMenu_Settings 5; UISaveLoadStaticData 5.

**6. The main menu.** New game, continue, load, add-ons and credits, without any login. Continues with the title sequence. Login and news have their answer in DECISIONS.md ("What Bethesda.net did"): never signed in.
- Proof: C1: the calls of `scripts::saves()` of `2-scaleform-answers` get the same answers; then D.
- No function stands alone: each asks the movie or an object of the game.
- Longest: `MainMenu::Call` 0x1412a1020 (2,803 bytes), `MainMenu::MainMenu` 0x14129ff30 (1,674 bytes), `MainMenu::ProcessMessage` 0x1412a07e0 (1,588 bytes).
- Original files, with rows left: menus/MainMenu 70; menus/StreamingInstallMenu 13; menus/CreditsMenu 7; menus/TitleSequenceMenu 7; menus/SafeZoneMenu 2.

**7. Loading, fading, help.** Which loading screen is shown, by its conditions, with its text and a model that one can turn; darkening the picture; help messages and tutorials with what was shown before, which is saved; and playing a video, which waits for a decoder.
- Proof: C1: with the same dice and conditions, `LoadingMenu::PopulateLoadScreens` chooses the same screens in the same order from the owner's plugins. Help messages: the bytes that the game saves.
- 4 functions stand alone, only helpers of lists.
- Longest: `LoadingMenu::LoadingMenu` 0x1412966b0 (1,667 bytes), `LoadingMenu::InitModel` 0x1412993a0 (1,566 bytes), `LoadingMenu::AdvanceMovie` 0x141297120 (1,563 bytes).
- Original files, with rows left: menus/LoadingMenu 33; HelpMessageManager 22; menus/PlayBinkMenu 8; menus/FaderMenu 8; menus/TutorialMenu 7.

**8. Questions and waiting.** Message boxes with their buttons, which stand in a queue, the prompt at the edge of the screen, choosing among four actions, also for what a companion is asked to do (`CompanionListener`), sitting, sleeping and waiting, the vertibird's and some nearly empty menus.
- Proof: C1: `MessageMenuManager` with messages of the owner's plugins: the same buttons, in the same order, by their conditions, and the same answer to scripts. Sleeping: hours and what is refused, with made-up answers from the player.
- 2 functions stand alone, such as `MultiActivateMenu::HandleEvent` 0x140b7baf0, `MessageMenuManager::MessageMenuManager` 0x1412ad040.
- Longest: `MultiActivateManager::ProcessEvent` 0x140b7ac70 (1,541 bytes), `MessageBoxMenu::ShowMessage` 0x1412adfd0 (1,321 bytes), `MessageMenuManager::Create_VariableButtons` 0x1412ad4e0 (1,312 bytes).
- Original files, with rows left: menus/MessageBoxMenu 24; menus/MultiActivateMenu 23; menus/GenericMenu 17; menus/PromptMenu 16; menus/SleepWaitMenu 14; menus/SitWaitMenu 11; menus/VertibirdMenu 6; menus/VignetteMenu 5; CompanionListener 4.

**9. The frame of the HUD, and values that are shown.** Which parts are shown in which mode, colors and opacity, messages to the HUD, and the cockpit of power armor. Also the events of the HUD: a part asks for a value (`BSTValueRequestEvent`), who has it answers and tells of each change (`BSTValueEventSource`). That machinery exists once here; its copies for some 130 types of events are closed.
- Proof: C1: which parts are shown for random stacks of modes (`HUDModes`), the colors for random settings, and a made-up value through `BSTValueEventSource` with two readers. The cockpit: D.
- 12 functions stand alone, such as `HUDMenuUtils::GetPowerArmorBackgroundColor` 0x141278820, `HUDMenuUtils::GetPowerArmorHUDColor` 0x141278520, `HUDMenuUtils::GetPlayerSetBackgroundColor` 0x141278790, `HUDMenuUtils::GetPlayerSetColor` 0x1412784c0, `HUDMenuUtils::GetHUDWarningColor` 0x1412786d0.
- Longest: `PowerArmorGeometry::UpdatePowerArmorHUD` 0x14127a3e0 (1,682 bytes), `PowerArmorGeometry::UpdateAmmoCount` 0x14127bac0 (1,204 bytes), `PowerArmorGeometry::InitModels` 0x14127ae00 (1,191 bytes).
- Original files, with rows left: menus/HUDMenu 117; hud/SendHUDMessage 44; hud/HUDDataModel 38; hud/HUDNotificationsModel 25; menus/HUDFlashObjects 17; hud/HUDActorValueMeterBase 13; hud/HUDRolloverModel 13; hud/HUDComponentBase 12; hud/HUDMeterBase 11; hud/HUDRadiationModel 10; hud/HUDQuickContainerDataModel 9; hud/HUDMessages 8; hud/HUDAmmoCounter 7; hud/HUDDirectionalHitIndicatorDataModel 7; hud/HUDMessagesModel 6; hud/HUDQuestNotifications 6; hud/HUDActionPointMeter 5; hud/HUDActiveEffectsModel 5; hud/HUDQuickContainer 5; menus/FaderMenu 5; CompanionListener 4; HUDScreenModel 4; hud/HUDActiveEffectsDisplay 4; hud/HUDExperienceMeter 4; hud/HUDAmmoCountModel 3; hud/HUDEnemyHealthMeter 3; hud/HUDPerkVaultBoyModel 3; hud/HUDRollover 3; FlatScreenModel 2; hud/HUDTargetHealthModel 2; bsmenu/BSScaleformFileOpener 1; BSIdleInputWatcher 1; hud/HUDCompass 1; hud/HUDFatigueWarning 1; menus/ButtonBarMenu 1; PipboyManager 1; menus/Console 1; menus/DialogueMenu 1; SubtitleManager 1.

**10. Meters.** Health, action points, radiation with the sound of the counter, experience, fatigue, the enemy's health, critical hits, ammunition and fusion cores, icons of effects.
- Proof: C1: models (`…Model::UpdateHUDModel`) with a made-up player, where what they ask an actor is replaced with answers from a table; then the movie, by `scripts::hud()`.
- 10 functions stand alone, such as `PlayerActiveEffectData::ShouldDisplayOnPipboy` 0x140a09dc0, `EffectItem::GetFullDuration` 0x140a0c6f0, `XPChangeData::operator==` 0x140ae5790.
- Longest: `HUDTargetHealthModel::UpdateHUDModel` 0x140ad9b30 (2,594 bytes), `HUDAmmoCounter::UpdateDisplayObject` 0x140a0e6a0 (1,069 bytes), `HUDActiveEffectsDisplay::HUDActiveEffectsDisplay` 0x140a06c00 (935 bytes).
- Original files, with rows left: hud/HUDTargetHealthModel 42; hud/HUDRadiationModel 29; hud/HUDAmmoCounter 28; hud/HUDActiveEffectsModel 20; hud/HUDActionPointMeter 15; hud/HUDActiveEffectsDisplay 9; hud/HUDAmmoCountModel 7; hud/HUDPlayerHealthMeter 7; hud/HUDRadiationMeter 7; hud/HUDCriticalMeter 5; hud/HUDFatigueWarning 4; hud/HUDEnemyHealthMeter 3; hud/HUDExperienceMeter 3; hud/XPChangeData 2.

**11. What the HUD tells.** Messages in the corner, objectives, quests and places with their sound, experience that is counted up, the Vault Boy, tutorials, and subtitles with who speaks, how far away and for how long.
- Proof: C1: the queue with a clock of the test: the same messages at the same times, also if many come at once. `SubtitleManager` with made-up speakers at random distances.
- 7 functions stand alone, such as `HUDNotificationsModel::OnExperienceRollupComplete` 0x140a66ab0, `ExperienceModelData::ExperienceModelData` 0x140a64380, `HUDNotificationEvent::HUDNotificationEvent` 0x140a6c010, `HUDNotificationsModel::OnNextExperienceDisplayed` 0x140a66c90, `HUDNotificationsModel::SetSyncedXPUpdate` 0x140a66d00.
- Longest: `HUDSubtitleText::UpdateDisplayObject` 0x140ad5450 (1,600 bytes), `HUDNotificationsModel::~HUDNotificationsModel` 0x140a64ff0 (1,075 bytes), `HUDObjectiveUpdates::UpdateDisplayObject` 0x140a84330 (1,033 bytes).
- Original files, with rows left: hud/HUDNotificationsModel 42; SubtitleManager 14; hud/HUDQuestNotifications 11; hud/HUDMessagesModel 10; hud/HUDNotificationEvents 8; hud/HUDSubtitleText 6; hud/ScopedHUDInventoryChangeMessageHelper 6; hud/HUDMessages 5; hud/HUDPerkVaultBoyModel 5; hud/HUDPerkVaultBoy 4; hud/HUDTutorialText 3.

**12. Compass, crosshair, hits.** What is on the compass and where, quest markers that float in the world, the crosshair with its spread, where hits and grenades come from, and the picture of a scope.
- Proof: C1: places on the compass for random places and headings, bit for bit; the spread; the list of hits with a clock. What floats needs the camera: `maths`.
- 6 functions stand alone, such as `CalculateCompassMarkersFunctor::ClearParamList` 0x140a3c910, `CalculateCompassMarkersFunctor::CalculateCompassMarkersFunctor` 0x140a3bff0, `ScopeMenuUtil::FadeCallback::FadeCallback` 0x140bb7e60.
- Longest: `HUDCompassBase::ProcessCompassMarkerFunctor` 0x140a1be10 (2,751 bytes), `HUDDirectionalHitIndicatorDataModel::UpdateHUDModel` 0x140a26f60 (1,827 bytes), `HUDCompassMarker::SetCompassMarkerData` 0x140a216c0 (1,720 bytes).
- Original files, with rows left: hud/HUDCompassMarker 18; hud/HUDCompass 15; hud/HUDCrosshair 15; hud/HUDExplosivesDataModel 14; menus/ScopeMenu 14; hud/HUDMarkerUtils 13; hud/HUDDirectionalHitIndicatorDataModel 9; hud/HUDFloatingQuestMarkers 6.

**13. What one looks at.** The name of what is in front of the player, what the keys would do with it, its lock, owner, weight and value, and whether that is stealing.
- Proof: C1: `HUDRolloverModel::DoUpdateActivatePrompt` (6,075 bytes) is the slice: references of the owner's plugins of each type, and the same texts. Cut the function by type of form.
- 1 function stands alone, such as `ShowRolloverParameters::ShowRolloverParameters` 0x140ab3550.
- Longest: `HUDRolloverModel::DoUpdateActivatePrompt` 0x140ab6bc0 (6,075 bytes), `HUDRolloverModel::~HUDRolloverModel` 0x140ab6240 (1,105 bytes), `HUDRolloverModel::UpdateHUDModel` 0x140ab66a0 (1,005 bytes).
- Original files, with rows left: hud/HUDRolloverModel 107; hud/HUDRollover 9.

**14. The small list of a container.** The list that appears when one looks at a container: what is in it, in which order, taking one thing or all, its buttons, and when it does not appear.
- Proof: C1: containers of the owner's plugins: same entries in the same order. Buttons with made-up events.
- 7 functions stand alone, such as `QuickContainerStateData::operator==` 0x140a8fb70, `InventoryUserUIInterface::InventoryUserUIInterface` 0x140a9c060.
- Longest: `HUDQuickContainerDataModel::UpdateHUDModel` 0x140a903a0 (3,074 bytes), `HUDQuickContainerDataModel::TakeSelectedItem` 0x140a92810 (1,343 bytes), `HUDQuickContainer::HUDQuickContainer` 0x140a8a090 (1,075 bytes).
- Original files, with rows left: hud/HUDQuickContainerDataModel 116; hud/HUDQuickContainer 9.

**15. Items as a menu sees them, and containers.** Entries of a list (which things count as one, names, counts, icons, filter, order), the card of an item with damage, resistance, weight, value and effects, and comparing it with what is worn. Then the container: taking, storing, pickpocketing, all at once, companions, equipping. Barter, Pip-Boy and workbenches use the first half.
- Proof: C1: `InventoryUserUIUtils::PopulateItemCardInfo_Helper` (7,184 bytes) for every weapon, armor and medicine of the owner, entry by entry; the lists for made-up containers. Then the movie, by `scripts::container()`.
- 7 functions stand alone, such as `ContainerMenu::IsPlantedExplosiveWeapon` 0x141266820, `InventoryUserUIUtils::ShouldPerformPartialUpdate` 0x140af01b0, `ContainerMenuBase::GetInventoryItemByListIndex` 0x140b0bc40, `InventoryItemDisplayData::InventoryItemDisplayData` 0x140aece30, `InventoryItemDisplayData::operator==` 0x140aed0b0.
- Longest: `InventoryUserUIUtils::PopulateItemCardInfo_Helper` 0x140aed830 (7,184 bytes), `ContainerMenu::TransferItem` 0x141264300 (3,124 bytes), `ContainerMenuBase::ContainerMenuBase` 0x140b09860 (2,083 bytes).
- Original files, with rows left: InventoryUserUIInterface 91; menus/ContainerMenuBase 54; menus/ContainerMenu 42.

**16. Dialogue.** The four answers with their difficulty in color, skipping a line, who speaks and who looks at whom, leaving by walking away, and what a save keeps of a conversation (`MenuTopicManager`).
- Proof: C1: `DialogueItem` and `DialogueResponse` alone; the bytes of `MenuTopicManager::SaveGame`; the menu with four made-up answers. `2-dialogue` owns `game/dialogue` and may close those rows: ask for its state first.
- 5 functions stand alone, such as `DialogueItem::operator=` 0x140ca0ae0, `DialogueItem::DialogueItem` 0x140ca09d0, `DialogueItem::SetCurrentResponse` 0x140ca0d30, `DialogueItem::GetDialogueResponseIndex` 0x140ca0d90, `DialogueItem::DialogueItem` 0x140ca07d0.
- Longest: `MenuTopicManager::UpdateSpeaker` 0x140ca32e0 (2,366 bytes), `MenuTopicManager::Initialize` 0x140ca29a0 (657 bytes), `MenuTopicManager::SaveGame` 0x140ca4270 (654 bytes).
- Original files, with rows left: dialogue/MenuTopic 29; dialogue/DialogueItem 19; menus/DialogueMenu 18; dialogue/DialogueResponse 4.

**17. The frame of the Pip-Boy.** A tree of named values that eleven parts fill and that the movie is given, with changes marked; pages and tabs; light, knobs and animation of the arm; when it may open. **All other parts of the Pip-Boy wait for the tree.**
- Proof: C1: the tree after the same random changes, and what `PipboyObject::SerializeChanges` makes of it. Then `scripts::pipboy()`, all 16 tabs.
- 6 functions stand alone, such as `PipboyManager::SmoothInput` 0x140c21580, `PipboyObject::PipboyObject` 0x140c312d0, `PipboyArray::PipboyArray` 0x140c04160, `PipboyMenu::ShouldHandleEvent` 0x140b94e50, `PipboyMenu::ShouldProcessInput` 0x140b959f0.
- Longest: `PipboyMenu::Call` 0x140b94080 (3,452 bytes), `ProcessTutorialEvent` 0x140b960f0 (2,106 bytes), `PipboyMenu::ProcessMessage` 0x140b935c0 (1,608 bytes).
- Original files, with rows left: PipboyManager 48; menus/PipboyMenu 37; PipboyDataManager 19; PipboyObject 16; PipboyArray 14; PipboyThrottleManager 8; PipboyValue 6; PipboyDataGroup 5; menus/PipboySubMenu 3.

**18. Status, perks, SPECIAL.** Health of the limbs, effects with their source and time, SPECIAL, perks, weight, damage and resistance.
- Proof: C1: each `Populate` with a made-up player, compared as the tree. The names of all entries are texts in the start-up code of these classes (`…KeySC`).
- 8 functions stand alone, such as `PipboyStatusData::IsReadOnly` 0x140c45530, `PipboyStatusData::IsDataAvailable` 0x140c45490, `PipboyObject::GetMember<PipboyArray>` 0x140b99210, `nsPipboyStatsData::ShouldDisplayEffect` 0x140c422e0, `nsPipboyStatsData::ShouldStoreEffectData` 0x140c42240.
- Longest: `PipboyPlayerInfoMenu::UpdateData` 0x140b9c1b0 (5,048 bytes), `PipboyPlayerInfoData::Populate` 0x140c3af30 (3,069 bytes), `PipboyStatsMenu::UpdateActiveEffects` 0x140b9ee10 (2,726 bytes).
- Original files, with rows left: PipboyPlayerInfoData 29; PipboyStatsData 25; PipboyPerksData 22; PipboyStatusData 22; PipboySpecialData 10; menus/PipboyStatsMenu 8; menus/PipboyPerksMenu 4; menus/StatsMenuUtils 4; menus/PipboySpecialMenu 3; menus/PipboyPlayerInfoMenu 2.

**19. Things in the Pip-Boy.** The player's things by tab, in the order that the player chose, each with its card, components of junk, dropping and using.
- Proof: C1: as item-lists, with the player's things. `PipboyInventoryData` has a second version of the card: find out whether it gives the same, and write one if so.
- 8 functions stand alone, such as `GetItemCardDamageEntry` 0x140c12fd0, `PipboyInventoryData::GetIndexFromObjectID` 0x140c0c260, `PipboyInventoryData::QInventoryVersion` 0x140c0c330, `HC_ActorValueCausesAlchemyItemRepopulate` 0x140c146a0, `ItemEntrySorter::StackCountSorter` 0x140c1cce0.
- Longest: `PipboyInventoryMenu::PopulateItemcard` 0x140b8f5b0 (4,304 bytes), `PipboyInventoryData::PopulateItemCardInfo` 0x140c0e590 (3,783 bytes), `PipboyInventoryMenu::UpdateData` 0x140b8d5c0 (3,115 bytes).
- Original files, with rows left: PipboyInventoryData 119; menus/PipboyInventoryMenu 36.

**20. Quests, settlements, radio, statistics.** Quests with objectives and targets, the collected small ones, settlements with their ratings, radio stations by strength, statistics.
- Proof: C1: quests of the owner's plugins at made-up stages; the others with made-up answers.
- 6 functions stand alone, such as `PipboyQuestData::GetObjective` 0x140c36730, `PipboyQuestData::GetQuest` 0x140c36590, `PipboyRadioData::GetRadioStation` 0x140c4ba80, `PipboyObject::GetMember<PipboyArray>` 0x140b85640, `QuestMenuUtils::IsValidForJournal` 0x140c4b800.
- Longest: `PipboyWorkshopData::Populate` 0x140c47e50 (2,263 bytes).
- Original files, with rows left: PipboyQuestData 29; PipboyWorkshopData 11; PipboyLogData 8; PipboyRadioData 8; menus/PipboyQuestMenu 7; menus/PipboyRadioMenu 4; menus/PipboyLogMenu 3; menus/PipboyWorkshopMenu 3; PipboyRadioController 3; QuestMenuUtils 3.

**21. Maps.** The world map with markers that are known, a marker of one's own, fast travel, and the local map, a picture of the cells from above with doors.
- Proof: C1: where a marker is on the map, for every marker of the owner's plugins, and the extents. The picture of the local map: D.
- 5 functions stand alone, such as `PipboyMapData::GetTravelLocationRefr` 0x140c236d0, `PipboyObject::GetPrimitiveMember<unsigned int>` 0x140b8acf0.
- Longest: `PipboyMapMenu::UpdateTravelLocationMarkers` 0x140b86720 (1,971 bytes), `MapMarker::GetPlayerMapPosition` 0x140af8bb0 (1,604 bytes), `PipboyMapMenu::UpdateData` 0x140b86000 (1,559 bytes).
- Original files, with rows left: PipboyMapData 81; menus/PipboyMapMenu 50; MapMarker 6.

### C. What one meets in the first hours

All can run at once if the column "Needs first" allows it, but `weapon-bench` and `robots` come after `workbench`.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 22 | **Locks, terminals and hacking** (`locks-terminals`) | 111 | 138 | 42 | `menus/lock.rs`, `menus/terminal.rs`, and `f4-gameplay`: `hacking.rs` | stack, movie-objects; lockpicks need menu-models; `f4_core::formulas::locks` |
| 23 | **Favorites, books and holotapes** (`favorites`) | 100 | 118 | 29 | `favorites.rs`, `menus/favorites.rs`, `menus/book.rs`, `menus/holotape.rs` | item-lists; the book needs menu-models |
| 24 | **Trade** (`barter`) | 59 | 73 | 22 | `menus/barter.rs` | item-lists, `f4_core::formulas::trade` |
| 25 | **Making and growing the player** (`character`) | 95 | 111 | 48 | `menus/level_up.rs`, `menus/special.rs`, `menus/looks.rs` | stack, movie-objects; `2-progress`, `2-heads`; camera |
| 26 | **Models in menus** (`menu-models`) | 144 | 197 | 49 | `f4-scene`: `menus.rs`; `f4-ui`: `models.rs` | stack; lights and materials of `f4-render` |
| 27 | **Workbenches, cooking, power armor** (`workbench`) | 100 | 147 | 30 | `menus/workbench.rs`, `menus/cooking.rs`, `menus/power_armor.rs` | item-lists, `2-crafting`; models: menu-models |
| 28 | **Changing weapons and armor** (`weapon-bench`) | 143 | 180 | 68 | `menus/examine.rs`, `menus/examine/` | workbench, `2-weapons-made` |
| 29 | **Building a settlement** (`workshop`) | 99 | 118 | 57 | `menus/workshop.rs`, `menus/caravan.rs` | item-lists, menu-models, `2-settlements` |
| 30 | **V.A.T.S.** (`vats`) | 96 | 120 | 50 | `menus/vats.rs`, `menus/vats/` | hud-meters; the player's V.A.T.S. (slice 61 of the AI's map), combat |
| 31 | **Building robots** (`robots`) | 158 | 213 | 55 | `menus/robots.rs`, and `f4-gameplay`: `robots.rs` | workbench; models of actors (M6) |

**22. Locks, terminals and hacking.** Turning pick and lock, when a pick breaks; pages of a terminal with their conditions, text that appears letter by letter; the game of words with likeness, duds and brackets.
- Proof: C1: `HackingGame` with the same dice: the same board, and the same answer to each choice. This is the best one of the later slices, as it needs nothing else.
- 10 functions stand alone, such as `HackingGame::MoveSelection` 0x140bcdb50, `TerminalMenuUtils::GetCorrespondingMode` 0x140bcb580, `LockpickingMenu::CalculateDamagePickAngle` 0x14129dea0, `HackingGame::ConvertCharIndex` 0x140bcddc0, `HackingGame::SetSelection` 0x140bcdd40.
- Longest: `TerminalMenu::ProcessMessage` 0x140bc7d60 (2,648 bytes), `HackingGame::ChooseGameWords` 0x140bcc050 (2,005 bytes), `TerminalMenu::SetMode` 0x140bc87c0 (1,744 bytes).
- Original files, with rows left: menus/TerminalMenu 105; menus/LockpickingMenu 33.

**23. Favorites, books and holotapes.** The places for quick use, using them, components that are marked for search, and their part of a save; reading a book with its pages; notes and games on holotapes with the points that they store.
- Proof: C1: `FavoritesManager` from random series of actions, and the bytes of `SaveGame`. Books: the text after the tags of the owner's books.
- 8 functions stand alone, such as `FavoritesManager::DoesItemProvideComponentForFavoritedItem` 0x1412707b0, `FavoritesManager::GetQuickkeyInvEntry` 0x141271670, `FavoritesManager::IsModFavorite` 0x141270670, `FavoritesManager::IsComponentFavorite` 0x141270710, `HolotapeDataManager::HolotapeDataManager` 0x140b81da0.
- Longest: `HolotapeMenu::Call` 0x140b828a0 (2,332 bytes), `BookMenu::ProcessMessage` 0x141257b90 (1,888 bytes), `BookMenu::LoadBook` 0x141259250 (1,195 bytes).
- Original files, with rows left: menus/FavoritesMenu 56; menus/HolotapeMenu 34; menus/BookMenu 28.

**24. Trade.** What is offered but not paid yet, prices with charisma and perks, who pays what, investing in a shop, and what the trader buys at all. Prices are done (`Barter::price`).
- Proof: C1: made-up trades: the same caps owed, counts and values after each step.
- 9 functions stand alone, such as `BarterMenu::GetInventoryItemByListIndex` 0x140afbb90, `BarterMenu::GetCapsOwedByPlayer` 0x140afc3c0, `BarterMenu::ItemBarterData::GetBarterQuantity` 0x140b03920.
- Longest: `BarterMenu::DoItemTransfer` 0x140afb3f0 (1,923 bytes), `BarterMenu::UpdateBarterPropertiesOnList` 0x140afc6a0 (1,599 bytes), `BarterMenu::ProcessMessage` 0x140afa980 (1,272 bytes).
- Original files, with rows left: menus/BarterMenu 73.

**25. Making and growing the player.** The perk chart, SPECIAL with the name, and the editor of the face: pages, sliders, sculpting, presets. Rules of perks are in `2-progress`, faces in `2-heads`.
- Proof: C1: which perks can be taken and how each is described, for made-up levels. The editor: the state of the face after the same calls.
- 1 function stands alone, only helpers of lists.
- Longest: `LooksMenu::Call` 0x140b3f2c0 (7,780 bytes), `LooksMenu::LooksMenu` 0x140b3c330 (2,968 bytes), `LooksMenu::InitializeBoneRegions` 0x140b41580 (2,858 bytes).
- Original files, with rows left: menus/LooksMenu 55; menus/LevelUpMenu 34; menus/SPECIALMenu 22.

**26. Models in menus.** A scene of its own in front of a menu, with its camera, lights, mask and effects (`Interface3D`), and the item that one turns and brings nearer. Loading a model with changed materials.
- Proof: C1: places and turns of a model after the same moves, and the point in the world for a point on the screen (`GetWorldPointFromScreenPoint`). The picture: D.
- 14 functions stand alone, such as `Inventory3DManager::StartItemInterpolation` 0x14128d950, `Interface3D::Renderer::GetWorldPointFromScreenPoint` 0x140ae6e60, `GetCurrentRotationPositionFunctor<RotationPositionInfo>::operator()<Rotatio…` 0x141290610, `Interface3D::Renderer::InitialOffscreenTarget` 0x140ae9d00, `BSGraphics::Renderer::SetTexture` 0x140aec4b0.
- Longest: `Interface3D::Renderer::DrawModel` 0x140ae9020 (1,969 bytes), `Interface3D::Renderer::RenderPrepassesAndMenus` 0x140ae8110 (1,628 bytes), `Inventory3DManager::LoadInventoryItem` 0x14128a920 (1,625 bytes).
- Original files, with rows left: Inventory3DManager 101; Interface3DRenderer 71; UI3DSceneManager 14; BackgroundScreenModel 7; FlatScreenModel 4.

**27. Workbenches, cooking, power armor.** What all workbenches share: whose things are used, recipes and what they need, the question before building. Then cooking and chemistry, and the frame of power armor.
- Proof: C1: lists and requirements for made-up inventories. The rules are `2-crafting`'s: take them from there. `CookingMenu` and `PowerArmorModMenu` tell `ExamineMenu` a number when they are made, how things are lit up: 1 and 2.
- 4 functions stand alone, such as `WorkbenchMenuBase::GetInventoryFilterFlag` 0x140bebe50.
- Longest: `WorkbenchMenuBase::BuildSharedContainer` 0x140beb430 (1,349 bytes), `PowerArmorModMenu::EquipSelectedItem` 0x140ba4160 (1,235 bytes), `WorkbenchMenuBase::ProcessMessage` 0x140beab10 (1,175 bytes).
- Original files, with rows left: menus/PowerArmorModMenu 50; menus/WorkbenchMenuBase 38; menus/CookingMenu 34; menus/ExamineConfirmMenu 25.

**28. Changing weapons and armor.** Parts that fit, what each changes, naming, scrapping, and looking at the thing while it is changed.
- Proof: C1: for every weapon and armor of the owner, the parts that are offered, in order, and the changes that are shown. 68 KB: may take two sessions, cut by list and by actions.
- 4 functions stand alone, such as `ExamineMenu::GetCurrent3DLoaded` 0x140b1f7c0.
- Longest: `ExamineMenu::Call` 0x140b181b0 (3,772 bytes), `ExamineMenu::ItemSelect` 0x140b1de10 (2,803 bytes), `ExamineMenu::BuildConfirmed` 0x140b19c80 (2,664 bytes).
- Original files, with rows left: menus/ExamineMenu 180.

**29. Building a settlement.** The tree of what can be built, requirements, the bar with size and happiness, wires, storing and scrapping, and the map of supply lines.
- Proof: C1: the tree from the owner's records, with its order, and which part is shown for made-up perks. The rules are in `2-settlements`. What is held in the world: D.
- No function stands alone: each asks the movie or an object of the game.
- Longest: `WorkshopMenu::HandleEvent` 0x140befe80 (6,131 bytes), `WorkshopMenu::WorkshopMenu` 0x140bede90 (4,928 bytes), `WorkshopMenu::UpdateRequirements` 0x140bf3d80 (4,666 bytes).
- Original files, with rows left: menus/WorkshopMenu 96; menus/Workshop_CaravanMenu 22.

**30. V.A.T.S.** Targets and their parts, the chance to hit that is shown, actions in a row with their cost, going back, criticals, the time in between. One machine of states (`UpdateState`, 5,530 bytes).
- Proof: C1: the states for the same series of keys, with chances and costs from a table.
- 2 functions stand alone, such as `ActionInfo::ActionInfo` 0x140be37c0, `ThumbstickInputHandler::Process` 0x140be7680.
- Longest: `VatsMenuObj::UpdateState` 0x140bdbe40 (5,530 bytes), `VatsMenuObj::QueueAction` 0x140bd8890 (3,535 bytes), `VatsMenuObj::SetMenuState` 0x140bd78c0 (3,504 bytes).
- Original files, with rows left: menus/VATSMenu 120.

**31. Building robots.** A tree of parts, each at a place of another, which part may go where, and what is taken off and kept (`BuildABot`), with its menu.
- Proof: C1: `BuildABot::FindModTreeNode` and `CanModBePlacedAtIdx` stand alone; trees for the robots of Automatron (profile `dlc` for models).
- 7 functions stand alone, such as `BuildABot::FindModTreeNode` 0x1409e9350, `BuildABot::CanModBePlacedAtIdx` 0x1409e9560, `BuildABot::FindModTreeNode` 0x1409e9410.
- Longest: `RobotModMenu::onUpdateItemCard` 0x140bacd80 (3,375 bytes), `BuildABot::SetEnable` 0x1409e6e20 (2,844 bytes), `RobotModMenu::BuildConfirmed` 0x140bab5b0 (1,503 bytes).
- Original files, with rows left: BuildABot 132; menus/RobotModMenu 81.

### D. At the end, or not at all

`console` may come much earlier, as it helps with testing and needs only A.

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 32 | **The console** (`console`) | 79 | 101 | 29 | `menus/console.rs`, `console/` | stack; commands are in `shared-tesforms` |
| 33 | **Mods on the disk** (`mods`) | 70 | 103 | 47 | `menus/mods.rs` | main-menu, `1-drops2` |
| 34 | **The app for the phone** (`phone`) | 81 | 93 | 12 | `companion.rs`, if at all | pipboy-frame, the owner's answer |
| 35 | **What a Flash player needs** (`player-host`) | 89 | 144 | 19 | none: M8.2 | M8.2 |

**32. The console.** Lines and history, choosing an object with the mouse, hotkeys and macros, batch files, and the log that scripts and commands write to.
- Proof: C1: splitting lines, macros and batch files. What commands write goes through it: 828 calls come from `shared-tesforms`. Useful early, for testing.
- 5 functions stand alone, such as `DebugText::GetDebugText` 0x14211b8e0, `DebugText::GetText` 0x14211af80.
- Longest: `Console::DisplayRef` 0x14125c670 (3,066 bytes), `Console::ProcessMessage` 0x14125a810 (2,586 bytes), `ProcessCommand` 0x14125eb80 (2,228 bytes).
- Original files, with rows left: menus/Console 61; bsmenu/DebugText 34; menus/ConsoleLog 3; menus/ConsoleNativeUIMenu 3.

**33. Mods on the disk.** The list of plugins, turning them on and off, deleting, and the question whether to start again. What belonged to the service is dropped or has an answer: nobody signs in, no mod is banned.
- Proof: C1: the list that a movie is given (`PopulateLibraryPluginList`), for made-up folders. Most of `HandleAsyncCallbackResults` (15,116 bytes) has no work left: read it and say so.
- 5 functions stand alone, such as `ModManager::IsPluginBlacklisted` 0x140b6cfa0, `ModManager::IsModBlacklisted` 0x140b6d030, `ModManager::DeleteLibraryMod_ConfirmCallback::DeleteLibraryMod_ConfirmCallb…` 0x140b77020, `ModManager::ReportMod_CategoryCallback::ReportMod_CategoryCallback` 0x140b77350, `ModManager::ReportMod_ConfirmCallback::ReportMod_ConfirmCallback` 0x140b773b0.
- Longest: `ModManager::HandleAsyncCallbackResults` 0x140b70390 (15,116 bytes), `ModManager::AddModInfoToMap` 0x140b67cc0 (2,815 bytes), `ModManager::DoDeleteModFromLibrary` 0x140b6af60 (1,621 bytes).
- Original files, with rows left: menus/MainMenu_ModManager 81; menus/CreationClubMenu 22.

**34. The app for the phone.** A second screen for the Pip-Boy: it sends the tree of values over the network and takes 14 commands. Off by default (`bPipboyCompanionEnabled:General`).
- Proof: If it is wanted: the bytes for the same tree and commands. See "Questions".
- 6 functions stand alone, such as `PipboyObject::GetPrimitiveMember<float>` 0x1409fc280, `DropItemCommand::DropItemCommand` 0x1409f7ee0, `SetQuickkeyCommand::SetQuickkeyCommand` 0x1409fa590, `SetCustomMapMarkerCommand::SetCustomMapMarkerCommand` 0x1409f9fd0, `ToggleQuestActiveStatusCommand::ToggleQuestActiveStatusCommand` 0x1409fb6f0.
- Longest: `PipboyCompanionService::CreateCommand` 0x1409fda70 (700 bytes), `PipboyCompanionService::ProcessEvent` 0x1409fd750 (657 bytes), `PipboyCompanionService::ReceiveCompanionCommands` 0x1409fd490 (598 bytes).
- Original files, with rows left: companionapp/PipboyCompanionService 32; companionapp/commands/FastTravelCommand 9; companionapp/commands/ToggleQuestActiveStatusCommand 6; companionapp/commands/SortInventoryCommand 5; companionapp/commands/ToggleRadioStationCommand 5; companionapp/commands/DropItemCommand 4; companionapp/commands/PipboyCommand 4; companionapp/commands/SetQuickkeyCommand 4; companionapp/commands/ToggleComponentFavoriteCommand 4; companionapp/commands/UseItemCommand 4; companionapp/commands/CheckFastTravelCommand 3; companionapp/commands/SetCustomMapMarkerCommand 3; companionapp/commands/ClearIdleCommand 2; companionapp/commands/FastTravelCommandResult 2; companionapp/commands/LocalMapSnapshotCommand 2; companionapp/commands/PipboyCommandResult 2; companionapp/commands/RemoveCustomMapMarkerCommand 2.

**35. What a Flash player needs.** Files, pictures, memory, threads and Direct3D for Scaleform. **No slice to port:** when M8.2 has its player, these rows are `dropped` or `crate` in one go. Kept apart so that nobody begins with them.
- Proof: One thing to take over: how files are found (`BSScaleformFileOpener::OpenFileEx`) and pictures named (`img://`), which `f4_oracle::scaleform` already answers.
- 21 functions stand alone, such as `Scaleform::Render::Matrix2x4<float>::Prepend` 0x14204f140, `BSGFxEventBuffer::GetMouseEvent` 0x14211ce70, `Scaleform::Render::D3D1x::MappedTexture::MappedTexture` 0x14204e110, `BSGFxEventBuffer::GetKeyEvent` 0x14211cda0, `BSGFxEventBuffer::GetGamePadAnalogEvent` 0x14211cf20.
- Longest: `BSResource::Streamer<BSResource::RHandleType<BSResource::Entry<ScaleformFil…` 0x142119af0 (987 bytes), `BSResource::REntryCache<BSResource::EntryCacheTraits<ScaleformFile::FileDat…` 0x142114cc0 (904 bytes), `BSScaleformFileOpener::OpenFileEx` 0x142114720 (885 bytes).
- Original files, with rows left: bsmenu/BSScaleformFileOpener 84; bsmenu/win32/BSScaleformRenderer_Win32 33; bsmenu/BSScaleformImageLoader 13; bsmenu/BSScaleformExternalTexture 7; bsmenu/BSGFxEventBuffer 5; bsmenu/BSScaleformRenderer 2.


## 5. Rules for the ledger

As for the AI, every rule looks at the machine code, together with the real name from the program database. A name alone never closes a row. Functions are compared across the executable: two have the same code if all instructions, registers, numbers and data are the same, and if what they call has the same code again, as deep as it goes.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| copy | `merged` | 1,941 | From the same line of the original source (or, without a line, the same member of the same template) as another open function, and the same code. Allowed to differ: tables of virtual functions, static data with the same name, and a call to the method with the same name of another class. That method keeps its own row |
| delete | `generated` | 780 | "Deleting destructors": call destructors and free memory |
| destroy | `generated` | 273 | Destructors that only call others, free memory, count down references, and set zeros or tables in the object itself |
| exit | `generated` | 939 | What is handed to `atexit`, with the same conditions. Globals may be set to zero, as the program ends |
| start | `generated` | 524 | Start-up code that only makes an empty list, a lock, or a name |
| create | `generated` | 99 | `TMenuFactory::CreateMenu` and `BSGFxObject::make_unique_ptr`: allocate, then call a constructor. Not if the constructor is told a number |
| closure | `generated` | 100 | `std::function`: copying, moving, comparing types and deleting. Not running it |
| container | `generated` | 750 | Members of arrays, hash tables, arenas, smart pointers and optional values that add, remove, copy, grow or clear. Without functions given by the caller, without static data, without any number that is not zero |
| bnet | `dropped` | 190 | Section 3 |

A row that is `merged` names one that is still `todo`. Whoever ports that one ports all its copies.

**What differs from the rules for the AI:** destructors and deleting ones may also set the pointer to the one instance of their own kind to zero (`pinstanceS`), as the one instance will be a field. Hash tables may compute the number of a key. `BSTOptional` may write that there is a value. `closure` is new. The rule `layout` was not used.

**What stays `todo` although it looks the same:**

- Destructors that take themselves out of a list of listeners, give back a context of keys, a mode of the HUD, a layer of input or a sound. That is work: in Rust something has to do it when a menu closes.
- Start-up code that registers a menu (`g_…Factory`, 49 rows): it says which name belongs to which menu.
- Start-up code with lists of modes, constants and matrices.
- Functions that give a name (`InterfaceStrings::Q…`, `HUDMode::Q…`, `nsHUDMarkerData::QCS…`): slice 1 writes them down and tests each.
- Walks with a function of the caller (`ForEach`), and values that are worked out once and kept (`BSTCachedCalculation`, 79 rows): the function is inlined, and is the work.

### How the rules were checked

For each rule 50 random rows were drawn and read: all calls and every write to memory, and for copies each difference to the other function. Then the rules were finished, and another 50 were drawn from what the final rules cover. **In the final samples, all 400 rows were right.** What came out before that:

| Rule | Found | Repaired by |
|---|---|---|
| create | 2 of 50 in the first sample: `CookingMenu` and `PowerArmorModMenu` tell the constructor which way of lighting things up they want (1 and 2) | No constructor that is told a number |
| bnet | Reading the whole list: rows that open functions use as well were in it, such as `LooksMenuUtils::ResetLooksMenuUtilsOnModGameReset`, which has to stay | A row goes only if everything that uses it goes |
| others | None | |

**A second check, with code that knows nothing of this one:** `tools/checking/merged.py` of the private repository compares each `merged` row with the one that it names. All 1,941 pairs have the same instructions with the same numbers.

**Limits.** `delete`, `destroy` and `create` say nothing about the constructors and destructors that they call: those have rows of their own. Registers are followed through all branches, but what a function does with memory that it got from elsewhere is only known as "other memory", and then the row stays open.

### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rules were final. In the first ones, rows can be in that the final rules leave open.

**copy**, 1,941 rows

- first: 1409fa320 140a09700 140a0fdc0 140a178c0 140a18240 140a20c40 140a22ed0 140a23720 140a265f0 140a2aa00 140a2e210 140a382a0 140a4c2a0 140a57430 140a5f6a0 140a62b30 140a72ff0 140a7cdf0 140a81010 140a83670 140a8d210 140a8e280 140a9bad0 140aa3bc0 140aa8b00 140aa9af0 140ab0080 140ac2e00 140aff2f0 140b0d4d0 140b44eb0 140b5af60 140b60890 140b74c60 140b926e0 140bcec70 140bfc110 140c056c0 140c0a2b0 140c2eae0 140c2f710 140c42540 141267d50 141272c60 141282520 1412826c0 141287580 14129b360 1412b3900 1412c4220
- final: 140a06220 140a12b30 140a229d0 140a22ed0 140a31480 140a34e30 140a41320 140a4d950 140a5f6a0 140a5fcb0 140a60950 140a6be80 140a712f0 140a75b80 140a79e20 140a7ca90 140a7eb90 140a80450 140a95f90 140aabc40 140acce70 140acd770 140ad3690 140ad4630 140ad8960 140ae0440 140aff170 140b0d1b0 140b2dd80 140b32df0 140b37220 140b7a180 140b83b30 140b926e0 140b992a0 140ba2b10 140bc4310 140be66a0 140bf9f80 140c01c60 140c06900 140c16420 140c1b6c0 140c290d0 140c2eb20 141260230 1412894c0 1412946e0 14129f6e0 14204fee0

**delete**, 780 rows

- first: 1409f7c40 1409fc3d0 140a05290 140a151a0 140a15600 140a2f950 140a35e60 140a42fc0 140a4b410 140a5a550 140a5a690 140a5b400 140a78cd0 140a7dc20 140a82d00 140a82d70 140a86c00 140a8d3e0 140a9fc70 140aae380 140aae440 140ac93a0 140ac96c0 140aca0c0 140ad7420 140b07e60 140b16fa0 140b2ff00 140b30210 140b5c150 140b78bd0 140b81920 140b84518 140b97880 140ba25c0 140be5710 140c090f0 140c192c0 140c2d820 140c2d940 140c39c80 140c3e998 141259e80 1412697e0 14126e580 141274b00 141283cf0 141284000 1412b8ba0 142048190
- final: 1409f8450 1409f9e60 1409fab40 140a05370 140a0c030 140a14e30 140a1f3e0 140a22344 140a298e0 140a29b60 140a42f20 140a4b340 140a5b4d0 140a6e980 140a6ead0 140a82bb0 140a82c90 140a86da0 140a8d170 140a9f9c0 140aa0170 140aae2d0 140aca050 140ae3e90 140b13f30 140b171c0 140b2ff00 140b301a0 140b5be80 140b78760 140b78840 140b78f20 140ba7d3c 140ba7de0 140ba9c40 140bb51a0 140be4fc0 140be5400 140be54c0 140c03cd0 140c09320 140c32990 140c3e9ec 140c4a580 140c4c5b0 1412841c0 1412aa0b0 1420f3930 142112d70 1421170b0

**destroy**, 273 rows

- first: 1409f8e60 140a009a0 140a025a0 140a050c0 140a08210 140a13050 140a13330 140a13c60 140a1e6f0 140a32c90 140a37d50 140a41ac0 140a421f0 140a51a60 140a58390 140a586b0 140a58930 140a58c50 140a58d90 140a598c0 140a78320 140a7d210 140a7d2b0 140a7d3f0 140a827e0 140a85f70 140a8c770 140a8c900 140a9d180 140ac4770 140ac4950 140ac4b30 140ac5310 140ac5a80 140b074d0 140b2f650 140b5ab10 140b5b0a0 140b5b7f0 140b843a0 140bbaec0 140bd1580 140c08a80 141259db0 1412744f0 1412c4160 1420479c0 142050260 142110090 142112390
- final: 1409e66a0 1409f8e60 140a009a0 140a04bb0 140a04fa0 140a12f90 140a13650 140a1e8a0 140a258c0 140a358f0 140a41ac0 140a41b80 140a42010 140a51a60 140a58430 140a586b0 140a589d0 140a58c50 140a58ed0 140a598c0 140a6cbc0 140a6cf80 140a783c0 140a85f70 140a8c860 140a8c9a0 140a9d180 140a9d220 140a9d970 140ac4770 140ac4a90 140aeb8c0 140b074d0 140b5b0f0 140b5b7f0 140b77b80 140b77e20 140b78070 140b81e00 140bb4a20 140be4020 140c089c0 140c3e810 140c46ab0 1412830a0 1412b7980 1420477e0 1420479c0 14204e400 142050260

**exit**, 939 rows

- first: 142bc6e90 142bc6fc0 142bc7970 142bc8730 142bc8740 142bc8d10 142bc8f00 142bc8fd0 142bc8fe0 142bc9360 142bc93e0 142bc9410 142bc94b0 142bc97a0 142bc9820 142bc99b0 142bc9b90 142bca060 142bcc6d0 142bcc6f0 142bccad0 142bcd270 142bce1b0 142bce3e0 142bcedf0 142bcf010 142bcfa00 142bd1130 142bd1300 142bd1e60 142bd2810 142bd38f0 142bd3980 142bd3990 142bd39d0 142bd3d30 142bd4360 142bd4420 142bd4580 142bf0900 142bf11f0 142bf1b50 142bf1e10 142bf3fd0 142c00ba0 142c00bf0 142c00ed0 142c00f00 142c00f20 142c011f0
- final: 142bc6ff0 142bc70d0 142bc73b0 142bc84f0 142bc8710 142bc91b0 142bc92b0 142bc92c0 142bc93d0 142bc9790 142bc9820 142bc9830 142bc9840 142bc9870 142bc99f0 142bc9a90 142bc9b50 142bc9be0 142bcac30 142bcba10 142bcbe50 142bcc6a0 142bcc700 142bcc950 142bccaf0 142bcd260 142bcef70 142bceff0 142bcf030 142bcf660 142bcf6d0 142bcf750 142bcf770 142bcf9e0 142bd24f0 142bd26c0 142bd28d0 142bd28f0 142bd2920 142bd3540 142bd3570 142bd3df0 142bd3f40 142bd4370 142bd4430 142bd45d0 142bf4f20 142c00af0 142c01030 142c01200

**start**, 524 rows

- first: 142a75870 142a75b70 142a75b80 142a772a0 142a790b0 142a791c0 142a82b40 142a84450 142a844e0 142a84660 142a846f0 142a84720 142a859d0 142a85a80 142a86180 142a86190 142a87230 142a87a50 142a87ba0 142a87cc0 142a87d80 142a88050 142a88fd0 142a8a3e0 142a8eaf0 142a8ed10 142a8f220 142a8f310 142a8f6b0 142a90f30 142a91020 142a915f0 142a91920 142a91be0 142a91ec0 142a924f0 142a925b0 142a92910 142a92b00 142a931a0 142a93360 142a93720 142a93c40 142a93ca0 142a93ec0 142acdc60 142ace1e0 142acf3d0 142ad1390 142b15400
- final: 142a75960 142a76120 142a764c0 142a791c0 142a79250 142a792e0 142a79370 142a79400 142a843f0 142a84480 142a84510 142a84570 142a85fd0 142a878d0 142a87900 142a879c0 142a87a50 142a87cf0 142a88020 142a880b0 142a88e50 142a891b0 142a891e0 142a89210 142a8daa0 142a8e4e0 142a8ece0 142a8ee00 142a8f5f0 142a8f6b0 142a90f00 142a91020 142a91050 142a910e0 142a916e0 142a91a60 142a91af0 142a920b0 142a92110 142a92790 142a930e0 142a93530 142a93c70 142a9aa60 142ac6e80 142ac7ab0 142acb7a0 142acdc30 142ace210 142ace410

**create**, 99 rows

- first: 140b06c00 140b06cd0 140b08260 140b0fbe0 140b0fd80 140b0ff20 140b100c0 140b10180 140b14380 140b17220 140b308a0 140b32c00 140b34480 140b34500 140b3b0c0 140b3b180 140b3b240 140b3b7e0 140b44bd0 140b597b0 140b59870 140b59930 140b5d190 140b80ff0 140b810b0 140b979d0 140ba7f10 140ba9930 140bbe530 140bbe5f0 140bbe830 140bbecb0 140bbefb0 140bbf070 140bc6b80 140bd25e0 140bd2660 140be29c0 140be6330 140be9c30 141268c90 141269b10 14126a910 14126aa90 14126aff0 14126c860 14126e840 141284fc0 141285040 1412afb70
- final: 140b02070 140b02140 140b06da0 140b08260 140b0fe50 140b100c0 140b10180 140b34480 140b34500 140b3b0c0 140b3b240 140b43cc0 140b44bd0 140b597b0 140b59930 140b599f0 140b5d190 140b7d670 140b80cf0 140b80db0 140b80e70 140b819c0 140b979d0 140ba2720 140ba9db0 140bb5780 140bbac50 140bbb180 140bbe5f0 140bbe770 140bbe830 140bbe8f0 140bbea70 140bbeef0 140bbf070 140bc6990 140bd25e0 140be29c0 140be9c30 140c03f60 141268c90 141269b10 14126a910 14126aa90 14126c860 14126e840 141285040 14129bb90 14129f5f0 1412af7f0

**closure**, 100 rows

- first: 140b5df90 140b5e070 140b5e1c0 140b5e2d0 140b5e330 140b5e390 140b5e3f0 140b5e450 140b5e650 140b5e6b0 140b5e700 140b5e880 140b5eab0 140b5eac0 140b5ead0 140b5eae0 140b5eaf0 140b5eb00 140b7a100 140b7a1c0 140b7a1d0 140b7a300 140b7a310 140c30590 140c30650 140c306c0 140c30780 140c307e0 140c308a0 140c30ac0 140c30ae0 140c30b00 140c30b40 140c30ba0 140c30d30 140c30ea0 1412a6da0 1412a6ec0 1412a7050 1412a70b0 1412a7110 1412a7170 1412a72e0 1412a72f0 1412a7300 1412a7320 1412a74d0 1412a7530 1412a7610 1412a7630
- final: 140b5df20 140b5df90 140b5e000 140b5e070 140b5e0e0 140b5e150 140b5e1c0 140b5e270 140b5e3f0 140b5e650 140b5e660 140b5e6f0 140b5e700 140b5e730 140b5e810 140b5e880 140b5eab0 140b5eac0 140b5ead0 140b5eb10 140b79fc0 140b7a0a0 140b7a100 140b7a1c0 140b7a1d0 140b7a200 140b7a300 140b7a310 140c305f0 140c30720 140c30780 140c307e0 140c30840 140c30900 140c30b00 140c30c00 140c30cd0 140c30d30 140c30e90 1412a5d50 1412a6790 1412a6da0 1412a6e10 1412a6f90 1412a6ff0 1412a7050 1412a7170 1412a72f0 1412a7320 1412a74d0

**container**, 750 rows

- first: 1409f6000 1409f6110 140a189c0 140a18b40 140a20970 140a334f0 140a343a0 140a74660 140a747e0 140a7e760 140a83820 140a973a0 140aa1b60 140aaee40 140aaeec0 140ab5a50 140ab5b10 140acb400 140ad2df0 140ad7280 140af7d80 140af80e0 140b142e0 140b433b0 140b45a80 140b5c9f0 140b5d730 140b8cda0 140ba8190 140ba84f0 140bb59e0 140bd2f10 140be80a0 140be85e0 140bfbe00 140c1bba0 140c1bef0 140c1c860 140c3aad0 140c440e0 140c478b0 140c47a00 140ca1980 141262140 141262420 141285100 1412939b0 1412c52d0 142115ca0 1422e7070
- final: 1409f4d30 1409f6710 1409f6e90 140a011b0 140a47500 140a62060 140a620c0 140a7e760 140a99fa0 140aa5ac0 140aaee30 140ad9120 140aec0a0 140b29ff0 140b45d00 140b5cb80 140b5ccf0 140b5d730 140b5f000 140b5f2f0 140b7a540 140b8bd40 140b8cda0 140b98400 140bb5550 140bb6510 140bc0e10 140bd2870 140be5ce0 140be6460 140be64e0 140c1a540 140c1e920 140c2e530 140c2f2e0 140c3a290 140c43590 140c43e40 141262470 141262710 141274ba0 141276220 1412780c0 1412954c0 1412960d0 1412ac780 1412c5020 142048a80 142117620 1424193a0

**dropped**, 190 rows: all were looked at, by name and by who uses them.


### For `DECISIONS.md`

> **Bulk rules for the menus (5,596 rows).** The rules for the AI also hold for `game-interface`, `bsmenu` and `game-dialogue`, with the additions in `notes/2-map-interface.md`, section 5: `std::function` is `generated` but for running it, and factories only if the constructor is told no number. The shop of the Creation Club, finding and loading mods, and the PNG reader for their pictures are `dropped`.

## Records

- **Marked** with `cargo xtask mark -`, from a list with 222 lines: one line `generated` with 3,465 addresses, one line `dropped "no Bethesda.net (the owner)"` with 190, and `merged <address> <copies>...` for 220 functions. The ledger has the result, row by row.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`.
- **Tools for the other maps** are in the private repository, branch `claude/2-map-interface`, in `tools/reading/map/`, with a README: names, lines and code of all functions in one file (40 seconds), which functions have the same code, what each calls and writes, the rules, samples, and the numbers of this note.

## Not tested, and open

- No function of the executable was called, and no movie was run. Which functions stand alone follows from their code.
- The numbers "real" and "left" follow from rules, not from reading. About 1,000 rows were read, 800 of them for the samples.
- Calls through tables of virtual functions are missing from "calls", "is called by" and the list of who sends messages.
- What a slice is for was written from names, callers and a few functions that were read, and not from reading each file.
- `1-drops2` changes six rows of `game-interface` and is not in `main` yet. They are `todo` here, and were not touched. Git may still see a conflict between the two in that ledger, as the lines beside them changed.

Questions for whoever plans:

1. **Is the Pip-Boy on the phone wanted?** Slice 34, 12 KB, and `bscompanion`. It is off by default. If not, all of it can be `dropped`.
2. **Who owns `game/dialogue`?** `2-dialogue` names the folder as its source, and slice 16 needs it. This map leaves its 52 open rows to `2-dialogue`.
3. **Which player runs the menus?** M8.1 is running. Slices 2 to 4 need only the trait `Movie`, but their proof with a movie needs the player.

## Slices that should follow

First the empty files of `f4-ui`. Then **1 (`names`)**, **2 (`stack`)** and **3 (`movie-objects`)**. Three later ones need no movie and nobody else for their largest part, and could begin at once: **the tree of 17 (`pipboy-frame`)**, **the cards of 15 (`item-lists`)** and **hacking in 22 (`locks-terminals`)**.
