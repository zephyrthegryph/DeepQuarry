//! try/catch, throw, spawn and sleep ordering through the tiny scheduler.
#[macro_use]
mod common;

suite!(img, r####"
/proc/note(t)
    world.log << t
/proc/tc()
    try
        throw "boom"
    catch(var/e)
        return e
/proc/tc_noerr()
    try
        return 1
    catch
        return 2
/proc/tc_resume()
    var/r = 0
    try
        r = 1
        throw 5
        r = 2
    catch(var/e)
        r += e
    return r
/proc/thrower()
    throw 7
/proc/tc_across()
    try
        thrower()
    catch(var/e)
        return e * 2
/proc/tc_nested()
    try
        try
            throw 1
        catch(var/a)
            throw a + 1
    catch(var/b)
        return b
/proc/tc_after()
    try
        throw 1
    catch
        note("caught")
    return 5
/proc/tc_in_loop()
    var/s = 0
    for(var/i in 1 to 4)
        try
            if(i % 2)
                throw i
            s += 100
        catch(var/e)
            s += e
    return s
/proc/sp_zero()
    spawn(0)
        note("child")
    note("parent")
/proc/sp_delays()
    spawn(10)
        note("late")
    spawn(5)
        note("mid")
    note("first")
/proc/worker(name, d)
    sleep(d)
    note(name)
/proc/sp_workers()
    spawn()
        worker("a", 30)
    spawn()
        worker("b", 10)
    sleep(50)
    note("main")
/proc/sl_one()
    note("1")
    sleep(5)
    note("2")
/proc/sl_interleave()
    spawn(0)
        note("c1")
        sleep(2)
        note("c2")
    note("p1")
    sleep(1)
    note("p2")
    sleep(5)
    note("p3")
/proc/sp_ret()
    spawn(0)
        note("x")
    return 4
/proc/sl_zero()
    spawn(0)
        note("b")
    sleep(0)
    note("a")
/proc/sp_copy()
    var/x = 1
    spawn(0)
        x = 2
        note("[x]")
    x = 3
    sleep(1)
    note("[x]")
"####);

text_tests!(img;
    catch_gets_thrown_value: "tc" => "boom";
);

num_tests!(img;
    try_without_throw: "tc_noerr"() => 1.0;
    code_after_throw_is_skipped: "tc_resume"() => 6.0;
    throw_crosses_procs: "tc_across"() => 14.0;
    nested_try_rethrow: "tc_nested"() => 2.0;
    catch_inside_a_loop: "tc_in_loop"() => 204.0;
    spawn_does_not_delay_the_return: "sp_ret"() => 4.0;
);

fn log(name: &str) -> Vec<String> {
    common::img_log(&img(), name)
}

#[test]
fn execution_continues_after_catch() {
    assert_eq!(log("tc_after"), vec!["caught"]);
}

#[test]
fn spawn_zero_runs_after_the_parent_yields() {
    assert_eq!(log("sp_zero"), vec!["parent", "child"]);
}

#[test]
fn spawn_delays_order_by_time() {
    assert_eq!(log("sp_delays"), vec!["first", "mid", "late"]);
}

#[test]
fn sleeping_workers_wake_in_time_order() {
    assert_eq!(log("sp_workers"), vec!["b", "a", "main"]);
}

#[test]
fn sleep_pauses_only_the_sleeper() {
    assert_eq!(log("sl_one"), vec!["1", "2"]);
}

#[test]
fn parent_and_child_interleave_by_wake_time() {
    assert_eq!(log("sl_interleave"), vec!["p1", "c1", "p2", "c2", "p3"]);
}

#[test]
fn sleep_zero_lets_the_spawned_proc_run() {
    assert_eq!(log("sl_zero"), vec!["b", "a"]);
}

#[test]
#[ignore = "unsure: whether a spawned block shares the parent's locals or gets copies"]
fn spawn_local_variable_semantics() {
    assert_eq!(log("sp_copy"), vec!["2", "2"]);
}
