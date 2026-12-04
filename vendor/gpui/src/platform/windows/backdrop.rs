//! Which backdrop a window gets for a background appearance on a Windows build. Kept free of Windows types so it is
//! tested on any host.
//!
//! `SetWindowCompositionAttribute` with `ACCENT_ENABLE_ACRYLICBLURBEHIND` (the blur GPUI used) redraws the whole blur
//! every frame of a resize and lags badly; from Windows 11 22H2 (build 22621) the system backdrop
//! (`DWMWA_SYSTEMBACKDROP_TYPE` = `DWMSBT_TRANSIENTWINDOW`, with the frame extended over the client area) is composed by
//! the DWM and does not.

/// First build with `DWMWA_SYSTEMBACKDROP_TYPE` (Windows 11 22H2).
pub(crate) const SYSTEM_BACKDROP_BUILD: u32 = 22621;
/// First build with `SetWindowCompositionAttribute` accents that work (Windows 10 1809).
pub(crate) const ACCENT_BUILD: u32 = 17763;

pub(crate) const DWMSBT_NONE: i32 = 1;
pub(crate) const DWMSBT_TRANSIENTWINDOW: i32 = 3;
pub(crate) const ACCENT_DISABLED: u32 = 0;
pub(crate) const ACCENT_ENABLE_TRANSPARENTGRADIENT: u32 = 2;
pub(crate) const ACCENT_ENABLE_BLURBEHIND: u32 = 3;

/// How to make a window see through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backdrop {
    /// No see-through: accent off, no system backdrop.
    Opaque,
    /// Transparent, nothing blurred (an accent gradient).
    Clear,
    /// The DWM's own blurred backdrop (22H2 and later).
    System,
    /// The older blur-behind accent (before 22H2).
    BlurBehind,
    /// Nothing available on this build: leave the window as it is.
    Unsupported,
}

/// The backdrop for `build` (the Windows build number); `blurred` is GPUI's `Blurred`, `clear` its `Transparent`.
pub(crate) fn backdrop_for(build: u32, blurred: bool, clear: bool) -> Backdrop {
    if build < ACCENT_BUILD {
        return Backdrop::Unsupported;
    }
    if blurred {
        if build >= SYSTEM_BACKDROP_BUILD {
            Backdrop::System
        } else {
            Backdrop::BlurBehind
        }
    } else if clear {
        Backdrop::Clear
    } else {
        Backdrop::Opaque
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_uses_the_system_backdrop_from_22h2_and_blur_behind_before() {
        assert_eq!(backdrop_for(22621, true, false), Backdrop::System);
        assert_eq!(backdrop_for(26100, true, false), Backdrop::System);
        assert_eq!(backdrop_for(22000, true, false), Backdrop::BlurBehind); // Windows 11 21H2
        assert_eq!(backdrop_for(19045, true, false), Backdrop::BlurBehind); // Windows 10 22H2
        assert_eq!(backdrop_for(17763, true, false), Backdrop::BlurBehind);
    }

    #[test]
    fn blur_is_never_the_acrylic_accent_that_lags_on_resize() {
        for build in [17763, 19045, 22000, 22621, 26100] {
            assert_ne!(backdrop_for(build, true, false), Backdrop::Opaque);
            assert!(matches!(
                backdrop_for(build, true, false),
                Backdrop::System | Backdrop::BlurBehind
            ));
        }
    }

    #[test]
    fn transparent_and_opaque_do_not_depend_on_the_build() {
        assert_eq!(backdrop_for(22621, false, true), Backdrop::Clear);
        assert_eq!(backdrop_for(19045, false, true), Backdrop::Clear);
        assert_eq!(backdrop_for(22621, false, false), Backdrop::Opaque);
    }

    #[test]
    fn builds_before_1809_are_left_alone() {
        assert_eq!(backdrop_for(17134, true, false), Backdrop::Unsupported);
        assert_eq!(backdrop_for(10240, false, true), Backdrop::Unsupported);
    }
}
