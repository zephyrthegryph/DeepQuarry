
/mob/living/simple_mob
	// What do you hit the mob with (on help) to get something from it?
	var/harvest_tool /* a type path, never an instance */ //: path|null
	// How long do we have to wait until it's harvestable again?
	var/harvest_cooldown = 10 MINUTES as num
	// How long does it take to harvest?
	var/harvest_delay = 30 SECONDS as num
	// When can we be harvested again? (harvest_cooldown after the last harvest)
	COOLDOWN_DECLARE(harvest_ready_cooldown)
	// How many times can we roll at max on the chance table?
	var/harvest_per_hit = 1 as num
	// Verb for harvesting. "sheared" "clipped" etc.
	var/harvest_verb = "harvested" as text
	// Associative list of paths and their chances. path = straws in the lot
	var/list/harvest_results //: list(path = num)

/mob/living/simple_mob/examine(mob/user)
	. = ..()
	if(stat != DEAD && user && harvest_tool && (exterior_dist(user, src) <= 3))
		. += span_notice("\The [src] can be [harvest_verb] with a [harvest_tool_name()] every [harvest_cooldown / 600] minutes.")
		var/time_to_harvest = COOLDOWN_TIMELEFT(src, harvest_ready_cooldown)
		if(time_to_harvest > 0)
			. += span_notice("It can be [harvest_verb] in [(time_to_harvest)] second(s).")
		else
			. += span_notice("It can be [harvest_verb] now.")

	. += formatted_vore_examine()
	. += ""

	if(print_flavor_text()) . += "<br>[print_flavor_text()]"

/mob/living/simple_mob/proc/livestock_harvest(obj/item/tool, mob/living/user) as null
	if(!LAZYLEN(harvest_results))	// Might be a unique interaction of an object using the proc to do something weird, or just someone's a donk.
		COOLDOWN_START(src, harvest_ready_cooldown, harvest_cooldown)
		return

	if(istype(tool, harvest_tool))	// Sanity incase something incorrect is passed in.
		COOLDOWN_START(src, harvest_ready_cooldown, harvest_cooldown)

		var/max_harvests = rand(1,harvest_per_hit)

		for(var/I = 1 to max_harvests)
			var/new_path = pickweight(harvest_results)
			new new_path(get_turf(user))

	return

/// The harvest tool's name (harvest_tool holds a type path).
/mob/living/simple_mob/proc/harvest_tool_name() as text
	var/obj/item/tool_type /*: path /obj/item */ = harvest_tool
	return initial(tool_type.name)
