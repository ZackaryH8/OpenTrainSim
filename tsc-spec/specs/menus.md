# Front-end menus

Status: draft
Related Lua API: none
Evidence: static analysis in IDA, the shipped files, and the ActionScript decompiled from
`data/scaleform` with JPEXS ffdec (2026-12-21). Nothing was checked against the running game. The master movie was also run in the Ruffle player
with a stand-in for the game (`tsc-engine/menu-ui`), which confirmed rules 7 and 21–23 as far as the
home and drive screens.
The movies were authored for 1920 × 1080.

## Purpose
How the game's menus are built, how they change screen, and what they ask the game for.

## Behaviour

### Two interface systems
1. The front-end menus are Flash movies (ActionScript 3) in `data/scaleform`, run by the embedded
   Scaleform GFx player. The game supplies data and carries out actions; layout and most menu logic
   are in the movies.
2. The older [`.dlg`](formats/dlg.md) system is still the host. At start the game builds every dialog
   by class name, among them `cScreenScaleformUI`, the dialog that shows the movie, and older
   `cScreenFrontEndBuildAndDrive…` screens. Whether any of the older ones can still be reached is unknown.

### Movies
3. One master movie, `RS_2013_MenuSystemMaster.swf`, hosts the menus. It loads the other movies as
   sub-screens on demand and keeps each loaded one for reuse (the consist builder is dropped).
   A screen change plays a transition, and input is locked until the old screen has left.
4. A DLC pack can replace the menus: the game tries `data/scaleform/<id>/` for Steam app ids 325999,
   325998, 325997, 325996 in that order, and uses the first folder that holds a master movie and
   whose app the player owns. Otherwise `data/scaleform/` is used.
5. Fonts: `data/scaleform/fonts.json` with the `fonts_*.swf` libraries.
6. The loading screen uses `RSSlideshow`. The game calls `root.load` with a web address built from
   `?routeid=`, `&language=` and `&u=`, or `root.loadDefault` with no argument.

### Movie calls the game
7. The movie calls a native function by name through `ExternalInterface.call`; the game looks the
   name up in one table and ignores names it does not know. 357 names are registered (list below).
   Results come back as ActionScript values (strings, numbers, booleans, arrays, objects).
8. Long queries are split into request, cancel and get calls (`QuickDriveInterface::RequestRoutes`,
   `CancelRequestRoutes`, `GetRoutes`, the same for consists, loco groups, start and end locations).
   The movie passes the answering method's name (`root.<request name>`) as the first argument, and
   the game calls that when the data is ready; the movie then fetches it with the `Get…` call.
9. `SetCurrentDialog(name)` and `SetCurrentDialogKWin(name, parameter)` leave the movie for a `.dlg`
   screen; the second looks up the class `c` + name. `SetCurrentDialogWithParams` also passes its
   further string and number arguments to the movie as `root.SetInputParams`.
10. To start a scenario the movies call `PlayScenario2(scenario GUID, false)`.
11. A quick drive starts with `QuickDriveInterface::StartQuickDrive`, with no arguments: it acts on a
    scenario the game already holds from the earlier selection calls, gives it a random seed taken
    from the clock, starts it and returns a boolean. No movie read here calls `PlayQuickDrive`.

### Game calls the movie
12. `root.GoToSubMenu(screen, parameters)` selects a sub-movie, after the master movie has been
    loaded. `parameters` is an object whose `Action` field says why the menu is being shown:

| `Action` | When | Other fields seen |
|---|---|---|
| `Debrief` | after a scenario; screen is `ScreenFrontEndDriveChoose`, or `ScreenFrontEndTSA` for TSA content | `TSA`, `RouteID`, `ScenarioID`, `Workshop`, `WorkshopFileId`, `Ranking`, scores and medals (`score`, `bestScore`, `bronze`, `silver`, `gold`), `XP`, `newXP`, `Achievements`, `Targets`, `OperationalErrors`, `ScoreDetails`, session time, `Distance` |
| `Quick Drive` | a quick drive failed to start | `Error` (number) |

    The movies use the same mechanism between screens. On the drive screen, `Action` picks the tab:
    `Debrief`, `Career`, `Quick Drive` (with `Error`, or `id` of an add-on to preselect its route or
    loco), `Standard`, `Free Roam`, or `Auto` with `id` (the game picks the tab for that add-on).

    The store is opened the same way (`ScreenFrontEndStore`, with `ShowInfo`).
13. Other calls into the movie: `root.canInstallDLC` (returns a boolean), `root.OnDLCLoaded`,
    `root.OnGameOverlayShown`, `root.OnDeviceReset`, `root.WriteString`, `root.WriteHTMLString`,
    `root.Clear` (debug console), `root.OnRequestPublishInfoComplete`,
    `root.OnRefreshScreenshotFileNamesComplete`, `root.OnPublishComplete`,
    `root.OnRouteMakeFinalComplete`, `root.OnRequestSubscribedFileIDsComplete`,
    `root.dtlInitialisedCallback`, `root.dtlArticleLoadedCallback`, `root.dtlLoginCallback`,
    `root.dtlRegisterCallback`.

### Screen flow
14. At start the master opens `ScreenFrontEndMenuTSALanding` if `GetTSALandingSeen` is false, else
    `ScreenFrontEndHome` (`…HomeWeGame` in that build).
15. Home screen buttons:

| Button | Goes to |
|---|---|
| Drive | `ScreenFrontEndDriveChoose` |
| Profile | `ScreenFrontEndCollection` |
| Academy | `ScreenFrontEndTSA` |
| Build | `ScreenFrontEndMenuBuild` |
| Store | `ScreenFrontEndStore` |
| Live | `ScreenFrontEndLive`, or a login pop-up if `DTL_IsLoggedIn` is false |
| Quit Game | calls `QuitGame` |

16. A shortcut bar in the master offers settings (`ScreenFrontEndSettingsMenu`, shown as a pop-up
    over the current screen), the forums in a browser, the store and a language switch.
17. The drive screen has the tabs Quick Drive, Career, Workshop, Standard, Free Roam, Build and
    Debrief; it opens on Career unless `Action` says otherwise. Career, Standard and Free Roam are
    one list type with scenario type 3, 1 and 0; `SearchScenarios` takes that type as its third
    argument. The WeGame build has no Workshop tab, and drops Standard or Free Roam if
    `QueryScenarioClassEmpty` says there are none.
18. Resume on the drive screen calls `ResumeScenario` or `ResumeQuickDrive`.
19. Leaving for a `.dlg` screen: the master plays its transition, then calls
    `SetKWinNextScenarioScreenController(index)` if it has one and `SetCurrentDialogKWin(name)`.
    The consist builder (`ScreenFrontEndBuildAndDriveSelLoco`) is reached this way.
20. `ScreenFrontEndDrive` is a second drive menu (career, tutorials, quick drive, standard, free
    roam, resume) that leads into the drive screen. The home screen does not go to it; the game
    itself opens it from the older build-and-drive and scenario screens.

### What the movies expect of the host
21. The movies call the game only if `scaleform.gfx.Extensions.isGFxPlayer` (or `isScaleform`) is
    true, which the Scaleform player sets. Otherwise they use built-in dummy data.
22. The reply to a request (rule 8) takes one boolean argument. The master opens its first screen by
    itself (rule 14), without waiting for `GoToSubMenu`.
23. Text such as `$Store` is translated by the player through the game; strings built at run time
    go through `GetLocalisedString(key)` and `GetDynamicString(key, values…)`.

### Quick drive data
From the ActionScript only, except where `menu-ui` has run it.

| Call | Returns |
|---|---|
| `GetLastSelectedConsist`, entries of `GetConsists(group)` | A consist handle. The movie compares handles with `==`. |
| `GetConsistInfo(handle)` | `ConsistName`, `LocoGroupName`, `Author`, `Country`, `Type`, `ImagePath`, `IsCustom`, `Mass`, `Length`, `Size`, `locoXML` |
| `GetLocoGroups` | Array of `GroupName`, `ImagePath`, `FilterTags` |
| `GetRoutes` | Array of `GUID`, `Name`, `ImagePath`, `FilterTags` |
| `GetRouteAssets(route GUID)` | `routeName`, `routeThumb`, `routeXML` |
| `GetStartLocations`, `GetEndLocations` | Array of strings |
| `GetLastQuickDriveTime` | Minutes after midnight |
| `GetLastQuickDriveSeason`, `…Weather` | 0-based; the movie shows value + 1 and sends back value − 1 |

Quick Drive picks the train first: a 3 × 3 grid of loco groups (`GetLocoGroups`), filtered by
three drop-downs whose values are bits of `FilterTags`: Type (128 steam, 256 diesel, 512 electric),
Continent (1 Africa, 2 Asia, 4 Australia, 8 Europe, 16 North America, 32 South America, 64 other)
and Era (1024 historic, 2048 heritage, 4096 modern); 0 is "None". Picking a group lists its
consists (`GetConsists(group)`), sorted by `consistName`. The route grid then asks
`RequestRoutes(consist)`, and start and end come from that route and consist.

### Scenario lists
Career, Standard and Free Roam (`DriverTabData`) list scenarios from `GetScenarioDetails`, with
`scenarioName`, `routeName`, `duration`, `difficulty`, `description`, `hours`, `mins`, `season`,
`weather`, `completion`, `flags`, and in the extended details `locos` (`locoName`,
`locoGroupName`, `locoThumb`, blueprint). The Standard list is scenario type 1 followed by type 2.
Column headers sort it (name, driver's loco `locoName`, numeric `duration`, completion), each
ascending or descending; within that, rows are grouped by `routeName`, or by `locoGroup` when
the list is filtered to a route. Favourites come first.

Season, shown values: 1 spring, 2 summer, 3 autumn, 4 winter. Weather, shown values: 1 clear,
2 cloudy, 3 foggy, 4 rain, 5 stormy, 6 overcast, 7 cloudy snow.

`GetPlayerDetails` is read as an array whose items 3 and 4 are XP and level.

## Registered functions
Names as the movie passes them; the class prefix in the heading is part of the name. In the IDB each
handler is `ScaleformAPI::<name>` (ten registrations missed by the extraction were not renamed).

### Screen changes and starting a drive (14)
SetCurrentDialogKWin, SetCurrentDialog, SetKWinNextScenarioScreenController, PlayScenario, PlayScenario2, GoToQDScreen, PlayQuickDrive, CanResumeScenario, ResumeScenario, SetCurrentDialogWithParams, CanResumeGame, CanResumeQuickDrive, ResumeGame, ResumeQuickDrive

### Routes, scenarios and locos (lists, details, editing) (55)
GetRouteNames, GetRouteIDs, GetScenarioNames, GetScenarioIDs, GetLocoNames, GetLocoDetails, GetScenarioTypes, QueryScenarioClassEmpty, QueryScenarios, QueryTSAScenarios, SearchScenarios, GetScenarioDetails, GetAttachedScenarioAssets, GetRouteGPSMarkers, EditRoute, EditScenario, CloneRoute, CloneScenario, DeleteRoute, DeleteScenario, DeleteScenario2, CanDeleteScenario, RenameRoute, RenameScenario, GetRoutePath, GetScenarioPath, GetRoutes, GetRouteAssets, GetScenarios, IsScenarioWorkshopAllowed, GetRouteDescriptionPath, IsRouteInstalled, GetRouteBuildDetails, GetScenarioBuildDetails, GetLoosePath, GetAllScenariosByRoute, CreateRoute, CreateScenario, GetTrainType, SearchRoutesByScenarioNames, CompleteInfoPath, SearchTutorialScenarios, IsWorkshopScenario, CanDriveScenario, GetFavouritesExist, FlipScenarioIsFavourite, FlipRouteIsFavourite, FlipLocoIsFavourite, ResetFavourites, GetScenarioFavouriteIndex, GetRouteFavouriteIndex, GetLocoFavouriteIndex, GetScenarioShowFilter, SetScenarioShowFilter, GetRouteBlueprintTemplates

### Quick drive (`QuickDriveInterface::`) (52)
BeginUpdateDatabase, CancelUpdateDatabase, GetUpdateDatabaseProgress, GetRailVehicleNames, GetRailVehicle, GetRailVehicleCount, CanRailVehiclesCouple, SaveConsist, RequestLocoGroups, CancelRequestLocoGroups, GetLocoGroups, ClearLocoGroupsCache, RequestConsists, CancelRequestConsists, GetConsists, RequestCustomConsists, CancelRequestCustomConsists, GetCustomConsists, ClearConsistsCache, ClearCustomConsistsCache, CreateEditorConsist, GetConsistInfo, RandomiseSelection, GetLastSelectedConsist, SetLastSelectedConsist, GetLastSelectedRoute, SetLastSelectedRoute, RequestRoutes, CancelRequestRoutes, GetRoutes, ClearRoutesCache, RequestStartLocations, GetStartLocations, RequestEndLocations, GetEndLocations, DeleteConsist, ClearQuickDriveCache, GetLastSelectedStartLocation, GetLastSelectedEndLocation, SetLastSelectedStartLocation, SetLastSelectedEndLocation, StartQuickDrive, GetLastQuickDriveTime, SetLastQuickDriveTime, GetLastQuickDriveSeason, SetLastQuickDriveSeason, GetLastQuickDriveWeather, SetLastQuickDriveWeather, GetLastQuickDriveNoAI, SetLastQuickDriveNoAI, IsConsistNameUnique, GetLastSavedQuickDriveScenario

### Store and DLC (32)
GetDLCList, GetRecommmendedDLCList, GetBestSellerDLCList, GetPromotedDLCList, GetFrontPageDLCNew, GetFrontPagePromotedDLC, SearchDLCList, QueryDLCList, GetDLCIDFromRouteGUID, QueryMarketPlaceDLCList, GetDLCDetails, GetDLCStats, GetDLCMedals, GetDLCType, RequestDLCExtendedDetails, GetDLCExtendedDetails, GetDLCDependancies, GetDLCCountriesList, GetDLCCurrency, PerformDefaultDLCAction, CanPerformDefaultDLCAction, GetIPCountry, LookupCountryCode, OpenSteamOverlayToStore, NotifyAddToCart, NotifyRemoveFromCart, GetSuggestedContent, IsDLCRoute, GetStorePricingAvailable, GetLocoDetailsFromDLCID, GetRouteGUIDFromDLCID, TelemetryDLCButtonPushed

### Career, statistics, friends (54)
ResetCareerProgress, GetMostLoggedRoute, GetMostLoggedRouteGUID, GetMostLoggedLoco, GetMostLoggedLocoDetails, GetPlayerDriverStatus, SetPlayerDriverStatus, GetScenariosPlayed, GetFriendsCount, GetFriendID, RequestFriendDetails, IsFriendPlaying, IsFriendOnline, GetFriendDetails, GetPlayerDetails, GetLevelForXP, GetXPForLevel, GetXPForLastNDays, GetAchievementCount, QueryAchievements, GetAchievementDetails, GetNewsStoryCount, GetNewsStory, MarkNewsRead, GetCarouselItemCount, GetCarouselItem, GetScenarioTargets, GetCareerScore, GetCareerDebriefXP, GetDebriefAchievements, GetDebriefScoreDetails, GetDebriefOperationalErrors, GetLastScenarioType, GetLastScenario, GetTrainsExperienced, GetDistanceTravelled, RequestRanking, RankingReady, FetchRanking, TelemetryOpenScaleformScreen, TelemetryButtonPushed, HasRegistered, SendRegistration, DeclineRegistration, HasRanking, GetRegisteredEmail, GetRegisteredFirstName, GetRegisteredLastName, GetRegisteredDOB, RequestUpgradeEligibility, GetUpgradeEligibility, SendUpgradeRequest, GetTotalDistanceTravelled, IsFriendsPanelShown

### Images and previews (15)
RequestImageLoad, RequestPreviewImage, RequestLivePreviewImage, RotateLivePreview, ReplacePreviewImage, ReplaceImage, ReplaceLivePreviewImage, FreeLivePreviewImage, GetImageByteDataSize, GetImageByteData, GetImageBitmapData, GetRailVehicleImageFileName, GetRailVehicleDescriptionFileName, GetBackgroundImagePath, LogAllImageResources

### Options and system (48)
GetIsExpertMode, GetLocalisedString, GetDynamicString, GetLanguage, OpenFolder, GetOption, SetOption, ResetGraphicsOptions, GetIsFullScreen, ViewManuals, NeedToRestart, RestartGame, GetCreditsLocation, GetTSALandingSeen, SetTSALandingSeen, GetGoogleKey, SetGoogleKey, GetGoogleAPIOptions, SetGoogleAPIOptions, SaveGoogleOptions, SaveOptions, OpenSteamOverlayToURL, OpenBrowserToURL, IsUserOnline, IsSteamOverlayEnabled, IsControllerConnected, IsControllerControlMethod, QuitGame, IsSteamPresent, DebugCommandAutoComplete, GetHasDriven, SetHasDriven, GetHasClickedEngineDriver, SetHasClickedEngineDriver, IsFullscreen, IsEditMode, GetVersionNumber, GetDirMod, IsWeGameBuild, IsWeGameShopOpen, IsWeGameBuildOpen, SettingsShowLanguage, SetLanguage, IsLeaderBoardPanelShown, IsLanguageButtonShown, ClearCache, DebugCommand, GetPossibleScreenResolutions

### Workshop (`SteamWorkshop::`) (45)
RequestPublishInfo, TryGetPublishInfo, ClearPublishInfoCache, RefreshScreenshotFileNamesList, GetScreenshotFileNames, BeginPublish, CancelPublish, GetUploadSize, GetNumUploadedBytes, GetPublishStage, GetTotalProgress, GetLastPublishStatus, MakeRouteFinal, BeginSyncingSubscribedFiles, EndSyncingSubscribedFiles, IsSubscribedSyncComplete, HasUninstalledSyncedItems, InstallSyncedItems, EnumerateUserSubscribedWorkshopItems, OpenOverlayToWorkshopItem, OpenWorkshopOverlay, OpenWorkshopEULAOverlay, GetSyncProgress, GetSyncStage, SendWorkshopItemRating, EnumerateBrowsedWorkshopItems, SubscribeToItem, NextPageToBrowse, PreviousPageToBrowse, FavouriteItem, RemoveFavouriteItem, GetCustomArray, SelectCustomItem, SelectAllCustomItems, GetCustomTagMax, GetCustomSelected, GetCustomAnySelected, GetWorkhopInfoPopupShown, SetWorkhopInfoPopupShown, GetWorkshopItemAuthorName, EnumerateUserPublishedWorkshopItems, DeletePublishedWorkshopItem, UnsubscribePublishedWorkshopItem, DownloadWorkshopFile, RequestWorkshopItemRating

### Big Picture (`SteamBigPicture::`) (3)
ShowGamepadTextInput, GetEnteredGamepadTextInput, SetTextInputCallback

### Online news and login (`DTL_`) (39)
DTL_IsEnabled, DTL_IsRegEnabled, DTL_IsLoggedIn, DTL_IsInitialised, DTL_Initialise, DTL_GetTitle, DTL_GetShoutBox, DTL_GetLinkURL, DTL_GetImageURL, DTL_GetSteamSKU, DTL_GetSlugName, DTL_GetDate, DTL_GetComment, DTL_ShowLogin, DTL_SkippedLogin, DTL_SetSkipLogin, DTL_Login, DTL_Logout, DTL_Register, DTL_IsDOBValid, DTL_IsMinor, DTL_ForgotPassword, DTL_ArticleLoad, DTL_GetArticleTitle, DTL_GetArticleTitleImage, DTL_GetArticleSectionTotal, DTL_GetArticleSectionType, DTL_GetArticleSectionHeaderSize, DTL_GetArticleSectionText, DTL_GetArticleSectionLink, DTL_ShowDLC, DTL_SessionStarted, DTL_SessionEnded, DTL_GetArticleID, DTL_StartTelemetryAction, DTL_EndTelemetryAction, DTL_DebugInt, DTL_DebugString, DTL_DebugMessageBox

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 2 | `kWin::cGameDesktop::createAllDialogs` | 0x180D74C20 | Every dialog class name. |
| 3 | `kWin::ShowSubMenu` | 0x180E56540 | Loads the master movie, calls `root.GoToSubMenu`. |
| 3 | `kWin::cScreenFrontEndBase::vf94` | 0x180FCDA50 | Goes to the home screen. |
| 4 | `cScaleformManager::LocateMenuMasterMovie` | 0x180D82CA0 | DLC override of the menu folder. |
| 4 | `cScaleformManager::GetMoviePath` | 0x180D82B40 | Name to `.swf` path. |
| 6 | `kWin::cScreenLoad::onShowWindow` | 0x180DDCFD0 | Loading slideshow. |
| 7 | `cScaleformManager::Init` | 0x180D7B930 | 257 registrations, player setup. |
| 7 | `cScaleformManager::RegisterFunction` | 0x180D81520 | Name table (map at manager + 16). |
| 7 | `cScaleformManagerASInterface::vf1` | 0x180D84D10 | Dispatches a movie call by name. |
| 8 | (unnamed) | 0x180EDB380 | 52 quick drive registrations. |
| 7 | (badly named `cFxRefBase::…`) | 0x180EE2CD0 | 45 workshop registrations. |
| 11 | (registered name `StartQuickDrive`) | 0x180ED91D0 | Seeds and starts the held scenario. |
| 9 | `ScaleformAPI::SetCurrentDialogKWin` | 0x180E96580 | |
| 9 | `kWin::LookUpDialogTypeByName` | 0x180D771C0 | |
| 10 | `ScaleformAPI::StartScenario` | 0x180EB9030 | Shared by both `PlayScenario` calls. |
| 12 | `kWin::ShowPostScenarioSubMenu` | 0x180E57100 | Debrief parameters. |
| 12 | `kWin::ShowQuickDriveErrorSubMenu` | 0x180D7AAF0 | |
| 12 | `kWin::ShowStoreSubMenu` | 0x180E56750 | |

## Open questions
- Return shapes of `SearchScenarios` and `GetScenarioDetails`. The quick drive shapes above are not
  checked against the game's handlers in IDA.
- Not yet read: the Build, Collection, Store, Live, TSA and settings movies beyond their navigation.
- What happens from start-up to the master movie; the in-drive menus (pause, options).
