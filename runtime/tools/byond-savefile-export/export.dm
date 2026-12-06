world
	fps = 10
	New()
		..()
		var/input_path = params["input"]
		var/output_path = params["output"]
		if(!istext(input_path) || !length(input_path) || !istext(output_path) || !length(output_path))
			world.log << "usage: -params input=<relative path>&output=<relative path>"
			shutdown()
			return
		var/savefile/source = new(input_path)
		source.ExportText("/", output_path)
		world.log << "exported [input_path] to [output_path]"
		shutdown()
