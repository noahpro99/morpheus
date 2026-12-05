//! Floating HUD overlay window for active calls.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div, point,
    px, rgb, rgba, size,
};
use morpheus_core::OwnedUserId;
use morpheus_view_model::calls::CallState;

use crate::{media::avatar, theme};

/// The compact HUD overlay view for ongoing calls.
pub struct OverlayView {
    /// Cached copy of the active call state, or retrieved from Shell when available.
    pub call: Option<CallState>,
}

impl OverlayView {
    pub fn new(call: Option<CallState>) -> Self {
        Self { call }
    }

    /// Retrieve the current call state, checking the global Shell if needed.
    fn current_call(&self, cx: &App) -> Option<CallState> {
        if let Some(call) = &self.call {
            return Some(call.clone());
        }
        let root = cx.try_global::<crate::MainRoot>()?.0.read(cx);
        if let crate::Screen::Rooms(shell) = &root.screen {
            shell.read(cx).calls.state.clone()
        } else {
            None
        }
    }

    /// Retrieve display picture/name for a user if available from Shell.
    fn user_info(
        &self,
        user: &OwnedUserId,
        cx: &App,
    ) -> (Option<Arc<gpui::Image>>, String) {
        if let Some(root_entity) = cx.try_global::<crate::MainRoot>() {
            let root = root_entity.0.read(cx);
            if let crate::Screen::Rooms(shell_entity) = &root.screen {
                let shell = shell_entity.read(cx);
                let name = shell.calls.name_of(user);
                let pic = shell
                    .calls
                    .people
                    .get(user)
                    .and_then(|p| shell.picture(&p.avatar, 40));
                return (pic, name);
            }
        }
        (None, user.to_string())
    }
}

impl Render for OverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let call = self.current_call(cx);

        let mut capsule = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .p(px(8.0))
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::fill_glass());

        let Some(call) = call else {
            return capsule.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("No active call"),
            );
        };

        let speaking = &call.speaking;

        for (user, media) in &call.members {
            let is_speaking = speaking.contains(user);
            let is_muted = media.muted;
            let (picture, name) = self.user_info(user, cx);

            let mut avatar_wrapper = div()
                .relative()
                .size(px(40.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center();

            // Concentric green halo around avatar if speaking
            if is_speaking {
                avatar_wrapper = avatar_wrapper
                    .rounded_full()
                    .border(px(4.0))
                    .border_color(rgb(0x3ddc84));
            }

            // Circular avatar or placeholder
            let av = avatar(picture, &name, 40.0, None);
            avatar_wrapper = avatar_wrapper.child(av);

            // Mute indicator in bottom-right corner
            if is_muted {
                let mute_badge = div()
                    .absolute()
                    .bottom(px(0.0))
                    .right(px(0.0))
                    .size(px(12.0))
                    .rounded_full()
                    .bg(rgb(theme::danger()))
                    .border(px(1.5))
                    .border_color(rgba(0x000000b0)) // fixed: matches hud glass background
                    .flex()
                    .items_center()
                    .justify_center();

                avatar_wrapper = avatar_wrapper.child(mute_badge);
            }

            capsule = capsule.child(avatar_wrapper);
        }

        capsule
    }
}

/// Open the desktop overlay window.
pub fn open_overlay_window(cx: &mut App) {
    let bounds = Bounds::new(point(px(32.0), px(32.0)), size(px(240.0), px(120.0)));
    let options = WindowOptions {
        window_background: WindowBackgroundAppearance::Transparent,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };

    let opened = cx.open_window(options, |_window, cx| {
        cx.new(|_cx| OverlayView::new(None))
    });

    #[cfg(target_os = "windows")]
    if let Ok(handle) = opened {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        handle
            .update(cx, |_, window, _| {
                if let Ok(handle) = window.window_handle() {
                    if let RawWindowHandle::Win32(h) = handle.as_raw() {
                        crate::win_sys::set_overlay_click_through(h.hwnd.get());
                    }
                }
            })
            .ok();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = opened;
}
