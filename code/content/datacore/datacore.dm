
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/datacore)
/datum/datacore
	var/name = "datacore" as text
	//For general station crew
	var/list/medical = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	var/list/general = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	var/list/security = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	//For offmap spawns so they can have records accessible by certain things
	var/list/hidden_medical = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	var/list/hidden_general = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	var/list/hidden_security = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)
	//This list tracks characters spawned in the world and cannot be modified in-game. Currently referenced by respawn_character().
	var/list/locked = list() /* ALLOW(instance_list): owned records of the one data core; not static so the ownership accessors reach it through vars */ //: list(/datum/data/record)

CAPABILITIES(/datum/datacore)
	owns_many(nameof(general))
	owns_many(nameof(hidden_general))
	owns_many(nameof(hidden_medical))
	owns_many(nameof(hidden_security))
	owns_many(nameof(locked))
	owns_many(nameof(medical))
	owns_many(nameof(security))
	ref_many(nameof(warrants), /datum/data/record/warrant) // warrants on file (digitalwarrant.dm): a deleted warrant leaves the list


/// An EMP over a record list: each record is scrambled (10/severity) or lost (1%).
/// `security` picks the fields the list's records carry: general records hold sex, age and the
/// physical and mental status, security records only the name and criminal status.
/datum/datacore/proc/emp_scramble(list/records /*: list(/datum/data/record) */, severity as num, security = FALSE as num) as null
	for(var/datum/data/record/R in records)
		if(prob(10 / severity))
			var/choice = security ? pick(1, 4) : pick(1, 2, 3, 5, 6)
			switch(choice)
				if(1)
					R.set_fields_at("name", "[pick(pick(GLOB.first_names_male), pick(GLOB.first_names_female))] [pick(GLOB.last_names)]")
				if(2)
					R.set_fields_at("sex", pick("Male", "Female"))
				if(3)
					R.set_fields_at("age", rand(5, 85))
				if(4)
					R.set_fields_at("criminal", pick("None", "*Arrest*", "Incarcerated", "Parolled", "Released"))
				if(5)
					R.set_fields_at("p_stat", pick("*Unconcious*", "Active", "Physically Unfit"))
					if(GLOB.PDA_Manifest.len)
						GLOB.PDA_Manifest.Cut()
				if(6)
					R.set_fields_at("m_stat", pick("*Insane*", "*Unstable*", "*Watch*", "Stable"))
		else if(prob(1))
			destroyed(R, null, "emp")

/datum/datacore/proc/get_manifest(monochrome as num, OOC as num,snowflake = FALSE as num) as text
	var/list/heads = new()
	var/list/sec = new()
	var/list/eng = new()
	var/list/med = new()
	var/list/sci = new()
	var/list/car = new()
	var/list/pla = new()
	var/list/civ = new()
	var/list/bot /*: list(text = text) */ = new()
	var/list/off = new()
	var/list/misc = new()
	var/list/isactive = new()
	var/dat = {"
	<head><style>
		.manifest {border-collapse:collapse;}
		.manifest td, th {border:1px solid [monochrome?"black":"[OOC?"black; background-color:#272727; color:white":"#DEF; background-color:white; color:black"]"]; padding:.25em}
		.manifest th {height: 2em; [monochrome?"border-top-width: 3px":"background-color: [OOC?"#40628A":"#48C"]; color:white"]}
		.manifest tr.head th { [monochrome?"border-top-width: 1px":"background-color: [OOC?"#013D3B;":"#488;"]"] }
		.manifest td:first-child {text-align:right}
		.manifest tr.alt td {[monochrome?"border-top-width: 2px":"background-color: [OOC?"#373737; color:white":"#DEF"]"]}
	</style></head>
	<table class="manifest" width='350px'>
	[snowflake?"<tr><th colspan=3 style = \"background-color: #026e6a\"><b>Online players:</b> [TGS_CLIENT_COUNT]</th></tr><tr><th colspan=3 style = \"background-color: #027a76\"><b>Crew members:</b> [length(GLOB.data_core.general)]</th></tr><tr class='head'>":""]
	<tr class='head'><th>Name</th><th>Rank</th><th>Activity</th></tr>
	"} //Also a fluffstation edit with the snowflake stuff on line 43
	var/even = 0
	// sort mobs
	for(var/datum/data/record/t in GLOB.data_core.general)
		var/name = t.fields["name"]
		var/rank = t.fields["rank"]
		var/real_rank = make_list_rank(t.fields["real_rank"])

		if(OOC)
			var/active = 0
			for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
				if(M.real_name == name && M.client && M.client.inactivity <= 10 MINUTES)
					active = 1
					break
			isactive[name] = active ? "Active" : "Inactive"
		else
			isactive[name] = t.fields["p_stat"]
			//to_world("[name]: [rank]")
			//cael - to prevent multiple appearances of a player/job combination, add a continue after each line
		var/department = 0
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_COMMAND))
			heads[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_SECURITY))
			sec[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_ENGINEERING))
			eng[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_MEDICAL))
			med[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_RESEARCH))
			sci[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_CARGO))
			car[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_PLANET))
			pla[name] = rank
			department = 1
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_CIVILIAN))
			civ[name] = rank
			department = 1
		if(!department && !(name in heads))
			misc[name] = rank

	//For the offmap spawns
	if(OOC)
		for(var/datum/data/record/t in hidden_general)
			var/name = t.fields["name"]
			var/rank = t.fields["rank"]
			var/real_rank = make_list_rank(t.fields["real_rank"])

			var/active = 0
			for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
				if(M.real_name == name && M.client && M.client.inactivity <= 10 MINUTES)
					active = 1
					break
			isactive[name] = active ? "Active" : "Inactive"

			var/datum/job/J = SSjob.get_job(real_rank)
			if(J?.offmap_spawn)
				off[name] = rank

	// Synthetics don't have actual records, so we will pull them from here.
	for(var/mob/living/silicon/ai/ai in REGISTRY_MEMBERS(REGISTRY_MOBS))
		bot[ai.name] = "Artificial Intelligence"

	for(var/mob/living/silicon/robot/robot in REGISTRY_MEMBERS(REGISTRY_MOBS))
		// No combat/syndicate cyborgs, no drones, and no AI shells.
		if(!robot.scrambledcodes && !robot.shell && !(robot.module && robot.module.hide_on_manifest()))
			bot[robot.name] = "[robot.modtype] [robot.braintype]"


	if(heads.len > 0)
		dat += "<tr><th colspan=3>Heads</th></tr>"
		for(name in heads)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[heads[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(sec.len > 0)
		dat += "<tr><th colspan=3>Security</th></tr>"
		for(name in sec)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[sec[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(eng.len > 0)
		dat += "<tr><th colspan=3>Engineering</th></tr>"
		for(name in eng)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[eng[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(med.len > 0)
		dat += "<tr><th colspan=3>Medical</th></tr>"
		for(name in med)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[med[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(sci.len > 0)
		dat += "<tr><th colspan=3>Science</th></tr>"
		for(name in sci)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[sci[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(car.len > 0)
		dat += "<tr><th colspan=3>Cargo</th></tr>"
		for(name in car)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[car[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(pla.len > 0)
		dat += "<tr><th colspan=3>Exploration</th></tr>"
		for(name in pla)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[pla[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	if(civ.len > 0)
		dat += "<tr><th colspan=3>Civilian</th></tr>"
		for(name in civ)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[civ[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	// in case somebody is insane and added them to the manifest, why not
	if(bot.len > 0)
		dat += "<tr><th colspan=3>Silicon</th></tr>"
		for(name in bot)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[bot[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	// offmap spawners
	if(off.len > 0)
		dat += "<tr><th colspan=3>Offmap Spawns</th></tr>"
		for(name in off)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[off[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even
	// misc guys
	if(misc.len > 0)
		dat += "<tr><th colspan=3>Miscellaneous</th></tr>"
		for(name in misc)
			dat += "<tr[even ? " class='alt'" : ""]><td>[name]</td><td>[misc[name]]</td><td>[isactive[name]]</td></tr>"
			even = !even

	dat += "</table>"
	dat = replacetext(dat, "\n", "") // so it can be placed on paper correctly
	dat = replacetext(dat, "\t", "")
	return dat

/*
We can't just insert in HTML into the nanoUI so we need the raw data to play with.
Instead of creating this list over and over when someone leaves their PDA open to the page
we'll only update it when it changes.  The PDA_Manifest global list is zeroed out upon any change
using /datum/datacore/proc/manifest_inject( ), or manifest_insert( )
*/

GLOBAL_LIST_EMPTY(PDA_Manifest) //: list(record(cat = text, elems = list(record(name = text, rank = text, active = text|null))))

/datum/datacore/proc/get_manifest_list() as null
	if(GLOB.PDA_Manifest.len)
		return
	var/list/heads = list()
	var/list/sec = list()
	var/list/eng = list()
	var/list/med = list()
	var/list/sci = list()
	var/list/car = list()
	var/list/pla = list() // Planetside crew: Explorers, Pilots, S&S
	var/list/civ = list()
	var/list/bot = list()
	var/list/misc = list()
	for(var/datum/data/record/t in GLOB.data_core.general)
		var/name = sanitize(t.fields["name"])
		var/rank = sanitize(t.fields["rank"])
		var/real_rank = make_list_rank(t.fields["real_rank"])

		var/isactive = t.fields["p_stat"]
		var/department = 0
		var/depthead = 0 			// Department Heads will be placed at the top of their lists.
		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_COMMAND))
			heads[++heads.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			depthead = 1
			if(rank==JOB_SITE_MANAGER && heads.len != 1)
				heads.Swap(1,heads.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_SECURITY))
			sec[++sec.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && sec.len != 1)
				sec.Swap(1,sec.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_ENGINEERING))
			eng[++eng.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && eng.len != 1)
				eng.Swap(1,eng.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_MEDICAL))
			med[++med.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && med.len != 1)
				med.Swap(1,med.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_RESEARCH))
			sci[++sci.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && sci.len != 1)
				sci.Swap(1,sci.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_PLANET))
			pla[++pla.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_CARGO))
			car[++car.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && car.len != 1)
				car.Swap(1,car.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_CIVILIAN))
			civ[++civ.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1
			if(depthead && civ.len != 1)
				civ.Swap(1,civ.len)

		if(SSjob.is_job_in_department(real_rank, DEPARTMENT_SYNTHETIC))
			bot[++bot.len] = list("name" = name, "rank" = rank, "active" = isactive)
			department = 1

		if(!department && !(name in heads))
			misc[++misc.len] = list("name" = name, "rank" = rank, "active" = isactive)

	// Synthetics don't have actual records, so we will pull them from here.
	// Synths don't have records, which is the means by which isactive is retrieved, so I'm hardcoding it to active, don't really have any better means
	for(var/mob/living/silicon/ai/ai in REGISTRY_MEMBERS(REGISTRY_MOBS))
		bot[++bot.len] = list("name" = ai.real_name, "rank" = "Artificial Intelligence", "active" = "Active")

	for(var/mob/living/silicon/robot/robot in REGISTRY_MEMBERS(REGISTRY_MOBS))
		// No combat/syndicate cyborgs, no drones, and no AI shells.
		if(robot.scrambledcodes || robot.shell || (robot.module && robot.module.hide_on_manifest()))
			continue

		bot[++bot.len] = list("name" = robot.real_name, "rank" = "[robot.modtype] [robot.braintype]", "active" = "Active")


	GLOB.PDA_Manifest = list(
		list("cat" = "Command", "elems" = heads),
		list("cat" = "Security", "elems" = sec),
		list("cat" = "Engineering", "elems" = eng),
		list("cat" = "Medical", "elems" = med),
		list("cat" = "Science", "elems" = sci),
		list("cat" = "Cargo", "elems" = car),
		list("cat" = "Exploration", "elems" = pla),
		list("cat" = "Civilian", "elems" = civ),
		list("cat" = "Silicon", "elems" = bot),
		list("cat" = "Miscellaneous", "elems" = misc)
		)
	return

/datum/datacore/proc/manifest() as null
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		manifest_inject(H)

/datum/datacore/proc/manifest_modify(name as text, assignment as text, rank as text) as null
	ResetPDAManifest()
	var/datum/data/record/foundrecord
	var/real_title = assignment

	for(var/datum/data/record/t in GLOB.data_core.general)
		if (t)
			if(t.fields["name"] == name)
				foundrecord = t
				break

	var/list/all_jobs /*: list(/datum/job) */ = get_job_datums()

	for(var/datum/job/J in all_jobs)
		if(J.title == rank)					//If we have a rank, just default to using that.
			real_title = rank
			break
		else if(J.title == assignment)
			real_title = assignment
			break
		else
			var/list/alttitles /*: list(text) */ = get_alternate_titles(J.title)
			if(assignment in alttitles)
				real_title = J.title
				break

	if(foundrecord)
		foundrecord.set_fields_at("rank", assignment)
		foundrecord.set_fields_at("real_rank", real_title)

/datum/datacore/proc/manifest_inject(mob/living/carbon/human/H) as null
	if(H.mind && !SSantag.player_is_antag(H.mind, only_offstation_roles = 1))
		var/assignment = GetAssignment(H)
		var/hidden
		var/datum/job/J = SSjob.get_job(H.mind.assigned_role)
		hidden = J?.offmap_spawn

		var/stage_started = TICK_USAGE_REAL
		H.ImmediateOverlayUpdate()
		var/overlay_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stage_started)

		var/id = generate_record_id()
		//General Record
		stage_started = TICK_USAGE_REAL
		var/datum/data/record/G = CreateGeneralRecord(H, id, hidden)
		G.set_fields_at("name", H.real_name)
		G.set_fields_at("real_rank", H.mind.assigned_role)
		G.set_fields_at("rank", assignment)
		G.set_fields_at("age", H.bio.age)
		G.set_fields_at("languages", list2text(H.languages,", "))
		if(H.get_FBP_type())
			G.set_fields_at("brain_type", H.get_FBP_type())
		else
			G.set_fields_at("brain_type", "Organic")
		G.set_fields_at("fingerprint", md5(H.dna.GetUniIdentity()))
		G.set_fields_at("p_stat", "Active")
		G.set_fields_at("m_stat", "Stable")
		G.set_fields_at("sex", gender2text(H.gender))
		if(H.species.name == SPECIES_HANNER)
			G.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species]" : H.species.name]")
		else
			G.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species] ([H.species.name])" : H.species.name]")
		G.set_fields_at("home_system", H.bio.home_system)
		G.set_fields_at("birthplace", H.bio.birthplace)
		G.set_fields_at("citizenship", H.bio.citizenship)
		G.set_fields_at("faction", H.bio.personal_faction)
		G.set_fields_at("religion", H.bio.religion)
		if(H.bio.gen_record && !jobban_isbanned(H, "Records"))
			G.set_fields_at("notes", H.bio.gen_record)

		var/general_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stage_started)
		stage_started = TICK_USAGE_REAL
		//Medical Record
		var/datum/data/record/M = CreateMedicalRecord(H.real_name, id, hidden)
		if(H.species.name == SPECIES_HANNER)
			M.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species]" : H.species.name]")
		else
			M.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species] ([H.species.name])" : H.species.name]")
		M.set_fields_at("b_type", H.dna ? H.dna.b_type : DEFAULT_BLOOD_TYPE)
		M.set_fields_at("blood_reagent", H.dna.blood_reagents)
		M.set_fields_at("blood_color", H.dna.blood_color)
		M.set_fields_at("b_dna", H.dna.unique_enzymes)
		M.set_fields_at("id_gender", gender2text(H.identifying_gender))
		if(H.get_FBP_type())
			M.set_fields_at("brain_type", H.get_FBP_type())
		else
			M.set_fields_at("brain_type", "Organic")
		if(H.bio.med_record && !jobban_isbanned(H, "Records"))
			M.set_fields_at("notes", H.bio.med_record)

		//Security Record
		var/datum/data/record/S = CreateSecurityRecord(H.real_name, id, hidden)
		if(H.species.name == SPECIES_HANNER)
			S.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species]" : H.species.name]")
		else
			S.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species] ([H.species.name])" : H.species.name]")
		if(H.get_FBP_type())
			S.set_fields_at("brain_type", H.get_FBP_type())
		else
			S.set_fields_at("brain_type", "Organic")
		if(H.bio.sec_record && !jobban_isbanned(H, "Records"))
			S.set_fields_at("notes", H.bio.sec_record)

		//Locked Record
		var/datum/data/record/L = new()
		L.set_fields_at("id", md5("[H.real_name][H.mind.assigned_role]"))
		L.set_fields_at("name", H.real_name)
		L.set_fields_at("rank", H.mind.assigned_role)
		L.set_fields_at("age", H.bio.age)
		L.set_fields_at("languages", list2text(H.languages,", "))
		L.set_fields_at("fingerprint", md5(H.dna.GetUniIdentity()))
		L.set_fields_at("sex", gender2text(H.gender))
		L.set_fields_at("id_gender", gender2text(H.identifying_gender))
		if(H.get_FBP_type())
			L.set_fields_at("brain_type", H.get_FBP_type())
		else
			L.set_fields_at("brain_type", "Organic")
		L.set_fields_at("b_type", H.dna ? H.dna.b_type : DEFAULT_BLOOD_TYPE)
		L.set_fields_at("b_dna", H.dna.unique_enzymes)
		L.set_fields_at("enzymes", H.dna.SE) // Used in respawning
		L.set_fields_at("identity", H.dna.UI) // "
		if(H.species.name == SPECIES_HANNER)
			L.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species]" : H.species.name]")
		else
			L.set_fields_at("species", "[H.bio.custom_species ? "[H.bio.custom_species] ([H.species.name])" : H.species.name]")
		L.set_fields_at("home_system", H.bio.home_system)
		L.set_fields_at("birthplace", H.bio.birthplace)
		L.set_fields_at("citizenship", H.bio.citizenship)
		L.set_fields_at("faction", H.bio.personal_faction)
		L.set_fields_at("religion", H.bio.religion)
		L.set_fields_at("antagfac", H.bio.antag_faction)
		L.set_fields_at("antagvis", H.bio.antag_vis)
		L.set_fields_at("offmap", hidden)
		if(H.bio.exploit_record && !jobban_isbanned(H, "Records"))
			L.set_fields_at("exploit_record", H.bio.exploit_record)
		else
			L.set_fields_at("exploit_record", "No additional information acquired.")
		rel_add(src, nameof(locked), L) // the data core made this record and holds it
		log_world("MANIFEST_RECORD: [H.real_name]: overlays [round(overlay_ms, 0.1)] ms, general record [round(general_ms, 0.1)] ms (its photos are enqueued with the portrait cache: translated and drawn off the tick, the no-image picture until they land), medical, security and locked records [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - stage_started), 0.1)] ms")
	return

/proc/generate_record_id() as num|text
	return add_zero(num2hex(rand(1, 65535), 5), 4)	//no point generating higher numbers because of the limitations of num2hex

/// The person's portraits are only enqueued here (G.request_photos(): the portrait cache translates the look a layer per job step and renders it off the
/// tick); the record holds the no-image picture until each lands.
/datum/datacore/proc/CreateGeneralRecord(mob/living/carbon/human/H, id as text, hidden as num) as /datum/data/record
	ResetPDAManifest()
	// Sending null things through browse_rsc() makes a runtime and breaks the console trying to view the record: the no-image picture stands
	// until the person's own portraits land (request_photos()).
	var/static/no_image_b64
	var/icon/front = icon('html/images/no_image32.png')
	var/icon/side = icon('html/images/no_image32.png')
	if(!no_image_b64)
		no_image_b64 = "'data:image/png;base64,[icon2base64(front)]'"

	if(!id)
		id = text("[]", add_zero(num2hex(rand(1, 65536), 5), 4))
	var/datum/data/record/G = new /datum/data/record()
	G.set_name("Employee Record #[id]")
	G.set_fields_at("name", "New Record")
	G.set_fields_at("id", id)
	G.set_fields_at("rank", "Unassigned")
	G.set_fields_at("real_rank", "Unassigned")
	G.set_fields_at("sex", "Unknown")
	G.set_fields_at("age", "Unknown")
	G.set_fields_at("languages", "Unknown")
	G.set_fields_at("brain_type", "Unknown")
	G.set_fields_at("fingerprint", "Unknown")
	G.set_fields_at("p_stat", "Active")
	G.set_fields_at("m_stat", "Stable")
	G.set_fields_at("species", SPECIES_HUMAN)
	G.set_fields_at("home_system", "Unknown")
	G.set_fields_at("birthplace", "Unknown")
	G.set_fields_at("citizenship", "Unknown")
	G.set_fields_at("faction", "Unknown")
	G.set_fields_at("religion", "Unknown")
	G.set_fields_at("photo_front", front)
	G.set_fields_at("photo_side", side)
	G.set_fields_at("photo-south", no_image_b64)
	G.set_fields_at("photo-west", no_image_b64)
	G.set_fields_at("notes", "No notes found.")
	if(H)
		G.request_photos(H)
	if(hidden)
		rel_add(src, nameof(hidden_general), G)
	else
		rel_add(src, nameof(general), G)
		SSjob.update_limit(JOB_ANOMALY, general.len)

	return G

/datum/datacore/proc/CreateSecurityRecord(name as text, id as num|text, hidden as num) as /datum/data/record
	ResetPDAManifest()
	var/datum/data/record/R = new /datum/data/record()
	R.set_name("Security Record #[id]")
	R.set_fields_at("name", name)
	R.set_fields_at("species", SPECIES_HUMAN)
	R.set_fields_at("id", id)
	R.set_fields_at("brain_type", "Unknown")
	R.set_fields_at("criminal", "None")
	R.set_fields_at("mi_crim", "None")
	R.set_fields_at("mi_crim_d", "No minor crime convictions.")
	R.set_fields_at("ma_crim", "None")
	R.set_fields_at("ma_crim_d", "No major crime convictions.")
	R.set_fields_at("notes", "No notes.")
	if(hidden)
		rel_add(src, nameof(hidden_security), R)
	else
		rel_add(src, nameof(security), R)

	return R

/datum/datacore/proc/CreateMedicalRecord(name as text, id as num|text, hidden as num) as /datum/data/record
	ResetPDAManifest()
	var/datum/data/record/M = new()
	M.set_name("Medical Record #[id]")
	M.set_fields_at("id", id)
	M.set_fields_at("name", name)
	M.set_fields_at("species", SPECIES_HUMAN)
	M.set_fields_at("b_type", "AB+")
	M.set_fields_at("b_dna", md5(name))
	M.set_fields_at("id_gender", "Unknown")
	M.set_fields_at("brain_type", "Unknown")
	M.set_fields_at("mi_dis", "None")
	M.set_fields_at("mi_dis_d", "No minor disabilities have been declared.")
	M.set_fields_at("ma_dis", "None")
	M.set_fields_at("ma_dis_d", "No major disabilities have been diagnosed.")
	M.set_fields_at("alg", "None")
	M.set_fields_at("alg_d", "No allergies have been detected in this patient.")
	M.set_fields_at("cdi", "None")
	M.set_fields_at("cdi_d", "No diseases have been diagnosed at the moment.")
	M.set_fields_at("notes", "No notes found.")
	if(hidden)
		rel_add(src, nameof(hidden_medical), M)
	else
		rel_add(src, nameof(medical), M)

	return M

/datum/datacore/proc/ResetPDAManifest() as null
	if(GLOB.PDA_Manifest.len)
		GLOB.PDA_Manifest.Cut()

/proc/find_general_record(field as text, value as text) as /datum/data/record
	return find_record(field, value, GLOB.data_core.general)

/proc/find_medical_record(field as text, value) as /datum/data/record
	return find_record(field, value, GLOB.data_core.medical)

/proc/find_security_record(field as text, value as text) as /datum/data/record
	return find_record(field, value, GLOB.data_core.security)

/proc/find_record(field as text, value as text, list/L /*: list(/datum/data/record) */) as /datum/data/record
	for(var/datum/data/record/R in L)
		if(R.fields[field] == value)
			return R

/proc/GetAssignment(mob/living/carbon/human/H) as text
	if(H.mind.role_alt_title)
		return H.mind.role_alt_title
	else if(H.mind.assigned_role)
		return H.mind.assigned_role
	else if(H.job)
		return H.job
	else
		return "Unassigned"

/hook/startup/proc/createDatacore() as num
	GLOB.data_core = new /datum/datacore()
	return 1
