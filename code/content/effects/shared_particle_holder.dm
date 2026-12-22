// Assoc list of particle type/key -> list of particle holder handles. Handles, not holders: a holder deleted
// elsewhere stops resolving instead of being kept alive by the pool. Each holder counts its own users and is
// qdel'd when the last one leaves, so no pooled handle ever outlives an unqdel'd holder.
GLOBAL_LIST_EMPTY(shared_particles) //: list(text = list(null|num|text))

//A more abstract version of particle holder not bound to a specific object
/obj/effect/abstract/shared_particle_holder
	name = "shared particle holder"
	desc = "How are you reading this? Please make a bug report :)"
	appearance_flags = KEEP_APART|KEEP_TOGETHER|TILE_BOUND|PIXEL_SCALE|LONG_GLIDE|RESET_COLOR
	vis_flags = VIS_INHERIT_PLANE
	layer = ABOVE_MOB_LAYER
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	anchored = TRUE
	/// Holds info about how this particle emitter works
	/// See \code\__DEFINES\particles.dm
	var/particle_flags = NONE as num
	/// How many atoms currently show this holder in their vis_contents.
	var/shared_users = 0 as num

CAPABILITIES(/obj/effect/abstract/shared_particle_holder)
	setup(PROC_REF(install_shared_particles))
	param(nameof(particle_path), pos = 1)
	param(nameof(particle_flags), pos = 2)

/// The particles a holder shows (its constructor param).
/obj/effect/abstract/shared_particle_holder/var/particle_path = /particles/smoke //: path

/obj/effect/abstract/shared_particle_holder/proc/install_shared_particles() as null
	// Shouldn't exist outside of nullspace
	moveToNullspace()
	particles = new particle_path()


/* Adds (or creates and adds) a shared particle holder
 * Shared particle holders are held in nullspace and added to vis_contents of all atoms using it
 * in order to save clientside performance by making clients only render 3-5 particle holders
 * for 400 objects using them. This should be prioritized over normal particles when possible if it is known
 * that there will be a lot of objects using certain particles.
 * custom_key can be used to create a new pool of already existing particle type in case you're planning to edit holder's color or properties
 * pool_size controls how many particle holders per type are created. Any objects over this cap will pick an existing holder from the pool.
 *
 * Now, this code seems fucked up, that's because this is meant to support both objects (and mobs) and turfs, *however* areas are special
 * and don't have vis_contents, so to avoid copypaste code we do this weirdness
 */
/atom/proc/add_shared_particles(particle_type /*: path */, custom_key = null as text, particle_flags = NONE as num, pool_size = 3 as num) as /obj/effect/abstract/shared_particle_holder
	var/atom/movable/play_pretend = src
	var/particle_key = custom_key || "[particle_type]"
	if (!GLOB.shared_particles[particle_key])
		var/obj/effect/abstract/shared_particle_holder/first_holder = new(null, particle_type, particle_flags)
		first_holder.shared_users = 1
		GLOB.shared_particles[particle_key] = list(handle_of(first_holder))
		vis_add(play_pretend, first_holder)
		return first_holder

	var/list/type_holders /*: list(null|num|text) */ = GLOB.shared_particles[particle_key]
	var/list/live_holders /*: list(/obj/effect/abstract/shared_particle_holder) */ = list()
	for (var/holder_handle in type_holders.Copy())
		var/obj/effect/abstract/shared_particle_holder/particle_holder = handle_get(holder_handle)
		if (!particle_holder)
			type_holders -= holder_handle // deleted elsewhere
			continue
		live_holders += particle_holder
		if (particle_holder in play_pretend.vis_contents)
			return particle_holder

	if (length(live_holders) < pool_size)
		var/obj/effect/abstract/shared_particle_holder/new_holder = new(null, particle_type, particle_flags)
		type_holders += handle_of(new_holder)
		vis_add(play_pretend, new_holder)
		new_holder.shared_users = 1
		return new_holder

	var/obj/effect/abstract/shared_particle_holder/particle_holder = pick(live_holders)
	vis_add(play_pretend, particle_holder)
	particle_holder.shared_users++
	return particle_holder

/area/add_shared_particles(particle_type /*: path */, custom_key = null as text, particle_flags = NONE as num, pool_size = 3 as num)
	CRASH("add_shared_particles was called on an area [src] ([type]) trying to add [particle_type]! Only turfs and movables support shared particles.")

/* Removes shared particles from object's vis_contents and disposes of it if nothing uses that type/key of particle
 * particle_key can be either a type (if no custom_key was passed) or said custom_key
 */
/atom/proc/remove_shared_particles(particle_key /*: path|text */) as null
	if (!particle_key)
		return

	if (ispath(particle_key))
		particle_key = "[particle_key]"

	if (!GLOB.shared_particles[particle_key])
		return

	var/atom/movable/play_pretend = src
	var/list/type_holders /*: list(null|num|text) */ = GLOB.shared_particles[particle_key]
	for (var/holder_handle in type_holders.Copy())
		var/obj/effect/abstract/shared_particle_holder/particle_holder = handle_get(holder_handle)
		if (!particle_holder)
			type_holders -= holder_handle // deleted elsewhere
			continue
		if (!(particle_holder in play_pretend.vis_contents))
			continue

		vis_remove(play_pretend, particle_holder)
		particle_holder.shared_users--
		if (particle_holder.shared_users <= 0)
			type_holders -= holder_handle
			spent(particle_holder)
		if (!length(type_holders))
			if(GLOB.shared_particles)
				GLOB.shared_particles -= particle_key
		return

/area/remove_shared_particles(particle_key /*: path|text */)
	CRASH("remove_shared_particles was called on an area [src] ([type]) trying to add [particle_key]! Only turfs and movables support shared particles.")

