// Runtime half of TYPE_TABLE / COW_LIST (code/defines/engine/sys_tables.dm).

/// A private copy of a shared table; an empty list for a null table.
/proc/type_table_copy(list/table /*: list(T) */) as /list /*returns: list(T)*/
	return table ? table.Copy() : list()
