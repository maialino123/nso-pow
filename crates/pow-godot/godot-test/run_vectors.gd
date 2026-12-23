# Headless test of the shipped extension: the pinned pow-v1 vectors through
# PowSolver, the tier table, and the node's lifecycle rules.
# Run through scripts/run-godot-test.sh; the last line is `POW_GODOT: PASS n=<cases>`.
extends SceneTree

const FAIL_BUSY := 101
const FAIL_BAD_CHALLENGE := 102
const FAIL_NOT_IN_TREE := 105

var checked := 0
var vectors_dir := ""


func _initialize() -> void:
	_run()


func _fail(what: String) -> void:
	print("POW_GODOT: FAIL " + what)
	quit(1)


func _hex(text: String) -> PackedByteArray:
	return text.hex_decode()


# The 8-byte solution is a big-endian nonce; these are small.
func _be64(bytes: PackedByteArray) -> int:
	var value := 0
	for b in bytes:
		value = (value << 8) | b
	return value


func _read_json(path: String) -> Variant:
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		return null
	return JSON.parse_string(file.get_as_text())


# The challenge half of verify steps 1 to 4, written from pow-v1 section 7.
func _challenge_reject(challenge: PackedByteArray) -> int:
	if challenge.size() < 3:
		return 1
	if challenge[0] != 1 or challenge[1] != 1 or challenge[2] != 0:
		return 2
	return 0 if challenge.size() == 50 else 1


# A node in the tree whose signals are recorded in `events`.
func _node(events: Array) -> Node:
	var node: Node = ClassDB.instantiate("PowSolver")
	node.solved.connect(func(solution: PackedByteArray): events.append(["solved", solution]))
	node.cancelled.connect(func(): events.append(["cancelled"]))
	node.failed.connect(func(reason: int, code: int): events.append(["failed", reason, code]))
	root.add_child(node)
	return node


func _wait_event(events: Array, previous: int, limit_ms: int = 30000) -> Array:
	var start := Time.get_ticks_msec()
	while events.size() == previous and Time.get_ticks_msec() - start < limit_ms:
		await process_frame
	return events[previous] if events.size() > previous else []


func _hard(challenge: PackedByteArray) -> PackedByteArray:
	var hard := challenge.duplicate()
	hard[3] = 255
	return hard


func _run() -> void:
	await process_frame
	if not ClassDB.class_exists("PowSolver"):
		_fail("PowSolver is not registered; the extension did not load")
		return
	vectors_dir = ProjectSettings.globalize_path("res://").path_join("../../../vectors")
	var pin := FileAccess.get_file_as_string(vectors_dir.path_join("pow-v1-vectors.json.sha256"))
	var digest := FileAccess.get_sha256(vectors_dir.path_join("pow-v1-vectors.json"))
	if pin.length() != 65 or pin.substr(64) != "\n" or pin.substr(0, 64) != digest:
		_fail("vector pin")
		return
	var doc: Variant = _read_json(vectors_dir.path_join("pow-v1-vectors.json"))
	if doc == null or doc["format"] != 1 or doc["spec"] != "pow-v1":
		_fail("vector file")
		return
	checked += 1

	var tiers: Variant = _read_json(ProjectSettings.globalize_path("res://").path_join("../../../tiers/pow-v1-tiers.json"))
	var table: Dictionary = _tier_table()
	if tiers == null or table.is_empty() or table["tier1_base_bits"] != int(tiers["tier1_base_bits"]) \
			or table["tier1_max_bits"] != int(tiers["tier1_max_bits"]) \
			or table["tier2_bits"] != int(tiers["tier2_bits"]) \
			or table["ladder_span"] != int(tiers["ladder_span"]) \
			or table["origin"] != tiers["origin"]:
		_fail("tier table differs from tiers/pow-v1-tiers.json")
		return
	if not String(table["origin"]).contains("phone calibration pending"):
		_fail("tier table origin label")
		return
	checked += 1

	var events: Array = []
	var solver := _node(events)
	await process_frame
	for c in doc["cases"]:
		if c["op"] != "verify":
			continue
		var challenge := _hex(c["challenge"])
		var want := _challenge_reject(challenge)
		var before := events.size()
		if want != 0:
			solver.solve(challenge)
			var ev: Array = events[before] if events.size() > before else []
			if ev.size() != 3 or ev[0] != "failed" or ev[1] != FAIL_BAD_CHALLENGE or ev[2] != want:
				_fail(c["id"] + ": challenge reject")
				return
			checked += 1
			continue
		var expect: Dictionary = c["expect"]
		var is_ok := expect.has("ok")
		if not (is_ok or int(expect.get("code", 0)) == 7) or challenge[3] > 20:
			continue
		solver.solve(challenge)
		var event: Array = await _wait_event(events, before)
		if event.is_empty() or event[0] != "solved":
			_fail(c["id"] + ": no solution")
			return
		var solution: PackedByteArray = event[1]
		var theirs: PackedByteArray = _hex(c["solution"])
		if is_ok:
			# The solver returns the first nonce from 0; the vector's nonce is that
			# one, except in the case that picks a nonce with exactly `bits` zero bits.
			if "exactly" not in String(c["id"]) and solution != theirs:
				_fail(c["id"] + ": solution differs from the vector")
				return
			if "exactly" in String(c["id"]) and _be64(solution) > _be64(theirs):
				_fail(c["id"] + ": solution is not the first nonce")
				return
		else:
			if solution == theirs:
				_fail(c["id"] + ": the vector's unmet solution was produced")
				return
		checked += 1
	solver.queue_free()

	if not await _lifecycle(doc):
		return
	print("POW_GODOT: PASS n=%d" % checked)
	quit(0)


func _tier_table() -> Dictionary:
	var probe: Node = ClassDB.instantiate("PowSolver")
	var table: Dictionary = probe.tier_table()
	probe.free()
	return table


func _first_challenge(doc: Variant) -> PackedByteArray:
	for c in doc["cases"]:
		if c["op"] == "verify" and c["expect"].has("ok"):
			return _hex(c["challenge"])
	return PackedByteArray()


func _lifecycle(doc: Variant) -> bool:
	var easy := _first_challenge(doc)
	var hard := _hard(easy)
	var events: Array = []

	# Busy: a second solve is refused and the running one is untouched; cancel
	# works; solve right after cancel still answers busy until `cancelled`.
	var node := _node(events)
	await process_frame
	node.solve(hard)
	if not node.is_solving():
		_fail("is_solving after solve")
		return false
	node.solve(hard)
	if events != [["failed", FAIL_BUSY, 0]]:
		_fail("second solve while running: %s" % [events])
		return false
	node.cancel()
	node.solve(hard)
	if events.size() != 2 or events[1] != ["failed", FAIL_BUSY, 0]:
		_fail("solve right after cancel: %s" % [events])
		return false
	var event: Array = await _wait_event(events, 2)
	if event != ["cancelled"] or node.is_solving():
		_fail("cancel did not end in a cancelled signal: %s" % [event])
		return false
	checked += 1

	# A node that is not in the tree refuses.
	var loose: Node = ClassDB.instantiate("PowSolver")
	var loose_events: Array = []
	loose.failed.connect(func(reason: int, code: int): loose_events.append([reason, code]))
	loose.solve(easy)
	if loose_events != [[FAIL_NOT_IN_TREE, 0]]:
		_fail("solve outside the tree: %s" % [loose_events])
		return false
	loose.free()
	checked += 1

	# A handler may call back into the node: solve and cancel from `solved`,
	# queue_free from `cancelled`.
	var reentrant_events: Array = []
	var reentrant := _node(reentrant_events)
	await process_frame
	var calls := []
	reentrant.solved.connect(func(_solution: PackedByteArray):
		calls.append("solved")
		reentrant.solve(hard)
		reentrant.cancel()
	)
	reentrant.cancelled.connect(func():
		calls.append("cancelled")
		reentrant.queue_free()
	)
	reentrant.solve(easy)
	var waited := 0
	while is_instance_valid(reentrant) and waited < 30000:
		await process_frame
		waited += 1
	if calls != ["solved", "cancelled"] or is_instance_valid(reentrant):
		_fail("re-entrant handlers: %s" % [calls])
		return false
	checked += 1

	# A paused tree still delivers the result.
	var paused_events: Array = []
	var paused_node := _node(paused_events)
	await process_frame
	paused = true
	paused_node.solve(easy)
	event = await _wait_event(paused_events, 0)
	paused = false
	if event.is_empty() or event[0] != "solved":
		_fail("solve in a paused tree")
		return false
	paused_node.queue_free()
	checked += 1

	# Leaving the tree cancels the solve; re-entering delivers `cancelled`.
	var exit_events: Array = []
	var exit_node := _node(exit_events)
	await process_frame
	exit_node.solve(hard)
	root.remove_child(exit_node)
	root.add_child(exit_node)
	event = await _wait_event(exit_events, 0)
	if event != ["cancelled"]:
		_fail("exit_tree did not cancel: %s" % [event])
		return false
	exit_node.queue_free()
	checked += 1

	# Freeing solving nodes joins their threads promptly and leaves nothing behind.
	var start := Time.get_ticks_usec()
	for i in 50:
		var victim: Node = ClassDB.instantiate("PowSolver")
		root.add_child(victim)
		victim.solve(hard)
		victim.free()
	var elapsed_ms := (Time.get_ticks_usec() - start) / 1000.0
	if elapsed_ms > 5000.0:
		_fail("freeing 50 solving nodes took %.1f ms" % elapsed_ms)
		return false
	print("POW_GODOT: freed 50 solving nodes in %.1f ms" % elapsed_ms)
	checked += 1
	return true
