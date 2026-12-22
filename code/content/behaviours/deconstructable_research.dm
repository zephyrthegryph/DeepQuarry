/// Per-object research value for the destructive analyzer (was
/// /datum/component/deconstructable_research). Object state, read directly by
/// techweb_item_point_check().
/obj
	///Used by R&D to determine how many points the item gives (0: none).
	var/techweb_points = 0 as num
	///Used by R&D to determine what point type the item gives, if any
	var/techweb_point_type = TECHWEB_POINT_TYPE_GENERIC as text

/obj/proc/make_deconstructable_research(techweb_points as num, techweb_point_type as text) as null
	if(!isnull(techweb_points))
		set_techweb_points(techweb_points)
	if(!isnull(techweb_point_type))
		set_techweb_point_type(techweb_point_type)
