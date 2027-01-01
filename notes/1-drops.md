# 1-drops: what the game asks of Bethesda.net, and dropping it

No new dependency. No code: only rows of `ledger/bnet.csv` and this note.

## Result

- **`src/bnet` is dropped**: its 4,673 rows that were `todo` say `no Bethesda.net (the owner)`. The other 1,823 were `dropped` before, as nothing refers to them. Nothing in the folder stays `todo`.
- **`src/jsoncpp` is not dropped, not a single row.** Bethesda.net never calls it: its library has a JSON reader and writer of its own. All users of jsoncpp are in the game, see below.
- **No code of the game itself calls into `src/bnet`.** Between the two lies `src/bsplatform`, a layer that belongs to Bethesda.net as well. 92 functions of the game call that layer: 88 in three menus and 4 in the main loop. They are the list that later tasks need.

| Functions that are not dropped and call into `src/bnet` from outside | Before | After |
|---|---:|---:|
| All | 485 | 485, all into dropped code |
| of `bsplatform` | 300 | 300 |
| of `bsscript`: really part of Bethesda.net's library, filed in the wrong folder | 185 | 185 |
| of any other folder | 0 | 0 |
| Callers of a row of `bnet` that is still `todo` | 485 | 0 |

These 485 have rows that this task does not own. They should go next, see "Slices that should follow".

## What the game wants, and what answers instead

Every function here calls the layer in `bsplatform`. Its singleton is read by 72 functions of the game, and all of them are among the 92. Scripts (Papyrus) ask for nothing.

### 1. Is one signed in, and sign in (main menu, mod menu, Creation Club menu)

- **Wants:** whether an account is signed in; to sign in by Steam or by name and password; to link the two, make a quick account, sign out, and show and accept the legal documents.
- **Where:** `LoginFunctions` in the main menu, and the same functions again in `ModManager` and `CreationClub`: `BeginLogin`, `DoStandardLogin`, `AttemptLogin`, `DoLinkedLogin`, `SteamAuthLoginCallback`, `SteamAuthLinkCallback`, `PopulateEULA`, `AcceptLegalDocument`, `CreateQuickAccount`, `ReturnToLoginAfterFailure`.
- **Instead:** never signed in, and nobody is asked to. With the default `bAutoSkipMainMenuLogin=1` the original already goes on without a login: `LoginFunctions::OnLoginFinished` calls `OnLoginSuccess` of the menu's movie, whatever the service says.
  The port does only that. The other calls that the movie can make (`attemptLogin`, `PopulateEULA`, `createQuickAccount`, `AcceptLegalDoc`) must exist and do nothing, as menus of mods may contain them.

### 2. Message of the day and state of the service (main menu)

- **Wants:** the news text, and whether the Creation Club can be reached. Asked in `MainMenu::ShowMenu` and after the login.
- **Where the answer goes:** the movie is told by `SetCreationClubAccess`.
- **Instead:** no news, and `SetCreationClubAccess(false)` once. `GetShowCreationClubOption` always says yes in the original; the port should say no.

### 3. The list of banned mods (main menu, at start)

- **Wants:** the IDs of mods that Bethesda has banned. The original then turns off their plugins in `Plugins.txt`, if a mod from Bethesda.net brought them, and says that the game has to start again (`StartMenuBase::InitialGetBlacklistCallback`).
- **Instead:** an empty list. So no plugin is ever turned off by a server. This is a row for CHANGES.md.

### 4. The mod menu: finding and loading mods

- **Wants:** categories, search, details, pictures, subscribing, favourites, rating, reporting, and the download itself (a tar archive, `.ckm`, that is unpacked into the folder of the game).
- **Where:** most of `ModManager`, above all `PopulateModData`, `StartCategoryRefresh`, `SearchForMods`, `PopulateDetailedInfo`, `StartModDownload`, `LoadThumbnail` and `HandleAsyncCallbackResults`.
- **Instead:** nothing. All of it goes, and with it the PNG reader that both menus carry for the pictures, and `BTar::Extract`, which only these two menus call.

### 5. The mod menu: mods that are on the disk. This has to stay

Nothing of this is in `src/bnet`, and only some of it asks `bsplatform` at all. It is in `game/interface/menus/MainMenu_ModManager*`, `shared/fileio/BGSPluginsFile*` and `bssystemutilities/BSGameDataSystemUtility.cpp`:

| What | Function | Without Bethesda.net |
|---|---|---|
| List the plugins in `Data` with size, place and whether they are on. Leaves out the main plugin, official add-ons and creations | `PopulateLibraryPluginList` | Works. The original fills the list before it tries to sign in |
| Turn a plugin on or off | `InstallMod_NonBNet`, `UninstallMod_NonBNet` | Works |
| Turn a whole mod on or off, by its manifest | `InstallMod_NoUpdate`, `UninstallMod_NoUpdate` | The menu gets a mod's title only from the service, and its entries start from that. Show the plugins by file name instead |
| Write `Plugins.txt`: the header, then a plugin per line, with a star in front if it is on. Leaves out add-ons and creations. Then load the order again | `SetLoadedPlugins`, `PluginsFile::WriteOut` | Works |
| Turn off plugins whose masters are gone | `FixModDependencies` | Works |
| Delete a mod | `DoDeleteModFromLibrary` | Works, and is the one place that takes another way when nobody is signed in: with a manifest it deletes all files that this lists, otherwise the plugin and its two archives |
| Turn off or delete all | `DisableAllMods`, `DoDeleteAllMods` | Works, but for cancelling downloads |

- **Manifests** are text files `Mods/<id>-<version>.manifest` (the folder is the setting `sModsDownloadDirectory`), with one path per line. Mods that were downloaded with the original have them. Their plugins load from `Data` like any others, so they work without the manifest. It only says which files belong together when one deletes the mod.
- **Reading `Plugins.txt` and `Fallout4.ccc` is done** (`f4_forms::load_order`, `f4_platform`). Writing `Plugins.txt` is not.
- **The movie must get to the library without a login.** In the original the login screen comes first if nobody is signed in. Not tried: what the movie shows if it is told `OnLoginSuccess` and gets no categories. That needs the player of M8.
- `GetShowBethesdaNetOption` is the setting `bEnablePlatform:Bethesda.net`, by default on. It shows the entry "Mods", so the answer stays yes as long as that menu manages mods on the disk.

### 6. The Creation Club menu

- **Wants:** the shop: categories, featured and bought creations, details, pictures, the balance of credits, buying (with Steam's overlay), downloads and updates.
- **Where:** `CreationClubMenu*`, 35 functions. It is a menu of its own, opened by `EnterCreationClub`.
- **Instead:** nothing. The menu is not offered (group 2). If something opens it all the same, it should close again.
- **Creations that are on the disk go on working.** The game loads the plugins that `Fallout4.ccc` lists if they exist, and asks nobody whether they were bought. Their manifests are in `Creations/` and only the shop reads them.
- `LooksMenuUtils::ResetLooksMenuUtilsOnModGameReset` is called when this menu is closed with changes, before the game starts again. It is not part of the shop.

### 7. Which add-ons are there

- **Nobody asks Bethesda.net.** The layer can list what an account owns (`GetEntitlementsListAsync`, `RefreshSteamEntitlements`), but nothing in the game calls that.
- The main menu's list of add-ons asks `BSSystemUtility`, which asked Steam. The loader looks for the seven files itself (`BSWin32GameDataSystemUtility::EnumerateDLCPackages`). The port does the latter in both places, as DECISIONS.md says for Steam.
- Also by file name, and without any service: whether a plugin is an add-on or a creation (`IsDLCMasterOrCCFile`), for the ready-made faces of characters, for the workshop menu, which marks what is new, and for group 5.

### 8. Events for statistics, and errors

- **Wants:** to report that a menu was opened (main, mods, Creation Club) and that something failed.
- **Instead:** nothing.

### 9. The main loop

- **Wants:** to make the layer (`Main::StartUp`), let it work in each frame (`Main::OnIdle`), tell it that the window was suspended (`SystemUtilityEventNotificationCallback`) and take it down (`Main::Shutdown`). `MainMenu::ProcessMessage` starts it, and tells it when the user of a console changes.
- **Instead:** nothing. Nothing else hangs on these calls.

### All 92 functions

`#` is the group that a function belongs to most; those marked `all` handle the answers to everything that their menu asked.

| Menu | # | Addresses |
|---|---|---|
| Main menu (17) | 1 | 0x1412a2dd0 0x1412a3040 0x1412a3140 0x1412a32e0 0x1412a3680 0x1412a3ac0 0x1412a3c00 0x1412a3e90 0x1412a4320 0x1412a47a0 0x1412a4a10 |
| | 2 | 0x1412a2b20 0x1412a35b0 |
| | 3, 9 | 0x1412a07e0 |
| | 8 | 0x1412a1020 0x1412a1d60 0x1412a27c0 |
| Mod menu (36) | 1 | 0x140b64fa0 0x140b653c0 0x140b65510 0x140b65760 0x140b6bac0 0x140b6bf60 0x140b6c020 0x140b6f350 0x140b6f470 0x140b6f770 |
| | 4 | 0x140b64dc0 0x140b65b70 0x140b678e0 0x140b67bc0 0x140b689c0 0x140b68be0 0x140b68e00 0x140b69020 0x140b69240 0x140b69670 0x140b698d0 0x140b6a720 0x140b6c2c0 0x140b6d0c0 0x140b6d420 0x140b6d750 0x140b6ddf0 0x140b6ef20 0x140b6f7e0 0x140b755a0 0x140b77180 0x140b771f0 0x140b79710 |
| | 5 | 0x140b6af60 0x140b745b0 |
| | all | 0x140b70390 |
| Creation Club (35) | 1 | 0x140b4b910 0x140b4ba30 0x140b4c0b0 0x140b4c570 0x140b4c6c0 0x140b4c8e0 0x140b4ec70 0x140b4f120 0x140b4f1e0 0x140b54e20 |
| | 6 | 0x140b4b860 0x140b4beb0 0x140b4c3e0 0x140b4ce90 0x140b4ea40 0x140b4f7d0 0x140b4fb70 0x140b500b0 0x140b50190 0x140b509d0 0x140b54f60 0x140b551f0 0x140b553f0 0x140b56cf0 0x140b58160 0x140b581b0 0x140b58330 0x140b5a520 0x140b5a740 0x140b5cbf0 0x140b5d0f0 0x140b5d140 0x142a859e0 |
| | all | 0x140b51f70 0x140b559b0 |
| Main loop (4) | 9 | 0x140d360a0 0x140d36e50 0x140d38e60 0x140d3fd60 |

## The reverse: what of `src/bnet` others use

Nothing. Its strings, arrays, pointers, JSON, paths and threads are used by itself, by `bsplatform`, and by the part of its library that is filed under `bsscript`. 29 tables of virtual functions mix functions of `bnet` with others, and those others are all callbacks in `bsplatform`.

General code that others use does lie **among** Bethesda.net's, but in folders that this task does not own. It must not be dropped along with them:

| What | Row in | Used by |
|---|---|---|
| zlib's `compress2`, 0x14259b3a0 | `bsplatform` | ActionScript's `ByteArray.compress` in Scaleform. `flate2` |
| SHA-1 and SHA-256, 0x142641e00 0x142641e60 0x142641f90 0x14263fdf0 | `bsplatform` | `CryptLibrary`, which only `bnet` calls: may go with it |
| AES in counter mode, such as 0x1426d3eb0 0x1426d4270 0x1426d4310 0x1426d4370 | `bsscript` | the same |

## jsoncpp

52 functions of the game that are not dropped call it, and none of `bnet`, `bsplatform` or `bsscript`. So all 439 rows that were `todo` stay so.

| Who | What for | State |
|---|---|---|
| `BSShaderData` (3) | Materials in JSON | ported, with `serde_json` |
| `BSGeometrySegmentData` (2), `BSGraphicsUtility` (2) | Segments of meshes (`.ssf`) | the first is ported |
| `TESRace` (2), `TESObjectARMA` (1), with a helper in `GlobalFunc` (1) | Regions of the face (`<race>FacialBoneRegions<sex>.txt`) and how bones scale with armour (`.sclp`) and the shape of the body | `todo` |
| Pip-Boy data, its phone app and `bscompanion` (35) | Messages to and from the app on a phone | `todo`; no decision yet whether the app is ported |
| `bsdiag/JSONMetaData` (5) | Describes types and ranges of values as JSON. What for was not looked into | `todo` |
| `facegen/lastError` (1) | Only `std::string::append`, whose one copy is filed under jsoncpp | |

`serde_json` can replace all of it. Whoever marks the rows as `crate` should first compare how lenient the two are with comments and trailing commas (HANDOFF.md, section 4) on the files of faces and bones, as mods may bring such files too.

## How it was found

- **A scan of each byte of the code** for relative addresses, the one behind the ledger's rule on unused functions. It can only err by naming too many: 671 functions outside that call `bnet`, and 76 that call jsoncpp.
- **LLVM's disassembly of the whole code**, with calls, jumps and every address that is loaded: 485 and 52. Each of these is also in the scan. The other 186 and 24 were disassembled again, each from its own first byte, so that a wrong start cannot hide a call: not one of them has any.
- **Tables:** each run of pointers to functions in the data that has one of `bnet`, and who loads it. Nobody does but `bnet`, and one function that sets up a global of the library.
- **Globals** that the game and the layer share: the singleton, two settings of Bethesda.net, and the language (`sLanguage`), which the layer only reads. Objects of the C++ library were left aside.

Not seen this way: an address that is computed while the game runs. The source shows none.

## The 50 random rows of `bnet`

Drawn from the 4,673 with Python's `random.sample`, seed 20270101. The source of each was read, and its callers and tables looked up. All 50 belong to Bethesda.net only.

| Address | What | Address | What | Address | What |
|---|---|---|---|---|---|
| 0x1425a7b50 | format string | 0x1425ac970 | add country | 0x1425ead40 | library setting |
| 0x1425ec710 | collect jobs | 0x1425fd5b0 | make callback | 0x142600110 | log resume |
| 0x142602f80 | Twitch request | 0x142605400 | external account | 0x14260b1f0 | error report |
| 0x1426130a0 | shop request | 0x142617400 | upload failed | 0x1426176d0 | callback's error |
| 0x142617b00 | copy callback | 0x14261af00 | byte array | 0x14261f040 | network log |
| 0x14261f1f0 | empty string | 0x14262b680 | owned result | 0x14262d400 | edit mod |
| 0x142637d70 | author's error | 0x1426386b0 | list notifications | 0x14263e1d0 | delete rating |
| 0x14263f2a0 | operation's number | 0x14263f710 | delete request | 0x142647870 | close connection |
| 0x142648190 | copy string | 0x142651470 | free user | 0x142657bc0 | callback's error |
| 0x14265cca0 | delete request | 0x14265e380 | answer's text | 0x142666460 | answer's length |
| 0x1426693f0 | copy callback | 0x142673b20 | HTTP header | 0x14268f5c0 | shop text |
| 0x14268ffe0 | move pointer | 0x142699bf0 | JSON escapes | 0x14269bc50 | download error |
| 0x14269c7d0 | download parts | 0x14269e430 | file download | 0x1426b0590 | grow array |
| 0x1426b42d0 | reserve string | 0x1426b4630 | reserve mods | 0x1426b6ce0 | close transport |
| 0x1426b96e0 | random ID | 0x1426bcbf0 | make callback | 0x1426bd9e0 | legal request |
| 0x1426becf0 | free callback | 0x1426bed90 | free result | 0x1426c7280 | answer's extras |
| 0x1426c7eb0 | external login | 0x1426cfff0 | last element | | |

No sample of jsoncpp, as nothing of it was dropped.

## Ledger

One command, `cargo xtask mark -`, with one line: `dropped`, `no Bethesda.net (the owner)`, and the address of every row of `ledger/bnet.csv` that was `todo` (4,673). `cargo xtask ledger` passes: 148,664 `todo` before, 143,991 after.

## For DECISIONS.md

- **Bulk rule: 4,673 functions of `bnet` are `dropped`**, as all that call them from outside belong to Bethesda.net too (`bsplatform`, and a part of its library filed under `bsscript`). 50 random ones were read.
- jsoncpp is not Bethesda.net's and stays.

## For CHANGES.md, when the menus are ported

| What | Original | Port | Why |
|---|---|---|---|
| Mods that Bethesda has banned | Turned off in `Plugins.txt` when the main menu opens | Stay on | There is no service to ask |
| Mods and creations from Bethesda.net | Found, bought and loaded in the game | Not offered. What is on the disk works | The same |

## Slices that should follow

1. **Drop `bsplatform`** (2,401 `todo`), but for `compress2`. All who call it from the game are in the table of 92. It needs a sample of its own.
2. **Drop the part of the library that is filed under `bsscript`**: 432 rows that are not dropped, all in `BSScriptObjectBindPolicy*`, from 0x142674990 to 0x1426e1350, and the two that set up its globals, 0x142b462b0 and 0x142b47140. The real `ObjectBindPolicy` of Papyrus is in the same files and begins after them. Whoever takes the scripts should not read these as theirs.
3. **Drop `CryptLibrary`** (26 `todo`): only `bnet` calls it.
4. **Mods on the disk** (group 5): write `Plugins.txt`, turn plugins on and off, delete by manifest. It needs no menu and can be tested without one.
5. **The menus** (M8): which functions of the two shops go, and the answers of groups 1, 2, 6 and 8.

## Not tested

- Nothing was run: neither the game nor its menus. What the menus do was read in the C++, not seen.
- The groups of the 92 functions come from what they call and from reading the longer ones, not from reading each.
- Manifests and `.ckm` files: none were at hand, so their format is from the C++ only.
