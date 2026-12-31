# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The lobby and the watch rig: host a match, watch it, and nothing else a human could use
# to steer it once the Push begins.
#
# The lobby starts the match host (`scripts/host_link.gd`: `gamectl host` as a child
# process, two WebSocket connections), and the watch rig is what spec section 3 names for
# a Push: one camera rig with free-look and a follow-commander toggle, the live event list
# from `get_segment_feed`, 1x, 2x and 4x, and the instant skip to segment end. There is NO
# pause control (decisions-log item 108 (3)): the pacer keeps playing from elapsed time
# whether or not the window has focus.
#
# The Lull ends when every seat is ready or its timer runs out - the bridge's watch rig
# decides that from the host clock's answer and calls `end_lull` itself. Round 1's Lull is
# timed by the rules table's `first_lull_ms` and every later one by `lull_ms`, and the status
# line shows no countdown while the admin footer says the phase has none (`_status.untimed`;
# the bridge's `timer` is then empty; decisions-log item 135). Ready is this seat's
# `set_ready`, and its label and the line under it, shown in a Lull, say what it does: with
# nothing sealed the gateway files the safe playbook (decisions-log item 143 (4)), and with a
# seal the gateway accepted this round Ready keeps it (`ready_line`, S3's `fixp`; the gateway's own
# word on the seal, `get_status`'s, since S3's `fixq-c`). Continue
# leaves the recap.
#
# THE RECAP (S1's plan, task `ui`): in a recap and once the match has ended, the column
# shows `get_recap`'s prose as the gateway wrote it - the settlement's line, the shortfall's
# and why a step found nothing ("3 matched, and your seat knew of no way to any") are its
# sentences; a refused read shows the gateway's refusal as it came (a lost segment_ended, item
# 135 (1)). Whether it is shown is a branch on the bridge's phase string, for display, as the
# speed label's is. Every button is a request to the bridge;
# nothing here computes a time, a price or a rule, and nothing here can show more of the
# map than the gateway sent (AGENTS.md section 3 rule 4).
#
# The playbook editor (`scripts/editor.gd`, T19) sits beside the watch rig: its panel on the
# right, its route and ghost on the map. It shares the seat connection, and the bridge fits
# its calls into the seat's rate budget beside the vista's polls.
#
# NEW MATCH OR RESUME (T19 pull request 2; decisions-log items 111 (C9), 112 (6) and 113
# (11)). Nothing starts until the player chooses:
#   * New match names the match through host_link.gd's one helper, `local-<unix
#     seconds>-<pid>`, so it cannot collide with an older match whose save is still in the
#     private match cache, and writes the eight-field config line (its eighth the first
#     round's setting the chooser beside it holds, `-` for the preset's own);
#   * Resume last match, shown only when a line is remembered, writes that same line plus
#     `resume`. The gateway checks it against the save and decides where the match goes on
#     (the Push a sealed save began, or the Lull a quit left); a refusal shows the host's
#     own standard-error text, and nothing is retried with other values.
#   * A REFUSED RESUME (S3's `prob`; the plan's E6): whatever the cause - a line remembered
#     before the preset existed has six fields, and the gateway refuses it naming the field -
#     the lobby shows the host's refusal as it came and offers the chooser again with New
#     match and no Resume. It reads nothing but "a Resume was refused": it parses no word of
#     the refusal and counts no field of the line. The remembered line stays until New match
#     announces and overwrites it, so a refusal this client cannot type loses no match.
#   * A MATCH THAT FAILS (prob's fix pass 1): any failure the link reports - before the host
#     announced or after, of a new match or a resumed one - is shown as it came, and the lobby
#     lets the host go and offers the chooser again, with New match, and Resume when a line is
#     remembered and the failure was not that line's refused Resume. So the words on screen
#     always name a button that is there, and the chooser and the watch strip are never shown
#     together. `_resuming` means "a Resume was asked and no announce has come": it is cleared
#     on the announce.
# The New match button names the preset it will ask for (HostLink.PRESET, through the string
# table's `preset_<name>` rows), and once a match is announced the status line names the
# preset the gateway says it hosts (`get_status`'s `preset`, read by the bridge's rig) through
# the same rows; a hosted preset that is not the one New match asked for is said as a
# refusal. Nothing here states what a preset does: that is the gateway's and the rules'.
# Once the host has announced, the lobby remembers the six-field line it wrote, in ONE
# `user://` file that holds no token (the tokens stay in host_link.gd's variables).
# Remembering the whole line rather than the id alone means a resume repeats exactly what
# the save was made with, even if a constant in host_link.gd changes between builds. When
# the match ends, the lobby forgets it: an ended match keeps its save and its id stays
# taken (item 113 (11)), so a finished match's last Push is not replayed from here.
#
# THE DIRECTOR (the watch pass's W2, decisions-log item 281): the strip's Director toggle, which
# takes a press only in a Push. It is on at the start of each Push, unless the player switched
# it off with the toggle earlier in this match or chose Follow, and off in every other phase.
# While it is on, each frame asks the bridge's director camera for a shot and hands it to the
# camera rig (`direct`). The player has the camera back at once (`takes_camera`, read in
# `_input`, before the editor's map click can take the press): a mouse press anywhere but on a
# control, a key that is not a modifier or a shortcut while no text field has the keys, any
# camera move of the player's, Follow and Whole map; pressing Director turns it on again. The
# shots are the bridge's, chosen from what this seat was sent; the lobby only carries them.
#
# THE SOUNDS (the watch pass's W3, decisions-log item 282): `scripts/sound.gd`, a child of the
# vista, plays each frame the cues the bridge heard, in 3D; the strip's Volume slider and Mute
# set the Master bus, for this run only (nothing is remembered).
#
# THE TEST VIEW (M7's sense4-own; docs/design/sensing.md, section 7): the strip's Test view button
# is there only while the view says the match has the gateway's test switch, and a press asks for
# it to be turned. Whether the button is down is what the last view said, never the press; and the
# banner across the top stands for as long as the things drawn are a Push's with the switch on.
#
# BEFORE A MATCH (F6, decisions-log item 126 (3)): the chooser alone. The watch strip (the
# speed buttons, Skip, Ready, Continue, Director, Follow, Whole map) and the editor's panel are hidden
# until the host has announced a match, and the status line names the watch speed only in
# a Push, where speed means something.
#
# With `-- --log-input` on the command line, `_input` prints every mouse button the lobby
# sees, beside the editor's own logging of Submit, Fix and Save (scripts/editor.gd): the
# owner's way to reproduce F1 by hand (godot/README.md).
#
# PLACEHOLDER: the remembered match in `user://` — OWNER, S6, with the save browser. It is
# a per-machine convenience, not state: the save itself is the gateway's, in the private
# match cache.
# PLACEHOLDER: forgetting an ended match and the New/Resume layout — OWNER, S6. Forgetting
# follows item 113 (11).
#
# PLACEHOLDER: the lobby's whole layout — OWNER, S6, with the real lobby. A strip of
# buttons and a text column over the vista, the recap's line among them, are the skeleton's.

extends Node

const HostLink := preload("res://scripts/host_link.gd")
const Strings := preload("res://scripts/strings.gd")
const Values := preload("res://scripts/values.gd")
## The credits overlay the chooser's Credits button adds (decisions-log item 117 (11)).
const AboutScene := preload("res://scenes/credits.tscn")

## How many event rows the list keeps on screen. PLACEHOLDER, UI, OWNER at S6.
const EVENT_ROWS := 14
## The caption's look over the vista: its type size, outline, distance from the bottom and
## side margins, in pixels (the watch pass's W4). It sits low, where a film's subtitles do, so it
## never covers the event list or the recap, which grow down from the top left. PLACEHOLDER: the caption's look — OWNER, at the watch pass's demo.
const CAPTION_FONT_SIZE := 30
const CAPTION_OUTLINE := 8
const CAPTION_BOTTOM := 72.0
const CAPTION_MARGIN := 160.0
## The test view's banner: its height, type size and colours. PLACEHOLDER: the test view's banner — OWNER, at S6.
const BANNER_HEIGHT := 34.0
const BANNER_FONT_SIZE := 20
const BANNER_COLOUR := Color(0.93, 0.93, 0.93)
const BANNER_TEXT := Color(0.10, 0.10, 0.10)
## Where the column stands, clear of the window's corner.
const COLUMN_AT := Vector2(12, 12)
## The one file the lobby writes: the config line of the last match it started,
## with no token in it. It is written whole or not at all, by the bridge's `file_write` (an
## atomic replace, `crates/client-gdext/src/write.rs`, S3's `fixq-c`); its format is unchanged.
const REMEMBERED := "user://last_match.txt"

@onready var vista: Node3D = $Vista
@onready var link: Node = $HostLink
@onready var editor: CanvasLayer = $Editor

var _status: Label
var _recap: Label
## The line under the watch strip that says what Ready does, in a Lull.
var _ready_help: Label
var _events: Label
var _rows: Array[String] = []
var _follow: Button
## The Director toggle (the watch pass's W2).
var _director: Button
## The caption over the vista: the narrator's one line, the gateway's words as sent (the
## watch pass's W4, decisions-log item 286).
var _caption: Label
## The test switch as the last view said it stands: true or false, or null where there is none.
var _test_view: Variant = null
## Whether the list of things the vista draws is a Push's with the test switch on.
var _test_view_drawn := false
var _test_view_button: Button
var _banner: Label
## The column of the status line, the strip and the events, which stands under the banner.
var _column: VBoxContainer
## Whether the match is in a Push, as the last phase change said: the toggle takes a press then.
var _in_push := false
## Whether the player switched the director off with its toggle in this match: later Pushes then
## start without it.
var _director_declined := false
## The match's sounds (`scripts/sound.gd`).
var _sound: Node3D = null
## The strip's Volume slider and Mute check button.
var _volume: HSlider = null
var _mute: CheckButton = null
var _started := false
var _resuming := false
## The config line written to the host, remembered once it announces.
var _line := ""
var _chooser: HBoxContainer
## The chooser's first-round setting (S4's slice 2), read by `first_round_chosen`.
var _first_round: OptionButton = null
## The chooser's opponent (S4's `seat1b`), read by `opponent_chosen`; its rows' doctrine ids are
## `_opponent_ids`, "" for Easy's own.
var _opponent: OptionButton = null
## The lobby's switch (M4's `draft2`): whether each round's Lull opens the editor on the seat's
## own Steward's draft, handed to the bridge as it is toggled, which keeps it across matches.
var _opens_on_draft: CheckButton = null
var _opponent_ids: Array[String] = [""]
## The shipped doctrines as the bridge read them from `gamectl doctrines`, each `id`, `title`,
## `note` and `cards`.
var _opponents: Array = []
## Why the shipped doctrines could not be listed, said on the status line; "" when they were.
var _opponents_unread := ""
## The chosen opponent's words, shown by Open.
var _opponent_words: Label = null
## The chooser's Resume button, shown only while a line is remembered.
var _resume_button: Button = null
## Whether the host announced a match: a failure before it is a refused start.
var _announced := false
## The watch strip: shown once a match has started.
var _strip: HBoxContainer
## Whether the lobby forgot the match because it ended; the status line then says so.
var _forgotten := false
## The file the remembered line is kept in: REMEMBERED, unless a check points the lobby at a
## file of its own before it enters the tree.
var remembered := REMEMBERED
## Why the remembered file, which exists, could not be read, in the string table's words; ""
## when it could (or there is none). Said on the chooser's line.
var _remembered_unreadable := ""
## Why this match's line could not be remembered, or why the ended match could not be
## forgotten, in the string table's words; "" when it was. The status line says it.
var _remember_failed := ""
var _forget_failed := ""


func _ready() -> void:
	Engine.physics_jitter_fix = 0
	_build_ui()
	vista.my_seat = HostLink.my_seat()
	vista.configure()
	link.bridge = vista.bridge
	_load_opponents()
	link.failed.connect(_on_failed)
	link.received.connect(_on_received)
	link.announced.connect(_on_announced)
	editor.setup(vista)
	editor.visible = false
	# Any camera move of the player's hands the camera back; clicks and keys are `_input`'s.
	vista.rig.moved.connect(func(_kind: String) -> void: set_director(false))
	vista.bridge.director_seat(vista.my_seat)
	_status.text = Strings.text("lobby_choose")
	if _remembered_unreadable != "":
		_status.text += "  " + _remembered_unreadable
	if _opponents_unread != "":
		_status.text += "  " + _opponents_unread
	_playtest_ready()
	_sound = preload("res://scripts/sound.gd").new()
	_sound.name = "Sound"
	vista.add_child(_sound)
	_sound.setup(vista.bridge)
	set_volume(_volume.value)
	set_mute(_mute.button_pressed)


## The line the lobby remembered from the last match it started, or "" when none is: an absent
## file, an empty one (an ended match forgotten by emptying it) and a folder are all none. The
## line itself is read by the host, which refuses a short or malformed one in its own words.
func remembered_line() -> String:
	var path := ProjectSettings.globalize_path(remembered)
	_remembered_unreadable = ""
	if not FileAccess.file_exists(path):
		return ""
	# A file that exists and cannot be read is said, not read as no match (fix pass 4).
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		_remembered_unreadable = Strings.text("lobby_remembered_unreadable", {"path": path, "error": FileAccess.get_open_error()})
		return ""
	var text := file.get_as_text()
	file.close()
	return text.strip_edges()


## Starts a new match under a fresh id, under HostLink.PRESET, which the bridge then holds the
## gateway's `get_status` answer to.
func new_match() -> void:
	_start(new_match_line(), false)


## The config line New match writes: the lobby's match, the chooser's first-round setting and
## the chosen opponent at every built-in seat.
func new_match_line() -> String:
	return HostLink.config_line(HostLink.match_id("local"), HostLink.LADDER, HostLink.MATCH_SEATS, HostLink.MATCH_SEED, HostLink.PRESET, first_round_chosen(), HostLink.doctrines_field(opponent_chosen(), HostLink.MATCH_SEATS))


## The opponent the chooser holds (S4's `seat1b`): the picked row's doctrine id, "" for Easy's
## own or before anything is picked. A choice, written as chosen; the host seats it.
func opponent_chosen() -> String:
	if _opponent == null or _opponent.selected < 0 or _opponent.selected >= _opponent_ids.size():
		return ""
	return _opponent_ids[_opponent.selected]


## The shipped doctrines, read once as the lobby opens: `gamectl doctrines`' output through the
## bridge. Any failure leaves Easy's own the one opponent offered, and says why.
func _load_opponents() -> void:
	var listed := HostLink.list_opponents(HostLink.find_gamectl(), HostLink.find_root())
	if int(listed["code"]) != 0:
		take_opponents({"failed": Strings.text("lobby_opponents_exit", {"code": int(listed["code"])})})
	else:
		take_opponents(vista.bridge.lobby_opponents_of_output(String(listed["text"])))


## The chooser from one listing as the bridge read it: its doctrines, and the files it left out
## said on the status line; or, for a listing that `failed`, Easy's own alone and why.
func take_opponents(read: Dictionary) -> void:
	_opponents = []
	if read.has("failed"):
		_opponents_unread = Strings.text("lobby_opponents_unread", {"why": String(read["failed"])})
	else:
		_opponents = read.get("doctrines", [])
		_opponents_unread = refused_words(read.get("refused", []))
	fill_opponents()


## The doctrine files the listing left out, said by reason and count in the template list's
## words (`library_refused_<reason>`), or "" when none was.
static func refused_words(refused: Array) -> String:
	var said := PackedStringArray()
	for entry in refused:
		var reason := String(entry.get("reason", ""))
		var key := "lobby_opponents_refused_" + reason
		if not Strings.TEXT.has(key):
			key = "library_refused_" + reason
		said.append(Strings.text(key, {"count": int(entry.get("count", 0))}))
	if said.is_empty():
		return ""
	return Strings.text("lobby_opponents_refused", {"files": " ".join(said)})


## The opponent chooser's rows from `_opponents`: Easy's own first, then every shipped doctrine
## but Easy's twin, by its title as sent.
func fill_opponents() -> void:
	if _opponent == null:
		return
	_opponent.clear()
	_opponent_ids = [""]
	_opponent.add_item(Strings.text("lobby_opponent_easy"))
	for doctrine in _opponents:
		var id := String(doctrine.get("id", ""))
		if id == HostLink.DEFAULT_OPPONENT:
			continue
		_opponent_ids.append(id)
		_opponent.add_item(String(doctrine.get("title", "")))
	_opponent.selected = 0
	if _opponent_words != null:
		_opponent_words.visible = false


## The chosen opponent's words as sent: its title, its note and its cards, one sentence a line.
## Easy's own is shown by its shipped twin's words; "" when the listing has none.
func opponent_words() -> String:
	var id := opponent_chosen()
	if id == "":
		id = HostLink.DEFAULT_OPPONENT
	for doctrine in _opponents:
		if String(doctrine.get("id", "")) != id:
			continue
		var lines := PackedStringArray([String(doctrine.get("title", ""))])
		var note := String(doctrine.get("note", ""))
		if note != "":
			lines.append(note)
		for card in doctrine.get("cards", PackedStringArray()):
			lines.append(String(card))
		return "\n".join(lines)
	return ""


## Open: shows or hides the chosen opponent's words.
func _toggle_opponent_words() -> void:
	if _opponent_words == null:
		return
	var words := opponent_words()
	_opponent_words.text = words if words != "" else Strings.text("lobby_opponent_no_words")
	_opponent_words.visible = not _opponent_words.visible


## The first round's setting the chooser holds, as the config line spells it (S4's slice 2):
## HostLink.FIRST_ROUNDS' word at the picked row, the preset's own (`-`) before anything is
## picked. A choice, written as chosen; the gateway decides what it does.
func first_round_chosen() -> String:
	if _first_round == null or _first_round.selected < 0 or _first_round.selected >= HostLink.FIRST_ROUNDS.size():
		return HostLink.FIRST_ROUND
	return String(HostLink.FIRST_ROUNDS[_first_round.selected])


## Goes on with the remembered match: the same fields, plus `resume`.
func resume_match() -> void:
	var line := remembered_line()
	if line == "":
		return
	_start(line + "\n", true)


func _start(line: String, resuming: bool) -> void:
	if _started:
		return
	_started = true
	_resuming = resuming
	_director_declined = false
	_line = line.strip_edges()
	_chooser.visible = false
	_opponent_words.visible = false
	_status.text = Strings.text("lobby_starting")
	var written := HostLink.resume_line(line) if resuming else line
	if link.start(HostLink.find_gamectl(), HostLink.find_root(), written):
		editor.begin(HostLink.my_seat())
		if not resuming:
			vista.bridge.watch_expect_preset(HostLink.PRESET)


## Remembers this match's line, whole or not at all, by an atomic replace through the bridge
## (`crates/client-gdext/src/write.rs`); a line that could not be written is said on the status
## line, which then claims no remembered match. The bytes are what `main`'s writer wrote: the
## config line and a newline, UTF-8.
func _remember() -> void:
	var written: Dictionary = vista.bridge.file_write(ProjectSettings.globalize_path(remembered), (_line + "\n").to_utf8_buffer())
	_remember_failed = ""
	if not written.get("written", false):
		_remember_failed = Strings.text("lobby_not_remembered", {"why": Strings.write_words(written)})
	elif Strings.write_words(written) != "":
		_remember_failed = Strings.text("lobby_remembered_note", {"why": Strings.write_words(written)})


## Forgets the ended match: its file removed through the bridge. A removal that fails (a folder,
## a read-only file, one another program holds) is said on the status line with its cause, and
## says the host will refuse a Resume of it (`gamectl host` refuses an ended match in its own
## words, lane `opsave`) and to start a new match.
func _forget() -> void:
	var removed: Dictionary = vista.bridge.file_remove(ProjectSettings.globalize_path(remembered))
	_forget_failed = ""
	if removed.get("written", false):
		_forgotten = true
		return
	_forgotten = false
	_forget_failed = Strings.text("lobby_not_forgotten", {"why": Strings.write_words(removed)})


func _process(_delta: float) -> void:
	link.pump()
	_sound.play_cues()
	if not _started:
		return
	var state: Dictionary = vista.bridge.watch_state()
	if state.is_empty():
		return
	_status.text = status_line(state)
	_ready_help.visible = String(state.get("phase", "")) == "lull"
	if _ready_help.visible:
		_ready_help.text = ready_line(state)
		_ready_help.accessibility_name = _ready_help.text
	_draw_recap(String(state.get("phase", "")))
	_direct()
	_draw_caption()


## Draws the narrator's caption, when it has one, over the vista, and hides the label when it
## has none. The words are the gateway's, chosen and held by the bridge's narrator.
func _draw_caption() -> void:
	var caption: Dictionary = vista.bridge.narrator_caption()
	_caption.visible = caption.has("words")
	if _caption.visible:
		_caption.text = String(caption["words"])
		_caption.accessibility_name = _caption.text
		# Over the vista only: clear of the editor's panel while it is open, as the
		# director's framing is.
		_caption.offset_right = -CAPTION_MARGIN - (editor.PANEL_WIDTH if editor.visible else 0.0)


## Hands the director's shot, when it has one, to the camera rig. The bridge answers nothing
## while the director is off.
func _direct() -> void:
	var shot: Dictionary = vista.bridge.director_shot()
	if not shot.has("at"):
		return
	var at: Vector3i = shot["at"]
	var cover: float = editor.PANEL_WIDTH if editor.visible else 0.0
	# The sim's axes are x east, y north, z up; the world's are x, y up, z north.
	vista.rig.direct(Vector3(at.x + 0.5, at.z, at.y + 0.5), bool(shot["cut"]), bool(shot["drift"]), cover)


## Switches the director camera on or off (and the toggle with it); on only in a Push. On, it
## stops following the commander; off, the camera stays where the director left it.
func set_director(on: bool) -> void:
	var wanted := on and _in_push
	if not wanted and not vista.bridge.director_on() and not _director.button_pressed:
		return
	if not vista.bridge.director_switch(wanted):
		wanted = false
	_director.set_pressed_no_signal(wanted)
	if wanted:
		_follow.set_pressed_no_signal(false)
		vista.rig.target = null
	else:
		vista.rig.stop_directing()


## The player pressed the Director toggle: switching it off is remembered for the match.
func _on_director_pressed() -> void:
	_director_declined = not _director.button_pressed
	set_director(_director.button_pressed)


## Whether `event` is the player taking the camera from the director: a mouse press not on a
## control (`over_control`), or a key press that is not a repeat, a modifier alone or a
## shortcut with Alt or Meta held, while no text field has the keys (`typing`). Read before
## the editor's map click takes a press, so a click on the map hands the camera back.
static func takes_camera(event: InputEvent, over_control: bool, typing: bool) -> bool:
	if event is InputEventMouseButton:
		return event.pressed and not over_control
	if event is InputEventKey:
		if not event.pressed or event.echo or typing or event.alt_pressed or event.meta_pressed:
			return false
		return not (event.keycode in [KEY_SHIFT, KEY_CTRL, KEY_ALT, KEY_META, KEY_CAPSLOCK])
	return false


## Whether the director camera is on, for a check to read.
func director_on() -> bool:
	return _director != null and _director.button_pressed and vista.bridge.director_on()


## The player pressed Test view: the gateway is asked to turn it to the other of what the last
## view said, and the button goes back to that until a view says otherwise.
func _on_test_view_pressed() -> void:
	vista.bridge.watch_command("test_view", 0 if _test_view == true else 1)
	_draw_test_view()


## The Test view button, from the last view's word, and the banner, from the last whole view's: it
## comes and goes with the things it is about.
func _draw_test_view() -> void:
	_test_view_button.visible = _test_view != null
	_test_view_button.set_pressed_no_signal(_test_view == true)
	_banner.visible = _test_view_drawn
	# Clear of the editor's panel while it is open, as the caption is.
	_banner.offset_right = -(editor.PANEL_WIDTH if editor.visible else 0.0)
	_column.position = COLUMN_AT + Vector2(0.0, BANNER_HEIGHT if _banner.visible else 0.0)


## The status line for the watch state `state`: the round and phase, the timer, the speed, and
## what the lobby and the bridge have to say (a forgotten or unremembered match, a close on a
## message, the preset, a refused zero), joined.
func status_line(state: Dictionary) -> String:
	var parts: PackedStringArray = [Strings.text("lobby_status", {"round": state.get("round", 0), "phase": String(state.get("phase", "")).to_upper()})]
	var timer := String(state.get("timer", ""))
	if timer != "":
		parts.append(timer)
	if String(state.get("phase", "")) == "push":
		parts.append(Strings.text("lobby_speed", {"speed": state.get("speed", 1)}))
	if state.get("skipping", false):
		parts.append(Strings.text("lobby_skipping"))
	if state.get("all_ready", false):
		parts.append(Strings.text("lobby_all_ready"))
	if _forgotten:
		parts.append(Strings.text("lobby_forgotten"))
	var closed_on := closed_on_line(state)
	if closed_on != "":
		parts.append(closed_on)
	if _remember_failed != "":
		parts.append(_remember_failed)
	if _forget_failed != "":
		parts.append(_forget_failed)
	if _remembered_unreadable != "":
		parts.append(_remembered_unreadable)
	# The last call the gateway refused, in the rig's words (its `last_error`): a refusal a
	# player did not ask for is said, never only logged (lane `opsave`, fix pass 2: a call
	# answered with the host's stop, a save it could not write, is the case that needed it).
	var refused := String(state.get("last_error", ""))
	if refused != "":
		parts.append(Strings.text("lobby_last_refusal", {"error": refused}))
	var preset := preset_line(state)
	if preset != "":
		parts.append(preset)
	# The gateway kept refusing the Lull's closing countdown at zero: the rig gave it up and
	# ended the Lull without it, and the line says so in the gateway's words.
	if state.has("zero_cause"):
		parts.append(Strings.text("lobby_zero_" + String(state["zero_cause"]), {"detail": state.get("zero_refusal", "")}))
	# The map view's answer was too big to read: it is held until the next phase (fix pass 5).
	if state.get("view_held", false):
		parts.append(Strings.text("lobby_view_held"))
	# This client could not read the map's last update, so the map stands still until it reads one.
	if state.get("view_unread", false):
		parts.append(Strings.text("lobby_view_unread"))
	return "  ".join(parts)


## The words for the last close on a message (fix pass 3): which connection, the close code,
## the call it carried (or none in flight), and whether that connection is open again, all as
## the bridge's watch state says them (`closed_on`); "" when there was none. A branch on the
## bridge's words, for display.
static func closed_on_line(state: Dictionary) -> String:
	if not state.has("closed_on"):
		return ""
	var closed: Dictionary = state["closed_on"]
	var call := "none"
	if closed.has("call"):
		call = String(closed["call"])
	return Strings.text("lobby_closed_on_message", {
		"connection": Strings.text("connection_" + String(closed["connection"])),
		"code": closed["code"],
		"call": Strings.text("call_word_" + call),
		"state": Strings.text("link_open" if closed["open"] else "link_reopening"),
	})


## The preset's name as the string table spells it: the `preset_<name>` row for the wire's
## name (`probation`, `custom`). It names; it never says what the preset does.
static func preset_name(wire: String) -> String:
	return Strings.text("preset_" + wire)


## The New match button's words: the preset New match will write (HostLink.PRESET), named.
static func new_match_text() -> String:
	return Strings.text("lobby_new_match", {"preset": preset_name(HostLink.PRESET)})


## The status line's words for the hosted match's preset, from the bridge's reading of
## `get_status` (`preset`, `preset_check`, `preset_asked`, `status_failed`, `status_detail`):
## the preset named, a refusal when it is not the one New match asked for, "" before the first
## answer. A newest read that did not come is said beside the last one's name. A branch on the
## bridge's word, for display.
static func preset_line(state: Dictionary) -> String:
	var check := String(state.get("preset_check", ""))
	var served := String(state.get("preset", ""))
	var said := ""
	match check:
		"agrees", "unasked":
			said = Strings.text("lobby_preset", {"preset": preset_name(served)})
		"disagrees":
			said = Strings.text("lobby_preset_disagrees", {"asked": preset_name(String(state.get("preset_asked", ""))), "served": preset_name(served)})
		"no_match":
			said = Strings.text("lobby_preset_none")
	var failed := String(state.get("status_failed", ""))
	if failed != "":
		var why := Strings.text("lobby_status_" + failed, {"detail": state.get("status_detail", "")})
		said = why if said == "" else "%s %s" % [said, why]
	return said


## What Ready will do now, in a Lull (S3's `fixp`, P6b finding 4), from the gateway's own word on
## this seat's seal: the watch state's `sealed_this_round`, the rig's reading of the seat's
## `get_status` for this round and phase, and the one source of it (S3's `fixq-c`, item 13: the
## editor keeps no record of its own, so a resumed client says what the gateway says). Sealed,
## Ready keeps it; not sealed, the gateway files the safe playbook; not told yet, the line says the
## client is asking. A branch on the bridge's word, for display.
static func ready_line(watch_state: Dictionary) -> String:
	# A Ready that did not go through, whatever stopped it, is said on this line (fix pass 4).
	if watch_state.has("ready_failed"):
		return Strings.text("ready_failed_" + String(watch_state["ready_failed"]), {"detail": watch_state.get("ready_failed_detail", "")})
	if not watch_state.has("sealed_this_round"):
		# Asked a few times and refused each time: the gateway's refusal, never "Asking..." while
		# nobody is asking (fix pass 2).
		if watch_state.get("seal_not_told", false):
			return Strings.text("lobby_ready_not_told", {"detail": watch_state.get("status_detail", "")})
		return Strings.text("lobby_ready_asking")
	return Strings.text("lobby_ready_sealed" if watch_state.get("sealed_this_round", false) else "lobby_ready_help")


## The recap's prose, as the gateway wrote it, in a recap and after the match has ended;
## or, when the gateway refused the read, its refusal as it came.
func _draw_recap(phase: String) -> void:
	var recap: Dictionary = vista.bridge.watch_recap()
	var refusal := String(recap.get("refusal", ""))
	var answers: Variant = Values.int_of(recap.get("answers", 0))
	if not (answers is int):
		# A count past `int`: the recap's line says it cannot be read, in a recap and after the end.
		_recap.visible = phase == "recap" or phase == "ended"
		_recap.text = Values.unreadable_text(Strings.text("value_recap_answers"), answers)
		return
	var answered: bool = answers > 0 or refusal != ""
	var shown: bool = (phase == "recap" or phase == "ended") and answered
	_recap.visible = shown
	if shown:
		if refusal != "":
			_recap.text = Strings.text("recap_failed_" + String(recap.get("refusal_cause", "refused")), {"detail": refusal})
		else:
			_recap.text = recap_text_of(recap)
		_recap.accessibility_name = _recap.text


## The recap's memo groups in the order they are drawn, each the rig's `when` word with its
## heading's row: this settlement's, then the earlier ones, then a save's that kept no round.
const MEMO_GROUPS := {
	"this": "lobby_recap_memos",
	"earlier": "lobby_recap_memos_earlier",
	"not_kept": "lobby_recap_memos_not_kept",
}

## The recap's words: the gateway's prose under its heading (its licence sentence among them,
## drawn whole), then every seat's tally when the answer carries them, which it does once the
## match is decided (item 145 (7)), then the Ledger's memos to this seat in the order they were
## issued, each as the gateway wrote it: this settlement's under the memos' heading, then the
## earlier ones under "Earlier notes", then any an older save restored with no round under
## their own heading (the watch pass's W5b, by the rig's `when` word), each heading only when it
## has memos (a custom match is sent none). Each number is put into its frame as it came.
static func recap_text_of(recap: Dictionary) -> String:
	var lines: PackedStringArray = [Strings.text("lobby_recap", {"round": recap.get("round", 0), "prose": recap.get("prose", "")})]
	var seats: Array = recap.get("seat_tallies", [])
	if not seats.is_empty():
		lines.append(Strings.text("lobby_recap_tallies"))
	for seat in seats:
		lines.append(Strings.text("lobby_recap_tally", {"seat": seat.get("seat", ""), "kills": seat.get("kills", 0), "shared_kills": seat.get("shared_kills", 0), "value": seat.get("value_destroyed_dollars", 0), "losses": seat.get("losses", 0)}))
	var memos: Array = recap.get("memos", [])
	for group in MEMO_GROUPS:
		var held: Array = memos.filter(func(memo: Dictionary) -> bool: return memo["when"] == group)
		if not held.is_empty():
			lines.append(Strings.text(MEMO_GROUPS[group]))
		for memo in held:
			lines.append(Strings.text("lobby_recap_memo", {"text": memo.get("text", "")}))
	return "\n".join(lines)


## One event-list row as the lobby draws it: an ordinary event as the bridge spelt it (its
## time, kind and words), and one of the Ledger's memos under the Ledger's speaker word in
## place of the kind (the bridge's `ledger`, read from the event's typed payload).
static func event_text_of(row: Dictionary) -> String:
	if row.get("ledger", false):
		return Strings.text("event_ledger", {"clock": row.get("clock", ""), "text": row.get("text", "")})
	return String(row.get("line", ""))


## The recap as drawn, for a check to read.
func recap_text() -> String:
	return _recap.text if _recap.visible else ""


func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST or what == NOTIFICATION_PREDELETE:
		if link != null:
			link.quit()


func _input(event: InputEvent) -> void:
	if vista.bridge.director_on():
		var viewport := get_viewport()
		if takes_camera(event, viewport.gui_get_hovered_control() != null, viewport.gui_get_focus_owner() != null):
			set_director(false)
	if editor.log_input and event is InputEventMouseButton:
		print("[lobby] _input: button %d %s at %s, alt_pressed %s, KEY_ALT held %s; %s" % [event.button_index, "down" if event.pressed else "up", event.position, event.alt_pressed, Input.is_key_pressed(KEY_ALT), editor.dormant_log(event.position)])


func _on_announced(_match_id: String) -> void:
	_announced = true
	# The Resume that was asked has been answered: from here a failure is the match's, not a
	# refused Resume's.
	_resuming = false
	_status.text = Strings.text("lobby_connected")
	_strip.visible = true
	editor.visible = true
	_remember()


func _on_failed(reason: String) -> void:
	# A refusal is shown as the host wrote it (host_link.gd hands over its standard error).
	var key := "lobby_resumed_failed" if _resuming else "lobby_failed"
	_status.text = Strings.text(key, {"reason": reason})
	# A refused Resume, whatever its cause, offers New match and no Resume; any other failure
	# offers Resume too when a line is remembered. The words are shown and never read; the
	# remembered line stays.
	_offer_chooser(not _resuming)


## After a failure: the link lets go of the host (host_link.gd's `reset`, deferred, so the link
## is not reset from inside its own signal), the match's controls are hidden, and the chooser
## is shown again with New match, and with Resume when `resume_too` and a line is remembered.
func _offer_chooser(resume_too: bool) -> void:
	link.reset.call_deferred()
	_started = false
	_resuming = false
	_announced = false
	_line = ""
	_strip.visible = false
	_ready_help.visible = false
	_recap.visible = false
	_caption.visible = false
	editor.visible = false
	_test_view = null
	_draw_test_view()
	_resume_button.visible = resume_too and remembered_line() != ""
	if _remembered_unreadable != "":
		_status.text += "  " + _remembered_unreadable
	if _opponents_unread != "":
		_status.text += "  " + _opponents_unread
	_chooser.visible = true


func _on_received(answer: Dictionary) -> void:
	if answer.has("view"):
		var view: Dictionary = answer["view"]
		var first: bool = vista.marker_count() == 0
		vista.take_view(view)
		_test_view = view.get("test_view", null)
		# The vista draws a list of things only once its last page is in.
		if view.has("entities"):
			_test_view_drawn = _test_view == true and view.get("in_push", false)
		if first and view.get("complete", false):
			if not vista.open_on_own_commander(editor.PANEL_WIDTH):
				vista.frame_whole_map()
	if answer.get("phase_changed", false) and answer.get("phase", "") == "push":
		_rows.clear()
	# On at the start of every Push, unless the player declined it or chose Follow; off in every
	# other phase, where the toggle takes no press.
	if answer.get("phase_changed", false):
		_in_push = answer.get("phase", "") == "push"
		_director.disabled = not _in_push
		set_director(_in_push and not _director_declined and not _follow.button_pressed)
	_draw_test_view()
	if answer.get("phase_changed", false) and answer.get("phase", "") == "ended":
		# An ended match keeps its save and its id stays taken (item 113 (11)): the lobby
		# forgets it, so Resume does not replay its last Push.
		_forget()
	for stake in answer.get("homecomings", []):
		vista.news_came_home(stake)
	for spire in answer.get("pulses", []):
		vista.spire_pulsed(spire)
	for row in answer.get("events", []):
		_rows.append(event_text_of(row))
	while _rows.size() > EVENT_ROWS:
		_rows.pop_front()
	_events.text = "\n".join(_rows)
	var error := String(answer.get("error", ""))
	if error != "":
		push_warning("[lobby] the gateway refused a call: %s" % error)


func _build_ui() -> void:
	var layer := CanvasLayer.new()
	add_child(layer)
	# The lobby's layer is drawn over the editor's, and a container passes the mouse by
	# default, so a column widened by a long event row would sit over the editor's panel
	# and take the clicks meant for its buttons (F1). The containers here ignore the mouse;
	# their buttons still take it.
	var column := VBoxContainer.new()
	column.position = COLUMN_AT
	column.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(column)
	_column = column
	# The test view's banner, across the top; it passes the mouse through.
	_banner = Label.new()
	_banner.text = Strings.text("lobby_test_view_banner")
	_banner.accessibility_name = _banner.text
	_banner.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_banner.offset_bottom = BANNER_HEIGHT
	_banner.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_banner.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_banner.add_theme_font_size_override("font_size", BANNER_FONT_SIZE)
	_banner.add_theme_color_override("font_color", BANNER_TEXT)
	var backing := StyleBoxFlat.new()
	backing.bg_color = BANNER_COLOUR
	_banner.add_theme_stylebox_override("normal", backing)
	_banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_banner.visible = false
	layer.add_child(_banner)
	# The caption: large, centred low across the vista as a subtitle, growing upwards when it
	# wraps, outlined so it reads over ash and ground alike, and passing the mouse through.
	_caption = Label.new()
	_caption.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_caption.grow_vertical = Control.GROW_DIRECTION_BEGIN
	_caption.offset_left = CAPTION_MARGIN
	_caption.offset_right = -CAPTION_MARGIN
	_caption.offset_top = -CAPTION_BOTTOM
	_caption.offset_bottom = -CAPTION_BOTTOM
	_caption.vertical_alignment = VERTICAL_ALIGNMENT_BOTTOM
	_caption.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_caption.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_caption.add_theme_font_size_override("font_size", CAPTION_FONT_SIZE)
	_caption.add_theme_constant_override("outline_size", CAPTION_OUTLINE)
	_caption.add_theme_color_override("font_outline_color", Color.BLACK)
	_caption.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_caption.visible = false
	layer.add_child(_caption)
	_status = Label.new()
	column.add_child(_status)
	_recap = Label.new()
	_recap.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_recap.custom_minimum_size = Vector2(560, 0)
	_recap.visible = false
	column.add_child(_recap)
	_chooser = HBoxContainer.new()
	_chooser.mouse_filter = Control.MOUSE_FILTER_IGNORE
	column.add_child(_chooser)
	_opponent_words = Label.new()
	_opponent_words.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_opponent_words.custom_minimum_size = Vector2(560, 0)
	_opponent_words.visible = false
	column.add_child(_opponent_words)
	_button(_chooser, new_match_text(), new_match)
	# The first round's setting New match writes (S4's slice 2): the config line's words, named
	# through the string table; the preset's own first.
	_first_round = OptionButton.new()
	_first_round.focus_mode = Control.FOCUS_NONE
	for word in HostLink.FIRST_ROUNDS:
		_first_round.add_item(Strings.text("lobby_first_round_" + ("preset" if String(word) == HostLink.FIRST_ROUND else String(word))))
	_first_round.selected = 0
	_first_round.accessibility_name = Strings.text("lobby_first_round")
	_first_round.tooltip_text = Strings.text("lobby_first_round")
	_chooser.add_child(_first_round)
	# The opponent at the built-in seats (S4's `seat1b`): Easy's own, then the shipped doctrines
	# `gamectl doctrines` lists, filled by `_load_opponents`; Open shows the chosen one's words.
	_opponent = OptionButton.new()
	_opponent.focus_mode = Control.FOCUS_NONE
	_opponent.add_item(Strings.text("lobby_opponent_easy"))
	_opponent.selected = 0
	_opponent.accessibility_name = Strings.text("lobby_opponent")
	_opponent.tooltip_text = Strings.text("lobby_opponent")
	_opponent.item_selected.connect(func(_index: int) -> void: _opponent_words.visible = false)
	_chooser.add_child(_opponent)
	_button(_chooser, Strings.text("lobby_opponent_open"), _toggle_opponent_words)
	_opens_on_draft = CheckButton.new()
	_opens_on_draft.text = Strings.text("lobby_opens_on_draft")
	_opens_on_draft.accessibility_name = _opens_on_draft.text
	_opens_on_draft.tooltip_text = Strings.text("lobby_opens_on_draft_hint")
	_opens_on_draft.focus_mode = Control.FOCUS_NONE
	_opens_on_draft.button_pressed = true
	_opens_on_draft.toggled.connect(func(on: bool) -> void: vista.bridge.editor_set_opens_on_draft(on))
	_chooser.add_child(_opens_on_draft)
	_resume_button = _button(_chooser, Strings.text("lobby_resume"), resume_match)
	_resume_button.visible = remembered_line() != ""
	_button(_chooser, Strings.text("lobby_about"), _show_about)
	var buttons := HBoxContainer.new()
	buttons.mouse_filter = Control.MOUSE_FILTER_IGNORE
	buttons.visible = false
	_strip = buttons
	column.add_child(buttons)
	# The speed set is the pacer's (crates/client-gdext/src/pacer.rs SPEEDS, a PLACEHOLDER);
	# the lobby only draws a button for each, so the set has one home.
	for speed in vista.bridge.watch_speeds():
		_button(buttons, Strings.text("lobby_speed_button", {"speed": speed}), func() -> void: vista.bridge.watch_command("speed", speed))
	_button(buttons, Strings.text("lobby_skip"), func() -> void: vista.bridge.watch_command("skip", 0))
	_button(buttons, Strings.text("lobby_ready"), func() -> void: vista.bridge.watch_command("ready", 0))
	_button(buttons, Strings.text("lobby_continue"), func() -> void: vista.bridge.watch_command("end_recap", 0))
	_director = _button(buttons, Strings.text("lobby_director"), _on_director_pressed)
	_director.toggle_mode = true
	_director.disabled = true
	_follow = _button(buttons, Strings.text("lobby_follow"), _toggle_follow)
	_follow.toggle_mode = true
	_button(buttons, Strings.text("lobby_whole_map"), _whole_map)
	_test_view_button = _button(buttons, Strings.text("lobby_test_view"), _on_test_view_pressed)
	_test_view_button.toggle_mode = true
	_test_view_button.tooltip_text = Strings.text("lobby_test_view_hint")
	_test_view_button.visible = false
	var volume_label := Label.new()
	volume_label.text = Strings.text("lobby_volume")
	buttons.add_child(volume_label)
	_volume = HSlider.new()
	_volume.min_value = 0.0
	_volume.max_value = 1.0
	_volume.step = 0.05
	# PLACEHOLDER: the starting volume — OWNER, at the watch pass's demo.
	_volume.value = 0.8
	_volume.custom_minimum_size = Vector2(110, 0)
	_volume.focus_mode = Control.FOCUS_NONE
	_volume.accessibility_name = Strings.text("lobby_volume")
	_volume.value_changed.connect(set_volume)
	buttons.add_child(_volume)
	_mute = CheckButton.new()
	_mute.text = Strings.text("lobby_mute")
	_mute.accessibility_name = _mute.text
	_mute.focus_mode = Control.FOCUS_NONE
	_mute.toggled.connect(set_mute)
	buttons.add_child(_mute)
	_ready_help = Label.new()
	_ready_help.text = Strings.text("lobby_ready_help")
	_ready_help.accessibility_name = _ready_help.text
	_ready_help.visible = false
	column.add_child(_ready_help)
	_events = Label.new()
	column.add_child(_events)


func _button(parent: Node, text: String, pressed: Callable) -> Button:
	var button := Button.new()
	button.text = text
	button.accessibility_name = text
	button.focus_mode = Control.FOCUS_NONE
	button.pressed.connect(pressed)
	parent.add_child(button)
	return button


## The Credits button: the overlay covers the chooser until its Back, and is never a scene
## change (freeing the lobby ends its host). The button is in the chooser alone, which is
## hidden once a match has started, so no overlay opens while a host runs.
func _show_about() -> void:
	if _started:
		return
	var overlay: CanvasLayer = AboutScene.instantiate()
	overlay.closed.connect(func() -> void: _chooser.visible = true)
	_chooser.visible = false
	_opponent_words.visible = false
	add_child(overlay)


## The Volume slider: the Master bus at `value` of full loudness; at nothing the bus is muted
## rather than set to no decibels at all.
func set_volume(value: float) -> void:
	var master := AudioServer.get_bus_index("Master")
	if value > 0.0:
		AudioServer.set_bus_volume_db(master, linear_to_db(value))
	AudioServer.set_bus_mute(master, value <= 0.0 or (_mute != null and _mute.button_pressed))


## The Mute check button: the Master bus silenced, or back at the slider's volume.
func set_mute(on: bool) -> void:
	AudioServer.set_bus_mute(AudioServer.get_bus_index("Master"), on or _volume.value <= 0.0)


## The match's sounds, for a check to read.
func sound() -> Node3D:
	return _sound


## The Whole map button: the director, when on, gives the camera back first.
func _whole_map() -> void:
	set_director(false)
	vista.frame_whole_map()


func _toggle_follow() -> void:
	set_director(false)
	if _follow.button_pressed:
		vista.rig.follow(vista.my_commander())
	else:
		vista.rig.follow(null)


## PLAYTEST MODE (S3's `prob`, part 2): `scripts/playtest.gd`'s check button in the chooser, off at
## every launch and not remembered, and its line and end-of-match survey in the column. The lobby
## only places it; it forwards the window's focus and the camera rig's moves to the bridge itself,
## and this file still writes only its one remembered line.
func _playtest_ready() -> void:
	var playtest: Node = preload("res://scripts/playtest.gd").new()
	playtest.name = "Playtest"
	add_child(playtest)
	playtest.setup(vista.bridge, vista.rig, _chooser, _status.get_parent())
