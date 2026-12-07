//! Semantics table for every BYOND instruction in `tools/dmb/src/opcodes.txt`.
//!
//! One row per opcode: operand shape (from the registry), values popped and
//! pushed, control-flow kind, a verification status and a one-line behaviour
//! note. `runtime/docs/byond_ops.md` is generated from this table
//! (`UPDATE_DOCS=1 cargo test -p rustydream-bvm ops` rewrites it); a test fails
//! when the two disagree or when a row does not match the registry.
//!
//! Status: `Verified` rows agree between dmbc's lowering (stack contracts in
//! `dm-codegen-byond`, native DreamMaker fixtures) and at least one more
//! source (FORMAT.md, OpenDream mapping, or a disassembly of compiled snippets).
//! `Inferred` rows say in their note what is uncertain. `Unused` opcodes are
//! never emitted by dmbc and carry no semantics.

/// How many values an instruction pops or pushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    N(u8),
    /// The count is operand `i` (a fixed word).
    Op(u8),
    /// Operand `i` plus a constant.
    OpPlus(u8, u8),
    /// Twice operand `i` (key/value pairs).
    Twice(u8),
    /// Call argument count in operand `i`: `0xffff` means one arglist value.
    CallArgs(u8),
    /// Depends on more than the opcode and its operands: see the note.
    Special,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Fall,
    Jump,
    /// Jumps on the test flag.
    CondFlag,
    /// Jumps on the top of stack (short-circuit).
    CondStack,
    Return,
    Call,
    Iterator,
    Yield,
    Spawn,
    Try,
    Throw,
    Switch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Verified,
    Inferred,
    Unused,
}

/// `Core` is pure value work the interpreter does itself; `Host` needs the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Core,
    Host,
}

#[derive(Clone, Copy, Debug)]
pub struct OpInfo {
    pub opcode: u32,
    pub name: &'static str,
    /// Operand shape letters of the registry (`u` word, `v` variable, `V` value, `S/P/R/Q` tables).
    pub shape: &'static str,
    pub pops: Count,
    pub pushes: Count,
    pub flow: Flow,
    pub status: Status,
    pub class: Class,
    pub note: &'static str,
}

const fn row(
    opcode: u32,
    name: &'static str,
    shape: &'static str,
    pops: Count,
    pushes: Count,
    flow: Flow,
    status: Status,
    class: Class,
    note: &'static str,
) -> OpInfo {
    OpInfo { opcode, name, shape, pops, pushes, flow, status, class, note }
}

/// Every opcode of the registry, sorted by opcode number.
pub static ROWS: &[OpInfo] = &[
    row(0x0, "End", "-", Count::N(0), Count::N(0), Flow::Return, Status::Verified, Class::Core, "Return the current `.` value to the caller (also the implicit end of every proc)."),
    row(0x1, "New", "u", Count::OpPlus(0, 1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "New: stack [type, args...]; operand = positional arg count. Creates the object (list/datum/atom by type), runs New(args), pushes it. Named args go through NewArgList."),
    row(0x2, "Format", "uu", Count::Op(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Format: operand0 = template string (bytes 0xff,marker = substitution slot), operand1 = number of slots; pops the values, pushes the text."),
    row(0x3, "Output", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Output: stack [target, value]; `target << value`."),
    row(0x4, "OutputFormat", "uu", Count::OpPlus(1, 1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "OutputFormat: stack [target, values...]; `target << \"fmt[x]\"` fused with Format (operand0 template, operand1 slot count)."),
    row(0x5, "Stat", "-", Count::Special, Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "Stat: stat(name, value) inside a Stat() proc; stack shape not exercised in dmbc fixtures."),
    row(0x7, "Link", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Link: stack [target, url]; `target << link(url)`."),
    row(0x8, "OutputFtp", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "OutputFtp: `target << ftp(file, name)` (stack [target, file, name] is probable; unverified)."),
    row(0x9, "OutputRun", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "OutputRun: `target << run(file)`; arity unverified."),
    row(0xb, "Missile", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "Missile: missile(type, start, end); arity unverified."),
    row(0xc, "Del", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Del: pops the object and deletes it (Destroy semantics are the host's)."),
    row(0xd, "Test", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Test: pops a value and sets the test flag to its truthiness."),
    row(0xe, "Not", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Not: pops v, pushes 1 if v is falsy else 0."),
    row(0xf, "Jmp", "u", Count::N(0), Count::N(0), Flow::Jump, Status::Verified, Class::Core, "Jmp: unconditional jump to absolute word offset operand0 (no loop budget check)."),
    row(0x10, "Jnz", "u", Count::N(0), Count::N(0), Flow::CondFlag, Status::Verified, Class::Core, "Jnz: jump if the test flag is set; reads the flag, pops nothing."),
    row(0x11, "Jz", "u", Count::N(0), Count::N(0), Flow::CondFlag, Status::Verified, Class::Core, "Jz: jump if the test flag is clear; reads the flag, pops nothing."),
    row(0x12, "Ret", "-", Count::N(1), Count::N(0), Flow::Return, Status::Verified, Class::Core, "Ret: pops the return value and returns it."),
    row(0x13, "IsLoc", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsLoc: pops v; sets the flag to isloc(v) (followed by GetFlag when the value is read)."),
    row(0x14, "IsMob", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsMob: pops v; flag = ismob(v)."),
    row(0x15, "IsObj", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsObj: pops v; flag = isobj(v)."),
    row(0x16, "IsArea", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsArea: pops v; flag = isarea(v)."),
    row(0x17, "IsTurf", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsTurf: pops v; flag = isturf(v)."),
    row(0x18, "Alert", "-", Count::N(6), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Alert: stack [user, message, title, b1, b2, b3] (null for omitted); pushes the choice."),
    row(0x19, "EmptyList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "EmptyList: pops a size n, pushes a list of n nulls (`var/L[n]`)."),
    row(0x1a, "NewList", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NewList: pops n values, pushes a new list of them in push order."),
    row(0x1b, "View", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "View: stack [dist, center] (null defaults); pushes the viewable list."),
    row(0x1c, "OView", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "OView: stack [dist, center]; pushes the list of atoms in view excluding the center."),
    row(0x1f, "Block", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Block: stack [corner1, corner2]; pushes the turf rectangle list."),
    row(0x21, "Prob", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Prob: pops chance; pushes 1 with that percent probability else 0 (random source is the host's)."),
    row(0x22, "Rand", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Rand: pops n. null (rand()) pushes a float in [0,1); otherwise an integer in [0,n]."),
    row(0x23, "RandRange", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "RandRange: stack [lo, hi]; pushes an integer in [lo,hi]."),
    row(0x24, "Sleep", "-", Count::N(1), Count::N(0), Flow::Yield, Status::Verified, Class::Core, "Sleep: pops delay in ticks; yield point (0 = yield for one scheduler turn)."),
    row(0x25, "Spawn", "u", Count::N(1), Count::N(0), Flow::Spawn, Status::Verified, Class::Core, "Spawn: pops delay; the code from the next instruction up to operand0 runs later in a new fiber (same frame variables), the current fiber continues at operand0."),
    row(0x27, "BrowseRsc", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "BrowseRsc: stack [target, file, name]; send a file to a client cache."),
    row(0x28, "IsIcon", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsIcon: pops v; pushes isicon(v)."),
    row(0x29, "Call", "vu", Count::CallArgs(1), Count::N(1), Flow::Call, Status::Verified, Class::Core, "Call: operand0 = receiver+proc variable chain, operand1 = arg count (0xffff = one arglist value on the stack). Pops args, pushes the result."),
    row(0x2a, "CallStatement", "vu", Count::CallArgs(1), Count::N(1), Flow::Call, Status::Inferred, Class::Core, "CallStatement: emitted for a call used as a statement, always followed by Pop; stack shape equals Call. The difference from Call (if any) is not visible in stack terms."),
    row(0x2b, "CallPath", "u", Count::OpPlus(0, 1), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallPath: stack [procpath, args...]; calls a global proc named by a path value (call(/proc/x)(...))."),
    row(0x2c, "CallParent", "-", Count::N(0), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallParent: `..()` with no arguments: calls the parent proc passing the current frame's arguments; pushes the result."),
    row(0x2d, "CallParentArgs", "u", Count::Op(0), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallParentArgs: `..(a,b)`: pops n args, calls the parent proc, pushes the result."),
    row(0x2e, "CallSelf", "-", Count::N(0), Count::N(1), Flow::Call, Status::Inferred, Class::Core, "CallSelf: `.()` with the current arguments; pushes the result."),
    row(0x2f, "CallSelfArgs", "u", Count::Op(0), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallSelfArgs: `.(args)`: pops n args, recursive call of the current proc."),
    row(0x30, "CallGlob", "uu", Count::Op(0), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallGlob: operand0 = arg count, operand1 = global proc; pops args, pushes the result."),
    row(0x31, "LogE", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "LogE: log(x), the natural logarithm."),
    row(0x32, "Log", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Log: stack [base, x]; log(base, x)."),
    row(0x33, "GetVar", "v", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "GetVar: pushes the value of the variable operand."),
    row(0x34, "SetVar", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "SetVar: pops a value into the variable operand."),
    row(0x35, "SetVarExpr", "v", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SetVarExpr: stores the top of stack into the variable operand and leaves it on the stack."),
    row(0x36, "GetFlag", "-", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "GetFlag: pushes the test flag as 1 or 0."),
    row(0x37, "Teq", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Teq: pops the right operand, KEEPS the left on the stack, sets the flag to left == right. A value consumer emits Pop; GetFlag; a condition Pop; Jz."),
    row(0x38, "Tne", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tne: pops [a, b]; pushes a != b as 1/0."),
    row(0x39, "Tl", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tl: pushes a < b as 1/0 (strings compare lexically, null as 0)."),
    row(0x3a, "Tg", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tg: pushes a > b."),
    row(0x3b, "Tle", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tle: pushes a <= b."),
    row(0x3c, "Tge", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tge: pushes a >= b."),
    row(0x3d, "UnaryNeg", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "UnaryNeg: pushes -v."),
    row(0x3e, "Add", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Add: numbers add, text concatenates, list + value/list builds a new list."),
    row(0x3f, "Sub", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Sub: a - b (list - value removes copies)."),
    row(0x40, "Mul", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Mul: a * b."),
    row(0x41, "Div", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Div: a / b (division by zero is a runtime error)."),
    row(0x42, "Mod", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Mod: a % b (integer modulo; truncates both operands)."),
    row(0x43, "Round", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Round: round(x) and floor(x) both compile to this (DreamMaker output for round(a) and floor(a) is identical), so it is floor."),
    row(0x44, "RoundN", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "RoundN: stack [x, n]; round(x, n): nearest multiple of n."),
    row(0x45, "AugAdd", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `+=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x46, "AugSub", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `-=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x47, "AugMul", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `*=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x48, "AugDiv", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `/=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x49, "AugMod", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `%=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x4a, "AugBand", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `&=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x4b, "AugBor", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `|=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x4c, "AugXor", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `^=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x4d, "AugLShift", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `<<=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x4e, "AugRShift", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `>>=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x50, "PushInt", "u", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PushInt: pushes operand0 as an UNSIGNED 16-bit integer."),
    row(0x51, "Pop", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Pop: discards the top of stack (flag untouched)."),
    row(0x52, "IterLoad", "uu", Count::Special, Count::N(0), Flow::Iterator, Status::Verified, Class::Core, "IterLoad: pops the thing to iterate (list, world, typesof() list, ...) and pushes an iterator frame on the iterator stack. operand0 = kind (5 plain, 20 key/value pairs; 6 block(A, B), 7 view, 8 oview, 13 range, 14 orange, 15 viewers, 16 oviewers, 17 hearers, 18 ohearers pop their two arguments; 19 block(x1, y1, z1, x2, y2, z2) pops six), operand1 = filter mask."),
    row(0x53, "IterNext", "-", Count::N(0), Count::N(1), Flow::Iterator, Status::Verified, Class::Core, "IterNext: pushes the next element (null at the end) and sets the flag to whether one existed; at the end it pops the iterator frame."),
    row(0x54, "IterPush", "-", Count::N(0), Count::N(0), Flow::Iterator, Status::Inferred, Class::Core, "IterPush: saves the current iterator frame for a nested loop."),
    row(0x55, "IterPop", "-", Count::N(0), Count::N(0), Flow::Iterator, Status::Inferred, Class::Core, "IterPop: restores the iterator frame saved by IterPush."),
    row(0x56, "Num2TextSigFigs", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Num2TextSigFigs: stack [n, figures]; num2text(n, figures)."),
    row(0x57, "Roll", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Roll: stack [n, sides]; roll(n, sides) = sum of n dice."),
    row(0x59, "Range", "u", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Range: stack [dist, center]; range(dist, center) list. operand0 is the constant 0xae."),
    row(0x5a, "LocatePos", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "LocatePos: stack [x, y, z]; locate(x,y,z) turf."),
    row(0x5b, "LocateRef", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "LocateRef: pops a tag/ref/type; locate(v)."),
    row(0x5c, "Flick", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Flick: stack [state, atom]; flick()."),
    row(0x5d, "Shutdown", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Shutdown: shutdown() (zero arguments)."),
    row(0x5e, "Startup", "u", Count::Op(0), Count::N(0), Flow::Fall, Status::Unused, Class::Host, "Startup: not emitted by dmbc."),
    row(0x5f, "RollStr", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "RollStr: pops a \"NdM\" text; pushes the roll."),
    row(0x60, "PushVal", "V", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PushVal: pushes the constant value operand (null, number from IEEE f32 bits, string, resource, type path, proc path)."),
    row(0x61, "NewImage", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "NewImage: image(icon, loc) two-argument form, as the game uses it; other arities use NewImageArgs."),
    row(0x62, "PreInc", "v", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PreInc: ++v on the variable operand; pushes the new value."),
    row(0x63, "PostInc", "v", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PostInc: v++; pushes the old value."),
    row(0x64, "PreDec", "v", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PreDec: --v; pushes the new value."),
    row(0x65, "PostDec", "v", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PostDec: v--; pushes the old value."),
    row(0x66, "Inc", "v", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Inc: v++ as a statement; pushes nothing."),
    row(0x67, "Dec", "v", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Dec: v-- as a statement; pushes nothing."),
    row(0x68, "Abs", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Abs."),
    row(0x69, "Sqrt", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Sqrt (negative argument is a runtime error)."),
    row(0x6a, "Pow", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Pow: stack [a, b]; a ** b."),
    row(0x6b, "Turn", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Turn: stack [dir_or_icon, angle]; turn()."),
    row(0x6c, "AddText", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "AddText: pops n texts, pushes their concatenation."),
    row(0x6d, "Length", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Length: length(v): text length, list length."),
    row(0x6e, "CopyText", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "CopyText: stack [text, start, end]; copytext (1-based, end exclusive, negative from end)."),
    row(0x6f, "FindText", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindText: stack [haystack, needle, start, end]; findtext (case-insensitive), 0 if absent."),
    row(0x70, "FindTextEx", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindTextEx: as FindText, case-sensitive."),
    row(0x71, "CmpText", "-", Count::Special, Count::N(0), Flow::Fall, Status::Inferred, Class::Core, "CmpText: like Teq for text: keeps the left operand, flag = equality (variadic text comparison)."),
    row(0x72, "SortText", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SortText: pops n; sorttext(a, b, ...) = -1/0/1 comparison (case-insensitive)."),
    row(0x73, "SortTextEx", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SortTextEx: sorttextEx, case-sensitive."),
    row(0x74, "UpperText", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "UpperText."),
    row(0x75, "LowerText", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "LowerText."),
    row(0x76, "Text2Num", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Text2Num: text2num(text); null if not a number."),
    row(0x77, "Num2Text", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Num2Text: num2text(n) with six significant digits."),
    row(0x78, "Switch", "S", Count::N(1), Count::N(0), Flow::Switch, Status::Verified, Class::Core, "Switch: pops the subject, jumps to the case target whose constant equals it, else the default."),
    row(0x79, "PickSwitch", "P", Count::N(0), Count::N(0), Flow::Switch, Status::Verified, Class::Core, "PickSwitch: draws a random 16-bit number and jumps to the first case whose cumulative threshold exceeds it, else the default (lazy pick with constant weights)."),
    row(0x7a, "SwitchRange", "R", Count::N(1), Count::N(0), Flow::Switch, Status::Verified, Class::Core, "SwitchRange: pops the subject; numeric ranges first, then exact constants, else default."),
    row(0x7b, "ListGet", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ListGet: stack [list, index]; pushes list[index] (1-based; assoc lists look up keys)."),
    row(0x7c, "ListSet", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "ListSet: stack [value, list, index]; list[index] = value."),
    row(0x7d, "IsType", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsType: stack [value, type]; istype(value, type) as 1/0."),
    row(0x7e, "Band", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Band: a & b on 24-bit integers."),
    row(0x7f, "Bor", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Bor."),
    row(0x80, "Bxor", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Bxor."),
    row(0x81, "Bnot", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Bnot: ~a on 24 bits."),
    row(0x82, "LShift", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "LShift."),
    row(0x83, "RShift", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "RShift."),
    row(0x84, "DbgFile", "u", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "DbgFile: debug source file marker (no effect)."),
    row(0x85, "DbgLine", "u", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "DbgLine: debug source line marker (no effect)."),
    row(0x86, "Step", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Step: stack [mover, dir]; flag = success."),
    row(0x87, "StepTo", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepTo: stack [mover, target, min]; flag = success."),
    row(0x88, "StepAway", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepAway: stack [mover, target, max]; flag = success."),
    row(0x89, "StepTowards", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepTowards: stack [mover, target]; flag = success."),
    row(0x8a, "StepRand", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepRand: stack [mover]; flag = success."),
    row(0x8b, "Walk", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Walk: stack [mover, dir, lag]; no result."),
    row(0x8c, "WalkTo", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkTo: stack [mover, target, min, lag]."),
    row(0x8d, "WalkAway", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkAway: stack [mover, target, max, lag]."),
    row(0x8e, "WalkTowards", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkTowards: stack [mover, target, lag]."),
    row(0x8f, "WalkRand", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkRand: stack [mover, lag]."),
    row(0x90, "GetStep", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStep: stack [ref, dir]."),
    row(0x91, "GetStepTo", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStepTo: stack [ref, target, min]."),
    row(0x92, "GetStepAway", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStepAway: stack [ref, target, max]."),
    row(0x93, "GetStepTowards", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStepTowards: stack [ref, target]."),
    row(0x94, "GetStepRand", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStepRand: stack [ref]."),
    row(0x95, "GetDist", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetDist: stack [a, b]."),
    row(0x96, "GetDir", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetDir: stack [a, b]."),
    row(0x97, "LocateType", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "LocateType: stack [type_or_tag, container]; `locate(x) in container`."),
    row(0x98, "Shell", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Shell: shell(cmd)."),
    row(0x99, "Text2File", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Text2File: stack [text, file]."),
    row(0x9a, "File2Text", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "File2Text."),
    row(0x9b, "FCopy", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FCopy: stack [src, dst]."),
    row(0x9e, "IsNull", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsNull: pushes isnull(v)."),
    row(0x9f, "IsNum", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsNum."),
    row(0xa0, "IsText", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsText."),
    row(0xa1, "StatPanel", "-", Count::Special, Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "StatPanel: statpanel(name, ...) arity not exercised by fixtures."),
    row(0xa2, "StatPanelCheck", "-", Count::Special, Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "StatPanelCheck: statpanel check; arity not exercised."),
    row(0xa5, "Min", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Min: pops n values; pushes the smallest."),
    row(0xa6, "Max", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Max."),
    row(0xa7, "TypesOf", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "TypesOf: pops n types; pushes the list of all types that are subtypes of any."),
    row(0xa8, "CKey", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "CKey: ckey(text): lowercase, alphanumerics only."),
    row(0xa9, "IsIn", "u", Count::Special, Count::N(0), Flow::Fall, Status::Verified, Class::Core, "IsIn: operand0 = mode: 5 pops [list, item], 11 pops [lo, hi, item]; sets the flag only (GetFlag pushes it)."),
    row(0xaa, "Browse", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "Browse: stack [target, html]; `target << browse(html)`."),
    row(0xab, "BrowseOpt", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "BrowseOpt: stack [target, html, options]."),
    row(0xac, "FList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FList: flist(path)."),
    row(0xad, "ORange", "u", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "ORange: stack [dist, center]; orange()."),
    row(0xaf, "Read", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "Read: pops a savefile node (from Index) and pushes the value read (`S[key] >> v`)."),
    row(0xb0, "Index", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "Index: stack [savefile, key]; pushes a savefile node that Read or Output then uses."),
    row(0xb1, "PickProb", "Q", Count::Special, Count::N(0), Flow::Switch, Status::Verified, Class::Core, "PickProb: pops one weight per jump target (operand: the targets), jumps to a weighted random one; `pick(a;x, b;y)` with non-constant weights."),
    row(0xb2, "JmpOr", "u", Count::N(0), Count::N(0), Flow::CondStack, Status::Verified, Class::Core, "JmpOr: if the top of stack is truthy jump to operand0 keeping it; else pop it and fall through (short-circuit ||)."),
    row(0xb3, "JmpAnd", "u", Count::N(0), Count::N(0), Flow::CondStack, Status::Verified, Class::Core, "JmpAnd: if the top of stack is falsy jump to operand0 keeping it; else pop it and fall through (short-circuit &&)."),
    row(0xb4, "FDel", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FDel."),
    row(0xb5, "CallName", "u", Count::OpPlus(0, 2), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallName: stack [object, name, args...]; operand0 = arg count; call(obj, name)(...)."),
    row(0xb6, "ShutdownArgs", "-", Count::Special, Count::N(0), Flow::Fall, Status::Unused, Class::Host, "ShutdownArgs: not emitted by dmbc."),
    row(0xb7, "List2Params", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "List2Params."),
    row(0xb8, "Params2List", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Params2List."),
    row(0xb9, "CKeyEx", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "CKeyEx."),
    row(0xba, "PromptCheck", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "PromptCheck: follows Input; pops the raw answer, pushes it (null on cancel); also sets the flag."),
    row(0xbb, "Rgb", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Rgb: stack [r, g, b]."),
    row(0xbc, "HasCall", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "HasCall: stack [object, name]."),
    row(0xbe, "HtmlEncode", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "HtmlEncode."),
    row(0xbf, "HtmlDecode", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "HtmlDecode."),
    row(0xc0, "Time2Text", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Time2Text: stack [time, format]; formats with the host clock and timezone."),
    row(0xc1, "Input", "uuu", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Input: stack [prompt, title, default, list_or_null]; operands (type mask, ...). Pushes the raw answer; PromptCheck follows."),
    row(0xc2, "Sin", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Unused, Class::Core, "Sin (older id): dmbc emits 0x182."),
    row(0xc3, "Cos", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Unused, Class::Core, "Cos (older id): dmbc emits 0x183."),
    row(0xc4, "ArcSin", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ArcSin (degrees)."),
    row(0xc5, "ArcCos", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ArcCos (degrees)."),
    row(0xc6, "InputColor", "uuu", Count::N(4), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "InputColor: color picker input."),
    row(0xc7, "Crash", "-", Count::N(1), Count::N(0), Flow::Throw, Status::Verified, Class::Core, "Crash: pops the message and raises a runtime error (CRASH())."),
    row(0xc8, "NewAssocList", "u", Count::Twice(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NewAssocList: pops n (key, value) pairs; pushes an associative list (also the named-argument package)."),
    row(0xc9, "CallParentArgList", "-", Count::N(1), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallParentArgList: pops an arglist; calls the parent proc with it."),
    row(0xca, "CallSelfArgList", "-", Count::N(1), Count::N(1), Flow::Call, Status::Inferred, Class::Core, "CallSelfArgList: pops an arglist; recursive call."),
    row(0xcb, "CallPathArgList", "-", Count::N(2), Count::N(1), Flow::Call, Status::Inferred, Class::Core, "CallPathArgList: stack [procpath, arglist]."),
    row(0xcc, "CallNameArgList", "-", Count::N(3), Count::N(1), Flow::Call, Status::Inferred, Class::Core, "CallNameArgList: stack [object, name, arglist]."),
    row(0xcd, "CallGlobalArgList", "u", Count::N(1), Count::N(1), Flow::Call, Status::Verified, Class::Core, "CallGlobalArgList: operand0 = global proc; pops an arglist."),
    row(0xcf, "NewArgList", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "NewArgList: stack [type, arglist]; new with an arglist."),
    row(0xd0, "MinList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "MinList: min(list)."),
    row(0xd1, "MaxList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "MaxList: max(list)."),
    row(0xd2, "Pick", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Pick: pops a list; pushes a random element."),
    row(0xd3, "NewImageArgList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "NewImageArgList: image(a, b, name = c): pops one assoc list of the arguments (dmbc: named_arguments, then 0xd3)."),
    row(0xd4, "NewImageArgs", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "NewImageArgs: image(a, b, ...) pops n."),
    row(0xd7, "FCopyRsc", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FCopyRsc."),
    row(0xd9, "ShellAllowed", "-", Count::Special, Count::N(0), Flow::Fall, Status::Unused, Class::Host, "ShellAllowed: not emitted."),
    row(0xda, "RandSeed", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "RandSeed."),
    row(0xdb, "Text2Ascii", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Text2Ascii: stack [text, pos]."),
    row(0xdc, "Ascii2Text", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Ascii2Text."),
    row(0xdd, "IconStates", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconStates."),
    row(0xde, "IconNew", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconNew: icon() constructor; pops n (engine library code)."),
    row(0xdf, "TurnOrFlipIcon", "uv", Count::N(1), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "TurnOrFlipIcon: operand0 mode, operand1 icon var; pops the argument."),
    row(0xe1, "IconIntensity", "v", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconIntensity: pops 3, mutates the icon variable operand."),
    row(0xe2, "IconSwapColor", "v", Count::N(2), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconSwapColor."),
    row(0xe3, "ShiftIcon", "v", Count::N(3), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "ShiftIcon."),
    row(0xe4, "IsFile", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsFile."),
    row(0xe5, "Viewers", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Viewers: stack [dist, center]."),
    row(0xe6, "OViewers", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "OViewers."),
    row(0xe7, "Hearers", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Hearers."),
    row(0xe8, "OHearers", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "OHearers."),
    row(0xe9, "DbNewConnection", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xea, "DbNewQuery", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xeb, "DbConnect", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xec, "DbExecute", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xed, "DbNextRow", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xee, "DbErrorMsg", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xef, "DbClose", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf0, "DbIsConnected", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf1, "DbRowsAffected", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf2, "DbRowCount", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf3, "DbQuote", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf4, "DbColumns", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "Database (older per-op ids): dmbc emits the combined Database 0x12b instead."),
    row(0xf5, "IsPath", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsPath."),
    row(0xf6, "IsSubPath", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "IsSubPath: ispath(a, b)."),
    row(0xf7, "FExists", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FExists."),
    row(0xf8, "JmpLoop", "u", Count::N(0), Count::N(0), Flow::Jump, Status::Verified, Class::Core, "JmpLoop: Jmp that also charges the loop budget."),
    row(0xf9, "JnzLoop", "u", Count::N(0), Count::N(0), Flow::CondFlag, Status::Verified, Class::Core, "JnzLoop: Jnz that also charges the loop budget."),
    row(0xfa, "JzLoop", "u", Count::N(0), Count::N(0), Flow::CondFlag, Status::Verified, Class::Core, "JzLoop: Jz that also charges the loop budget."),
    row(0xfb, "PopN", "u", Count::Op(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "PopN: pops n values."),
    row(0xfc, "Check2Numbers", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Check2Numbers: peeks the top two values; runtime error unless both numbers (precedes ForRange)."),
    row(0xfd, "ForRange", "uv", Count::N(0), Count::N(0), Flow::Iterator, Status::Verified, Class::Core, "ForRange: stack [cur, end]; if cur <= end set the variable operand to cur, cur += 1 and fall through; else jump to operand0 (loop exit). Stack unchanged until PopN 2."),
    row(0xfe, "Check3Numbers", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Check3Numbers: as Check2Numbers for three values."),
    row(0xff, "ForRangeStep", "uv", Count::N(0), Count::N(0), Flow::Iterator, Status::Verified, Class::Core, "ForRangeStep: stack [cur, end, step]; like ForRange with the step (negative steps count down)."),
    row(0x100, "DmsNewKernel", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "DmsNewKernel: not emitted."),
    row(0x101, "DmsParse", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "DmsParse: not emitted."),
    row(0x102, "DmsExportText", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "DmsExportText: not emitted."),
    row(0x103, "Eval", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Eval: pops text, evaluates it as DM script (host)."),
    row(0x104, "DmsPrepare", "-", Count::Special, Count::Special, Flow::Fall, Status::Unused, Class::Host, "DmsPrepare: not emitted."),
    row(0x105, "IconDrawBox", "v", Count::N(5), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconDrawBox: library code."),
    row(0x106, "IconInsert", "uv", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconInsert: /icon/proc/Insert pushes src.icon and its 6 arguments (operand0 = 7), then pops the pushed result; the variable operand is src.icon."),
    row(0x107, "UrlEncode", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "UrlEncode: stack [text, format]."),
    row(0x108, "UrlDecode", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "UrlDecode."),
    row(0x109, "Md5", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Md5."),
    row(0x10a, "Text2Path", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Text2Path."),
    row(0x10b, "WinOutput", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WinOutput: stack [target, text, control]; output to a skin control."),
    row(0x10c, "WinSet", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WinSet."),
    row(0x10d, "WinGet", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "WinGet."),
    row(0x10e, "WinClone", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WinClone."),
    row(0x10f, "WinShow", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WinShow."),
    row(0x110, "IconMapColors", "uv", Count::OpPlus(0, 1), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "IconMapColors: stack [icon, args...]; operand0 = arg count, operand1 = the icon variable; a Pop follows in the game, so it pushes one value."),
    row(0x111, "IconScale", "v", Count::N(2), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconScale."),
    row(0x112, "IconCrop", "v", Count::N(4), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconCrop."),
    row(0x113, "Rgba", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "Rgba: rgb(r,g,b,a) four-component form."),
    row(0x114, "IconStatesMode", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconStatesMode."),
    row(0x115, "IconGetPixel", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconGetPixel: /icon/proc/GetPixel pushes src.icon and its 6 arguments (operand0 = 7); pushes the colour."),
    row(0x116, "CallLib", "u", Count::OpPlus(0, 2), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "CallLib: stack [library, function, args...]; operand0 = arg count. Shape read from game code (rust-g calls), not run against BYOND."),
    row(0x117, "CallLibArgList", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "CallLibArgList: stack [library, function, arglist]."),
    row(0x118, "WinExists", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "WinExists."),
    row(0x119, "IconBlend", "v", Count::N(4), Count::N(0), Flow::Fall, Status::Inferred, Class::Host, "IconBlend."),
    row(0x11a, "IconSize", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "IconSize: stack [icon, which] (1 width, 2 height)."),
    row(0x11b, "Bounds", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Bounds: pops n; bounds()."),
    row(0x11c, "OBounds", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "OBounds."),
    row(0x11d, "BoundsDist", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "BoundsDist."),
    row(0x11e, "StepSpeed", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepSpeed: flag = success."),
    row(0x11f, "StepToSpeed", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepToSpeed."),
    row(0x120, "StepAwaySpeed", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepAwaySpeed."),
    row(0x121, "StepTowardsSpeed", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepTowardsSpeed."),
    row(0x122, "StepRandSpeed", "-", Count::N(2), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "StepRandSpeed."),
    row(0x123, "WalkSpeed", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkSpeed."),
    row(0x124, "WalkToSpeed", "-", Count::N(5), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkToSpeed."),
    row(0x125, "WalkAwaySpeed", "-", Count::N(5), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkAwaySpeed."),
    row(0x126, "WalkTowardsSpeed", "-", Count::N(4), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkTowardsSpeed."),
    row(0x127, "WalkRandSpeed", "-", Count::N(3), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "WalkRandSpeed."),
    row(0x128, "Animate", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Animate: pops one assoc argument package; pushes null (the compiler pops it after a statement call)."),
    row(0x129, "NullAnimate", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "NullAnimate: animate(target); pushes null."),
    row(0x12a, "MatrixNew", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "MatrixNew: pops n; matrix() is a host object."),
    row(0x12b, "Database", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Database: engine-library multiplexer: stack [src, mode, args...], operand0 = count; pushes the result."),
    row(0x12c, "Try", "u", Count::N(0), Count::N(0), Flow::Try, Status::Verified, Class::Core, "Try: opens a handler whose catch code starts at operand0; pushes a try frame (stack depth saved)."),
    row(0x12d, "Throw", "-", Count::N(1), Count::N(0), Flow::Throw, Status::Verified, Class::Core, "Throw: pops a value and unwinds to the nearest try frame, pushing the value for the handler's SetVar."),
    row(0x12e, "Catch", "u", Count::N(0), Count::N(0), Flow::Try, Status::Verified, Class::Core, "Catch: marks the end of the protected body: pops the try frame and jumps to operand0 (past the handler)."),
    row(0x12f, "TryJmp", "u", Count::N(0), Count::N(0), Flow::Try, Status::Inferred, Class::Core, "TryJmp: jump (goto/continue) that stays inside a protected range."),
    row(0x130, "ReplaceText", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ReplaceText: stack [text, needle, replacement, start, end]."),
    row(0x131, "ReplaceTextEx", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ReplaceTextEx."),
    row(0x132, "FindLastText", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindLastText."),
    row(0x133, "FindLastTextEx", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindLastTextEx."),
    row(0x134, "SpanText", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SpanText."),
    row(0x135, "NonSpanText", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NonSpanText."),
    row(0x136, "SplitText", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SplitText: stack [text, delim, start, end, include_delims]."),
    row(0x137, "JoinText", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "JoinText: stack [list, glue, start, end]."),
    row(0x138, "JsonEncode", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "JsonEncode."),
    row(0x139, "JsonDecode", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "JsonDecode."),
    row(0x13a, "RegexNew", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "RegexNew: regex(pattern, flags) pops n."),
    row(0x13b, "FilterNewArgList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "FilterNewArgList: filter(arglist)."),
    row(0x13c, "PushTop", "-", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PushTop: duplicates the top of stack."),
    row(0x13d, "SetCacheJmpIfNull", "u", Count::N(1), Count::Special, Flow::Fall, Status::Verified, Class::Core, "SetCacheJmpIfNull: pops v into the Cache register; if v is null jump to operand0 leaving null on the stack (safe-access `?.`)."),
    row(0x13e, "SetCachePopJmpIfNull", "u", Count::N(1), Count::Special, Flow::Fall, Status::Inferred, Class::Core, "SetCachePopJmpIfNull: as SetCacheJmpIfNull but the null is not left on the stack on the jump edge (assumed)."),
    row(0x13f, "PushEval", "-", Count::N(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "PushEval: pushes the value left by the previous Aug instruction (the expression value of `x += y`)."),
    row(0x140, "TestEquiv", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "TestEquiv: a ~= b (case-insensitive text equivalence, list element-wise)."),
    row(0x141, "TestNotEquiv", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "TestNotEquiv: a ~! b."),
    row(0x142, "PushCache", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "PushCache: saves the Cache register on the cache save stack."),
    row(0x143, "PopCache", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "PopCache: restores the Cache register."),
    row(0x144, "Tan", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Unused, Class::Core, "Tan (older id): dmbc emits 0x184."),
    row(0x145, "ArcTan", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ArcTan (degrees)."),
    row(0x146, "ArcTan2", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "ArcTan2: arctan(y, x) two-argument form (degrees)."),
    row(0x147, "IsList", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsList."),
    row(0x148, "Ref", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "Ref: ref(v): \"[0x..]\" reference text."),
    row(0x149, "IsMovable", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Host, "IsMovable: flag = ismovable(v)."),
    row(0x14a, "Clamp", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "Clamp: stack [v, lo, hi]."),
    row(0x14b, "Sha1", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Sha1."),
    row(0x14c, "Text2AsciiChar", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Text2AsciiChar."),
    row(0x14d, "LengthChar", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "LengthChar."),
    row(0x14e, "CopyTextChar", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "CopyTextChar."),
    row(0x14f, "FindTextChar", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindTextChar."),
    row(0x150, "FindTextExChar", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindTextExChar."),
    row(0x151, "ReplaceTextChar", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ReplaceTextChar."),
    row(0x152, "ReplaceTextExChar", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ReplaceTextExChar."),
    row(0x153, "FindLastTextChar", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindLastTextChar."),
    row(0x154, "FindLastTextExChar", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "FindLastTextExChar."),
    row(0x155, "SpanTextChar", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SpanTextChar."),
    row(0x156, "NonSpanTextChar", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NonSpanTextChar."),
    row(0x157, "SplitTextChar", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SplitTextChar."),
    row(0x158, "Text2NumRadix", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "Text2NumRadix: stack [text, radix]."),
    row(0x159, "Num2TextRadix", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "Num2TextRadix: stack [n, figures, radix]."),
    row(0x15a, "AssignInto", "v", Count::Special, Count::N(0), Flow::Fall, Status::Inferred, Class::Core, "AssignInto: indexed assignment through the Cache/CacheKey registers; not exercised."),
    row(0x15b, "PushCacheKey", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "PushCacheKey: saves the CacheKey register."),
    row(0x15c, "PopCacheKey", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "PopCacheKey: restores it."),
    row(0x15d, "Time2TextTZ", "u", Count::N(3), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "Time2TextTZ: stack [time, format, timezone]; needs the host clock and zone data."),
    row(0x15e, "GeneratorInitialize", "v", Count::N(4), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "GeneratorInitialize: four values; the result is stored into the generator by the next SetVar."),
    row(0x15f, "SpliceText", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SpliceText."),
    row(0x160, "SpliceTextChar", "-", Count::N(4), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "SpliceTextChar."),
    row(0x161, "RgbEx", "-", Count::N(5), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "RgbEx: stack [a, b, c, alpha, space]; rgb(a, b, c, alpha, space) with space 0 RGB, 1 HSV, 2 HSL."),
    row(0x162, "Rgb2Num", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Rgb2Num: stack [color, space]."),
    row(0x163, "GradientList", "-", Count::Special, Count::N(1), Flow::Fall, Status::Unused, Class::Host, "GradientList: not emitted."),
    row(0x164, "Gradient", "-", Count::Special, Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "Gradient: gradient(list/values, index)."),
    row(0x165, "LoadResource", "u", Count::Special, Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "LoadResource: load a resource by operand."),
    row(0x166, "IsPointer", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "IsPointer."),
    row(0x167, "JsonEncodeFlags", "u", Count::N(2), Count::N(1), Flow::Fall, Status::Inferred, Class::Core, "JsonEncodeFlags: stack [value, flags]; json_encode(value, flags)."),
    row(0x169, "Ceil", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Ceil."),
    row(0x16a, "Trunc", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Trunc."),
    row(0x16b, "Fract", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Fract."),
    row(0x16c, "IsNan", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "IsNan: flag = isnan(v)."),
    row(0x16d, "IsInf", "-", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "IsInf: flag = isinf(v)."),
    row(0x16e, "TrimText", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "TrimText."),
    row(0x16f, "FTime", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "FTime: stack [file, mode]."),
    row(0x170, "BlockCoordinates", "-", Count::N(6), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "BlockCoordinates: block(x1,y1,z1,x2,y2,z2) with defaults."),
    row(0x172, "NoiseHash", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NoiseHash: pops n."),
    row(0x173, "Square", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Square: v*v."),
    row(0x175, "GetStepsTo", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "GetStepsTo."),
    row(0x176, "Modulo", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Modulo: a %% b (floored modulo, works on floats)."),
    row(0x177, "AugModulo", "v", Count::N(1), Count::N(0), Flow::Fall, Status::Verified, Class::Core, "Aug: pops the right operand and applies `%%=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval."),
    row(0x178, "RefCount", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "RefCount."),
    row(0x179, "LoadExt", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "LoadExt: stack [library, function]."),
    row(0x17a, "CallExt", "u", Count::OpPlus(0, 1), Count::N(1), Flow::Call, Status::Inferred, Class::Host, "CallExt: stack [handle, args...]."),
    row(0x17b, "CallExtArgList", "-", Count::N(2), Count::N(1), Flow::Call, Status::Inferred, Class::Host, "CallExtArgList: stack [handle, arglist] (as `call_ext(handle)(args)` compiles in the game)."),
    row(0x17c, "NewAList", "u", Count::Twice(0), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "NewAList: pops n (key, value) pairs; pushes an alist."),
    row(0x17e, "IterPairValue", "v", Count::N(0), Count::N(0), Flow::Iterator, Status::Inferred, Class::Core, "IterPairValue: stores the value of the current key/value pair in the variable operand."),
    row(0x17f, "NewPixloc", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "NewPixloc."),
    row(0x180, "NewVector", "u", Count::Op(0), Count::N(1), Flow::Fall, Status::Inferred, Class::Host, "NewVector."),
    row(0x181, "BoundPixloc", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Host, "BoundPixloc."),
    row(0x182, "Sin", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Sin (degrees)."),
    row(0x183, "Cos", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Cos (degrees)."),
    row(0x184, "Tan", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Tan (degrees)."),
    row(0x185, "AsType", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Unused, Class::Core, "AsType: not emitted."),
    row(0x186, "Sign", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Sign."),
    row(0x187, "Lerp", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "Lerp: stack [a, b, t]."),
    row(0x188, "ValuesSum", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ValuesSum."),
    row(0x189, "ValuesProduct", "-", Count::N(1), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ValuesProduct."),
    row(0x18a, "ValuesDot", "-", Count::N(2), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ValuesDot."),
    row(0x18b, "ValuesCutUnder", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ValuesCutUnder."),
    row(0x18c, "ValuesCutOver", "-", Count::N(3), Count::N(1), Flow::Fall, Status::Verified, Class::Core, "ValuesCutOver."),
    row(0x1337, "AuxtoolsDebugBreak", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Unused, Class::Core, "AuxtoolsDebugBreak: not emitted."),
    row(0x1338, "AuxtoolsDebugBreakNop", "-", Count::N(0), Count::N(0), Flow::Fall, Status::Unused, Class::Core, "AuxtoolsDebugBreakNop: not emitted."),
];

/// The row for `opcode`, if the registry knows it.
pub fn lookup(opcode: u32) -> Option<&'static OpInfo> {
    // A direct index by opcode (every instruction the interpreter runs by the table asks this; a binary search was 1.5 % of a boot).
    static INDEX: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let top = ROWS.iter().map(|r| r.opcode).max().unwrap_or(0) as usize;
        let mut v = vec![u16::MAX; top + 1];
        for (i, r) in ROWS.iter().enumerate() {
            if v[r.opcode as usize] == u16::MAX {
                v[r.opcode as usize] = i as u16;
            }
        }
        v
    });
    match index.get(opcode as usize) {
        Some(&i) if i != u16::MAX => Some(&ROWS[i as usize]),
        _ => None,
    }
}

fn count_text(c: Count) -> String {
    match c {
        Count::N(n) => n.to_string(),
        Count::Op(i) => format!("op{i}"),
        Count::OpPlus(i, k) => format!("op{i}+{k}"),
        Count::Twice(i) => format!("2*op{i}"),
        Count::CallArgs(i) => format!("op{i} (0xffff: 1)"),
        Count::Special => "see note".into(),
    }
}

fn flow_text(f: Flow) -> &'static str {
    match f {
        Flow::Fall => "fall",
        Flow::Jump => "jump",
        Flow::CondFlag => "cond (flag)",
        Flow::CondStack => "cond (stack)",
        Flow::Return => "return",
        Flow::Call => "call",
        Flow::Iterator => "iterator",
        Flow::Yield => "yield",
        Flow::Spawn => "spawn",
        Flow::Try => "try",
        Flow::Throw => "throw",
        Flow::Switch => "switch",
    }
}

fn status_text(s: Status) -> &'static str {
    match s {
        Status::Verified => "verified",
        Status::Inferred => "inferred",
        Status::Unused => "unused",
    }
}

/// The generated reference, `runtime/docs/byond_ops.md`.
pub fn markdown() -> String {
    let mut out = String::new();
    out.push_str("# BYOND instruction semantics\n\n");
    out.push_str("Generated from `runtime/crates/bvm/src/ops.rs` (`UPDATE_DOCS=1 cargo test -p rustydream-bvm ops`). Do not edit by hand.\n\n");
    out.push_str("Stack notation: values are listed bottom first. `Test`/`Teq`/`IsIn` and friends set the test flag, `Jz`/`Jnz` read it. ");
    out.push_str("A variable operand (`v`) may chain through the receiver Cache register (`SetCache`). ");
    out.push_str("Class: core = the interpreter implements it itself, host = needs the world through `Host`.\n\n");
    let count = |s: Status| ROWS.iter().filter(|r| r.status == s).count();
    out.push_str(&format!(
        "{} opcodes: {} verified, {} inferred, {} unused.\n\n",
        ROWS.len(),
        count(Status::Verified),
        count(Status::Inferred),
        count(Status::Unused)
    ));
    out.push_str("| opcode | name | operands | pops | pushes | flow | status | class | behaviour |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|\n");
    for r in ROWS {
        out.push_str(&format!(
            "| 0x{:x} | {} | `{}` | {} | {} | {} | {} | {} | {} |\n",
            r.opcode,
            r.name,
            r.shape,
            count_text(r.pops),
            count_text(r.pushes),
            flow_text(r.flow),
            status_text(r.status),
            if r.class == Class::Core { "core" } else { "host" },
            r.note.replace('|', "\\|"),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGISTRY: &str = include_str!("../../../../tools/dmb/src/opcodes.txt");
    const DOC_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/byond_ops.md");

    #[test]
    fn rows_match_the_registry_exactly() {
        let mut expected = Vec::new();
        for line in REGISTRY.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut p = line.split_whitespace();
            let code = u32::from_str_radix(p.next().unwrap(), 16).unwrap();
            let name = p.next().unwrap();
            let shape = p.next().unwrap_or("-");
            expected.push((code, name, shape));
        }
        expected.sort();
        let actual: Vec<_> = ROWS.iter().map(|r| (r.opcode, r.name, r.shape)).collect();
        assert!(actual == expected, "table and registry differ");
        assert!(ROWS.windows(2).all(|w| w[0].opcode < w[1].opcode), "rows must be sorted");
    }

    #[test]
    fn operand_counts_refer_to_fixed_word_operands() {
        for r in ROWS {
            let shape: Vec<char> = r.shape.chars().filter(|c| *c != '-').collect();
            for c in [r.pops, r.pushes] {
                match c {
                    Count::Op(i) | Count::OpPlus(i, _) | Count::Twice(i) | Count::CallArgs(i) => {
                        assert_eq!(
                            shape.get(i as usize).copied(),
                            Some('u'),
                            "{} refers to operand {i} which is not a word",
                            r.name
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn generated_doc_is_in_step() {
        let text = markdown();
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(DOC_PATH, &text).unwrap();
        }
        let on_disk = std::fs::read_to_string(DOC_PATH).unwrap_or_default();
        assert_eq!(
            on_disk.replace("\r\n", "\n"),
            text,
            "runtime/docs/byond_ops.md is stale; run UPDATE_DOCS=1 cargo test -p rustydream-bvm ops"
        );
    }
}
