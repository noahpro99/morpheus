//! Who is watching a shared screen (#1069): small overlapping faces in the tile's top-right
//! corner, a few and then "+N", as the read receipts under a message show readers. A face fades
//! in when someone starts watching and fades out when they stop; hovering names everyone.
//!
//! Who watches comes from the call (`CallState::watchers_of`); this keeps the faces of those who
//! just stopped drawn while they fade.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, rgb};
use morpheus_core::OwnedUserId;

use crate::{
    e2e::E2eExt as _,
    shell::Shell,
    theme,
    tooltip::TipExt as _,
    view_model::calls::watched_by_line,
};

/// A face: its outer size, the ring round the picture and the overlap, as the read receipts'.
const FACE: f32 = crate::timeline::READ_FACE;
const RING: f32 = crate::timeline::READ_RING;
const OVERLAP: f32 = crate::timeline::READ_FACE_OVERLAP;
/// Faces drawn before the rest are counted ("+N").
const SHOWN: usize = crate::view_model::read_receipts::MAX_VISIBLE_READERS;

/// One face being kept: who, which time they began (a new one fades in again), and when they left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Face {
    pub user: OwnedUserId,
    pub generation: u32,
    pub left: Option<Instant>,
}

/// The faces of one share, including those still fading out.
#[derive(Default)]
pub(crate) struct Fades {
    faces: Vec<Face>,
    next: u32,
}

impl Fades {
    /// What to draw now, given who watches: those watching in order, then anyone who stopped
    /// less than `exit` ago, still where they were (the others move up once they are gone).
    pub(crate) fn update(&mut self, now: Instant, watching: &[OwnedUserId], exit: Duration) -> Vec<Face> {
        for face in &mut self.faces {
            if watching.contains(&face.user) {
                face.left = None;
            } else if face.left.is_none() {
                face.left = Some(now);
            }
        }
        self.faces.retain(|f| f.left.is_none_or(|at| now.duration_since(at) < exit));
        for user in watching {
            if !self.faces.iter().any(|f| f.user == *user) {
                self.next += 1;
                self.faces.push(Face { user: user.clone(), generation: self.next, left: None });
            }
        }
        self.faces.clone()
    }
}

thread_local! {
    static SHARES: RefCell<HashMap<String, Fades>> = RefCell::default();
}

/// The faces of `sharer`'s share on the tile `key`, in its top-right corner (empty, but there for a
/// test to read, while nobody watches).
pub(crate) fn faces(shell: &Shell, key: &str, feed: &crate::view_model::calls::VideoFeed) -> gpui::AnyElement {
    let watching: &[OwnedUserId] = shell
        .calls
        .state
        .as_ref()
        .map_or(&[], |call| call.watchers_of_feed(feed));
    let exit = if crate::motion::reduced() { Duration::ZERO } else { crate::motion::EXIT };
    let list = SHARES.with(|all| {
        all.borrow_mut().entry(key.to_owned()).or_default().update(Instant::now(), watching, exit)
    });
    let overflow = crate::view_model::calls::watcher_faces(watching).overflow;
    let names: Vec<String> = watching.iter().map(|user| crate::call_ui::shown(shell, user)).collect();
    let line = if names.is_empty() { String::new() } else { watched_by_line(&names) };

    let mut stack = div().flex().items_center();
    for (i, face) in list.iter().take(SHOWN).enumerate() {
        let name = crate::call_ui::shown(shell, &face.user);
        let picture = crate::call_ui::picture_of(shell, &face.user, 32);
        let id = format!("watcher-{key}-{}-{}", face.user, face.generation);
        let opacity = match face.left {
            Some(since) => 1.0 - crate::motion::left_since(&id, since),
            None => crate::motion::arrived(&id),
        };
        let picture = div()
            .size(px(FACE))
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(0x000000))
            .opacity(opacity)
            .when(i > 0, |d| d.ml(px(-OVERLAP)))
            .child(crate::media::avatar(picture, &name, FACE - 2.0 * RING, None));
        stack = stack.child(
            picture.e2e("div", "watcher-face").attr("data-user", face.user.to_string()),
        );
    }
    if let Some(more) = overflow {
        stack = stack.child(
            div()
                .ml(px(OVERLAP))
                .text_size(px(FACE * 0.75))
                .text_color(rgb(theme::OVERLAY_TEXT))
                .child(more.clone())
                .e2e("span", "watchers-more")
                .text(more),
        );
    }
    let active = watching.len();
    div()
        .id(gpui::SharedString::from(format!("watchers-{key}")))
        .absolute()
        .top(px(8.0))
        .right(px(8.0))
        .flex()
        .items_center()
        .when(!line.is_empty(), |d| d.tip(line.clone()))
        .child(stack)
        .e2e("div", "watchers")
        .attr("data-count", active.to_string())
        .attr(
            "data-users",
            watching.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(","),
        )
        .attr("data-watched-by", line)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str) -> OwnedUserId {
        OwnedUserId::try_from(format!("@{name}:x")).expect("user id")
    }

    const EXIT: Duration = Duration::from_millis(120);

    #[test]
    fn a_face_stays_drawn_while_it_fades_then_goes_and_the_others_keep_their_places() {
        let (bob, carol) = (user("bob"), user("carol"));
        let t0 = Instant::now();
        let mut fades = Fades::default();
        let list = fades.update(t0, &[bob.clone(), carol.clone()], EXIT);
        assert_eq!(list.iter().map(|f| &f.user).collect::<Vec<_>>(), [&bob, &carol]);
        // Bob stops: his face is still first, leaving, for the length of the fade.
        let list = fades.update(t0 + EXIT / 2, &[carol.clone()], EXIT);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].user, bob);
        assert_eq!(list[0].left, Some(t0 + EXIT / 2));
        assert_eq!(list[1].left, None);
        // Once faded: gone.
        let list = fades.update(t0 + EXIT / 2 + EXIT, &[carol.clone()], EXIT);
        assert_eq!(list.iter().map(|f| &f.user).collect::<Vec<_>>(), [&carol]);
    }

    #[test]
    fn a_face_that_comes_back_fades_in_again_and_one_that_never_left_does_not() {
        let bob = user("bob");
        let t0 = Instant::now();
        let mut fades = Fades::default();
        let first = fades.update(t0, &[bob.clone()], EXIT)[0].generation;
        assert_eq!(fades.update(t0 + EXIT, &[bob.clone()], EXIT)[0].generation, first);
        fades.update(t0 + 2 * EXIT, &[], EXIT);
        assert!(fades.update(t0 + 4 * EXIT, &[], EXIT).is_empty());
        let again = fades.update(t0 + 5 * EXIT, &[bob.clone()], EXIT)[0].generation;
        assert_ne!(again, first);
        // Back before the fade was over: the same face, in full again.
        fades.update(t0 + 6 * EXIT, &[], EXIT);
        let back = fades.update(t0 + 6 * EXIT + EXIT / 2, &[bob], EXIT);
        assert_eq!((back[0].generation, back[0].left), (again, None));
    }
}
