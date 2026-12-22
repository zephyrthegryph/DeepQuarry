//Images are the ONLY other kind of child of datum that has a loc other than atom
//Datums DO NOT have a loc themselves. Usually, loc based cleanup is handled by atom/, but it doesn't count here
//Image is not a child of loc!

/// The image's base transform scale for width.
/image/var/tf_scale_x //: num|null

/// The image's base transform scale for height.
/image/var/tf_scale_y //: num|null

/// The image's base transform scale for rotation.
/image/var/tf_rotation //: num|null

/// The image's base transform scale for horizontal offset.
/image/var/tf_offset_x //: num|null

/// The image's base transform scale for vertical offset.
/image/var/tf_offset_y //: num|null

/// Clear the image's tf_* variables and the current transform state.
/image/proc/ClearTransform() as null
	tf_scale_x = null
	tf_scale_y = null
	tf_rotation = null
	tf_offset_x = null
	tf_offset_y = null
	transform = null

/// Sets the image's tf_* variables and the current transform state, also applying others if supplied.
/image/proc/SetTransform(
	scale /*: num */,
	scale_x /*: num */ = tf_scale_x,
	scale_y /*: num */ = tf_scale_y,
	rotation /*: num */ = tf_rotation,
	offset_x /*: num */ = tf_offset_x,
	offset_y /*: num */ = tf_offset_y,
	list/others /*: /matrix|list(/matrix) */,
) as null
	if (!isnull(scale))
		tf_scale_x = scale
		tf_scale_y = scale
	else
		tf_scale_x = scale_x
		tf_scale_y = scale_y
	tf_rotation = rotation
	tf_offset_x = offset_x
	tf_offset_y = offset_y
	transform = matrix().Update(
		scale_x = tf_scale_x,
		scale_y = tf_scale_y,
		rotation = tf_rotation,
		offset_x = tf_offset_x,
		offset_y = tf_offset_y,
		others = others
	)
