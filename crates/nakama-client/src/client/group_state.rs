//! The state of a user in a group, as a filter and as a value.

use crate::api;

/// A user's state in a group.
///
/// It is the `state` filter of [`Client::list_group_users`] and
/// [`Client::list_user_groups`], and the value of [`GroupUser::state()`] and
/// [`UserGroup::state()`].
///
/// [`Client::list_group_users`]: crate::Client::list_group_users
/// [`GroupUser::state()`]: crate::api::group_user_list::GroupUser::state
/// [`UserGroup::state()`]: crate::api::user_group_list::UserGroup::state
/// [`Client::list_user_groups`]: crate::Client::list_user_groups
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupMemberState {
    /// The group's creator, or a user promoted to the same level.
    Superadmin = 0,
    /// May manage members and edit the group.
    Admin = 1,
    /// An ordinary member.
    Member = 2,
    /// Asked to join a closed group and waits for an admin to accept.
    JoinRequest = 3,
    /// Banned from the group. In Nakama 3.42 only the group records a ban: a
    /// banned user shows in the group's member list only with the `Banned`
    /// filter, never in the default list, and never in the user's own group
    /// list.
    Banned = 4,
}

impl From<GroupMemberState> for i32 {
    fn from(state: GroupMemberState) -> i32 {
        state as i32
    }
}

impl GroupMemberState {
    /// The state for a server number, or `None` for a number this client does
    /// not know.
    pub(crate) fn from_number(number: i32) -> Option<GroupMemberState> {
        match number {
            0 => Some(GroupMemberState::Superadmin),
            1 => Some(GroupMemberState::Admin),
            2 => Some(GroupMemberState::Member),
            3 => Some(GroupMemberState::JoinRequest),
            4 => Some(GroupMemberState::Banned),
            _ => None,
        }
    }
}

impl api::group_user_list::GroupUser {
    /// The member's state, or `None` when the server sent none or a value this
    /// client does not know.
    pub fn state(&self) -> Option<GroupMemberState> {
        GroupMemberState::from_number(self.state?)
    }
}

impl api::user_group_list::UserGroup {
    /// The user's state in the group, or `None` when the server sent none or a
    /// value this client does not know.
    pub fn state(&self) -> Option<GroupMemberState> {
        GroupMemberState::from_number(self.state?)
    }
}

#[cfg(test)]
mod tests {
    use super::GroupMemberState;
    use crate::api::group_user_list::GroupUser;
    use crate::api::user_group_list::UserGroup;

    #[test]
    fn group_member_state_numbers_match_the_server() {
        use GroupMemberState::*;
        let numbers: Vec<i32> = [Superadmin, Admin, Member, JoinRequest, Banned]
            .map(i32::from)
            .into();
        assert_eq!(numbers, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn group_state_accessors_map_every_server_number() {
        use GroupMemberState::*;
        let user = |state| GroupUser {
            state,
            ..Default::default()
        };
        let group = |state| UserGroup {
            state,
            ..Default::default()
        };
        for absent in [None, Some(5), Some(-1)] {
            assert_eq!(user(absent).state(), None);
            assert_eq!(group(absent).state(), None);
        }
        let all = [Superadmin, Admin, Member, JoinRequest, Banned];
        for (number, want) in (0..).zip(all) {
            assert_eq!(user(Some(number)).state(), Some(want));
            assert_eq!(group(Some(number)).state(), Some(want));
        }
    }
}
