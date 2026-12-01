//! The card offering a newer release (`UpdateCard` in
//! `crates/ui/src/components/about.rs`): what it says, and whether it
//! installs in place or links to the release.

/// How often the app looks for a new release while it runs.
pub const CHECK_EVERY_SECS: u64 = 6 * 60 * 60;

/// A newer release the feed named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    /// The release page.
    pub url: Option<String>,
    /// This platform's build.
    pub download: Option<String>,
}

/// What the card does about an [`Offer`] on this install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Update installs the download and restarts.
    Install(String),
    /// Not the app's to change: a link to fetch the release by.
    Download(String),
    None,
}

/// What to do with an available [`Offer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateDecision {
    /// Automatically install this download on startup.
    AutoInstall(String),
    /// Install this download because the user explicitly asked.
    Install(String),
    /// Open the release/download link because the user explicitly asked on an install that doesn't replace itself.
    Download(String),
    /// Keep the offer visible in the UI (e.g. title bar button) without automatically applying it.
    ShowOffer(Action),
    /// No action.
    None,
}

impl Offer {
    /// `installs`: the app's folder takes new files.
    pub fn action(&self, installs: bool) -> Action {
        if installs && let Some(download) = &self.download {
            return Action::Install(download.clone());
        }
        // An install that isn't the app's to change wants its own package: the
        // release page rather than the zip.
        let link = if installs {
            self.download.clone().or_else(|| self.url.clone())
        } else {
            self.url.clone().or_else(|| self.download.clone())
        };
        match link.filter(|link| !link.is_empty()) {
            Some(link) => Action::Download(link),
            None => Action::None,
        }
    }

    /// Decide what action to take when an update offer is available.
    ///
    /// - `installs`: whether this install replaces itself with downloaded updates (writable install).
    /// - `is_startup`: whether this check is on application startup.
    /// - `asked`: whether the user manually asked to check for updates.
    /// - `already_attempted`: whether an update attempt has already been made (or is in progress) during this session.
    /// - `is_e2e`: whether running inside an e2e test environment without update testing enabled.
    pub fn decide(
        &self,
        installs: bool,
        is_startup: bool,
        asked: bool,
        already_attempted: bool,
        is_e2e: bool,
    ) -> UpdateDecision {
        let action = self.action(installs);
        match action {
            Action::Install(download) => {
                if asked {
                    UpdateDecision::Install(download)
                } else if is_startup && !is_e2e && !already_attempted {
                    UpdateDecision::AutoInstall(download)
                } else {
                    UpdateDecision::ShowOffer(Action::Install(download))
                }
            }
            Action::Download(target) => {
                if asked {
                    UpdateDecision::Download(target)
                } else {
                    UpdateDecision::ShowOffer(Action::Download(target))
                }
            }
            Action::None => UpdateDecision::None,
        }
    }

    pub fn headline(&self) -> String {
        format!("Morpheus {} is available", self.version)
    }

    pub fn detail(&self, installing: bool) -> &'static str {
        if installing {
            "Update now: Morpheus restarts on the new version."
        } else {
            "Download it to update."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(url: Option<&str>, download: Option<&str>) -> Offer {
        Offer {
            version: "99.0.0".into(),
            url: url.map(str::to_owned),
            download: download.map(str::to_owned),
        }
    }

    #[test]
    fn a_writable_install_updates_in_place() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(o.action(true), Action::Install("https://r/app.zip".into()));
    }

    #[test]
    fn a_read_only_install_links_to_the_release_page() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(o.action(false), Action::Download("https://r/release".into()));
        assert_eq!(offer(None, Some("https://r/app.zip")).action(false), Action::Download("https://r/app.zip".into()));
    }

    #[test]
    fn without_a_download_a_writable_install_links_to_the_page() {
        assert_eq!(offer(Some("https://r/release"), None).action(true), Action::Download("https://r/release".into()));
        assert_eq!(offer(None, None).action(true), Action::None);
    }

    #[test]
    fn the_card_names_the_version() {
        let o = offer(None, None);
        assert_eq!(o.headline(), "Morpheus 99.0.0 is available");
        assert!(o.detail(true).contains("restarts"));
    }

    #[test]
    fn writable_install_auto_updates_on_startup() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(true, true, false, false, false),
            UpdateDecision::AutoInstall("https://r/app.zip".into())
        );
    }

    #[test]
    fn read_only_install_offers_page_link_on_startup() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(false, true, false, false, false),
            UpdateDecision::ShowOffer(Action::Download("https://r/release".into()))
        );
        // And when asked manually, it gives the download link directly:
        assert_eq!(
            o.decide(false, false, true, false, false),
            UpdateDecision::Download("https://r/release".into())
        );
    }

    #[test]
    fn already_attempted_update_does_not_loop() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(true, true, false, true, false),
            UpdateDecision::ShowOffer(Action::Install("https://r/app.zip".into()))
        );
    }

    #[test]
    fn manual_check_asked_true_installs_even_if_already_attempted_or_not_startup() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(true, false, true, true, false),
            UpdateDecision::Install("https://r/app.zip".into())
        );
    }

    #[test]
    fn e2e_test_disables_auto_update_on_startup() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(true, true, false, false, true),
            UpdateDecision::ShowOffer(Action::Install("https://r/app.zip".into()))
        );
    }

    #[test]
    fn periodic_check_does_not_auto_install() {
        let o = offer(Some("https://r/release"), Some("https://r/app.zip"));
        assert_eq!(
            o.decide(true, false, false, false, false),
            UpdateDecision::ShowOffer(Action::Install("https://r/app.zip".into()))
        );
    }
}
