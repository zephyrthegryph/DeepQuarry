#[macro_use]
mod common;
use common::*;
use rustydream_bvm::Value;

#[test]
fn return_constant() {
    ret_num("/proc/f()\n\treturn 42\n", "f", vec![], 42.0);
}

#[test]
fn log_capture() {
    assert_eq!(log_of("/proc/f()\n\tworld.log << \"hi\"\n\tworld.log << 3\n", "f"), vec!["hi", "3"]);
}

#[test]
fn args_are_passed() {
    ret_num("/proc/f(a, b)\n\treturn a - b\n", "f", vec![Value::Num(10.0), Value::Num(4.0)], 6.0);
}
