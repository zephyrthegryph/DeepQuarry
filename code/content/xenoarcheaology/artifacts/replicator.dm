/obj/machinery/replicator
	name = "alien machine"
	desc = "It's some kind of pod with strange wires and gadgets all over it."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "borgcharger0(old)"
	density = TRUE

	use_power = USE_POWER_IDLE

	var/spawn_progress_time = 0 as num
	var/max_spawn_time = 50 as num
	var/last_process_time = 0 as num

	var/list/construction //: list(text = record(type = path, background = text, icon = text, foreground = text))
	var/list/spawning_types = list() /* ALLOW(instance_list): d: filled in New() with the replicator's output table */ //: list(path)
	var/list/stored_materials = list() /* ALLOW(instance_list): d: consumed with pop() in step with spawning_types */ //: list(/mob/living|/obj/item)

	var/fail_message //: text|null

/// The machine's buttons: button text -> list("type", "background", "icon", "foreground"), rolled from what this kind makes (button_candidates()).
/obj/machinery/replicator/proc/roll_construction(datum/roller/R) as /list /*returns: list(text = list(text = null|path|text))*/
	var/static/list/icons /*: list(text = text) */ = list(
		"round" = "circle",
		"square" = "square",
		"diamond" = "gem",
		"heart" = "heart",
		"dog" = "dog",
		"human" = "user",
	)
	var/static/list/colors /*: list(text = text) */ = list(
		"toggle" = "pink",
		"switch" = "yellow",
		"lever" = "red",
		"button" = "black",
		"pad" = "white",
		"hole" = "black",
	)
	var/list/candidates = button_candidates()
	. = list()
	for(var/i in 1 to button_count(R))
		if(!length(candidates))
			break
		var/background = R.choose(list("yellow","purple","green","blue","red","orange","white"))
		var/icon = R.choose(icons)
		var/color = R.choose(colors)
		var/type = R.choose(candidates)
		candidates -= type
		.["a [background], [icon] shaped [color]"] = list("type" = type, "background" = background, "icon" = icons[icon], "foreground" = colors[color])

/// What this kind of replicator can make (a fresh list: roll_construction() takes from it).
/obj/machinery/replicator/proc/button_candidates() as /list /*returns: list(path|path /mob|path /obj/item)*/
	// /mob/living/simple_mob/mimic/crate, // // AI TEMPORARY REMOVAL, REPLACE BACK IN LIST WHEN FIXED
	var/static/list/viables /*: list(path) */ = list(
	/obj/item/roller,
	/obj/structure/closet/crate,
	/obj/structure/closet/acloset,
	/mob/living/simple_mob/mechanical/viscerator,
	/mob/living/simple_mob/mechanical/hivebot,
	/obj/item/analyzer,
	/obj/item/camera,
	/obj/item/flash,
	/obj/item/flashlight,
	/obj/item/healthanalyzer,
	/obj/item/multitool,
	/obj/item/paicard,
	/obj/item/radio,
	/obj/item/radio/headset,
	/obj/item/radio/beacon,
	/obj/item/autopsy_scanner,
	/obj/item/bikehorn,
	/obj/item/surgical/bonesetter,
	/obj/item/material/knife/butch,
	/obj/item/clothing/suit/caution,
	/obj/item/clothing/head/cone,
	/obj/item/tool/crowbar,
	/obj/item/clipboard,
	/obj/item/cell,
	/obj/item/surgical/circular_saw,
	/obj/item/material/knife/machete/hatchet,
	/obj/item/handcuffs,
	/obj/item/surgical/hemostat,
	/obj/item/material/knife,
	/obj/item/flame/lighter,
	/obj/item/light/bulb,
	/obj/item/light/tube,
	/obj/item/pickaxe,
	/obj/item/shovel,
	/obj/item/weldingtool,
	/obj/item/tool/wirecutters,
	/obj/item/tool/wrench,
	/obj/item/tool/screwdriver,
	/obj/item/grenade/chem_grenade/cleaner,
	/obj/item/grenade/chem_grenade/metalfoam)
	return viables.Copy()

/// How many buttons it has.
/obj/machinery/replicator/proc/button_count(datum/roller/R) as num
	return R.number(5, 15)

/// What it says when it cannot make something.
/obj/machinery/replicator/proc/roll_fail_message(datum/roller/R) as text
	return span_notice("[icon2html(src,exterior_viewers(src))] a [R.choose(list("loud","soft","sinister","eery","triumphant","depressing","cheerful","angry"))] \
		[R.choose(list("horn","beep","bing","bleep","blat","honk","hrumph","ding"))] sounds and a \
		[R.choose(list("yellow","purple","green","blue","red","orange","white"))] \
		[R.choose(list("light","dial","meter","window","protrusion","knob","antenna","swirly thing"))] \
		[R.choose(list("swirls","flashes","whirrs","goes schwing","blinks","flickers","strobes","lights up"))] on the \
		[R.choose(list("front","side","top","bottom","rear","inside"))] of [src]. A [R.choose(list("slot","funnel","chute","tube"))] opens up in the \
		[R.choose(list("front","side","top","bottom","rear","inside"))].")

/obj/machinery/replicator/proc/work_step(datum/act/timer/A) as num
	// Works while something is queued and it has power; a queue (its UI) or power wakes it.
	if(!spawning_types.len)
		last_process_time = 0
		return PROCESS_KILL
	if(!powered())
		last_process_time = 0
		return work_wait_for_power(src)
	if(!last_process_time)
		STAMP(src, last_process_time, CLOCK_WORLD)
	if(spawning_types.len && powered())
		spawn_progress_time += world.time - last_process_time
		if(spawn_progress_time > max_spawn_time)
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] pings!"))

			var/obj/source_material = pop(stored_materials)
			var/spawn_type = pop(spawning_types)
			var/obj/spawned_obj = new spawn_type(src.loc)
			if(source_material)
				if(length(source_material.name) < MAX_MESSAGE_LEN)
					spawned_obj.name = "[source_material] " +  spawned_obj.name
				if(length(source_material.desc) < MAX_MESSAGE_LEN * 2)
					if(spawned_obj.desc)
						spawned_obj.desc += " It is made of [source_material]."
					else
						spawned_obj.desc = "It is made of [source_material]."
				spent(source_material)

			spawn_progress_time = 0
			max_spawn_time = rand(30,100)

			if(!spawning_types.len || !length(stored_materials))
				set_use_power(USE_POWER_IDLE)
				set_icon_state("borgcharger0(old)")

		else if(prob(5))
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] [pick("clicks","whizzes","whirrs","whooshes","clanks","clongs","clonks","bangs")]."))

	STAMP(src, last_process_time, CLOCK_WORLD)

CAPABILITIES(/obj/machinery/replicator)
	rolls(nameof(construction), PROC_REF(roll_construction))
	rolls(nameof(fail_message), PROC_REF(roll_fail_message))
	configure(uses_power(idle = 100, active = 1000))
	started_work(step = PROC_REF(work_step))
	interface("XenoarchReplicator")
	ui_shape(tgui_construction = list_of(row(key = schema_text(), background = schema_text(), icon = schema_text(), foreground = schema_text())))
	without("ui_open")
	op("construct", ui_act("construct", arg("key", schema_text(4096))), then(PROC_REF(ui_act_construct)))
	op("insert", item(/obj/item), label("Insert"), needs(req(PROC_REF(insert_refusal))), then(PROC_REF(insert_op)))
	ref_many(nameof(stored_materials))

/// /obj/machinery/replicator's window data.
/obj/machinery/replicator/ui_data(datum/act/eval/A)
	var/list/data = list()
	var/list/buttons /*: list(list(text = path|text)) */ = list()
	for(var/key in construction)
		var/list/button /*: list(text = path|text) */ = construction[key]
		buttons += list(list("key" = key, "background" = button["background"], "icon" = button["icon"], "foreground" = button["foreground"]))
	data["tgui_construction"] = buttons
	return data

/obj/machinery/replicator/proc/ui_act_construct(datum/act/op/A, key_arg as text) as null
	var/key = key_arg
	if(key in construction)
		if(LAZYLEN(stored_materials) > LAZYLEN(spawning_types))
			if(LAZYLEN(spawning_types))
				visible_message(span_notice("[icon2html(src,exterior_viewers(src))] a [pick("light","dial","display","meter","pad")] on [src]'s front [pick("blinks","flashes")] [pick("red","yellow","blue","orange","purple","green","white")]."))
			else
				visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src]'s front compartment slides shut."))
			var/list/button /*: list(text = path|text) */ = construction[key]
			spawning_types.Add(button["type"])
			spawn_progress_time = 0
			set_use_power(USE_POWER_ACTIVE)
			set_icon_state("borgcharger1(old)")
		else
			visible_message(fail_message)

/// Requirement: no armblades, no grabs (an item that cannot be let go of). What is in the hand needs no accessibility check.
/// Why the held item cannot go in, or null: one null-or-reason requirement (admission.md D6), not a TRUE-or-text check.
/obj/machinery/replicator/proc/insert_refusal(datum/act/op/A) as /datum/msg/instance
	var/obj/item/held = A.held
	if(!istype(held) || !held.canremove)
		return msg_reason("you cannot put [held] into the machine")
	return null

/// The insert op: it passes the actor and the item to interaction_insert(), which the vore and clothing replicators override.
/obj/machinery/replicator/proc/insert_op(datum/act/op/A) as num
	interaction_insert(A.actor, A.held)
	return OP_OK

/obj/machinery/replicator/proc/interaction_insert(mob/living/user, obj/item/W) as num
	user.drop_item()
	W.forceMove(src)
	rel_add(src, nameof(stored_materials), W)
	act_message(user, src, others = span_notice(span_bold("%U%") + " inserts %I% into %T%."), item = W)
	return TRUE



//////////////////////////////
//////VORE-MOB REPLICATOR/////
//////////////////////////////
/obj/machinery/replicator/vore
	name = "alien machine"
	desc = "It's some kind of pod with strange wires and gadgets all over it. This one appears to have a humanoid shaped slot as an input. It has depictions of various creatures on the buttons." //Explain to the user that it turns people into mobs.
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "borgcharger0(old)"
	var/quantity = 18 as num //This needs to be replaced with a GUI that lets you select the item you want.
	var/list/viable_mobs //: list(path /mob)
	//Mostly friendly mobs, but occasionally some dangerous ones.
	//So if xenoarch isn't careful and is just shoving items willy-nilly without taking the proper precautions they can end up in a bit of trouble!


/obj/machinery/replicator/vore/button_candidates()
	return viable_mobs.Copy()

/obj/machinery/replicator/vore/button_count(datum/roller/R)
	return quantity

/obj/machinery/replicator/vore/work_step(datum/act/timer/A)
	// Works while something is queued and it has power; a queue (its UI) or power wakes it.
	if(!spawning_types.len)
		last_process_time = 0
		return PROCESS_KILL
	if(!powered())
		last_process_time = 0
		return work_wait_for_power(src)
	if(!last_process_time)
		STAMP(src, last_process_time, CLOCK_WORLD)
	if(spawning_types.len && powered())
		spawn_progress_time += world.time - last_process_time
		if(spawn_progress_time > max_spawn_time)
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] pings!"))

			var/obj/source_material = pop(stored_materials)
			var/spawn_type = pop(spawning_types)
			var/mob/living/simple_mob/new_mob = new spawn_type(src.loc) //The MOB that's spawned in.

			if(source_material)
				if(length(source_material.name) < MAX_MESSAGE_LEN)
					new_mob.name = "[source_material] " +  new_mob.name
				if(length(source_material.desc) < MAX_MESSAGE_LEN * 2)
					if(new_mob.desc)
						new_mob.desc += " It is made of [source_material]."
					else
						new_mob.desc = "It is made of [source_material]."
			//Did they use an item? If so, we're done here.

			//Did they put a micro in it?
			if(istype(source_material,/obj/item/holder/micro))
				var/obj/item/holder/micro/micro_holder = source_material
				var/mob/mob_to_be_changed = micro_holder.held_mob
				var/mob/living/M = mob_to_be_changed
				//Start of mob code shamelessly ripped from mouseray
				M.tf_into(new_mob)

			//Did they put a person in it?
			else if(isliving(source_material))
				var/mob/living/M = source_material
				//Start of mob code shamelessly ripped from mouseray
				M.tf_into(new_mob)

			spawn_progress_time = 0
			max_spawn_time = rand(30,100)

			if(!spawning_types.len || !length(stored_materials))
				set_use_power(USE_POWER_IDLE)
				set_icon_state("borgcharger0(old)")

		else if(prob(5))
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] [pick("clicks","whizzes","whirrs","whooshes","clanks","clongs","clonks","bangs")]."))

	STAMP(src, last_process_time, CLOCK_WORLD)


/// Requirement: also no possessed or vore-blacklisted items.
/obj/machinery/replicator/vore/insert_refusal(datum/act/op/A)
	. = ..()
	var/obj/item/held = A.held
	if(isnull(.) && (held.possessed_voice || is_type_in_list(held, GLOB.item_vore_blacklist)))
		return msg_reason("you cannot put [held] into the machine")

/obj/machinery/replicator/vore/interaction_insert(mob/living/user, obj/item/W)
	return consent_insert_stage(user, W, list())

/obj/machinery/replicator/vore/proc/consent_insert_stage(mob/living/user, obj/item/W, list/consent_answers) as num
	if(istype(W, /obj/item/holder/micro)) //Are you putting a micro in it?
		var/obj/item/holder/micro/micro_holder = W
		var/mob/living/inserted_mob = micro_holder.held_mob //Get the actual mob.
		if(!pref_allowed(inserted_mob, user, PREF_TRANSFORM)) //Do they allow TF?
			to_chat(user, span_notice("You cannot put \the [W] into the machine. [PREF_REFUSAL]"))
			return TRUE
		if(inserted_mob.stat == DEAD) //Hey medical...
			to_chat(user, span_notice("[W] is dead."))
			return TRUE
		if(inserted_mob.tf_mob_holder)
			to_chat(user, span_notice("[W] must be in their original form."))
			return TRUE
		if(inserted_mob.client)
			var/response //Let's see if they are SURE they accept the fact they will be a clothing, plushie, or something else.
			var/_answer_k351 = consent_answers["k351"]
			if(isnull(_answer_k351))
				open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k351", question = "Are you -sure- you want to be put in this machine?\n(This machine will turn you into one of the various types of mobs in the game.)", title = "WARNING: Are you sure you want to be put in the machine and transformed?", choices = list("No", "Certain"))
				return
			response = _answer_k351
			if(response != "Certain") //If they don't agree, stop.
				to_chat(user, span_notice("[W] stops you from placing them in the machine."))
				return TRUE
			else //If they /do/ agree, give them one last chance.
				var/_answer_k356 = consent_answers["k356"]
				if(isnull(_answer_k356))
					open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k356", question = "This is the last warning: Are you absolutely certain you want to be transformed into a mob?", title = "WARNING: FINAL CHANCE!", choices = list("No", "Certain"))
					return
				response = _answer_k356
				if(response != "Certain")
					to_chat(user, span_notice("[W] stops you from placing them in the machine."))
					return TRUE
				if(isvoice(inserted_mob) || W.loc == src) //Sanity.
					return TRUE
				log_and_message_admins("has just placed [inserted_mob] into a mob transformation machine.", user)
		else
			to_chat(user, span_notice("You cannot put \the [W] into the machine. ((The micro must be connected to the server.))"))
			return TRUE
	else if(istype(W,/obj/item/grab)) //Is someone being shoved into the machine?
		var/obj/item/grab/the_grab = W
		var/mob/living/inserted_mob = the_grab?.grab_target() //Get the mob that is grabbed.
		if(!pref_allowed(inserted_mob, user, PREF_TRANSFORM))
			to_chat(user, span_notice("You cannot put \the [W] into the machine. [PREF_REFUSAL]"))
			return TRUE
		if(inserted_mob.stat == DEAD)
			to_chat(user, span_notice("[W] is dead."))
			return TRUE
		if(inserted_mob.tf_mob_holder)
			to_chat(user, span_notice("[W] must be in their original form."))
			return TRUE
		if(inserted_mob.client)
			var/response
			var/_answer_k380 = consent_answers["k380"]
			if(isnull(_answer_k380))
				open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k380", question = "Are you -sure- you want to be put in this machine?\n(This machine will turn you into one of the various types of mobs in the game.)", title = "WARNING: Are you sure you want to be put in the machine and transformed?", choices = list("No", "Certain"))
				return
			response = _answer_k380
			if(response != "Certain")
				to_chat(user, span_notice("[W] stops you from placing them in the machine."))
				return TRUE
			else
				var/_answer_k385 = consent_answers["k385"]
				if(isnull(_answer_k385))
					open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k385", question = "This is the last warning: Are you absolutely certain you want to be transformed into a mob?", title = "WARNING: FINAL CHANCE!", choices = list("No", "Certain"))
					return
				response = _answer_k385
				if(response != "Certain")
					to_chat(user, span_notice("[W] stops you from placing them in the machine."))
					return TRUE
				if(isvoice(inserted_mob) || W.loc == src)
					return TRUE
				log_and_message_admins("has just placed [inserted_mob] into a mob transformation machine.", user)
				user.drop_item() //Dropping a grab destroys it.
				//Grabs require a bit of extra work.
				//We want them to drop their clothing/items as well.
				if(ishuman(inserted_mob)) //So, this WORKS. Works very well!
					var/mob/living/carbon/human/inserted_human = inserted_mob
					for(var/obj/item/I in inserted_mob)
						if(istype(I, /obj/item/implant) || istype(I, /obj/item/nif))
							continue
						inserted_human.drop_from_inventory(I)
				inserted_mob.forceMove(src)
				rel_add(src, nameof(stored_materials), inserted_mob)
				act_message(user, src, others = span_filter_notice(span_bold("%U%") + " inserts \the [inserted_mob] into %T%."))
				return TRUE
		else
			to_chat(user, span_notice("You cannot put \the [W] into the machine. ((The micro must be connected to the server.))"))
			return TRUE
	else if(istype(W, /obj/item/holder/mouse)) //No you can't turn your army of mice into giant rats.
		to_chat(user, span_notice("You cannot put \the [W] into the machine. The machine reads 'NOT ENOUGH BIOMASS'."))
		return TRUE
	user.drop_item() //Put the micro on the floor (or drop the item)
	if(istype(W, /obj/item/holder/micro)) //I hate this but it's the only way to get their stuff to drop.
		var/obj/item/holder/micro/micro_holder = W
		var/mob/living/inserted_mob = micro_holder.held_mob //Get the actual mob.
		if(ishuman(inserted_mob)) //Only humans have the drop_from_inventory proc.
			var/mob/living/carbon/human/inserted_human = inserted_mob
			for(var/obj/item/I in inserted_human) //Drop any remaining items! This only really seems to affect hands.
				if(istype(I, /obj/item/implant) || istype(I, /obj/item/nif))
					continue
				inserted_human.drop_from_inventory(I)
			//Now that we've dropped all the items they have, let's shove them back into the micro holder.
	W.forceMove(src)
	rel_add(src, nameof(stored_materials), W)
	act_message(user, src, others = span_filter_notice(span_bold("%U%") + " inserts %I% into %T%."), item = W)
	return TRUE




//////////////////////////////
//////CLOTHING REPLICATOR/////
//////////////////////////////

/obj/machinery/replicator/clothing
	name = "alien machine"
	desc = "It's some kind of pod with strange wires and gadgets all over it. This one appears to have a humanoid shaped slot as an input and images of various objects on the buttons." //This hole was made for me!
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "borgcharger0(old)"
	var/quantity = 35 as num //This needs to be replaced with a GUI that lets you select the item you want.
	var/list/viable_items //: list(path /obj/item)
		//Fishing hat was going to be added, but it was simply too powerful for this world.

/obj/machinery/replicator/clothing/button_candidates()
	return viable_items.Copy()

/obj/machinery/replicator/clothing/button_count(datum/roller/R)
	return quantity

/obj/machinery/replicator/clothing/work_step(datum/act/timer/A)
	// Works while something is queued and it has power; a queue (its UI) or power wakes it.
	if(!spawning_types.len)
		last_process_time = 0
		return PROCESS_KILL
	if(!powered())
		last_process_time = 0
		return work_wait_for_power(src)
	if(!last_process_time)
		STAMP(src, last_process_time, CLOCK_WORLD)
	if(spawning_types.len && powered())
		spawn_progress_time += world.time - last_process_time
		if(spawn_progress_time > max_spawn_time)
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] pings!"))

			var/obj/source_material = pop(stored_materials)
			var/spawn_type = pop(spawning_types)
			var/obj/item/spawned_obj = new spawn_type(src.loc)
			var/original_name = spawned_obj.name //Get the item's name before it's prefixed. Used for micro code.
			if(source_material)
				if(length(source_material.name) < MAX_MESSAGE_LEN)
					spawned_obj.name = "[source_material] " +  spawned_obj.name
				if(length(source_material.desc) < MAX_MESSAGE_LEN * 2)
					if(spawned_obj.desc)
						spawned_obj.desc += " It is made of [source_material]."
					else
						spawned_obj.desc = "It is made of [source_material]."
			if(istype(source_material,/obj/item/holder/micro))
				var/obj/item/holder/micro/micro_holder = source_material //Tells the machine that a micro is the material being used
				var/mob/mob_to_be_changed = micro_holder.held_mob //Get the mob.
				var/mob/living/M = mob_to_be_changed
				M.tf_into(spawned_obj, TRUE, original_name)

			else if(isliving(source_material))//Did they shove a person in there normally?
				var/mob/living/M = source_material //If so, this cuts down the work we have to do!
				M.tf_into(spawned_obj, TRUE, original_name)

			spawn_progress_time = 0
			max_spawn_time = rand(30,100)

			if(!spawning_types.len || !length(stored_materials))
				set_use_power(USE_POWER_IDLE)
				set_icon_state("borgcharger0(old)")

		else if(prob(5))
			src.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] [src] [pick("clicks","whizzes","whirrs","whooshes","clanks","clongs","clonks","bangs")]."))

	STAMP(src, last_process_time, CLOCK_WORLD)

/// Requirement: also no possessed or vore-blacklisted items.
/obj/machinery/replicator/clothing/insert_refusal(datum/act/op/A)
	. = ..()
	var/obj/item/held = A.held
	if(isnull(.) && (held.possessed_voice || is_type_in_list(held, GLOB.item_vore_blacklist)))
		return msg_reason("you cannot put [held] into the machine")

/obj/machinery/replicator/clothing/interaction_insert(mob/living/user, obj/item/W)
	return consent_insert_stage(user, W, list())

/obj/machinery/replicator/clothing/proc/consent_insert_stage(mob/living/user, obj/item/W, list/consent_answers) as num
	if(istype(W, /obj/item/holder/micro) || istype(W, /obj/item/holder/mouse)) //Are you putting a micro/mouse in it?
		var/obj/item/holder/micro/micro_holder = W
		var/mob/living/inserted_mob = micro_holder.held_mob //Get the actual mob.
		if(!pref_allowed(inserted_mob, user, PREF_TRANSFORM)) //Do they allow TF?
			to_chat(user, span_notice("You cannot put \the [W] into the machine. [PREF_REFUSAL]"))
			return TRUE
		if(inserted_mob.stat == DEAD) //Hey medical...
			to_chat(user, span_notice("[W] is dead."))
			return TRUE
		if(inserted_mob.tf_mob_holder) //No recursion!!!
			to_chat(user, span_notice("[W] must be in their original form."))
			return TRUE
		if(inserted_mob.client)
			var/response //Let's see if they are SURE they accept the fact they will be a clothing, plushie, or something else.
			var/_answer_k604 = consent_answers["k604"]
			if(isnull(_answer_k604))
				open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k604", question = "Are you -sure- you want to be put in this machine?\n(This machine can turn you into various clothing, footwear, plushies, and other miscellaneous objects. This means that more likely than not, you will be used as whatever object is used. Make certain your preferences align with this possibility.)", title = "WARNING: Are you sure you want to be put in the machine and transformed?", choices = list("No", "Certain"))
				return
			response = _answer_k604
			if(response != "Certain") //If they don't agree, stop.
				to_chat(user, span_notice("[W] stops you from placing them in the machine."))
				return TRUE
			else //If they /do/ agree, give them one last chance.
				var/_answer_k609 = consent_answers["k609"]
				if(isnull(_answer_k609))
					open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k609", question = "This is the last warning: Are you absolutely certain you want to be transformed into an object and have the possibility of being used as such?", title = "WARNING: FINAL CHANCE!", choices = list("No", "I accept the possibilities"))
					return
				response = _answer_k609
				if(response != "I accept the possibilities")
					to_chat(user, span_notice("[W] stops you from placing them in the machine."))
					return TRUE
				if(isvoice(inserted_mob) || W.loc == src) //This is a sanity check to keep them from entering it multiple times.
					return TRUE
				log_and_message_admins("has just placed [inserted_mob] into an item transformation machine.", user)
		else
			to_chat(user, span_notice("You cannot put \the [W] into the machine. ((The micro must be connected to the server.))"))
			return TRUE
	else if(istype(W,/obj/item/grab)) //Is someone being shoved into the machine?
		var/obj/item/grab/the_grab = W
		var/mob/living/inserted_mob = the_grab?.grab_target() //Get the mob that is grabbed.
		if(!pref_allowed(inserted_mob, user, PREF_TRANSFORM))
			to_chat(user, span_notice("You cannot put \the [W] into the machine. [PREF_REFUSAL]"))
			return TRUE
		if(inserted_mob.stat == DEAD)
			to_chat(user, span_notice("[W] is dead."))
			return TRUE
		if(inserted_mob.tf_mob_holder)
			to_chat(user, span_notice("[W] must be in their original form."))
			return TRUE
		if(inserted_mob.client)
			var/response
			var/_answer_k633 = consent_answers["k633"]
			if(isnull(_answer_k633))
				open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k633", question = "Are you -sure- you want to be put in this machine?\n(This machine can turn you into various clothing, footwear, plushies, and other miscellaneous objects. This means that more likely than not, you will be used as whatever object is used. Make certain your preferences align with this possibility.)", title = "WARNING: Are you sure you want to be put in the machine and transformed?", choices = list("No", "Certain"))
				return
			response = _answer_k633
			if(response != "Certain")
				to_chat(user, span_notice("[W] stops you from placing them in the machine."))
				return TRUE
			else
				var/_answer_k638 = consent_answers["k638"]
				if(isnull(_answer_k638))
					open_request(src, /datum/prompt/choice/replicator_consent, PROC_REF(consent_insert_answered), answerer = inserted_mob, instigator = user, source_item = W, consent_answers = consent_answers, consent_key = "k638", question = "This is the last warning: Are you absolutely certain you want to be transformed into an object and have the possibility of being used as such?", title = "WARNING: FINAL CHANCE!", choices = list("No", "I accept the possibilities"))
					return
				response = _answer_k638
				if(response != "I accept the possibilities")
					to_chat(user, span_notice("[W] stops you from placing them in the machine."))
					return TRUE
				if(isvoice(inserted_mob) || W.loc == src)
					return TRUE
				log_and_message_admins("has just placed [inserted_mob] into an item transformation machine.", user)
				user.drop_item() //Dropping a grab destroys it.
				//Grabs require a bit of extra work.
				//We want them to drop their clothing/items as well.
				if(ishuman(inserted_mob)) //So, this WORKS. Works very well!
					var/mob/living/carbon/human/inserted_human = inserted_mob
					for(var/obj/item/I in inserted_mob)
						if(istype(I, /obj/item/implant) || istype(I, /obj/item/nif))
							continue
						inserted_human.drop_from_inventory(I)
				inserted_mob.forceMove(src)
				rel_add(src, nameof(stored_materials), inserted_mob)
				act_message(user, src, others = span_filter_notice(span_bold("%U%") + " inserts \the [inserted_mob] into %T%."))
				return TRUE
		else
			to_chat(user, span_notice("You cannot put \the [W] into the machine. ((They must be connected to the server.))"))
			return TRUE

	user.drop_item() //Put the micro on the floor (or drop the item)
	if(istype(W, /obj/item/holder/micro)) //I hate this but it's the only way to get their stuff to drop.
		var/obj/item/holder/micro/micro_holder = W
		var/mob/living/inserted_mob = micro_holder.held_mob //Get the actual mob.
		if(ishuman(inserted_mob)) //Only humans have the drop_from_inventory proc.
			var/mob/living/carbon/human/inserted_human = inserted_mob
			for(var/obj/item/I in inserted_human) //Drop any remaining items! This only really seems to affect hands.
				if(istype(I, /obj/item/implant) || istype(I, /obj/item/nif))
					continue
				inserted_human.drop_from_inventory(I)
			//Now that we've dropped all the items they have, let's shove them back into the micro holder.
	W.forceMove(src)
	rel_add(src, nameof(stored_materials), W)
	act_message(user, src, others = span_filter_notice(span_bold("%U%") + " inserts %I% into %T%."), item = W)
	return TRUE


CAPABILITIES(/obj/machinery/replicator/clothing)
	per_type(nameof(viable_items), PROC_REF(build_viable_items), copy_on_write = TRUE)
	interface("XenoarchReplicatorClothing")
	ui_shape(tgui_construction = list_of(row(key = schema_text(), background = schema_text(), icon = schema_text(), foreground = schema_text())))
	without("ui_open")
	op("construct", ui_act("construct", arg("key", schema_text(4096))), then(PROC_REF(ui_act_construct)))



/// Original insertion arguments remain weak while the prospective transformed mob answers.
/datum/prompt/choice/replicator_consent
	timeout = 0
	buttons = TRUE
	var/mob/instigator
	var/obj/item/source_item
	var/instigator_expected = FALSE as num
	var/source_item_expected = FALSE as num
	var/list/consent_answers //: list(text = /client|/datum|/file|json|list(/turf)|null|path)
	var/consent_key //: text|null

CAPABILITIES(/datum/prompt/choice/replicator_consent)
	ref_one(nameof(instigator), /mob)
	ref_one(nameof(source_item), /obj/item)

/datum/prompt/choice/replicator_consent/prepare(datum/act/A)
	. = ..()
	var/mob/captured_user = instigator
	var/obj/item/captured_item = source_item
	instigator_expected = !isnull(captured_user)
	source_item_expected = !isnull(captured_item)
	rel_clear(src, nameof(instigator))
	rel_clear(src, nameof(source_item))
	if(captured_user && !QDELETED(captured_user))
		rel_set(src, nameof(instigator), captured_user)
	if(captured_item && !QDELETED(captured_item))
		rel_set(src, nameof(source_item), captured_item)

/datum/prompt/choice/replicator_consent/recheck_extra()
	. = ..()
	if(.)
		return
	if(instigator_expected && QDELETED(instigator))
		return "gone"
	if(source_item_expected && QDELETED(source_item))
		return "gone"

/obj/machinery/replicator/vore/proc/consent_insert_answered(datum/act/request/A) as num
	if(!A.answer)
		return
	. = consent_insert_apply(A)
	SStgui.update_uis(src)
	return .

/obj/machinery/replicator/vore/proc/consent_insert_apply(datum/act/request/A) as num
	var/datum/prompt/choice/replicator_consent/ask = A.answer
	ask.consent_answers[ask.consent_key] = ask.value
	return consent_insert_stage(ask.instigator, ask.source_item, ask.consent_answers)

/obj/machinery/replicator/clothing/proc/consent_insert_answered(datum/act/request/A) as num
	if(!A.answer)
		return
	. = consent_insert_apply(A)
	SStgui.update_uis(src)
	return .

/obj/machinery/replicator/clothing/proc/consent_insert_apply(datum/act/request/A) as num
	var/datum/prompt/choice/replicator_consent/ask = A.answer
	ask.consent_answers[ask.consent_key] = ask.value
	return consent_insert_stage(ask.instigator, ask.source_item, ask.consent_answers)

/obj/machinery/replicator/clothing/proc/build_viable_items() as /list /*returns: list(path /obj/item|text)*/
	return list(
		/obj/item/clothing/accessory/ring,
		/obj/item/clothing/gloves/evening,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/under/swimsuit/black,
		/obj/item/clothing/under/shorts/black,
		/obj/item/clothing/under/dress/maid,
		/obj/item/clothing/suit/oversize,
		/obj/item/clothing/suit/kimono/red,
		/obj/item/toy/plushie/lizardplushie/kobold,
		/obj/item/toy/plushie/borgplushie/medihound,
		/obj/item/toy/plushie/marble_fox,
		/obj/item/toy/plushie/lizard,
		/obj/item/toy/plushie/tuxedo_cat,
		/obj/item/clothing/head/pin/flower,
		/obj/item/clothing/head/wizard,
		/obj/item/clothing/head/wizard/marisa,
		/obj/item/clothing/head/beret,
		/obj/item/clothing/head/that,
		/obj/item/clothing/head/bowler,
		/obj/item/clothing/shoes/hitops/red,
		/obj/item/clothing/shoes/boots/jackboots,
		/obj/item/clothing/shoes/boots/workboots,
		/obj/item/clothing/shoes/boots/workboots/toeless,
		VARIANT(/obj/item/clothing/shoes/flipflop),
		/obj/item/clothing/shoes/boots/duty,
		/obj/item/clothing/shoes/footwraps,
		/obj/item/storage/smolebrickcase,
		/obj/item/lipstick,
		/obj/item/material/fishing_rod/modern,
		/obj/item/inflatable_duck,
		/obj/item/toy/syndicateballoon,
		/obj/item/towel,
		/obj/item/bedsheet/rainbowdouble
		)

CAPABILITIES(/obj/machinery/replicator/vore)
	per_type(nameof(viable_mobs), PROC_REF(build_viable_mobs), copy_on_write = TRUE)

/obj/machinery/replicator/vore/proc/build_viable_mobs() as /list /*returns: list(path /mob/living/simple_mob)*/
	return list(
		/mob/living/simple_mob/animal/passive/fox,
		/mob/living/simple_mob/animal/passive/cow,
		/mob/living/simple_mob/animal/passive/chicken,
		/mob/living/simple_mob/animal/passive/opossum,
		/mob/living/simple_mob/animal/passive/mouse,
		/mob/living/simple_mob/animal/passive/mothroach,
		/mob/living/simple_mob/vore/rabbit,
		/mob/living/simple_mob/animal/goat,
		/mob/living/simple_mob/animal/sif/tymisian,
		/mob/living/simple_mob/vore/wolf/direwolf,
		/mob/living/simple_mob/vore/otie/friendly,
		/mob/living/simple_mob/vore/alienanimals/catslug,
		/mob/living/simple_mob/vore/alienanimals/teppi,
		/mob/living/simple_mob/vore/fennec,
		/mob/living/simple_mob/vore/xeno_defanged,
		/mob/living/simple_mob/vore/redpanda/fae,
		/mob/living/simple_mob/vore/aggressive/rat,
		/mob/living/simple_mob/vore/aggressive/panther,
		/mob/living/simple_mob/vore/aggressive/frog
		)
