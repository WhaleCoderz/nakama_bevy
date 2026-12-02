# Parity

One row per REST endpoint in Nakama 3.42's `apigrpc.swagger.json` (90) and per field of the `oneof message` in `Envelope` (`realtime.proto`, 50). `cargo xtask parity` fails if a row is missing, duplicated or unknown, if a status is invalid, or if a `done` row lacks its Rust or Test cell.

- `nakama-cpp`: the matching nakama-cpp method or listener callback, or `—` when nakama-cpp lacks it.
- `Status`: `todo`, `done`, or `n/a` (the Rust cell must say why).

| Name | Kind | nakama-cpp | Rust | Test | Status |
|---|---|---|---|---|---|
| AddFriends | REST | addFriends | `Client::add_friends` | `tests/friends.rs::add_friends_with_metadata` | done |
| AddGroupUsers | REST | addGroupUsers | `Client::add_group_users` | `tests/group_members.rs::closed_group_join_is_a_request_accepted_by_add` | done |
| Authenticate | REST | — | `Client::authenticate` | `tests/auth.rs::authenticate_rejects_unconfigured_provider` | done |
| AuthenticateApple | REST | authenticateApple | `Client::authenticate_apple` | `tests/auth.rs::authenticate_apple_rejects_invalid_token` | done |
| AuthenticateCustom | REST | authenticateCustom | `Client::authenticate_custom` | `tests/auth.rs::custom_auth` | done |
| AuthenticateDevice | REST | authenticateDevice | `Client::authenticate_device` | `tests/auth.rs::device_auth_creates_account` | done |
| AuthenticateEmail | REST | authenticateEmail | `Client::authenticate_email` | `tests/auth.rs::email_auth` | done |
| AuthenticateFacebook | REST | authenticateFacebook | `Client::authenticate_facebook` | `tests/auth.rs::authenticate_facebook_rejects_invalid_token` | done |
| AuthenticateFacebookInstantGame | REST | — | `Client::authenticate_facebook_instant_game` | `tests/auth.rs::authenticate_facebook_instant_game_rejects_invalid_token` | done |
| AuthenticateGameCenter | REST | authenticateGameCenter | `Client::authenticate_game_center` | `tests/auth.rs::authenticate_game_center_rejects_invalid_token` | done |
| AuthenticateGoogle | REST | authenticateGoogle | `Client::authenticate_google` | `tests/auth.rs::authenticate_google_rejects_invalid_token` | done |
| AuthenticateSteam | REST | authenticateSteam | `Client::authenticate_steam` | `tests/auth.rs::authenticate_steam_rejects_invalid_token` | done |
| BanGroupUsers | REST | banGroupUsers | `Client::ban_group_users` | `tests/group_members.rs::kick_and_ban` | done |
| BlockFriends | REST | blockFriends | `Client::block_friends` | `tests/friends.rs::block_then_delete` | done |
| CreateGroup | REST | createGroup | `Client::create_group` | `tests/groups.rs::create_returns_the_group_and_creator_is_superadmin` | done |
| DeleteAccount | REST | deleteAccount | `Client::delete_account` | `tests/account.rs::delete_account_then_get_account_fails` | done |
| DeleteFriends | REST | deleteFriends | `Client::delete_friends` | `tests/friends.rs::block_then_delete` | done |
| DeleteGroup | REST | deleteGroup | `Client::delete_group` | `tests/groups.rs::delete_group_removes_it` | done |
| DeleteLeaderboardRecord | REST | deleteLeaderboardRecord | `Client::delete_leaderboard_record` | `tests/leaderboards.rs::delete_removes_own_record` | done |
| DeleteNotifications | REST | deleteNotifications | `Client::delete_notifications` | `tests/notifications.rs::delete_removes_it` | done |
| DeleteStorageObjects | REST | deleteStorageObjects | `Client::delete_storage_objects` | `tests/storage.rs::delete_respects_version` | done |
| DeleteTournamentRecord | REST | — | `Client::delete_tournament_record` | `tests/tournament_records.rs::delete_removes_own_record_and_the_join` | done |
| DemoteGroupUsers | REST | demoteGroupUsers | `Client::demote_group_users` | `tests/group_members.rs::promote_and_demote_move_one_step` | done |
| Event | REST | — | `Client::event` | `tests/event_and_matches.rs::event_is_accepted` | done |
| GetAccount | REST | getAccount | `Client::get_account` | `tests/account.rs::get_account_has_device` | done |
| GetMatchmakerStats | REST | — | `Client::get_matchmaker_stats` | `tests/event_and_matches.rs::matchmaker_stats_answer` | done |
| GetSubscription | REST | — | `Client::get_subscription` | `tests/subscriptions.rs::fakestore_subscription_round_trip` | done |
| GetUsers | REST | getUsers | `Client::get_users` | `tests/account.rs::get_users_by_id_and_username` | done |
| Healthcheck | REST | — | `Client::healthcheck` | `tests/auth.rs::healthcheck_ok` | done |
| ImportFacebookFriends | REST | importFacebookFriends | `Client::import_facebook_friends` | `tests/friends.rs::imports_reject_fake_tokens` | done |
| ImportSteamFriends | REST | — | `Client::import_steam_friends` | `tests/friends.rs::imports_reject_fake_tokens` | done |
| JoinGroup | REST | joinGroup | `Client::join_group` | `tests/groups.rs::open_group_join_and_leave` | done |
| JoinTournament | REST | joinTournament | `Client::join_tournament` | `tests/tournaments.rs::join_is_required_before_a_write` | done |
| KickGroupUsers | REST | kickGroupUsers | `Client::kick_group_users` | `tests/group_members.rs::kick_and_ban` | done |
| LeaveGroup | REST | leaveGroup | `Client::leave_group` | `tests/groups.rs::open_group_join_and_leave` | done |
| Link | REST | — | `Client::link` | `tests/link.rs::link_rejects_unconfigured_provider` | done |
| LinkApple | REST | linkApple | `Client::link_apple` | `tests/link.rs::link_apple_rejects_invalid_token` | done |
| LinkCustom | REST | linkCustom | `Client::link_custom` | `tests/link.rs::link_and_unlink_custom_roundtrip` | done |
| LinkDevice | REST | linkDevice | `Client::link_device` | `tests/link.rs::link_second_device_then_unlink` | done |
| LinkEmail | REST | linkEmail | `Client::link_email` | `tests/link.rs::link_and_unlink_email_roundtrip` | done |
| LinkFacebook | REST | linkFacebook | `Client::link_facebook` | `tests/link.rs::link_facebook_rejects_invalid_token` | done |
| LinkFacebookInstantGame | REST | — | `Client::link_facebook_instant_game` | `tests/link.rs::link_facebook_instant_game_rejects_invalid_token` | done |
| LinkGameCenter | REST | linkGameCenter | `Client::link_game_center` | `tests/link.rs::link_game_center_rejects_invalid_token` | done |
| LinkGoogle | REST | linkGoogle | `Client::link_google` | `tests/link.rs::link_google_rejects_invalid_token` | done |
| LinkSteam | REST | linkSteam | `Client::link_steam` | `tests/link.rs::link_steam_rejects_invalid_token` | done |
| ListChannelMessages | REST | listChannelMessages | `Client::list_channel_messages` | `tests/realtime_chat.rs::history_lists_in_both_directions_and_pages` | done |
| ListFriends | REST | listFriends | `Client::list_friends` | `tests/friends.rs::list_friends_filters_by_state` | done |
| ListFriendsOfFriends | REST | — | `Client::list_friends_of_friends` | `tests/friends.rs::friends_of_friends_lists_second_degree` | done |
| ListGroupUsers | REST | listGroupUsers | `Client::list_group_users` | `tests/groups.rs::group_user_list_pages_and_filters` | done |
| ListGroups | REST | listGroups | `Client::list_groups` | `tests/groups.rs::list_groups_lang_open_and_members_combine` | done |
| ListLeaderboardRecords | REST | listLeaderboardRecords | `Client::list_leaderboard_records` | `tests/leaderboards.rs::owner_records_and_paging` | done |
| ListLeaderboardRecordsAroundOwner | REST | listLeaderboardRecordsAroundOwner | `Client::list_leaderboard_records_around_owner` | `tests/leaderboards.rs::around_owner_lists_neighbours` | done |
| ListMatches | REST | listMatches | `Client::list_matches` | `tests/event_and_matches.rs::list_matches_tells_the_kinds_apart` | done |
| ListNotifications | REST | listNotifications | `Client::list_notifications` | `tests/notifications.rs::friend_request_leaves_a_stored_notification` | done |
| ListParties | REST | — | `Client::list_parties` | `tests/realtime_party.rs::list_parties_finds_open_by_label_and_never_hidden`, `tests/realtime_party.rs::list_parties_limit_out_of_range_is_invalid`, `tests/realtime_party.rs::list_parties_cursor_pages_only_with_its_own_filters` | done |
| ListStorageObjects | REST | listStorageObjects, listUsersStorageObjects | `Client::list_storage_objects` | `tests/storage.rs::list_pages_every_object_once` | done |
| ListSubscriptions | REST | — | `Client::list_subscriptions` | `tests/subscriptions.rs::list_subscriptions_pages` | done |
| ListTournamentRecords | REST | listTournamentRecords | `Client::list_tournament_records` | `tests/tournament_records.rs::owner_records_and_paging` | done |
| ListTournamentRecordsAroundOwner | REST | listTournamentRecordsAroundOwner | `Client::list_tournament_records_around_owner` | `tests/tournament_records.rs::around_owner_lists_neighbours` | done |
| ListTournaments | REST | listTournaments | `Client::list_tournaments` | `tests/tournaments.rs::list_filters_by_category_and_time` | done |
| ListUserGroups | REST | listUserGroups | `Client::list_user_groups` | `tests/groups.rs::user_group_list_filters_and_limits` | done |
| PromoteGroupUsers | REST | promoteGroupUsers | `Client::promote_group_users` | `tests/group_members.rs::promote_and_demote_move_one_step` | done |
| ReadStorageObjects | REST | readStorageObjects | `Client::read_storage_objects` | `tests/storage.rs::write_then_read_round_trips` | done |
| RpcFunc | REST | rpc | `Client::rpc`, `Client::rpc_with_http_key` | `tests/rpc.rs::rpc_echoes_through_the_session`, `tests/rpc.rs::rpc_echoes_through_the_http_key`, `tests/rpc.rs::bad_http_keys_are_rejected` | done |
| SessionLogout | REST | sessionLogout | `Client::session_logout` | `tests/account.rs::logout_invalidates_refresh` | done |
| SessionRefresh | REST | authenticateRefresh | `Client::session_refresh` | `tests/account.rs::refresh_returns_new_token` | done |
| Unlink | REST | — | `Client::unlink` | `tests/link.rs::unlink_rejects_unconfigured_provider`, `src/client/link/tests.rs::unlink_builds_request` | done |
| UnlinkApple | REST | unlinkApple | `Client::unlink_apple` | `tests/link.rs::unlink_apple_rejects_invalid_token` | done |
| UnlinkCustom | REST | unlinkCustom | `Client::unlink_custom` | `tests/link.rs::link_and_unlink_custom_roundtrip` | done |
| UnlinkDevice | REST | unlinkDevice | `Client::unlink_device` | `tests/link.rs::link_second_device_then_unlink` | done |
| UnlinkEmail | REST | unlinkEmail | `Client::unlink_email` | `tests/link.rs::link_and_unlink_email_roundtrip` | done |
| UnlinkFacebook | REST | unlinkFacebook | `Client::unlink_facebook` | `tests/link.rs::unlink_facebook_rejects_invalid_token` | done |
| UnlinkFacebookInstantGame | REST | — | `Client::unlink_facebook_instant_game` | `tests/link.rs::unlink_facebook_instant_game_rejects_invalid_token` | done |
| UnlinkGameCenter | REST | unlinkGameCenter | `Client::unlink_game_center` | `tests/link.rs::unlink_game_center_rejects_invalid_token` | done |
| UnlinkGoogle | REST | unlinkGoogle | `Client::unlink_google` | `tests/link.rs::unlink_google_rejects_invalid_token` | done |
| UnlinkSteam | REST | unlinkSteam | `Client::unlink_steam` | `tests/link.rs::unlink_steam_rejects_invalid_token` | done |
| UpdateAccount | REST | updateAccount | `Client::update_account` | `tests/account.rs::update_account_changes_display_name` | done |
| UpdateGroup | REST | updateGroup | `Client::update_group` | `tests/groups.rs::update_one_field_keeps_the_rest` | done |
| ValidatePurchase | REST | — | `Client::validate_purchase` | `tests/purchases.rs::fakestore_purchase_is_validated` | done |
| ValidatePurchaseApple | REST | — | `Client::validate_purchase_apple` | `tests/purchases.rs::store_purchases_need_credentials` | done |
| ValidatePurchaseFacebookInstant | REST | — | `Client::validate_purchase_facebook_instant` | `tests/purchases.rs::store_purchases_need_credentials` | done |
| ValidatePurchaseGoogle | REST | — | `Client::validate_purchase_google` | `tests/purchases.rs::store_purchases_need_credentials` | done |
| ValidatePurchaseHuawei | REST | — | `Client::validate_purchase_huawei` | `tests/purchases.rs::store_purchases_need_credentials` | done |
| ValidatePurchaseSamsung | REST | — | `Client::validate_purchase_samsung` | `tests/purchases.rs::store_purchases_need_their_inputs` | done |
| ValidateSubscription | REST | — | `Client::validate_subscription` | `tests/subscriptions.rs::fakestore_subscription_round_trip` | done |
| ValidateSubscriptionApple | REST | — | `Client::validate_subscription_apple` | `tests/subscriptions.rs::store_subscriptions_check_input_then_credentials` | done |
| ValidateSubscriptionGoogle | REST | — | `Client::validate_subscription_google` | `tests/subscriptions.rs::store_subscriptions_check_input_then_credentials` | done |
| WriteLeaderboardRecord | REST | writeLeaderboardRecord | `Client::write_leaderboard_record` | `tests/leaderboards.rs::operators_change_the_second_write` | done |
| WriteStorageObjects | REST | writeStorageObjects | `Client::write_storage_objects` | `tests/storage.rs::write_then_read_round_trips` | done |
| WriteTournamentRecord | REST | writeTournamentRecord | `Client::write_tournament_record` | `tests/tournament_records.rs::operators_change_the_second_write` | done |
| channel | Realtime | joinChat | `Socket::join_chat` | `tests/realtime_chat.rs::room_members_see_presence_and_messages` | done |
| channel_join | Realtime | joinChat | `Socket::join_chat`, `ChannelType` | `tests/realtime_chat.rs::room_members_see_presence_and_messages`, `tests/realtime_chat.rs::direct_message_join_notifies_the_other_user`, `tests/realtime_chat.rs::group_chat_join` | done |
| channel_leave | Realtime | leaveChat | `Socket::leave_chat` | `tests/realtime_chat.rs::leave_raises_presence_leave` | done |
| channel_message | Realtime | onChannelMessage | `RealtimeEvent::ChannelMessage` | `tests/realtime_chat.rs::room_members_see_presence_and_messages` | done |
| channel_message_ack | Realtime | writeChatMessage | `Socket::write_chat_message` | `tests/realtime_chat.rs::room_members_see_presence_and_messages` | done |
| channel_message_send | Realtime | writeChatMessage | `Socket::write_chat_message` | `tests/realtime_chat.rs::room_members_see_presence_and_messages` | done |
| channel_message_update | Realtime | updateChatMessage | `Socket::update_chat_message` | `tests/realtime_chat.rs::edit_and_remove_arrive_with_codes`, `src/socket/chat_tests.rs::error_then_ack_resolves_with_error_and_ignores_ack` | done |
| channel_message_remove | Realtime | removeChatMessage | `Socket::remove_chat_message` | `tests/realtime_chat.rs::edit_and_remove_arrive_with_codes` | done |
| channel_presence_event | Realtime | onChannelPresence | `RealtimeEvent::ChannelPresence` | `tests/realtime_chat.rs::room_members_see_presence_and_messages`, `tests/realtime_chat.rs::leave_raises_presence_leave` | done |
| error | Realtime | onError | `Error::Realtime`, `RealtimeEvent::Error` | `src/socket/tests.rs::realtime_error_reply_becomes_error_realtime`, `src/socket/tests.rs::error_push_without_cid_becomes_an_error_event` | done |
| match | Realtime | joinMatch | `Socket::join_match`, `Socket::join_match_by_token` | `tests/realtime_match.rs::two_players_exchange_match_data`, `tests/realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | done |
| match_create | Realtime | createMatch | `Socket::create_match` | `tests/realtime_match.rs::create_match` | done |
| match_data | Realtime | onMatchData | `RealtimeEvent::MatchData` | `tests/realtime_match.rs::two_players_exchange_match_data` | done |
| match_data_send | Realtime | sendMatchData | `Socket::send_match_data` | `tests/realtime_match.rs::two_players_exchange_match_data` | done |
| match_join | Realtime | joinMatch, joinMatchByToken | `Socket::join_match`, `Socket::join_match_by_token` | `tests/realtime_match.rs::two_players_exchange_match_data`, `tests/realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | done |
| match_leave | Realtime | leaveMatch | `Socket::leave_match` | `tests/realtime_match.rs::two_players_exchange_match_data` | done |
| match_presence_event | Realtime | onMatchPresence | `RealtimeEvent::MatchPresence` | `tests/realtime_match.rs::two_players_exchange_match_data` | done |
| matchmaker_add | Realtime | addMatchmaker | `Socket::add_matchmaker` | `tests/realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | done |
| matchmaker_matched | Realtime | onMatchmakerMatched | `RealtimeEvent::MatchmakerMatched` | `tests/realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | done |
| matchmaker_remove | Realtime | removeMatchmaker | `Socket::remove_matchmaker` | `src/socket/matches_tests.rs::remove_matchmaker_resolves_on_ack` | done |
| matchmaker_ticket | Realtime | addMatchmaker | `Socket::add_matchmaker` | `tests/realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | done |
| notifications | Realtime | onNotifications | `RealtimeEvent::Notifications` | `tests/realtime_social.rs::notification_push` | done |
| rpc | Realtime | rpc | `Socket::rpc` | `tests/realtime_social.rs::rpc_echo` | done |
| status | Realtime | followUsers | `Socket::follow_users` | `tests/realtime_social.rs::status_follow_update_unfollow` | done |
| status_follow | Realtime | followUsers | `Socket::follow_users` | `tests/realtime_social.rs::status_follow_update_unfollow` | done |
| status_presence_event | Realtime | onStatusPresence | `RealtimeEvent::StatusPresence` | `tests/realtime_social.rs::status_follow_update_unfollow` | done |
| status_unfollow | Realtime | unfollowUsers | `Socket::unfollow_users` | `tests/realtime_social.rs::status_follow_update_unfollow` | done |
| status_update | Realtime | updateStatus | `Socket::update_status` | `tests/realtime_social.rs::status_follow_update_unfollow` | done |
| stream_data | Realtime | onStreamData | `RealtimeEvent::StreamData` | `tests/realtime_stream.rs::stream_send_delivers_data` | done |
| stream_presence_event | Realtime | onStreamPresence | `RealtimeEvent::StreamPresence` | `tests/realtime_stream.rs::second_member_raises_stream_presence` | done |
| ping | Realtime | setHeartbeatIntervalMs | `Socket::ping` | `src/socket/driver_tests.rs::idle_interval_sends_one_ping` | done |
| pong | Realtime | — | `Socket::ping` (reply) | `src/socket/tests.rs::reply_resolves_the_request_with_its_cid` | done |
| party | Realtime | onParty | `RealtimeEvent::Party` | `tests/realtime_party.rs::open_party_join_gives_snapshot_and_presence`, `tests/realtime_party.rs::closed_party_request_then_accept` | done |
| party_create | Realtime | createParty | `Socket::create_party` | `tests/realtime_party.rs::open_party_join_gives_snapshot_and_presence`, `tests/realtime_party.rs::max_size_zero_rejects_every_join` | done |
| party_join | Realtime | joinParty | `Socket::join_party` | `tests/realtime_party.rs::open_party_join_gives_snapshot_and_presence`, `tests/realtime_party.rs::max_size_zero_rejects_every_join` | done |
| party_leave | Realtime | leaveParty | `Socket::leave_party` | `tests/realtime_party.rs::leave_party_when_not_a_member_still_acks` | done |
| party_promote | Realtime | promotePartyMember | `Socket::promote_party_member` | `tests/realtime_party.rs::promote_pushes_leader_and_old_leader_loses_rights` | done |
| party_leader | Realtime | onPartyLeader | `RealtimeEvent::PartyLeader` | `tests/realtime_party.rs::promote_pushes_leader_and_old_leader_loses_rights` | done |
| party_accept | Realtime | acceptPartyMember | `Socket::accept_party_member` | `tests/realtime_party.rs::closed_party_request_then_accept` | done |
| party_remove | Realtime | removePartyMember | `Socket::remove_party_member` | `tests/realtime_party.rs::removed_member_gets_party_close`, `tests/realtime_party.rs::rejected_request_gets_no_event` | done |
| party_close | Realtime | closeParty, onPartyClosed | `Socket::close_party`, `RealtimeEvent::PartyClose` | `tests/realtime_party.rs::close_party_pushes_to_all`, `tests/realtime_party.rs::removed_member_gets_party_close` | done |
| party_join_request_list | Realtime | listPartyJoinRequests | `Socket::list_party_join_requests` | `tests/realtime_party.rs::closed_party_request_then_accept` | done |
| party_join_request | Realtime | onPartyJoinRequest | `RealtimeEvent::PartyJoinRequest` | `tests/realtime_party.rs::closed_party_request_then_accept` | done |
| party_matchmaker_add | Realtime | addMatchmakerParty | `Socket::add_matchmaker_party` | `tests/realtime_party.rs::matchmaker_ticket_reaches_members_and_is_removed`, `tests/realtime_party.rs::two_parties_are_matched` | done |
| party_matchmaker_remove | Realtime | removeMatchmakerParty | `Socket::remove_matchmaker_party` | `tests/realtime_party.rs::matchmaker_ticket_reaches_members_and_is_removed`, `tests/realtime_party.rs::membership_change_drops_tickets` | done |
| party_matchmaker_ticket | Realtime | onPartyMatchmakerTicket | `RealtimeEvent::PartyMatchmakerTicket` | `tests/realtime_party.rs::matchmaker_ticket_reaches_members_and_is_removed` | done |
| party_data | Realtime | onPartyData | `RealtimeEvent::PartyData` | `tests/realtime_party.rs::party_data_reaches_others_not_the_sender`, `tests/realtime_party.rs::json_party_data_round_trip` | done |
| party_data_send | Realtime | sendPartyData | `Socket::send_party_data` | `tests/realtime_party.rs::party_data_reaches_others_not_the_sender`, `tests/realtime_party.rs::json_party_data_round_trip` | done |
| party_presence_event | Realtime | onPartyPresence | `RealtimeEvent::PartyPresence` | `tests/realtime_party.rs::open_party_join_gives_snapshot_and_presence`, `tests/realtime_party.rs::removed_member_gets_party_close` | done |
| party_update | Realtime | — | `Socket::update_party`, `RealtimeEvent::PartyUpdate` | `tests/realtime_party.rs::update_party_pushes_to_everyone`, `tests/realtime_party.rs::hidden_party_with_label_is_rejected` | done |
