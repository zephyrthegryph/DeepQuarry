/obj/item/gun/energy/ionrifle
	name = "ion rifle"
	desc = "The RayZar Mk60 EW Halicon is a man portable anti-armor weapon designed to disable mechanical threats, produced by NT. Not the best of its type."
	icon = 'icons/obj/64x32guns_ch.dmi' // Gun Sprites
	icon_state = "ionrifle"
	item_state = "ionrifle"
	icon_expected_width = 64 // Gun Sprites
	wielded_item_state = "ionrifle-wielded"
	w_class = ITEMSIZE_HUGE //.
	projectile_type = /obj/item/projectile/ion

CAPABILITIES(/obj/item/gun/energy/ionrifle)
	configure(atom_rules(description_fluff = "RayZar is Ward-Takahashi’s main consumer weapons brand, known for producing and licensing a wide variety of specialist energy weapons of various types and quality primarily for the civilian market."))
	configure(item_worn(slots = SLOT_BACK))
	configure(item_combat(force = 10))

/obj/item/gun/energy/ionrifle/empty
	cell_type = null

/obj/item/gun/energy/ionrifle/pistol
	name = "ion pistol"
	desc = "The RayZar Mk63 EW Pan is a man portable anti-armor weapon designed to disable mechanical threats, produced by NT. This model sacrifices capacity for portability."
	icon = 'icons/obj/gun.dmi' // Gun Sprites
	icon_state = "ionpistol"
	item_state = null
	w_class = ITEMSIZE_NORMAL
	charge_cost = 480
	projectile_type = /obj/item/projectile/ion/pistol
	move_delay = 0 // Pistols have move_delay of 0

CAPABILITIES(/obj/item/gun/energy/ionrifle/pistol)
	configure(item_worn(slots = SLOT_BELT|SLOT_HOLSTER))
	configure(item_combat(force = 5))

/obj/item/gun/energy/decloner
	name = "biological demolecularisor"
	desc = "A gun that discharges high amounts of controlled radiation to slowly break a target into component elements."
	icon = 'icons/obj/gun.dmi' // Gun Sprites
	icon_state = "decloner"
	item_state = "decloner"
	projectile_type = /obj/item/projectile/energy/declone

/obj/item/gun/energy/floragun
	name = "floral somatoray"
	desc = "A tool that discharges controlled radiation which induces mutation in plant cells."
	icon = 'icons/obj/gun.dmi'
	icon_state = "floramut100"
	item_state = "floramut"
	projectile_type = /obj/item/projectile/energy/floramut
	modifystate = "floramut"
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1

	var/tmp/datum/decl/plantgene/gene_static
	recoil_mode = 0
	var/obj/item/stock_parts/micro_laser/emitter

	firemodes = list(
		list(mode_name="induce mutations", projectile_type=/obj/item/projectile/energy/floramut, modifystate="floramut"),
		list(mode_name="increase yield", projectile_type=/obj/item/projectile/energy/florayield, modifystate="florayield"),
		list(mode_name="induce specific mutations", projectile_type=/obj/item/projectile/energy/floramut/gene, modifystate="floramut"),
		list(mode_name="prune reagents", projectile_type=/obj/item/projectile/energy/floraprune, modifystate="floramut"),
		)

/obj/item/gun/energy/floragun/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "It has [emitter ? emitter : "no micro laser"] installed."

/// Its own screwdriver work, ahead of the gun's DNA lock removal.
/obj/item/gun/energy/floragun/proc/screwdriver_worked(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(emitter)
		to_chat(user, span_notice("You remove the [emitter.name] from the [src]."))
		emitter.forceMove(get_turf(src.loc))
		playsound(src, sounds_of(tool).use, 50, 1)
		rel_take(src, nameof(emitter))
	else
		to_chat(user, span_notice("There is no micro laser in this [src]."))
	return OP_OK

/// Old attackby. It never called ..(): any item stops here, but afterattack still follows.
/obj/item/gun/energy/floragun/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/W = A.held
	. = OP_PASS
	if(istype(W, /obj/item/stock_parts/micro_laser))
		if(!emitter)
			if(!move_into(src, nameof(src.emitter), W, user))
				return
			to_chat(user, span_notice("You install a [emitter.name] in [src]."))
		else
			to_chat(user, span_notice("[src] already has a laser."))

/obj/item/gun/energy/floragun/afterattack(obj/target, mob/user, adjacent_flag as num)
	//allow shooting into adjacent hydrotrays regardless of intent
	if(!emitter)
		to_chat(user, span_notice("The [src] has no laser! "))
		play_sfx(src, SFX_WEAPONS_EMPTY)
		return
	if(adjacent_flag && istype(target,/obj/machinery/portable_atmospherics/hydroponics))
		act_message(user, src, others = span_danger("%U% fires %T% into \the [target]!"))
		Fire(target,user)
		return
	..()

CAPABILITIES(/obj/item/gun/energy/floragun)
	configure(atom_rules(description_fluff = "The floral somatoray is a relatively recent invention of the NanoTrasen corporation, turning a process that once involved transferring plants to massive mutating racks, into a remote interface. Do not look directly into the transmission end."))
	op("screwdriver_work", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART + 2), wait(0), then(PROC_REF(screwdriver_worked)))
	op("floragun_verb_select_gene", menu(button = "Select Gene"), label("Select Gene"), asks(/datum/prompt/choice, fields = list("question" = "Choose a gene to modify.", "title" = "Gene Choice", "choices" = computed(PROC_REF(floragun_verb_select_gene_k108_choices)), "timeout" = 0), step = "k108"), then(PROC_REF(floragun_verb_select_gene)))
	owns_one(nameof(emitter), starts = /obj/item/stock_parts/micro_laser, on_destroy = ON_DESTROY_CONTAINED)

/// Old Select Gene verb.
/obj/item/gun/energy/floragun/proc/floragun_verb_select_gene_k108_choices(datum/act/op/A) as /list /*returns: list(text = /datum/decl/plantgene)*/
	return plants_plant_gene_datums()

/obj/item/gun/energy/floragun/proc/floragun_verb_select_gene(datum/act/op/A) as null
	var/mob/user = A.actor
	var/genemask = A.step_value("k108")

	if(!genemask)
		return

	var/datum/decl/plantgene/selected_gene = plants_plant_gene_datums()[genemask]
	gene_static = selected_gene

	to_chat(user, span_info("You set the [src]'s targeted genetic area to [genemask]."))

	return

/obj/item/gun/energy/floragun/consume_next_projectile()
	. = ..()
	var/obj/item/projectile/energy/floramut/gene/G = .
	var/obj/item/projectile/energy/florayield/GY = .
	var/obj/item/projectile/energy/floramut/GM = .
	var/obj/item/projectile/energy/floraprune/GP = .
	// Inserting the upgrade level of the gun to the projectile as there isn't a better way to do this.
	if(istype(G))
		G.gene_static = gene()
		G.lasermod = emitter.rating
	else if(istype(GY))
		GY.lasermod = emitter.rating
	else if(istype(GM))
		GM.lasermod = emitter.rating
	else if(istype(GP))
		GP.lasermod = emitter.rating

/obj/item/gun/energy/meteorgun
	name = "meteor gun"
	desc = "For the love of god, make sure you're aiming this the right way!"
	icon_state = "riotgun"
	item_state = "c20r"
	w_class = ITEMSIZE_HUGE //.
	projectile_type = /obj/item/projectile/meteor
	cell_type = /obj/item/cell/potato
	charge_cost = 100
	self_recharge = 1
	recharge_time = 5 //Time it takes for shots to recharge (in ticks)
	charge_meter = 0

CAPABILITIES(/obj/item/gun/energy/meteorgun)
	configure(item_worn(slots = SLOT_BELT|SLOT_BACK))

/obj/item/gun/energy/meteorgun/pen
	name = "meteor pen"
	desc = "The pen is mightier than the sword."
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "pen"
	item_state = "pen"
	w_class = ITEMSIZE_TINY

CAPABILITIES(/obj/item/gun/energy/meteorgun/pen)
	configure(item_worn(slots = SLOT_BELT))


/obj/item/gun/energy/mindflayer
	name = "mind flayer"
	desc = "A custom-built weapon of some kind."
	icon_state = "xray"
	projectile_type = /obj/item/projectile/beam/mindflayer
	w_class = ITEMSIZE_HUGE //.

/obj/item/gun/energy/toxgun
	name = "phoron pistol"
	desc = "A specialized firearm designed to fire lethal bolts of phoron."
	icon = 'icons/obj/gun.dmi'
	icon_state = "toxgun"
	w_class = ITEMSIZE_NORMAL
	projectile_type = /obj/item/projectile/energy/phoron

/* Staves */

/obj/item/gun/energy/staff
	name = "staff of change"
	desc = "An artifact that spits bolts of coruscating energy which cause the target's very form to reshape itself."
	icon = 'icons/obj/gun.dmi'
	item_icons = null
	icon_state = "staffofchange"
	w_class = ITEMSIZE_LARGE
	charge_cost = 480
	projectile_type = /obj/item/projectile/change
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1
	charge_meter = 0

CAPABILITIES(/obj/item/gun/energy/staff)
	configure(item_worn(slots = SLOT_BACK))

/obj/item/gun/energy/staff/special_check(mob/user)
	if((user.mind && !antag_wizards().is_antagonist(user.mind)))
		to_chat(user, span_warning("You focus your mind on \the [src], but nothing happens!"))
		return 0

	return ..()

/obj/item/gun/energy/staff/handle_click_empty(mob/user = null)
	if (user)
		act_message(user, null, MSG_SELF(span_danger("*fizzle*")), MSG_OTHERS("*fizzle*"), chat_type = MESSAGE_TYPE_WARNING)
	else
		src.visible_message("*fizzle*")
	play_sfx(src, SFX_EFFECTS_SPARKS1)
/*
/obj/item/gun/energy/staff/animate
	name = "staff of animation"
	desc = "An artifact that spits bolts of life force, which causes objects which are hit by it to animate and come to life! This magic doesn't affect machines."
	projectile_type = /obj/item/projectile/animate
	charge_cost = 240
*/
/obj/item/gun/energy/staff/focus
	name = "mental focus"
	desc = "An artifact that channels the will of the user into destructive bolts of force. If you aren't careful with it, you might poke someone's brain out."
	icon = 'icons/obj/wizard.dmi'
	icon_state = "focus"
	projectile_type = /obj/item/projectile/forcebolt
	/*
	attack_self(mob/living/user as mob)
		if(projectile_type == "/obj/item/projectile/forcebolt")
			charge_cost = 400
			to_chat(user, span_warning("The [src.name] will now strike a small area."))
			projectile_type = "/obj/item/projectile/forcebolt/strong"
		else
			charge_cost = 200
			to_chat(user, span_warning("The [src.name] will now strike only a single person."))
			projectile_type = "/obj/item/projectile/forcebolt"
	*/

CAPABILITIES(/obj/item/gun/energy/staff/focus)
	configure(item_worn(slots = SLOT_BACK))

/obj/item/gun/energy/dakkalaser
	name = "suppression gun"
	desc = "A massive weapon designed to pressure the opposition by raining down a torrent of energy pellets."
	icon_state = "dakkalaser"
	item_state = "dakkalaser"
	wielded_item_state = "dakkalaser-wielded"
	w_class = ITEMSIZE_HUGE
	charge_cost = 24 // 100 shots, it's a spray and pray (to RNGesus) weapon.
	projectile_type = /obj/item/projectile/energy/blue_pellet
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1
	accuracy = 75 // Suppressive weapons don't work too well if there's no risk of being hit.
	burst_delay = 1 // Burst faster than average.

	firemodes = list(
		list(mode_name="single shot", burst = 1, burst_accuracy = list(75), dispersion = list(0), charge_cost = 24),
		list(mode_name="five shot burst", burst = 5, burst_accuracy = list(75,75,75,75,75), dispersion = list(1,1,1,1,1)),
		list(mode_name="ten shot burst", burst = 10, burst_accuracy = list(75,75,75,75,75,75,75,75,75,75), dispersion = list(2,2,2,2,2,2,2,2,2,2)),
		)

/obj/item/gun/energy/maghowitzer/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This weapon requires a wind-up period: aiming creates a beam to the target turf, and it fires at that location when the timer completes.") + additional_information)

/obj/item/gun/energy/maghowitzer
	name ="portable MHD howitzer"
	desc = "A massive weapon designed to destroy fortifications with a stream of molten tungsten."
	icon_state = "mhdhowitzer"
	item_state = "mhdhowitzer"
	wielded_item_state = "mhdhowitzer-wielded"
	w_class = ITEMSIZE_HUGE

	charge_cost = 10000 // Uses large cells, can at max have 3 shots.
	projectile_type = /obj/item/projectile/beam/tungsten
	cell_type = /obj/item/cell/high
	accept_cell_type = /obj/item/cell

	accuracy = 75
	charge_meter = 0
	one_handed_penalty = 30

	var/power_cycle = FALSE as num

/obj/item/gun/energy/maghowitzer/proc/pick_random_target(turf/T) /*returns: /mob/living|num*/
	var/foundmob = FALSE
	var/list/foundmobs = list()
	for(var/mob/living/L in turf_contents_of_type(T, /mob/living))
		foundmob = TRUE
		foundmobs += L
	if(foundmob)
		var/return_target = pick(foundmobs)
		return return_target
	return FALSE

/obj/item/gun/energy/maghowitzer/attack(mob/living/A, mob/living/user, target_zone as text, attack_modifier as num)
	if(charged_shot)
		return ..()
	if(power_cycle)
		to_chat(user, span_notice("\The [src] is already powering up!"))
		return ITEM_INTERACT_FAILURE
	var/turf/target_turf = get_turf(A)
	var/beameffect = user.Beam(target_turf,icon_state="sat_beam",icon='icons/effects/beam.dmi',time=31, maxdistance=10,beam_type=/obj/effect/ebeam,beam_sleep_time=3)
	if(beameffect)
		act_message(user, src, others = span_cult("%U% aims %T% at \the [A]."))
	if(power_supply && power_supply.charge >= charge_cost) //Do a delay for pointblanking too.
		power_cycle = TRUE
		howitzer_charge(user, A, target_turf, TRUE, target_zone, attack_modifier, beameffect, FALSE)
		return ITEM_INTERACT_SUCCESS
	else
		..(A, user, target_zone, attack_modifier) //If it can't fire, just bash with no delay.

/obj/item/gun/energy/maghowitzer/afterattack(atom/A, mob/living/user, adjacent as num, params as text)
	if(charged_shot)
		return ..()
	if(power_cycle)
		to_chat(user, span_notice("\The [src] is already powering up!"))
		return 0

	var/turf/target_turf = get_turf(A)

	var/beameffect = user.Beam(target_turf,icon_state="sat_beam",icon='icons/effects/beam.dmi',time=31, maxdistance=10,beam_type=/obj/effect/ebeam,beam_sleep_time=3)

	if(beameffect)
		act_message(user, src, others = span_cult("%U% aims %T% at \the [A]."))

	if(!power_cycle)
		power_cycle = TRUE
		howitzer_charge(user, A, target_turf, FALSE, adjacent, params, beameffect, TRUE)
	else
		to_chat(user, span_notice("\The [src] is already powering up!"))

/obj/item/gun/energy/maghowitzer/var/charged_shot = FALSE as num

CAPABILITIES(/obj/item/gun/energy/maghowitzer)
	configure(atom_rules(description_fluff = "A weapon designed by joint cooperation of NanoTrasen, Hephaestus, and SCG scientists. Everything else is red tape and black highlighters."))
	op("howitzer_charge", ai(), takes("aim", "target_turf", "melee", "arg3", "arg4", "beam", "click_empty"), wait(3 SECONDS), on_interrupt(PROC_REF(howitzer_aborted)), then(PROC_REF(howitzer_charged)))

/// The three-second charge-up before the shot; the click's arguments ride along for the shot that follows.
/obj/item/gun/energy/maghowitzer/proc/howitzer_charge(mob/living/user, atom/A, turf/target_turf, melee as num, arg3 as text, arg4 as num, datum/beam/beam, click_empty as num) as null
	var/datum/op_result/charging = perform_op(user, src, "howitzer_charge", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("aim" = A, "target_turf" = target_turf, "melee" = melee, "arg3" = arg3, "arg4" = arg4, "beam" = beam, "click_empty" = click_empty))
	if(charging.outcome == ACT_REFUSED)
		if(beam && !QDELETED(beam))
			spent(beam)
		power_cycle = FALSE

/obj/item/gun/energy/maghowitzer/proc/howitzer_aborted(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/beam = A.arg("beam")
	if(beam && !QDELETED(beam))
		spent(beam)
	if(A.arg("click_empty") && user)
		handle_click_empty(user)
	power_cycle = FALSE

/// Charged: attack() or afterattack() again, past the charge-up.
/obj/item/gun/energy/maghowitzer/proc/howitzer_charged(datum/act/op/A) as null
	var/atom/target = A.arg("aim")
	var/mob/living/user = A.actor
	var/turf/target_turf = A.arg("target_turf")
	var/arg3 = A.arg("arg3")
	var/arg4 = A.arg("arg4")
	var/atom/aim = target
	if(target.loc != target_turf)
		aim = pick_random_target(target_turf) || target_turf
	charged_shot = TRUE
	if(A.arg("melee"))
		attack(aim, user, arg3, arg4)
	else
		afterattack(aim, user, arg3, arg4)
	charged_shot = FALSE
	power_cycle = FALSE


/obj/item/gun/energy/ionrifle/pistol
	projectile_type = /obj/item/projectile/ion/pistol // still packs a punch but no AoE
	w_class = ITEMSIZE_NORMAL //.
	move_delay = 0 // Pistols have move_delay of 0

/obj/item/gun/energy/ionrifle/weak
	projectile_type = /obj/item/projectile/ion/small

/obj/item/gun/energy/medigun //Adminspawn/ERT etc // CH edit - Changes ML3M  to NERD
	name = "directed restoration system"
	desc = "The BL-3 'Phoenix' is an adaptation on the NERD 'Medbeam' design that channels the power of the beam into a single healing laser. It is highly energy-inefficient, but its medical power cannot be denied."
	icon_state = "medbeam"
	item_state = "medbeam"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_guns_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_guns_vr.dmi',
		)
	accuracy = 100
	fire_delay = 12
	fire_sound = SFX_WEAPONS_ELUGER

	projectile_type = /obj/item/projectile/beam/medigun

	accept_cell_type = /obj/item/cell
	cell_type = /obj/item/cell/high
	charge_cost = 2500

CAPABILITIES(/obj/item/gun/energy/medigun)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_combat(force = 5))

/// A medigun heals: its holder may fire it at themselves in any stance.
/obj/item/gun/energy/medigun/self_fire_safe()
	return TRUE

/obj/item/gun/energy/bfgtaser
	name = "9000-series Ball Lightning Taser"
	desc = "The brainchild of Hephaestus Industries Civil Pacification Division, the BLT-9000 was intended for riot control but despite enthusiastic interest from law-enforcement agencies across the Commonwealth and beyond, its indiscriminate nature led to it being banned from civilian use in virtually all jurisdictions. As a result, most pieces are found in the hands of collectors."
	icon_state = "BFG"
	fire_sound = SFX_EFFECTS_PHASEIN
	item_state = "mhdhowitzer"
	wielded_item_state = "mhdhowitzer-wielded" //Placeholder
	projectile_type = /obj/item/projectile/bullet/BFGtaser
	fire_delay = 20
	w_class = ITEMSIZE_LARGE
	one_handed_penalty = 90 // The thing's heavy and huge.
	accuracy = 45
	charge_cost = 2400 //yes, this bad boy empties an entire weapon cell in one shot. What of it?
	var/spinning_up = FALSE as num

/obj/item/gun/energy/bfgtaser/Fire(atom/target, mob/living/user, clickparams as text, pointblank=0 as num, reflex=0 as num, stance = I_HURT as text)
	if(spun)
		return ..()
	if(spinning_up)
		return
	if(!power_supply || !power_supply.check_charge(charge_cost))
		handle_click_empty(user)
		return

	play_sfx(src, SFX_WEAPONS_CHARGEUP)
	spinning_up = TRUE
	act_message(user, src, MSG_SELF(span_notice("You start charging %T%!")), MSG_OTHERS(span_notice("%U% starts charging %T%!")))
	var/datum/op_result/spinning = perform_op(user, src, "spin_up", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("aim" = target, "clickparams" = clickparams, "pointblank" = pointblank, "reflex" = reflex, "stance" = stance))
	if(spinning.outcome == ACT_REFUSED)
		spinning_up = FALSE

/obj/item/gun/energy/bfgtaser/var/spun = FALSE as num

/obj/item/gun/energy/bfgtaser/proc/spin_ended(datum/act/op/A) as null
	spinning_up = FALSE

/// Charged: Fire() again, past the spin-up.
/obj/item/gun/energy/bfgtaser/proc/spun_up(datum/act/op/A) as null
	var/atom/target = A.arg("aim")
	var/mob/living/user = A.actor
	spinning_up = FALSE
	spun = TRUE
	Fire(target, user, A.arg("clickparams"), A.arg("pointblank"), A.arg("reflex"), A.arg("stance"))
	spun = FALSE

CAPABILITIES(/obj/item/gun/energy/bfgtaser)
	configure(item_worn(slots = SLOT_BELT|SLOT_BACK))
	op("spin_up", ai(), takes("aim", "clickparams", "pointblank", "reflex", "stance"), wait(0.8 SECONDS), on_interrupt(PROC_REF(spin_ended)), then(PROC_REF(spun_up)))

/obj/item/projectile/beam/stun/weak/BFG
	fire_sound = SFX_EFFECTS_SPARKS6
	hitsound_wall = SFX_EFFECTS_SPARKS7

CAPABILITIES(/obj/item/projectile/beam/stun/weak/BFG)
	configure(item_sounds(hit = SFX_EFFECTS_SPARKS4))

/obj/item/projectile/bullet/BFGtaser
	name = "lightning ball"
	icon = 'icons/obj/projectiles_vr.dmi'
	icon_state = "minitesla"
	speed=5
	damage = 100
	hitsound_wall = SFX_WEAPONS_EFFECTS_SEARWALL
	var/zaptype = /obj/item/projectile/beam/stun/weak/BFG //: path

CAPABILITIES(/obj/item/projectile/bullet/BFGtaser)
	configure(item_combat(injury_kind = INJURY_PAIN, embed_chance = 0))
	configure(item_sounds(hit = SFX_WEAPONS_ZAPBANG))

/obj/item/projectile/bullet/BFGtaser/projectile_step()
	var/list/victims /*: list(/mob/living) */ = list()
	for(var/mob/living/M in living_mobs(world.view))
		if(M != firer)
			victims += M
	if(LAZYLEN(victims))
		var/target = pick(victims)
		var/obj/item/projectile/P = new zaptype(src.loc)
		P.launch_projectile_from_turf(target = target, target_zone = null, user = firer, params = null, angle_override = null, forced_spread = 0)
	..()

/obj/item/projectile/bullet/BFGtaser/on_hit()
	var/list/victims /*: list(/mob/living) */ = list()
	for(var/mob/living/M in living_mobs(world.view))
		if(M != firer)
			victims += M
	if(LAZYLEN(victims))
		for(var/target in victims)
			var/obj/item/projectile/P = new zaptype(src.loc)
			P.launch_projectile_from_turf(target = target, target_zone = null, user = firer, params = null, angle_override = null, forced_spread = 0)
	..()


/obj/item/gun/energy/medigun/mounted
	name = "mounted directed restoration system"
	self_recharge = 1
	use_external_power = 1

/obj/item/gun/energy/taser/disabler/slow
	name = "plasma snare device"
	desc = "A modified disabler adjusted to impulse a target with a restrictive slowdown."
	icon_state = "disabler"
	projectile_type = /obj/item/projectile/energy/plasmastun/slow
	charge_cost = 480
	self_recharge = 1
	recharge_time = 3

/obj/item/projectile/energy/plasmastun/slow
	name = "plasma pulse"
	icon_state = "plasma_stun"
	fire_sound = SFX_WEAPONS_WEAPONSOUNDS_LASERSTRONG
	range = 9
	damage = 0
	agony = 0
	vacuum_traversal = 1
	hud_state = "plasma_rifle_blast"

CAPABILITIES(/obj/item/projectile/energy/plasmastun/slow)
	configure(item_combat(armor_penetration = 10))

/obj/item/projectile/energy/plasmastun/slow/on_hit(atom/target)
	if(isliving(target))
		var/mob/living/L = target
		L.apply_body_effect(/datum/body_effect/entangled, 10 SECONDS)


/obj/item/gun/energy/rednetgun
	name = "experimental capture gun"
	desc = "An experimental gun, in efforts to expand net gun technology. Utilizing eletronic interferance and a \
	heat aura it in theory stops the subject from fighting back."
	icon_state = "goldstunrevolver"
	item_state = null
	projectile_type = /obj/item/projectile/energy/rednet
	charge_cost = 1440 //so a taser has 15 shots at 480 and I want five but this feels goofy


/obj/item/projectile/energy/rednet
	name = "expirmental energy net"
	icon_state = "toxin"
	damage = 0
	hud_state = "pistol_tranq"
	fire_sound = SFX_WEAPONS_TASER
	nodamage = 1
	modifier_type_to_apply = /datum/body_effect/rednet
	modifier_duration = 0.5 MINUTE
	speed = 1.5

/datum/body_effect/rednet
	stacks = MODIFIER_STACK_FORBID
	mob_overlay_state = "red_electricity_constant"

/obj/item/projectile/bullet/magnetic/supercannon
	name = "railcannon slug"
	icon_state = "fuel-supermatter"
	damage = 1500 //You are not being defibbed from this.
	weaken = 2
	penetrating = 1500 //Theoretically, this shouldn't stop flying for a while, unless someoneI t lines it up with a wall or fires it into a mountain.
	range = 200
	hud_state = "rocket_thermobaric"
	speed = 0.2

CAPABILITIES(/obj/item/projectile/bullet/magnetic/supercannon)
	configure(item_combat(armor_penetration = 100))

/obj/item/projectile/bullet/magnetic/supercannon/on_hit(atom/target, blocked = 0 as num, def_zone = null as text)
	if(istype(target,/turf/simulated/wall) || istype(target,/mob/living))
		target.visible_message(span_danger("The [src] burns a perfect hole through \the [target] with a blinding flash!"))
		play_sfx(target, SFX_EFFECTS_TELEPORT)
	return ..(target, blocked, def_zone)

/obj/item/projectile/bullet/magnetic/supercannon/Bump(atom/target) //On hit doesnt work on turfs, gotta snowflake it. Why is on_hit() called by the target, NOT the proj?????
	..()
	if(istype(target,/turf/simulated/wall))
		var/turf/simulated/wall/B = target
		B.dismantle_wall(1,1,0)

/obj/item/projectile/bullet/magnetic/supercannon/check_penetrate()
	return 1


/obj/item/gun/energy/supercannon
	name = "Super-Rail Cannon"
	desc = "This weapon seems to be vibrating with a barely containable energy, with no charging ports or battery ports in sight, you only have a singlular shot of this. Ever"
	icon = 'icons/obj/guns/supercannon/supercannon.dmi'
	icon_state = "supercannon"
	item_state = "supercannon"
	wielded_item_state = "supercannon-wielded"
	w_class = ITEMSIZE_HUGE
	fire_sound = SFX_WEAPONS_GUNSHOT_CANNON
	charge_cost = 2400 //You got 1 shot...
	self_recharge = TRUE
	recharge_time = 6 HOURS //This is how to get around rechargers being able to recharge it, I dont wanna rewrite base level code
	projectile_type = /obj/item/projectile/bullet/magnetic/supercannon //Fuck you.
	cell_type = /obj/item/cell/device/weapon
	battery_lock = 1
	one_handed_penalty = 90
	item_icons = list(
		slot_l_hand_str = 'icons/obj/guns/supercannon/lefthand_guns.dmi',
		slot_r_hand_str = 'icons/obj/guns/supercannon/righthand_guns.dmi',
		)

CAPABILITIES(/obj/item/gun/energy/supercannon)
	configure(item_worn(slots = SLOT_BELT|SLOT_BACK))
	configure(item_combat(force = 15))


/// A shared definition/flyweight (never cleared).
/obj/item/gun/energy/floragun/proc/gene() as /datum/decl/plantgene
	return gene_static
