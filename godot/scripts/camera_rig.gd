# SPDX-FileCopyrightText: 2026 Pharmakos contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The one camera rig the watch rig gets (spec section 3, During play): an own-fog camera
# with free-look and a follow-commander toggle.
#
# "Own-fog" is not something this script does. What the camera can show is what the
# gateway sent this seat's connection, and the gateway decides that (decisions-log item
# 107 (5)); the camera holds no visibility rule of its own and has no way to show more.
#
# Free-look: WASD or the arrow keys pan over the ground, Q and E lower and raise, the mouse
# wheel zooms on what is under the cursor, and the right mouse button held down turns the view.
# The lobby's Follow
# button (`lobby.gd`'s `_toggle_follow`) toggles following the commander; no key does. All
# of it is presentation - floats, easing and a camera - and none of it reaches the match.
#
# The keys are the camera's only while no GUI control has keyboard focus (decisions-log
# item 123 (2) 8): while the player types a note or a wizard value (or a file name in an
# embedded dialog), W, A, S, D, Q, E and the arrows are text, not camera moves. A mouse
# press on the 3D view that no control takes - a right-click, a wheel notch, or a
# left-click that `editor.gd` does not take as a beacon or ground click - releases that
# focus, so the keys come back without a restart. Godot 4.7 keeps a text field's focus
# through a click on empty space, which is why the rig releases it.
#
# THE DIRECTOR (the watch pass's W2, decisions-log item 281). `direct` takes a shot the bridge's
# director camera chose (`crates/client-gdext/src/director.rs`) from what this seat was sent: a
# cut frames it at once, a glide closes on it as following does, both easing to the director's
# distance (near for a sight, farther for the drift over the base), and a drift turns slowly
# about it. The shot is framed in the part of the window the editor's panel leaves free, as
# `open_on` frames the commander. The rig moves; it decides nothing, and its own moves are not
# the player's, so `moved` is not raised for them. The lobby hands the camera back to the player
# (`lobby.gd`'s `takes_camera`).
#
# THE WHEEL (S2's stage demo, decisions-log item 155 (3) 4). It used to zoom about the focus,
# the map's middle from the whole map's framing, by an eighth a notch, so a base in a corner
# slid off screen before it grew and the demo's base kit could not be told apart. Now each
# notch takes about a quarter off the distance, and the point under the cursor stays under it
# (`_pivot_at`, `zoom_at`), so a dozen or so notches on a structure make it readable. While the
# rig follows something the wheel zooms about the focus, which stays on what is followed. A
# wheel that reports a fractional notch (`factor`, a precision wheel or a touchpad) moves the
# camera by that fraction. `client_check.gd`'s `_check_the_wheel` measures it through the real
# camera at the owner's window.

extends Node3D

## A camera move the player made, by kind: `pan` when a free-look key starts a move, `zoom` for a
## wheel notch, `turn` when a right-button drag starts turning, `follow` when Follow is switched
## on or off. Playtest mode (`scripts/playtest.gd`, S3's `prob`, part 2) counts them through the
## bridge; the rig itself decides nothing from them, and a move the client makes for the player
## (framing the map, opening on the commander) is not one.
signal moved(kind: String)

## Pan speed over the ground, in voxels per second at the default zoom.
##
## PLACEHOLDER: camera speeds and easing — OWNER, ruled at the demo to stand for now.
## They are Tuning, and walled floats (decisions-log item 126 (2) (b); register D-21).
const PAN_RATE := 90.0
## How much one wheel notch zooms, as a factor on the distance. PLACEHOLDER, as above.
const ZOOM_STEP := 1.3
## Radians of turn per pixel of mouse travel. PLACEHOLDER, as above.
const TURN_RATE := 0.005
## How quickly the camera closes on what it follows, per second. PLACEHOLDER, as above.
const FOLLOW_RATE := 4.0
## The nearest and farthest the camera sits from its focus, in voxels.
## PLACEHOLDER, as above.
const NEAREST := 12.0
const FARTHEST := 900.0
## How far from the seat's own commander the map opens, and how steeply it looks down: close
## enough that the core, a beacon and the vents and seams around it read (`open_on`).
## PLACEHOLDER, as above.
const OPENING_DISTANCE := 120.0
const OPENING_PITCH := -0.95
## How far the director's camera sits from a sight and from the base it drifts over, how
## steeply it looks down, and how fast it turns about the base, in radians per second.
## PLACEHOLDER: the director's framing and drift — OWNER, at the watch pass's demo.
const SIGHT_DISTANCE := 70.0
const DRIFT_DISTANCE := 160.0
const DIRECTOR_PITCH := -0.85
const DRIFT_RATE := 0.05
## The heading the map opens at, in radians about the vertical: the whole map's own.
## PLACEHOLDER: the opening yaw — OWNER, S6.
const OPENING_YAW := 0.8

## The point the camera looks at.
var focus := Vector3.ZERO
## The heading, in radians about the vertical. The starting pose (this, the pitch and the
## distance) is a PLACEHOLDER, as above.
var yaw := 0.8
## The look-down angle, in radians; negative looks down. PLACEHOLDER, as above.
var pitch := -0.9
## How far the camera sits from its focus. PLACEHOLDER, as above.
var distance := 420.0
## What the camera follows, or null for free-look.
var target: Node3D = null
## The map's size as last framed (x, up, north), or zero before a view has said: what the wheel's
## plane fallback may pivot on (`_pivot_at`).
var map_extent := Vector3.ZERO
## The ground under a ray, for the wheel to zoom on: called with the ray's origin and normal,
## answers `{"hit": bool, "at": Vector3}`. The vista binds it to the view's own pick.
var ground_under := Callable()
## The director's shot (the world's axes), the distance it eases to, the width in pixels of the
## panel on the window's right edge it frames beside, and whether a shot or a drift is under way.
var _shot_at := Vector3.ZERO
var _shot_distance := SIGHT_DISTANCE
var _cover := 0.0
var _directing := false
var _drifting := false
## Whether a free-look key moved the camera last frame, and whether a right-button drag is
## turning it: a move is said once when it starts (`moved`), not once a frame.
var _panning := false
var _turning := false

@onready var camera: Camera3D = $Camera


func _ready() -> void:
	_place()


## Looks at the whole of a map `extent` voxels across (x, up, north), from above its
## north-east corner (largest x and north nearest the camera).
func frame_extent(extent: Vector3) -> void:
	map_extent = extent
	# A little past the centre towards the camera, so perspective does not cut the near
	# corner off the bottom of the frame.
	focus = Vector3(extent.x * 0.58, extent.y * 0.25, extent.z * 0.58)
	distance = maxf(extent.x, extent.z) * 1.5
	yaw = 0.8
	pitch = -1.0
	target = null
	_place()


## Opens on `point` (the world's axes) at the opening distance and look-down, with `point`
## drawn in the middle of the window less a panel `cover` pixels wide on its right edge (the
## P6a finding: the map opened framed on the whole map, too far out to read, with the core at
## the editor panel's edge). The focus moves to the ground the ray through the middle of the
## free part of the window meets, on the level plane through `point`.
func open_on(point: Vector3, cover: float) -> void:
	target = null
	yaw = OPENING_YAW
	pitch = OPENING_PITCH
	distance = OPENING_DISTANCE
	focus = point
	_place()
	if camera == null:
		return
	var window := get_viewport().get_visible_rect().size
	var aside := Vector2((window.x + cover) * 0.5, window.y * 0.5)
	var crossing: Variant = Plane(Vector3.UP, point).intersects_ray(camera.project_ray_origin(aside), camera.project_ray_normal(aside))
	if crossing != null:
		focus = crossing
	_place()


## Starts or stops following `node`.
func follow(node: Node3D) -> void:
	stop_directing()
	target = node
	moved.emit("follow")


## Takes the director's shot at `point` (the world's axes), framed beside a panel `cover` pixels
## wide on the window's right edge: a cut frames it at once, otherwise the camera glides to it;
## either way the distance eases to the director's, near for a sight and farther for a `drift`,
## which turns the view slowly about it until the next shot. Not a move of the player's: `moved`
## is not raised. A key or a drag already held when it starts is a new move of the player's
## (said once, `moved`), so it hands the camera back rather than fighting the director.
func direct(point: Vector3, cut: bool, drift: bool, cover: float) -> void:
	target = null
	_directing = true
	_drifting = drift
	_shot_at = point
	_shot_distance = DRIFT_DISTANCE if drift else SIGHT_DISTANCE
	_cover = cover
	_panning = false
	_turning = false
	if cut:
		distance = _shot_distance
		pitch = DIRECTOR_PITCH
		focus = _framed(_shot_at)
		_place()


## Ends whatever the director set going: the camera stays where it is.
func stop_directing() -> void:
	_directing = false
	_drifting = false


## The focus that draws `point` in the middle of the part of the window the panel leaves free:
## the point, moved to the camera's right by half the panel's width at the point's distance.
func _framed(point: Vector3) -> Vector3:
	if camera == null or _cover <= 0.0:
		return point
	var window := get_viewport().get_visible_rect().size
	if window.y <= 0.0:
		return point
	var per_pixel := 2.0 * distance * tan(deg_to_rad(camera.fov) * 0.5) / window.y
	return point + Vector3.RIGHT.rotated(Vector3.UP, yaw) * (_cover * 0.5 * per_pixel)


func _process(delta: float) -> void:
	if target != null and is_instance_valid(target):
		var weight := 1.0 - exp(-FOLLOW_RATE * delta)
		focus = focus.lerp(target.global_position, weight)
	else:
		target = null
		if _directing:
			var weight := 1.0 - exp(-FOLLOW_RATE * delta)
			distance = lerpf(distance, _shot_distance, weight)
			pitch = lerpf(pitch, DIRECTOR_PITCH, weight)
			focus = focus.lerp(_framed(_shot_at), weight)
		if _drifting:
			yaw += DRIFT_RATE * delta
		var move := _key_move()
		if move != Vector3.ZERO and not _panning:
			moved.emit("pan")
		_panning = move != Vector3.ZERO
		if move != Vector3.ZERO:
			var scale_now := distance / 420.0
			focus += move.rotated(Vector3.UP, yaw) * PAN_RATE * scale_now * delta
	_place()


## The free-look keys held down, as a direction in the rig's frame; nothing while a GUI
## control has keyboard focus.
func _key_move() -> Vector3:
	var move := Vector3.ZERO
	if _keys_taken():
		return move
	if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP):
		move.z -= 1.0
	if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN):
		move.z += 1.0
	if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT):
		move.x -= 1.0
	if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT):
		move.x += 1.0
	if Input.is_key_pressed(KEY_E):
		move.y += 1.0
	if Input.is_key_pressed(KEY_Q):
		move.y -= 1.0
	return move


## Whether a GUI control holds keyboard focus, in this viewport or in an embedded window
## open in it (the editor's Load and Save dialogs), so the keys are text, not moves.
func _keys_taken() -> bool:
	var viewport := get_viewport()
	if viewport.gui_get_focus_owner() != null:
		return true
	for window in viewport.get_embedded_subwindows():
		if window.gui_get_focus_owner() != null:
			return true
	return false


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed:
		# A press on the view that no control took gives the keys back to the camera.
		get_viewport().gui_release_focus()
		# A new right-button press starts a new turn, whether or not the last one's release came.
		if event.button_index == MOUSE_BUTTON_RIGHT:
			_turning = false
		if event.button_index == MOUSE_BUTTON_WHEEL_UP:
			moved.emit("zoom")
			zoom_at(event.position, -notches_of(event))
		elif event.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			moved.emit("zoom")
			zoom_at(event.position, notches_of(event))
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_RIGHT:
		_turning = false
	elif event is InputEventMouseMotion and Input.is_mouse_button_pressed(MOUSE_BUTTON_RIGHT):
		if not _turning:
			moved.emit("turn")
		_turning = true
		yaw -= event.relative.x * TURN_RATE
		pitch = clampf(pitch - event.relative.y * TURN_RATE, -1.5, -0.1)


## The window lost focus: a release or a key-up that lands elsewhere is lost, so the next drag or
## key starts a new move, said once, rather than being taken for the old one.
func _notification(what: int) -> void:
	if what == NOTIFICATION_APPLICATION_FOCUS_OUT:
		_turning = false
		_panning = false


## How many notches one wheel event is: its `factor` where the platform reports one, a whole
## notch where it reports none (0).
static func notches_of(event: InputEventMouseButton) -> float:
	return event.factor if event.factor > 0.0 else 1.0


## `notches` of the wheel at the screen point `at`, in by a negative count and out by a positive
## one. With the camera's turn unchanged, moving the focus towards the pivot by the share the
## distance changes keeps the pivot where it is on screen.
func zoom_at(at: Vector2, notches: float) -> void:
	var wanted := clampf(distance * pow(ZOOM_STEP, notches), NEAREST, FARTHEST)
	if target == null or not is_instance_valid(target):
		var pivot := _pivot_at(at)
		focus = pivot + (focus - pivot) * (wanted / distance)
	distance = wanted
	_place()


## What the wheel zooms on at the screen point `at`: the ground the view has there; with none
## there (the sky, or a view not yet whole), the level plane through the focus, where the ray
## meets it over the map; otherwise the focus itself. A cursor just below the horizon meets that
## plane far off the map, and one notch on such a point would throw the focus off it.
func _pivot_at(at: Vector2) -> Vector3:
	var origin := camera.project_ray_origin(at)
	var normal := camera.project_ray_normal(at)
	if ground_under.is_valid():
		var picked: Dictionary = ground_under.call(origin, normal)
		if picked.get("hit", false):
			# On the ray itself, at the ground's depth: the pick is the middle of a voxel, which
			# is off the ray by up to half a voxel, and that would show at the closest zoom.
			return origin + normal * normal.dot(picked["at"] - origin)
	var crossing: Variant = Plane(Vector3.UP, focus).intersects_ray(origin, normal)
	if crossing == null or not _over_the_map(crossing):
		return focus
	return crossing


## Whether `point` is over the map as last framed; nothing is before a map is known.
func _over_the_map(point: Vector3) -> bool:
	return point.x >= 0.0 and point.z >= 0.0 and point.x <= map_extent.x and point.z <= map_extent.z


func _place() -> void:
	if camera == null:
		return
	var back := Vector3(0.0, 0.0, 1.0).rotated(Vector3.RIGHT, pitch).rotated(Vector3.UP, yaw)
	camera.global_position = focus + back * distance
	camera.look_at(focus, Vector3.UP)
