/obj/item/organ/external/stump
	name = "limb stump"
	icon_name = ""
	dislocated = -1

CAPABILITY_TYPE(stump_identity, CAP_STUMP_IDENTITY, /datum/capability/stump_identity, key = NONE)

CAPABILITIES(/obj/item/organ/external/stump)
	stump_identity()
	ref_one(nameof(stump_of), /obj/item/organ/external)
	param(nameof(stump_of), pos = 2, keep = FALSE)
	// Its damage and robotic state follow the limb once the Initialize() chain is done, before the organ's own setup (which places it in the body and
	// fills its max_damage if still 0) and while the limb param is still held: the phase the dropped params wait for.
	setup(PROC_REF(take_limb_condition), with_params = TRUE)
	// A stump is the place a limb was on a body: once it has joined one, it lives while it is attached (removed, it ends).
	lives_while(any_of(not(nameof(stump_joined)), nameof(owner)), watches = list(nameof(owner), nameof(stump_joined)))

/// TRUE once the stump has joined a body.
/obj/item/organ/external/stump/var/stump_joined = FALSE as num

/obj/item/organ/external/stump/joined_body(mob/living/M)
	. = ..()
	set_stump_joined(TRUE)

/// The limb the stump replaces (its constructor param, dropped after init).
/obj/item/organ/external/stump/var/tmp/obj/item/organ/external/stump_of

/datum/capability/stump_identity
	holder_hooks = HOLDER_HOOK_PREINIT

/datum/capability/stump_identity/on_holder_preinit(datum/act/eval/A)
	var/obj/item/organ/external/stump/stump = A.holder
	var/obj/item/organ/external/limb = stump.stump_of
	if(istype(limb))
		stump.set_organ_tag(limb.organ_tag)
		stump.set_parent_organ(limb.parent_organ)
		stump.body_part = limb.body_part
		stump.amputation_point = limb.amputation_point
		stump.joint = limb.joint

/// A stump takes the damage of the limb it replaces, robotic when both are (setup(), with the limb param still held).
/obj/item/organ/external/stump/proc/take_limb_condition() as null
	var/obj/item/organ/external/limb = stump_of
	if(istype(limb))
		set_max_damage(limb.max_damage)
		if((limb.is_robotic()) && (!parent || (parent.is_robotic())))
			robotize() //if both limb and the parent are robotic, the stump is robotic too

/obj/item/organ/external/stump/is_stump()
	return 1

/obj/item/organ/external/stump/is_usable()
	return 0
