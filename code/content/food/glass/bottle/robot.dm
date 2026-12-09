
/obj/item/reagent_containers/glass/bottle/robot
	amount_per_transfer_from_this = 10
	max_transfer_amount = 60
	volume = 60
	var/reagent = "" as text

// The robot's internal bottle is open.
CAPABILITIES(/obj/item/reagent_containers/glass/bottle/robot)
	configure(reagent_container(starts_open = TRUE))


/obj/item/reagent_containers/glass/bottle/robot/inaprovaline
	name = "internal inaprovaline bottle"
	desc = "A small bottle. Contains inaprovaline - used to stabilize patients."
	icon = 'icons/obj/chemical.dmi'
	icon_state = "bottle-4"
	reagent = REAGENT_ID_INAPROVALINE
	prefill = list(REAGENT_ID_INAPROVALINE = 60)


/obj/item/reagent_containers/glass/bottle/robot/antitoxin
	name = "internal anti-toxin bottle"
	desc = "A small bottle of Anti-toxins. Counters poisons, and repairs damage, a wonder drug."
	icon = 'icons/obj/chemical.dmi'
	icon_state = "bottle-4"
	reagent = REAGENT_ID_ANTITOXIN
	prefill = list(REAGENT_ID_ANTITOXIN = 60)
