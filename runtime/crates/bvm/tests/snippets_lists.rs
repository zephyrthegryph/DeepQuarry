//! Lists and associative lists.
#[macro_use]
mod common;

suite!(img, r####"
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
"####);

num_tests!(img;
    length: "llen"() => 3.0;
    index_read: "lget"() => 20.0;
    index_write: "lset"() => 45.0;
    append_with_plus_equals: "ladd"() => 26.0;
    minus_equals_removes_one_instance: "lremove"() => 3.0;
    assoc_read: "assoc"() => 3.0;
    assoc_write_adds_a_key: "assocset"() => 71.0;
    assoc_missing_key_is_null: "assocmissing"() => 1.0;
    assoc_augmented_assignment: "assocaug"() => 5.0;
    in_operator: "inlist"() => 10.0;
    add_remove_find: "procs"() => 202.0;
    cut_range: "cut"() => 34.0;
    copy_is_independent: "copy"() => 19.0;
    insert_at_index: "insert"() => 123.0;
    swap_elements: "swap"() => 321.0;
    list_plus_list: "concatlists"() => 3.0;
    lists_are_references: "alias"() => 2.0;
    set_length: "lenset"() => 1.0;
    for_in_list: "forin"() => 10.0;
    for_over_assoc_keys: "forassoc"() => 3.0;
    nested_lists: "nested"() => 32.0;
    list_minus_list: "lsub"() => 2.0;
    splittext_gives_a_list: "split"() => 31.0;
    find_missing_is_zero: "findmissing"() => 0.0;
    for_over_empty_list: "emptyfor"() => 5.0;
    list_passed_by_reference: "byref"() => 2.0;
    null_entries_are_kept: "nullentry"() => 31.0;
    add_flattens_a_list_argument: "addlist"() => 3.0;
    #[ignore = "unsure: whether L -= x removes every instance or only the first"]
    minus_equals_removes_every_instance: "removeall"() => 0.0;
    #[ignore = "unsure: the return value of list.Add()"]
    add_returns: "addret"() => 1.0;
);

text_tests!(img;
    join_with_glue: "join" => "a-b-c";
    list_length_in_text: "listtext" => "2";
);
