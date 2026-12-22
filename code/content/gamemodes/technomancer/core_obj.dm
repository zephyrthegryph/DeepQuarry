//The base core object, worn on the wizard's back.
/obj/item/technomancer_core
	name = "manipulation core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats."
	icon = 'icons/obj/technomancer.dmi'
	icon_state = "technomancer_core"
	item_state = "technomancer_core"
	w_class = ITEMSIZE_HUGE
	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/inventory/back/mob_teshari.dmi'
		)
	var/energy = 10000 as num
	var/max_energy = 10000 as num
	var/regen_rate = 50 as num				// 200 seconds to full
	var/energy_delta = 0 as num			// How much we're gaining (or perhaps losing) every process().
	var/instability_modifier = 0.8 as num	// Multiplier on how much instability is added.
	var/energy_cost_modifier = 1.0 as num	// Multiplier on how much spells will cost.
	var/spell_power_modifier = 1.0 as num	// Multiplier on how strong spells are.
	var/cooldown_modifier 	 = 1.0 as num	// Multiplier on cooldowns for spells.
	var/list/spells /* This contains the buttons used to make spells in the user's hand. */ //: list(/obj/spellbutton)
	var/static/list/appearances = list( /* Assoc list containing possible icon_states that the wiz can change the core to. */ //: list(text = text)
		"default"			= "technomancer_core",
		"wizard's cloak"	= "wizard_cloak"
		)

	// Some spell-specific variables go here, since spells themselves are temporary.  Cores are more long term and more accessable than
	// mind datums.  It may also allow creative players to try to pull off a 'soul jar' scenario.
	var/list/summoned_mobs /* Maintained horribly with maintain_summon_list(). */ //: list(/mob/living)
	var/list/wards_in_use /* Wards don't count against the cap for other summons. */ //: list(/mob/living)
	var/max_summons = 10 as num			// Maximum allowed summoned entities.  Some cores will have different caps.
	var/universal = FALSE as num // Allows non-technomancers to use the core -

CAPABILITIES(/obj/item/technomancer_core)
	configure(movable_motion(unacidable = TRUE))
	configure(item_worn(slots = SLOT_BACK))
	ref_one(nameof(wearer))
	owns_many(nameof(spells))
	owns_many(nameof(summoned_mobs))
	op("technomancer_core_toggle_lock_effect", inputs(hand(), menu(button = "Toggle Core Lock")), answers(INTENT_TOGGLE), label("Toggle Core Lock"), when(carried()), then(PROC_REF(technomancer_core_toggle_lock_effect)))
	every(2 SECONDS, then(PROC_REF(technomancer_core_step)), when = nameof(wearer))

/// Reference to the mob wearing the core. A field: it regenerates and keeps its wearer's upkeep while worn.
/obj/item/technomancer_core/var/mob/living/wearer

// its summons are dismissed with it.
/obj/item/technomancer_core/on_destroy(force as num)
	dismiss_all_summons()
	..()

// Add the spell buttons to the wearer's abilities.
/obj/item/technomancer_core/equipped(mob/user)
	rel_set(src, nameof(wearer), user)
	for(var/obj/spellbutton/spell in spells)
		grant_technomancer_ability(wearer, spell)
	..()

// Removes the spell buttons from the wearer's abilities.
/obj/item/technomancer_core/dropped(mob/user, equipping as num, slot as text)
	// The inventory equip path calls dropped() before an unworn core has its first wearer.
	if(wearer)
		for(var/datum/action/technomancer_spell/entry in wearer.actions?.Copy())
			var/obj/spellbutton/button = entry.button()
			if(!button || button.core == src)
				entry.Remove(wearer)
				spent(entry)
	rel_clear(src, nameof(wearer))
	set_canremove(TRUE)
	..()

// 'pay_energy' is too vague of a name for a proc at the mob level.
/mob/proc/technomancer_pay_energy(amount as num) as num
	return 0

/mob/living/carbon/human/technomancer_pay_energy(amount as num)
	if(istype(get_equipped_item(SLOT_ID_BACK), /obj/item/technomancer_core))
		var/obj/item/technomancer_core/TC = get_equipped_item(SLOT_ID_BACK)
		return TC.pay_energy(amount)
	return 0

/obj/item/technomancer_core/proc/pay_energy(amount as num) as num
	amount = round(amount * energy_cost_modifier, 0.1)
	if(amount <= energy)
		energy = max(energy - amount, 0)
		return 1
	return 0

/obj/item/technomancer_core/proc/give_energy(amount as num) as num
	energy = min(energy + amount, max_energy)
	return 1

/// Regenerates energy and charges upkeep every 2 s while worn (every() gated on `wearer`); unworn, the run is skipped.
/// A wearer that is destroyed is cleared by the ownership framework, so the gate fails without a guard here.
/obj/item/technomancer_core/proc/technomancer_core_step(datum/act/timer/A) as null
	var/old_energy = energy
	regenerate()
	pay_dues()
	energy_delta = energy - old_energy
	if(world.time % 5 == 0) // Maintaining fat lists is expensive, I imagine.
		maintain_summon_list()
	if(wearer && wearer.mind)
		if(!(antag_technomancers().is_antagonist(wearer.mind)) && !universal) // In case someone tries to wear a stolen core. // Add universal cores
			wearer.adjust_instability(20)
	if(!wearer || wearer.stat == DEAD) // Unlock if we're dead or not worn.
		set_canremove(TRUE)

/obj/item/technomancer_core/proc/regenerate() as null
	energy = min(max(energy + regen_rate, 0), max_energy)
	if(wearer && ishuman(wearer))
		var/mob/living/carbon/human/H = wearer
		H.wiz_energy_update_hud()

// We pay for on-going effects here.
/obj/item/technomancer_core/proc/pay_dues() as null
	if(length(summoned_mobs))
		pay_energy( round(length(summoned_mobs) * 5) )

// Because sometimes our summoned mobs will stop existing and leave a null entry in the list, we need to do cleanup every
// so often so .len remains reliable.
/obj/item/technomancer_core/proc/maintain_summon_list() as null
	if(!length(summoned_mobs)) // No point doing work if there's no work to do.
		return
	for(var/A in summoned_mobs)
		// First, a null check.
		// Owned members are unstamped/dropped by the ownership framework when they die, so nulls need no manual removal.
		if(isnull(A))
			continue
		// Now check for dead mobs who shouldn't be on the list.
		if(isliving(A))
			var/mob/living/L = A
			if(L.stat == DEAD)
				rel_take(src, nameof(summoned_mobs), L) // detached; fade_away deletes it
				after(L, 0.1 SECONDS, TYPE_PROC_REF(/mob/living, fade_away))

// Deletes all the summons and wards from the core, so that Destroy() won't have issues.
/obj/item/technomancer_core/proc/dismiss_all_summons() as null
	rel_clear(src, nameof(summoned_mobs))
	for(var/mob/living/ward in wards_in_use)
		LAZYREMOVE(wards_in_use, ward)
		spent(ward)

// This is what is clicked on to place a spell in the user's hands.
/obj/spellbutton
	name = "generic spellbutton"
	var/spellpath = null //: path|null
	var/obj/item/technomancer_core/core = null
	var/ability_icon_state = null as text|null

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm). A button belongs to the core it is made in.
/obj/spellbutton/proc/join_core(icon_state_given) as null
	rel_set(src, nameof(core), loc)
	if(!spellpath || !ispath(spellpath) || !istype(core))
		message_admins("ERROR: /obj/spellbutton was not given a proper path or not placed into the right location!")
		spent(src)

CAPABILITIES(/obj/spellbutton)
	ref_one(nameof(core))
	// a spell button is an interface object, not a body
	without("melee_hit")
	click_on(PROC_REF(click_input))
	double_click_on(PROC_REF(click_input))
	param(nameof(spellpath), pos = 1)
	param(nameof(name), pos = 2)
	param(nameof(ability_icon_state), pos = 3, apply = PROC_REF(join_core))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/obj/spellbutton/proc/click_input(datum/act/input/A) as num
	create_spell_with_actor(A.actor)
	return TRUE

/obj/spellbutton/proc/create_spell_with_actor(mob/user) as null
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		H.place_spell_in_hand(spellpath)

/mob/living/carbon/human/get_status_tab_items()
	. = ..()

	if(. && istype(get_equipped_item(SLOT_ID_BACK),/obj/item/technomancer_core))
		var/obj/item/technomancer_core/core = get_equipped_item(SLOT_ID_BACK)
		. += setup_technomancer_stat(core)

/mob/living/carbon/human/proc/setup_technomancer_stat(obj/item/technomancer_core/core) as /list /*returns: list(/obj/spellbutton|text)*/
	. = list()
	if(core)
		var/charge_status = "[core.energy]/[core.max_energy] ([round( (core.energy / core.max_energy) * 100)]%) \
		([round(core.energy_delta)]/s)"
		var/instability_delta = instability - STATE_GET(src, tm_instability, last_instability)
		var/instability_status = "[src.instability] ([round(instability_delta, 0.1)]/s)"
		. += "Core charge: [charge_status]"
		. += "User instability: [instability_status]"
		for(var/obj/spellbutton/button in core.spells)
			. += button

/obj/item/technomancer_core/proc/add_spell(path /*: path */, new_name as text, ability_icon_state as text) as null
	if(!path || !ispath(path))
		message_admins("ERROR: /obj/item/technomancer_core/add_spell() was not given a proper path!  \
		The path supplied was [path].")
		return
	var/obj/spellbutton/spell = new(src, path, new_name, ability_icon_state)
	rel_add(src, nameof(spells), spell)
	if(wearer)
		grant_technomancer_ability(wearer, spell)

/obj/item/technomancer_core/proc/remove_spell(obj/spellbutton/spell_to_remove) as null
	if(spell_to_remove in spells)
		own_take_member(src, nameof(spells), spell_to_remove)
		if(wearer)
			revoke_technomancer_ability(wearer, spell_to_remove)
		spent(spell_to_remove)

/obj/item/technomancer_core/proc/has_spell(datum/technomancer/spell_to_check) as num
	for(var/obj/spellbutton/spell in spells)
		if(spell.spellpath == spell_to_check.obj_path)
			return 1
	return 0

/mob/living/carbon/human/proc/wiz_energy_update_hud() as null
	if(client && hud_used)
		if(istype(get_equipped_item(SLOT_ID_BACK), /obj/item/technomancer_core)) //I reckon there's a better way of doing this.
			var/obj/item/technomancer_core/core = get_equipped_item(SLOT_ID_BACK)
			hud_used?.wiz_energy_display?.invisibility = INVISIBILITY_NONE
			var/ratio = core.energy / core.max_energy
			ratio = max(round(ratio, 0.05) * 100, 5)
			hud_used?.wiz_energy_display?.icon_state = "wiz_energy[ratio]"
		else
			hud_used?.wiz_energy_display?.invisibility = INVISIBILITY_ABSTRACT

//Resonance Aperture

//Variants which the wizard can buy.

//High risk, high reward core.
/obj/item/technomancer_core/unstable
	name = "unstable core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This one is rather unstable, \
	and could prove dangerous to the user, as it feeds off unstable energies that can occur with overuse of this machine."
	energy = 13000
	max_energy = 13000
	regen_rate = 35 //~371 seconds to full, 118 seconds to full at 50 instability (rate of 110)
	instability_modifier = 1.2
	energy_cost_modifier = 0.7
	spell_power_modifier = 1.1

/obj/item/technomancer_core/unstable/regenerate()
	var/instability_bonus = 0
	if(loc && ishuman(loc))
		var/mob/living/carbon/human/H = loc
		instability_bonus = H.instability * 1.5
	energy = min(energy + regen_rate + instability_bonus, max_energy)
	if(loc && ishuman(loc))
		var/mob/living/carbon/human/H = loc
		H.wiz_energy_update_hud()

//Lower capacity but safer core.
/obj/item/technomancer_core/rapid
	name = "rapid core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This one has a superior \
	recharge rate, at the price of storage capacity.  It also includes integrated motion assistance, increasing agility somewhat."
	energy = 7000
	max_energy = 7000
	regen_rate = 70 //100 seconds to full
	instability_modifier = 0.9
	cooldown_modifier = 0.9

CAPABILITIES(/obj/item/technomancer_core/rapid)
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = -0.5)))

//Big batteries but slow regen, buying energy spells is highly recommended.
/obj/item/technomancer_core/bulky
	name = "bulky core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This variant is more \
	cumbersome and bulky, due to the additional energy capacitors installed, which allows for a massive energy storage, as well \
	as stronger function usage.  It also comes at a price of a subpar fractal \
	reactor."
	energy = 20000
	max_energy = 20000
	regen_rate = 25 //800 seconds to full
	instability_modifier = 1.0
	spell_power_modifier = 1.4

CAPABILITIES(/obj/item/technomancer_core/bulky)
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 0.5)))

// Using this can result in abilities costing less energy.  If you're lucky.
/obj/item/technomancer_core/recycling
	name = "recycling core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This type tries to recover \
	some of the energy lost from using functions due to inefficiency."
	energy = 12000
	max_energy = 12000
	regen_rate = 40 //300 seconds to full
	instability_modifier = 0.6
	energy_cost_modifier = 0.8

/obj/item/technomancer_core/recycling/pay_energy(amount as num)
	var/success = ..()
	if(success)
		if(prob(30))
			give_energy(round(amount / 2))
			if(amount >= 50) // Managing to recover less than half of this isn't worth telling the user about.
				to_chat(wearer, span_notice("\The [src] has recovered [amount/2 >= 1000 ? "a lot of" : "some"] energy."))
	return success

// For those dedicated to summoning hoards of things.
/obj/item/technomancer_core/summoner
	name = "summoner core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This type is optimized for \
	plucking hapless creatures and machines from other locations, to do your bidding.  The maximum amount of entities that you can \
	bring over at once is higher with this core, up to 40 entities, and the maintenance cost is significantly lower."
	energy = 8000
	max_energy = 8000
	regen_rate = 35 //228 seconds to full
	max_summons = 40
	instability_modifier = 1.2
	spell_power_modifier = 1.2

/obj/item/technomancer_core/summoner/pay_dues()
	if(length(summoned_mobs))
		pay_energy( round(length(summoned_mobs)) )

// For those who hate instability.
/obj/item/technomancer_core/safety
	name = "safety core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This type is designed to be \
	the closest thing you can get to 'safe' for a Core.  Instability from this is significantly reduced.  You can even dance if \
	you want to, and leave your apprentice behind."
	energy = 7000
	max_energy = 7000
	regen_rate = 30 //233 seconds to full
	instability_modifier = 0.3
	spell_power_modifier = 0.7

// For those who want to blow everything on a few spells.
/obj/item/technomancer_core/overcharged
	name = "overcharged core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This type will use as much \
	energy as it can in order to pump up the strength of functions used to insane levels."
	energy = 15000
	max_energy = 15000
	regen_rate = 40 //375 seconds to full
	instability_modifier = 1.1
	spell_power_modifier = 1.75
	energy_cost_modifier = 2.0

// For use only for the GOLEM.
/obj/item/technomancer_core/golem
	name = "integrated core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats.  This type is not meant \
	to be worn on the back like other cores.  Instead it is meant to be installed inside a synthetic shell.  As a result, it's \
	a lot more robust."
	energy = 25000
	max_energy = 25000
	regen_rate = 100 //250 seconds to full
	instability_modifier = 0.75

/obj/item/technomancer_core/proc/technomancer_core_toggle_lock_effect(datum/act/op/A) as null
	var/mob/user = A.actor

	set_canremove(!canremove)
	to_chat(user, span_notice("You [canremove ? "de" : ""]activate the locking mechanism on \the [src]."))

// For the adminbuse!
/obj/item/technomancer_core/universal
	name = "universal core"
	desc = "A bewilderingly complex 'black box' that allows the wearer to accomplish amazing feats. \
	This one is a copy of a 'technomancer' core, shamelessly ripped off by an unknown pattern designer \
	for fun, so that he could perform impressive 'magic'. The pack sloshes slightly if you shake it.<br>\
	Under the straps, <i>'Export Edition'</i> is printed."
	energy = 7000
	max_energy = 7000
	regen_rate = 30 //233 seconds to full
	instability_modifier = 0.3
	spell_power_modifier = 0.7
	universal = TRUE

/// A dead summon fades into nothingness.
/mob/living/proc/fade_away() as null
	act_message(src, null, others = span_infoplain(span_bold("%U%") + " begins to fade away..."))
	animate(src, alpha = 255, alpha = 0, time = 30) // Makes them fade into nothingness.
	expire(30)

/// Old object verbs.

