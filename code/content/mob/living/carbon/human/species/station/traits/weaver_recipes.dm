/// A prototype made once at world setup and shared, never deleted in a round: a reference to one cannot pin a deleted object (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/weaver_recipe)
/datum/weaver_recipe
	var/title = null as text|null
	var/result_type //: path|null
	var/cost = 0 as num
	var/time = 5 SECONDS as num

/datum/weaver_recipe/structure

/datum/weaver_recipe/structure/floor
	title = "floor"
	result_type = /obj/effect/weaversilk/floor
	cost = 25
	time = 1 SECOND

/datum/weaver_recipe/structure/wall
	title = "wall"
	result_type = /obj/effect/weaversilk/wall
	cost = 100

/datum/weaver_recipe/structure/nest
	title = "nest"
	result_type = /obj/structure/bed/double/weaversilk_nest
	cost = 100

/datum/weaver_recipe/structure/trap
	title = "trap"
	result_type = /obj/effect/weaversilk/trap
	cost = 250
	time = 15 SECONDS

/datum/weaver_recipe/item
	cost = 50

/datum/weaver_recipe/item/bindings
	title = "bindings"
	result_type = /obj/item/clothing/suit/weaversilk_bindings
