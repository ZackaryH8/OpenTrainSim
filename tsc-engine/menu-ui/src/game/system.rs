//! Settings, and the online services there are none of: the store, the workshop and the news
//! are answered as empty.

use ruffle_core::external::Value;

use super::values::{integer, list, number, object, text};
use super::{Game, strings};

/// The sizes offered for the window.
const RESOLUTIONS: [(usize, usize); 4] = [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)];

impl Game {
    /// Answers a call about the program or an online service; `None` for any other.
    pub(super) fn system(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        Some(match name {
            "GetOption" | "GetGoogleAPIOptions" => {
                number(self.options.get(integer(args.first(), 0)).max(0) as usize)
            }
            "SetOption" => {
                let value = match args.get(1) {
                    Some(Value::Bool(on)) => i64::from(*on),
                    value => integer(value, 0),
                };
                self.options.set(integer(args.first(), 0), value);
                Value::Undefined
            }
            "SaveOptions" => {
                self.options.save();
                Value::Undefined
            }
            "ResetGraphicsOptions" => {
                self.options.reset_graphics();
                Value::Undefined
            }
            "GetPossibleScreenResolutions" => {
                // The one in use has to be there to be shown.
                let used = [40, 41].map(|option| self.options.get(option).max(0) as usize);
                let mut sizes = RESOLUTIONS.to_vec();
                if used.iter().all(|&side| side > 0) {
                    sizes.push((used[0], used[1]));
                }
                sizes.sort_unstable();
                sizes.dedup();
                list(sizes.into_iter().map(|(width, height)| {
                    object([
                        ("width", number(width)),
                        ("height", number(height)),
                        ("isFullScreenMode", true.into()),
                        ("isWindowedMode", true.into()),
                        ("isBorderlessWindowedMode", true.into()),
                    ])
                }))
            }
            "GetCreditsLocation" => list(["Dialogs/Credits/en/credits.xml".into()]),
            "GetVersionNumber" => concat!("OpenTrainSim ", env!("CARGO_PKG_VERSION")).into(),
            "GetLocalisedString" => strings::text(&self.strings, text(args.first())).into(),
            // A string with a number in it, or the page numbers of a list.
            "GetDynamicString" => match args {
                [_, Value::Number(page), Value::Number(pages)] => {
                    format!("Page {page} of {pages}").into()
                }
                [key, Value::Number(count)] => {
                    let found = strings::text(&self.strings, text(Some(key)));
                    let count = count.to_string();
                    found.replace("%d", &count).replace("%i", &count).into()
                }
                _ => "".into(),
            },
            "GetGoogleKey" | "GetIPCountry" | "GetLoosePath" | "GetDirMod" => "".into(),
            "GetDLCIDFromRouteGUID"
            | "GetNewsStoryCount"
            | "GetFriendsCount"
            | "GetAchievementCount"
            | "SteamWorkshop::GetCustomTagMax" => number(0),
            "QueryMarketPlaceDLCList"
            | "GetDLCCountriesList"
            | "GetRecommmendedDLCList"
            | "GetBestSellerDLCList"
            | "GetPromotedDLCList"
            | "GetFrontPageDLCNew"
            | "GetFrontPagePromotedDLC"
            | "SteamWorkshop::GetCustomSelected"
            | "SteamWorkshop::GetCustomArray"
            | "SteamWorkshop::GetScreenshotFileNames" => list([]),
            // The picture is a file the movie can load itself.
            "RequestImageLoad" | "SteamWorkshop::GetWorkhopInfoPopupShown" => true.into(),
            "HasRegistered"
            | "DTL_IsLoggedIn"
            | "DTL_IsEnabled"
            | "DTL_IsRegEnabled"
            | "DTL_IsInitialised"
            | "DTL_ShowLogin"
            | "IsWeGameBuild"
            | "IsUserOnline"
            | "IsSteamPresent"
            | "IsFullscreen"
            | "IsEditMode"
            | "IsControllerConnected"
            | "IsControllerControlMethod"
            | "IsFriendsPanelShown"
            | "SettingsShowLanguage"
            | "NeedToRestart"
            | "CanResumeGame"
            | "CanResumeQuickDrive"
            | "IsDLCRoute"
            | "GetIsExpertMode"
            | "SteamWorkshop::HasUninstalledSyncedItems"
            | "SteamWorkshop::NextPageToBrowse"
            | "SteamWorkshop::PreviousPageToBrowse" => false.into(),
            // The store's button is greyed without these; its lists are empty.
            "GetStorePricingAvailable" | "GetStorePricingAvailalable" | "IsSteamOverlayEnabled" => {
                true.into()
            }
            // The manuals button works only with the first.
            "GetIsFullScreen"
            | "GetTSALandingSeen"
            | "GetHasDriven"
            | "GetHasClickedEngineDriver" => true.into(),
            "GetLanguage" => "en".into(),
            "SetHasDriven" | "SetHasClickedEngineDriver" | "SetTSALandingSeen" => Value::Undefined,
            _ => return None,
        })
    }
}
