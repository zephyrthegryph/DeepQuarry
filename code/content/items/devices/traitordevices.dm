/*

Miscellaneous traitor devices

BATTERER


*/

/*

The Batterer, like a flashbang but 50% chance to knock people over. Can be either very
effective or pretty fucking useless.

*/

/obj/item/batterer
	name = "mind batterer"
	desc = "A strange device with twin antennas."
	icon = 'icons/obj/device.dmi'
	icon_state = "batterer"
	w_class = ITEMSIZE_TINY
	item_state = "electronic"

	var/times_used = 0 as num //Number of times it's been used.
	var/max_uses = 2 as num



MSG_DEF_SELF(batterer/burnt, "the mind batterer has been burnt out")

CAPABILITIES(/obj/item/batterer)
	configure(movable_motion(throw_range = 10, throw_speed = 4))
	configure(item_thrown(force = 5))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("batter", in_hand(), label("Trigger mind batterer"), needs(req(PROC_REF(batter_available))), then(PROC_REF(batter_triggered)))

/obj/item/batterer/proc/batter_available(datum/act/op/A) /*returns: path*/
	return (times_used < max_uses) ? null : MSG(batterer/burnt)

/obj/item/batterer/proc/batter_triggered(datum/act/op/A) as null
	var/mob/user = A.actor
	var/list/affected /*: list(/mob/living/carbon/human) */ = list()
	for(var/mob/living/carbon/human/M in exterior_orange(10, user))
		affected += M
		after(src, 0, PROC_REF(mind_batter_effect), with = list(M))

	add_attack_logs(user,affected,"Used a [name]")

	play_sfx(src, SFX_MISC_INTERFERENCE)
	to_chat(user, span_notice("You trigger [src]."))
	set_times_used(times_used + 1)
	if(times_used >= max_uses)
		set_icon_state("battererburnt")

/obj/item/batterer/proc/mind_batter_effect(mob/living/carbon/human/M) as null
	if(!M)
		return
	if(prob(50))
		M.status_at_least(STAT_WEAKENED, rand(10,20))
		if(prob(25))
			M.status_at_least(STAT_STUNNED, rand(5,10))
		to_chat(M, span_danger("You feel a tremendous, paralyzing wave flood your mind."), type = MESSAGE_TYPE_WARNING)
	else
		to_chat(M, span_danger("You feel a sudden, electric jolt travel through your head."), type = MESSAGE_TYPE_WARNING)
