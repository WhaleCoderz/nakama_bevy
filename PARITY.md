# Parity

One row per REST endpoint in Nakama 3.42's `apigrpc.swagger.json` (90) and per field of the `oneof message` in `Envelope` (`realtime.proto`, 50). `cargo xtask parity` fails if a row is missing, duplicated or unknown, if a status is invalid, or if a `done` row lacks its Rust or Test cell.

- `nakama-cpp`: the matching nakama-cpp method or listener callback, or `—` when nakama-cpp lacks it.
- `Status`: `todo`, `done`, or `n/a` (the Rust cell must say why).

| Name | Kind | nakama-cpp | Rust | Test | Status |
|---|---|---|---|---|---|
| AddFriends | REST | addFriends |  |  | todo |
| AddGroupUsers | REST | addGroupUsers |  |  | todo |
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
| BanGroupUsers | REST | banGroupUsers |  |  | todo |
| BlockFriends | REST | blockFriends |  |  | todo |
| CreateGroup | REST | createGroup |  |  | todo |
| DeleteAccount | REST | deleteAccount | `Client::delete_account` | `tests/account.rs::delete_account_then_get_account_fails` | done |
| DeleteFriends | REST | deleteFriends |  |  | todo |
| DeleteGroup | REST | deleteGroup |  |  | todo |
| DeleteLeaderboardRecord | REST | deleteLeaderboardRecord |  |  | todo |
| DeleteNotifications | REST | deleteNotifications |  |  | todo |
| DeleteStorageObjects | REST | deleteStorageObjects |  |  | todo |
| DeleteTournamentRecord | REST | — |  |  | todo |
| DemoteGroupUsers | REST | demoteGroupUsers |  |  | todo |
| Event | REST | — |  |  | todo |
| GetAccount | REST | getAccount | `Client::get_account` | `tests/account.rs::get_account_has_device` | done |
| GetMatchmakerStats | REST | — |  |  | todo |
| GetSubscription | REST | — |  |  | todo |
| GetUsers | REST | getUsers | `Client::get_users` | `tests/account.rs::get_users_by_id_and_username` | done |
| Healthcheck | REST | — | `Client::healthcheck` | `tests/auth.rs::healthcheck_ok` | done |
| ImportFacebookFriends | REST | importFacebookFriends |  |  | todo |
| ImportSteamFriends | REST | — |  |  | todo |
| JoinGroup | REST | joinGroup |  |  | todo |
| JoinTournament | REST | joinTournament |  |  | todo |
| KickGroupUsers | REST | kickGroupUsers |  |  | todo |
| LeaveGroup | REST | leaveGroup |  |  | todo |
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
| ListFriends | REST | listFriends |  |  | todo |
| ListFriendsOfFriends | REST | — |  |  | todo |
| ListGroupUsers | REST | listGroupUsers |  |  | todo |
| ListGroups | REST | listGroups |  |  | todo |
| ListLeaderboardRecords | REST | listLeaderboardRecords |  |  | todo |
| ListLeaderboardRecordsAroundOwner | REST | listLeaderboardRecordsAroundOwner |  |  | todo |
| ListMatches | REST | listMatches |  |  | todo |
| ListNotifications | REST | listNotifications |  |  | todo |
| ListParties | REST | — |  |  | todo |
| ListStorageObjects | REST | listStorageObjects |  |  | todo |
| ListSubscriptions | REST | — |  |  | todo |
| ListTournamentRecords | REST | listTournamentRecords |  |  | todo |
| ListTournamentRecordsAroundOwner | REST | listTournamentRecordsAroundOwner |  |  | todo |
| ListTournaments | REST | listTournaments |  |  | todo |
| ListUserGroups | REST | listUserGroups |  |  | todo |
| PromoteGroupUsers | REST | promoteGroupUsers |  |  | todo |
| ReadStorageObjects | REST | readStorageObjects |  |  | todo |
| RpcFunc | REST | rpc |  |  | todo |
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
| UpdateGroup | REST | updateGroup |  |  | todo |
| ValidatePurchase | REST | — |  |  | todo |
| ValidatePurchaseApple | REST | — |  |  | todo |
| ValidatePurchaseFacebookInstant | REST | — |  |  | todo |
| ValidatePurchaseGoogle | REST | — |  |  | todo |
| ValidatePurchaseHuawei | REST | — |  |  | todo |
| ValidatePurchaseSamsung | REST | — |  |  | todo |
| ValidateSubscription | REST | — |  |  | todo |
| ValidateSubscriptionApple | REST | — |  |  | todo |
| ValidateSubscriptionGoogle | REST | — |  |  | todo |
| WriteLeaderboardRecord | REST | writeLeaderboardRecord |  |  | todo |
| WriteStorageObjects | REST | writeStorageObjects |  |  | todo |
| WriteTournamentRecord | REST | writeTournamentRecord |  |  | todo |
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
| party | Realtime | onParty | `RealtimeEvent::Party` | `src/socket/party_tests.rs::party_reply_resolves_and_party_push_is_an_event` | done |
| party_create | Realtime | createParty | `Socket::create_party` | `src/socket/party_tests.rs::create_party_sends_every_field_and_returns_party` | done |
| party_join | Realtime | joinParty | `Socket::join_party` | `src/socket/party_tests.rs::join_leave_and_close_resolve_on_empty_ack`, `src/socket/party_tests.rs::party_full_is_bad_input` | done |
| party_leave | Realtime | leaveParty | `Socket::leave_party` | `src/socket/party_tests.rs::join_leave_and_close_resolve_on_empty_ack` | done |
| party_promote | Realtime | promotePartyMember | `Socket::promote_party_member` | `src/socket/party_members_tests.rs::promote_accept_and_remove_send_the_full_presence` | done |
| party_leader | Realtime | onPartyLeader | `RealtimeEvent::PartyLeader` | `src/socket/party_members_tests.rs::party_leader_push_is_an_event` | done |
| party_accept | Realtime | acceptPartyMember | `Socket::accept_party_member` | `src/socket/party_members_tests.rs::promote_accept_and_remove_send_the_full_presence` | done |
| party_remove | Realtime | removePartyMember | `Socket::remove_party_member` | `src/socket/party_members_tests.rs::promote_accept_and_remove_send_the_full_presence` | done |
| party_close | Realtime | closeParty, onPartyClosed | `Socket::close_party`, `RealtimeEvent::PartyClose` | `src/socket/party_tests.rs::party_close_and_update_pushes_are_events` | done |
| party_join_request_list | Realtime | listPartyJoinRequests | `Socket::list_party_join_requests` | `src/socket/party_members_tests.rs::list_party_join_requests_returns_the_reply` | done |
| party_join_request | Realtime | onPartyJoinRequest | `RealtimeEvent::PartyJoinRequest` | `src/socket/party_members_tests.rs::join_request_reply_and_push_split_by_cid` | done |
| party_matchmaker_add | Realtime | addMatchmakerParty | `Socket::add_matchmaker_party` | `src/socket/party_members_tests.rs::add_matchmaker_party_sends_every_field` | done |
| party_matchmaker_remove | Realtime | removeMatchmakerParty | `Socket::remove_matchmaker_party` | `src/socket/party_members_tests.rs::remove_matchmaker_party_sends_the_ticket` | done |
| party_matchmaker_ticket | Realtime | onPartyMatchmakerTicket | `RealtimeEvent::PartyMatchmakerTicket` | `src/socket/party_members_tests.rs::matchmaker_ticket_reply_and_push_split_by_cid` | done |
| party_data | Realtime | onPartyData | `RealtimeEvent::PartyData` | `src/socket/codec_tests.rs::every_in_scope_message_round_trips_in_both_protocols` | done |
| party_data_send | Realtime | sendPartyData | `Socket::send_party_data` | `src/socket/party_tests.rs::send_party_data_is_a_request_with_cid` | done |
| party_presence_event | Realtime | onPartyPresence | `RealtimeEvent::PartyPresence` | `src/socket/event.rs::tests::from_push_maps_server_pushes_only` | done |
| party_update | Realtime | — | `Socket::update_party`, `RealtimeEvent::PartyUpdate` | `src/socket/party_tests.rs::update_party_sends_every_field` | done |
