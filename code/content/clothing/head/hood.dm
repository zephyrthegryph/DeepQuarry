/obj/item/clothing/head/hood
	name = "hood"
	desc = "A generic hood."
	icon_state = "chaplain_hood" //just default to this, whatever. default_hood never existed.

CAPABILITIES(/obj/item/clothing/head/hood)
	configure(item_worn(hides = HIDEEARS | BLOCKHAIR))

// Winter coats
/obj/item/clothing/head/hood/winter
	name = "winter hood"
	desc = "A hood attached to a heavy winter jacket."
	icon_state = "winterhood"

CAPABILITIES(/obj/item/clothing/head/hood/winter)
	configure(atom_rules(armor_spec = "cold=40"))
	configure(item_protection(min_cold = SPACE_SUIT_MIN_COLD_PROTECTION_TEMPERATURE))

/obj/item/clothing/head/hood/winter/captain
	name = "site manager's winter hood"
	desc = "A blue and yellow hood attached to a heavy winter jacket."
	icon_state = "winterhood_captain"

/obj/item/clothing/head/hood/winter/hop
	name = "head of personnel's winter hood"
	desc = "A cozy winter hood attached to a heavy winter jacket."
	icon_state = "winterhood_hop"

/obj/item/clothing/head/hood/winter/security
	name = "security winter hood"
	desc = "A red, armor-padded winter hood."
	icon_state = "winterhood_security"

/obj/item/clothing/head/hood/winter/security/hos
	name = "head of security's winter hood"
	desc = "A red, armor-padded winter hood, lovingly woven with a Kevlar interleave. Definitely not bulletproof, especially not the part where your face goes."
	icon_state = "winterhood_hos"

/obj/item/clothing/head/hood/winter/medical
	name = "medical winter hood"
	desc = "A white winter coat hood."
	icon_state = "winterhood_medical"

/obj/item/clothing/head/hood/winter/medical/alt
	name = "medical winter hood, alt"
	desc = "A white winter coat hood. It's warm."
	icon_state = "winterhood_medicalalt"

/obj/item/clothing/head/hood/winter/medical/viro
	name = "virologist winter hood"
	desc = "A white winter coat hood with green markings."
	icon_state = "winterhood_viro"

/obj/item/clothing/head/hood/winter/medical/para
	name = "paramedic winter hood"
	desc = "A white winter coat hood with blue markings."
	icon_state = "winterhood_medicalalt" //winterhood_para didn't exist, so...Sorry, paramedic.

/obj/item/clothing/head/hood/winter/medical/chemist
	name = "chemist winter hood"
	desc = "A white winter coat hood."
	icon_state = "winterhood_chemist"

/obj/item/clothing/head/hood/winter/medical/cmo
	name = "chief medical officer's winter hood"
	desc = "A white winter coat hood."
	icon_state = "winterhood_cmo"

/obj/item/clothing/head/hood/winter/science
	name = "science winter hood"
	desc = "A white winter coat hood. This one will keep your brain warm. About as much as the others, really."
	icon_state = "winterhood_science"

/obj/item/clothing/head/hood/winter/science/robotics
	name = "science winter hood"
	desc = "A black winter coat hood. You can pull it down over your eyes and pretend that you're an outdated, late 1980s interpretation of a futuristic mechanized police force. They'll fix you. They fix everything."
	icon_state = "winterhood_robotics"

/obj/item/clothing/head/hood/winter/science/rd
	name = "research director's winter hood"
	desc = "A white winter coat hood. It smells faintly of slightly unethical ideas."
	icon_state = "winterhood_rd"


/obj/item/clothing/head/hood/winter/engineering
	name = "engineering winter hood"
	desc = "A yellow winter coat hood. Definitely not a replacement for a hard hat."
	icon_state = "winterhood_engineer"

/obj/item/clothing/head/hood/winter/engineering/atmos
	name = "atmospherics winter hood"
	desc = "A yellow and blue winter coat hood."
	icon_state = "winterhood_atmos"

/obj/item/clothing/head/hood/winter/engineering/ce
	name = "chief engineer's winter hood"
	desc = "A white winter coat hood. Feels surprisingly heavy. The tag says that it's not child safe."
	icon_state = "winterhood_ce"

/obj/item/clothing/head/hood/winter/hydro
	name = "hydroponics winter hood"
	desc = "A green winter coat hood."
	icon_state = "winterhood_hydro"

/obj/item/clothing/head/hood/winter/cargo
	name = "cargo winter hood"
	desc = "A grey hood for a winter coat."
	icon_state = "winterhood_cargo"

/obj/item/clothing/head/hood/winter/cargo/miner
	name = "mining winter hood"
	desc = "A dusty winter coat hood."
	icon_state = "winterhood_miner"

/obj/item/clothing/head/hood/winter/cargo/qm
	name = "quartermaster's winter hood"
	desc = "A dark brown winter coat hood."
	icon_state = "winterhood_qm"

/obj/item/clothing/head/hood/winter/bar
	name = "bartender winter hood"
	desc = "A white winter coat hood."
	icon_state = "winterhood_bar"

/obj/item/clothing/head/hood/winter/janitor
	name = "janitor winter hood"
	desc = "A purple hood that smells of space cleaner."
	icon_state = "winterhood_janitor"

/obj/item/clothing/head/hood/winter/aformal
	name = "assistant formal winter hood"
	desc = "A black winter coat hood."
	icon_state = "winterhood_aformal"

/obj/item/clothing/head/hood/winter/ratvar
	name = "brassy winter hood"
	desc = "A brass-plated winter hood that glows softly, hinting at its divinity."
	icon_state = "winterhood_ratvar"
	lamp_lit = TRUE

CAPABILITIES(/obj/item/clothing/head/hood/winter/ratvar)
	configure(light_glow(range = 3, power = 1, color = "#B18B25"))

/obj/item/clothing/head/hood/winter/narsie
	name = "runed winter hood"
	desc = "A black winter hood full of whispering secrets that only She shall ever know."
	icon_state = "winterhood_narsie"

/obj/item/clothing/head/hood/winter/cosmic
	name = "cosmic winter hood"
	desc = "A starry winter hood."
	icon_state = "winterhood_cosmic"

/obj/item/clothing/head/hood/winter/christmasred
	name = "red christmas winter hood"
	desc = "A red festive winter hood."
	icon_state = "winterhood_christmasr"

/obj/item/clothing/head/hood/winter/christmasgreen
	name = "green christmas winter hood"
	desc = "A green festive winter hood."
	icon_state = "winterhood_christmasg"

// Explorer gear
/obj/item/clothing/head/hood/explorer
	name = "explorer hood"
	desc = "An armoured hood for exploring harsh environments."
	icon_state = "explorer"
	flags = THICKMATERIAL

CAPABILITIES(/obj/item/clothing/head/hood/explorer)
	configure(atom_rules(armor_spec = "melee=30;bullet=20;laser=20;energy=20;bomb=35;bio=75;rad=35"))
	configure(item_protection(min_cold = SPACE_SUIT_MIN_COLD_PROTECTION_TEMPERATURE, siemens = 0.9))

// Costumes
/obj/item/clothing/head/hood/carp_hood
	name = "carp hood"
	desc = "A hood attached to a carp costume."
	icon_state = "carp_casual"
	item_state_slots = list(slot_r_hand_str = "carp_casual", slot_l_hand_str = "carp_casual") //Does not exist -S2-

CAPABILITIES(/obj/item/clothing/head/hood/carp_hood)
	configure(item_protection(min_cold = SPACE_SUIT_MIN_COLD_PROTECTION_TEMPERATURE))

/obj/item/clothing/head/hood/ian_hood
	name = "corgi hood"
	desc = "A hood that looks just like a corgi's head, it won't guarantee dog biscuits."
	icon_state = "ian"
	item_state_slots = list(slot_r_hand_str = "ian", slot_l_hand_str = "ian") //Does not exist -S2-

//Techpriest
/obj/item/clothing/head/hood/techpriest
	name = "techpriest hood"
	desc = "A techpriest hood."
	icon_state = "techpriesthood"

/obj/item/clothing/head/hood/siffet_hood
	name = "siffet hood"
	desc = "A hood that looks vaguely like a siffet's head. Guaranteed to traumatize your Promethean coworkers."
	icon_state = "siffet"
	item_state_slots = list(slot_r_hand_str = "siffet", slot_l_hand_str = "siffet")

/obj/item/clothing/head/hood/hoodie
	name = "hood"
	desc = "The hood of a hoodie. Cosy!"
	icon_state = "hood_plain"

/obj/item/clothing/head/hood/raincoat
	name = "raincoat hood"
	desc = "A hood attached to a raincoat."
	icon_state = "raincoat"

//hooded cloak hoods
/obj/item/clothing/head/hood/cloak
	name  = "maroon cloak hood"
	desc = "A hood attached to a maroon cloak."
	icon_state = "maroon_cloakhood"

CAPABILITIES(/obj/item/clothing/head/hood/cloak)
	configure(item_worn(hides = HIDEEARS|BLOCKHAIR))

/obj/item/clothing/head/hood/cloak/winter
	name = "winter cloak hood"
	desc = "A hood attached to a winter cloak."
	icon_state = "winter_cloakhood"

/obj/item/clothing/head/hood/cloak/asymmetric
	name = "asymmetric cloak hood"
	desc = "A hood attached to an asymmetric cloak."
	icon_state = "asymmetric_cloakhood"

/obj/item/clothing/head/hood/cloak/fancy
	name = "fancy cloak hood"
	desc = "A hood attached to a fancy cloak."
	icon_state = "hb_cloakhood"


/obj/item/clothing/head/hood/techpriest
	name = "techpriest hood"

// Armor versions here
/obj/item/clothing/head/hood/galahad
	name = "galahad hood"

CAPABILITIES(/obj/item/clothing/head/hood/galahad)
	configure(atom_rules(armor_spec = "melee=80;bullet=10;laser=10"))
	configure(item_protection(siemens = 2))

/obj/item/clothing/head/hood/lancelot
	name = "lancelot hood"

CAPABILITIES(/obj/item/clothing/head/hood/lancelot)
	configure(atom_rules(armor_spec = "melee=80;bullet=10;laser=10"))
	configure(item_protection(siemens = 2))

/obj/item/clothing/head/hood/robin
	name = "robin hood"

CAPABILITIES(/obj/item/clothing/head/hood/robin)
	configure(atom_rules(armor_spec = "melee=80;bullet=10;laser=10"))
	configure(item_protection(siemens = 3))

/obj/item/clothing/head/hood/chain
	name = "robin hood"

CAPABILITIES(/obj/item/clothing/head/hood/chain)
	configure(atom_rules(armor_spec = "melee=60;bullet=10;laser=10"))
	configure(item_protection(siemens = 3))

// Costume Versions Here
/obj/item/clothing/head/hood/galahad_costume
	name = "galahad costume hood"

/obj/item/clothing/head/hood/lancelot_costume
	name = "lancelot costume hood"

/obj/item/clothing/head/hood/robin_costume
	name = "robin costume hood"

// Talon Winter Hood
/obj/item/clothing/head/hood/winter/talon
	name = "Talon winter hood"
	desc = "A cozy winter hood attached to a heavy winter jacket."
	icon_state = "winterhood_talon"

/obj/item/clothing/head/hood/winter/talon/refreshed
	name = "Refreshed Talon winter hood"
	desc = "A cozy winter hood attached to a heavy winter jacket."
	icon = 'icons/inventory/head/item.dmi'
	icon_state = "winterhoodr_talon"

CAPABILITIES(/obj/item/clothing/head/hood/winter/talon/refreshed)
	configure(item_worn(worn_icon = 'icons/inventory/head/mob.dmi'))

// Centcom Winter Hood
/obj/item/clothing/head/hood/winter/centcom
	name = "centcom winter hood"
	desc = "A cozy winter hood attached to a heavy winter jacket."
	icon_state = "winterhood_centcom"

// SAR Winter Hood
/obj/item/clothing/head/hood/winter/medical/sar
	name = "search and rescue winter hood"
	desc = "A cozy winter hood attached to a heavy winter jacket."
	icon_state = "winterhood_sar"

//Food costumes
// Hotdog suit hood
/obj/item/clothing/head/hood_vr/hotdog_hood
	name = "Hotdog suit hood"
	desc = "The hood of a hotdog suit, attached to said hotdog suit." //Honestly i just don't know how to force the costume to hide hats.
	icon_state = "hotdog_hood"

CAPABILITIES(/obj/item/clothing/head/hood_vr/hotdog_hood)
	configure(item_worn(hides = HIDEEARS|BLOCKHAIR))

// Turnip suit hood
/obj/item/clothing/head/hood_vr/turnip_hood
	name = "Turnip suit hood"
	desc = "The hood of a hotdog suit, attached to said hotdog suit. Most cooks cut this part off and throw it in the garbage"
	icon_state = "turnip_hood"

CAPABILITIES(/obj/item/clothing/head/hood_vr/turnip_hood)
	configure(item_worn(hides = HIDEEARS|BLOCKHAIR))

//Better hoodies hood
/obj/item/clothing/head/hood/toggleable
	name = "super special hood"
	desc = "This hood is so special that you weren't even supposed to lay eyes on it! Tell a developer!"
	var/open = FALSE as num


/obj/item/clothing/head/hood/toggleable/colorable
	name = "hoodie hood"
	desc = "It's the hood part of a hoodie. What kind of hoodie would it be without one? A poser, obviously."
	icon_state = "choodie"

/obj/item/clothing/head/hood/toggleable/colorable/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][open ? "_open" : ""]")

/obj/item/clothing/head/hood/winter/snowsuit
	name = "hood"
	desc = "A generic hood."
	icon = 'icons/mob/head_yw.dmi'
	icon_state = "hood"

/obj/item/clothing/head/hood/winter/snowsuit/command
	name = "colony director's winter hood"
	icon_state = "commandhood"
/obj/item/clothing/head/hood/winter/snowsuit/security
	name = "security winter hood"
	icon_state = "sechood"
/obj/item/clothing/head/hood/winter/snowsuit/medical
	name = "medical winter hood"
	icon_state = "medihood"
/obj/item/clothing/head/hood/winter/snowsuit/science
	name = "science winter hood"
	icon_state = "scihood"
/obj/item/clothing/head/hood/winter/snowsuit/engineering
	name = "engineering winter hood"
	icon_state = "engihood"
/obj/item/clothing/head/hood/winter/snowsuit/cargo
	name = "cargo winter hood"
	icon_state = "cargohood"

CAPABILITIES(/obj/item/clothing/head/hood/winter/captain)
	configure(atom_rules(armor_spec = "melee=20;bullet=15;laser=20;energy=10;bomb=15;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/security)
	configure(atom_rules(armor_spec = "melee=25;bullet=20;laser=20;energy=15;bomb=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/security/hos)
	configure(atom_rules(armor_spec = "melee=25;bullet=20;laser=20;energy=15;bomb=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/alt)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/viro)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/para)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/chemist)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/cmo)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/science)
	configure(atom_rules(armor_spec = "bomb=10;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/science/robotics)
	configure(atom_rules(armor_spec = "bomb=10;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/science/rd)
	configure(atom_rules(armor_spec = "bomb=10;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/engineering)
	configure(atom_rules(armor_spec = "rad=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/engineering/atmos)
	configure(atom_rules(armor_spec = "rad=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/engineering/ce)
	configure(atom_rules(armor_spec = "rad=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/cargo/miner)
	configure(atom_rules(armor_spec = "melee=10;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/techpriest)
	configure(atom_rules(armor_spec = "melee=20;bullet=10;laser=10;energy=10;bomb=25;bio=50;rad=25"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/centcom)
	configure(atom_rules(armor_spec = "melee=40;bullet=45;laser=45;energy=35;bomb=40;bio=25;rad=25;fire=35;acid=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/medical/sar)
	configure(atom_rules(armor_spec = "melee=15;bio=50;rad=5;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/command)
	configure(atom_rules(armor_spec = "melee=20;bullet=15;laser=20;energy=10;bomb=15;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/security)
	configure(atom_rules(armor_spec = "melee=25;bullet=20;laser=20;energy=15;bomb=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/medical)
	configure(atom_rules(armor_spec = "bio=50;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/science)
	configure(atom_rules(armor_spec = "bomb=10;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/engineering)
	configure(atom_rules(armor_spec = "rad=20;cold=40"))

CAPABILITIES(/obj/item/clothing/head/hood/winter/snowsuit/cargo)
	configure(atom_rules(armor_spec = "melee=10;cold=40"))
