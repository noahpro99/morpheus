//! First-run onboarding (#934) for the phone: which step is which, and whether this device
//! has already seen the flow. The steps and the state are `morpheus_view_model::onboarding`'s,
//! shared with the desktop; the app draws them with its Settings rows.

use morpheus_view_model::onboarding::{self, Step};

use crate::{FfiError, Morpheus};

/// One step of the setup flow, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OnboardingStep {
    Theme,
    Layout,
    Profile,
    Notifications,
}

impl From<Step> for OnboardingStep {
    fn from(step: Step) -> Self {
        match step {
            Step::Theme => OnboardingStep::Theme,
            Step::Layout => OnboardingStep::Layout,
            Step::Profile => OnboardingStep::Profile,
            Step::Notifications => OnboardingStep::Notifications,
        }
    }
}

impl From<OnboardingStep> for Step {
    fn from(step: OnboardingStep) -> Self {
        match step {
            OnboardingStep::Theme => Step::Theme,
            OnboardingStep::Layout => Step::Layout,
            OnboardingStep::Profile => Step::Profile,
            OnboardingStep::Notifications => Step::Notifications,
        }
    }
}

#[uniffi::export]
impl Morpheus {
    /// Every step, in the order the flow shows them.
    pub fn onboarding_steps(&self) -> Vec<OnboardingStep> {
        Step::ALL.into_iter().map(OnboardingStep::from).collect()
    }

    /// A step's name on screen, in the language in use.
    pub fn onboarding_title(&self, step: OnboardingStep) -> String {
        Step::from(step).title().to_owned()
    }

    /// Whether the setup is due after this sign-in: only on a device that has never seen it.
    pub fn onboarding_due(&self) -> bool {
        onboarding::due(&self.dir)
    }

    /// Keeps that this device has seen the flow (Skip, Done, or a test that skips it).
    pub fn mark_onboarding_seen(&self) -> Result<(), FfiError> {
        onboarding::mark_seen(&self.dir).map_err(|err| FfiError::Failed {
            reason: format!("saving the setup: {err}"),
        })
    }

    /// Brings the flow back (Settings > Help asks for it).
    pub fn reopen_onboarding(&self) -> Result<(), FfiError> {
        onboarding::reopen(&self.dir).map_err(|err| FfiError::Failed {
            reason: format!("reopening the setup: {err}"),
        })
    }
}

/// Where the app was left (the server list, the tab and the open room), kept in the data folder (#1006, #1010).
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct KeptUi {
    pub scope: Option<String>,
    pub tab: Option<String>,
    pub room: Option<String>,
}

/// One kept field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum KeptUiField {
    Scope,
    Tab,
    Room,
}

#[uniffi::export]
impl Morpheus {
    /// The place the app was left in, read at once (a small file), before the first frame.
    pub fn kept_ui(&self) -> KeptUi {
        let kept = morpheus_view_model::kept_ui::load(&self.dir);
        KeptUi {
            scope: kept.scope,
            tab: kept.tab,
            room: kept.room,
        }
    }

    /// Keeps one field (none forgets it).
    pub fn keep_ui(&self, field: KeptUiField, value: Option<String>) {
        let _ = morpheus_view_model::kept_ui::update(&self.dir, |kept| match field {
            KeptUiField::Scope => kept.scope = value,
            KeptUiField::Tab => kept.tab = value,
            KeptUiField::Room => kept.room = value,
        });
    }

    /// Forgets the place (sign-out).
    pub fn forget_kept_ui(&self) {
        let _ = morpheus_view_model::kept_ui::clear(&self.dir);
    }
}
