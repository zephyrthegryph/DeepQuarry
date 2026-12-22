/obj/structure/gargoyle
	name = "statue"
	desc = "A very lifelike carving."
	density = TRUE
	anchored = TRUE
	var/initial_sleep as num|null
	var/initial_blind as num|null
	var/initial_is_shifted as num|null
	var/initial_lying as num|null
	var/initial_lying_prev as num|null
	var/wagging as num|null
	var/flapping as num|null
	max_integrity = 100
	// The integrity the statue started at when the mob was petrified (= mob vitality * endurance + 100).
	// Damage taken below this is transferred back to the mob on release; this is NOT
	// max_integrity, because a wounded mob petrifies into an already-weakened statue.
	var/original_int = 100 as num
	var/list/stored_examine //: list(text)
	var/identifier = "statue" as text
	var/material = "stone" as text
	var/adjective = "hardens" as text
	var/list/tail_lower_dirs //: list(num)
	var/image/tail_image
	/// The tinted snapshot of the petrified mob's layers, drawn as overlays (the tail is drawn from tail_image, its layer follows the facing).
	var/list/statue_layers //: list(/image|/mutable_appearance)

	var/can_revert = TRUE as num
	var/was_rayed = FALSE as num

/// The petrified mob (a relation view); the statue watches it every second while it holds one.
/obj/structure/gargoyle/var/mob/living/carbon/human/WR_gargoyle

CAPABILITIES(/obj/structure/gargoyle)
	per_type(nameof(tail_lower_dirs), PROC_REF(build_tail_lower_dirs), copy_on_write = TRUE)
	on_ending(TYPE_PROC_REF(/obj, ending_consequences))
	ref_one(nameof(WR_gargoyle))
	every(1 SECOND, then(PROC_REF(gargoyle_step)), when = nameof(WR_gargoyle))
	param(nameof(petrified), pos = 1, apply = PROC_REF(petrify_human), keep = FALSE)
	param(nameof(ident_ovr), pos = 2)
	param(nameof(mat_ovr), pos = 3)
	param(nameof(adj_ovr), pos = 4)
	param(nameof(tint_ovr), pos = 5)
	param(nameof(can_revert), pos = 6)
	param(nameof(discard_clothes), pos = 7)
	op("anchor", tool(TOOL_WRENCH), label("Wrench"), needs(req(PROC_REF(anchor_refusal))), starts(PROC_REF(anchoring_started)), wait(2 SECONDS), then(PROC_REF(attackby_tool_done)))
	op("item", item(/obj/item), label("Use"), when(req_actor_kind(/mob/living/silicon/robot, not = TRUE)), then(PROC_REF(interaction_item)))
	op("item_cyborg", item(/obj/item), label("Use"), when(req_actor_kind(/mob/living/silicon/robot)), then(PROC_REF(interaction_item_cyborg)))

/// The human petrified, and what the statue overrides of their look (its constructor params).
/obj/structure/gargoyle/var/tmp/mob/living/carbon/human/petrified
/obj/structure/gargoyle/var/tmp/ident_ovr as text|null
/obj/structure/gargoyle/var/tmp/mat_ovr as text|null
/obj/structure/gargoyle/var/tmp/adj_ovr as text|null
/obj/structure/gargoyle/var/tmp/tint_ovr //: num|text|list(num)|null
/obj/structure/gargoyle/var/tmp/discard_clothes = FALSE as num

/// Applying the constructor subject petrifies it before that transient parameter is dropped.
/obj/structure/gargoyle/proc/petrify_human(mob/living/carbon/human/H) as null
	if(isspace(loc) || isopenspace(loc))
		set_anchored(FALSE)
	if(!istype(H) || !isturf(H.loc))
		return
	var/datum/trait_state/gargoyle/comp = H.get_trait_state(/datum/trait_state/gargoyle)
	var/tint = "#FFFFFF"
	if(comp)
		COOLDOWN_START(comp, cooldown, (15 SECONDS))
		rel_set(comp, nameof(comp.statue), src)
		comp.transformed = TRUE
		comp.paused = FALSE
		identifier = length(comp.identifier) > 0 ? comp.identifier : initial(identifier)
		material = length(comp.material) > 0 ? comp.material : initial(material)
		tint = length(comp.tint) > 0 ? comp.tint : initial(comp.tint)
		adjective = length(comp.adjective) > 0 ? comp.adjective : initial(adjective)
		if(copytext_char(adjective, -1) != "s")
			adjective += "s"
	rel_set(src, nameof(WR_gargoyle), H)

	if(H.get_effective_size(TRUE) < 0.5) // "So small! I can step over it!"
		set_density(FALSE)

	if(ident_ovr)
		identifier = ident_ovr
	if(mat_ovr)
		material = mat_ovr
	if(adj_ovr)
		adjective = adj_ovr
	if(tint_ovr)
		tint = tint_ovr

	if(H.tail_style?.clip_mask_state)
		clear_tail_lower_dirs()
	else if(H.tail_style)
		set_tail_lower_dirs(H.tail_style.lower_layer_dirs.Copy())

	set_max_integrity(H.get_endurance() + 100)
	original_int = H.vitality() * H.get_endurance() + 100
	update_integrity(original_int)
	name = "[identifier] of [H.name]"
	desc = "A very lifelike [identifier] made of [material]."
	var/list/description = H.examine(H)
	stored_examine = description
	set_description_fluff(H.get_description_fluff())

	if(H?.buckled_to())
		var/atom/movable/_tmp_buck_10 = H?.buckled_to()
		_tmp_buck_10.unbuckle_mob(H, TRUE)

	//calculate our tints
	var/list/RGB /*: list(num) */ = rgb2num(tint)

	var/colorr = rgb(RGB[1]*0.299, RGB[2]*0.299, RGB[3]*0.299)
	var/colorg = rgb(RGB[1]*0.587, RGB[2]*0.587, RGB[3]*0.587)
	var/colorb = rgb(RGB[1]*0.114, RGB[2]*0.114, RGB[3]*0.114)

	var/list/tint_color = list(colorr, colorg, colorb, "#000000")

	var/list/body_layers /*: list(num) */ = HUMAN_BODY_LAYERS
	var/list/other_layers /*: list(num) */ = HUMAN_OTHER_LAYERS
	var/list/layers = H.look_layers()
	for(var/i in 1 to TOTAL_LAYERS)
		if(i in other_layers)
			continue
		if(discard_clothes && !(i in body_layers))
			continue
		if(isnull(layers[i]))
			continue
		var/new_image = layers[i]
		if(istype(layers[i], /image) && (i in body_layers))
			var/image/old_image = layers[i]
			var/image/tinted = image(old_image)
			tinted.color = tint_color
			tinted.appearance_flags |= KEEP_TOGETHER // a layer made of parts (hair, a tail, the body) is tinted as one picture
			tinted.layer = old_image.layer
			new_image = tinted
			if(i == TAIL_LOWER_LAYER || i == TAIL_UPPER_LAYER || i == TAIL_UPPER_LAYER_HIGH)
				set_tail_image(tinted)
				continue
		add_statue_layers(new_image)

	initial_sleep = H.status_units(STAT_SLEEPING)
	initial_blind = H.status_units(STAT_BLINDED)
	initial_is_shifted = H.is_shifted
	transform = H.transform
	set_layer(H.layer)
	set_pixel_x(H.pixel_x)
	set_pixel_y(H.pixel_y)
	set_dir(H.dir)
	initial_lying = H.lying
	initial_lying_prev = round(STATE_GET(H, resting_flags, lying_prev)) // a number: lying_prev holds the mob's lying (0 or 1)
	H.set_sdisabilities(H.sdisabilities | MUTE)
	if(H.appearance_flags & PIXEL_SCALE)
		set_appearance_flags(appearance_flags | PIXEL_SCALE)
	wagging = H.wagging
	flapping = H.flapping
	H.toggle_tail(FALSE, FALSE)
	H.toggle_wing(FALSE, FALSE)
	act_message(H, null, MSG_SELF(span_warning("Your skin abruptly [adjective] as you turn to [material]!")), \
		MSG_OTHERS(span_warning("%U%'s skin rapidly [adjective] as they turn to [material]!")))
	H.forceMove(src)
	H.status_set(STAT_BLINDED, 0)
	H.status_set(STAT_SLEEPING, 0)
	H.set_canmove(0)

// the petrified gargoyle reverts, or crumbles.
/obj/structure/gargoyle/ending_consequences(cause as text, datum/by)
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(!gargoyle)
		..()
		return
	if(can_revert)
		unpetrify(deleting = FALSE) //don't delete if we're already deleting!
	else
		visible_message(span_warning("The [identifier] loses shape and crumbles into a pile of [material]!"))
	..()

/obj/structure/gargoyle/proc/gargoyle_step(datum/act/timer/A) as null
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(!gargoyle)
		consume(src)
		return
	if(gargoyle.stat == DEAD) //died while in statue state.
		unpetrify(deal_damage = TRUE, deleting = TRUE)
		return
	if(gargoyle.loc != src)
		set_can_revert(TRUE) //something's gone wrong, they escaped, lets not qdel them
		unpetrify(deal_damage = FALSE, deleting = TRUE)

/// Overheating (above 1600 C): the stone cracks.
/obj/structure/gargoyle/apply_heat_damage(amount as num)
	damage(amount * 0.1)

/obj/structure/gargoyle/examine_icon()
	var/icon/examine_icon = icon(icon=src.icon, icon_state=src.icon_state, dir=SOUTH, frame=1, moving=0)
	examine_icon.MapColors(rgb(77,77,77), rgb(150,150,150), rgb(28,28,28), rgb(0,0,0))
	return examine_icon

/obj/structure/gargoyle/get_mechanics_info(list/additional_information /*: list(text) */)
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(gargoyle)
		if(isspace(loc) || isopenspace(loc))
			return
		return "It can be [anchored ? "un" : ""]anchored with a wrench."

/obj/structure/gargoyle/examine(mob/user)
	. = ..()
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(gargoyle && stored_examine)
		. += "The [identifier] seems to have a bit more to them..."
		. += stored_examine
	return

/obj/structure/gargoyle/proc/unpetrify(deal_damage = TRUE as num, deleting = FALSE as num) as null
	if(deleting && loc?.release_refusal(src))
		return
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(!gargoyle)
		return
	var/datum/trait_state/gargoyle/comp = gargoyle.get_trait_state(/datum/trait_state/gargoyle)
	if(comp)
		COOLDOWN_START(comp, cooldown, (15 SECONDS))
		rel_clear(comp, nameof(comp.statue))
		comp.transformed = FALSE
	else
		if(was_rayed)
			revoke(gargoyle, granted_verb(/mob/living/carbon/human/proc/gargoyle_transformation), src)
	if(gargoyle.loc == src)
		gargoyle.forceMove(loc)
		gargoyle.transform = transform
		gargoyle.pixel_x = pixel_x
		gargoyle.pixel_y = pixel_y
		gargoyle.set_is_shifted(initial_is_shifted)
		gargoyle.set_dir(dir)
		gargoyle.set_lying(initial_lying)
		STATE_SET(gargoyle, resting_flags, lying_prev, initial_lying_prev)
		gargoyle.toggle_tail(wagging, FALSE)
		gargoyle.toggle_wing(flapping, FALSE)
	gargoyle.set_sdisabilities(gargoyle.sdisabilities & (~MUTE))
	gargoyle.status_set(STAT_BLINDED, initial_blind)
	gargoyle.status_set(STAT_SLEEPING, initial_sleep)
	gargoyle.canmove = 1
	gargoyle.update_canmove()
	var/hurtmessage = ""
	if(deal_damage)
		if(get_integrity() < original_int)
			var/f = (original_int - get_integrity()) / 10
			for (var/x in 1 to 10)
				gargoyle.injure(INJURY_BLUNT, f, ran_zone(), src)
			hurtmessage = " " + span_bold("You feel your body take the damage that was dealt while being [material]!")
	set_alpha(0)
	act_message(gargoyle, null, MSG_SELF(span_warning("Your skin reverts, freeing your movement once more![hurtmessage]")), \
		MSG_OTHERS(span_warning("%U%'s skin rapidly reverts, returning them to normal!")))
	gargoyle = null
	if(deleting)
		consume(src)

/obj/structure/gargoyle/return_air()
	return return_air_for_internal_lifeform()

/obj/structure/gargoyle/return_air_for_internal_lifeform(mob/living/lifeform)
	var/air_type = /datum/gas_mixture/belly_air
	if(istype(lifeform))
		air_type = lifeform.get_perfect_belly_air_type()
	var/datum/gas_mixture/air = new air_type(1000)
	return air

/obj/structure/gargoyle/proc/damage(amount as num) as null
	if(was_rayed)
		return //gargoyle quick regenerates, the others don't, so let's not have them getting too damaged
	take_damage(amount, BRUTE, MELEE, sound_effect = FALSE)

/obj/structure/gargoyle/smashed_by(datum/act/hit/generic/A)
	var/mob/user = A.attacker
	var/damage = A.damage
	var/attack_message = A.attack_verb || "hits"
	user.do_attack_animation(src)
	act_message(user, src, others = span_danger("%U% [attack_message] %T%!"))
	damage(damage)
	return OP_OK

/// Old attackby with a wrench: anchor or free the statue (not over open space).
/// A statue is not anchored over space.
/obj/structure/gargoyle/proc/anchor_refusal(datum/act/op/A) as text
	return read_once(isspace(loc) || isopenspace(loc)) ? "you can't anchor that here" : null

/obj/structure/gargoyle/proc/anchoring_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/// Old attackby: feed the petrified gargoyle's catch, or hit the statue.
/obj/structure/gargoyle/proc/interaction_item(datum/act/op/A) as num
	return gargoyle_item_used(A, TRUE)

/// A cyborg's module only hits the statue (it never fed the gargoyle).
/obj/structure/gargoyle/proc/interaction_item_cyborg(datum/act/op/A) as num
	return gargoyle_item_used(A, FALSE)

/obj/structure/gargoyle/proc/gargoyle_item_used(datum/act/op/A, may_feed as num) as num
	var/mob/living/user = A.actor
	var/obj/item/W = A.held
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(may_feed && gargoyle && vore_selected_of(gargoyle) && STATE_GET(gargoyle, living_misc, trash_catching))
		if(istype(W, /obj/item/grab) || istype(W, /obj/item/holder))
			gargoyle.vore_attackby(W, user, I_HELP) // feeding the statue its catch is a peaceful use
			return OP_OK
		if(living_rules_of(gargoyle).adminbus_trash || edible_trash_item(W) && STATE_PEEK(W, item_misc, trash_eatable) && !is_type_in_list(W, GLOB.item_vore_blacklist))
			to_chat(user, span_warning("You slip [W] into [gargoyle]'s [lowertext(vore_selected_of(gargoyle).name)] ."))
			user.drop_item()
			vore_selected_of(gargoyle).nom_atom(W)
			return OP_OK
		return OP_OK
	if(!(W.flags & NOBLUDGEON))
		user.setClickCooldown(user.get_attack_speed(W))
		if(W.obj_damage_type())
			user.do_attack_animation(src)
			playsound(src, sounds_of(W).hit, 50, 1)
			damage(combat_of(W).force)
	return OP_OK

/obj/structure/gargoyle/proc/attackby_tool_done(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You [anchored ? "un" : ""]anchor the [src]."))
	set_anchored(!anchored)

/// The look: the petrified mob's layers; the tail rides above or below the body by the way the statue faces.
/obj/structure/gargoyle/draw(datum/look/look)
	..()
	for(var/layer_image in statue_layers)
		look.overlay(layer_image)
	if(tail_image)
		look.overlay(look_overlay_image(of = tail_image, layer = BODY_LAYER + ((dir in tail_lower_dirs) ? TAIL_LOWER_LAYER : TAIL_UPPER_LAYER)))

/obj/structure/gargoyle/hitby(atom/movable/source, datum/thrownthing/throwingdatum)
	var/mob/living/carbon/human/gargoyle = WR_gargoyle
	if(!gargoyle)
		return
	if(isitem(source) && vore_selected_of(gargoyle) && STATE_GET(gargoyle, living_misc, trash_catching))
		var/obj/item/I = source
		if(living_rules_of(gargoyle).adminbus_trash || edible_trash_item(I) && STATE_PEEK(I, item_misc, trash_eatable) && !is_type_in_list(I, GLOB.item_vore_blacklist))
			gargoyle.hitby(source, throwingdatum)
			return
	else if(isliving(source))
		var/mob/living/L = source
		if(can_throw_vore(gargoyle, L))
			var/drop_prey_setting = pref_setting(gargoyle, PREF_SPONT_PREY)
			if(drop_prey_setting != PREF_NO)
				pref_set(gargoyle, PREF_SPONT_PREY, PREF_NO)//Making sure the original gargoyle body is not the one getting throwvored instead.
			gargoyle.hitby(L, throwingdatum)
			if(drop_prey_setting != PREF_NO)
				pref_set(gargoyle, PREF_SPONT_PREY, drop_prey_setting)
			return
	return ..()

/obj/structure/gargoyle/proc/build_tail_lower_dirs() as /list /*returns: list(num)*/
	return list(NORTH, SOUTH)
