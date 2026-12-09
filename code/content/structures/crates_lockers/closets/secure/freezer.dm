CAPABILITIES(/obj/structure/closet/secure_closet/freezer)
	climb()
	extend("climb.climb", when(not(nameof(opened))))
	extend("climb.climb_menu", when(not(nameof(opened))))

/obj/structure/closet/secure_closet/freezer/kitchen
	name = "kitchen cabinet"
	req_access = list(ACCESS_KITCHEN)

	starts_with = list(
		/obj/item/reagent_containers/food/condiment/carton/flour = 6,
		/obj/item/reagent_containers/food/condiment/carton/sugar = 1,
		/obj/item/reagent_containers/food/condiment/carton/flour/rustic = 1,
		/obj/item/reagent_containers/food/condiment/carton/sugar/rustic = 1,
		/obj/item/reagent_containers/food/condiment/spacespice = 2
		)

	open_sound = SFX_MACHINES_KITCHEN_FRIDGE_OPEN_FRIDGE // Fridge sounds~
	close_sound = SFX_MACHINES_KITCHEN_FRIDGE_CLOSE_FRIDGE // Fridge sounds~

/obj/structure/closet/secure_closet/freezer/kitchen/mining
	req_access = list()


/obj/structure/closet/secure_closet/freezer/meat
	name = "meat fridge"
	icon = 'icons/obj/closets/fridge.dmi'
	icon_state = ""
	closet_appearance_type = null

	open_sound = SFX_MACHINES_KITCHEN_FRIDGE_OPEN_FRIDGE // Fridge sounds~
	close_sound = SFX_MACHINES_KITCHEN_FRIDGE_CLOSE_FRIDGE // Fridge sounds~

	starts_with = list(
		/obj/item/reagent_containers/food/snacks/meat/monkey = 10)


/obj/structure/closet/secure_closet/freezer/fridge
	name = "refrigerator"
	icon = 'icons/obj/closets/fridge.dmi'
	icon_state = ""
	closet_appearance_type = null

	open_sound = SFX_MACHINES_KITCHEN_FRIDGE_OPEN_FRIDGE // Fridge sounds~
	close_sound = SFX_MACHINES_KITCHEN_FRIDGE_CLOSE_FRIDGE // Fridge sounds~

	starts_with = list(
		/obj/item/reagent_containers/food/drinks/milk = 6,
		/obj/item/reagent_containers/food/drinks/soymilk = 4,
		/obj/item/storage/fancy/egg_box = 4,
		/obj/item/reagent_containers/hypospray/autoinjector/biginjector/glucose = 2)

/obj/structure/closet/secure_closet/freezer/fridge/empty
	starts_with = null

/obj/structure/closet/secure_closet/freezer/money
	name = "freezer"
	icon = 'icons/obj/closets/fridge.dmi'
	icon_state = ""
	closet_appearance_type = null
	req_access = list(ACCESS_HEADS_VAULT)


	starts_with = list(
		/obj/item/spacecash/c1000 = 3,
		/obj/item/spacecash/c500 = 4,
		/obj/item/spacecash/c200 = 5)
