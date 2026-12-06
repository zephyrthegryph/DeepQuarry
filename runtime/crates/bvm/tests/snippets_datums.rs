//! Datums, inheritance, `..()`, istype and construction.
#[macro_use]
mod common;

suite!(img, r####"
/datum/base
    var/v = 3
    var/list/items = list()
    var/datum/base/other
/datum/base/proc/get()
    return v
/datum/base/proc/who()
    return 1
/datum/base/proc/chain()
    return 10
/datum/base/proc/chain2(x)
    return x
/datum/base/proc/me()
    return src
/datum/base/kid
    v = 7
/datum/base/kid/who()
    return 2
/datum/base/kid/chain()
    return ..() + 5
/datum/base/kid/chain2(x)
    return ..(x * 2) + 1
/datum/base/withnew
    var/z
/datum/base/withnew/New(a, b)
    z = a + b
    ..()
/proc/dnew()
    var/datum/base/d = new
    return d.v
/proc/dset()
    var/datum/base/d = new
    d.v = 9
    return d.v
/proc/dcall()
    var/datum/base/d = new
    return d.get()
/proc/kiddefault()
    var/datum/base/kid/k = new
    return k.get()
/proc/virt()
    var/datum/base/d = new /datum/base/kid()
    return d.who()
/proc/baseviirt()
    var/datum/base/d = new /datum/base()
    return d.who()
/proc/parentcall()
    var/datum/base/kid/k = new
    return k.chain()
/proc/parentargs()
    var/datum/base/kid/k = new
    return k.chain2(4)
/proc/istypes()
    var/datum/base/b = new
    var/datum/base/kid/k = new
    return istype(b, /datum/base) + istype(k, /datum/base) * 10 + istype(b, /datum/base/kid) * 100
/proc/newargs()
    var/datum/base/withnew/w = new /datum/base/withnew(2, 3)
    return w.z
/proc/separatelists()
    var/datum/base/a = new
    var/datum/base/b = new
    a.items += 1
    return a.items.len * 10 + b.items.len
/proc/typecmp()
    var/datum/base/kid/k = new
    return (k.type == /datum/base/kid) * 10 + (k.type == /datum/base)
/proc/refs()
    var/datum/base/a = new
    var/datum/base/b = new
    a.other = b
    b.v = 11
    return a.other.v
/proc/selfref()
    var/datum/base/d = new
    return d.me() == d
/proc/initialv()
    var/datum/base/d = new
    d.v = 9
    return initial(d.v)
/proc/datumlist()
    var/list/L = list()
    for(var/i in 1 to 3)
        var/datum/base/d = new
        d.v = i
        L += d
    var/s = 0
    for(var/datum/base/x in L)
        s += x.v
    return s
/proc/nullread()
    var/datum/base/d
    try
        var/x = d.v
        return 0
    catch
        return 1
/proc/identity()
    var/datum/base/a = new
    var/datum/base/b = a
    var/datum/base/c = new
    return (a == b) * 10 + (a == c)
/proc/delobj()
    var/datum/base/d = new
    del(d)
    return 1
/proc/pathvalue()
    var/p = /datum/base/kid
    var/datum/base/d = new p()
    return d.v
/proc/text2pathnew()
    var/p = text2path("/datum/base/kid")
    var/datum/base/d = new p()
    return d.v
"####);

num_tests!(img;
    new_applies_var_defaults: "dnew"() => 3.0;
    var_assignment: "dset"() => 9.0;
    proc_call_reads_a_var: "dcall"() => 3.0;
    subtype_overrides_a_default: "kiddefault"() => 7.0;
    virtual_dispatch: "virt"() => 2.0;
    base_dispatch: "baseviirt"() => 1.0;
    parent_call: "parentcall"() => 15.0;
    parent_call_with_arguments: "parentargs"() => 9.0;
    istype_checks: "istypes"() => 11.0;
    new_with_arguments: "newargs"() => 5.0;
    list_vars_are_per_instance: "separatelists"() => 10.0;
    type_comparison: "typecmp"() => 10.0;
    object_references: "refs"() => 11.0;
    src_is_the_receiver: "selfref"() => 1.0;
    initial_ignores_assignment: "initialv"() => 3.0;
    datums_in_a_list: "datumlist"() => 6.0;
    null_read_is_catchable: "nullread"() => 1.0;
    reference_identity: "identity"() => 10.0;
    new_from_a_path_variable: "pathvalue"() => 7.0;
    new_from_text2path: "text2pathnew"() => 7.0;
);

#[test]
fn del_releases_the_object() {
    let o = common::run_image(img(), "delobj", vec![]);
    assert_eq!(o.host.live_objects(), 0);
}
