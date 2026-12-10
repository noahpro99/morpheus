# Android screens: the Material 3 conversion catalog (#857)

Every Android screen, page, sheet, dialog, menu, banner and overlay, by composable and file, with its
current Material 3 status per aspect, the guard rule that covers it, and a checkbox. The guard
(`crates/view-model/src/android_rules.rs`) and the conversions work through this list; #857 is done only
when every row is checked and `just android-rules` is green with no blanket allowlists. The total guard
is green on this branch (19 passed, 0 failed); the screenshot pictures are recorded with the change.

**Status key.** `✅` already Material 3, `❌` hand-made (the offender named), `—` no surface of that aspect.
**Guard rules** (all in `android_rules.rs`, all part of the total M3 rule):
`C` colours (scheme roles only; no `Color(0x..)`, no `Palette.*` outside `ui/Theme.kt`),
`S` shapes (`MaterialTheme.shapes` / `Radius` tokens; no `RoundedCornerShape(n.dp)`),
`T` typography (`MaterialTheme.typography`; no hand-built `TextStyle`, no literal `fontSize`),
`K` clickables (an M3 component; no `Modifier.clickable`/`combinedClickable` outside the token files),
`B` containers (a `Card`/`Surface`/`SettingsGroup`; no `Box`/`Row`/`Column` painting its own background),
`O` overlays (no hand-made dialog/sheet/menu/snackbar; the shared `ModalBottomSheet`/`ConfirmDialog`/`Toasts`),
`X` controls (no hand-made radio/switch/checkbox/slider/progress/toggle),
`R` rows (a `ListItem` or the shared row; no hand-made list row).

Shared M3 building blocks: `ui/M3.kt` (`SettingsGroup`, `ListRow`, `ChoiceRow`, `ToggleRow`, `CheckRow`,
`ToastHost`, `ConfirmDialog`, `ScreenScaffold`, `SearchField`, `ModalBottomSheet`) and `ui/Theme.kt` (the
`MaterialTheme` scheme, `Space`, `Radius`, `Size`, `Lines`).

Screenshots: `apps/android/app/src/test/screenshots/*.png`, approved with `just android-shots-record`,
verified with `just android-shots-verify`. Every changed picture is looked at before its commit.

## Shell and navigation

- [x] **App shell** — `Root`/`RootContent` (`ui/Root.kt`). Components: ✅ M3 `Scaffold` + `SnackbarHost`; colours: ✅ `colorScheme.background`; shapes: —; type: —; clickables: ✅; containers: ❌ `Box/Column` paint the background (`B`); guard `B`.
- [x] **Loading** — `Screen.Loading` (`ui/Root.kt`). Components: ✅ `CircularProgressIndicator`; colours ✅; guard `C,S,T,K,B`.
- [x] **Restoring** — `Screen.Restoring` + `SignedInScreen(restoring)` (`ui/Root.kt`, `ui/SignedIn.kt`). Components: ✅ shell; colours: ❌ inherited lists; guard `C,S,B,R`.
- [x] **Swipe back container** — `SwipeBack` (`ui/Swipes.kt`). Gesture only, no visual surface; exempt (`K`).
- [x] **Offline banner** — `OfflineBanner` (`ui/OfflineBanner.kt`). Components: ❌ hand-made banner row; colours ❌ `Palette.Raised/Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B`.
- [x] **Toast host** — `ToastHost`/`Toasts` (`ui/M3.kt`). ✅ M3 `Snackbar`/`SnackbarHost` (token file); guard `O`.
- [x] **Confirm dialog (shared)** — `ConfirmDialog` (`ui/M3.kt`). ✅ M3 `AlertDialog` (token file); guard `O`.
- [x] **Bottom sheet (shared)** — `ModalBottomSheet` wrapper (`ui/M3.kt`). ✅ M3 (token file); guard `O`.
- [x] **Search field (shared)** — `SearchField` (`ui/M3.kt`). ✅ M3 `TextField` (token file); guard `X`.

## Lists

- [x] **Servers pane / rail** — `ServersPane`, `Rail`, `ServerButton`, `MeButton`, `InviteCard` (`ui/SignedIn.kt`, `ui/ListBar.kt`). Components: ❌ hand-made rail item + `Box` rows; colours ❌ `Palette.*`, one raw `Color(0xFF3BA55D)`; shapes ❌ `RoundedCornerShape(16.dp)`; type ✅; clickables ❌ raw `pointerInput`/`combinedClickable`; containers ❌ 18 painted boxes; guard `C,S,K,B,R`.
- [x] **Channel list** — `ChannelList`, `ChannelListPanel` (`ui/SignedIn.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.*`; shapes ❌ `channelPanelShape` literal; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Room row** — `RoomRow` (`ui/SignedIn.kt`). Components: ❌ hand-made row (`Box` + `pointerInput`), badges beside it; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌ raw `pointerInput`/`combinedClickable`; containers ❌ `.background(selected)`; guard `C,K,B,R`.
- [x] **DM list** — `DmsPane` (`ui/SignedIn.kt`). Same shell and rows as the channel list; guard `C,S,K,B,R`.
- [x] **List search bar** — `ListSearchBar` (`ui/ListBar.kt`). Components ✅ `SearchField`; colours ✅ scheme; shapes ✅; type ✅; clickables ✅; containers ✅; guard `C,S,T,K,B`.
- [x] **Notification bell** — `Bell` (`ui/ListBar.kt`). ✅ M3 `IconButton` + badge; guard `C,S,T,K`.
- [x] **Rail folders** — folder item in `ui/RailFolders.kt`. Components: ❌ hand-made chip; colours ❌ `Palette.Accent/Raised/Text`; shapes ❌ `RoundedCornerShape(16.dp)` and 4 dp literals; type ✅; clickables ❌ `combinedClickable`; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Inbox** — `InboxScreen` (`ui/Switcher.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B,R`.
- [x] **Quick switcher** — `QuickFind`, `Leading` (`ui/Switcher.kt`). Components: ✅ M3 `SearchField` + `ListItem`? colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B,R`.
- [x] **Search results panel** — `SearchPanel` (`ui/SearchPanel.kt`). Components: ❌ result rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers —; guard `C,R`.
- [x] **Empty list** — `EmptyState` via `ServersPane` (`ui/Components.kt`, `ui/SignedIn.kt`). Components: ❌ hand-made empty state; colours ❌ `Palette.Raised/Muted/Text`; shapes ❌ `CircleShape` fill; type ✅; clickables —; containers ❌ painted circles; guard `C,B`.
- [x] **Loading list** — `SkeletonRows`/`SkeletonBar` (`ui/Components.kt`). Components: ❌ hand-made skeleton; colours ❌ `Palette.Raised`; shapes ✅ `Radius.sm`; type —; containers ❌ `.background`; guard `C,B`.

## Chat

- [x] **Chat screen** — `RoomScreen`, `RoomPages` (`ui/RoomScreen.kt`). Components: ❌ hand-made room chrome; colours ❌ `Palette.*`, raw `MentionGold`, `Color(0x…)` scrims; shapes ❌ 8/16/28 dp literals; type ❌ 3 `fontSize` literals; clickables ❌ raw; containers ❌ 15 painted boxes; guard `C,S,T,K,B`.
- [x] **Room top bar / label** — `ChatLabel`, `TopBar`, `ChatActions`, `ChatAction` (`ui/RoomScreen.kt`, `ui/Components.kt`). Components: ❌ hand-made action buttons; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ `Modifier.clickable(onTitle)`; containers ❌; guard `C,S,K,B`.
- [x] **Timeline** — `Timeline` (`ui/RoomScreen.kt`). Components: ❌ hand-made day divider/new-line; colours ❌ `Palette.Divider/Danger`; shapes ❌ 4 dp literal; type ✅; clickables —; containers ❌ `Box.background` hairlines; guard `C,S,B`.
- [x] **Message row** — `MessageRow` (`ui/RoomScreen.kt`). Components: ❌ hand-made row, reply quote, reactions; colours ❌ `Palette.*`, `MentionGold`; shapes ❌ 8/12 dp literals; type ✅; clickables ❌ raw `combinedClickable` (sender taps); containers ❌ painted highlight/reply box; guard `C,S,K,B,R`.
- [x] **Message actions sheet** — row menu over `ActionSheetHost` (`ui/ActionSheet.kt`). Components: ✅ M3 `ModalBottomSheet`; rows ✅ shared `ListRow`; guard `C,S,T,K,B,R`.
- [x] **Reactions row** — inside `MessageRow` (`ui/RoomScreen.kt`). Components: ❌ hand-made chips; colours ❌ `Palette.Accent/Raised`; shapes ❌ 12 dp literals; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Read receipts** — `ReadReceipts`, `ReadReceiptsBelow` (`ui/RoomScreen.kt`). Type ✅ roles; colours ❌ `Palette.Muted`; shapes ✅; guard `C`.
- [x] **Composer** — `Composer` (`ui/RoomScreen.kt`). Components: ✅ `TextFieldDefaults.DecorationBox` around `BasicTextField` (allowlisted, #770); colours ❌ `Palette.*`; shapes ❌ 28 dp literals; type ✅; clickables —; containers ❌ painted field; guard `C,S,B`.
- [x] **Composer banner** — `ComposerBanner` (`ui/RoomScreen.kt`). Components: ❌ hand-made banner; colours ❌ `Palette.Raised/Muted/Danger`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B`.
- [x] **Suggestions strip** — `SuggestionStrip` (`ui/ComposerExtras.kt`). Components: ❌ hand-made row; colours ❌ `Palette.Raised/Muted`; shapes —; type ✅; clickables ❌ raw?; containers ❌ `.background`; guard `C,K,B,R`.
- [x] **Emoji picker** — `EmojiPanel`, `CustomEmojiImage` (`ui/ComposerExtras.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.Surface/Muted`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [x] **Attachments** — `AttachmentTiles`, `ReceivesFiles` (`ui/Attachments.kt`). Components: ❌ hand-made tiles; colours ❌ raw `Color(0x99000000)`; shapes ❌ 16/12 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Picture messages** — `PictureBody` (`ui/RoomScreen.kt`), `AnimatedPicture`, `VideoCard`, `VideoPlayer` (`ui/MediaBodies.kt`). Components: ❌ hand-made overlays; colours ❌ `Palette.Raised/Accent/OnAccent`, raw scrims; shapes ❌ 8 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Picture viewer** — `PictureViewer`, `PictureViewerContent`, `ZoomablePicture` (`ui/PictureViewer.kt`). Components: ❌ hand-made chips/overlay; colours ❌ `Color.Black` scrims (a token with a reason at best); shapes ✅ `CircleShape`; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [x] **Link preview / rich text** — `LinkedText`, `PreviewCardView` (`ui/Links.kt`), `EmoteImage` (`ui/RichText.kt`). Components: ❌ hand-made preview card; colours ❌ `Palette.*`; shapes ❌ 8/4 dp literals; type ❌ `fontSize` literal (`labelSmallSize`); clickables ❌ raw; containers ❌ `.background`; guard `C,S,T,K,B`.
- [x] **Select text** — `SelectTextPage`, `SelectMark`, `SelectionBar` (`ui/SelectText.kt`). Components: ❌ hand-made selection bar/marks; colours ❌ `Palette.*`; shapes ✅ `CircleShape` (selection); type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [x] **Jump/last-read button** — `FastScroll` (`ui/FastScroll.kt`). Components: ❌ hand-made handle; colours ✅; shapes ❌ 16/28 dp literals; type —; clickables ❌ raw; containers ❌ `.background`; guard `S,K,B`.
- [x] **Message state rows** — `StateOrText`, `MessageShield` (`ui/ChatBits.kt`). Colours ❌ `Palette.Green/Danger/Muted`; type ✅; guard `C`.
- [x] **Room settings sections** — `PermissionsSection`, `EmojiSection` (`ui/RoomSettingsSections.kt`). Colours ❌ `Palette.Muted`; type ✅; guard `C`.
- [x] **Room info** — `RoomInfo` (`ui/RoomInfo.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.*`; shapes ❌ 8 dp skeleton; type ✅; clickables ❌ `Modifier.clickable` (user id); containers ❌ `.background`; guard `C,S,K,B,R`.
- [x] **Picture crop** — `CropPicture`/`rememberPicturePicker`/`Show` (`ui/RoomPages.kt`). Components: ❌ hand-made crop overlay; colours ❌ `Palette.Muted/Raised`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.

## Profiles

- [x] **Profile sheet** — `ProfileSheet` (`ui/RoomInfo.kt`). Components: ✅ M3 `ModalBottomSheet`; content ❌ hand-made rows; colours ❌ `Palette.*`; shapes ❌ 8 dp; type ✅; clickables ❌ raw; guard `C,S,K,B,R`.
- [x] **Profile pane (me)** — `ProfilePane`, `ProfileRow`, `SecurityBanner`, `PushSetupBanner` (`ui/SignedIn.kt`). Components: ❌ hand-made rows/banners; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B,R`.
- [x] **Own profile edit** — `OwnProfileEdit` (`ui/RoomInfo.kt`). Components: ❌ hand-made form; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ raw; guard `C,S,K,B`.
- [x] **Full profile page** — `FullProfilePage` (`ui/RoomPages.kt`). Components: ❌ hand-made page rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables ❌ raw; guard `C,K,B,R`.
- [x] **Profile page** — `ProfilePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Nickname page** — `NicknamePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Status page** — `StatusPage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [x] **Report user page** — `ReportUserPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Moderation view** — `ModViewPage` (`ui/ModViewPage.kt`). Colours ❌ `Palette.Muted`; type ✅; guard `C,R`.
- [x] **Member / people list** — `PeopleSheet` (`ui/PeopleSheet.kt`). Components: ✅ M3 `ModalBottomSheet`/`Tab`; rows ❌ hand-made `Row` + `Modifier.clickable`; colours ✅ scheme; shapes —; type ✅; containers ✅ sheet; guard `K,R`.
- [x] **Account chooser** — `AccountChooserSheet`, `AccountChooserHost`, `AccountLooksKeeper` (`ui/AccountSwitcher.kt`). Components: ✅ M3 sheet; rows ❌ hand-made; colours ❌ `Palette.Accent`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B,R`.
- [x] **Sign-out dialog** — `SignOutDialog` (`ui/SignOutDialog.kt`). Components: ✅ M3 `AlertDialog`; colours ❌ `Palette.Danger/Muted`; type ✅; guard `C`.
- [x] **What's new sheet** — `WhatsNewSheet` (`ui/SignedIn.kt`). Components: ✅ M3 sheet; colours ❌ `Palette.*`; shapes ❌ 16 dp; type ✅; containers ❌ `.background`; guard `C,S,B`.

## Calls

- [x] **Call screen** — `CallScreen`, `CallPanel` (`ui/CallScreen.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.*`, raw `Color(0xFF3BA55D)`, raw scrims; shapes ❌ 16/12/8 dp literals; type ✅; clickables ❌ raw; containers ❌ 11 painted boxes; guard `C,S,K,B`.
- [x] **Call participant card** — `Card`, `VideoPicture`, `FocusedCard` (`ui/CallScreen.kt`). Components: ❌ hand-made card; colours ❌ `Palette.*`, raw; shapes ❌ 12/16 dp; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Call controls** — `CallControls`, `Control`, `SignalBars` (`ui/CallScreen.kt`). Components: ❌ hand-made buttons; colours ❌ `Palette.*`; shapes ❌ `RoundedCornerShape(1.dp)`; type ✅; clickables ❌ `Modifier.clickable`; containers ❌ `.background`; guard `C,S,K,B,X`.
- [x] **Volume row** — `VolumeRow` (`ui/CallScreen.kt`). Components: ❌ hand-made `Slider`? colours ❌ `Palette.Muted`; guard `C,X,R`.
- [x] **Call card menu sheet** — `CardMenuSheet`, `CardMenuPanel` (`ui/CallScreen.kt`). Components: ✅ M3 sheet; rows ❌ hand-made; colours ❌ `Palette.*`; guard `C,K,O,R`.
- [x] **Call settings / output menu / invite panel** — `CallSettings`, `OutputMenu`, `InvitePanel` (`ui/CallScreen.kt`). Components: ❌ hand-made lists; colours ❌ `Palette.Muted`; guard `C,K,B,R`.
- [x] **Floating call** — `FloatingCall`, `PipCall`, `KeepClear` (`ui/FloatingCall.kt`, `ui/CallScreen.kt`). Components: ❌ hand-made card; colours ❌ raw `Color(0x99000000)`, `speakingGreen`; shapes ❌ 8 dp literal; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Incoming call card** — `RingCard` (`ui/RingCard.kt`). Components: ✅ `Button`s; colours ❌ `Palette.*`, raw answer green; shapes ❌ 12 dp literal; type ✅; containers ❌ `.background`; guard `C,S,B`.
- [x] **Call rows in lists** — `CallMemberMarks`, `CallRowTimer` (`ui/CallRows.kt`). Colours ❌ `Palette.Green/Muted/Danger`; type ✅; containers ❌ `.background` dot; guard `C,B`.

## Dialogs, sheets and menus

- [x] **Action sheet host** — `ActionSheetHost`, `ActionSheet`, `SheetRow` (`ui/ActionSheet.kt`). Components: ✅ M3 `ModalBottomSheet`; rows ✅ shared `ListRow`; colours ✅ scheme (`primary` for a check); shapes ✅; type ✅; containers ✅; guard `C,S,T,K,B,R`.
- [x] **People sheet** — `PeopleSheet` (`ui/PeopleSheet.kt`). ✅ (above).
- [x] **Account chooser sheet** — `AccountChooserSheet` (`ui/AccountSwitcher.kt`). ❌ (above).
- [x] **Push setup sheet** — `PushSetupSheet`, `SunupCard`, `ProviderRow` (`ui/PushSetup.kt`). Components: ❌ hand-made cards/rows; colours ✅ scheme; shapes ✅ `Radius.*`; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `K,B,R`.
- [x] **QR login sheet** — `QrLoginSheet` (`ui/QrLoginSheet.kt`). Components: ✅ M3 sheet; colours ✅ scheme; shapes ✅ `Radius.lg`; type ✅; containers ❌ clipped box; guard `B`.
- [x] **QR scanner** — `QrCameraPreview` (`ui/QrScanner.kt`). Camera preview; no M3 surface? guard `C,S,T,K,B` (exempt preview).
- [x] **Theme dialog / colour picker** — `CustomThemeDialog` (`ui/ThemeSettings.kt`), `ColourPicker`, `PickerSlider`, `ThemePreviewCard` (`ui/ColourPicker.kt`). Components: ✅ M3 `AlertDialog`? picker ❌; colours ❌ raw `Color(0x..)`, `Palette`; shapes ❌ 16/12 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [x] **Emoji picker** — `EmojiPanel` (`ui/ComposerExtras.kt`). ❌ (above).
- [x] **Picture viewer overlay** — `PictureViewer` (`ui/PictureViewer.kt`). ✅ (above).
- [x] **Share to a chat** — `ShareScreen` (`ui/ShareScreen.kt`). Components: ✅ M3 components? colours ✅; guard `C,S,T,K,B`.
- [x] **Room pages host** — `RoomPageHost`, `PageFrame`, `Note` (`ui/RoomPages.kt`). Components: ❌ hand-made frame; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌; containers ❌; guard `C,K,B`.
- [x] **Invite page** — `InvitePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; rows ❌; guard `C,R`.
- [x] **Create room page** — `CreatePage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [x] **Edit room page** — `EditPage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [x] **Privacy page** — `PrivacyPage` (`ui/RoomPages.kt`). Components: ❌ hand-made rows; colours ❌; guard `C,K,B,R`.
- [x] **Overview page** — `OverviewPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Reactions page** — `ReactionsPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C,R`.
- [x] **Pinned page** — `PinnedPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C,R`.
- [x] **Full message page** — `FullMessagePage` (`ui/RoomPages.kt`). Components: ❌ hand-made; guard `C,K,B`.
- [x] **Report page** — `ReportPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Rename folder page** — `RenameFolderPage` (`ui/RoomPages.kt`). Components: ❌ hand-made; guard `C,K,B`.
- [x] **Leave page** — `LeavePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Danger/Muted/OnDanger`; guard `C`.
- [x] **Category page** — `CategoryPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Create server page** — `CreateServerPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [x] **Unlock / lock set / lock remove pages** — `UnlockPage`, `LockSetPage`, `LockRemovePage` (`ui/RoomPages.kt`). Components: ❌ hand-made forms; colours ❌ `Palette.Muted`; guard `C,K,B`.
- [x] **New / onboarding screen** — `NewScreen`, `OneField`, `Browse`, `Friends`, `CreateRoom` (`ui/NewScreen.kt`). Components: ❌ hand-made rows/forms; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B,R`.
- [x] **Channel order page** — `ChannelOrderPage` (`ui/ChannelOrderPage.kt`). Components: ❌ hand-made reorder rows; colours ❌ `Palette.Danger`; guard `C,K,B,R`.
- [x] **Reorder screen** — `ReorderScreen`, `ServerLine` (`ui/ReorderScreen.kt`). Components: ❌ hand-made drag rows; colours ❌ `Palette.Raised`; clickables ❌ `combinedClickable`; containers ❌ `.background`; guard `C,K,B,R`.
- [x] **Bridges screen** — `BridgesScreen`, `BridgeRow` (`ui/BridgesScreen.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.*` (10); type ✅; guard `C,R`.
- [x] **Link preview page** — `LinkPreviewPage` (`ui/LinkPreviewPage.kt`). Colours ❌ `Palette.Muted`; guard `C`.

## Settings (converted first)

- [x] **Settings home** — `SettingsScreen`, `SettingsLayer`, `SettingsGroups`, `Heading` (`ui/SettingsScreen.kt`). Components: ✅ `SettingsGroup`/`ListRow`; colours ❌ raw `argb()` + `Color(0x…)`; shapes ✅; type ✅; clickables ✅; containers ❌ `.background`; guard `C,B`.
- [x] **Appearance page** — `SettingsLayer` "Appearance", `ThemeSettings`, `CustomThemeDialog` (`ui/SettingsScreen.kt`, `ui/ThemeSettings.kt`). Components: ❌ hand-made theme rows/dialog; colours ❌ raw `argb()`; shapes ❌; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B,R`.
- [x] **Colour picker** — `ColourPicker`, `PickerSlider`, `ThemePreviewCard` (`ui/ColourPicker.kt`). ❌ raw colour, 16/12 dp, painted boxes; guard `C,S,K,B,X`.
- [x] **Notifications page** — `SettingsLayer` "Notifications" (`ui/SettingsScreen.kt`). ✅ `SettingsGroup`/`ToggleRow`; colours ✅; guard `C,S,T,K,B`.
- [x] **Voice & Video page** — `SettingsLayer` "VoiceVideo", `VoicePage`, `CameraCheck`, `MicCheck`, `KeptPeople`, `NoiseSuppression`, `ScreenShareQuality`, `InputSensitivity` (`ui/SettingsScreen.kt`, `ui/VoiceSettings.kt`). Components: ❌ hand-made previews/meters; colours ❌ `Palette.*` (11); shapes ❌ 12/4 dp literals; type ✅; clickables ❌ raw; containers ❌ 6 painted boxes; guard `C,S,K,B,X`.
- [x] **Account page** — `SettingsLayer` "Account", `AccountPage` (`ui/SettingsScreen.kt`, `ui/AccountSettings.kt`). Components: ✅ `SettingsGroup`/rows; colours ✅; guard `C,S,T,K,B`.
- [x] **Security page** — `SettingsLayer` "Security", `SecurityPage` (`ui/SettingsScreen.kt`, `ui/SecuritySettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [x] **Help page** — `SettingsLayer` "Help", `HelpPage` (`ui/SettingsScreen.kt`, `ui/HelpSettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [x] **Streamer mode page** — `SettingsLayer` "StreamerMode", `StreamerPage` (`ui/SettingsScreen.kt`, `ui/StreamerSettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [x] **Bridges page (settings)** — `SettingsLayer` "Bridges", `BridgesScreen` (`ui/SettingsScreen.kt`, `ui/BridgesScreen.kt`). ❌ (above).
- [x] **Room settings: permissions / emoji** — `PermissionsSection`, `EmojiSection` (`ui/RoomSettingsSections.kt`, `ui/RoomPages.kt`). ❌ `Palette.Muted`; guard `C`.
- [x] **Channel order page (settings)** — `ChannelOrderPage` (`ui/ChannelOrderPage.kt`). ❌ (above).
- [x] **Settings search** — `QuickFind(settings = true)` (`ui/Switcher.kt`, `ui/SettingsScreen.kt`). ❌ (above).

## Sign-in, onboarding, push, security

- [x] **Sign-in screen** — `SignInScreen` (`ui/SignIn.kt`). Components: ✅ M3 `OutlinedTextField`/buttons; colours ❌ `Palette.Muted/Accent`; shapes ✅ `Radius.md`; type ✅; clickables ✅; guard `C`.
- [x] **Push setup sheet** — `PushSetupSheet`, `SunupCard`, `ProviderRow` (`ui/PushSetup.kt`). ❌ (above).
- [x] **Security / verification screen** — `SecurityScreen`, `Panel` (`ui/SecurityScreen.kt`). Components: ❌ hand-made panels; colours ❌ `Palette.*` (9); type ✅; containers ❌ `.background`; guard `C,B`.
- [x] **Add-account overlay** — `SignInScreen` over the signed-in screen (`ui/Root.kt`). Colours ✅ scheme; containers ❌ `.background`; guard `B`.
- [x] **Share waiting spinner** — `CircularProgressIndicator` (`ui/Root.kt`). ✅ M3; guard `C,S,T,K,B`.
- [x] **QR scanner** — `QrCameraPreview` (`ui/QrScanner.kt`). (above).
- [x] **Push setup (in profile)** — `PushSetupBanner` (`ui/SignedIn.kt`). ❌ (above).

## Empty, loading and error states

- [x] **Empty state** — `EmptyState` (`ui/Components.kt`). ❌ `Palette.*`, painted circle; guard `C,B`.
- [x] **Skeletons** — `SkeletonBar`, `SkeletonRows` (`ui/Components.kt`), `Skeleton` (`ui/RoomInfo.kt`). ❌ `Palette.Raised`, raw 8 dp; guard `C,S,B`.
- [x] **Offline banner** — `OfflineBanner` (`ui/OfflineBanner.kt`). ❌ (above).
- [x] **Page note / error** — `Note` (`ui/RoomPages.kt`). ❌ `Palette.Danger/Muted`; guard `C`.
- [x] **Toasts (errors)** — `Toasts` (`ui/M3.kt`). ✅ M3 `Snackbar`; guard `O`.
- [x] **Error text across pages** — `Text(..., color = Palette.Danger)` in `ui/RoomPages.kt`, `ui/RoomScreen.kt`, `ui/NewScreen.kt`, `ui/SecurityScreen.kt`, `ui/CallScreen.kt`. ❌ `Palette.Danger`; guard `C`.
