/datum/fixture
	var/value = 1
	proc/increment(n)
		value += n
		return value

/proc/fixture_objects_lists()
	var/datum/fixture/item = new
	item.value = 3
	var/list/items = list(1, 2, 3)
	items += 4
	var/total = item.increment(items[2])
	for (var/entry in items)
		total += entry
	spawn(1)
		total += 10
	return total
