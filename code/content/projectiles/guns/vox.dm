/*
 * Vox Spike Thrower
 *  Alien pinning weapon.
 */

/obj/item/gun/launcher/spikethrower
	name = "spike thrower"
	desc = "A vicious alien projectile weapon. Parts of it quiver gelatinously, as though the thing is insectile and alive."

	COOLDOWN_DECLARE(regen_cooldown)
	var/spike_gen_time = 150 as num
	var/max_spikes = 5 as num
	release_force = 30
	icon = 'icons/obj/gun.dmi'
	icon_state = "spikethrower3"
	item_state = "spikethrower"
	fire_sound = SFX_WEAPONS_BLADESLICE
	fire_sound_text = "a strange noise"

/obj/item/gun/launcher/spikethrower/var/spikes = 5 as num
/// Regrows spikes every 2 s while short of them; full, the gate keeps it idle.
CAPABILITIES(/obj/item/gun/launcher/spikethrower)
	setup(PROC_REF(start_regeneration_cooldown))
	every(2 SECONDS, then(PROC_REF(spikethrower_step)), when_proc = PROC_REF(spikes_short))

/// Short of spikes.
/obj/item/gun/launcher/spikethrower/proc/spikes_short(datum/act/A) as num
	return spikes < max_spikes

/obj/item/gun/launcher/spikethrower/proc/start_regeneration_cooldown() as null
	COOLDOWN_START(src, regen_cooldown, spike_gen_time)

/obj/item/gun/launcher/spikethrower/proc/spikethrower_step(datum/act/timer/A) as null
	if(COOLDOWN_FINISHED(src, regen_cooldown))
		set_spikes(spikes + 1)
		COOLDOWN_START(src, regen_cooldown, spike_gen_time)

/obj/item/gun/launcher/spikethrower/examine(mob/user)
	. = ..()
	. += "It has [spikes] spike\s remaining."

/// The look (the draw sweep: from its template).
/obj/item/gun/launcher/spikethrower/draw(datum/look/look)
	..()
	look.state("spikethrower[spikes]")

/obj/item/gun/launcher/spikethrower/update_release_force()
	return

/obj/item/gun/launcher/spikethrower/consume_next_projectile()
	if(spikes < 1) return null
	set_spikes(spikes - 1)
	return new /obj/item/spike(src)

/*
 * Vox Darkmatter Cannon
 */
/obj/item/gun/energy/darkmatter
	name = "dark matter gun"
	desc = "A vicious alien beam weapon. Parts of it quiver gelatinously, as though the thing is insectile and alive."
	icon = 'icons/obj/gun.dmi'
	icon_state = "darkcannon"
	item_state = "darkcannon"
	w_class = ITEMSIZE_HUGE
	charge_cost = 300
	projectile_type = /obj/item/projectile/beam/stun/darkmatter
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1
	accuracy = 30

	firemodes = list(
		list(mode_name="stunning", burst=1, fire_delay=null, move_delay=null, burst_accuracy=list(30), dispersion=null, projectile_type=/obj/item/projectile/beam/stun/darkmatter, charge_cost = 300),
		list(mode_name="focused", burst=1, fire_delay=null, move_delay=null, burst_accuracy=list(30), dispersion=null, projectile_type=/obj/item/projectile/beam/darkmatter, charge_cost = 400),
		list(mode_name="scatter burst", burst=8, fire_delay=null, move_delay=4, burst_accuracy=list(0, 0, 0, 0, 0, 0, 0, 0), dispersion=list(3, 3, 3, 3, 3, 3, 3, 3, 3), projectile_type=/obj/item/projectile/energy/darkmatter, charge_cost = 300),
		)

/obj/item/projectile/beam/stun/darkmatter
	name = "dark matter wave"
	icon_state = "darkt"
	fire_sound = SFX_WEAPONS_ELUGER
	nodamage = 1
	taser_effect = 1
	agony = 55

	muzzle_type = /obj/effect/projectile/muzzle/darkmatterstun
	tracer_type = /obj/effect/projectile/tracer/darkmatterstun
	impact_type = /obj/effect/projectile/impact/darkmatterstun

CAPABILITIES(/obj/item/projectile/beam/stun/darkmatter)
	configure(item_combat(injury_kind = INJURY_PAIN))
	configure(light_glow(color = "#8837A3"))

/obj/item/projectile/beam/darkmatter
	name = "dark matter bolt"
	icon_state = "darkb"
	fire_sound = SFX_WEAPONS_ELUGER
	damage = 35


	muzzle_type = /obj/effect/projectile/muzzle/darkmatter
	tracer_type = /obj/effect/projectile/tracer/darkmatter
	impact_type = /obj/effect/projectile/impact/darkmatter

CAPABILITIES(/obj/item/projectile/beam/darkmatter)
	configure(item_combat(injury_kind = INJURY_BLUNT, embed_chance = 0))
	configure(light_glow(color = "#8837A3"))
	configure(item_combat(armor_penetration = 35))

/obj/item/projectile/energy/darkmatter
	name = "dark matter pellet"
	icon_state = "dark_pellet"
	fire_sound = SFX_WEAPONS_ELUGER
	damage = 20


CAPABILITIES(/obj/item/projectile/energy/darkmatter)
	configure(item_combat(injury_kind = INJURY_BLUNT, embed_chance = 0))
	configure(light_glow(color = "#8837A3"))
	configure(item_combat(armor_penetration = 35))

/*
 * Vox Sonic Cannon
 */
/obj/item/gun/energy/sonic
	name = "soundcannon"
	desc = "A vicious alien sound weapon. Parts of it quiver gelatinously, as though the thing is insectile and alive."
	icon = 'icons/obj/gun.dmi'
	icon_state = "noise"
	item_state = "noise"
	w_class = ITEMSIZE_HUGE
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1
	charge_cost = 400

	projectile_type=/obj/item/projectile/sonic/weak

	firemodes = list(
		list(mode_name="suppressive", projectile_type=/obj/item/projectile/sonic/weak, charge_cost = 200),
		list(mode_name="normal", projectile_type=/obj/item/projectile/sonic/strong, charge_cost = 600),
		)

/obj/item/projectile/sonic
	name = "sonic pulse"
	icon_state = "sound"
	fire_sound = SFX_EFFECTS_BASSCANNON
	damage = 5
	vacuum_traversal = 0

CAPABILITIES(/obj/item/projectile/sonic)
	configure(item_combat(embed_chance = 0))
	configure(item_combat(armor_penetration = 30))

/obj/item/projectile/sonic/weak
	agony = 50

/obj/item/projectile/sonic/strong
	damage = 45

/obj/item/projectile/sonic/strong/on_hit(atom/movable/target, blocked = 0 as num)
	if(ismob(target))
		var/throwdir = get_dir(firer,target)
		target.throw_at(get_edge_target_turf(target, throwdir), rand(1,6), 10)
		return 1
