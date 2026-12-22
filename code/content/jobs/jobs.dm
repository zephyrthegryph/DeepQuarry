/proc/guest_jobbans(job as text) as null
	READS_FROM() // a fixed answer
	return

/proc/get_job_datums() as /list /*returns: list(/datum/job)*/
	var/list/occupations /*: list(/datum/job) */ = list()
	var/list/all_jobs /*: list(path) */ = typesof(/datum/job)

	for(var/A in all_jobs)
		var/datum/job/job = new A()
		if(!job)	continue
		occupations += job

	return occupations

/proc/get_alternate_titles(job as text) as /list /*returns: list(text)*/
	var/list/jobs /*: list(/datum/job) */ = get_job_datums()
	var/list/titles /*: list(text) */ = list()

	for(var/datum/job/J in jobs)
		if(J.title == job)
			titles = J.alt_titles

	return titles
