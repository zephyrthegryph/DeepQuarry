/proc/snip_list_add_return()
    var/list/L = list()
    world.log << "[L.Add(1)]|[L.Add(1, 2)]|[L.len]"
/proc/snip_list_remove_return()
    var/list/L = list(1, 2, 2, 3)
    world.log << "[L.Remove(2)]|[L.Remove(9)]|[L.Remove(1, 3)]|[L.len]"
/proc/snip_list_minus_all()
    var/list/L = list(2, 2, 2, 1)
    L -= 2
    world.log << L.len
/proc/snip_list_cut()
    var/list/L = list(1, 2, 3, 4, 5)
    L.Cut(2, 4)
    world.log << jointext(L, ",")
/proc/snip_list_cut_all()
    var/list/L = list(1, 2, 3)
    L.Cut()
    world.log << L.len
/proc/snip_list_cut_to_end()
    var/list/L = list(1, 2, 3, 4)
    L.Cut(3)
    world.log << jointext(L, ",")
/proc/snip_list_cut_neg()
    var/list/L = list(1, 2, 3, 4)
    L.Cut(2, -1)
    world.log << jointext(L, ",")
/proc/snip_list_insert()
    var/list/L = list(1, 2, 3)
    L.Insert(2, "a", "b")
    world.log << jointext(L, ",")
/proc/snip_list_insert_end()
    var/list/L = list(1, 2)
    L.Insert(3, "x")
    world.log << jointext(L, ",")
/proc/snip_list_insert_list()
    var/list/L = list(1, 2)
    L.Insert(2, list("x", "y"))
    world.log << "[L.len]"
/proc/snip_list_find()
    var/list/L = list("a", "b", "a")
    world.log << "[L.Find("a")] [L.Find("a", 2)] [L.Find("z")] [L.Find("a", 1, 2)] [L.Find("b", 3)]"
/proc/snip_list_find_case()
    var/list/L = list("A")
    world.log << "[L.Find("a")] [("a" in L)]"
/proc/snip_list_in_assoc()
    var/list/L = list("a" = 1)
    world.log << "[("a" in L)] [(1 in L)]"
/proc/snip_list_copy()
    var/list/L = list(1, 2, 3, 4, 5)
    world.log << "[jointext(L.Copy(2, 4), ",")]|[jointext(L.Copy(3), ",")]|[jointext(L.Copy(), ",")]|[jointext(L.Copy(-2), ",")]"
/proc/snip_list_swap()
    var/list/L = list(1, 2, 3)
    L.Swap(1, 3)
    world.log << jointext(L, ",")
/proc/snip_list_len_set_grow()
    var/list/L = list(1)
    L.len = 3
    world.log << "[L.len] [isnull(L[2])]"
/proc/snip_list_len_set_shrink()
    var/list/L = list(1, 2, 3)
    L.len = 1
    world.log << "[L.len] [L[1]]"
/proc/snip_list_assoc_basic()
    var/list/L = list("a" = 1, "b" = 2)
    world.log << "[L.len] [L["a"]] [L["b"]] [isnull(L["c"])] [L[1]] [L[2]]"
/proc/snip_list_assoc_set_new()
    var/list/L = list()
    L["x"] = 5
    L["y"] = 6
    world.log << "[L.len] [L[1]] [L["y"]]"
/proc/snip_list_assoc_null_value()
    var/list/L = list("a" = null, "b")
    world.log << "[L.len] [isnull(L["a"])] [L.Find("a")]"
/proc/snip_list_assoc_keys_order()
    var/list/L = list()
    L["c"] = 1
    L["a"] = 2
    L["b"] = 3
    var/s = ""
    for(var/k in L)
        s += "[k]=[L[k]];"
    world.log << s
/proc/snip_list_assoc_remove()
    var/list/L = list("a" = 1, "b" = 2, "c" = 3)
    L -= "b"
    world.log << "[L.len] [L["c"]] [isnull(L["b"])]"
/proc/snip_list_assoc_overwrite()
    var/list/L = list("a" = 1)
    L["a"] = 9
    world.log << "[L.len] [L["a"]]"
/proc/snip_list_assoc_numeric_key()
    var/list/L = list()
    L[5] = "five"
    world.log << "[L.len] [L[5]]"
/proc/snip_list_assoc_text_vs_num_key()
    var/list/L = list("1" = "text")
    world.log << "[isnull(L[1])] [L["1"]]"
/proc/snip_list_assoc_case_key()
    var/list/L = list("A" = 1)
    world.log << "[isnull(L["a"])] [L["A"]]"
/proc/snip_list_assoc_obj_key()
    var/datum/d = new
    var/list/L = list()
    L[d] = 7
    world.log << "[L[d]] [L.len]"
/proc/snip_list_assoc_list_value()
    var/list/L = list("k" = list(1, 2))
    var/list/V = L["k"]
    world.log << V.len
/proc/snip_list_assoc_incr()
    var/list/L = list("n" = 1)
    L["n"]++
    L["n"] += 5
    world.log << L["n"]
/proc/snip_list_assoc_missing_incr()
    var/list/L = list()
    L["n"] += 5
    world.log << "[L["n"]] [L.len]"
/proc/snip_list_nested_write()
    var/list/L = list(list(1, 2), list(3))
    L[1][2] = 9
    world.log << "[L[1][2]] [L.len]"
/proc/snip_list_nested_copy_shares()
    var/list/A = list(list(1))
    var/list/B = A.Copy()
    B[1] += 1
    var/list/inner = A[1]
    world.log << inner.len
/proc/snip_list_list_of_list_len()
    world.log << list(list(), list(1, 2)).len
/proc/snip_list_list_ctor_flatten()
    var/list/L = list(1, list(2, 3))
    world.log << L.len
/proc/snip_list_new_list()
    var/list/L = new /list(3)
    world.log << "[L.len] [isnull(L[1])]"
/proc/snip_list_new_list_args()
    var/list/L = new /list(1, 2)
    world.log << L.len
/proc/snip_list_plus_nonlist()
    var/list/L = list(1)
    var/list/M = L + 2
    world.log << "[L.len] [M.len]"
/proc/snip_list_plus_list()
    var/list/L = list(1, 2) + list(2, 3)
    world.log << jointext(L, ",")
/proc/snip_list_minus_list()
    var/list/L = list(1, 2, 2, 3) - list(2)
    world.log << jointext(L, ",")
/proc/snip_list_or()
    var/list/L = list(1, 2) | list(2, 3)
    world.log << jointext(L, ",")
/proc/snip_list_and()
    var/list/L = list(1, 2, 3) & list(2, 3, 4)
    world.log << jointext(L, ",")
/proc/snip_list_xor()
    var/list/L = list(1, 2, 3) ^ list(2, 3, 4)
    world.log << jointext(L, ",")
/proc/snip_list_or_assign()
    var/list/L = list(1)
    L |= list(1, 2, 2)
    world.log << jointext(L, ",")
/proc/snip_list_and_assign()
    var/list/L = list(1, 2, 3)
    L &= list(3, 1)
    world.log << jointext(L, ",")
/proc/snip_list_xor_assign()
    var/list/L = list(1, 2, 3)
    L ^= list(3, 4)
    world.log << jointext(L, ",")
/proc/snip_list_push_assign_list()
    var/list/L = list(1)
    L += list(2, 3)
    world.log << "[L.len]"
/proc/snip_list_in_for_modify()
    var/list/L = list(1, 2, 3)
    var/s = ""
    for(var/x in L)
        s += "[x]"
        if(x == 1)
            L += 4
    world.log << "[s] [L.len]"
/proc/snip_list_for_remove_during()
    var/list/L = list(1, 2, 3, 4)
    var/s = ""
    for(var/x in L)
        s += "[x]"
        L -= x
    world.log << "[s] [L.len]"
/proc/snip_list_for_in_range_list()
    var/list/L = list(10, 20, 30)
    var/s = ""
    for(var/i in 1 to L.len)
        s += "[L[i]]"
    world.log << s
/proc/snip_list_for_assoc_values()
    var/list/L = list("a" = 1, "b" = 2)
    var/t = 0
    for(var/k in L)
        t += L[k]
    world.log << t
/proc/snip_list_tmp_ref_identity()
    var/list/L = list(1)
    var/list/M = L
    M += 2
    world.log << L.len
/proc/snip_list_list_in_list_equal()
    var/list/L = list(list(1))
    world.log << (list(1) in L)
/proc/snip_list_index_float()
    var/list/L = list(10, 20, 30)
    world.log << L[2.7]
/proc/snip_list_index_neg()
    var/list/L = list(10, 20, 30)
    world.log << L[-1]
/proc/snip_list_ilen_after_remove_assoc()
    var/list/L = list("a" = 1)
    L.Remove("a")
    world.log << L.len
/proc/snip_list_pick()
    rand_seed(42)
    var/list/L = list(1, 2, 3)
    var/a = pick(L)
    rand_seed(42)
    var/b = pick(L)
    world.log << (a == b)
/proc/snip_list_pick_empty()
    var/list/L = list()
    world.log << "[pick(L)]|"
/proc/snip_list_pick_args()
    rand_seed(7)
    var/x = pick(5, 6, 7)
    world.log << "[x >= 5 && x <= 7]"
/proc/snip_list_pick_weighted_zero()
    var/hits = 0
    for(var/i in 1 to 100)
        if(pick(0; "a", 1; "b") == "b")
            hits++
    world.log << hits
/proc/snip_list_params2list()
    var/list/L = params2list("a=1&b=x+y&c&d=%41")
    world.log << "[L.len] [L["a"]] [L["b"]] [L["d"]] [isnull(L["c"])] [L.Find("c")]"
/proc/snip_list_list2params()
    var/list/L = list("a" = 1, "b" = "x y", "c" = null, "d&e" = "f=g")
    world.log << list2params(L)
/proc/snip_list_list2params_plain()
    world.log << list2params(list("a", "b c"))
/proc/snip_list_str_list_cmp()
    var/list/L = list("a" = 1)
    world.log << "[L]"
/proc/snip_list_text_of_list()
    world.log << "[list(1,2)]"
/proc/snip_list_islist_new()
    var/list/L = new
    world.log << "[L.len]"
/proc/snip_list_assoc_len_ctor()
    world.log << list("a" = 1, "b" = 2, "a" = 3).len
/proc/snip_list_ctor_dup_keys()
    var/list/L = list("a" = 1, "b" = 2, "a" = 3)
    world.log << "[L.len] [L["a"]]"
/proc/snip_list_remove_nth()
    var/list/L = list("a", "b", "c")
    L.Cut(2, 3)
    world.log << jointext(L, "")
/proc/snip_list_vars_style()
    var/list/L = list("a" = 1)
    L.Add("b")
    world.log << "[L.len] [L[2]]"
/proc/snip_list_union_with_nonlist()
    var/list/L = list(1) | 2
    world.log << jointext(L, ",")
/proc/snip_list_bool()
    var/list/L = list()
    world.log << "[(L ? 1 : 0)] [!L]"
/proc/snip_list_null_list_in()
    var/list/L
    world.log << (1 in L)
/proc/snip_list_cache_len_loop()
    var/list/L = list()
    for(var/i in 1 to 100)
        L += i
    world.log << "[L.len] [L[100]]"
/proc/snip_list_unique_add()
    var/list/L = list()
    L |= 1
    L |= 1
    world.log << L.len
/proc/snip_list_addtext_like()
    var/list/L = list("x")
    L[1] += "y"
    world.log << L[1]
