/*
Verb/Main definition path: code\modules\mob\living\carbon\human\species\station\traits_vr\traits_tutorial.dm
Frontend path: tgui\packages\tgui\interfaces\TraitTutorial.tsx
*/

/datum/tgui_module/trait_tutorial_tgui
	name = "Explain Custom Traits"
	var/list/trait_names //: list(text)
	var/list/trait_category /* name:category */ //: list(text)
	var/list/trait_desc /* name:desc */ //: list(text)
	var/list/trait_tutorial /* name:tutorial */ //: list(text)
	var/trait_selected = "" as text

/datum/tgui_module/trait_tutorial_tgui/proc/set_vars(list/names /*: list(text) */, list/categories /*: list(text) */, list/descriptions /*: list(text) */, list/tutorials /*: list(text) */) as null
	set_trait_names(names)
	set_trait_category(categories)
	set_trait_desc(descriptions)
	set_trait_tutorial(tutorials)

CAPABILITIES(/datum/tgui_module/trait_tutorial_tgui)
	interface("TraitTutorial", state = nameof(GLOB.tgui_always_state))
	ui_shape(names = list_of(schema_text()), descriptions = map_of(schema_text(), schema_text()), categories = map_of(schema_text(), schema_text()), tutorials = map_of(schema_text(), schema_text()), selection = schema_text())
	op("select_trait", ui_act("select_trait", arg("name", schema_text(4096))), then(PROC_REF(ui_act_select_trait)))

/datum/tgui_module/trait_tutorial_tgui/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(text)|text) */ = list()
	data["names"] = trait_names || list()
	data["descriptions"] = trait_desc || list()
	data["categories"] = trait_category || list()
	data["tutorials"] = trait_tutorial || list()
	data["selection"] = trait_selected
	return data

/datum/tgui_module/trait_tutorial_tgui/proc/ui_act_select_trait(datum/act/op/A, name as text) as num
	var/selection = name
	set_trait_selected(selection)
	. = TRUE
