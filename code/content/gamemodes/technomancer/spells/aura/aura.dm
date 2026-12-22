/obj/item/spell/aura
	name = "aura template"
	desc = "If you can read me, the game broke!  Yay!"
	icon_state = "generic"
	cast_methods = null
	aspect = null
	var/glow_color = "#FFFFFF" as text


CAPABILITIES(/obj/item/spell/aura)
	setup(PROC_REF(announce_cast))
	every(2 SECONDS, then(PROC_REF(aura_step)))
	look_glow(PROC_REF(aura_glow))

/// The aura's light: wide and bright with the caster's spell power, in the aura's colour.
/obj/item/spell/aura/proc/aura_glow(datum/act/A) as /list /*returns: list(null|num|text)*/
	return GLOW(calculate_spell_power(7), calculate_spell_power(4), glow_color)

/// Admins are told the aura is being cast.
/obj/item/spell/aura/proc/announce_cast() as null
	log_and_message_admins("has started casting [src].", owner_ref())

// admins are told the maintained spell stopped.
/obj/item/spell/aura/on_destroy(force as num)
	log_and_message_admins("has stopped maintaining [src].", owner_ref())
	..()

/obj/item/spell/aura/proc/aura_step(datum/act/timer/A) as null
	return
