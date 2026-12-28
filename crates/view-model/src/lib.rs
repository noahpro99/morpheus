//! The timeline's logic with no UI toolkit in it: the
//! core's entries as rows (grouping, day dividers, NEW divider), message
//! bodies as a neutral tree of styled text, link finding and formatting of
//! times and sizes. The GPUI side (`message.rs`, `timeline.rs`) only maps
//! these to elements. Kept apart so it can move to a crate shared with other
//! front ends.

pub mod about;
pub mod screens;
pub mod gallery;
pub mod paste;
pub mod clicks;
pub mod bridges;
pub mod rail_folders;
pub mod permissions;
pub mod spellcheck;
pub mod activity;
pub mod read_receipts;
pub mod mentions;
pub mod spoilers;
pub mod game;
pub mod steam;
pub mod presence;
pub mod release_notes;
pub mod offline;
pub mod drafts;
pub mod notice_stack;
pub mod avatar_color;
pub mod calls;
pub mod ptt;
pub mod connection_quality;
pub mod composer;
pub mod concentric;
pub mod crop;
pub mod diffs;
pub mod emoji;
pub mod emoji_picker;
pub mod format;
pub mod friends;
pub mod diagnostics;
pub mod glass;
pub mod slider;
pub mod gpu;
pub mod history;
pub mod hotkeys;
pub mod i18n;
pub mod palette;
pub mod join_address;
pub mod sign_in;
pub mod capture;
pub mod instance;
pub mod sidebar;
pub mod ui_zoom;
pub mod voice_panel;
pub mod url_scheme;
pub mod win_toast;
pub mod invites;
pub mod keys;
pub mod last_place;
pub mod list_swipes;
pub mod recent_rooms;
pub mod discover;
pub mod link_previews;
pub mod links;
pub mod locks;
pub mod lru;
pub mod linkify;
pub mod marks;
pub mod members;
pub mod profile;
pub mod menu;
pub mod mic_meter;
pub mod mini_call;
pub mod mod_view;
pub mod nav;
pub mod notices;
pub mod kept_ui;
pub mod onboarding;
pub mod nicknames;
pub mod ringing;
pub mod room_dialogs;
pub mod scopes;
pub mod room_menu;
pub mod settings;
pub mod state_lines;
pub mod streamer;
pub mod rail_drag;
pub mod scrollbar;
pub mod reorder;
pub mod long_message;
pub mod jump;
pub mod say_hi;
pub mod text_selection;
pub mod transcript;
pub mod attachments;
pub mod rich;
pub mod rich_lines;
pub mod no_jump;
pub mod rows;
pub mod search;
pub mod share;
pub mod switcher;
pub mod text_buffer;
pub mod theme;
pub mod theme_history;
pub mod theme_row;
pub mod theme_share;
pub mod threads;
pub mod toast;
pub mod typing;
pub mod updates;
pub mod vim;
pub mod verification;

#[cfg(test)]
mod android_rules;
#[cfg(test)]
mod test_room {
    use morpheus_core::{OwnedRoomId, RoomSummary};

    /// A joined room with nothing special; tests set what they need.
    pub fn room(id: &str, name: &str) -> RoomSummary {
        RoomSummary {
            id: OwnedRoomId::try_from(id).expect("room id"),
            name: name.into(),
            topic: None,
            avatar: None,
            is_space: false,
            is_dm: false,
            dm_user: None,
            member_count: 0,
            unread_messages: 0,
            highlight_count: 0,
            marked_unread: false,
            muted: false,
            parent_spaces: Vec::new(),
            invited: false,
            inviter: None,
            call_participants: Vec::new(),
            call_media: Vec::new(),
            call_memberships: Vec::new(),
            favorite: false,
            is_voice: false,
            is_encrypted: false,
            latest_ms: 0,
            space_children: Vec::new(),
            can_edit_children: false,
            bridge: None,
        }
    }
}
