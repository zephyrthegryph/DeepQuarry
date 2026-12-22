/obj/item/gene_scanner
	name = "DNA identifier"
	desc = "The GenePeeper 3000, scans and identifies traits enabled by a subject's genetics. Can also scan limbs, organs, and DNA injectors. Decades of genetic research in your pocket, today! "
	icon = 'icons/obj/device_alt.dmi'
	icon_state = "health"
	flags = NOBLUDGEON
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/gene_scanner)
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_worn(slots = SLOT_BELT))
	op("scan_genes", inputs(at_target(/mob), at_target(/obj/item/organ), at_target(/obj/item/dnainjector)), priority(OP_PRIORITY_PART), answers(INTENT_USE, INTENT_ATTACK), label("Scan genetic traits"),
		needs(req_adjacent()), then(PROC_REF(scan_started), early = TRUE), wait(6 SECONDS), then(PROC_REF(genes_scanned)))

/obj/item/gene_scanner/proc/scan_started(datum/act/op/A) as num
	to_chat(A.actor, span_boldnotice("You assesses \the [A.target]'s genetic traits."))
	play_sfx(src, SFX_MISC_BLOOP)
	flick("health2", src)
	return OP_OK

/obj/item/gene_scanner/proc/genes_scanned(datum/act/op/A) as num
	scan_genes(A.target, A.actor)
	return OP_OK

/obj/item/gene_scanner/proc/scan_genes(atom/movable/AM,mob/user) as null
	var/obj/item/organ/O = AM
	var/mob/living/L = AM
	var/obj/item/dnainjector/I = AM
	var/output = ""

	// Actually do the scan
	if(isliving(L)) // Mobs
		if(!L.dna)
			output += span_danger("Inconclusive.")
			to_chat(user,output, type = MESSAGE_TYPE_INFO)
			return

		if(L.has_mutation(SKELETON))
			output += span_vdanger("SUBJECT IS SPOOKY SCARY SKELETON")
			to_chat(user,output, type = MESSAGE_TYPE_INFO)
			return

		var/mob/living/carbon/human/H = L
		if(ishuman(L))
			if(H.species.flags & NO_DNA)
				output += span_warning("Subject incompatible.")
				to_chat(user,output, type = MESSAGE_TYPE_INFO)
				return
			if(H.species.flags & NO_SLEEVE)
				output += span_danger("!!Subject incompatible with cloning!!") + "<br>"
		output += span_infoplain("Unique enzymes: [L.dna.unique_enzymes]") + "<br>"
		output += span_infoplain("Bloodtype: [L.dna.b_type]") + "<br>"

		if(L.radiation > 0)
			if(L.radiation > 200)
				output += span_danger("Subject is severely irradiated") + "<br>"
			else
				output += span_warning("Subject is irradiated") + "<br>"
		var/genetic_load = round(L.injury_load(INJURY_CATEGORY_GENETIC))
		if(genetic_load)
			if(genetic_load > 50)
				output += span_danger("[genetic_load] Genetic damage") + "<br>"
			else
				output += span_warning("[genetic_load] Genetic damage") + "<br>"

		if(L.has_mutation(NOCLONE))
			output += span_warning("Subject's dna is unstable") + "<br>"
		if(L.has_mutation(HUSK))
			output += span_warning("Subject's anatomical structure is destroyed") + "<br>"

		output += span_boldnotice("Detected genes:") + "<br>"
		for(var/datum/gene/G in GLOB.dna_genes)
			if(!L.dna.GetSEState(G.block))
				continue
			var/dna_val = L.dna.GetSEValue(G.block)
			if(istype(G,/datum/gene/trait))
				var/datum/gene/trait/TG = G
				if(ishuman(L))
					output += span_info("-\[[EncodeDNABlock(dna_val)]\]:[TG.linked_trait.name]") + span_warning((TG.has_conflict(H.species.traits) ? " (Suppressed)" : "")) + "<br>"
				else
					output += span_info("-\[[EncodeDNABlock(dna_val)]\]:[TG.linked_trait.name]") + "<br>"
				output += span_infoplain("  [TG.linked_trait.desc]") + "<br>"
			else
				output += span_info("-\[[EncodeDNABlock(dna_val)]\]:[G.name]") + "<br>"
				output += span_infoplain("  [G.desc]") + "<br>"

	else if(istype(O)) // Organs
		if(!O.data)
			output += span_danger("Inconclusive.")
			to_chat(user,output, type = MESSAGE_TYPE_INFO)
			return

		output += span_infoplain("Unique enzymes: [O.data.unique_enzymes]") + "<br>"
		output += span_infoplain("Bloodtype: [O.data.b_type]") + "<br>"

	else if(istype(I)) // Dna injectors
		if(I.buf?.dna)
			output += span_infoplain("Unique enzymes: [I.buf.dna.unique_enzymes != "" ? I.buf.dna.unique_enzymes : "STRIPPED" ]") + "<br>"
			output += span_infoplain("Bloodtype: [I.buf.dna.b_type]") + "<br>"
			output += span_boldnotice("Detected genes:") + "<br>"
			for(var/datum/gene/G in GLOB.dna_genes)
				if(I.block && G.block != I.block)
					continue
				if(!I.buf.dna.GetSEState(G.block))
					continue
				var/dna_val = I.buf.dna.GetSEValue(G.block)
				if(istype(G,/datum/gene/trait))
					var/datum/gene/trait/TG = G
					output += span_info("-\[[EncodeDNABlock(dna_val)]\]:[TG.linked_trait.name]") + "<br>"
					output += span_infoplain("  [TG.linked_trait.desc]") + "<br>"
				else
					output += span_info("-\[[EncodeDNABlock(dna_val)]\]:[G.name]") + "<br>"
					output += span_infoplain("  [G.desc]") + "<br>"
		else
			output += span_danger("ERR - Invalid sequencing data.")

	to_chat(user,output, type = MESSAGE_TYPE_INFO)
