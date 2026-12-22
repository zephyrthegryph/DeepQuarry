/// Only player discoveries persist. Static species are reinstalled by SSair.
/// Never save numeric species ids or native selection handles between worlds.
/datum/persistent/gas_discoveries
	name = "gas_discoveries"
	var/load_failed = FALSE as num

/datum/persistent/gas_discoveries/load_saved()
	if(CONFIG_GET(flag/persistence_disabled) || !fexists(filename))
		return
	var/list/records = safe_json_decode(file2text(filename))
	if(!islist(records))
		load_failed = TRUE
		log_world("CHEM: invalid gas discovery archive [filename], retaining the original")
		return
	var/restored = 0
	for(var/record in records)
		if(!islist(record) || !length(record["recipe"]) || isnull(restore_gas_definition(record)))
			load_failed = TRUE
			continue
		restored++
	if(restored)
		SSair?.refresh_matter_recipes()
	log_world("CHEM: restored [restored] of [length(records)] gas discoveries. Archive write disabled: [load_failed]")

/datum/persistent/gas_discoveries/Shutdown()
	if(CONFIG_GET(flag/persistence_disabled) || load_failed)
		return
	var/list/records = list()
	for(var/key in gas_discoveries())
		records += list(gas_definition(key))
	if(length(records))
		rustg_file_write(json_encode(records), filename)
