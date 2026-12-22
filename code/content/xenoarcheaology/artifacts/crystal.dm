/obj/structure/crystal
	name = "large crystal"
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "crystal"
	density = TRUE

CAPABILITIES(/obj/structure/crystal)
	on_ending(TYPE_PROC_REF(/obj, ending_consequences))
	rolls(nameof(icon_state), pick_one(list("ano70", "ano80")))
	rolls(nameof(desc), PROC_REF(roll_desc))

/// Rolled before init (rolls()): how the crystal catches the eye.
/obj/structure/crystal/proc/roll_desc(datum/roller/R) as text
	return R.choose(list("It shines faintly as it catches the light.", "It appears to have a faint inner glow.", "It seems to draw you inward as you look it at.", "Something twinkles faintly as you look at it.", "It's mesmerizing to behold."))

// the crystal shatters into shards.
DESTROY_EFFECTS(/obj/structure/crystal, new /datum/destroy_effects_data(message = "%SRC% shatters!", message_class = "bolddanger"))

/obj/structure/crystal/ending_consequences(cause as text, datum/by)
	for(var/chance in list(75, 50, 25))
		if(prob(chance))
			new /obj/item/material/shard/phoron(src.loc)
		if(prob(chance))
			new /obj/item/material/shard(src.loc)
	..()

//todo: laser_act
