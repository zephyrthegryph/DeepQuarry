/mob/living/proc/ventcrawl() as null
	set name = "Crawl through Vent"
	set desc = "Enter an air vent and crawl through the pipe system."
	var/pipe = start_ventcrawl()
	if(pipe)
		handle_ventcrawl(pipe)
