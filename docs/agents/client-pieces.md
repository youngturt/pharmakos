<!--
SPDX-FileCopyrightText: 2026 Pharmakos contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The thin client and its named pieces (AGENTS.md §3 rule 4 and its list)

This file is part of AGENTS.md's rules, and a contract as AGENTS.md is (its §5). AGENTS.md §3 rule 4 says the client is thin. The pieces of `client-gdext` and of the Godot scripts that schedule, draw or name without deciding are named in the rule's list so that nobody generalises them, and the list is moved here verbatim. The rule's opening is repeated just below so the list reads whole. The rule's close, which says that the client may compose a JSON Patch from a click while a verdict, a travel time, a legality answer, a Fix and the patched text still come from the gateway, is at the end of this file in rule 4 as AGENTS.md held it; AGENTS.md §3 keeps rule 4's headline and a short form. The list changes only as AGENTS.md does (its §5). "§N" and "rule N" below are AGENTS.md's. Read this before your first edit under `crates/client-gdext/` or `godot/`. Read it as well before you review a pull request whose diff touches those paths.

4. **The client is thin.** `client-gdext` contains marshalling and nothing else: no rules, no time
   arithmetic, no validation, no gameplay decisions. The editor "runs no validation or time maths of
   its own" — it asks the gateway. GDScript is views and editor UI only. The pieces of this walled
   crate, and of the Godot scripts, that schedule, draw or name without deciding are named here so
   nobody generalises them: the pacer's clock in `pacer.rs` (speed, skip, the host-clock report and
   the Lull's countdown, the FULL-verify idle timer); the connection scheduling in `rig.rs` (call
   order, a seat's rate budget, Ready waiting behind a submission, `end_lull` once every seat is
   ready or the countdown is spent); the route-target reader in `editor.rs` that finds a route's
   targets in the player's file to draw them; the map menu in `godot/scripts/editor.gd`, which
   routes on the view's own `owner` field; from T19 PR 2, the match-id helper in
   `godot/scripts/host_link.gd`, which reads the clock once to name a match and computes nothing
   with it (decisions-log item 113); and the lobby in `godot/scripts/lobby.gd`, which remembers
   the config line once the host announces and forgets it when the rig reports the match ended
   (decisions-log item 114); and, from S1's `fixc` (decisions-log item 129), `editor.gd`'s click
   counters, its closing of a map menu on a press on the panel and its focus release on a map
   click, `--log-input` logging in `editor.gd` and `lobby.gd`, `rows.gd`'s rebuild only when the
   rows change (otherwise it only sets its Fix buttons' enabled state), `lobby.gd`'s speed label
   shown only in a Push (a branch on the bridge's phase string, for display), and the watch strip
   and editor hidden until a match is announced; a Fix button kept across a redraw still calls
   `Editor::fix`, which refuses unless the rows are current and nothing is in flight; and, from S1's
   `ui` (decisions-log item 136), `rig.rs`'s keyframe back-off, the keep-alive sum, which
   `tests/no_arithmetic.rs` names word for word in `SCHEDULING_SUMS` (S1's plan, decision 17), the
   rig's choice of a Lull's length by round (`LullLengths::for_round`) and its reading of
   `_status.untimed` to hide the countdown, the recap read once per recap and drawn by `lobby.gd`
   only in a recap or after the match ends (a branch on the bridge's phase string, for display),
   with a refused read drawn as the gateway's refusal, `targeting.rs`'s spelling of `vent_<x>_<y>`
   back into a kind and a column for the panel's words, its lax read of whether a reference is a
   name or a description, `has_feature_refs`, which decides whether `resolve_refs` is asked at all
   (otherwise the panel says no step names a vent or a seam), and its find of the "This round:"
   sentence by the gateway's own lead words (`editor.gd` hides the heading when there is none), the
   editor's vent pick by screen distance over `get_map_summary`'s features on
   `ViewModel::ground_at`, and the E0601 checkbox: its removal patch, composed from a click,
   `DORMANT_CODES`, the client's reading of the diagnostic catalogue for when the checkbox shows,
   and `dormant_key`, a lax reader of the player's file for whether the option is set and under
   which spelling; and, from S1's `oper` (decisions-log item 136), the editor's and the rig's
   handling of `estimate_route`'s `NOT_FOUND`, whatever its cause (a `covering` that covers nothing,
   a selector that ranks nothing, an unknown or unseen beacon), drawn as the route's answer
   (unreachable, no polyline, the gateway's sentence) and not counted or reported as a refused call,
   while any other refusal of the estimate still is one; and, from S1's `fixd` (decisions-log items 139 (2) and 143 (2)),
   the editor's door (`Door`, `Editor::set_door`), which the rig sets from the phase it reads and this seat's Ready
   (`Rig::door`), and through which the editor refuses an ask outside an open Lull, drops what was queued and says why a
   check will not come (`Editor::unchecked`), with the gateway's refusal of a check shown on that check's own line
   (`Check`); `SealLine`, a branch on the door, the verifier's `qualifies` and the filing; the rig's read of the
   gateway's `safe_playbook_filed` feed kind (`SAFE_PLAYBOOK_FILED_KIND`, held to the gateway's source by a test); the
   text's file (`Editor::file`, `Editor::saved_to`), which `editor.gd`'s `text_file` reads and `open_save_as` offers
   (the text's own file, or no name), as Save does; the filing (`Editor::safe_playbook_filed`, `Editor::filed`), the
   gateway's words on the status line, the "This round" sentence dropped and the mark cleared at a new round; the door's gating of the Fix
   buttons' and the E0601 checkbox's enabled state; and `editor.gd`'s `map_open` (a branch on the bridge's phase
   string), `map_click` (the map's click routing) and `unchecked_text`; and, from S2's `rnds` (decisions-log item 146),
   `godot/scripts/host_link.gd`'s test-only `--rounds` reader: `ROUNDS_ARG`, `rounds_arg`, a pure function of the arguments it is
   given, which answers whether `--rounds` was given, its text and a `RoundsRefusal`; `round_limit`, which reads the
   launch's user arguments through it and answers the text, or `ROUND_LIMIT` when none was given, for `config_line`'s
   round-limit field, and neither parses nor bounds it; `RoundsRefusal` with `rounds_refusal`, which reads the launch's
   user arguments through `rounds_arg` too, the client's only refusals of the option, each about the command
   line's shape or the line's framing and never the number (`NO_VALUE`, `REPEATED`, `BREAKS_LINE`), made in `start()`
   before any host is spawned, every refusal of the value being the gateway's; and `watch_check.gd`'s `_rounds_cases`,
   which runs `rounds_arg` over a fixed table first and fails the check on a mismatch; and, from S2's `view` (decisions-log item 149), `targeting.rs`'s `attack_targets` (`AttackAim`, `AttackMark`, `aim_of`, `voxel_aim`, `SELECTOR_ARMS`), a lax reader of the player's file for each Attack beacon's target, read once per text, with a selector and the enemy commander given as words only, and `editor.rs`'s `lax_document`, the lax JSONC read the route, E0601 and targeting readers share; `editor.gd`'s `_draw_attack` and `_place_attack_marks`, which mark a voxel target and put a named beacon's mark over the vista's marker of the same id (`vista.gd`'s `marker_node`), hidden while the view shows none; `chip_line`'s branch on the gateway's `reachable`; `vista.gd`'s shell, wreck and ruin markers, its hit-point bar filled by `hp` over `max_hp` as sent (`_set_bar`, drawn only when `hp` is present), its turn to the view's heading, and `_same_look`'s redraw on a change of kind, subtype, owner or bar presence, and `bridge.rs`'s `yaw_of`, a unit conversion for drawing; `view.rs`'s `entity_of`, the client's refusals of a view entity, each about the answer's shape (no position, half its hit points, a zero maximum, hit points past the maximum, a heading past the turn), and `ViewModel::new`'s refusal of an extent past the sim's `i32` coordinates; `palette_of`'s S2 rows, a wall drawn by the seat its material names; `edited_box` and the mesher's `LightField::relight`, which choose what to relight and redraw from two copies of what the gateway sent; `rig.rs`'s `served_status`, `refusal_of`, `proto3_text`, `event_rows`' refusal of a negative time, the pacer's refusal of an advance past its ask, and `HostClock::unreportable` with the rig's one sentence for it, and `variant.rs`' `proto3_integer`; and `host_link.gd`'s `GAMECTL_ARG`, `ROOT_ARG`, `prefixed_arg` and `repeated_option`, about the command line's shape and never the value, refused in `start()` before any host spawns; and `watch_check.gd`'s `_option_cases`; and, from S3's `ed3a` (S3's plan, E9; decisions-log item 224 (14)), the size meter: `editor.rs`'s `SizeMeter` and `size_meter_of`, the verifier's `size_units` and `size_budget` as they came with the sentence of its own size refusal (`SIZE_REFUSAL`, the meter's reading of the diagnostic catalogue, as `DORMANT_CODES` is the checkbox's), and `editor.gd`'s `_draw_size`, whose fill is the `ProgressBar`'s own ratio and which `tests/no_arithmetic.rs`' `the_size_meter_has_no_arithmetic_operator` holds free of any arithmetic operator; and, from S3's `ed3b` part 1 (decisions-log item 161 (6)), the rule list's chips, drag and connector: `rule_list.rs`'s `rule_list_of`, which cuts `render_plan`'s answer where the gateway says and refuses it whole otherwise, `editor_of` (a chip's editor by the shape sent), `picked_value` (a map pick's value, in an arm the chip lists), `replace_patch`, `move_patch` (a drag of one rule onto another as one `move`) and `CONFLICT_CODE`, the connector's reading of the catalogue; `editor.rs`'s `choose`, `begin_pick`, `move_rule` and `conflicts` (the rule pairs a W0702 row names, joined only while the rows and the rule list describe the text on screen); the bridge's `editor_choose`, `editor_begin_pick` and `editor_move_rule`; and `rule_list.gd`'s `fill`, `_draggable` and `draw_connectors`, with `editor.gd`'s `_on_rule_move`; and, from S3's `ed3b` part 2 (S3's plan, E8; decisions-log item 224 (14)), the condition picker: `vocabulary.rs`'s `vocabulary_of` and `beacon_detail_of`, read as sent, `predicate_value`, `named_skeleton` (a predicate's skeleton wrapped under its name), `slot_patch`, `nested_setting` (a setting's pointer nested into one `MandateSettings` object), `on_feature`, `usable_name`, and `step_labels` and `rule_ids`, lax readers of the player's file for a reference chip's names in file order; `rule_list.rs`'s `RuleSlot` and `RuleSlot::pickable` (an empty or a leaf slot whose op the gateway named); `editor.rs`'s `choose_predicate`, which sends exactly the op the slot names; the bridge's `editor_choose_predicate`; `rule_list.gd`'s `_slots`; `condition_picker.gd`'s `fill`, `chosen` and `rows`, a locked entry drawn greyed with the gateway's reason; and `editor.gd`'s `_build_picker`, each of `ed3a`'s and `ed3b`'s pieces drawing what was sent or composing one JSON Patch from a click, while the verdict, the bounds, a lock and its reason, and the patched text (`patch_plan`'s answer) still come from the gateway; and, from S3's `fixp` (decisions-log item 174 (8)), `value_field.gd`'s select on focus, the focus released at open, Enter and Send emitting the text as typed, and the first-click rule ending at the first key typed; a refusal drawn in the value field's popup (`FieldAsk`, `FieldAsk::Refused`, `status_rule_refused_changed`) and on the chip's rule (`RuleRefusal.key`); `Editor::field_opened`, `bridge.editor_field_opened()` and the token carried by `Job::RuleEdit` and `Job::Visit`, so only the field that asked hears the answer; `_draw_rules`' closing of the value field's popup, the choice menu, the name menu and the condition picker when the rendering changes, and `_rebind_number`; the one close after an action pick (`close_menu`, `_map_menus`); the lobby's `ready_line`, a branch on the watch state's `sealed_this_round` (sealed, not sealed, not told); the entry list with its wrapped lock sentences, its placement beside the parent and its `ScrollContainer` capped at the window's height (`open_entry_list`); the popups' one opaque panel (`opaque`); the Build target reader (`targeting::build_targets`) with its marks and box outline (`_draw_build`, `_box_outline`); the dormant box's refusal path (`DormantRefusal`, standing only while its reason does) and its logging (`dormant_log`, and `lobby.gd`'s `--log-input` line for it); Load's folder (`load_folder`, `last_file`) and the editor state's `build_targets` key; `values.gd`'s `int_of`; and, from S3's `prob` (decisions-log item 182 (8)), `lobby.gd`'s `new_match_text` and `preset_name`, the preset's name from `HostLink.PRESET` through `strings.gd`'s `preset_<name>` rows, deciding nothing, and `preset_line`, a branch on the bridge's `preset_check` word, for display; `host_link.gd`'s `reset`, after a refused Resume; `rig.rs`'s `StatusFacts`, `MatchPreset`, `ServedPreset` and `PresetCheck` and the seat's open-time `get_status` (scheduling), and `bridge.rs`'s `watch_expect_preset`; `wizard.rs`'s `TemplateRow.guided` and its unreadable-list refusals, `editor_view.rs`'s `guided`, `guided_reason` and `templates_read`, `editor.gd`'s mark and sentence drawn as sent, and the per-Lull re-ask of `list_templates` (scheduling); `rig.rs`'s `event_rows`, `EventRow` and `Speaker` (a branch on the typed payload) and `lobby.gd`'s `event_text_of`, drawing a memo under the speaker word; `rig.rs`'s `Recap.memos`, read once per recap and drawn by `lobby.gd`'s `recap_text_of` as sent; `view.rs`'s `Entity.ring` and its two refusals, `bridge.rs`'s `ring` key and `vista.gd`'s `_set_ring` and `_ring`, drawing the served radius; `bridge.rs`'s hostless `watch_recap_of_response`, `watch_rows_of_response`, `watch_status_of_response` and `editor_templates_of_response` (`wizard::templates_of_text`), for the shots; `editor.rs`'s `ReadFailed` for the template list (`templates_failed`, `templates_read`) and `templates_unchecked` (the shut door, in the checks' words, through `editor_view.rs`'s shared `unchecked_dictionary`), `bridge.rs`'s `status_failed`, `status_detail`, `sealed_this_round` (the rig's: the seat's word for this round and phase only) and `templates_known` keys, and `lobby.gd`'s `lobby_status_*` words; `rig.rs`'s `SealFact` and the seat's `get_status` at each Lull's opening and after an accepted seal (scheduling), `Editor::take_sealed_mark`, and Ready waiting behind that read; `lobby.gd`'s `_offer_chooser` after any failure (a branch on "a failure came, and was it a refused Resume", reading no words) and `_resuming` cleared on the announce, and `host_link.gd`'s `_connect` and `_read_announce` stopping once the link is done, with `reset` deferred; `editor.gd`'s static `fill_templates` and `guided_in` and `GUIDED_LOOK`, the mark a look with the gateway's sentence as its only words; `smoke_check.gd`'s lookup of New match by `Lobby.new_match_text()`, `watch_check.gd`'s Probation leg (the six-field line refused, `reset`, the lobby's line, `get_status` naming `probation`, the guided mark drawn as sent) and the custom legs' `get_status` check, and `client_check.gd`'s `_check_the_lobby_after_a_failure`; and the hostless scenes `ring_shot`, `lobby_shot` and `templates_shot` and their scripts, which draw committed byte copies and decide nothing; and, from S3's `fixq-c` (decisions-log item 197), the editor's planning wire and the transport under it, none of which decides a rule: `view.rs`'s `Entity.look` (`Look`, `LookShape`), `title` and `building` carried as sent, refused with the page when they do not fit the answer's shape (a look on anything but a structure or a ruin, a look with an edge of zero or a shape this build has no name for, a structure or a ruin with no look, going up on anything but a structure), `bridge.rs`'s `look`, `title` and `building` keys, and `vista.gd`'s `_look_mesh` (the primitive a look names within its voxels: `TOWER_SHARE`, `DISH_FOOT`, `DISH_HEIGHT`), its see-through drawing of a structure the view says is going up (`GOING_UP_ALPHA`, read from `building` alone), its name from `title` and `_same_look`'s redraw on a change of look, title or going up; `rule_list.rs`'s `RuleChip.outside` and `RuleChip.op` as sent (`op_of`), `chip_patch`, `remove_patch` and `op_patch`, `ChipEditor::Number`'s `display_unit` and `value_text`, and `ChipEditor::Choice`'s `titles`, refused when they do not pair with the values; `vocabulary.rs`'s `AnchorShape`, `queue_blueprints`, `groups`, `group_value`, `setting_parents` and `add_composed_target_row`, and `HeldTarget.line`, refused when the lines do not pair with the targets; `editor.rs`'s `set_number_text`, sending the text as typed to `set_value_text` (`Job::SetValue`; `Unchanged` when the text is the chip's `value_text`, a comparison of texts that reads no number), `change_setting_number_text`'s two calls (`Job::VisitValue`, `Job::VisitValueText`; the new step's index read by the lax `route_len` to name where the gateway writes, `RouteUnread` when it cannot be read) and `Undo::Text` (the text from before an edit made in two calls, restored with no call), `new_rule` (`Job::NewRule`) and `remove_rule`, `choose_group`, the wall's two-click pick (`PickOn::WallBox`, `pick_corner`, `Job::WallBox`; `NoAnchorShape`), `edit_of`, `slot_patch_of` and `voxel_params`; `editor_view.rs`'s `editor_into` (a setting row carries no `outside` and no `pick_op`) and its `anchor_shape`, `queue_blueprints`, `groups`, target `line` and `travel_text` keys; `targeting.rs`'s `ChipFeature.travel_text`; `bridge.rs`'s `editor_new_rule`, `editor_remove_rule` and `editor_choose_group`; `editor.gd`'s titles drawn in the choice and setting menus (`setting_value_text`, which says a value is unlisted or not shown and never draws its JSON), the value field pre-filled with `value_text` in `display_unit` and its bounds said in `unit`, joined to their unit with a space (a join of the gateway's words, not a conversion), the Remove list's lines, the Queue's own list (`ENTRY_LISTS`), `_on_rule_remove` and `_on_rule_add`, and the picker's dispatch on a group's or a predicate's metadata; `rule_list.gd`'s Remove and Add a rule buttons and `condition_picker.gd`'s groups section; the Ready line's facts, which are the gateway's: `rig.rs`'s `Rig::forget_seal` (an accepted submission, a new round and a reopened seat link each clear the seal fact, so the line says the client is asking), `status_read_failed` and `STATUS_RETRIES` (a refused read owed again only once `Timing::keepalive_due` says the seat link has been quiet for the keep-alive, `status_retry_owed`, reset at every phase change; scheduling), `Rig::seal_not_told` and `lobby.gd`'s `lobby_ready_not_told` words; the transport cap and buffers: `pharmakos_proto::transport::MAX_MESSAGE_BYTES`, which the rig checks every frame against as it is sent (the send path, after `frame_text` builds it) and refuses one past it before it is sent, and `transport.rs`'s `OUTBOUND_BUFFER_BYTES` and `INBOUND_BUFFER_BYTES` (`pharmakos_proto::transport::MAX_ANSWER_FRAME_BYTES`: the largest answer the gateway sends and a frame's header, decisions-log item 210), passed through by `bridge.rs`'s `watch_transport_limits` and set on every peer by `host_link.gd`'s `_connect` and `new_peer`, which compute neither, with `packets_of` reading a peer's packets and `pump` reading `send_text`'s error and handing it to `watch_send_failed` (`Rig::send_failed`, `Rig::send_failures`), and `strings.gd`'s `message_limit` and `Strings.text`'s fill of `{limit}`, which writes in the number as sent; the settling of a call that did not complete, which is not a decision about the game: `rig.rs`'s `Unfinished` and `Rig::unfinished`, the one place where a call refused, too large to send, failed to send, closed on, unreadable or timed out is settled per purpose, with `ClosedOnMessage`, `Rig::closed_on_message`, `Close`, `Rig::closed`, `Rig::link_open`, `Purpose::word` and `connection_word`, the `Ledger` (`late`, `idless`), `admin_reread` and `Recap::refusal_cause`, the held requests (`held_plans`, `plan_asking`, `Unfinished::Held` and `Reconnect::closed_free`, which holds an editor request that a link which has answered closed on, until the text changes or the next phase) and the held view (`held_view`, `view_asking`, `view_call`, `is_held`, `Rig::view_held`, asked again only after the keep-alive and only in a new phase), `editor.rs`'s `Cause` (`AnswerTooLarge`, `TimedOut`), `Editor::unfinished`, `UnfinishedCalls`, `UNREADABLE_KEY`, `lost_pending`, `lost_resolved` and `ReadyPress` with `Editor::set_ready_pressed` (a pressed Ready shuts the editor to new asks as the sent Ready does), `Editor::door`, which answers the door a pressed Ready shuts and which the panel's `door` key, the E0601 checkbox and `shut_to_asks` read, and `bridge.rs`'s `closed_on` with `lobby.gd`'s `status_line` and `closed_on_line`, a branch on it, for display; the reconnect policy, which is connection scheduling: `Reconnect`, `RECONNECTS`, `RECONNECT_BACKOFF_US`, `LinkAction`, `Rig::link_action`, `Rig::give_up` and `Rig::link_attempts`, with `bridge.rs`'s `watch_link_action`, `watch_give_up` and `watch_link_attempts`, `host_link.gd`'s handing of each close once to the rig and its `gave_up_words`, and, from S3's `outcap` (decisions-log item 210), a host that has exited: `Rig::host_exited`, told once with the host's last line, which makes `Rig::link_action` answer `GiveUp` for a closed link at once, and `GaveUp.host_exited` with the host's words, `bridge.rs`'s `watch_host_exited` and the `host_exited` and `host_words` keys of `watch_give_up`, and `gave_up_words`' host lead, so the lobby says the host's own words first and waits out no reconnect budget; the call deadline (`CALL_DEADLINE_US`, `Link.in_flight_since` and `close_owed`, `settle_overdue`, `Rig::link_must_close`, `Unfinished::TimedOut`), the resent Ready (`READY_RESENDS`, `ready_resends`, `ready_resend_at`, `Rig::ready_failed` with the bridge's `ready_failed` and `ready_failed_detail`, which `lobby.gd`'s `ready_line` reads for display), and the rig's decision to abort a link: `rig.rs`'s `Transport` (`of_ready_state`), `Link.transport` and `transport_since`, `Rig::transport`, `CONNECT_DEADLINE_US`, `CLOSE_GRACE_US` and `last_poll_us`, with `bridge.rs`'s `watch_transport` and `host_link.gd`'s `_pump_link` (it reports the peer's state every frame and aborts the peer when the rig says so, `close(-1)`, `_aborted`, reading an aborted link as closed), `_pump_links` and the test-only `attach` and `pump_attached`, which run the links against a listener with no host process for the watch check's silent-host legs, the sums of all of which (`waited_us`, `lasted_us`, the policy's and the Ready resend's) join `SCHEDULING_SUMS` word for word; the file write, which is not a rule (it replaces the file the player chose, or the lobby's one file, with the bytes it was handed, atomically, and says what is on disk, and no playbook can name a path, section 7): `write.rs`'s `write_whole`, `remove_whole`, `WriteFailure`, `Written`, `Removed`, `Files`, `RealFiles`, `temp_of`, `is_windows_reserved` and `has_windows_bad_ending` and its platform's refused names, `bridge.rs`'s `file_write`, `file_remove` and `file_failure_names`, `strings.gd`'s `write_words`, `editor.gd`'s `save_file` (its words `status_save_not_done` and `status_saved_with_note`) and `lobby.gd`'s `_remember`, `_forget` and `remembered` (its words `lobby_not_remembered` and `lobby_not_forgotten`, and `write_leftover` where a file could not be removed); `host_link.gd`'s `start` failing when the config line is not written, `instance_log.gd`'s said failures and `boot.gd`'s `_go`; and the checks: `src/rig/tests/faults.rs` (the seeded fault test, with its self-test of deliberately bad rigs), `tests/write.rs`, `tests/transport.rs`, `no_arithmetic.rs`'s conversion ban (`TYPED_SCRIPTS`, `CONVERSIONS`, `CONVERSIONS_KEPT`) and error scan (`ERROR_RETURNING`, `deferred_error`), `client_check.gd`'s `_check_the_looks`, `_check_the_planning_wire`, `_check_the_remembered_line`, `_check_the_transport` and `_check_a_close_on_a_message_is_said`, and `watch_check.gd`'s `_planning_wire`, `_pastes`, its closes-on-a-message and host-gone legs and its two silent-host legs; and, from S3's `prob` part 2 (decisions-log item 200), Playtest mode, which counts and exports and decides no rule: `pacer.rs`'s `MAX_ATTENTION_STEP_US`, `PlaytestClock` (`start`, `stamp_ms`, `seen`, `focus`, `push_began`, `push_ended`, `push_left`, `lull_began`, `lull_ready`, `lull_ended`, `lull_left`, `last_us`, `in_push`, `in_lull`) and `PushTime`, `LullTime`, `LullEnd` and `ClockFault`, together Playtest mode's wall time accumulated by focus and by phase with frame gaps apart, durations and never judgements; `playtest.rs` in full (the `Recorder` and its typed counters and records, `PushRecord`, `PushEnd`, `LullRecord`, `MatchRecord` and `MatchEnd`; `Code` with `of_refusal` and `of_verifier` and its closed sets; the in-memory diagnostics log and its closed grammar, `Event`; `DropReason`, the caps and `Recorded`; `Recorder::answered`, `Recorder::shown` and `Recorder::seen`, which read a rig answer's phase change and refusal code, the editor's error rows' codes and a frame's reading, and nothing else; `Recorder::match_begun`; `Survey::answered` and the survey's typed answers; `files`, `bundle` and the stored-zip writer; and `export`, which takes the survey with the path and writes the bundle through `write::write_whole` to the path the tester picked); `bridge.rs`'s `playtest` field with its one guarded call each in `watch_begin`, `watch_receive`, `watch_outbox` and `watch_command`, and `playtest_set`, `playtest_focus`, `playtest_camera`, `playtest_export` and `playtest_state`; `camera_rig.gd`'s `moved` signal, its `_panning` and `_turning` edges and their reset on a right press and on focus loss, a camera move said once when it starts; `playtest.gd` in full (`setup`, `switch`, `_notification`, `camera_moved`, `_process`, which makes no bridge call while Playtest mode is off, `show_state`, `note_text`, `_wanted_changed`, `_count_text`, `open_export`, `export_to` and `export_words`: no clock, no arithmetic and no file of its own); `lobby.gd`'s `_playtest_ready`, which places it; and the checks, `client_check.gd`'s `_check_the_playtest_lobby`, `_check_playtest_off_costs_nothing` with its `CountingBridge` and `_check_a_lost_release_counts_the_next_turn`, `watch_check.gd`'s `_playtest_on` and `_playtest_bundle` and the hostless `playtest_shot.gd`; and, from S3's `opsave` (decisions-log item 202), the player's side of a host that stopped: `host_link.gd`'s `_stderr_tail`, `last_line_of` and `_tell_host_exit` (the host's last standard-error line after its announce, told to the bridge once the host process has exited; the give-up stays the rig's), `lobby.gd`'s status-line display of the rig's `last_error` (`lobby_last_refusal`), `rig.rs`'s `last_error` rule (it holds the refused call's method, through the link's `in_flight_method`, and clears when a later call to that method is answered or the phase changes) and `watch_check.gd`'s `_ended_match_refused`, `_unsaved_host_said`, `_unsaved_host_lobby`, `_folder_named` and `_remove_tree` (test legs); and, from S3's `vcap` (decisions-log item 203), as S3's `leftout` left it (decisions-log item 214): `editor.rs`'s `LEFT_OUT_CODE`, the verifier's marker code restated, held to the verifier's source by `tests/report_cap.rs`, which also fails if the editor names a copy of the verifier's per-code cap again; `placement_verdict`, which draws a ghost not known (`GhostState::Unknown`) rather than legal when no error points into the placed step and the report's `left_out` holds an entry whose own `severity` is an error, with the report's own `I0007` words (`left_out_words`), and `Editor::conflicts_left_out`, which says, in those words, that conflicts were left out when an entry names the conflict code (`editor_view.rs`'s `conflicts_more`, drawn under the list by `rule_list.gd`); and `editor.gd`'s refusal to draw a ghost state it has no colour for (`ghost_unnamed`); and, from S3's `zerotitle` (decisions-log item 208), a zero's words and a bound's text, drawn as sent and never tested or converted: `rule_list.rs`'s `bound_text` and `untitled` (a bound sent without its text, text sent for a bound that is not set, a value title that is not its shape's `zero_title` and one on a choice or a reference, each refused on the answer's shape), `ChipEditor::Number`'s `min_text`, `max_text`, `zero_title` and `value_title`, and `ParameterShape::Number`'s `min_text` and `max_text`, carried as sent, `editor_view.rs`'s `bounds_into` and the `zero_title` and `value_title` keys of `editor_into`, `vocabulary.rs`'s `beacon_detail_of` copying a row's `value_title`, `editor.gd`'s `setting_value_text` (the title beside the number) and `_open_number` (`min_text` and `max_text` as the bounds, `value_title` as the value's words, and `zero_title` as "0 here: ..." when `value_title` is empty), `condition_picker.gd`'s `parameter_text` and `strings.gd`'s `rule_number_titled`, `rule_number_titled_beside`, `menu_setting_titled` and `rule_number_zero`; from S3's `outcap` (decisions-log item 210), a view listing that spans pages: `view.rs`'s `ViewModel::begin_listing`, which drops the entities joined from a listing that did not complete, and `rig.rs`'s `Answer::view_starts`, whether a page begins a listing (a keyframe, or a page asked with any cursor but the one the last unfinished page handed back; scheduling, because the cursor is opaque to the model); and, from S3's `edlists` (decisions-log item 211), a beacon's lists drawn and emptied: `vocabulary.rs`'s `HeldList` and `BeaconDetail.lists`, read as sent, with its refusal of a list with no clear pointer, and `clear_row`, which composes one `set_mandate_settings` row writing the sent `clear_pointer` `true`; `Editor::clear_list`, which composes the clear only for a row that carried the gateway's `clear_title` (its one refusal of shape is `RuleEditRefusal::NoClearOffered`); `bridge.rs`'s `editor_visit_row` `clear_list` row; `editor_view.rs`'s `lists` (title, lines, `clear_title`, `empty_title`, each as sent); `editor.gd`'s `_list_submenu` and `LIST_CLEAR_ID`, which draw the lines, the empty word when sent and the clear when sent and test nothing about the list; and `strings.gd`'s `menu_list*` keys and `status_rule_refused_no_clear_offered`; and, from S3's `leftout` (decisions-log item 214), what a report and a template list left out, read as sent from the typed fields `VerifyReport.left_out` and `ListTemplatesResponse.refused`: `editor.rs`'s `left_out_of`, which reads a report's `left_out` field and counts no rows, and the editor's `left_out` kept beside its rows (`Editor`, `CheckedPreview`), from which the ghost's Unknown verdict is decided by an entry's own `severity` and `conflicts_left_out` by an entry's code; `with_known_severities`, the client's refusal of a report whose `left_out` entry names no known severity; `wizard.rs`'s `TemplateList`, `RefusedRow` and `RefusedReason` with `refused_of`, the client's refusals of a refused-files entry with no known reason or a count of none; `editor_view.rs`'s `library_refused` state (`library_refused_array`); `editor.gd`'s `fill_templates` refused lines, `refused_lines` (a missing or malformed list drawn as the bridge's refusal), `refused_in`, `refused_drawn` and `LIBRARY_REFUSED_REASONS`, each drawing what the gateway sent; and the checks `client_check.gd`'s `_check_the_refused_library_files` and `watch_check.gd`'s `_refused_files_said` with `_refusing_root`; and, from S4's `rotes` (decisions-log item 255), rotes in the rule list, each piece drawing what the gateway sent or composing one JSON Patch from a click: `vocabulary.rs`'s `install_row`, which appends the vocabulary's `rotes` entry's skeleton as sent, and `Vocabulary.rotes_refused`, read as sent through `wizard.rs`'s `refused_of` (with `RefusedReason::NotARote` and `RoteNamedOtherwise`); `Editor::install_rote` and the bridge's `editor_visit_row` `install_rote` row; `rule_list.rs`'s `RuleMember` (each card's pointer, list, place, title and the `before` and `after` the gateway sent) and `copy_patch` (a copy to the sent list's end, RFC 6901's `/-`); `editor.rs`'s `CardEdit`, `edit_card` and `card_patch`, which compose a `move` onto the sent `before` or `after`, a `copy` or a `remove`, and refuse a side the gateway sent nothing on (`AtTheEnd`), a card the list no longer holds (`NoSuchCard`) and one redrawn since (`CardChanged`); `ChipEditor::Text`, a card's label typed and sent as typed to `set_value_text` through `set_number_text`; `editor_view.rs`'s `members`, `rotes` and `rotes_refused` keys and the `text` editor; the bridge's `editor_edit_card`; `rule_list.gd`'s `_cards`, which draws each card's title as sent with Up and Down taking a click only where the gateway sent a card on that side; `editor.gd`'s `ITEM_LIST_ROTE` entry list with `_entry_note` (an empty list's line and the refused rote files' lines, as sent), `_on_rule_card`, and the value field opened for a `text` chip; and the checks `client_check.gd`'s `_check_a_cards_controls` and `editor.rs`'s `every_rule_edit_refusal_has_its_words`; and, from S4's `arc` (decisions-log item 256), a Sentry's arc and its Turn, each drawing what the gateway sent or asking it: `view.rs`'s `Entity.arc` with its refusals (a reach with no facing, a reach of zero) and the bridge's `arc` key; `vista.gd`'s `_set_arc`, `_arc`, `arc_of` and `planned_arc` (the sim's quarter between the two diagonals, drawn out to the reach sent; a planned target's from the facing the file writes and the reach the vocabulary sends) and `structures()`' `arc`; `vocabulary.rs`'s `Entry.arc_reach`, refused when zero or off a blueprint, and `targeting.rs`'s `BuildMark.facing` and `planned_turns` (`TurnMark`), lax readers of the player's file for a planned Sentry's facing and each `install_rote` row's turn, read as written, with `Editor::planned_turns` and `editor_view.rs`'s `arc_reach`, `facing` and `planned_turns` keys; `vista.gd`'s `planned_turn_arc`, which draws a planned turn's arc at the structure the view draws an arc on in the turn's column, with the reach the view sent; `Action::TurnSentry`, `Job::ComposeTurn`, `Wire::ComposeTurn` and `settle_turn`, which append the gateway's composed visit; `editor.gd`'s `TURNS` items (`ITEM_TURN_FIRST`), offered on a structure the view draws an arc on, `_blueprint_value` (named `_arc_reach_of` until M3's `gun4`) and `_draw_build`'s planned turns; `Job::RecycleVisit`'s `stem`, the label of the composed visit; and the check `client_check.gd`'s `_check_a_sentrys_turn`; and, from S4's slice 2
   (decisions-log item 262), a Stake's holdfast drawn and its vouch composed, each drawing what
   the gateway sent or composing one row from a click: `view.rs`'s `Grade`, `Holdfast` and
   `holdfast_of`, carried as sent, with their refusals (a grade, a pressed grade or a pip on
   anything but a beacon, a beacon with no grade this build names, a pressed grade no higher than
   the grade in force, a pip beside a pressed grade of Vouched), and the bridge's `grade`, `pressed` and
   `entered` keys; `vista.gd`'s `_set_holdfast`, `_holdfast`, `_diamond` and `holdfast_of` (the
   lit mark, the hollow mark and the pip, each drawn from a grade's name as sent, its colour from
   `GRADE_COLOURS`, which names no rule) and `beacons()`' holdfast keys; `editor.gd`'s
   `beacon_heading`, the string table's words for what was sent, and `ITEM_VOUCH`, offered where
   the view sent `entered` true (`_visit_entered`) and the text holds no vouch there yet
   (`targeting.rs`'s `planned_vouches`, a lax reader of the player's file, with
   `Editor::planned_vouches` and `editor_view.rs`'s `planned_vouches` key), with `vocabulary.rs`'s `vouch_row`,
   `Editor::vouch` and the bridge's `editor_visit_row` `vouch` row, whether the Stake may be
   vouched being the verifier's; `host_link.gd`'s `FIRST_ROUND` and `FIRST_ROUNDS`, the config
   line's eighth field's words, and `lobby.gd`'s `_first_round` chooser and
   `first_round_chosen`, a choice written as chosen, what it does being the gateway's; and the
   check `client_check.gd`'s `_check_a_stakes_holdfast`; and, from S4's `hold5` (decisions-log
   item 263), Save to library: `Editor::save_rote`, which sends `save_rote` with the text on
   screen, the rote's pointer (a rote member's sent `list` less its last `/cards`, composed from
   what was sent, held to the rendering on screen as a card's controls are, and refused as
   `RuleEditRefusal::NotARote` when no `/cards` ends it) and the name as typed, and asks
   `get_vocabulary` again once it is answered or lost (a lost one said as possibly saved,
   `status_rote_maybe_saved` and `status_lost_rotes_read`), `editor_view.rs`'s member `list`
   key, the bridge's `editor_save_rote`, `rule_list.gd`'s Save button after a rote's last card,
   `editor.gd`'s name popup (`_on_save_rote`, `_send_rote_name`), and `wizard.rs`'s
   `RefusedReason::RoteIdTaken` and `OverTheCount` with their `library_refused_*` words, while
   whether the text holds a rote there, whether the name is one and whether the library takes
   it are the gateway's; and, from S4's `cab4` (decisions-log item 269), the network drawn and
   written, each drawing what the gateway sent or composing one row from a click: `view.rs`'s
   `EntityKind::Cable`, `CableLine` and `cable_of`, with their refusals (a cable's fields on
   anything but a cable, a cable without two different ends or without whether it is whole, a
   cut on a whole cable), and `Entity.marked_by` with its refusal on anything but a unit, a
   structure or a beacon (decisions-log item 372); the bridge's `cable_ends`, `whole`, `cut_at` and `marked_by` keys; `vista.gd`'s `_cables`,
   `_links`, `_draw_links`, `_line`, `_dashes`, `_is_kind`, `cables`, `marked_by` and
   `planned_cable`, which draw a cable's line between two beacon markers the view lists, a
   cut's cross on that line and a mark's line from a beacon marker to what it marked (a unit, a
   structure or a Stake, in sight or remembered), and decide nothing, with `editor.gd`'s `_draw_build` cable branch (its `build_cable` line);
   `targeting.rs`'s `BuildAnchor::Cable`, `PressKind` and `planned_presses`, lax readers of the
   player's file, with `Editor::planned_commissions`, `planned_strikes` and `editor_view.rs`'s
   `planned_commissions`, `planned_strikes`, `from` and `to` keys; `editor.rs`'s `PickOn::Cable`
   and `pick_stake` (two clicks on beacons, refused as `RuleEditRefusal::OneStakeTwice` on the
   first Stake again) and `Editor::press`, with `vocabulary.rs`'s `cable_row`, `press_row` and
   `HeldTarget.cable_to`, and the bridge's `editor_visit_row` `commission` and `strike` rows;
   and `editor.gd`'s `ITEM_COMMISSION` and `ITEM_STRIKE`, offered by the grades the view sent
   (`_visit_record`), with whether the press or the cable may be made the verifier's; and the
   check `client_check.gd`'s `_check_the_roll_and_the_network`; and, from M4's `sur4` (decisions-log
   item 320), a surety drawn and its pledge composed, each drawing what the gateway sent or
   composing one row from a click: `view.rs`'s `Holdfast.underwritten`, `Entity.guarantors` and
   `surety_fits`, carried as sent, with their refusals (a surety on anything but a beacon,
   `underwritten` false, a guarantor told entered or told guarantors, a ward not Vouched through its
   guarantors alone, naming itself or naming one twice); the bridge's `underwritten` and
   `guarantors` keys; `vista.gd`'s `SURETY_COLOUR` and `SURETY_LINE_COLOUR`, which name no rule, the
   guarantor's lit badge and the ward's hollow one in `_holdfast`, and `_draw_links`' dashed line
   from each guarantor the view names to its ward, drawn only between two beacon markers it lists;
   `editor.gd`'s `beacon_heading` words for a guarantor and a ward (the guarantors' names joined as
   sent) and `ITEM_UNDERWRITE`, offered where the view's grades and pip say the record holds a hand
   vouch, or the text vouches there, and the view tells no pledge and the text holds none
   (`_visit_told_entered`, `_visit_underwritten`; the same reading now keeps Commission off a ward,
   whose Vouched is no hand's), with `targeting.rs`'s `PressKind::Underwrite`,
   `Editor::planned_underwrites`, `editor_view.rs`'s `planned_underwrites` key and the bridge's
   `editor_visit_row` `underwrite` row, whether the pledge may be made being the verifier's; and the
   check `client_check.gd`'s `_check_a_surety`; and, from the watch pass's
   `director` (decisions-log item 281), the director camera, which reads only what the gateway
   sent this seat and decides nothing about the game: `director.rs` in full (`Director`,
   `DirectorError`, `Rules` and `RULES`, `Sight`, `Shot`, `Director::home`; its sights are the
   feed's rows the gateway told at a place and, between two complete views, another seat's unit
   coming into sight, another seat's shell and a hit-point drop as sent, gathered into scenes
   it holds and leaves by priority), `pacer.rs`'s `waited_at_least`, the one subtraction its
   timing needs, the bridge's `director_seat`, `director_switch`, `director_on` and
   `director_shot` (a shot put on the ground the view holds in its column) and its hand-off of
   the feed's rows and of each complete view, `camera_rig.gd`'s `direct`, `stop_directing`,
   `_framed` and `SIGHT_DISTANCE`, `DRIFT_DISTANCE`, `DIRECTOR_PITCH` and `DRIFT_RATE`,
   `lobby.gd`'s Director toggle, `set_director`, `_on_director_pressed`, `_direct`,
   `director_on`, `takes_camera` read in `_input`, `_whole_map`, its switch at each phase change
   and its hand-back on the rig's `moved`, and `strings.gd`'s `lobby_director`; and the checks
   `client_check.gd`'s `_check_the_director`, `watch_check.gd`'s director leg with
   `_director_shots` and `_placed`, and `tests/feed_kinds.rs`, which holds the feed kinds the
   director watches to the sim's event names; and, from the watch pass's `sound` (decisions-log
   item 282), the match's sounds, made from code and heard only from what the gateway sent this
   seat, deciding nothing about the game: `synth.rs` in full (`RATE`, `BANK`, `Recipe`,
   `Voice`, `Source`, `LIMITS`, `check`, `SynthError`, `wave`, `recipe`: each wave
   whole-number arithmetic, its own lengths the one time it computes with,
   `tests/no_arithmetic.rs`' `WAVE_MODULE`), `sound.rs` in full (`Ear`, `Cue`, `Unheard`,
   `EVENT_SOUNDS`, `VOICES`, `MAX_QUEUED`, `voices`: a cue is a feed row told at a place, or,
   the gateway's word that a gun fired where the seat saw it fire (a shot, at the gun; the watch
   pass's `gunfire`, decisions-log items 283 and 289), or, between two complete views of an
   asset, a hit-point drop or a structure going up, heard only in a Push that is not skipping; `view.rs`' `Entity.fired`, carried as sent,
   and `marks_and_weapon_fit`, its refusal on anything but a unit, a structure or a beacon), the bridge's `sound_bank`, `sound_cues`,
   `sound_kinds` and `sound_unheard` and its hand-off of the feed's rows and each complete view,
   with the ear forgotten at `watch_begin`, rebased at a keyframe and its rows cleared at a
   Push's start, `sound.gd` in full (its buses and limiter, its pools of players, `play_cues`,
   `play_cue` and `play_at`), `lobby.gd`'s sound node, Volume slider and Mute (`set_volume`,
   `set_mute`, `sound`) and `strings.gd`'s `lobby_volume` and `lobby_mute`; and the checks
   `client_check.gd`'s `_check_the_sound`, `watch_check.gd`'s sounds leg with `_heard_cues`,
   `no_arithmetic.rs`' `the_wave_module_reads_no_clock_and_names_no_tick` and
   `tests/feed_kinds.rs`, which holds the kinds the ear hears to the sim's event names; and,
   from the watch pass's `cables` (decisions-log item 284), a cable drawn as a ribbon over the
   ground of its run, which says where to draw and never whether the sim has laid it there:
   `view.rs`' `run_columns` (the sim's own walk of a run, held to the sim's committed vectors by
   `tests/cable_runs.rs`) and `ViewModel::ground_run`, the bridge's `view_ground_line`, and
   `vista.gd`'s `_cable_ground`, `_ground_keys`, `_ground_stale`, `_build_ribbons`,
   `ribbon_geometry`, `_quad`, `_over`, `_cut_centre`, `ribbon_points`, `ribbon_low` and
   `ribbon_high`, the mark's running dashes (`_pulse`, `MARK_PULSE_RATE`, `_dashes`' shift) and
   `RIBBON_HALF_WIDTH`, `RIBBON_LIFT` and `CUT_LIFT`, with the check `client_check.gd`'s
   `_check_a_cable_is_a_ribbon_over_the_ground`; and, from
   the watch pass's `memos` (decisions-log item 285), the recap's memos grouped by the round the
   gateway sent beside each: `rig.rs`' `MemoWhen` (with `MemoWhen::ALL`) and `MemoRow.when` (a
   comparison of the memo's round with the round the recap settles, `GetRecapResponse.round`,
   both as sent, with its refusal of a round of 0, past the settled round or in a recap that
   settles none), `editor_view.rs`' `when` key, `lobby.gd`'s `MEMO_GROUPS` and `recap_text_of`'s
   groups, and `strings.gd`'s `lobby_recap_memos_earlier` and `lobby_recap_memos_not_kept`; and, from
   the watch pass's `voice` (decisions-log item 286), the narrator, which draws the gateway's
   captions as sent and chooses only which one is on screen and when: `narrator.rs` in full
   (`Rules`, `RULES`, `Unshown`, `Narrator`: a caption ranked by its row's kind through
   `director.rs`' `rank_of`, held for `hold_us` unless outranked, waiting no longer than
   `fresh_us`, at most `max_waiting` waiting, a caption whose words are on screen, waiting or
   shown within `repeat_us` dropped as a repeat, shown only from a watched Push, each one
   unshown counted by why; and `Watching`, whether the feed's rows are a Push's played without
   skipping, a watched Push's last rows, read in its recap or at the match's end, included,
   which the ear asks too), `rig.rs`' `EventRow.caption`, carried as sent, the bridge's
   `narrator_caption`, `narrator_unshown`, `watching`, the row dictionary's `caption` key, its
   hand-off of the feed's rows and its fresh narrator at `watch_begin`, `lobby.gd`'s
   `_caption`, `_draw_caption` (kept clear of the editor's panel while it is open) and
   `CAPTION_FONT_SIZE`, `CAPTION_OUTLINE`, `CAPTION_BOTTOM` and `CAPTION_MARGIN`, hidden by
   `_offer_chooser`; and the checks `client_check.gd`'s `_check_the_narrator`,
   `watch_check.gd`'s captions in its director leg and its ended-match leg
   (`_captions_on_screen`, `_captions_by_kind`) and `tests/feed_kinds.rs`' `every_kind_the_gateway_captions_has_a_rank`; and, from S4's `doc2`
   (decisions-log item 293), the wizard's card: `wizard.rs`' `Instance.why_card`, carried as
   sent, with its refusal of a card sent with no why, `editor_view.rs`' `why_card` key, and
   `wizard.gd`'s card line with `why_card_text`, drawn beneath the why as sent and only when
   sent, in `strings.gd`'s `wizard_why_card` words, with the check in `client_check.gd`'s
   `_check_the_value_field`; and, from S4's `seat1b` (decisions-log item 295), the lobby's
   opponents: `opponents.rs` in full (`Opponent`, `Opponents`, `opponents_of_text`, with its
   refusals of a listing that is not one, a doctrine with no id and two under one id), the
   bridge's `lobby_opponents_of_output`, `host_link.gd`'s `list_opponents` (one `gamectl
   doctrines` run as the lobby opens), `doctrines_field` and `config_line`'s ninth field, a
   choice written as chosen, and `DEFAULT_OPPONENT`, a name only; and `lobby.gd`'s opponent
   chooser (`_load_opponents`, `take_opponents`, `fill_opponents`, `opponent_chosen`,
   `new_match_line`), Open's words (`opponent_words`, `_toggle_opponent_words`, the sentences
   drawn as sent), and the status line's `lobby_opponents_unread` and `refused_words` (the files
   the listing left out, in the template list's words), with the check `client_check.gd`'s
   `_check_the_opponents`, which doctrine plays and what it does being the host's; and, from M3's
   `gun4` (decisions-log item 307), every gun's danger area drawn and what each rote spares said,
   each drawing what the gateway sent: `view.rs`' `Danger`, `danger_of` and `Entity.danger`,
   carried as sent, with their refusals (a reach of zero, a blast with no reach, a reach on
   anything but a structure or a beacon, a reach beside an arc), a blast of zero carried as sent,
   and `reaches_of`, and the bridge's `reach` and `blast` keys; `vocabulary.rs`' `Listed`,
   `Entry.danger`, refused off a blueprint and beside an arc's reach, and `Entry.spares`, read
   through `pharmakos_proto::vocabulary::spares` (`spares_of`) and refused off a rote's entry,
   with `editor_view.rs`' `reach`, `blast` and `spares` keys; `vista.gd`'s `_set_danger`,
   `_danger`, `_shell`, `danger_of`, `planned_danger`, `BLAST_COLOUR` and `DANGER_SEGMENTS`, which
   draw a see-through sphere at the reach sent and a fainter shell the blast sent further out, and
   a planned gun's three circles at each, and `strings.gd`'s `value_reach` and `value_blast`, the
   words for an unreadable one; `editor.gd`'s `_blueprint_value`, `_draw_build`'s danger branch
   (`planned_danger` from the reach and blast the vocabulary sends for a planned gun's
   blueprint), `spares_text` with `EVERY_GRADE`, which names the grades sent in the string
   table's `rote_spares`, `rote_spares_every` and `rote_spares_none` words and ranks none, and
   `_entry`'s `Spares` line under a rote's title in Install a rote's list; and the check
   `client_check.gd`'s `_check_a_guns_danger_area`; and, from M4's `draft2` (decisions-log item
   316), the Steward's draft, drawn as sent and opened, each piece drawing what the gateway sent or
   asking it: `steward_draft.rs` in full (`StewardDraft`, `Drafted`, `DraftPart`, `RoundOpens`,
   `UNDRAFTED_CODE` and `drafted_of`, with its refusals of an answer the gateway does not file: no
   playbook, no doctrine, no part, a part naming no card or giving no line); `editor.rs`'s
   `Job::StewardDraft`, read first as each Lull opens, `open_round_text`, which opens the round on
   the draft, on last round's orders as `carry_forward` did when no draft was read, or blank with
   the switch off, deciding no rule, `open_for_round`, which puts the text a round opens over onto
   the Undo history as one step, `drafts_settled`, the round's wait on its list of drafts, the Undo
   history's room (`UNDO_ROOM_BYTES`, `UndoHistory`, `Undo::held_bytes` and `UndoForgot`, a
   count of the bytes the editor's own copies hold, deciding no rule, with `undo_forgotten` and
   `editor_view.rs`'s `undo_forgotten_room` key),
   `redraft`, `open_last_round`, `open_by_hand`, `last_round_listed`, `set_round_opens` and the
   handling of the read's `NOT_FOUND`, the Steward's answer, drawn in the gateway's words and not
   counted as a refused call; `editor_view.rs`'s `steward_draft` key; the bridge's
   `editor_set_opens_on_draft`, `editor_opens_on_draft`, `editor_redraft`, `editor_open_last_round` and
   `editor_steward_draft_of_response`, and the switch it keeps across matches; `editor.gd`'s
   `steward_text` and its section with Redraft and Last round's orders, and `lobby.gd`'s switch,
   a choice handed to the bridge as made; and the check `client_check.gd`'s
   `_check_the_stewards_draft`, which doctrine drafts and what it writes being the host's; and,
   from M4's `stew1` (decisions-log item 318), the seat's own Steward in the rule list, each piece
   drawing what the gateway sent or composing one JSON Patch from a click: `steward.rs` in full
   (`StewardList`, `StewardCard`, `steward_list_of`, `patched_of`, `saved_of` and
   `steward_list_of_text`, which cut the doctrine's prose where the gateway says, as
   `rule_list_of` does, and refuse an answer of a shape it does not send: no fingerprint, a card
   count other than the prose's lines, a card off its own line, a member that is not its card's, a
   card with no switch, a chip that is not a choice or names no op); `editor.rs`'s `OwnSteward`
   (with `None`, the gateway's `NO_STEWARD_CODE` drawn as the read's answer), `DoctrinePatch`, `DoctrineUndo`
   (held within `UNDO_ROOM_BYTES` by `bound_doctrine_undo`, and dropped by `take_read_steward`
   when a read shows another doctrine), `STALE_DOCTRINE_CODE`,
   `Job::OwnSteward` (read every Lull, after the reads the round opens on), `Job::PatchDoctrine`
   and `Job::SaveDoctrine`, `steward_choose` and `steward_card` (one `replace`, `add`, `move`,
   `copy` or `remove` at the pointers sent, made against the fingerprint sent), `doctrine_undo`
   (the inverse patch the gateway handed back, sent unchanged), `save_doctrine` (a name and a
   title sent as typed), `steward_blocked` and the reading again after a patch refused as made
   against another doctrine (said as possibly made for a patch sent again), with
   `library_dropped`, `settle_library`, `own_steward_call`, `patch_doctrine_call` and
   `save_doctrine_call`; `editor_view.rs`'s
   `own_steward` key (`own_steward_dictionary`); the bridge's `editor_steward_choose`,
   `editor_steward_card`, `editor_doctrine_undo`, `editor_save_doctrine` and
   `editor_own_steward_of_response` (with `Editor::show_steward`); `rule_list.gd`'s
   `fill_steward`; `editor.gd`'s
   `_draw_own_steward`, `own_steward_text`, `_on_steward_chip`, `_on_steward_card`,
   `_on_save_doctrine` and `_send_doctrine_name`; the fixture `godot/fixtures/own_steward.json`,
   a byte copy of the gateway's golden; and the check `client_check.gd`'s
   `_check_the_stewards_rule_list` with `_draw_steward`, whether a doctrine may be
   left as edited, and under what name it may be saved, being the gateway's; and, from M5's
   `study4b` (decisions-log item 329), a Stake's study and each lock's kind, each piece drawing
   what the gateway sent: `view.rs`'s `Study`, `Standing`, `Book`, `PushStudy`, `BenchProof`,
   `StudyLine`, `study_of` and `line_of`, carried as sent, with their refusals (a study on
   anything but a beacon, a run of negative time, witnessed and not online, some of a Push's
   facts without the rest, a book or a bench's line this build has no name for, two benches on
   one line, a line on anything but a structure or one this build has no name for), and the
   bridge's `study` and `line` keys (`study_dictionary`: the run as `pacer.rs`'s `clock_text`
   draws it, a unit conversion for drawing as `yaw_of` is, and each bench's kept and loose proof
   as the decimal text of what was sent, so no figure is converted); `vista.gd`'s `_set_study`,
   `book_badge`, `study_of`, `beacon_of`, `BOOK_COLOURS`, `BOOK_LIFT` and `BOOK_SIZE` (the book
   badge, drawn from the book's name as sent, in a Push only because the view sends a book in a
   Push only), a Proving House's name drawn with its line (`structure_line`) and `_same_look`'s
   redraw on a change of line, and `beacons()`' `study` key; `strings.gd`'s `study_lines`, the
   panel's one line a fact, each witness on its own, and `locked_tooltip`, a lock's reason with
   its kind on a line of its own; `editor.gd`'s `beacon_panel` (the beacon's heading, the
   gateway's sentence of it and the study's lines, in that order) and `_draw_heading`, which
   draws it again each frame from `beacon_of` while the panel is of that beacon and no other,
   `fill_choice`, which draws a choice's values as sent and greys a locked one with its reason
   and its lock's kind as its tooltip and hides none, and the entry list's and
   `condition_picker.gd`'s lock tooltips; `rule_list.rs`'s `Lock`, `Locked` (with
   `Locked::of_wire`) and `choice_locks`, with their refusals (a locked value the choice does not
   list, one locked twice or out of the values' order, a lock with no reason, no lock or one this
   build has no name for), carried on `ChipEditor::Choice`, `ParameterShape::Choice` and a
   vocabulary entry and family; `editor_view.rs`'s `locked_into`, `locked_words` and
   `choice_locks_into` (the `lock`, `locked` and `locks` keys, `""` for open); `editor.rs`'s
   refusal to compose a pick of a locked value (`RuleEditRefusal::Locked`, as for a locked
   entry) and `describe_beacon`'s drop of what was said of the beacon clicked before, even
   through a shut door; and the check `client_check.gd`'s `_check_a_stakes_study`, with the
   gateway's own study pages (`godot/fixtures/view_study.jsonl`) through the bridge, whether a
   value is locked, what a Stake's study holds and what the recap says of it being the
   gateway's; and, from M6's `tamp4b` (decisions-log item 346), tampering, each piece drawing
   what the gateway sent or asking it: `view.rs`'s `Tampering`, `HandWork` and `tampering_of`,
   carried as sent, with their refusals (each of the three flags on an entity the gateway never
   says it of, or written false; an unconfirmed contact no Stake marked; work by hand on
   anything but a commander, at no Stake or no place, of an act this build has no name for,
   with no title or with negative time left), and the bridge's `in_doubt`, `stripped`,
   `unconfirmed` and `hand_work` keys (`tampering_into`, the time left as `clock_text` draws
   it); `vista.gd`'s `_set_tampering`, `_tampering`, `_mark`, `tampering_of` and the constants
   beside `TAMPER_LIFT`, the stripped gun's name, the line to the work and the fainter still
   mark lines in `_draw_links`, and `beacons()`' `at`, `in_doubt` and `stripped` keys; the
   panel's words in `editor.gd`'s `beacon_heading`; `targeting.rs`'s `RememberedGun` and
   `remembered_guns`, the briefing's guns not in live sight, with their refusals (no owner, no
   machine, no place, a negative age), held for the Lull by `editor.rs`
   (`Editor::remembered_guns`), handed on by `editor_view.rs`'s `put_marks` and drawn by
   `editor.gd`'s `_draw_remembered` and `remembered_text`; the strip's click: `editor.gd`'s
   `_enemy_gun_under` (a gun is known by the arc or danger area the view sent with it),
   `_gun_is_nearer` (between a gun and a vent, the nearer to the click), `_on_enemy_gun_clicked`
   and `_open_strip_menu`, and `editor.rs`'s `Strip`,
   `Action::Strip`, `Job::ComposeStrip`, `Wire::ComposeStrip` and `settle_strip`, which ask
   `compose_tamper`, write its row as it came and say its words for the step when it lands; the scan's row, one press from the click
   (`PressKind::Scan`, `planned_scans`, the bridge's `scan` and `editor.gd`'s `ITEM_SCAN`);
   `director.rs`'s `Sight::Work`, a sight told again while it waits kept as one, and a scene's
   weight kept only while the sight that gave it is fresh; and the
   check `client_check.gd`'s `_check_tampering` with `_check_a_strip` and `_check_a_scan`, with
   the gateway's own pages (`godot/fixtures/view_tamper.jsonl`) through the bridge, whose Stake
   a gun answers to, whether a strip or a scan may be made, what is in doubt or stripped and
   which contact counts being the gateway's and the sim's; and, from `known2` (decisions-log
   item 350), the Stakes a seat remembers, each piece drawing what the gateway sent or asking it:
   `targeting.rs`'s `RememberedStake` and `remembered_stakes`, the briefing's Stakes the gateway
   says are not in sight (`in_sight`, which `remembered_guns` reads too in place of an age of 0),
   with their refusals (no owner, no name, no place, a negative age), held for the Lull by
   `editor.rs` (`Editor::remembered_stakes`, neither list kept from a briefing that refuses
   either), handed on by `editor_view.rs`'s `put_marks` and drawn by `editor.gd`'s
   `_draw_remembered_stakes`, `remembered_stake_text` and `_draw_memories` (the one drawing
   both kinds of memory share); a click on one taken by `_enemy_gun_under`, whose `whole` offers
   the Stake alone, as for a core's gun, and asks `compose_tamper` at its column; and the check
   `client_check.gd`'s `_check_a_strip`, whose stand-in briefing tells a Stake in sight and one
   out of it; and, from M7's `sense4-own` (decisions-log item 374), a seat's own things out of touch, its units still out
   and the gateway's test switch, each piece drawing what the gateway sent or asking it:
   `view.rs`'s `News`, `LastReport`, `AgeStep`, `TestSwitch` and `news_of`, carried as sent, with
   their refusals (a last report of no age, with no step, with one this build has no name for, or on
   anything but a unit other than a commander, a structure or a Stake; one beside a word of how the
   thing is now (`says_how_it_is_now`), its marks and its line of study among them, or in a Push
   whose test switch is on; time out of zero or less, or on anything but such a unit; either on a
   thing with no owner; `unreported` written false, outside a Push, or in a view whose switch is not
   on; two of the three on one entity; a switch on where the view has none), and the bridge's
   `last_report`, `unreported`, `still_out`, `test_view` and `in_push` keys (`news_into`, the age as
   `clock_text` draws it; `in_push` the page's own footer's word); `vista.gd`'s `_set_news`,
   `_news_words`, `_fill_of`, `_sleeve`, `_outline`, `_untold_outline`, `_tag_cables`, `news_of`,
   `untold_cables`, the untold cable's dashes in `_draw_links`, `REPORT_ASH` (how much ash each step
   the gateway names lays on a thing, never read from an age) and the constants beside it, and
   `beacons()`' `last_report` key; the panel's words in `editor.gd`'s `beacon_heading`;
   `targeting.rs`'s `units_out_of` and `UNITS_OUT_LEAD`, the gateway's sentence of the units still
   out found in the briefing's prose as the round's own is, refused where the briefing counts such
   units and does not say so, held for the Lull by `editor.rs` (`Editor::units_out`), handed on by
   `editor_view.rs` and drawn by `editor.gd`'s `_draw_units_out`; the switch: `rig.rs`'s
   `Purpose::TestView`, `ask_test_view` and `view_told`, which send `set_unreported_view` once for a
   press, only where the last view said there is a switch, and `view_starts_over`, which asks for a
   keyframe after a turn and, with the switch on, at each end of a Push; the bridge's `test_view`
   command, and `lobby.gd`'s Test view button, `_on_test_view_pressed` and `_draw_test_view`, whose
   button follows the last view and never the press, and whose banner comes and goes with the list
   of things it is about; and the checks `client_check.gd`'s `_check_own_out_of_touch`,
   `_check_units_still_out` and `_check_the_test_switch`, whether a thing is in touch, how old its
   report is and which step that is, what the seat was not told and whether a match has the switch
   being the gateway's and the sim's; and, from M7's `sense4-seen` (decisions-log item 376), what a seat remembers of the others,
   each piece drawing what the gateway sent: `view.rs`'s `Remembered`, `RememberedKind`, `LookAge`,
   `remembered_of`, `look_age_of` and `look_of`, which reads an entity's look too, carried as sent, with
   their refusals (a contact with no id, owner, title or place, of a kind that is no unit, Stake or
   structure, or with a look or a subtype its kind never has; a look of a shape this build has no name
   for, or with an edge of zero; an age below zero; no step, or one this build has no name for), the two
   ages never compared; `ViewModel`'s `remembered`, joined over a listing's pages as its entities are,
   with `ViewModel::apply`'s refusal of a look past the map's extent, and `each_contact_once`, which
   refuses a listing that tells one contact twice; `Page::phase` and the bridge's `in_lull` key, by
   which a remembered Stake's handle is said in a Lull alone; the bridge's `remembered`
   rows (`remembered_dictionary`, `look_dictionary`, `marks_into`, and `editor_view.rs`'s
   `look_age_into`, each age as `clock_text` draws it); `vista.gd`'s `_show_remembered`,
   `_same_memory`, `remembered_figure`, `dress_remembered`, `remembered_rows`, `remembered_node`,
   `remembered_at` and `seat_colour`, one figure a contact, in its kind's own shape, under the ash
   `REPORT_ASH` gives the step sent; `_set_hollow`, `_edges` and `_strips`, the edges an unconfirmed
   contact is drawn by, remembered or in sight, with the word over it
   (`_unconfirmed_tag`); `_mark_lines`, the line to each marked unit, structure and Stake, in sight or remembered; `strings.gd`'s `seen_words`, each time as
   sent; the briefing's guns and Stakes in the same look (`targeting.rs`'s `RememberedGun` and
   `RememberedStake` with their `LookAge`; `editor.gd`'s `_remembered_gun`, `_remembered_stake`,
   `_draw_memories`, `_hide_memories_drawn`, which
   hides one the view tells too, by its owner and its place, and `_memory_middle`, where a click on
   one lands, the click still composed from the briefing's lists); and the checks `client_check.gd`'s
   `_check_last_sightings` and `_check_a_marked_building`, what is remembered, how old it is, which
   step that is, when it is struck off and whether it is unconfirmed being the gateway's and the
   sim's; and, from M7's `sense4-news` (decisions-log item 379), how news arrives, each piece drawing or playing what the
   gateway sent: `rig.rs`'s `EventRow::late` and `EventRow::told_at`, a row late because the gateway
   sent it with a seen time or the Stake it was brought to, the two times never compared, and the
   bridge's `late` and `told_at` keys; `homecoming.rs`'s `Homecomings` and `Homecoming`, the rows
   brought to one Stake at one time of telling, as sent (`EventRow::at_ms`, only ever compared for
   being the same), taken as one, once a Push (`once.rs`'s `Once`, by which the ear also hears a row
   once) and only from a Push watched without skipping, its place that of its weightiest row
   (`director.rs`'s `news_rank`, over `RULES`' `events` and `news`); `director.rs`'s `homecomings` and
   `then`, by which news of at least a rank (`RULES`' `homecoming_from`) waits below every sight, and
   the camera goes to the Stake and then the place, and its `rows` and `view`, which take no late row
   and no loss of hit points told by a last report for a sight; `sound.rs`'s `homecomings` and `KNOCK`,
   its `rows` and `view` likewise deaf to both, and `synth.rs`'s `knock` recipe; `narrator.rs`'s rank
   of a homecoming's caption, below every live one; `fade.rs`'s `Fades` and `engine.rs`'s `advance`,
   `draw_fade`, `FadeMaterial` and `FADE_SHADER`, with `upload.rs`'s `release`, a changed chunk's
   cross-fade, moved on by the bridge's `view_fade` and ended by a new match (`match_begun`), and
   `execute_path_b`'s read-back of a surface's layout, made only until it has an answer; the bridge's
   `homecomings` key, handed by `lobby.gd`'s `_on_received` to `vista.gd`'s `news_came_home`;
   `vista.gd`'s `_draw_arrivals`, `_draw_news_ring`, `_draw_share`, `news_rings` and `arriving`, the
   ring from the Stake and the fade of a mark new in a Push or at a new place, one just gone out of
   sight apart, easing on the frame's delta that a still picture ends at once (`settle_markers`);
   `host_link.gd`'s `UNREPORTED_VIEW_ARG` and `host_arguments`, the launch option that starts the host
   with the gateway's test switch, off unless asked; and the check `client_check.gd`'s
   `_check_news_arriving`, what is told late, when it was seen and which Stake it came to being the
   gateway's and the sim's; and, from M7's `sense4-ground` (decisions-log item 382), ground never seen,
   drawn as the gateway sent it: `view.rs`'s `SeenCells` with `of_wire` and `CELL_COLUMNS`, one yes or
   no a cell, whose refusals are of shape (no width, no cell, a row cut short, a byte that is neither 0
   nor 1, or cells on a page that does not complete its view), and `ViewModel::apply`'s refusal of
   cells that are not the map's, before anything of their page is stored; `veil.rs`'s `Veil` and
   `Picture`, how much of each cell is veiled, a match's first cells drawn at once and one that changed
   easing on `fade.rs`'s `Fades`, moved on by the bridge's `view_fade` and ended by a new match
   (`match_begun`), and the picture of it with a border one cell wide; `engine.rs`'s `GROUND_LAYER`,
   the render layer the ground alone is drawn on; the bridge's `view_veil`; `scripts/veil.gd` whole, the
   one decal that takes that layer alone, so nothing but the ground is under it, and the seeded ash
   motes that hang over a cell as thick as it is veiled, drifting on the frame's delta and held where
   they start in a still picture (`keep_still`); `vista.gd`'s `_veil` and `veiled_at`; and the check
   `client_check.gd`'s `_check_the_veil`, which cells are seen being the gateway's and the sim's; and,
   from M7's `sense4-spire` (decisions-log item 391), a Sensor Spire and its pulse, drawn and played as the gateway sent them:
   `view.rs`'s `Entity::pulse_reach` with `pulse_reach_of`, whose refusals are of shape (a reach of
   zero, on anything but a structure, or beside a gun's own), and the bridge's `pulse_reach` key;
   `vista.gd`'s `_set_lamp`, `_lamp` and `_lamp_paint`, the lamp on each tower the view sends that
   reach for, which tells it from a Resonance Spire, under the tower's own ash at a last report and
   its hoop alone on an unconfirmed one; `pulse.rs`'s `Pulses` and `PULSED`, the place of each
   `sensor_spire_pulsed` line as sent, once a Push (`once.rs`'s `Once`) and only from a Push watched
   without skipping, never from a late line; the bridge's `pulses` key, handed by `lobby.gd`'s
   `_on_received` to `vista.gd`'s `spire_pulsed`; `_draw_pulse`, `_pulse_mesh`, `_pulse_reach_at` and
   `pulses`, the column of light at that place and the ring out to the reach the view sent for the
   Spire standing there, no ring where it sent none, one pulse a place, moved on by `_draw_arrivals`
   and ended by a still picture (`settle_markers`); `synth.rs`'s `swell` recipe and its row in
   `sound.rs`'s `EVENT_SOUNDS`; `editor.rs`'s `Route::leg_unseen`, the gateway's word on each leg
   (`gp.api.v1.Leg.fogged`), by which `vista.gd`'s `planned_route` draws a leg over ground the seat has
   not seen in dashes and every other solid; and the checks `client_check.gd`'s `_check_the_pulse` and
   `_check_the_route_lines`, when a Spire pulses, how far and what it finds being the sim's, and who is
   told of it the gateway's; and, from M8's `ears5`, heard gunfire, drawn, said and played as the gateway
   sent it: `heard.rs` whole, a patch read as its 32 bytes with a typed refusal for each thing the schema
   tells a decoder to refuse (a length, no square, a kind, a strength or an age step this build has no name
   for, a `now` outside a Push, an `unreported` with no test switch on, one patch twice, and more rows than
   the rules table's rooms hold), `wash`, each square's look by the freshest patch over it, so an overlap is
   no darker, `said_at`, the one patch whose words the cursor is given, `begun`, which patches begin to be
   heard now, and `middle`, from where that is played and which no drawing and no word names; `view.rs`'s
   `heard`, joined over a listing's pages, `heard_square`, and `decode`, by which a later page of a held
   listing is read by the phase the listing began in; `rig.rs`'s `Answer::view_keyframe`, by which the ear
   forgets the last view at a keyframe alone, and `view_unread` and `view_read`, the lobby's line while the
   map stands still because its last update could not be read; the bridge's `view_heard_now`, a count for
   the watch check's report and nobody else; the bridge's `heard` key and
   `view_heard_at`; `scripts/heard.gd` whole, the two decals on the ground's layer alone, what the seat was
   told as a wash and what it was not as white stripes, and the words beside the cursor; `strings.gd`'s
   `heard_words`; `sound.rs`'s `gunfire` and `THUD`, one a patch as it begins in a Push that is watched, none
   for one last heard over ten seconds before and none in a Push's first view, whose gunfire may be the last
   Push's, and
   `synth.rs`'s `thud` recipe; and the checks `client_check.gd`'s `_check_what_was_heard`,
   `_check_a_live_push_is_heard` and `_check_the_words_follow_the_cursor` and
   `watch_check.gd`'s `_heard_drawn`, which squares, how well and how long ago being the gateway's: the
   client never spreads, narrows, moves or counts a patch.

## Moved from AGENTS.md (pass 2)

The text below was in AGENTS.md until its second slimming pass and is moved here verbatim, except that its links are rewritten to resolve from this file and italic notes, which are not AGENTS.md's, say what each part was and which text governs; AGENTS.md keeps a short form of it. "§N", "rule N", "item N", "above" and "below" in it are AGENTS.md's.

### From AGENTS.md: Dependency rules that CI enforces

*Rule 4 as AGENTS.md held it: its opening, its former summary of the list above (the list governs), and the rule's close.*

4. **The client is thin.** `client-gdext` contains marshalling and nothing else: no rules, no time
   arithmetic, no validation, no gameplay decisions. The editor "runs no validation or time maths of
   its own" — it asks the gateway. GDScript is views and editor UI only. The pieces of this walled
   crate, and of the Godot scripts, that schedule, draw or name without deciding are named, so
   nobody generalises them, in **rule 4's list**, kept verbatim in
   [`docs/agents/client-pieces.md`](client-pieces.md): among them the pacer's clock in
   `pacer.rs`, the connection scheduling in `rig.rs` (its sums named word for word in
   `tests/no_arithmetic.rs`' `SCHEDULING_SUMS`), the lax readers of the player's file, the one
   JSON Patch composed from a click, the transport cap, the settling of an unfinished call, the
   file write, Playtest mode, the director, the sound and the narrator; what a piece draws, it
   draws as the gateway sent it, what it composes from a click is one JSON Patch or one row, and
   its refusals of an answer or of the command line are of their shape, never of a value: a
   value's refusal is the gateway's; the lobby's opponents, with the check `client_check.gd`'s
   `_check_the_opponents`, which doctrine plays and what it does being the host's; every gun's
   danger area and what each rote spares (M3's `gun4`, decisions-log item 307), with the check
   `client_check.gd`'s `_check_a_guns_danger_area`; the Steward's draft drawn as sent
   and opened each Lull, Redraft, Last round's orders and the lobby's switch (M4's `draft2`,
   decisions-log item 316), with the check `client_check.gd`'s `_check_the_stewards_draft`;
   a Stake's study drawn as sent in the beacon panel, its book badge and a Proving House's
   line, and each lock's kind in its tooltip, a locked choice greyed and never hidden, the
   editor composing no pick of one (M5's `study4b`, decisions-log item 329), with the check
   `client_check.gd`'s `_check_a_stakes_study`; tampering drawn as sent, the enemy
   guns a Lull's briefing says the seat remembers, the strip's click, whose visit the gateway
   composes, and the scan's row (M6's `tamp4b`, decisions-log item 346), with the check
   `client_check.gd`'s `_check_tampering`; a seat's own things out of touch drawn at
   their last reports, by the age step the gateway names, its units still out in the gateway's
   sentence, and the gateway's test switch, whose button and banner follow the view and never the
   press (M7's `sense4-own`, decisions-log item 374), with the checks `client_check.gd`'s
   `_check_own_out_of_touch`, `_check_units_still_out` and `_check_the_test_switch`; and, last,
   what a seat remembers of the others, each contact drawn once where it was last seen, by the age
   step the gateway names and with its ages as sent, an unconfirmed one hollow, and a marked
   building's line (M7's `sense4-seen`, decisions-log item 376), with the checks
   `client_check.gd`'s `_check_last_sightings` and `_check_a_marked_building`; and how news
   arrives, drawn and played as the gateway sent it: a homecoming's ring, knock and camera at the
   Stake it was told at, a new mark's fade and changed ground's cross-fade (M7's `sense4-news`,
   decisions-log item 379), with the check `client_check.gd`'s `_check_news_arriving`; and ground
   never seen, veiled as the gateway sent it, no marker under the veil (M7's `sense4-ground`,
   decisions-log item 382), with the check `client_check.gd`'s `_check_the_veil`; and a Sensor
   Spire's lamp and its pulse, a column and a ring on the feed's line, as wide as the reach sent, and
   a route's leg over ground never seen in dashes, by the gateway's word on it (M7's
   `sense4-spire`, decisions-log item 391), with the checks `client_check.gd`'s `_check_the_pulse` and
   `_check_the_route_lines`. The
   client may compose a JSON Patch from a click; a verdict, a
   travel time, a legality answer, a Fix and the patched text (`patch_plan`'s answer) still come
   from the gateway. The gateway's JSON-RPC answers are not canonical `gp.api.v1` JSON — they carry
   a `_status` footer and lower-case enum values (decisions-log item 80) — so every client of them,
   `client-gdext` and the operator alike, strips the footer and translates enum values
   (`pharmakos_proto::scope::from_wire_name`); canonical proto JSON is the playbook file's format,
   not the wire's (decisions-log items 110 and 112).
