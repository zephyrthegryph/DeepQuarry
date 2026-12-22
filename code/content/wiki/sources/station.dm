// The wiki's station source: the departments and their jobs (from the job system's department and job datums), the station's operating
// manuals (the /obj/item/book/manual texts, filed by GLOB.wiki_manual_sections). Nothing here is written out: it is the game's own text,
// converted from HTML to wiki markup once (wiki_html_markup()). The setting's lore is written text now (pages/lore.dm and the Lore READMEs).

/proc/wiki_dept_id(name as text) as text
	return "dept/[ckey(name)]"

/proc/wiki_job_id(title as text) as text
	return "job/[ckey(title)]"

/// Manual type -> the section it is filed in. A manual not listed is filed under Departments/Civilian/Manuals.
GLOBAL_LIST_INIT(wiki_manual_sections, list( //: list(path = text)
	/obj/item/book/manual/engineering_particle_accelerator = "Departments/Engineering/Manuals",
	/obj/item/book/manual/supermatter_engine = "Departments/Engineering/Manuals",
	/obj/item/book/manual/tesla_engine = "Departments/Engineering/Manuals",
	/obj/item/book/manual/engineering_singularity_safety = "Departments/Engineering/Manuals",
	/obj/item/book/manual/atmospipes = "Departments/Engineering/Manuals",
	/obj/item/book/manual/evaguide = "Departments/Engineering/Manuals",
	/obj/item/book/manual/rotary_electric_generator = "Departments/Engineering/Manuals",
	/obj/item/book/manual/research_and_development = "Departments/Research/Manuals",
	/obj/item/book/manual/robotics_cyborgs = "Departments/Research/Manuals",
	/obj/item/book/manual/ripley_build_and_repair = "Departments/Research/Manuals",
	/obj/item/book/manual/synthetic_life = "Departments/Research/Manuals",
	/obj/item/book/manual/medical_cloning = "Departments/Medical/Manuals",
	/obj/item/book/manual/hydroponics_pod_people = "Departments/Civilian/Manuals",
	/obj/item/book/manual/barman_recipes = "Departments/Civilian/Manuals",
	/obj/item/book/manual/cook_guide = "Departments/Civilian/Manuals",
	/obj/item/book/manual/bar_guide = "Departments/Civilian/Manuals",
))

/// Manuals not filed: an antagonist's handbook, and the old recipe book whose recipes no longer match the kitchen (each dish's catalogue page has its real recipe).
GLOBAL_LIST_INIT(wiki_manual_excluded, list(/obj/item/book/manual/nuclear, /obj/item/book/manual/chef_recipes)) //: list(path)

/// HTML (a manual's dat) to wiki markup: headings, list items and paragraphs kept, every other tag dropped, entities decoded.
/proc/wiki_html_markup(html as text) as text
	var/text = "[html]"
	for(var/tag in list("style", "script", "head"))
		text = replacetext(text, regex("<[tag]\[^>]*>\[\\s\\S]*?</[tag]>", "gi"), "")
	text = replacetext(text, regex(@"\s*\n\s*", "g"), " ")
	text = replacetext(text, regex(@"<h[1-6][^>]*>", "gi"), "\n\n## ")
	text = replacetext(text, regex(@"</h[1-6]>", "gi"), "\n\n")
	text = replacetext(text, regex(@"<li[^>]*>", "gi"), "\n- ")
	text = replacetext(text, regex(@"</li>|</ul>|</ol>|<ul[^>]*>|<ol[^>]*>", "gi"), "\n")
	text = replacetext(text, regex(@"<br\s*/?>", "gi"), "\n\n")
	text = replacetext(text, regex(@"</?p[^>]*>|</?div[^>]*>|<hr[^>]*>|</?tr[^>]*>", "gi"), "\n\n")
	text = replacetext(text, regex(@"<[^>]+>", "g"), "")
	text = html_decode(text)
	text = replacetext(text, regex(@"\n{3,}", "g"), "\n\n")
	return trimtext(text)

// ---- departments and jobs ----

/proc/wiki_source_station(list/index /*: list(text = list(text = json|path|/proc|/icon|/file)) */) as null
	for(var/datum/department/D as anything in SSjob.get_all_department_datums())
		if(!D.visible || D.centcom_only || !length(D.jobs))
			continue
		wiki_add(index, wiki_dept_id(D.name), "[D.name] department", "Departments/[D.name]", "Who works in [D.name], who they answer to, and where to read on.", null, GLOBAL_PROC_REF(wiki_dept_body), D.name, readme_of = "Departments/[D.name]")
		for(var/title in D.primary_jobs)
			var/datum/job/J = D.primary_jobs[title]
			if(!J || index[wiki_job_id(J.title)])
				continue
			wiki_add(index, wiki_job_id(J.title), J.title, "Departments/[D.name]/Jobs", J.supervisors ? "Answers to [J.supervisors]." : null, null, GLOBAL_PROC_REF(wiki_job_body), J.title)
	for(var/manual_type /*: path /obj/item/book/manual */ in subtypesof(/obj/item/book/manual))
		if(manual_type in GLOB.wiki_manual_excluded)
			continue
		var/obj/item/book/manual/M /*: path /obj/item/book/manual */ = manual_type
		var/dat = initial(M.dat)
		if(!istext(dat) || !length(dat) || findtext(dat, "<iframe"))
			continue
		wiki_add(index, "manual/[ckey(initial(M.title) || initial(M.name))]", initial(M.title) || initial(M.name), GLOB.wiki_manual_sections[manual_type] || "Departments/Civilian/Manuals", initial(M.author) ? "By [initial(M.author)]." : null, null, GLOBAL_PROC_REF(wiki_manual_body), manual_type)

/proc/wiki_dept_body(name as text) as /list /*returns: list(list(text = json))*/
	var/datum/department/D
	for(var/datum/department/candidate as anything in SSjob.get_all_department_datums())
		if(candidate.name == name)
			D = candidate
	var/list/blocks = list()
	var/list/jobs /*: list(list(text = text)) */ = list()
	var/list/heads /*: list(list(text = text)) */ = list()
	for(var/title in D.jobs)
		var/datum/job/J = D.jobs[title]
		var/id = wiki_job_id(J.title)
		var/leads = (name in J.departments_managed)
		var/list/link /*: list(text = text) */ = wiki_link(wiki_title(id) ? id : null, J.title, (!leads && J.departments_managed) ? "a head of staff" : null, leads ? "good" : null)
		if(leads)
			heads += list(link)
		else
			jobs += list(link)
	if(length(heads))
		blocks += list(wiki_links("Led by", heads))
	if(length(jobs))
		blocks += list(wiki_links("Jobs", jobs))
	// Its guides and manuals: every article filed under <department>/Guides or <department>/Manuals.
	var/list/guides /*: list(list(text = text)) */ = list()
	var/list/manuals /*: list(list(text = text)) */ = list()
	var/list/index = wiki_index()
	for(var/id in index)
		var/list/article = index[id]
		if(article["path"] == "[name]/Guides")
			guides += list(wiki_link(id, article["title"]))
		else if(article["path"] == "[name]/Manuals")
			manuals += list(wiki_link(id, article["title"]))
	if(length(guides))
		blocks += list(wiki_links("Guides", guides))
	if(length(manuals))
		blocks += list(wiki_links("Manuals", manuals))
	return blocks

/proc/wiki_job_body(title as text) as /list /*returns: list(list(text = json))*/
	var/datum/job/J = SSjob.get_job(title)
	var/list/blocks = list(wiki_p(J.job_description))
	var/list/facts /*: list(list(null|text)|list(text)) */ = list()
	if(J.supervisors)
		facts += list(list("Answers to", J.supervisors))
	if(length(J.departments))
		var/list/depts = list()
		for(var/dept in J.departments)
			depts[wiki_dept_id(dept)] = dept
		var/list/known = list()
		for(var/id in depts)
			if(wiki_title(id))
				known[id] = depts[id]
		facts += list(list("Department", length(known) ? wiki_ref_list(known) : english_list(J.departments)))
	if(J.departments_managed)
		facts += list(list("Leads", english_list(J.departments_managed)))
	if(J.total_positions > 0)
		facts += list(list("Positions", "[J.total_positions]"))
	if(length(facts))
		blocks += list(wiki_kv(facts))
	if(length(J.alt_titles))
		var/list/titles /*: list(text) */ = list()
		for(var/alt in J.alt_titles)
			titles += "[alt]"
		blocks += list(wiki_h("Also called"), wiki_ul(titles))
	return blocks

/proc/wiki_manual_body(manual_type /*: /obj/item/book/manual */) as /list /*returns: list(list(text = json))*/
	var/obj/item/book/manual/M = manual_type
	var/list/blocks = wiki_markup_blocks(wiki_html_markup(initial(M.dat)))
	return length(blocks) ? blocks : list(wiki_p(initial(M.desc) || "An operating manual."))
