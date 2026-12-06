/proc/llen()
    var/list/L = list(1, 2, 3)
    return L.len
/proc/lget()
    var/list/L = list(10, 20, 30)
    return L[2]
/proc/lset()
    var/list/L = list(10, 20, 30)
    L[2] = 5
    return L[1] + L[2] + L[3]
/proc/ladd()
    var/list/L = list()
    L += 5
    L += 6
    return L.len * 10 + L[2]
/proc/lremove()
    var/list/L = list(1, 2, 3, 2)
    L -= 2
    return L.len
/proc/assoc()
    var/list/L = list("a" = 1, "b" = 2)
    return L["a"] + L["b"]
/proc/assocset()
    var/list/L = list()
    L["c"] = 7
    return L["c"] * 10 + L.len
/proc/assocmissing()
    var/list/L = list("a" = 1)
    return isnull(L["zzz"])
/proc/assocaug()
    var/list/L = list("a" = 1)
    L["a"] += 4
    return L["a"]
/proc/inlist()
    var/list/L = list(1, 2, 3)
    return (2 in L) * 10 + (5 in L)
/proc/procs()
    var/list/L = list()
    L.Add(1, 2, 3)
    L.Remove(2)
    return L.len * 100 + L.Find(3)
/proc/cut()
    var/list/L = list(1, 2, 3, 4, 5)
    L.Cut(2, 4)
    return L.len * 10 + L[2]
/proc/copy()
    var/list/L = list(1, 2, 3)
    var/list/M = L.Copy()
    M[1] = 9
    return L[1] * 10 + M[1]
/proc/insert()
    var/list/L = list(1, 3)
    L.Insert(2, 2)
    return L[1] * 100 + L[2] * 10 + L[3]
/proc/swap()
    var/list/L = list(1, 2, 3)
    L.Swap(1, 3)
    return L[1] * 100 + L[2] * 10 + L[3]
/proc/join()
    var/list/L = list("a", "b", "c")
    return L.Join("-")
/proc/concatlists()
    var/list/A = list(1, 2)
    var/list/B = list(3)
    var/list/C = A + B
    return C.len
/proc/alias()
    var/list/A = list(1)
    var/list/B = A
    B += 2
    return A.len
/proc/lenset()
    var/list/L = list(1, 2, 3)
    L.len = 1
    return L.len
/proc/forin()
    var/s = 0
    for(var/x in list(1, 2, 3, 4))
        s += x
    return s
/proc/forassoc()
    var/list/L = list("a" = 1, "b" = 2)
    var/s = 0
    for(var/k in L)
        s += L[k]
    return s
/proc/nested()
    var/list/L = list(list(1, 2), list(3))
    return L[1][2] + L[2][1] * 10
/proc/lsub()
    var/list/A = list(1, 2, 3)
    var/list/B = list(2)
    return (A - B).len
/proc/split()
    var/list/L = splittext("a,b,c", ",")
    return L.len * 10 + (L[2] == "b")
/proc/findmissing()
    var/list/L = list(1, 2)
    return L.Find(9)
/proc/emptyfor()
    var/s = 5
    for(var/x in list())
        s = 0
    return s
/proc/listtext()
    var/list/L = list(1, 2)
    return "[L.len]"
/proc/passlist(list/L)
    L += 1
/proc/byref()
    var/list/L = list()
    passlist(L)
    passlist(L)
    return L.len
/proc/nullentry()
    var/list/L = list(1, null, 3)
    return L.len * 10 + isnull(L[2])
/proc/addlist()
    var/list/L = list(1)
    L.Add(list(2, 3))
    return L.len
/proc/addret()
    var/list/L = list()
    return L.Add(1)
/proc/removeall()
    var/list/L = list(2, 2, 2)
    L -= 2
    return L.len
/proc/snip_lists_length()
    world.log << llen()
/proc/snip_lists_index_read()
    world.log << lget()
/proc/snip_lists_index_write()
    world.log << lset()
/proc/snip_lists_append_with_plus_equals()
    world.log << ladd()
/proc/snip_lists_minus_equals_removes_one_instance()
    world.log << lremove()
/proc/snip_lists_assoc_read()
    world.log << assoc()
/proc/snip_lists_assoc_write_adds_a_key()
    world.log << assocset()
/proc/snip_lists_assoc_missing_key_is_null()
    world.log << assocmissing()
/proc/snip_lists_assoc_augmented_assignment()
    world.log << assocaug()
/proc/snip_lists_in_operator()
    world.log << inlist()
/proc/snip_lists_add_remove_find()
    world.log << procs()
/proc/snip_lists_cut_range()
    world.log << cut()
/proc/snip_lists_copy_is_independent()
    world.log << copy()
/proc/snip_lists_insert_at_index()
    world.log << insert()
/proc/snip_lists_swap_elements()
    world.log << swap()
/proc/snip_lists_list_plus_list()
    world.log << concatlists()
/proc/snip_lists_lists_are_references()
    world.log << alias()
/proc/snip_lists_set_length()
    world.log << lenset()
/proc/snip_lists_for_in_list()
    world.log << forin()
/proc/snip_lists_for_over_assoc_keys()
    world.log << forassoc()
/proc/snip_lists_nested_lists()
    world.log << nested()
/proc/snip_lists_list_minus_list()
    world.log << lsub()
/proc/snip_lists_splittext_gives_a_list()
    world.log << split()
/proc/snip_lists_find_missing_is_zero()
    world.log << findmissing()
/proc/snip_lists_for_over_empty_list()
    world.log << emptyfor()
/proc/snip_lists_list_passed_by_reference()
    world.log << byref()
/proc/snip_lists_null_entries_are_kept()
    world.log << nullentry()
/proc/snip_lists_add_flattens_a_list_argument()
    world.log << addlist()
/proc/snip_lists_minus_equals_removes_every_instance()
    world.log << removeall()
/proc/snip_lists_add_returns()
    world.log << addret()
/proc/snip_lists_join_with_glue()
    world.log << join()
/proc/snip_lists_list_length_in_text()
    world.log << listtext()
