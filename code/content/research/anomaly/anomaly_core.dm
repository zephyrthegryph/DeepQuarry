/obj/item/assembly/signaler/anomaly
	name = "anomaly core"
	desc = "The neutralized core of an anomaly. It'd probably be valuable for research."
	icon_state = "anomaly_core"

	var/anomaly_type = /obj/effect/anomaly //: path|null
	var/worth = 250 as num // Pricey... Should be hard-ish to obtain.
	special_handling = TRUE

/obj/item/assembly/signaler/anomaly/proc/register_sellable(datum/act/timer/A) as null
	if(worth)
		make_sellable(/datum/sellable)

/obj/item/assembly/signaler/anomaly/receive_signal(datum/signal/signal)
	if(!signal)
		return FALSE
	if(signal.encryption != code)
		return FALSE
	if(istype(loc, /obj/effect/anomaly))
		var/obj/effect/anomaly/anomaly = loc
		anomaly.anomalyNeutralize()
		return TRUE
	return FALSE


CAPABILITIES(/obj/item/assembly/signaler/anomaly)
	after_init(0, then(PROC_REF(register_sellable)))
	op("anomaly_analyze", item(/obj/item/analyzer), label("Analyze"), then(PROC_REF(anomaly_analyze)))
	op("anomaly_scan", item(/obj/item/anomaly_scanner), label("Scan"), then(PROC_REF(anomaly_scan)))
	op("anomaly_interaction_item", item(/obj/item/anomaly_releaser), label("Release"), needs(req(PROC_REF(releaser_fresh), silent = TRUE)), wait(3 SECONDS), then(PROC_REF(release_done)))

/// Old attackby's analyzer branch: read the field's frequency and code.
/obj/item/assembly/signaler/anomaly/proc/anomaly_analyze(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("Analyzing... [src]'s stabilized field is fluctuating along frequency [format_frequency(frequency)], code [code]."))
	return TRUE

/// Old attackby's anomaly scanner branch.
/obj/item/assembly/signaler/anomaly/proc/anomaly_scan(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("Sealed anomalous energies detected. Use of a releaser will unleash these energies."))
	return TRUE

/// The releaser in hand has not been used up.
/obj/item/assembly/signaler/anomaly/proc/releaser_fresh(datum/act/op/A) /*returns: path*/
	var/obj/item/anomaly_releaser/releaser = A.held
	return (istype(releaser) && !releaser.used) ? null : /datum/msg/req_silent

/// Unleash the sealed anomaly.
/obj/item/assembly/signaler/anomaly/proc/release_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/anomaly_releaser/releaser = A.held
	if(!anomaly_type || releaser.used)
		return

	user.unEquip(src, TRUE, drop_location())

	var/obj/effect/anomaly/anomaly = new anomaly_type(get_turf(src))
	anomaly.stabilize(releaser.will_anchor, releaser.has_core, releaser.gives_stats)

	if(!releaser.infinite)
		releaser.set_icon_state(releaser.used_icon_state)
		releaser.set_used(TRUE)
		releaser.name = "used " + releaser.name
		consume(src, user)

/obj/item/assembly/signaler/anomaly/flux
	name = "\improper flux anomaly core"
	desc = "The neutralized core of a flux anomaly. Touching it makes your skin tingle. It'd probably be valuable for research."
	icon_state = "flux_core"
	anomaly_type = /obj/effect/anomaly/flux

/obj/item/assembly/signaler/anomaly/flux/receive_signal()
	if(..())
		return
	if(ishuman(loc))
		var/mob/living/carbon/human/human = loc
		human.electrocute_act(5, src)
		return

	var/source = null
	if(connected())
		var/datum/cap_data/wires/wiring = connected()
		source = wiring.owner
	tesla_zap(source ? source : src, 2, 1000, FALSE, TRUE, 1)

/obj/item/assembly/signaler/anomaly/bluespace
	name = "\improper bluespace anomaly core"
	desc = "The neutralized core of a bluespace anomaly. It keeps phasing in and out of view. It'd probably be valuable for research."
	icon_state = "anomaly_core"
	anomaly_type = /obj/effect/anomaly/bluespace
	activation_cooldown = 15 SECONDS

/obj/item/assembly/signaler/anomaly/bluespace/receive_signal()
	if(..())
		return
	var/atom/movable/to_teleport = get_teleportable_container(src, container_flags = TELEPORT_CONTAINER_INCLUDE_SEALED_RIGSUIT|TELEPORT_CONTAINER_INCLUDE_CLOSET)
	if(!to_teleport)
		return
	if(isliving(to_teleport.loc))
		var/mob/living/creature = to_teleport.loc
		creature.drop_from_inventory(to_teleport, get_turf(creature))
	var/turf/teleportable_turf = get_turf(to_teleport)
	play_sfx(teleportable_turf, SFX_EFFECTS_PHASEIN)
	do_teleport(to_teleport, teleportable_turf, 4, channel = TELEPORT_CHANNEL_BLUESPACE)

/obj/item/assembly/signaler/anomaly/grav
	name = "\improper gravitational anomaly core"
	desc = "The neutralized core of a gravitational anomaly. It feels much heavier than it looks. It'd probably be valuable for research."
	icon_state = "grav_core"
	anomaly_type = /obj/effect/anomaly/grav

/obj/item/assembly/signaler/anomaly/grav/receive_signal()
	if(..())
		return
	for(var/obj/object in exterior_orange(2, get_turf(src)))
		if(!object.anchored)
			step_towards(object, src)
	for(var/mob/living/living in exterior_orange(2, get_turf(src)))
		if(!living.can_overcome_gravity())
			step_towards(living, src)

/obj/item/assembly/signaler/anomaly/dimensional
	name = "\improper dimensional anomaly core"
	desc = "The neutralized core of a dimensional anomaly. Objects reflected on its surface don't look quite right. It'd probably be valuable for research."
	icon_state = "dimensional_core"
	anomaly_type = /obj/effect/anomaly/dimensional
	activation_cooldown = 15 SECONDS

/obj/item/assembly/signaler/anomaly/dimensional/receive_signal()
	if(..())
		return
	var/turf/our_turf = get_turf(src)
	if(!our_turf)
		return
	var/theme_path = pick(subtypesof(/datum/dimension_theme))
	var/datum/dimension_theme/theme = new theme_path

	for(var/turf/turf as anything in RANGE_TURFS(1, our_turf))
		theme.apply_theme(turf, show_effect = TRUE, reinforced = FALSE)

/obj/item/assembly/signaler/anomaly/bioscrambler
	name = "\improper bioscrambler anomaly core"
	desc = "The neutralized core of a bioscrambler anomaly. It's squirming, as if moving. It'd probably be valuable for research."
	icon_state = "bioscrambler_core"
	anomaly_type = /obj/effect/anomaly/bioscrambler
	activation_cooldown = 10 SECONDS

/obj/item/assembly/signaler/anomaly/bioscrambler/receive_signal()
	if(..())
		return
	new /obj/effect/temp_visual/circle_wave/bioscrambler(get_turf(src))
	for(var/mob/living/carbon/nearby in exterior_hearers(1, get_turf(src)))
		randmutb(nearby)
		domutcheck(nearby, null)

/obj/item/assembly/signaler/anomaly/hallucination
	name = "\improper hallucination anomaly core"
	desc = "The neutralized core of a hallucination anomaly. It seems to be moving, but it's probably your imagination. It'd probably be valuable for research."
	icon_state = "hallucination_core"
	anomaly_type = /obj/effect/anomaly/hallucination
	activation_cooldown = 10 SECONDS

/obj/item/assembly/signaler/anomaly/hallucination/receive_signal()
	if(..())
		return
	for(var/mob/living/nearby_living in exterior_seen(get_turf(src), 2))
		if(has_trait(nearby_living, TRAIT_MADNESS_IMMUNE))
			continue

		if(nearby_living.is_blind())
			continue

		nearby_living.status_adjust(STAT_HALLUCINATING, 25)

/obj/item/assembly/signaler/anomaly/pyro
	name = "\improper pyroclastic anomaly core"
	desc = "The neutralized core of a pyroclastic anomaly. It feels warm to the touch. It'd probably be valuable for research."
	icon_state = "pyro_core"
	anomaly_type = /obj/effect/anomaly/pyro

/obj/item/assembly/signaler/anomaly/pyro/receive_signal()
	if(..())
		return
	var/turf/our_turf = get_turf(src)
	if(!our_turf)
		return
	play_sfx(our_turf, SFX_MAGIC_FIREBALL)
	for(var/turf/turf as anything in RANGE_TURFS(1, our_turf))
		our_turf.assume_gas(GAS_PHORON, 10, T20C)
		our_turf.hotspot_expose(700, 400)

/obj/item/assembly/signaler/anomaly/weather
	name = "\improper weather anomaly core"
	desc = "The neutralized core of a weather anomaly. The sound of thunder can be heard in the distance. It'd probably be valuable for research."
	icon_state = "weather_core"
	anomaly_type = /obj/effect/anomaly/weather

/obj/item/assembly/signaler/anomaly/weather/receive_signal()
	if(..())
		return
	var/turf/our_turf = get_turf(src)
	if(!our_turf)
		return
	var/list/possible_targets /*: list(/turf) */ = list()
	for(var/turf/turf as anything in RANGE_TURFS(2, our_turf))
		possible_targets += turf
	if(!length(possible_targets))
		return
	var/turf/target = pick(possible_targets)
	after(src, 1 SECONDS, GLOBAL_PROC_REF(lightning_strike), with = list(target))

/obj/item/assembly/signaler/anomaly/dust
	name = "\improper dust anomaly core"
	desc = "The neutralized core of a dust anomaly. It seems to leave some dirt on touch. It'd probably be valuable for research."
	icon_state = "dust_core"
	anomaly_type = /obj/effect/anomaly/dust

/obj/item/assembly/signaler/anomaly/dust/receive_signal()
	if(..())
		return
	new /obj/effect/temp_visual/circle_wave/dirt(get_turf(src))
	for(var/mob/living/carbon/human/person in exterior_seen(get_turf(src), 2))
		person.adjust_germ_level(rand(5, 10))
		if(HAS_SYNTHETIC_BIOLOGY(person))
			continue
		if(person.is_mouth_covered())
			continue
		if(!person.has_lungs())
			continue
		person.emote(prob(50) ? "cough" : "sneeze")
		person.status_at_least(STAT_WEAKENED, 2)
		person.body?.add_restriction(src, STAT_GAS_EXCHANGE, 0.3, 15 SECONDS) // dust coats the lungs
		if(prob(15))
			person.status_at_least(STAT_STUNNED, 2)
			to_chat(person, span_danger(pick("You have a coughing fit!", "You can't stop coughing!")), type = MESSAGE_TYPE_WARNING)
			after(src, 3 SECONDS, PROC_REF(extraCough), with = list(person))

/obj/item/assembly/signaler/anomaly/dust/proc/extraCough(mob/living/coughing) as null
	if(QDELETED(coughing))
		return
	coughing.emote("cough")
	after(coughing, 3 SECONDS, TYPE_PROC_REF(/mob, emote), with = list("cough"))
/*
/obj/item/assembly/signaler/anomaly/ectoplasm
	name = "\improper ectoplasm anomaly core"
	desc = "The neutralized core of an ectoplasmic anomaly. When you hold it close, you can hear faint murmuring from inside. It'd probably be valuable for research."
	icon_state = "dimensional_core"
	anomaly_type = /obj/effect/anomaly/ectoplasm
	activation_cooldown = 60 SECONDS
*/
