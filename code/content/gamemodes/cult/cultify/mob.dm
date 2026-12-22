/mob
	//thou shall always be able to see the Geometer of Blood

/mob/proc/cultify() as null
	return

/mob/observer/dead/cultify()
	if(icon_state != "ghost-narsie")
		set_icon('icons/mob/mob.dmi')
		set_icon_state("ghost-narsie")
		overlays = 0
		set_invisibility(INVISIBILITY_NONE)
		to_chat(src, span_sinister("Even as a non-corporal being, you can feel Nar-Sie's presence altering you. You are now visible to everyone."))

/mob/living/cultify()
	if(iscultist(src) && client)
		var/mob/living/simple_mob/construct/harvester/C = new(get_turf(src))
		mind.transfer_to(C)
		to_chat(C, span_sinister("The Geometer of Blood is overjoyed to be reunited with its followers, and accepts your body in sacrifice. As reward, you have been gifted with the shell of an Harvester.<br>Your tendrils can use and draw runes without need for a tome, your eyes can see beings through walls, and your mind can open any door. Use these assets to serve Nar-Sie and bring him any remaining living human in the world.<br>You can teleport yourself back to Nar-Sie along with any being under yourself at any time using your \"Harvest\" spell."))
		dust()
	else if(client)
		var/mob/observer/dead/G = (ghostize())
		G.set_icon('icons/mob/mob.dmi')
		G.set_icon_state("ghost-narsie")
		G.overlays = 0
		G.set_invisibility(INVISIBILITY_NONE)
		to_chat(G, span_sinister("You feel relieved as what's left of your soul finally escapes its prison of flesh."))

		var/datum/antagonist/cultist/cult = antag_cult()
		rel_add(cult, nameof(cult.harvested), G.mind)
	else
		dust()

/mob/proc/see_narsie(obj/singularity/narsie/large/N, dir as num) as null
	var/image/narsimage = STATE_GET(src, mob_misc, narsimage)
	var/image/narglow = STATE_GET(src, mob_misc, narglow)
	if(N.chained)
		if(narsimage)
			spent(narsimage)
			spent(narglow)
		return
	if((N.z == z)&&(get_dist(N,src) <= (N.consume_range+10)) && !(N in exterior_seen(src)))
		if(!narsimage) //Create narsimage
			narsimage = image('icons/obj/narsie.dmi',loc,"narsie",9,1)
			STATE_SET(src, mob_misc, narsimage, narsimage)
			narsimage.mouse_opacity = 0
		if(!narglow) //Create narglow
			narglow = image('icons/obj/narsie.dmi',narsimage.loc,"glow-narsie",12,1)
			STATE_SET(src, mob_misc, narglow, narglow)
			narglow.mouse_opacity = 0
		//Else if no dir is given, simply send them the image of narsie
		var/new_x = 32 * (N.x - x) + N.pixel_x
		var/new_y = 32 * (N.y - y) + N.pixel_y
		narsimage.pixel_x = new_x
		narsimage.pixel_y = new_y
		narglow.pixel_x = new_x
		narglow.pixel_y = new_y
		image_anchor(narsimage, loc)
		image_anchor(narglow, loc)
		//Display the new narsimage to the player
		src << narsimage
		src << narglow
	else
		if(narsimage)
			spent(narsimage)
			spent(narglow)

