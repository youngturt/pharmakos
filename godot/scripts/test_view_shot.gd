# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The test view, drawn with NO host running (M7's sense4-own): the lobby itself over the opening
# keyframe's ground (`fixtures/view_keyframe.jsonl`) and then `fixtures/view_test_switch.jsonl`, a
# page of a Push written by hand in the wire's shape, since no gateway golden holds one. Its view
# says the gateway's test switch is on, so the banner stands across the top and the strip's Test
# view button is down; and each thing the page says the seat was not told, its own cut-off Stake,
# cable and drone and an enemy's drone and Sentry, has a white dashed outline and a tag, beside
# the things it was told.
#
# Without `--shot=` it is a check: the banner and exactly those tags are drawn, and the scene
# quits 0.
# COMPARED: `cargo xtask screenshot` renders it and compares it with
# `tests/golden/vista/expected.test_view.png` (`xtask`'s SHOTS). By hand (godot/README.md):
#
#     godot --path godot --resolution 1280x720 -- --scene=res://scenes/test_view_shot.tscn --shot=<png>
#
# Exit codes: 0 when everything was drawn as sent (and shot, when asked) with no caught panic,
# 1 when anything failed.

extends Node

const LobbyScene := preload("res://scenes/lobby.tscn")
const GROUND := "res://fixtures/view_keyframe.jsonl"
const PAGE := "res://fixtures/view_test_switch.jsonl"
const UNTOLD := ["b_02", "u_3", "u_7", "s_3"]
const UNTOLD_CABLES := ["c_1"]
## Where the camera looks, in the world's axes, and from how far.
const FOCUS := Vector3(32.0, 30.0, 194.0)
const DISTANCE := 48.0
const SETTLE_DRAWS := 4
const DRAIN_LIMIT := 2000


func _ready() -> void:
	var shot := ""
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--shot="):
			shot = arg.trim_prefix("--shot=")
	if shot != "" and DisplayServer.get_name() == "headless":
		_fail("a screenshot needs a window; run this windowed, not with --headless")
		return
	var lobby: Node = LobbyScene.instantiate()
	# Never the player's own remembered match.
	lobby.remembered = "user://test_view_shot_remembers_nothing.txt"
	add_child(lobby)
	# As a match under way draws it, without the words that depend on this machine.
	lobby._chooser.visible = false
	lobby._status.text = ""
	lobby._strip.visible = true
	var vista: Node3D = lobby.vista
	var view := {}
	for path in [GROUND, PAGE]:
		for line in FileAccess.get_file_as_string(path).split("\n", false):
			view = vista.bridge.view_apply(line)
			if view.is_empty():
				_fail("a page of %s did not decode; the reason is in the log" % path)
				return
			vista.take_view(view)
	lobby._on_received({"phase_changed": true, "phase": "push", "events": [], "view": view})
	lobby.set_director(false)
	vista.settle_markers()
	var drawn: Array = view["entities"].map(func(entity: Dictionary) -> String: return entity["id"]).filter(func(id: String) -> bool: return vista.marker_node(id) != null and vista.marker_node(id).has_node("News/Untold"))
	if drawn != UNTOLD or vista.untold_cables() != UNTOLD_CABLES or not lobby._banner.visible or not lobby._test_view_button.button_pressed:
		_fail("the untold things are %s and %s, the banner %s" % [drawn, vista.untold_cables(), lobby._banner.visible])
		return
	vista.rig.open_on(FOCUS, 0.0)
	vista.rig.distance = DISTANCE
	var draws := 0
	while vista.pending != 0 or draws == 0:
		await get_tree().process_frame
		draws += 1
		if draws > DRAIN_LIMIT:
			_fail("the drain queue never emptied: %d chunks still waiting" % vista.pending)
			return
	for i in SETTLE_DRAWS:
		await get_tree().process_frame
	var caught: Variant = vista.bridge.caught_panics()
	if not (caught is int) or caught != 0:
		_fail("%s panic(s) were caught at the bridge boundary" % str(caught))
		return
	if shot != "":
		await RenderingServer.frame_post_draw
		var image := get_viewport().get_texture().get_image()
		var error := image.save_png(shot)
		if error != OK:
			_fail("the PNG could not be written to %s (error %d)" % [shot, error])
			return
		print("[test-view-shot] %dx%d written to %s" % [image.get_width(), image.get_height(), shot])
	print("[test-view-shot] the banner, %d outlined things and %d cable; OK" % [drawn.size(), UNTOLD_CABLES.size()])
	get_tree().quit(0)


func _fail(message: String) -> void:
	printerr("[test-view-shot] FAILED: %s" % message)
	get_tree().quit(1)
