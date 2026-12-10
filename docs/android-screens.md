# Android screens: the Material 3 conversion catalog (#857)

Every Android screen, page, sheet, dialog, menu, banner and overlay, by composable and file, with its
current Material 3 status per aspect, the guard rule that covers it, and a checkbox. The guard
(`crates/view-model/src/android_rules.rs`) and the conversions work through this list; #857 is done only
when every row is checked and `just android-rules` is green with no blanket allowlists.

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

- [ ] **App shell** — `Root`/`RootContent` (`ui/Root.kt`). Components: ✅ M3 `Scaffold` + `SnackbarHost`; colours: ✅ `colorScheme.background`; shapes: —; type: —; clickables: ✅; containers: ❌ `Box/Column` paint the background (`B`); guard `B`.
- [ ] **Loading** — `Screen.Loading` (`ui/Root.kt`). Components: ✅ `CircularProgressIndicator`; colours ✅; guard `C,S,T,K,B`.
- [ ] **Restoring** — `Screen.Restoring` + `SignedInScreen(restoring)` (`ui/Root.kt`, `ui/SignedIn.kt`). Components: ✅ shell; colours: ❌ inherited lists; guard `C,S,B,R`.
- [ ] **Swipe back container** — `SwipeBack` (`ui/Swipes.kt`). Gesture only, no visual surface; exempt (`K`).
- [ ] **Offline banner** — `OfflineBanner` (`ui/OfflineBanner.kt`). Components: ❌ hand-made banner row; colours ❌ `Palette.Raised/Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B`.
- [ ] **Toast host** — `ToastHost`/`Toasts` (`ui/M3.kt`). ✅ M3 `Snackbar`/`SnackbarHost` (token file); guard `O`.
- [ ] **Confirm dialog (shared)** — `ConfirmDialog` (`ui/M3.kt`). ✅ M3 `AlertDialog` (token file); guard `O`.
- [ ] **Bottom sheet (shared)** — `ModalBottomSheet` wrapper (`ui/M3.kt`). ✅ M3 (token file); guard `O`.
- [ ] **Search field (shared)** — `SearchField` (`ui/M3.kt`). ✅ M3 `TextField` (token file); guard `X`.

## Lists

- [ ] **Servers pane / rail** — `ServersPane`, `Rail`, `ServerButton`, `MeButton`, `InviteCard` (`ui/SignedIn.kt`, `ui/ListBar.kt`). Components: ❌ hand-made rail item + `Box` rows; colours ❌ `Palette.*`, one raw `Color(0xFF3BA55D)`; shapes ❌ `RoundedCornerShape(16.dp)`; type ✅; clickables ❌ raw `pointerInput`/`combinedClickable`; containers ❌ 18 painted boxes; guard `C,S,K,B,R`.
- [ ] **Channel list** — `ChannelList`, `ChannelListPanel` (`ui/SignedIn.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.*`; shapes ❌ `channelPanelShape` literal; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Room row** — `RoomRow` (`ui/SignedIn.kt`). Components: ❌ hand-made row (`Box` + `pointerInput`), badges beside it; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌ raw `pointerInput`/`combinedClickable`; containers ❌ `.background(selected)`; guard `C,K,B,R`.
- [ ] **DM list** — `DmsPane` (`ui/SignedIn.kt`). Same shell and rows as the channel list; guard `C,S,K,B,R`.
- [ ] **List search bar** — `ListSearchBar` (`ui/ListBar.kt`). Components ✅ `SearchField`; colours ✅ scheme; shapes ✅; type ✅; clickables ✅; containers ✅; guard `C,S,T,K,B`.
- [ ] **Notification bell** — `Bell` (`ui/ListBar.kt`). ✅ M3 `IconButton` + badge; guard `C,S,T,K`.
- [ ] **Rail folders** — folder item in `ui/RailFolders.kt`. Components: ❌ hand-made chip; colours ❌ `Palette.Accent/Raised/Text`; shapes ❌ `RoundedCornerShape(16.dp)` and 4 dp literals; type ✅; clickables ❌ `combinedClickable`; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Inbox** — `InboxScreen` (`ui/Switcher.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B,R`.
- [ ] **Quick switcher** — `QuickFind`, `Leading` (`ui/Switcher.kt`). Components: ✅ M3 `SearchField` + `ListItem`? colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B,R`.
- [ ] **Search results panel** — `SearchPanel` (`ui/SearchPanel.kt`). Components: ❌ result rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables —; containers —; guard `C,R`.
- [ ] **Empty list** — `EmptyState` via `ServersPane` (`ui/Components.kt`, `ui/SignedIn.kt`). Components: ❌ hand-made empty state; colours ❌ `Palette.Raised/Muted/Text`; shapes ❌ `CircleShape` fill; type ✅; clickables —; containers ❌ painted circles; guard `C,B`.
- [ ] **Loading list** — `SkeletonRows`/`SkeletonBar` (`ui/Components.kt`). Components: ❌ hand-made skeleton; colours ❌ `Palette.Raised`; shapes ✅ `Radius.sm`; type —; containers ❌ `.background`; guard `C,B`.

## Chat

- [ ] **Chat screen** — `RoomScreen`, `RoomPages` (`ui/RoomScreen.kt`). Components: ❌ hand-made room chrome; colours ❌ `Palette.*`, raw `MentionGold`, `Color(0x…)` scrims; shapes ❌ 8/16/28 dp literals; type ❌ 3 `fontSize` literals; clickables ❌ raw; containers ❌ 15 painted boxes; guard `C,S,T,K,B`.
- [ ] **Room top bar / label** — `ChatLabel`, `TopBar`, `ChatActions`, `ChatAction` (`ui/RoomScreen.kt`, `ui/Components.kt`). Components: ❌ hand-made action buttons; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ `Modifier.clickable(onTitle)`; containers ❌; guard `C,S,K,B`.
- [ ] **Timeline** — `Timeline` (`ui/RoomScreen.kt`). Components: ❌ hand-made day divider/new-line; colours ❌ `Palette.Divider/Danger`; shapes ❌ 4 dp literal; type ✅; clickables —; containers ❌ `Box.background` hairlines; guard `C,S,B`.
- [ ] **Message row** — `MessageRow` (`ui/RoomScreen.kt`). Components: ❌ hand-made row, reply quote, reactions; colours ❌ `Palette.*`, `MentionGold`; shapes ❌ 8/12 dp literals; type ✅; clickables ❌ raw `combinedClickable` (sender taps); containers ❌ painted highlight/reply box; guard `C,S,K,B,R`.
- [ ] **Message actions sheet** — row menu over `ActionSheetHost` (`ui/ActionSheet.kt`). Components: ✅ M3 `ModalBottomSheet`; rows ✅ shared `ListRow`; guard `C,S,T,K,B,R`.
- [ ] **Reactions row** — inside `MessageRow` (`ui/RoomScreen.kt`). Components: ❌ hand-made chips; colours ❌ `Palette.Accent/Raised`; shapes ❌ 12 dp literals; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Read receipts** — `ReadReceipts`, `ReadReceiptsBelow` (`ui/RoomScreen.kt`). Type ✅ roles; colours ❌ `Palette.Muted`; shapes ✅; guard `C`.
- [ ] **Composer** — `Composer` (`ui/RoomScreen.kt`). Components: ✅ `TextFieldDefaults.DecorationBox` around `BasicTextField` (allowlisted, #770); colours ❌ `Palette.*`; shapes ❌ 28 dp literals; type ✅; clickables —; containers ❌ painted field; guard `C,S,B`.
- [ ] **Composer banner** — `ComposerBanner` (`ui/RoomScreen.kt`). Components: ❌ hand-made banner; colours ❌ `Palette.Raised/Muted/Danger`; shapes —; type ✅; clickables —; containers ❌ `.background`; guard `C,B`.
- [ ] **Suggestions strip** — `SuggestionStrip` (`ui/ComposerExtras.kt`). Components: ❌ hand-made row; colours ❌ `Palette.Raised/Muted`; shapes —; type ✅; clickables ❌ raw?; containers ❌ `.background`; guard `C,K,B,R`.
- [ ] **Emoji picker** — `EmojiPanel`, `CustomEmojiImage` (`ui/ComposerExtras.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.Surface/Muted`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [ ] **Attachments** — `AttachmentTiles`, `ReceivesFiles` (`ui/Attachments.kt`). Components: ❌ hand-made tiles; colours ❌ raw `Color(0x99000000)`; shapes ❌ 16/12 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Picture messages** — `PictureBody` (`ui/RoomScreen.kt`), `AnimatedPicture`, `VideoCard`, `VideoPlayer` (`ui/MediaBodies.kt`). Components: ❌ hand-made overlays; colours ❌ `Palette.Raised/Accent/OnAccent`, raw scrims; shapes ❌ 8 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Picture viewer** — `PictureViewer`, `PictureViewerContent`, `ZoomablePicture` (`ui/PictureViewer.kt`). Components: ❌ hand-made chips/overlay; colours ❌ `Color.Black` scrims (a token with a reason at best); shapes ✅ `CircleShape`; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [ ] **Link preview / rich text** — `LinkedText`, `PreviewCardView` (`ui/Links.kt`), `EmoteImage` (`ui/RichText.kt`). Components: ❌ hand-made preview card; colours ❌ `Palette.*`; shapes ❌ 8/4 dp literals; type ❌ `fontSize` literal (`labelSmallSize`); clickables ❌ raw; containers ❌ `.background`; guard `C,S,T,K,B`.
- [ ] **Select text** — `SelectTextPage`, `SelectMark`, `SelectionBar` (`ui/SelectText.kt`). Components: ❌ hand-made selection bar/marks; colours ❌ `Palette.*`; shapes ✅ `CircleShape` (selection); type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.
- [ ] **Jump/last-read button** — `FastScroll` (`ui/FastScroll.kt`). Components: ❌ hand-made handle; colours ✅; shapes ❌ 16/28 dp literals; type —; clickables ❌ raw; containers ❌ `.background`; guard `S,K,B`.
- [ ] **Message state rows** — `StateOrText`, `MessageShield` (`ui/ChatBits.kt`). Colours ❌ `Palette.Green/Danger/Muted`; type ✅; guard `C`.
- [ ] **Room settings sections** — `PermissionsSection`, `EmojiSection` (`ui/RoomSettingsSections.kt`). Colours ❌ `Palette.Muted`; type ✅; guard `C`.
- [ ] **Room info** — `RoomInfo` (`ui/RoomInfo.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.*`; shapes ❌ 8 dp skeleton; type ✅; clickables ❌ `Modifier.clickable` (user id); containers ❌ `.background`; guard `C,S,K,B,R`.
- [ ] **Picture crop** — `CropPicture`/`rememberPicturePicker`/`Show` (`ui/RoomPages.kt`). Components: ❌ hand-made crop overlay; colours ❌ `Palette.Muted/Raised`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B`.

## Profiles

- [ ] **Profile sheet** — `ProfileSheet` (`ui/RoomInfo.kt`). Components: ✅ M3 `ModalBottomSheet`; content ❌ hand-made rows; colours ❌ `Palette.*`; shapes ❌ 8 dp; type ✅; clickables ❌ raw; guard `C,S,K,B,R`.
- [ ] **Profile pane (me)** — `ProfilePane`, `ProfileRow`, `SecurityBanner`, `PushSetupBanner` (`ui/SignedIn.kt`). Components: ❌ hand-made rows/banners; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B,R`.
- [ ] **Own profile edit** — `OwnProfileEdit` (`ui/RoomInfo.kt`). Components: ❌ hand-made form; colours ❌ `Palette.*`; shapes ❌; type ✅; clickables ❌ raw; guard `C,S,K,B`.
- [ ] **Full profile page** — `FullProfilePage` (`ui/RoomPages.kt`). Components: ❌ hand-made page rows; colours ❌ `Palette.Muted`; shapes —; type ✅; clickables ❌ raw; guard `C,K,B,R`.
- [ ] **Profile page** — `ProfilePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Nickname page** — `NicknamePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Status page** — `StatusPage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [ ] **Report user page** — `ReportUserPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Moderation view** — `ModViewPage` (`ui/ModViewPage.kt`). Colours ❌ `Palette.Muted`; type ✅; guard `C,R`.
- [ ] **Member / people list** — `PeopleSheet` (`ui/PeopleSheet.kt`). Components: ✅ M3 `ModalBottomSheet`/`Tab`; rows ❌ hand-made `Row` + `Modifier.clickable`; colours ✅ scheme; shapes —; type ✅; containers ✅ sheet; guard `K,R`.
- [ ] **Account chooser** — `AccountChooserSheet`, `AccountChooserHost`, `AccountLooksKeeper` (`ui/AccountSwitcher.kt`). Components: ✅ M3 sheet; rows ❌ hand-made; colours ❌ `Palette.Accent`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B,R`.
- [ ] **Sign-out dialog** — `SignOutDialog` (`ui/SignOutDialog.kt`). Components: ✅ M3 `AlertDialog`; colours ❌ `Palette.Danger/Muted`; type ✅; guard `C`.
- [ ] **What's new sheet** — `WhatsNewSheet` (`ui/SignedIn.kt`). Components: ✅ M3 sheet; colours ❌ `Palette.*`; shapes ❌ 16 dp; type ✅; containers ❌ `.background`; guard `C,S,B`.

## Calls

- [ ] **Call screen** — `CallScreen`, `CallPanel` (`ui/CallScreen.kt`). Components: ❌ hand-made panel; colours ❌ `Palette.*`, raw `Color(0xFF3BA55D)`, raw scrims; shapes ❌ 16/12/8 dp literals; type ✅; clickables ❌ raw; containers ❌ 11 painted boxes; guard `C,S,K,B`.
- [ ] **Call participant card** — `Card`, `VideoPicture`, `FocusedCard` (`ui/CallScreen.kt`). Components: ❌ hand-made card; colours ❌ `Palette.*`, raw; shapes ❌ 12/16 dp; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Call controls** — `CallControls`, `Control`, `SignalBars` (`ui/CallScreen.kt`). Components: ❌ hand-made buttons; colours ❌ `Palette.*`; shapes ❌ `RoundedCornerShape(1.dp)`; type ✅; clickables ❌ `Modifier.clickable`; containers ❌ `.background`; guard `C,S,K,B,X`.
- [ ] **Volume row** — `VolumeRow` (`ui/CallScreen.kt`). Components: ❌ hand-made `Slider`? colours ❌ `Palette.Muted`; guard `C,X,R`.
- [ ] **Call card menu sheet** — `CardMenuSheet`, `CardMenuPanel` (`ui/CallScreen.kt`). Components: ✅ M3 sheet; rows ❌ hand-made; colours ❌ `Palette.*`; guard `C,K,O,R`.
- [ ] **Call settings / output menu / invite panel** — `CallSettings`, `OutputMenu`, `InvitePanel` (`ui/CallScreen.kt`). Components: ❌ hand-made lists; colours ❌ `Palette.Muted`; guard `C,K,B,R`.
- [ ] **Floating call** — `FloatingCall`, `PipCall`, `KeepClear` (`ui/FloatingCall.kt`, `ui/CallScreen.kt`). Components: ❌ hand-made card; colours ❌ raw `Color(0x99000000)`, `speakingGreen`; shapes ❌ 8 dp literal; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Incoming call card** — `RingCard` (`ui/RingCard.kt`). Components: ✅ `Button`s; colours ❌ `Palette.*`, raw answer green; shapes ❌ 12 dp literal; type ✅; containers ❌ `.background`; guard `C,S,B`.
- [ ] **Call rows in lists** — `CallMemberMarks`, `CallRowTimer` (`ui/CallRows.kt`). Colours ❌ `Palette.Green/Muted/Danger`; type ✅; containers ❌ `.background` dot; guard `C,B`.

## Dialogs, sheets and menus

- [ ] **Action sheet host** — `ActionSheetHost`, `ActionSheet`, `SheetRow` (`ui/ActionSheet.kt`). Components: ✅ M3 `ModalBottomSheet`; rows ✅ shared `ListRow`; colours ✅ scheme (`primary` for a check); shapes ✅; type ✅; containers ✅; guard `C,S,T,K,B,R`.
- [ ] **People sheet** — `PeopleSheet` (`ui/PeopleSheet.kt`). ✅ (above).
- [ ] **Account chooser sheet** — `AccountChooserSheet` (`ui/AccountSwitcher.kt`). ❌ (above).
- [ ] **Push setup sheet** — `PushSetupSheet`, `SunupCard`, `ProviderRow` (`ui/PushSetup.kt`). Components: ❌ hand-made cards/rows; colours ✅ scheme; shapes ✅ `Radius.*`; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `K,B,R`.
- [ ] **QR login sheet** — `QrLoginSheet` (`ui/QrLoginSheet.kt`). Components: ✅ M3 sheet; colours ✅ scheme; shapes ✅ `Radius.lg`; type ✅; containers ❌ clipped box; guard `B`.
- [ ] **QR scanner** — `QrCameraPreview` (`ui/QrScanner.kt`). Camera preview; no M3 surface? guard `C,S,T,K,B` (exempt preview).
- [ ] **Theme dialog / colour picker** — `CustomThemeDialog` (`ui/ThemeSettings.kt`), `ColourPicker`, `PickerSlider`, `ThemePreviewCard` (`ui/ColourPicker.kt`). Components: ✅ M3 `AlertDialog`? picker ❌; colours ❌ raw `Color(0x..)`, `Palette`; shapes ❌ 16/12 dp literals; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B`.
- [ ] **Emoji picker** — `EmojiPanel` (`ui/ComposerExtras.kt`). ❌ (above).
- [ ] **Picture viewer overlay** — `PictureViewer` (`ui/PictureViewer.kt`). ✅ (above).
- [ ] **Share to a chat** — `ShareScreen` (`ui/ShareScreen.kt`). Components: ✅ M3 components? colours ✅; guard `C,S,T,K,B`.
- [ ] **Room pages host** — `RoomPageHost`, `PageFrame`, `Note` (`ui/RoomPages.kt`). Components: ❌ hand-made frame; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌; containers ❌; guard `C,K,B`.
- [ ] **Invite page** — `InvitePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; rows ❌; guard `C,R`.
- [ ] **Create room page** — `CreatePage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [ ] **Edit room page** — `EditPage` (`ui/RoomPages.kt`). Components: ❌ hand-made form; colours ❌; guard `C,K,B`.
- [ ] **Privacy page** — `PrivacyPage` (`ui/RoomPages.kt`). Components: ❌ hand-made rows; colours ❌; guard `C,K,B,R`.
- [ ] **Overview page** — `OverviewPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Reactions page** — `ReactionsPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C,R`.
- [ ] **Pinned page** — `PinnedPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C,R`.
- [ ] **Full message page** — `FullMessagePage` (`ui/RoomPages.kt`). Components: ❌ hand-made; guard `C,K,B`.
- [ ] **Report page** — `ReportPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Rename folder page** — `RenameFolderPage` (`ui/RoomPages.kt`). Components: ❌ hand-made; guard `C,K,B`.
- [ ] **Leave page** — `LeavePage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Danger/Muted/OnDanger`; guard `C`.
- [ ] **Category page** — `CategoryPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Create server page** — `CreateServerPage` (`ui/RoomPages.kt`). Colours ❌ `Palette.Muted`; guard `C`.
- [ ] **Unlock / lock set / lock remove pages** — `UnlockPage`, `LockSetPage`, `LockRemovePage` (`ui/RoomPages.kt`). Components: ❌ hand-made forms; colours ❌ `Palette.Muted`; guard `C,K,B`.
- [ ] **New / onboarding screen** — `NewScreen`, `OneField`, `Browse`, `Friends`, `CreateRoom` (`ui/NewScreen.kt`). Components: ❌ hand-made rows/forms; colours ❌ `Palette.*`; shapes —; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,K,B,R`.
- [ ] **Channel order page** — `ChannelOrderPage` (`ui/ChannelOrderPage.kt`). Components: ❌ hand-made reorder rows; colours ❌ `Palette.Danger`; guard `C,K,B,R`.
- [ ] **Reorder screen** — `ReorderScreen`, `ServerLine` (`ui/ReorderScreen.kt`). Components: ❌ hand-made drag rows; colours ❌ `Palette.Raised`; clickables ❌ `combinedClickable`; containers ❌ `.background`; guard `C,K,B,R`.
- [ ] **Bridges screen** — `BridgesScreen`, `BridgeRow` (`ui/BridgesScreen.kt`). Components: ❌ hand-made rows; colours ❌ `Palette.*` (10); type ✅; guard `C,R`.
- [ ] **Link preview page** — `LinkPreviewPage` (`ui/LinkPreviewPage.kt`). Colours ❌ `Palette.Muted`; guard `C`.

## Settings (converted first)

- [ ] **Settings home** — `SettingsScreen`, `SettingsLayer`, `SettingsGroups`, `Heading` (`ui/SettingsScreen.kt`). Components: ✅ `SettingsGroup`/`ListRow`; colours ❌ raw `argb()` + `Color(0x…)`; shapes ✅; type ✅; clickables ✅; containers ❌ `.background`; guard `C,B`.
- [ ] **Appearance page** — `SettingsLayer` "Appearance", `ThemeSettings`, `CustomThemeDialog` (`ui/SettingsScreen.kt`, `ui/ThemeSettings.kt`). Components: ❌ hand-made theme rows/dialog; colours ❌ raw `argb()`; shapes ❌; type ✅; clickables ❌ raw; containers ❌ `.background`; guard `C,S,K,B,R`.
- [ ] **Colour picker** — `ColourPicker`, `PickerSlider`, `ThemePreviewCard` (`ui/ColourPicker.kt`). ❌ raw colour, 16/12 dp, painted boxes; guard `C,S,K,B,X`.
- [ ] **Notifications page** — `SettingsLayer` "Notifications" (`ui/SettingsScreen.kt`). ✅ `SettingsGroup`/`ToggleRow`; colours ✅; guard `C,S,T,K,B`.
- [ ] **Voice & Video page** — `SettingsLayer` "VoiceVideo", `VoicePage`, `CameraCheck`, `MicCheck`, `KeptPeople`, `NoiseSuppression`, `ScreenShareQuality`, `InputSensitivity` (`ui/SettingsScreen.kt`, `ui/VoiceSettings.kt`). Components: ❌ hand-made previews/meters; colours ❌ `Palette.*` (11); shapes ❌ 12/4 dp literals; type ✅; clickables ❌ raw; containers ❌ 6 painted boxes; guard `C,S,K,B,X`.
- [ ] **Account page** — `SettingsLayer` "Account", `AccountPage` (`ui/SettingsScreen.kt`, `ui/AccountSettings.kt`). Components: ✅ `SettingsGroup`/rows; colours ✅; guard `C,S,T,K,B`.
- [ ] **Security page** — `SettingsLayer` "Security", `SecurityPage` (`ui/SettingsScreen.kt`, `ui/SecuritySettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [ ] **Help page** — `SettingsLayer` "Help", `HelpPage` (`ui/SettingsScreen.kt`, `ui/HelpSettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [ ] **Streamer mode page** — `SettingsLayer` "StreamerMode", `StreamerPage` (`ui/SettingsScreen.kt`, `ui/StreamerSettings.kt`). ✅ `SettingsGroup`/rows; guard `C,S,T,K,B`.
- [ ] **Bridges page (settings)** — `SettingsLayer` "Bridges", `BridgesScreen` (`ui/SettingsScreen.kt`, `ui/BridgesScreen.kt`). ❌ (above).
- [ ] **Room settings: permissions / emoji** — `PermissionsSection`, `EmojiSection` (`ui/RoomSettingsSections.kt`, `ui/RoomPages.kt`). ❌ `Palette.Muted`; guard `C`.
- [ ] **Channel order page (settings)** — `ChannelOrderPage` (`ui/ChannelOrderPage.kt`). ❌ (above).
- [ ] **Settings search** — `QuickFind(settings = true)` (`ui/Switcher.kt`, `ui/SettingsScreen.kt`). ❌ (above).

## Sign-in, onboarding, push, security

- [ ] **Sign-in screen** — `SignInScreen` (`ui/SignIn.kt`). Components: ✅ M3 `OutlinedTextField`/buttons; colours ❌ `Palette.Muted/Accent`; shapes ✅ `Radius.md`; type ✅; clickables ✅; guard `C`.
- [ ] **Push setup sheet** — `PushSetupSheet`, `SunupCard`, `ProviderRow` (`ui/PushSetup.kt`). ❌ (above).
- [ ] **Security / verification screen** — `SecurityScreen`, `Panel` (`ui/SecurityScreen.kt`). Components: ❌ hand-made panels; colours ❌ `Palette.*` (9); type ✅; containers ❌ `.background`; guard `C,B`.
- [ ] **Add-account overlay** — `SignInScreen` over the signed-in screen (`ui/Root.kt`). Colours ✅ scheme; containers ❌ `.background`; guard `B`.
- [ ] **Share waiting spinner** — `CircularProgressIndicator` (`ui/Root.kt`). ✅ M3; guard `C,S,T,K,B`.
- [ ] **QR scanner** — `QrCameraPreview` (`ui/QrScanner.kt`). (above).
- [ ] **Push setup (in profile)** — `PushSetupBanner` (`ui/SignedIn.kt`). ❌ (above).

## Empty, loading and error states

- [ ] **Empty state** — `EmptyState` (`ui/Components.kt`). ❌ `Palette.*`, painted circle; guard `C,B`.
- [ ] **Skeletons** — `SkeletonBar`, `SkeletonRows` (`ui/Components.kt`), `Skeleton` (`ui/RoomInfo.kt`). ❌ `Palette.Raised`, raw 8 dp; guard `C,S,B`.
- [ ] **Offline banner** — `OfflineBanner` (`ui/OfflineBanner.kt`). ❌ (above).
- [ ] **Page note / error** — `Note` (`ui/RoomPages.kt`). ❌ `Palette.Danger/Muted`; guard `C`.
- [ ] **Toasts (errors)** — `Toasts` (`ui/M3.kt`). ✅ M3 `Snackbar`; guard `O`.
- [ ] **Error text across pages** — `Text(..., color = Palette.Danger)` in `ui/RoomPages.kt`, `ui/RoomScreen.kt`, `ui/NewScreen.kt`, `ui/SecurityScreen.kt`, `ui/CallScreen.kt`. ❌ `Palette.Danger`; guard `C`.
