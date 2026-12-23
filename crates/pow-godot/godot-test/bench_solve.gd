# BLAKE3 solve rate through the extension (nonces tried over wall time, 20-bit
# challenges, so the main loop's polling latency is included) and the measured
# wait of freeing a node whose worker is mid-solve. Prints one `POW_GODOT_BENCH`
# JSON line. Run through scripts/bench-bindings.sh.
extends SceneTree

const SOLVES := 24
const FREES := 40


func _initialize() -> void:
	_run()


func _be64(bytes: PackedByteArray) -> int:
	var value := 0
	for b in bytes:
		value = (value << 8) | b
	return value


func _run() -> void:
	await process_frame
	var vectors := ProjectSettings.globalize_path("res://").path_join("../../../vectors/pow-v1-vectors.json")
	var doc: Variant = JSON.parse_string(FileAccess.get_file_as_string(vectors))
	var base := PackedByteArray()
	for c in doc["cases"]:
		if c["op"] == "verify" and c["expect"].has("ok"):
			base = String(c["challenge"]).hex_decode()
			break
	var node: Node = ClassDB.instantiate("PowSolver")
	var events: Array = []
	node.solved.connect(func(solution: PackedByteArray): events.append(solution))
	root.add_child(node)
	await process_frame

	var tried := 0
	var start := Time.get_ticks_usec()
	for i in SOLVES:
		var challenge := base.duplicate()
		challenge[3] = 20
		challenge[10] = i  # a different salt byte per challenge
		challenge[11] = 0x5A
		var before := events.size()
		node.solve(challenge)
		while events.size() == before:
			await process_frame
		tried += _be64(events[before]) + 1
	var elapsed := (Time.get_ticks_usec() - start) / 1e6
	var rate := tried / elapsed / 1e6

	var hard := base.duplicate()
	hard[3] = 255
	var waits: Array = []
	for i in FREES:
		var victim: Node = ClassDB.instantiate("PowSolver")
		root.add_child(victim)
		await process_frame
		victim.solve(hard)
		var t0 := Time.get_ticks_msec()
		while Time.get_ticks_msec() - t0 < 20:
			await process_frame  # let the worker get into a batch
		var f0 := Time.get_ticks_usec()
		victim.free()
		waits.append(Time.get_ticks_usec() - f0)
	waits.sort()
	print("POW_GODOT_BENCH " + JSON.stringify({
		"runtime": Engine.get_version_info()["string"],
		"solve_rate": {
			"unit": "million hashes per second, nonces tried over wall time of 20-bit solves, includes main-loop polling",
			"solves": SOLVES,
			"nonces_tried": tried,
			"seconds": elapsed,
			"million_hashes_per_second": rate,
		},
		"free_wait_us": {
			"unit": "microseconds to free a node whose worker is mid-solve (join on drop)",
			"samples": FREES,
			"p50": waits[FREES / 2],
			"p99": waits[int(FREES * 0.99)],
			"max": waits[FREES - 1],
		},
	}))
	quit(0)
