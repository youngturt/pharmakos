# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The client's string table: every sentence the lobby and the editor show that the
# gateway did not write.
#
# Spec section 12: "Every user-facing string in v1 lives in one string table; translation
# is roadmap." What the verifier and the gateway say - a diagnostic's sentence, a beacon's
# description, a refusal - arrives already written, from their half of that table, and is
# shown as it came. What is left for the client is its own chrome: button labels, headings,
# and the frames the gateway's words and numbers are put into. Those live here and nowhere
# else, so a script says `Strings.text("save")` rather than "Save".
#
# A frame is filled with String.format, never with arithmetic: a number the gateway sent is
# put in as it came (a travel time is game milliseconds, spelt as such), because converting
# it would be time maths of the editor's own (AGENTS.md section 3 rule 4;
# `crates/client-gdext/tests/no_arithmetic.rs`).
#
# PLACEHOLDER: the string table's file and format, and every wording below — OWNER, at S6.
# With the one English string table (skeleton plan T19, PLACEHOLDERs).

extends RefCounted

const TEXT := {
	# --- The lobby ---------------------------------------------------------------
	"lobby_starting": "Starting the match host...",
	"lobby_connected": "Connected. Waiting for the view...",
	"lobby_failed": "The match host failed: {reason}",
	"lobby_status": "Round {round} - {phase}",
	"lobby_skipping": "(skipping)",
	"lobby_all_ready": "all ready",
	"lobby_speed": "speed {speed}x",
	"lobby_skip": "Skip",
	"lobby_ready": "Ready — end the Lull",
	# Under the button, in a Lull (decisions-log item 143 (4)). Ready ends the Lull once every
	# seat is ready, and with nothing sealed the gateway files the safe playbook.
	"lobby_ready_help": "With nothing sealed, Ready files the safe playbook for you.",
	# With a seal the gateway accepted this round (S3's `fixp`).
	"lobby_ready_sealed": "Your seal for this round stands: Ready keeps it.",
	"ready_failed_refused": "Ready was not taken: the gateway refused it ({detail}). Press Ready again.",
	"ready_failed_lost": "Ready may have been taken (its answer was lost: {detail}); sending it again.",
	"ready_failed_lost_spent": "Ready's answers were lost each time it was sent (the last: {detail}). Press Ready again.",
	"ready_failed_too_large": "Ready was not sent: it was too large to send ({detail} bytes). Press Ready again.",
	"ready_failed_send_failed": "Ready was not sent: the connection refused to send it (error {detail}). Press Ready again.",
	"lobby_ready_asking": "Asking the gateway whether you hold a seal this round...",
	"lobby_ready_not_told": "Not told whether you hold a seal this round: the gateway refused to say ({detail}). Ready still ends your Lull.",
	"lobby_continue": "Continue",
	# The gateway's test switch (M7's sense4-own), and the banner while the view says it is on.
	"lobby_test_view": "Test view",
	"lobby_test_view_hint": "For testing: in a Push, also shows what your machines see before they have told you.",
	"lobby_test_view_banner": "Test view: what your machines see, not yet told",
	"lobby_director": "Director",
	"lobby_volume": "Volume",
	"lobby_mute": "Mute",
	"lobby_follow": "Follow",
	"lobby_whole_map": "Whole map",
	"lobby_speed_button": "{speed}x",
	# The preset New match writes, named through the `preset_<name>` rows below (S3's `prob`).
	"lobby_new_match": "New match: {preset}",
	"lobby_first_round": "First round's setting for the new match",
	"lobby_first_round_preset": "First round: as the preset sets it",
	"lobby_first_round_cold_start": "First round: cold start",
	"lobby_first_round_home_vouched": "First round: home vouched",
	"lobby_first_round_warm_start": "First round: warm start",
	"lobby_resume": "Resume last match",
	"lobby_choose": "Start a new match, or go on with the last one.",
	"lobby_resumed_failed": "The match host would not resume the last match: {reason} Start a new match instead.",
	# The preset the gateway says it hosts (`get_status`), named; a name, never what it does.
	"lobby_preset": "Match: {preset}",
	"lobby_preset_disagrees": "The match host is hosting {served}, not the {asked} match this lobby asked for.",
	"lobby_preset_none": "The match host says it hosts no match.",
	"lobby_status_refused": "(The match host refused the latest status read: {detail})",
	"lobby_status_unreadable": "(The latest status read could not be read: {detail})",
	"lobby_status_too_large": "(The latest status read was too large to send: {detail} bytes)",
	"lobby_status_send_failed": "(The latest status read could not be sent: error {detail})",
	"lobby_status_closed_on": "(The connection closed on the latest status read: code {detail})",
	"lobby_status_timed_out": "(No answer came in time to the latest status read)",
	# One row per preset the schema names (gp.api.v1.Preset), keyed by its wire name.
	"preset_custom": "Custom",
	"preset_probation": "Probation",
	"lobby_forgotten": "The last match has ended, so there is nothing to resume.",
	"lobby_not_remembered": "This match is not remembered, so Resume will not offer it after a restart: {why}",
	"lobby_remembered_note": "This match is remembered. {why}",
	"lobby_not_forgotten": "The ended match could not be forgotten, so Resume may still offer it, and the host will refuse it, since an ended match cannot be continued: start a new match instead. {why}",
	"lobby_remembered_unreadable": "The remembered match could not be read ({path}, error {error}), so Resume is not offered.",
	"lobby_about": "Credits",
	# The recap: the gateway's own prose - the settlement, the shortfall and why a step
	# found nothing are its sentences (S1's plan, task `ui`) - under this heading.
	"lobby_recap": "Recap of round {round}: {prose}",
	# A refused get_recap: the gateway's refusal, code and message, as it came.
	"recap_failed_refused": "The recap was not read: the gateway refused it ({detail}).",
	"recap_failed_unreadable": "The recap was not read: its answer could not be read ({detail}).",
	"recap_failed_too_large": "The recap was not read: its call was too large to send ({detail} bytes).",
	"recap_failed_send_failed": "The recap was not read: the connection refused to send its call (error {detail}).",
	"recap_failed_closed_on": "The recap was not read: the connection closed on it (code {detail}).",
	"recap_failed_timed_out": "The recap was not read: no answer came in time.",
	# Every seat's tally once the match is decided (item 145 (7)), one frame a seat, each number
	# as the gateway counted it.
	"lobby_recap_tallies": "Every seat's tally:",
	"lobby_recap_tally": "{seat}: destroyed {kills}, {shared_kills} of them shared, worth ${value}; lost {losses}.",
	# The Ledger's memos on the recap, each the gateway's text (S3's plan, E5).
	"lobby_recap_memos": "The Ledger's memos to you:",
	# The memos an earlier settlement issued, listed after this settlement's (the watch pass's
	# W5b), and those restored from an older save, which recorded no round.
	"lobby_recap_memos_earlier": "Earlier notes:",
	"lobby_recap_memos_not_kept": "Earlier notes (round not recorded):",
	"lobby_recap_memo": "  {text}",
	# A memo in the event list: the Ledger's speaker word in place of the event's kind.
	"event_ledger": "{clock}  The Ledger  {text}",

	# --- The credits overlay (scripts/credits.gd; decisions-log item 117 (11)) ------
	# The game's licences by area are written here, never read from files at run time.
	"about_back": "Back",
	"about_lockup": "PHARMAKOS: THE SEALED ORDER",
	"about_licences_heading": "Licences",
	"about_licence_game": "The game - its scripts, the client library and gamectl: GPL-3.0-or-later.",
	"about_licence_data": "The rules table (rules/) and the template library (library/): MIT OR Apache-2.0.",
	"about_licence_art": "Art and audio: CC-BY-SA-4.0.",
	"about_notices_file": "The notices of the Rust crates compiled into the client library and gamectl are in THIRD-PARTY-NOTICES.txt beside the game.",
	"about_attribution_heading": "Attributions (CC BY)",
	"about_attribution_none": "None yet: this build ships no third-party art or audio.",
	"about_godot_heading": "Godot Engine",
	"about_godot_intro": "This game runs on the Godot Engine. Its licence, and the notices of the third-party components it contains, follow as the engine reports them.",
	"about_godot_component": "{name}",
	"about_godot_part": "  {copyright} - {license}",
	"about_godot_licence": "--- {name} ---",

	# --- The editor's panel ------------------------------------------------------
	"editor_title": "Orders",
	"new": "New",
	"load": "Load...",
	"save": "Save",
	"save_as": "Save as...",
	"undo": "Undo",
	"submit": "Submit",
	"checks_heading": "Checks",
	"route_heading": "Route",
	"notes_heading": "Notebook",
	"notes_hint": "Your private notebook. Only you see it.",
	"save_notes": "Save notes",
	"drafts_heading": "Drafts",
	"save_draft": "Save draft",
	"draft_label": "Saved from the editor",
	"draft_row": "{label} (round {round})",
	"no_drafts": "No drafts yet.",
	# Your own Steward's draft (M4's `draft2`): the card and the line are the gateway's, as sent.
	"steward_heading": "Your Steward's draft",
	"steward_unread": "Reading your Steward's draft...",
	"steward_drafted": "Drafted by your Steward, playing {doctrine}. Each part says which card wrote it:",
	"steward_switched_off": "Rounds open blank, as set in the lobby; Redraft opens this draft.",
	"steward_part": "Card {card}: {line}",
	"steward_undrafted": "The gateway says {detail}.",
	"steward_refused": "The gateway refused your Steward's draft: {detail}",
	"steward_unreadable": "Your Steward's draft could not be read: {detail}",
	"steward_too_large": "Your Steward's draft was not asked: the call was too large to send ({detail} bytes).",
	"steward_closed_on": "The connection closed on your Steward's draft (code {detail}).",
	"steward_send_failed": "Your Steward's draft was not asked: the connection refused it (error {detail}).",
	"steward_timed_out": "Your Steward's draft was not read: no answer came in time.",
	"steward_not_drawn": "The panel could not draw your Steward's draft (the bridge sent `{detail}`).",
	"own_steward_heading": "Your Steward",
	"own_steward_unread": "Reading your Steward...",
	"own_steward_none": "No Steward advises this seat by a doctrine of its own: {detail}",
	"own_steward_read": "{title}, saved as {doctrine}. Its cards are tried in order; click a card's first word to switch it off or on, and a choice to change it. The next draft follows your changes.",
	"own_steward_refused": "The gateway refused your Steward: {detail}",
	"own_steward_unreadable": "Your Steward could not be read: {detail}",
	"own_steward_too_large": "Your Steward was not asked: the call was too large to send ({detail} bytes).",
	"own_steward_closed_on": "The connection closed on your Steward (code {detail}).",
	"own_steward_send_failed": "Your Steward was not asked: the connection refused it (error {detail}).",
	"own_steward_timed_out": "Your Steward was not read: no answer came in time.",
	"own_steward_not_drawn": "The panel could not draw your Steward (the bridge sent `{detail}`).",
	"doctrine_undo": "Undo Steward change",
	"doctrine_save": "Save Steward",
	"doctrine_save_hint": "Save your Steward to your library, under a name of your own.",
	"doctrine_save_heading": "Save your Steward to your library as:",
	"doctrine_save_name": "Name",
	"doctrine_save_title": "Title, as the lobby will show it",
	"doctrine_save_button": "Save",
	"redraft": "Redraft",
	"redraft_hint": "Open your Steward's draft for this round in place of the text on screen. Undo brings your text back.",
	"last_round": "Last round's orders",
	"last_round_hint": "Open the orders you sealed last round in place of the text on screen. Undo brings your text back.",
	"file_filter": "*.jsonc ; Playbooks",

	# --- The wizard, the rule list and the meter (T19, pull request 2) -------------
	# A value is shown and typed as the raw JSON the gateway wrote (a duration is game
	# milliseconds): unit display is S6's (skeleton-plan-w6-notes.md section A4 item 5).
	"templates_heading": "Start from a template",
	"no_templates": "No templates.",
	"templates_waiting": "Reading the templates...",
	"templates_refused": "The gateway refused the template list: {detail}",
	"templates_unreadable": "The template list could not be read: {detail}",
	# The library files `list_templates` said it refused (S3's `leftout`): one line per reason,
	# the count as the gateway sent it, never a file's name.
	"library_refused_unreadable": "Library files not listed, which the gateway could not read: {count}.",
	"library_refused_too_large": "Library files not listed, each larger than the gateway reads: {count}.",
	"library_refused_not_a_playbook": "Library files not listed, which are not playbooks this game reads: {count}.",
	"library_refused_not_a_rote": "Rote files not listed, which are not rotes this game reads: {count}.",
	"library_refused_rote_named_otherwise": "Rote files not listed, each naming a rote other than its file's name: {count}.",
	"library_refused_rote_id_taken": "Your saved rotes not listed, each named as a rote the game ships: {count}.",
	"library_refused_over_the_count": "Rote files not listed, past the most rotes the list holds: {count}.",
	"library_refused_not_a_doctrine": "Doctrine files not listed, which are not doctrines this game reads: {count}.",
	"library_refused_doctrine_named_otherwise": "Doctrine files not listed, each naming a doctrine other than its file's name: {count}.",
	"library_refused_doctrine_id_taken": "Your saved doctrines not listed, each named as a doctrine the game ships: {count}.",
	"entry_list_none": "Nothing to choose here.",
	"library_refused_unread": "The list of library files the gateway refused could not be read, so it is not shown.",
	"template_button": "{title}",
	"wizard_heading": "Template: {title}",
	"wizard_waiting": "Asking the gateway...",
	"wizard_page_value": "{label}",
	"wizard_mark": "suggested by the built-in operator",
	"wizard_why": "Why: {why}",
	"lobby_opponent": "Opponent",
	"lobby_opens_on_draft": "Open each round on my Steward's draft",
	"lobby_opens_on_draft_hint": "Off: each round opens blank, and your Steward's draft (Redraft) and last round's orders are each one click away.",
	"lobby_opponent_easy": "Easy (built in)",
	"lobby_opponent_open": "Open",
	"lobby_opponent_no_words": "This opponent's cards were not listed.",
	"lobby_opponents_unread": "The shipped opponents could not be listed ({why}): Easy's own plays.",
	"lobby_opponents_exit": "gamectl doctrines exited with code {code}",
	"lobby_opponents_refused": "Some shipped opponents were left out: {files}",
	"lobby_opponents_refused_over_the_count": "Doctrine files not listed, past the most the list holds: {count}.",
	"wizard_why_card": "The advisor's card that offers it: {card}.",
	"wizard_send": "Send this value",
	"wizard_use": "Use this playbook",
	"wizard_close": "Close",
	"rules_heading": "What the playbook says",
	"rules_waiting": "Rendering...",
	# The rule list's chips, drag and connector (S3's `ed3b`). Every value is the gateway's as
	# sent; a refusal is its words.
	"rule_number_heading": "Change {text}:",
	"rule_number_send": "Set this value",
	# The gateway's bounds for the value, as it sent them ("-" where it set none): the field applies
	# none of them, and a value past them goes to the gateway, whose answer is drawn (S3's `fixp`).
	"rule_number_bounds": "The gateway's range here: {min} to {max}{unit}.",
	"rule_number_waiting": "Sending...",
	"rule_conflict": "Never fires while the rule joined above it is true: {sentence}",
	"rule_refused": "The gateway refused that edit: {detail}",
	"rule_chip_read_only_no_shape": "The gateway sent no way to edit this value.",
	# The file's value lies outside its shape, by the gateway's word (`outside`): shown as it is,
	# never clamped (L1). The bounds are said as the gateway wrote them, in the unit the value is
	# typed in (S3's `zerotitle`).
	"rule_number_outside": "The file holds {now}{display_unit}, outside what the gateway takes here ({min} to {max}{unit}). It is shown as it is; the checks say what it costs.",
	# S3's `zerotitle`: the gateway's words for the value now, when it has words of its own (a 0
	# whose shape names what it does), beside the number, which stays.
	"rule_number_titled": "Now {now}{display_unit}: {title}.",
	"rule_number_titled_beside": "{now} {note}",
	"menu_setting_titled": "{value} ({title})",
	"rule_number_zero": "0 here: {title}.",
	"rule_choice_outside": "The file holds {now}, which is not one of the values the gateway offers here. It is shown as it is; the checks say what it costs.",
	# Why the rule list took no edit, by the bridge's reason (`RuleEditRefusal`), never in silence.
	"status_rule_refused_shut": "The rule list takes no edit while planning is closed.",
	"status_rule_refused_no_text": "Open a playbook first.",
	"status_rule_refused_stale": "The rule list is being redrawn for the text on screen; try again when it is.",
	"status_rule_refused_busy": "An edit is on its way; try again when it lands.",
	"status_rule_refused_changed": "The rule list was redrawn since you opened that value; open it again.",
	"status_rule_refused_no_such_chip": "That value is not in the rule list any more.",
	"status_rule_refused_not_this_editor": "That value is not edited that way.",
	"status_rule_refused_no_such_value": "That is not one of the values the gateway offers here.",
	"status_rule_refused_not_json": "The gateway offered a value this client cannot read.",
	"status_rule_refused_unchanged": "That is the value it already has: nothing was sent.",
	"status_rule_refused_no_such_rule": "That rule is not in the rule list any more.",
	"status_rule_refused_onto_itself": "A rule dropped on itself stays where it is.",
	"status_rule_refused_other_list": "A step moves among the route's steps and a rule among the rules, not from one list to the other.",
	"status_rule_refused_not_picking": "No value is being picked on the map.",
	"status_rule_refused_no_target": "That click named nothing on the map to pick; click again, or Escape.",
	"status_rule_refused_rendering_out_of_range": "The rule list cannot be edited until it is drawn again.",
	"status_rule_refused_not_this_kind": "That is not a {detail}. Click one on the map, or Escape.",
	"status_rule_refused_arm_not_here": "That cannot go here: the gateway takes no {detail} at this point. Click something else, or Escape.",
	"status_rule_refused_no_anchor_shape": "The gateway named no way to place that blueprint, so no click is asked for.",
	"status_rule_refused_one_stake_twice": "A cable joins two different Stakes: click another one; Escape stops.",
	"status_rule_refused_route_unread": "The route in this text could not be read, so the visit's step cannot be named; nothing was sent.",
	"status_rule_refused_no_vocabulary": "The words to pick from have not come yet this Lull (or were refused); see the picker's line.",
	"status_rule_refused_not_in_rule": "That condition is not in the rule the picker was opened on.",
	"status_rule_refused_no_such_entry": "That is not in the list the gateway sent any more.",
	"status_rule_refused_locked": "That is locked: its reason is shown beside it.",
	"status_rule_refused_no_detail": "This beacon's detail has not come yet (or was refused); open its menu again.",
	"status_rule_refused_no_pointer": "The gateway sent a setting this client cannot place.",
	"status_rule_refused_no_such_slot": "That condition is not in the rule list any more.",
	"status_rule_refused_group_slot": "That condition is a group: pick one of its items instead.",
	"status_rule_refused_no_pick_op": "The gateway named no way to write there, so nothing was sent.",
	"status_rule_refused_no_clear_offered": "The gateway offers no way to empty that list, so nothing was sent.",
	"status_rule_refused_no_such_card": "That card is not in the rule list any more.",
	"status_rule_refused_at_the_end": "That card is already at that end of its rote.",
	"status_rule_refused_not_a_rote": "That list of cards is not a rote's, so it was not saved to your library.",
	"status_rule_refused_steward_reading": "Your Steward is being read; its cards can be changed once it is drawn again.",
	"status_rule_refused_steward_unread": "Your Steward has not been read yet, so no card of it can be changed.",
	"status_rule_refused_nothing_to_undo": "No change to your Steward is left to undo.",
	"status_rule_refused_card_changed": "The rule list was redrawn since that card's controls were; press again on the card as it is now.",
	"rule_slot": "Condition: {title}",
	# Add and Remove a rule (S3's `fixq-c`, item 8): Add asks the gateway for an empty rule with a
	# fresh id; Remove is one `remove` at the row's pointer, which the verifier then judges.
	"rule_add": "Add a rule",
	"rule_remove": "Remove",
	"rule_card_earlier": "Up",
	"rule_card_later": "Down",
	"rule_card_copy": "Copy",
	"rule_card_remove": "Remove",
	"rule_card_named": "{title}: {edit}",
	"status_rule_adding": "Adding a rule...",
	"status_visit_added": "Added to your route: {detail}.",
	"status_rule_added": "Rule added: pick its condition.",
	"status_rule_refused_unnamed": "The gateway's answer named nothing to write for that entry, so nothing was sent.",
	"rule_chip_read_only_unreadable": "This value does not fit what the gateway says it holds, so it is shown as it came and not edited.",
	"picker_parameter_unknown": "{title}: the gateway sent no way to edit this value",
	"vocabulary_ask_again": "Ask again",
	"menu_setting_unreadable": "{said} ({cause})",
	"menu_setting_not_here": "This value is not changed from this menu.",
	# Part 2 (S3's `ed3b`): the condition picker, the name picks and Visit & change.
	"picker_heading": "Pick a condition",
	"picker_family_locked": "{title} (locked: {locked})",
	"picker_entry": "{title}",
	# The condition groups (S3's `fixq-c`, item 16): `all`, `any`, `not` as the gateway titles them.
	"picker_groups": "Groups of conditions",
	"picker_entry_locked": "{title} (locked: {locked})",
	"picker_parameter": "{title}",
	"picker_parameter_number": "{title}: a number{bounds}, typed in{unit}",
	"picker_parameter_bounds": " from {min} to {max}{unit}",
	"picker_parameter_choice": "{title}: one of {values}",
	"picker_parameter_reference": "{title}: picked ({kind})",
	"picker_use": "Use this condition",
	"vocabulary_waiting": "Reading the words to pick from...",
	"vocabulary_refused": "The gateway refused the words to pick from: {detail}",
	"vocabulary_unreadable": "The words to pick from could not be read: {detail}",
	"name_none": "The playbook names none to pick from.",
	"menu_settings": "Change a setting",
	"menu_setting": "{title}: {value}",
	"menu_setting_value": "{value}",
	# A setting's value the gateway's own list does not name, or a row the bridge could not read:
	# said, never drawn as the value's JSON (S3's `fixq-c`, fix pass 1).
	"menu_setting_unlisted": "a value the gateway does not list",
	"menu_setting_unread": "not shown (see why beside it)",
	"menu_mandate": "Switch mandate",
	"menu_add_target": "Add a build target (then click the ground)",
	"menu_remove_target": "Remove a build target",
	"menu_target_row": "{line}",
	# A beacon's lists (S3's `edlists`): the list's title, each entry, the clear and what an empty
	# list is, every word the gateway's (`get_beacon`'s `lists`).
	"menu_list": "{title}",
	"menu_list_line": "{line}",
	"menu_list_empty": "{empty}",
	"menu_list_clear": "{clear}",
	"menu_queue": "Queue a structure",
	"menu_install_rote": "Install a rote",
	"rote_spares": "Spares your own units at: {grades}",
	"rote_spares_every": "Spares your own units at every grade",
	"rote_spares_none": "May fire on your own units at every grade",
	"menu_vouch": "Vouch for this Stake by hand",
	"menu_commission": "Put this Stake on the roll by hand",
	"menu_strike": "Strike this Stake from the roll by hand",
	"menu_underwrite": "Underwrite this Stake by hand",
	"menu_scan": "Scan this Stake by hand",
	# Under a locked entry in the entry list, the gateway's sentence as it came.
	"menu_entry_locked": "Locked: {locked}",
	"menu_detail_waiting": "Reading this beacon...",
	"menu_detail_refused": "This beacon's detail: {detail}",
	"menu_detail_unreadable": "This beacon's detail could not be read: {detail}",
	"meter_heading": "Your economy",
	# The four numbers as the gateway sent them. Headroom is the gateway's own figure,
	# never supply minus draw: nothing here adds or subtracts anything.
	"meter": "${treasury}   supply {supply} kW   draw {draw} kW   headroom {headroom} kW",
	"meter_waiting": "Not read yet.",
	# The size meter (S3's plan, E9): the verifier's two numbers, as they came. Over budget the
	# panel shows the verifier's own sentence instead of this frame.
	"size_meter": "{units} of {budget} size units",
	"forecast_heading": "Your next settlement",
	# The next BMI is a prediction, and says so (decisions-log item 135 (2) (g)): the BMI at
	# the band held now, ignoring committed spend. Each line is left out when the answer
	# left its figure out, which is not 0.
	"meter_bmi": "Next BMI, at the band you hold now: ${bmi}. A prediction: it ignores the spend your orders have committed, and spending in the Push can move your band.",
	"meter_committed": "Committed by your sealed orders and not yet paid: up to ${committed}.",
	# The register's S1-31: the key-core is netted out of draw, and the meter says so.
	"meter_key_core": "Supply and draw leave out each beacon's own base draw, which its key-core supplies.",

	# --- What the checks said ----------------------------------------------------
	"verdict_none": "Not checked yet.",
	"verdict_quick": "Quick check",
	"verdict_full": "Full check",
	"verdict_submitted": "Checked at submission",
	"verdict_refused": "Load refused",
	"verdict_checking": "Checking...",
	# What follows the verdict, as the bridge's editor names it (`SealLine`): whether the
	# text can be sealed is said only in an open Lull (S1's stage demo, finding J).
	"seal_ready": "Ready to seal.",
	"seal_not_ready": "Cannot be sealed yet.",
	"seal_filed": "Not sealed: the safe playbook was filed for you instead.",
	# A check that will not come, in place of "Checking...", "Estimating...",
	# "Rendering..." and "Reading the map..." (finding K): the gateway refused it, with the
	# gateway's words, or the planning door is shut.
	"unchecked_refused": "Not checked: the gateway refused ({detail}).",
	# The gateway answered, and this client could not read the answer (M4).
	"unchecked_unreadable": "Not shown: this client could not read the gateway's answer ({detail}).",
	# A call too large for the gateway to read is not sent (S3's `fixq-c`, fix pass 1): the
	# connection stays up, and the line says so where the call's answer would have been.
	"unchecked_too_large": "Not checked: the text is {detail} bytes, past the {limit} bytes the gateway reads.",
	"status_call_too_large": "Not sent: that is {detail} bytes, and the gateway reads no message past {limit} bytes. Nothing changed; shorten it and send it again.",
	# The transport refused to send a call (fix pass 2): said at once, never re-sent.
	"unchecked_send_failed": "Not checked: the connection refused to send this check (error {detail}); it is not sent again.",
	"unchecked_timed_out": "Not checked: no answer to this check came in time; it is not sent again.",
	"status_call_send_failed": "Not sent: the connection refused to send that (error {detail}). Nothing changed.",
	"templates_send_failed": "The template list was not sent: the connection refused it (error {detail}).",
	"templates_timed_out": "The template list was not read: no answer came in time.",
	"vocabulary_send_failed": "The words to pick from were not sent: the connection refused them (error {detail}).",
	"vocabulary_timed_out": "The words to pick from were not read: no answer came in time.",
	"menu_detail_send_failed": "This beacon's detail was not sent: the connection refused it (error {detail}).",
	"menu_detail_timed_out": "This beacon's detail was not read: no answer came in time.",
	"templates_too_large": "The template list was not asked: the call was too large to send ({detail} bytes).",
	"vocabulary_too_large": "The words to pick from were not asked: the call was too large to send ({detail} bytes).",
	"menu_detail_too_large": "This beacon's detail was not asked: the call was too large to send ({detail} bytes).",
	# A close on the message itself (fix pass 3): which connection, the code, the call, and
	# whether the connection is open again.
	"lobby_closed_on_message": "The {connection} connection closed on one message (code {code}: too big for one side to read, or unreadable); the {call} call it carried is settled as refused, and the connection {state}.",
	"connection_admin": "lobby's",
	"connection_seat": "seat's",
	"link_open": "is open again",
	"link_reopening": "is opening again",
	"call_word_none": "no",
	"call_word_status": "status",
	"call_word_view": "map view",
	"call_word_feed": "event feed",
	"call_word_advance": "advance",
	"call_word_clock": "clock report",
	"call_word_end_lull": "end-of-Lull",
	"call_word_end_recap": "end-of-recap",
	"call_word_ready": "Ready",
	"call_word_plan": "editor",
	"call_word_meter": "meter",
	"call_word_recap": "recap",
	"call_word_test_view": "test switch",
	# A connection closed on a call itself (close code 1009 and its kin): that call
	# is not sent again, and the line says so.
	"unchecked_closed_on": "Not checked: the connection closed on this check (code {detail}: too big for one side to read, or unreadable); it is not sent again until the text changes or the next phase.",
	"status_call_answer_too_large": "The gateway's answer to this is too large for this client to read (code {detail}), so nothing changed; shorten the file. It is not sent again until the text changes or the next phase.",
	"status_call_timed_out": "No answer to that came in time, so nothing changed here; the connection is opened again.",
	"status_call_unreadable": "The gateway's answer to that could not be read ({detail}); nothing changed, and it is not sent again.",
	"status_call_closed_on": "The connection closed on that (code {detail}: too big for one side to read, or unreadable), and nothing changed; it is not sent again until the text changes or the next phase.",
	"templates_closed_on": "The connection closed on the template list (code {detail}).",
	"vocabulary_closed_on": "The connection closed on the words to pick from (code {detail}).",
	"menu_detail_closed_on": "The connection closed on this beacon's detail (code {detail}).",
	"unchecked_ready": "Not checked: after Ready this client sends no planning call for the rest of this Lull.",
	"unchecked_push": "Not checked: planning is closed during the Push.",
	"unchecked_recap": "Not checked: planning is closed during the recap.",
	"unchecked_ended": "Not checked: the match has ended.",
	"no_rows": "Nothing to fix.",
	# E0601's checkbox: the option is the player's choice, and the verifier's next report
	# says what it costs (E0601 becomes W0603).
	"dormant_option": "Allow dormant beacons: let this route draw more power than you supply, so some beacons go dark.",
	"severity_error": "Error",
	"severity_warning": "Warning",
	"severity_info": "Note",
	"row_where": "{code} at {pointer}",
	"fix": "Fix: {title}",

	# A count the bridge sent as its refusal, one past what `int` holds (S3's `fixp`): `what` it
	# is, and the digits it held.
	"value_ring": "A beacon's sphere radius",
	"value_arc": "A Sentry's arc reach",
	"value_reach": "A gun's reach",
	"value_blast": "A shell's blast",
	"value_pulse_reach": "A Sensor Spire's pulse's reach",
	"value_look": "A look's size",
	"value_limit": "The gateway's message cap",
	"value_unreadable": "{what} could not be read: the bridge sent {held}, past what this client's numbers hold.",
	"value_changes": "The editor's change count",
	"value_undo_depth": "How many edits Undo can take back",
	"value_meter_answers": "The meter's answer count",
	"value_recap_answers": "The recap's answer count",
	"value_pending": "The view's waiting chunks",
	"value_step": "The step number",
	"value_fix": "This fix's number",
	"value_index": "A position in the rule list",
	"value_panics": "The bridge's caught-panic count",

	# --- The status line: keys the bridge's editor names ---------------------------
	"status_": "",
	"status_load_not_text": "That file is not text, so it cannot be a playbook.",
	"status_load_refused": "Load refused: {detail}. Nothing was opened and nothing in the file was changed.",
	"status_load_refused_by_gateway": "The gateway would not check that file: {detail}",
	"status_loaded": "Opened.",
	"status_undone": "Undone.",
	"status_no_playbook": "Open a playbook first.",
	"status_gateway_refused": "The gateway refused: {detail}",
	"status_submitting": "Submitting...",
	"status_submitted": "Submitted. This is now your sealed order.",
	"status_fixing": "Fixing...",
	"status_fixed": "Fix applied.",
	"status_submit_refused": "Not submitted: the check found errors.",
	"status_notes_saved": "Notebook saved ({detail} characters).",
	"status_draft_saved": "Draft saved.",
	"status_saving_rote": "Saving the rote to your library as {detail}...",
	"status_rote_saved": "Saved to your library as {detail}. Install a rote now lists it.",
	"status_doctrine_patching": "Changing your Steward...",
	"status_doctrine_patched": "Your Steward, {detail}, is changed. The next draft follows it.",
	"status_doctrine_undoing": "Undoing your Steward's last change...",
	"status_doctrine_undone": "Your Steward's last change is undone.",
	"status_doctrine_moved": "Your Steward changed since that edit was made, so it was not applied; reading it again. The gateway says {detail}.",
	"status_doctrine_maybe_patched_shut": "The link closed while changing your Steward, so the change may have been made; the next Lull shows what it holds.",
	"status_doctrine_maybe_patched": "The link closed while changing your Steward, so the change may have been made; reading your Steward again.",
	"status_saving_doctrine": "Saving your Steward to your library as {detail}...",
	"status_doctrine_saved": "Saved your Steward to your library as {detail}.",
	"status_doctrine_maybe_saved": "The link closed while saving your Steward as {detail}, so it may be saved; reading your library again.",
	"rule_rote_save": "Save this rote to your library",
	"rote_name_title": "Save the rote to your library as:",
	"rote_name_save": "Save",
	"status_carried": "Last round's orders are loaded again and checked against the new map ({detail}).",
	"status_steward_opened": "Your Steward's draft is open, playing {detail}, and checked against the new map. Its lines are below.",
	"status_steward_asking": "Reading your Steward's draft...",
	"status_steward_undrafted": "The gateway says {detail}.",
	"status_no_last_round": "No orders were carried into this round.",
	"status_opened_blank": "The round opens blank, as set in the lobby.",
	"status_saved_file": "Saved to {detail}.",
	# A save that was not done, or was done with a note: {why} is one of the write_* rows below.
	"status_save_not_done": "Not saved: {why}",
	"status_saved_with_note": "Saved to {path}. {why}",
	# A write by an atomic replace (crates/client-gdext/src/write.rs, fix pass 5): each failure says
	# what is on disk; the operating system's words are in {error}.
	"write_no_name": "{path} names no file, so nothing was written.",
	"write_reserved_name": "{path} is a name this system keeps for a device, so nothing was written. Choose another name.",
	"write_bad_ending": "{path} ends in a dot or a space, which this system drops from a name, so nothing was written. Choose another name.",
	"write_illegal_character": "{path} holds a character this system cannot hold in a file name (one of < > : \" | ? * or a control character), so nothing was written. Choose another name.",
	"write_is_folder": "{path} is a folder, so nothing was written. Choose a file name.",
	"write_missing_folder": "the folder {path} does not exist, so nothing was written.",
	"write_read_only": "{path} is read-only, so it is as it was.",
	"write_inspect": "{path} could not be looked at ({error}), so nothing was written.",
	"write_stale_temp": "{path}, left by a write that stopped, could not be removed ({error}), so nothing was written. Remove it, then try again.",
	"write_before_rename": "the {step} step failed ({error}), so {path} is as it was.",
	"write_rename": "the new file could not replace {path} ({error}), so it is as it was.",
	"write_sync_folder": "{path} is written, but its folder could not be synced ({error}): a crash now could still lose the save.",
	"write_remove": "{path} could not be removed ({error}), so it is as it was.",
	"write_leftover": "{leftover} could not be removed and is still there.",
	"write_stale": "A temporary file from a write that stopped, {stale}, was removed first.",
	"status_open_failed": "Could not read {path}.",
	"status_new_opened": "A new playbook is in the editor; the checks say what it still needs. Undo takes it back.",
	"status_picking": "Click the map for the new value; Escape stops.",
	"lobby_zero_refused": "The Lull ran out, and the gateway refused to be told so: {detail}",
	"lobby_zero_unreadable": "The Lull ran out, and the gateway's answer to being told so could not be read ({detail}); asking it again.",
	"lobby_zero_too_large": "The Lull ran out, and telling the gateway so was too large to send ({detail} bytes).",
	"lobby_zero_send_failed": "The Lull ran out, and the connection refused to send that (error {detail}).",
	"lobby_zero_closed_on": "The Lull ran out, and the connection closed on telling the gateway so (code {detail}).",
	"lobby_zero_timed_out": "The Lull ran out, and no answer came in time to telling the gateway so.",
	"lobby_view_held": "The map's last answer was too big for this client to read, so the map will not refresh until the next phase.",
	"lobby_view_unread": "The map's last update could not be read, so the map stands still. Asking for it again.",
	"link_gave_up": "The {link} connection was given up after {attempts} attempts in a row, none of which stayed up; the last close was code {code}.",
	# The same, when the last close carried no code: the connection was lost, not closed.
	"link_gave_up_lost": "The {link} connection was given up after {attempts} attempts in a row, none of which stayed up; the last time, the connection was lost with no close.",
	# What the match host wrote last on its standard error, added to a give-up once the host
	# process has exited: its own words for why it stopped (a save it could not write), or
	# whatever it said last before it was ended.
	"link_host_exited": "The match host has exited; the last thing it wrote was: {words}",
	"link_host_exited_silent": "The match host has exited without writing why.",
	# The last call the gateway refused, as the bridge's rig said it (`last_error`).
	"lobby_last_refusal": "The last call the gateway refused: {error}",
	"status_call_maybe_taken": "The answer to that was lost ({detail}), so it may have been taken; reading it again from the gateway.",
	"status_lost_notes_read": "Read again from the gateway after a lost answer: the notebook below is what it keeps.",
	"status_lost_drafts_read": "Read again from the gateway after a lost answer: the drafts listed are what it keeps.",
	"status_lost_rotes_read": "Read again from the gateway after a lost answer: Install a rote lists the rotes your library holds.",
	"status_lost_steward_read": "Read again from the gateway after a lost answer: your Steward is drawn as the gateway holds it.",
	"status_lost_doctrines_read": "Read again from the gateway after a lost answer: if your Steward is not in your library under that name, save it again.",
	"status_rote_maybe_saved": "The link closed while saving the rote as {detail}, so it may be saved; reading your library again.",
	"status_lost_submit_read": "Read again from the gateway after a lost answer: the Ready line says whether this round's seal was taken.",
	"status_anchoring": "Click the ground where the target goes; Escape stops.",
	# A wall's box from two clicks (S3's `fixq-c`, item 4); the box itself is the gateway's.
	"status_wall_first": "Click the ground at one corner of the wall; Escape stops.",
	"status_wall_second": "Now click the ground at the opposite corner; Escape stops.",
	"status_cable_first": "Click the Stake at one end of the cable; Escape stops.",
	"status_cable_second": "Now click the Stake at its other end; Escape stops.",
	"status_wall_composing": "Asking the gateway for the wall's box...",
	"status_target_composing": "Asking the gateway for the ground under that click...",
	"status_recycle_composing": "Asking the gateway which beacon that structure answers to...",
	"status_turn_composing": "Asking the gateway which beacon that Sentry answers to...",
	"status_strip_composing": "Asking the gateway for the visit that strips it...",
	"status_visit_changing": "Adding the visit...",
	"status_rule_editing": "Editing...",
	"status_wizard_used": "The template's playbook is in the editor. Undo takes it back.",
	"status_wizard_refused": "The gateway refused that value: {detail}",
	"status_dormant_allowing": "Allowing dormant beacons...",
	"status_dormant_allowed": "Dormant beacons allowed.",
	"status_dormant_disallowing": "No longer allowing dormant beacons...",
	"status_dormant_disallowed": "Dormant beacons no longer allowed.",
	# A click on the box the bridge could not take, on the status line and beside the box (S3's
	# `fixp`): never dropped without a word.
	"status_dormant_refused_stale": "Not changed: the checks of the text on screen are on their way. Click the box again when they come.",
	"status_dormant_refused_busy": "Not changed: an edit is on its way. Click the box again when it lands.",
	"status_dormant_refused_nothing_to_change": "Not changed: the checks name no dormant-beacon option to set, and the text sets none to clear.",
	# An ask the editor did not send, because the planning door is shut (finding K).
	"status_closed_ready": "You pressed Ready: this client sends no planning call for the rest of this Lull.",
	# Neither promises a next Lull: the last Push and the final recap have none (item 143 (3)).
	"status_closed_push": "Planning is closed during the Push. If another round follows, its Lull opens it again.",
	"status_closed_recap": "Planning is closed during the recap. If another round follows, its Lull opens it again.",
	"status_closed_ended": "The match has ended: there is nothing left to plan.",
	# The gateway's own line from this seat's feed, as it came, and what it means for the
	# text on screen (finding J).
	"status_safe_filed": "{detail} The orders on screen were not sealed.",

	# --- The route -------------------------------------------------------------
	# Travel is the gateway's rendered figure (`estimate_route`'s `travel_text`, the register's
	# S3-18; decisions-log items 57 and 61), as it came, a fogged leg already labelled a bound.
	# A figure it sent no text for is the raw game milliseconds it did send, and says so.
	"leg_text": "{text}",
	"route_whole_text": "Travel, as estimated: {text}",
	"leg": "{ms} ms (raw)",
	"route_whole": "Travel, as estimated: {ms} ms (the gateway sent no rendered figure)",
	"route_none": "No route: your seat knows of no way there.",
	# The gateway's sentence when a waypoint resolves to nothing (a `covering` that covers
	# nothing), shown as it came: its answer about the route, not a refused call.
	"route_found_nothing": "No route: {why}",
	"route_empty": "No step moves the commander yet.",
	"route_waiting": "Estimating...",

	# --- Targeting: the Lull's sentence and the chips (S1's plan, task `ui`) -----
	# "This round" is the gateway's own sentence, shown as it came under this heading; with
	# no sentence the heading is hidden, never replaced by a claim of the client's own.
	"this_round_heading": "This round",
	# The gateway's sentence of the seat's units still out, shown as it came under this heading.
	"units_out_heading": "Still out",
	"chips_heading": "What the map reads now",
	"chips_waiting": "Reading the map...",
	"chips_none": "No step names a vent or a seam.",
	# One chip per vent or seam the playbook names or describes. Every number is the
	# gateway's, as it came; a travel time is game milliseconds (strings.gd's `leg`).
	"chip_now": "Step {step}: now {feature}, {travel}",
	"chip_now_unreachable": "Step {step}: now {feature}, and your seat knows of no way to it from where it is read",
	"attack_heading": "Attack targets",
	# The Build targets the text writes (S3's `fixp`): each blueprint as the file writes it.
	"build_heading": "Build targets",
	"build_none": "No Build target in the text.",
	"build_mark": "step {step}: {blueprint}",
	"build_voxel": "Step {step}: {blueprint} at ({x}, {y}, {z})",
	"build_on": "Step {step}: {blueprint} on {feature}",
	"build_cable": "Step {step}: {blueprint} from {from} to {to}",
	"build_on_unlisted": "Step {step}: {blueprint} on {feature}, which the map does not list this Lull, so it is not marked",
	"build_unknown": "Step {step}: {blueprint} at a place this panel cannot read, so it is not marked; the checks say what is wrong",
	"attack_none": "No Attack beacon in the text.",
	"attack_mark": "Attack (step {step})",
	"attack_voxel": "Step {step}: attacks the ground at ({x}, {y}, {z})",
	"attack_beacon": "Step {step}: attacks {id}, marked on the map while it is in sight",
	"attack_selector": "Step {step}: attacks the enemy beacon its selector picks when the attack runs",
	"attack_enemy_commander": "Step {step}: hunts an enemy commander your side has seen recently, chosen when the force launches; it waits until there is one",
	"attack_unknown": "Step {step}: an attack target this panel cannot read; the checks say what is wrong",
	"chip_next": "; next {feature}, {travel}",
	"chip_how_description_covering": " - nearest by travel from the commander, read when the step starts",
	"chip_how_description_on": " - nearest by travel from its beacon, read when the step starts",
	"chip_how_description_other": " - nearest by travel, read when the step starts",
	"chip_how_name_covering": " - named, read when the step starts",
	"chip_how_name_on": " - named, read when the step starts",
	"chip_how_name_other": " - named, read when the step starts",
	"chip_how_covered_on": " - the feature its beacon was placed to cover, bound when it deploys",
	"chip_nothing": "Step {step}: reads nothing now ({failure}; {matched} matched)",
	"feature_vent": "Heat vent ({x}, {y})",
	"feature_seam": "Scrap seam ({x}, {y})",
	"feature_": "{id}",

	# --- The map's menu --------------------------------------------------------
	"beacon_heading": "Beacon {id}",
	"beacon_holdfast": "{heading} - {grade}",
	"beacon_holdfast_pressed": "{said} (pressed {pressed})",
	"beacon_holdfast_entered": "{said}; entered: may be vouched",
	"beacon_holdfast_not_entered": "{said}; not yet entered",
	"beacon_holdfast_guarantor": "{said}; a guarantor: its pledge holds the entered Stakes in its holding at Vouched",
	"beacon_holdfast_ward": "{said}; a ward, vouched through {guarantors}",
	# Tampering as the view sent it (M6's tamp4a; docs/design/terms.md for the words).
	"beacon_in_doubt": "{said}; in doubt until your commander scans it",
	"beacon_stripped": "{said}; its gun is stripped",
	"structure_stripped": "{title} (stripped)",
	# The seat's news of a thing as the view sent it (M7's sense4-own), each time as sent.
	"report_unit": "last report {age} ago",
	"report_stake": "{name}: no word for {age}",
	"report_untold": "unreported",
	"report_still_out": "not yet reported",
	"report_step_unnamed": "The age step {step} has no drawing.",
	"beacon_last_report": "{said}; no word for {age}",
	"mark_doubt": "?",
	"mark_stripped": "!",
	"mark_unconfirmed": "unconfirmed",
	# A contact the seat remembers and does not see (M7's sense4-seen), each time as sent.
	"seen_push": "{name}, seen {seen} ago",
	"seen_push_told": "{name}, seen {seen} ago, told {told} ago",
	"seen_lull": "{name}, last seen {seen} ago",
	"seen_lull_told": "{name}, last seen {seen} ago, told {told} ago",
	"remembered_stake": "Stake {name}",
	"remembered_stake_unnamed": "Stake",
	# Gunfire the seat heard and cannot see (M8's ears5): how well, by the wire's word for it, and how
	# long ago, by the wire's step. "now" is the last ten seconds (`sensing.gunfire_silence_ms`).
	"heard_gunfire": "Gunfire, {strength}, unconfirmed.",
	"heard_untold": "Unreported: gunfire, {strength}, unconfirmed.",
	"heard_now": "Heard in the last ten seconds.",
	"heard_fresh": "Heard less than a minute ago.",
	"heard_a_minute": "Heard a minute ago or more.",
	"heard_three_minutes": "Heard three minutes ago or more.",
	"heard_older": "Heard well over three minutes ago.",
	"hand_work": "{title}: {left}",
	"holdfast_grade_unkeyed": "Unkeyed",
	"holdfast_grade_vouched": "Vouched",
	"holdfast_grade_commissioned": "Commissioned",
	"holdfast_unnamed": "The holdfast grade {grade} has no drawing.",
	# A Stake's study as the view sent it (M5's study4), each witness on its own line.
	"study_run": "Time online: {run}",
	"study_no_run": "Time online: none yet",
	"study_log_online": "The log: online, entering proof",
	"study_log_offline": "The log: offline, entering nothing",
	"study_network_witnessed": "The network: witnessed",
	"study_network_unwitnessed": "The network: not witnessed",
	"study_countersigned": "The countersign: given this Push",
	"study_not_countersigned": "The countersign: not given this Push",
	"study_book_not_yet": "The Ledger's book: no clean book due",
	"study_book_due": "The Ledger's book: a clean book due at the settlement",
	"study_book_marked": "The Ledger's book: a mark against it",
	"study_push_only": "The countersign, the Ledger's book and the challenges are told in a Push.",
	"study_challenges": "Challenges passed this Push: {count}",
	"study_bench": "{line} bench: {kept} kept, {loose} loose",
	"study_no_bench": "No bench here yet",
	"study_line_judgement": "Judgement",
	"study_line_kin": "Kin",
	"study_unnamed": "The study word {word} has no words here.",
	"structure_line": "{title}, {line} line",
	"book_unnamed": "The Ledger's book {book} has no drawing.",
	# Which lock holds a word or a value (M5's study2), beside the gateway's reason.
	"lock_stage": "Lock: a later stage",
	"lock_not_here": "Lock: not in this place",
	"lock_licence": "Lock: a licence",
	"lock_alg": "Lock: an alg",
	"choice_locked": "{title} (locked)",
	"structure_heading": "Your structure at ({x}, {y})",
	"enemy_gun_heading": "An enemy gun at ({x}, {y})",
	# An enemy gun, by the machine the briefing names.
	"machine_sentry": "Sentry",
	"machine_autocannon": "Autocannon",
	"machine_mortar": "Mortar",
	"machine_core": "Core gun",
	"menu_visit": "Visit & change",
	"menu_priority_low": "Set priority low",
	"menu_priority_normal": "Set priority normal",
	"menu_priority_high": "Set priority high",
	"menu_go": "Go here",
	"menu_recycle": "Recycle",
	"menu_recycle_structure": "Recycle this structure",
	"menu_strip_machine": "Strip this gun by hand",
	"menu_strip_its_stake": "Strip its whole Stake by hand",
	"menu_strip_this_stake": "Strip this Stake by hand",
	"menu_turn_north": "Turn it to face north",
	"menu_turn_east": "Turn it to face east",
	"menu_turn_south": "Turn it to face south",
	"menu_turn_west": "Turn it to face west",
	"menu_place": "Place beacon",
	# A click on a vent offers both: its name, and the description (docs/design/targeting.md).
	# Alt held puts the description first.
	"menu_cover": "Place beacon covering this vent",
	"menu_cover_nearest": "Place beacon covering the nearest vent you can cover",
	"menu_target": "Target (a selector picks when the step starts):",
	"selector_this": "this beacon",
	"selector_nearest": "the nearest own beacon",
	"selector_weakest": "the weakest own beacon",
	"selector_safest": "the safest own beacon",
	"selector_most_threatened": "the most threatened own beacon",

	# --- The placement ghost ---------------------------------------------------
	"ghost_waiting": "Checking this spot...",
	"ghost_legal": "A beacon can go here.",
	"ghost_illegal": "Not here: {sentence}",
	"ghost_unknown": "Not known yet: the check left some findings out. {sentence}",
	"ghost_unnamed": "The placement's verdict ({state}) has no drawing.",

	# --- Playtest mode (S3's `prob`, part 2; scripts/playtest.gd) ------------------
	"playtest_toggle": "Playtest mode",
	# Shown while it is on: what it records, and that nothing leaves the machine.
	"playtest_on": "Playtest mode is on. This client keeps, in memory only: the counts and times of each Push and Lull (focused and unfocused, used, skipped), speed changes, camera moves, the verifier's error codes shown, the gateway's refusal codes, and a log of event names. With Export it adds your survey answers, the last one in your own words, exactly as you write them. It keeps no playbook, draft, notebook, path or name. Nothing leaves this computer: Export playtest bundle writes one file where you choose, for you to send by hand.",
	"playtest_counts": "Recorded so far: {pushes} Push(es), {skipped} of them skipped, {lulls} Lull(s).",
	"playtest_dropped": "Some of it did not fit and was counted instead; the bundle's manifest says what.",
	"playtest_survey_heading": "Playtest survey",
	"playtest_q_another": "Play another round?",
	"playtest_q_understood": "Did you understand why your playbook did what it did?",
	"playtest_q_wanted": "What did you most want to change during a Push?",
	"playtest_wanted_note": "Your words go into the bundle exactly as you write them. Read the four files before you send them.",
	"playtest_answer_unanswered": "(no answer)",
	"playtest_answer_yes": "Yes",
	"playtest_answer_no": "No",
	"playtest_answer_partly": "Partly",
	"playtest_wanted_count": "{count} of {limit} characters.",
	"playtest_export_survey_too_long": "The playtest bundle was not written: your answer is longer than {limit} characters. Shorten it and export again.",
	"playtest_export_unknown_answer": "The playtest bundle was not written: an answer is not one the survey offers.",
	"playtest_export": "Export playtest bundle",
	"playtest_exported": "Playtest bundle written to {path} ({bytes} bytes). Read it, then send it by hand.",
	"playtest_exported_note": "Playtest bundle written to {path}. {why}",
	"playtest_export_not_done": "The playtest bundle was not written: {why}",
	"playtest_export_off": "Playtest mode is off, so there is nothing to export.",
	"playtest_export_too_large": "The playtest bundle would be too large to write.",
	"playtest_export_failed": "The export stopped with an error; the log says why.",
}


## The sentence `key` names, with `args` put into its frame. An unknown key comes back as
## itself, so a missing row shows rather than hides.
## The gateway's message cap in bytes, as the bridge passes it through (`watch_transport_limits`),
## for the words that name it (`{limit}`): set once the bridge is up. Empty before.
static var message_limit := ""


## The words for a write's or a removal's answer from the bridge (`file_write`, `file_remove`): on a
## failure its `write_<failure>` row, and its leftover; on a write, a stale temporary file of ours
## removed first; "" when there is nothing to say.
static func write_words(answer: Dictionary) -> String:
	# A failure with the file in place (the folder's sync) is said as well as one without.
	if answer.has("failure"):
		var said := text("write_" + String(answer.get("failure", "")), answer)
		if answer.has("leftover"):
			said += " " + text("write_leftover", answer)
		return said
	if answer.has("stale"):
		return text("write_stale", answer)
	return ""


## The words over a contact the seat remembers, `named`: how long ago it was `seen` and, where the
## row holds both ages, how long ago the seat was `told`, each time as sent.
static func seen_words(named: String, row: Dictionary, in_push: bool) -> String:
	var key := "seen_push" if in_push else "seen_lull"
	if row.has("told"):
		key += "_told"
	return text(key, {"name": named, "seen": row["seen"], "told": row.get("told", "")})


## What was heard, in words, `row` as the bridge hands it over (M8's ears5): how well and always
## unconfirmed, then how long ago; or, `untold`, what one of the seat's machines has not reported.
static func heard_words(row: Dictionary, untold: bool) -> String:
	var first := text("heard_untold" if untold else "heard_" + String(row["kind"]), {"strength": row["strength"]})
	return "%s\n%s" % [first, text("heard_now" if row["now"] else "heard_" + String(row["step"]))]


## A locked word's or value's tooltip (M5's study4b): the gateway's reason, and on its own line
## which lock holds it (`gp.api.v1.Lock`, as sent), so the kinds are told apart without reading
## the sentence. The reason alone where no lock is named.
static func locked_tooltip(reason: String, lock: String) -> String:
	if lock == "":
		return reason
	return "%s\n%s" % [reason, text("lock_" + lock)]


## A Stake's study as the panel draws it (M5's study4), one line a fact, each as the view sent
## it: the run, the log, the network, and in a Push the countersign, the Ledger's book and the
## challenges passed; then each bench's kept and loose proof. Nothing here is worked out: the
## words are this table's for the names sent.
static func study_lines(study: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray()
	if study.has("run"):
		lines.append(text("study_run", {"run": study["run"]}))
	else:
		lines.append(text("study_no_run"))
	match String(study["standing"]):
		"witnessed":
			lines.append(text("study_log_online"))
			lines.append(text("study_network_witnessed"))
		"online":
			lines.append(text("study_log_online"))
			lines.append(text("study_network_unwitnessed"))
		"offline":
			lines.append(text("study_log_offline"))
			lines.append(text("study_network_unwitnessed"))
		var other:
			lines.append(text("study_unnamed", {"word": other}))
	# The bridge sends the countersign, the book and the challenges together or not at all, and
	# every key read here: each is indexed, so a dictionary missing one is an error, never a
	# default drawn as if sent.
	if study.has("book"):
		lines.append(text("study_countersigned" if study["countersigned"] == true else "study_not_countersigned"))
		var book := "study_book_" + String(study["book"])
		lines.append(text(book) if TEXT.has(book) else text("study_unnamed", {"word": study["book"]}))
		lines.append(text("study_challenges", {"count": study["challenges_passed"]}))
	else:
		lines.append(text("study_push_only"))
	var proof: Array = study["proof"]
	if proof.is_empty():
		lines.append(text("study_no_bench"))
	for bench in proof:
		var line := "study_line_" + String(bench["line"])
		lines.append(text("study_bench", {"line": text(line) if TEXT.has(line) else String(bench["line"]), "kept": bench["kept"], "loose": bench["loose"]}))
	return lines


static func text(key: String, args: Dictionary = {}) -> String:
	if not TEXT.has(key):
		return key
	var filled := args
	if not filled.has("limit") and String(TEXT[key]).contains("{limit}"):
		filled = args.duplicate()
		filled["limit"] = message_limit
	return String(TEXT[key]).format(filled)
