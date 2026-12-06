//! Floating HUD overlay window for active calls.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, div, point, px, rgb, rgba, size,
};
use morpheus_core::OwnedUserId;
use morpheus_view_model::calls::CallState;

use crate::{media::avatar, shell::Shell, theme};

/// The compact HUD overlay view for ongoing calls.
pub struct OverlayView {
    /// The call as last seen. The shell pushes changes here (through the
    /// observer): rendering never reads the shell, which may still be
    /// borrowed by the update that changed it (#752).
    pub call: Option<CallState>,
    /// Names and pictures for the people in [`Self::call`], cached with it.
    people: HashMap<OwnedUserId, (Option<Arc<gpui::Image>>, String)>,
    /// Kept alive so the overlay follows the shell's calls.
    _shell: Option<Subscription>,
}

impl OverlayView {
    pub fn new(shell: Option<Entity<Shell>>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            call: None,
            people: HashMap::new(),
            _shell: None,
        };
        if let Some(shell) = shell {
            this.refresh(&shell.read(cx));
            this._shell = Some(cx.observe(&shell, |this, shell, cx| {
                this.refresh(&shell.read(cx));
                cx.notify();
            }));
        }
        this
    }

    /// Copies the shell's call state, names and pictures, so drawing needs
    /// nothing from the shell.
    fn refresh(&mut self, shell: &Shell) {
        self.call = shell.calls.state.clone();
        self.people.clear();
        if let Some(call) = &self.call {
            for (user, _) in &call.members {
                let name = shell.calls.name_of(user);
                let pic = shell
                    .calls
                    .people
                    .get(user)
                    .and_then(|p| shell.picture(&p.avatar, 40));
                self.people.insert(user.clone(), (pic, name));
            }
        }
    }

    /// Display picture and name for a user, as last seen.
    fn user_info(&self, user: &OwnedUserId) -> (Option<Arc<gpui::Image>>, String) {
        self.people
            .get(user)
            .cloned()
            .unwrap_or_else(|| (None, user.to_string()))
    }
}

impl Render for OverlayView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let call = self.call.clone();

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
            let (picture, name) = self.user_info(user);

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

/// Global handle tracking the active overlay window.
pub static OVERLAY_WINDOW: Mutex<Option<AnyWindowHandle>> = Mutex::new(None);

/// Open the desktop overlay window.
pub fn open_overlay_window(cx: &mut App) {
    if let Ok(lock) = OVERLAY_WINDOW.lock() {
        if let Some(handle) = *lock {
            if cx.windows().contains(&handle) {
                let _ = handle.update(cx, |_, window, _| {
                    window.refresh();
                });
                return;
            }
        }
    }

    let bounds = Bounds::new(point(px(32.0), px(32.0)), size(px(240.0), px(120.0)));
    let options = WindowOptions {
        window_background: WindowBackgroundAppearance::Transparent,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };

    // The overlay mirrors the shell's call, but reads it only here and through
    // the observer, never on the shell's own update stack.
    let shell = cx.try_global::<crate::MainRoot>().and_then(|root| {
        let root = root.0.read(cx);
        match &root.screen {
            crate::Screen::Rooms(shell) => Some(shell.clone()),
            _ => None,
        }
    });
    let opened = cx.open_window(options, |_window, cx| {
        cx.new(|cx| OverlayView::new(shell, cx))
    });

    if let Ok(handle) = opened {
        if let Ok(mut lock) = OVERLAY_WINDOW.lock() {
            *lock = Some(handle.into());
        }

        #[cfg(target_os = "windows")]
        {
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
    }
}

/// Close the desktop overlay window if open.
pub fn close_overlay_window(cx: &mut App) {
    if let Ok(mut lock) = OVERLAY_WINDOW.lock() {
        if let Some(handle) = lock.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }
}

/// Sync the overlay window with current call and enabled state.
pub fn sync_overlay(cx: &mut App, in_call: bool, enabled: bool) {
    if in_call && enabled {
        open_overlay_window(cx);
    } else {
        close_overlay_window(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn overlay_window_sync_and_lifecycle(cx: &mut TestAppContext) {
        // Initial state: not in call, overlay disabled
        cx.update(|cx| {
            sync_overlay(cx, false, false);
            assert!(OVERLAY_WINDOW.lock().unwrap().is_none());
        });

        // In call but overlay disabled -> should not open window
        cx.update(|cx| {
            sync_overlay(cx, true, false);
            assert!(OVERLAY_WINDOW.lock().unwrap().is_none());
        });

        // In call and overlay enabled -> window opens
        cx.update(|cx| {
            sync_overlay(cx, true, true);
            let handle = *OVERLAY_WINDOW.lock().unwrap();
            assert!(handle.is_some());
            assert!(cx.windows().contains(&handle.unwrap()));
        });

        // Sync again while in call and enabled -> should refresh, not open duplicate
        let handle_before = *OVERLAY_WINDOW.lock().unwrap();
        cx.update(|cx| {
            sync_overlay(cx, true, true);
            let handle_after = *OVERLAY_WINDOW.lock().unwrap();
            assert!(handle_before == handle_after);
        });

        // Call ends -> window closes
        cx.update(|cx| {
            sync_overlay(cx, false, true);
            assert!(OVERLAY_WINDOW.lock().unwrap().is_none());
        });
    }
}
