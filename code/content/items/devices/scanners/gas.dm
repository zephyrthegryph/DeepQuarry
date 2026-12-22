MATERIAL_MIX(/obj/item/analyzer, list(MAT_STEEL = 30,MAT_GLASS = 20))
/obj/item/analyzer
	name = "gas analyzer"
	desc = "A hand-held environmental scanner which reports current gas levels."
	icon = 'icons/obj/device.dmi'
	icon_state = "atmos"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL




	///Var for attack_self chain
	var/special_handling = FALSE as num

/obj/item/analyzer/atmosanalyze(mob/user)
	var/air = user.return_air()
	if (!air)
		return

	return atmosanalyzer_scan(src, air, user)

CAPABILITIES(/obj/item/analyzer)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 5))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("analyze", in_hand(), when(not(nameof(special_handling))), needs(req_conscious(), req(PROC_REF(can_analyze), because = MSG(analyzer/clumsy))), then(PROC_REF(interaction_self)))

/// Requirement: only a dexterous user can work the analyzer.
/obj/item/analyzer/proc/can_analyze(datum/act/op/A) /*returns: path*/
	return (advanced_tool_user(A.actor)) ? null : MSG(analyzer/clumsy)

/// Can `user` work a dexterous tool (hands, a species that can)?
/proc/advanced_tool_user(mob/user) as num
	READS_FROM() // a body's dexterity is asked when the tool is used
	return user.IsAdvancedToolUser()

MSG_DEF_SELF(analyzer/clumsy, "You don't have the dexterity to do this.")

/// Old attack_self: analyse the air around you.
/obj/item/analyzer/proc/interaction_self(datum/act/op/A) as num
	analyze_gases_by(src, src, A.actor)
	return OP_OK

/obj/item/analyzer/afterattack(obj/O, mob/user, proximity as num)
	if(proximity)
		analyze_gases_by(src, O, user)
	return
