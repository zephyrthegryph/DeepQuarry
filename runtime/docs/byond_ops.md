# BYOND instruction semantics

Generated from `runtime/crates/bvm/src/ops.rs` (`UPDATE_DOCS=1 cargo test -p rustydream-bvm ops`). Do not edit by hand.

Stack notation: values are listed bottom first. `Test`/`Teq`/`IsIn` and friends set the test flag, `Jz`/`Jnz` read it. A variable operand (`v`) may chain through the receiver Cache register (`SetCache`). Class: core = the interpreter implements it itself, host = needs the world through `Host`.

376 opcodes: 294 verified, 56 inferred, 26 unused.

| opcode | name | operands | pops | pushes | flow | status | class | behaviour |
|---|---|---|---|---|---|---|---|---|
| 0x0 | End | `-` | 0 | 0 | return | verified | core | Return the current `.` value to the caller (also the implicit end of every proc). |
| 0x1 | New | `u` | op0+1 | 1 | fall | verified | host | New: stack [type, args...]; operand = positional arg count. Creates the object (list/datum/atom by type), runs New(args), pushes it. Named args go through NewArgList. |
| 0x2 | Format | `uu` | op1 | 1 | fall | verified | core | Format: operand0 = template string (bytes 0xff,marker = substitution slot), operand1 = number of slots; pops the values, pushes the text. |
| 0x3 | Output | `-` | 2 | 0 | fall | verified | host | Output: stack [target, value]; `target << value`. |
| 0x4 | OutputFormat | `uu` | op1+1 | 0 | fall | verified | host | OutputFormat: stack [target, values...]; `target << "fmt[x]"` fused with Format (operand0 template, operand1 slot count). |
| 0x5 | Stat | `-` | see note | 0 | fall | inferred | host | Stat: stat(name, value) inside a Stat() proc; stack shape not exercised in dmbc fixtures. |
| 0x7 | Link | `-` | 2 | 0 | fall | verified | host | Link: stack [target, url]; `target << link(url)`. |
| 0x8 | OutputFtp | `-` | 3 | 0 | fall | inferred | host | OutputFtp: `target << ftp(file, name)` (stack [target, file, name] is probable; unverified). |
| 0x9 | OutputRun | `-` | 2 | 0 | fall | inferred | host | OutputRun: `target << run(file)`; arity unverified. |
| 0xb | Missile | `-` | 3 | 0 | fall | inferred | host | Missile: missile(type, start, end); arity unverified. |
| 0xc | Del | `-` | 1 | 0 | fall | verified | host | Del: pops the object and deletes it (Destroy semantics are the host's). |
| 0xd | Test | `-` | 1 | 0 | fall | verified | core | Test: pops a value and sets the test flag to its truthiness. |
| 0xe | Not | `-` | 1 | 1 | fall | verified | core | Not: pops v, pushes 1 if v is falsy else 0. |
| 0xf | Jmp | `u` | 0 | 0 | jump | verified | core | Jmp: unconditional jump to absolute word offset operand0 (no loop budget check). |
| 0x10 | Jnz | `u` | 0 | 0 | cond (flag) | verified | core | Jnz: jump if the test flag is set; reads the flag, pops nothing. |
| 0x11 | Jz | `u` | 0 | 0 | cond (flag) | verified | core | Jz: jump if the test flag is clear; reads the flag, pops nothing. |
| 0x12 | Ret | `-` | 1 | 0 | return | verified | core | Ret: pops the return value and returns it. |
| 0x13 | IsLoc | `-` | 1 | 0 | fall | verified | host | IsLoc: pops v; sets the flag to isloc(v) (followed by GetFlag when the value is read). |
| 0x14 | IsMob | `-` | 1 | 0 | fall | verified | host | IsMob: pops v; flag = ismob(v). |
| 0x15 | IsObj | `-` | 1 | 0 | fall | verified | host | IsObj: pops v; flag = isobj(v). |
| 0x16 | IsArea | `-` | 1 | 0 | fall | verified | host | IsArea: pops v; flag = isarea(v). |
| 0x17 | IsTurf | `-` | 1 | 0 | fall | verified | host | IsTurf: pops v; flag = isturf(v). |
| 0x18 | Alert | `-` | 6 | 1 | fall | verified | host | Alert: stack [user, message, title, b1, b2, b3] (null for omitted); pushes the choice. |
| 0x19 | EmptyList | `-` | 1 | 1 | fall | verified | core | EmptyList: pops a size n, pushes a list of n nulls (`var/L[n]`). |
| 0x1a | NewList | `u` | op0 | 1 | fall | verified | core | NewList: pops n values, pushes a new list of them in push order. |
| 0x1b | View | `-` | 2 | 1 | fall | verified | host | View: stack [dist, center] (null defaults); pushes the viewable list. |
| 0x1c | OView | `-` | 2 | 1 | fall | verified | host | OView: stack [dist, center]; pushes the list of atoms in view excluding the center. |
| 0x1f | Block | `-` | 2 | 1 | fall | verified | host | Block: stack [corner1, corner2]; pushes the turf rectangle list. |
| 0x21 | Prob | `-` | 1 | 1 | fall | verified | core | Prob: pops chance; pushes 1 with that percent probability else 0 (random source is the host's). |
| 0x22 | Rand | `-` | 1 | 1 | fall | verified | core | Rand: pops n. null (rand()) pushes a float in [0,1); otherwise an integer in [0,n]. |
| 0x23 | RandRange | `-` | 2 | 1 | fall | verified | core | RandRange: stack [lo, hi]; pushes an integer in [lo,hi]. |
| 0x24 | Sleep | `-` | 1 | 0 | yield | verified | core | Sleep: pops delay in ticks; yield point (0 = yield for one scheduler turn). |
| 0x25 | Spawn | `u` | 1 | 0 | spawn | verified | core | Spawn: pops delay; the code from the next instruction up to operand0 runs later in a new fiber (same frame variables), the current fiber continues at operand0. |
| 0x27 | BrowseRsc | `-` | 3 | 0 | fall | inferred | host | BrowseRsc: stack [target, file, name]; send a file to a client cache. |
| 0x28 | IsIcon | `-` | 1 | 1 | fall | verified | core | IsIcon: pops v; pushes isicon(v). |
| 0x29 | Call | `vu` | op1 (0xffff: 1) | 1 | call | verified | core | Call: operand0 = receiver+proc variable chain, operand1 = arg count (0xffff = one arglist value on the stack). Pops args, pushes the result. |
| 0x2a | CallStatement | `vu` | op1 (0xffff: 1) | 1 | call | inferred | core | CallStatement: emitted for a call used as a statement, always followed by Pop; stack shape equals Call. The difference from Call (if any) is not visible in stack terms. |
| 0x2b | CallPath | `u` | op0+1 | 1 | call | verified | core | CallPath: stack [procpath, args...]; calls a global proc named by a path value (call(/proc/x)(...)). |
| 0x2c | CallParent | `-` | 0 | 1 | call | verified | core | CallParent: `..()` with no arguments: calls the parent proc passing the current frame's arguments; pushes the result. |
| 0x2d | CallParentArgs | `u` | op0 | 1 | call | verified | core | CallParentArgs: `..(a,b)`: pops n args, calls the parent proc, pushes the result. |
| 0x2e | CallSelf | `-` | 0 | 1 | call | inferred | core | CallSelf: `.()` with the current arguments; pushes the result. |
| 0x2f | CallSelfArgs | `u` | op0 | 1 | call | verified | core | CallSelfArgs: `.(args)`: pops n args, recursive call of the current proc. |
| 0x30 | CallGlob | `uu` | op0 | 1 | call | verified | core | CallGlob: operand0 = arg count, operand1 = global proc; pops args, pushes the result. |
| 0x31 | LogE | `-` | 1 | 1 | fall | verified | core | LogE: log(x), the natural logarithm. |
| 0x32 | Log | `-` | 2 | 1 | fall | verified | core | Log: stack [base, x]; log(base, x). |
| 0x33 | GetVar | `v` | 0 | 1 | fall | verified | core | GetVar: pushes the value of the variable operand. |
| 0x34 | SetVar | `v` | 1 | 0 | fall | verified | core | SetVar: pops a value into the variable operand. |
| 0x35 | SetVarExpr | `v` | 1 | 1 | fall | verified | core | SetVarExpr: stores the top of stack into the variable operand and leaves it on the stack. |
| 0x36 | GetFlag | `-` | 0 | 1 | fall | verified | core | GetFlag: pushes the test flag as 1 or 0. |
| 0x37 | Teq | `-` | 1 | 0 | fall | verified | core | Teq: pops the right operand, KEEPS the left on the stack, sets the flag to left == right. A value consumer emits Pop; GetFlag; a condition Pop; Jz. |
| 0x38 | Tne | `-` | 2 | 1 | fall | verified | core | Tne: pops [a, b]; pushes a != b as 1/0. |
| 0x39 | Tl | `-` | 2 | 1 | fall | verified | core | Tl: pushes a < b as 1/0 (strings compare lexically, null as 0). |
| 0x3a | Tg | `-` | 2 | 1 | fall | verified | core | Tg: pushes a > b. |
| 0x3b | Tle | `-` | 2 | 1 | fall | verified | core | Tle: pushes a <= b. |
| 0x3c | Tge | `-` | 2 | 1 | fall | verified | core | Tge: pushes a >= b. |
| 0x3d | UnaryNeg | `-` | 1 | 1 | fall | verified | core | UnaryNeg: pushes -v. |
| 0x3e | Add | `-` | 2 | 1 | fall | verified | core | Add: numbers add, text concatenates, list + value/list builds a new list. |
| 0x3f | Sub | `-` | 2 | 1 | fall | verified | core | Sub: a - b (list - value removes copies). |
| 0x40 | Mul | `-` | 2 | 1 | fall | verified | core | Mul: a * b. |
| 0x41 | Div | `-` | 2 | 1 | fall | verified | core | Div: a / b (division by zero is a runtime error). |
| 0x42 | Mod | `-` | 2 | 1 | fall | verified | core | Mod: a % b (integer modulo; truncates both operands). |
| 0x43 | Round | `-` | 1 | 1 | fall | verified | core | Round: round(x) and floor(x) both compile to this (DreamMaker output for round(a) and floor(a) is identical), so it is floor. |
| 0x44 | RoundN | `-` | 2 | 1 | fall | verified | core | RoundN: stack [x, n]; round(x, n): nearest multiple of n. |
| 0x45 | AugAdd | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `+=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x46 | AugSub | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `-=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x47 | AugMul | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `*=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x48 | AugDiv | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `/=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x49 | AugMod | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `%=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x4a | AugBand | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `&=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x4b | AugBor | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `\|=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x4c | AugXor | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `^=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x4d | AugLShift | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `<<=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x4e | AugRShift | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `>>=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x50 | PushInt | `u` | 0 | 1 | fall | verified | core | PushInt: pushes operand0 as an UNSIGNED 16-bit integer. |
| 0x51 | Pop | `-` | 1 | 0 | fall | verified | core | Pop: discards the top of stack (flag untouched). |
| 0x52 | IterLoad | `uu` | see note | 0 | iterator | verified | core | IterLoad: pops the thing to iterate (list, world, typesof() list, ...) and pushes an iterator frame on the iterator stack. operand0 = kind (5 plain, 20 key/value pairs; 6 block(A, B), 7 view, 8 oview, 13 range, 14 orange, 15 viewers, 16 oviewers, 17 hearers, 18 ohearers pop their two arguments; 19 block(x1, y1, z1, x2, y2, z2) pops six), operand1 = filter mask. |
| 0x53 | IterNext | `-` | 0 | 1 | iterator | verified | core | IterNext: pushes the next element (null at the end) and sets the flag to whether one existed; at the end it pops the iterator frame. |
| 0x54 | IterPush | `-` | 0 | 0 | iterator | inferred | core | IterPush: saves the current iterator frame for a nested loop. |
| 0x55 | IterPop | `-` | 0 | 0 | iterator | inferred | core | IterPop: restores the iterator frame saved by IterPush. |
| 0x56 | Num2TextSigFigs | `-` | 2 | 1 | fall | verified | core | Num2TextSigFigs: stack [n, figures]; num2text(n, figures). |
| 0x57 | Roll | `-` | 2 | 1 | fall | verified | core | Roll: stack [n, sides]; roll(n, sides) = sum of n dice. |
| 0x59 | Range | `u` | 2 | 1 | fall | verified | host | Range: stack [dist, center]; range(dist, center) list. operand0 is the constant 0xae. |
| 0x5a | LocatePos | `-` | 3 | 1 | fall | verified | host | LocatePos: stack [x, y, z]; locate(x,y,z) turf. |
| 0x5b | LocateRef | `-` | 1 | 1 | fall | verified | host | LocateRef: pops a tag/ref/type; locate(v). |
| 0x5c | Flick | `-` | 2 | 0 | fall | verified | host | Flick: stack [state, atom]; flick(). |
| 0x5d | Shutdown | `-` | 0 | 0 | fall | verified | host | Shutdown: shutdown() (zero arguments). |
| 0x5e | Startup | `u` | op0 | 0 | fall | unused | host | Startup: not emitted by dmbc. |
| 0x5f | RollStr | `-` | 1 | 1 | fall | verified | core | RollStr: pops a "NdM" text; pushes the roll. |
| 0x60 | PushVal | `V` | 0 | 1 | fall | verified | core | PushVal: pushes the constant value operand (null, number from IEEE f32 bits, string, resource, type path, proc path). |
| 0x61 | NewImage | `-` | 2 | 1 | fall | inferred | host | NewImage: image(icon, loc) two-argument form, as the game uses it; other arities use NewImageArgs. |
| 0x62 | PreInc | `v` | 0 | 1 | fall | verified | core | PreInc: ++v on the variable operand; pushes the new value. |
| 0x63 | PostInc | `v` | 0 | 1 | fall | verified | core | PostInc: v++; pushes the old value. |
| 0x64 | PreDec | `v` | 0 | 1 | fall | verified | core | PreDec: --v; pushes the new value. |
| 0x65 | PostDec | `v` | 0 | 1 | fall | verified | core | PostDec: v--; pushes the old value. |
| 0x66 | Inc | `v` | 0 | 0 | fall | verified | core | Inc: v++ as a statement; pushes nothing. |
| 0x67 | Dec | `v` | 0 | 0 | fall | verified | core | Dec: v-- as a statement; pushes nothing. |
| 0x68 | Abs | `-` | 1 | 1 | fall | verified | core | Abs. |
| 0x69 | Sqrt | `-` | 1 | 1 | fall | verified | core | Sqrt (negative argument is a runtime error). |
| 0x6a | Pow | `-` | 2 | 1 | fall | verified | core | Pow: stack [a, b]; a ** b. |
| 0x6b | Turn | `-` | 2 | 1 | fall | verified | host | Turn: stack [dir_or_icon, angle]; turn(). |
| 0x6c | AddText | `u` | op0 | 1 | fall | verified | core | AddText: pops n texts, pushes their concatenation. |
| 0x6d | Length | `-` | 1 | 1 | fall | verified | core | Length: length(v): text length, list length. |
| 0x6e | CopyText | `-` | 3 | 1 | fall | verified | core | CopyText: stack [text, start, end]; copytext (1-based, end exclusive, negative from end). |
| 0x6f | FindText | `-` | 4 | 1 | fall | verified | core | FindText: stack [haystack, needle, start, end]; findtext (case-insensitive), 0 if absent. |
| 0x70 | FindTextEx | `-` | 4 | 1 | fall | verified | core | FindTextEx: as FindText, case-sensitive. |
| 0x71 | CmpText | `-` | see note | 0 | fall | inferred | core | CmpText: like Teq for text: keeps the left operand, flag = equality (variadic text comparison). |
| 0x72 | SortText | `u` | op0 | 1 | fall | verified | core | SortText: pops n; sorttext(a, b, ...) = -1/0/1 comparison (case-insensitive). |
| 0x73 | SortTextEx | `u` | op0 | 1 | fall | verified | core | SortTextEx: sorttextEx, case-sensitive. |
| 0x74 | UpperText | `-` | 1 | 1 | fall | verified | core | UpperText. |
| 0x75 | LowerText | `-` | 1 | 1 | fall | verified | core | LowerText. |
| 0x76 | Text2Num | `-` | 1 | 1 | fall | verified | core | Text2Num: text2num(text); null if not a number. |
| 0x77 | Num2Text | `-` | 1 | 1 | fall | verified | core | Num2Text: num2text(n) with six significant digits. |
| 0x78 | Switch | `S` | 1 | 0 | switch | verified | core | Switch: pops the subject, jumps to the case target whose constant equals it, else the default. |
| 0x79 | PickSwitch | `P` | 0 | 0 | switch | verified | core | PickSwitch: draws a random 16-bit number and jumps to the first case whose cumulative threshold exceeds it, else the default (lazy pick with constant weights). |
| 0x7a | SwitchRange | `R` | 1 | 0 | switch | verified | core | SwitchRange: pops the subject; numeric ranges first, then exact constants, else default. |
| 0x7b | ListGet | `-` | 2 | 1 | fall | verified | core | ListGet: stack [list, index]; pushes list[index] (1-based; assoc lists look up keys). |
| 0x7c | ListSet | `-` | 3 | 0 | fall | verified | core | ListSet: stack [value, list, index]; list[index] = value. |
| 0x7d | IsType | `-` | 2 | 1 | fall | verified | core | IsType: stack [value, type]; istype(value, type) as 1/0. |
| 0x7e | Band | `-` | 2 | 1 | fall | verified | core | Band: a & b on 24-bit integers. |
| 0x7f | Bor | `-` | 2 | 1 | fall | verified | core | Bor. |
| 0x80 | Bxor | `-` | 2 | 1 | fall | verified | core | Bxor. |
| 0x81 | Bnot | `-` | 1 | 1 | fall | verified | core | Bnot: ~a on 24 bits. |
| 0x82 | LShift | `-` | 2 | 1 | fall | verified | core | LShift. |
| 0x83 | RShift | `-` | 2 | 1 | fall | verified | core | RShift. |
| 0x84 | DbgFile | `u` | 0 | 0 | fall | verified | core | DbgFile: debug source file marker (no effect). |
| 0x85 | DbgLine | `u` | 0 | 0 | fall | verified | core | DbgLine: debug source line marker (no effect). |
| 0x86 | Step | `-` | 2 | 0 | fall | verified | host | Step: stack [mover, dir]; flag = success. |
| 0x87 | StepTo | `-` | 3 | 0 | fall | verified | host | StepTo: stack [mover, target, min]; flag = success. |
| 0x88 | StepAway | `-` | 3 | 0 | fall | verified | host | StepAway: stack [mover, target, max]; flag = success. |
| 0x89 | StepTowards | `-` | 2 | 0 | fall | verified | host | StepTowards: stack [mover, target]; flag = success. |
| 0x8a | StepRand | `-` | 1 | 0 | fall | verified | host | StepRand: stack [mover]; flag = success. |
| 0x8b | Walk | `-` | 3 | 0 | fall | verified | host | Walk: stack [mover, dir, lag]; no result. |
| 0x8c | WalkTo | `-` | 4 | 0 | fall | verified | host | WalkTo: stack [mover, target, min, lag]. |
| 0x8d | WalkAway | `-` | 4 | 0 | fall | verified | host | WalkAway: stack [mover, target, max, lag]. |
| 0x8e | WalkTowards | `-` | 3 | 0 | fall | verified | host | WalkTowards: stack [mover, target, lag]. |
| 0x8f | WalkRand | `-` | 2 | 0 | fall | verified | host | WalkRand: stack [mover, lag]. |
| 0x90 | GetStep | `-` | 2 | 1 | fall | verified | host | GetStep: stack [ref, dir]. |
| 0x91 | GetStepTo | `-` | 3 | 1 | fall | verified | host | GetStepTo: stack [ref, target, min]. |
| 0x92 | GetStepAway | `-` | 3 | 1 | fall | verified | host | GetStepAway: stack [ref, target, max]. |
| 0x93 | GetStepTowards | `-` | 2 | 1 | fall | verified | host | GetStepTowards: stack [ref, target]. |
| 0x94 | GetStepRand | `-` | 1 | 1 | fall | verified | host | GetStepRand: stack [ref]. |
| 0x95 | GetDist | `-` | 2 | 1 | fall | verified | host | GetDist: stack [a, b]. |
| 0x96 | GetDir | `-` | 2 | 1 | fall | verified | host | GetDir: stack [a, b]. |
| 0x97 | LocateType | `-` | 2 | 1 | fall | verified | host | LocateType: stack [type_or_tag, container]; `locate(x) in container`. |
| 0x98 | Shell | `-` | 1 | 1 | fall | verified | host | Shell: shell(cmd). |
| 0x99 | Text2File | `-` | 2 | 1 | fall | verified | host | Text2File: stack [text, file]. |
| 0x9a | File2Text | `-` | 1 | 1 | fall | verified | host | File2Text. |
| 0x9b | FCopy | `-` | 2 | 1 | fall | verified | host | FCopy: stack [src, dst]. |
| 0x9e | IsNull | `-` | 1 | 1 | fall | verified | core | IsNull: pushes isnull(v). |
| 0x9f | IsNum | `-` | 1 | 1 | fall | verified | core | IsNum. |
| 0xa0 | IsText | `-` | 1 | 1 | fall | verified | core | IsText. |
| 0xa1 | StatPanel | `-` | see note | 0 | fall | inferred | host | StatPanel: statpanel(name, ...) arity not exercised by fixtures. |
| 0xa2 | StatPanelCheck | `-` | see note | 0 | fall | inferred | host | StatPanelCheck: statpanel check; arity not exercised. |
| 0xa5 | Min | `u` | op0 | 1 | fall | verified | core | Min: pops n values; pushes the smallest. |
| 0xa6 | Max | `u` | op0 | 1 | fall | verified | core | Max. |
| 0xa7 | TypesOf | `u` | op0 | 1 | fall | verified | host | TypesOf: pops n types; pushes the list of all types that are subtypes of any. |
| 0xa8 | CKey | `-` | 1 | 1 | fall | verified | core | CKey: ckey(text): lowercase, alphanumerics only. |
| 0xa9 | IsIn | `u` | see note | 0 | fall | verified | core | IsIn: operand0 = mode: 5 pops [list, item], 11 pops [lo, hi, item]; sets the flag only (GetFlag pushes it). |
| 0xaa | Browse | `-` | 2 | 0 | fall | verified | host | Browse: stack [target, html]; `target << browse(html)`. |
| 0xab | BrowseOpt | `-` | 3 | 0 | fall | inferred | host | BrowseOpt: stack [target, html, options]. |
| 0xac | FList | `-` | 1 | 1 | fall | verified | host | FList: flist(path). |
| 0xad | ORange | `u` | 2 | 1 | fall | inferred | host | ORange: stack [dist, center]; orange(). |
| 0xaf | Read | `-` | 1 | 1 | fall | inferred | host | Read: pops a savefile node (from Index) and pushes the value read (`S[key] >> v`). |
| 0xb0 | Index | `-` | 2 | 1 | fall | inferred | host | Index: stack [savefile, key]; pushes a savefile node that Read or Output then uses. |
| 0xb1 | PickProb | `Q` | see note | 0 | switch | verified | core | PickProb: pops one weight per jump target (operand: the targets), jumps to a weighted random one; `pick(a;x, b;y)` with non-constant weights. |
| 0xb2 | JmpOr | `u` | 0 | 0 | cond (stack) | verified | core | JmpOr: if the top of stack is truthy jump to operand0 keeping it; else pop it and fall through (short-circuit \|\|). |
| 0xb3 | JmpAnd | `u` | 0 | 0 | cond (stack) | verified | core | JmpAnd: if the top of stack is falsy jump to operand0 keeping it; else pop it and fall through (short-circuit &&). |
| 0xb4 | FDel | `-` | 1 | 1 | fall | verified | host | FDel. |
| 0xb5 | CallName | `u` | op0+2 | 1 | call | verified | core | CallName: stack [object, name, args...]; operand0 = arg count; call(obj, name)(...). |
| 0xb6 | ShutdownArgs | `-` | see note | 0 | fall | unused | host | ShutdownArgs: not emitted by dmbc. |
| 0xb7 | List2Params | `-` | 1 | 1 | fall | verified | core | List2Params. |
| 0xb8 | Params2List | `-` | 1 | 1 | fall | verified | core | Params2List. |
| 0xb9 | CKeyEx | `-` | 1 | 1 | fall | verified | core | CKeyEx. |
| 0xba | PromptCheck | `-` | 1 | 1 | fall | inferred | host | PromptCheck: follows Input; pops the raw answer, pushes it (null on cancel); also sets the flag. |
| 0xbb | Rgb | `-` | 3 | 1 | fall | verified | core | Rgb: stack [r, g, b]. |
| 0xbc | HasCall | `-` | 2 | 1 | fall | verified | core | HasCall: stack [object, name]. |
| 0xbe | HtmlEncode | `-` | 1 | 1 | fall | verified | core | HtmlEncode. |
| 0xbf | HtmlDecode | `-` | 1 | 1 | fall | verified | core | HtmlDecode. |
| 0xc0 | Time2Text | `-` | 2 | 1 | fall | verified | host | Time2Text: stack [time, format]; formats with the host clock and timezone. |
| 0xc1 | Input | `uuu` | 4 | 1 | fall | verified | host | Input: stack [prompt, title, default, list_or_null]; operands (type mask, ...). Pushes the raw answer; PromptCheck follows. |
| 0xc2 | Sin | `-` | 1 | 1 | fall | unused | core | Sin (older id): dmbc emits 0x182. |
| 0xc3 | Cos | `-` | 1 | 1 | fall | unused | core | Cos (older id): dmbc emits 0x183. |
| 0xc4 | ArcSin | `-` | 1 | 1 | fall | verified | core | ArcSin (degrees). |
| 0xc5 | ArcCos | `-` | 1 | 1 | fall | verified | core | ArcCos (degrees). |
| 0xc6 | InputColor | `uuu` | 4 | 1 | fall | inferred | host | InputColor: color picker input. |
| 0xc7 | Crash | `-` | 1 | 0 | throw | verified | core | Crash: pops the message and raises a runtime error (CRASH()). |
| 0xc8 | NewAssocList | `u` | 2*op0 | 1 | fall | verified | core | NewAssocList: pops n (key, value) pairs; pushes an associative list (also the named-argument package). |
| 0xc9 | CallParentArgList | `-` | 1 | 1 | call | verified | core | CallParentArgList: pops an arglist; calls the parent proc with it. |
| 0xca | CallSelfArgList | `-` | 1 | 1 | call | inferred | core | CallSelfArgList: pops an arglist; recursive call. |
| 0xcb | CallPathArgList | `-` | 2 | 1 | call | inferred | core | CallPathArgList: stack [procpath, arglist]. |
| 0xcc | CallNameArgList | `-` | 3 | 1 | call | inferred | core | CallNameArgList: stack [object, name, arglist]. |
| 0xcd | CallGlobalArgList | `u` | 1 | 1 | call | verified | core | CallGlobalArgList: operand0 = global proc; pops an arglist. |
| 0xcf | NewArgList | `-` | 2 | 1 | fall | verified | host | NewArgList: stack [type, arglist]; new with an arglist. |
| 0xd0 | MinList | `-` | 1 | 1 | fall | verified | core | MinList: min(list). |
| 0xd1 | MaxList | `-` | 1 | 1 | fall | verified | core | MaxList: max(list). |
| 0xd2 | Pick | `-` | 1 | 1 | fall | verified | core | Pick: pops a list; pushes a random element. |
| 0xd3 | NewImageArgList | `-` | 1 | 1 | fall | verified | host | NewImageArgList: image(a, b, name = c): pops one assoc list of the arguments (dmbc: named_arguments, then 0xd3). |
| 0xd4 | NewImageArgs | `u` | op0 | 1 | fall | inferred | host | NewImageArgs: image(a, b, ...) pops n. |
| 0xd7 | FCopyRsc | `-` | 1 | 1 | fall | verified | host | FCopyRsc. |
| 0xd9 | ShellAllowed | `-` | see note | 0 | fall | unused | host | ShellAllowed: not emitted. |
| 0xda | RandSeed | `-` | 1 | 0 | fall | verified | core | RandSeed. |
| 0xdb | Text2Ascii | `-` | 2 | 1 | fall | verified | core | Text2Ascii: stack [text, pos]. |
| 0xdc | Ascii2Text | `-` | 1 | 1 | fall | verified | core | Ascii2Text. |
| 0xdd | IconStates | `-` | 1 | 1 | fall | verified | host | IconStates. |
| 0xde | IconNew | `u` | op0 | 1 | fall | verified | host | IconNew: icon() constructor; pops n (engine library code). |
| 0xdf | TurnOrFlipIcon | `uv` | 1 | 0 | fall | inferred | host | TurnOrFlipIcon: operand0 mode, operand1 icon var; pops the argument. |
| 0xe1 | IconIntensity | `v` | 3 | 0 | fall | inferred | host | IconIntensity: pops 3, mutates the icon variable operand. |
| 0xe2 | IconSwapColor | `v` | 2 | 0 | fall | inferred | host | IconSwapColor. |
| 0xe3 | ShiftIcon | `v` | 3 | 0 | fall | inferred | host | ShiftIcon. |
| 0xe4 | IsFile | `-` | 1 | 1 | fall | verified | core | IsFile. |
| 0xe5 | Viewers | `-` | 2 | 1 | fall | verified | host | Viewers: stack [dist, center]. |
| 0xe6 | OViewers | `-` | 2 | 1 | fall | verified | host | OViewers. |
| 0xe7 | Hearers | `-` | 2 | 1 | fall | verified | host | Hearers. |
| 0xe8 | OHearers | `-` | 2 | 1 | fall | verified | host | OHearers. |
| 0xe9 | DbNewConnection | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xea | DbNewQuery | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xeb | DbConnect | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xec | DbExecute | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xed | DbNextRow | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xee | DbErrorMsg | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xef | DbClose | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf0 | DbIsConnected | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf1 | DbRowsAffected | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf2 | DbRowCount | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf3 | DbQuote | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf4 | DbColumns | `-` | see note | see note | fall | unused | host | Database (older per-op ids): dmbc emits the combined Database 0x12b instead. |
| 0xf5 | IsPath | `-` | 1 | 1 | fall | verified | core | IsPath. |
| 0xf6 | IsSubPath | `-` | 2 | 1 | fall | inferred | core | IsSubPath: ispath(a, b). |
| 0xf7 | FExists | `-` | 1 | 1 | fall | verified | host | FExists. |
| 0xf8 | JmpLoop | `u` | 0 | 0 | jump | verified | core | JmpLoop: Jmp that also charges the loop budget. |
| 0xf9 | JnzLoop | `u` | 0 | 0 | cond (flag) | verified | core | JnzLoop: Jnz that also charges the loop budget. |
| 0xfa | JzLoop | `u` | 0 | 0 | cond (flag) | verified | core | JzLoop: Jz that also charges the loop budget. |
| 0xfb | PopN | `u` | op0 | 0 | fall | verified | core | PopN: pops n values. |
| 0xfc | Check2Numbers | `-` | 0 | 0 | fall | verified | core | Check2Numbers: peeks the top two values; runtime error unless both numbers (precedes ForRange). |
| 0xfd | ForRange | `uv` | 0 | 0 | iterator | verified | core | ForRange: stack [cur, end]; if cur <= end set the variable operand to cur, cur += 1 and fall through; else jump to operand0 (loop exit). Stack unchanged until PopN 2. |
| 0xfe | Check3Numbers | `-` | 0 | 0 | fall | verified | core | Check3Numbers: as Check2Numbers for three values. |
| 0xff | ForRangeStep | `uv` | 0 | 0 | iterator | verified | core | ForRangeStep: stack [cur, end, step]; like ForRange with the step (negative steps count down). |
| 0x100 | DmsNewKernel | `-` | see note | see note | fall | unused | host | DmsNewKernel: not emitted. |
| 0x101 | DmsParse | `-` | see note | see note | fall | unused | host | DmsParse: not emitted. |
| 0x102 | DmsExportText | `-` | see note | see note | fall | unused | host | DmsExportText: not emitted. |
| 0x103 | Eval | `-` | 1 | 1 | fall | verified | host | Eval: pops text, evaluates it as DM script (host). |
| 0x104 | DmsPrepare | `-` | see note | see note | fall | unused | host | DmsPrepare: not emitted. |
| 0x105 | IconDrawBox | `v` | 5 | 0 | fall | inferred | host | IconDrawBox: library code. |
| 0x106 | IconInsert | `uv` | op0 | 1 | fall | verified | host | IconInsert: /icon/proc/Insert pushes src.icon and its 6 arguments (operand0 = 7), then pops the pushed result; the variable operand is src.icon. |
| 0x107 | UrlEncode | `-` | 2 | 1 | fall | verified | core | UrlEncode: stack [text, format]. |
| 0x108 | UrlDecode | `-` | 1 | 1 | fall | verified | core | UrlDecode. |
| 0x109 | Md5 | `-` | 1 | 1 | fall | verified | core | Md5. |
| 0x10a | Text2Path | `-` | 1 | 1 | fall | verified | host | Text2Path. |
| 0x10b | WinOutput | `-` | 3 | 0 | fall | verified | host | WinOutput: stack [target, text, control]; output to a skin control. |
| 0x10c | WinSet | `-` | 3 | 0 | fall | verified | host | WinSet. |
| 0x10d | WinGet | `-` | 3 | 1 | fall | verified | host | WinGet. |
| 0x10e | WinClone | `-` | 3 | 0 | fall | verified | host | WinClone. |
| 0x10f | WinShow | `-` | 3 | 0 | fall | verified | host | WinShow. |
| 0x110 | IconMapColors | `uv` | op0+1 | 1 | fall | inferred | host | IconMapColors: stack [icon, args...]; operand0 = arg count, operand1 = the icon variable; a Pop follows in the game, so it pushes one value. |
| 0x111 | IconScale | `v` | 2 | 0 | fall | inferred | host | IconScale. |
| 0x112 | IconCrop | `v` | 4 | 0 | fall | inferred | host | IconCrop. |
| 0x113 | Rgba | `-` | 4 | 1 | fall | inferred | core | Rgba: rgb(r,g,b,a) four-component form. |
| 0x114 | IconStatesMode | `-` | 2 | 1 | fall | verified | host | IconStatesMode. |
| 0x115 | IconGetPixel | `u` | op0 | 1 | fall | verified | host | IconGetPixel: /icon/proc/GetPixel pushes src.icon and its 6 arguments (operand0 = 7); pushes the colour. |
| 0x116 | CallLib | `u` | op0+2 | 1 | fall | inferred | host | CallLib: stack [library, function, args...]; operand0 = arg count. Shape read from game code (rust-g calls), not run against BYOND. |
| 0x117 | CallLibArgList | `-` | 3 | 1 | fall | inferred | host | CallLibArgList: stack [library, function, arglist]. |
| 0x118 | WinExists | `-` | 2 | 1 | fall | verified | host | WinExists. |
| 0x119 | IconBlend | `v` | 4 | 0 | fall | inferred | host | IconBlend. |
| 0x11a | IconSize | `-` | 2 | 1 | fall | verified | host | IconSize: stack [icon, which] (1 width, 2 height). |
| 0x11b | Bounds | `u` | op0 | 1 | fall | verified | host | Bounds: pops n; bounds(). |
| 0x11c | OBounds | `u` | op0 | 1 | fall | verified | host | OBounds. |
| 0x11d | BoundsDist | `-` | 2 | 1 | fall | verified | host | BoundsDist. |
| 0x11e | StepSpeed | `-` | 3 | 0 | fall | verified | host | StepSpeed: flag = success. |
| 0x11f | StepToSpeed | `-` | 4 | 0 | fall | verified | host | StepToSpeed. |
| 0x120 | StepAwaySpeed | `-` | 4 | 0 | fall | verified | host | StepAwaySpeed. |
| 0x121 | StepTowardsSpeed | `-` | 3 | 0 | fall | verified | host | StepTowardsSpeed. |
| 0x122 | StepRandSpeed | `-` | 2 | 0 | fall | verified | host | StepRandSpeed. |
| 0x123 | WalkSpeed | `-` | 4 | 0 | fall | verified | host | WalkSpeed. |
| 0x124 | WalkToSpeed | `-` | 5 | 0 | fall | verified | host | WalkToSpeed. |
| 0x125 | WalkAwaySpeed | `-` | 5 | 0 | fall | verified | host | WalkAwaySpeed. |
| 0x126 | WalkTowardsSpeed | `-` | 4 | 0 | fall | verified | host | WalkTowardsSpeed. |
| 0x127 | WalkRandSpeed | `-` | 3 | 0 | fall | verified | host | WalkRandSpeed. |
| 0x128 | Animate | `-` | 1 | 1 | fall | verified | host | Animate: pops one assoc argument package; pushes null (the compiler pops it after a statement call). |
| 0x129 | NullAnimate | `-` | 1 | 1 | fall | verified | host | NullAnimate: animate(target); pushes null. |
| 0x12a | MatrixNew | `u` | op0 | 1 | fall | verified | host | MatrixNew: pops n; matrix() is a host object. |
| 0x12b | Database | `u` | op0 | 1 | fall | verified | host | Database: engine-library multiplexer: stack [src, mode, args...], operand0 = count; pushes the result. |
| 0x12c | Try | `u` | 0 | 0 | try | verified | core | Try: opens a handler whose catch code starts at operand0; pushes a try frame (stack depth saved). |
| 0x12d | Throw | `-` | 1 | 0 | throw | verified | core | Throw: pops a value and unwinds to the nearest try frame, pushing the value for the handler's SetVar. |
| 0x12e | Catch | `u` | 0 | 0 | try | verified | core | Catch: marks the end of the protected body: pops the try frame and jumps to operand0 (past the handler). |
| 0x12f | TryJmp | `u` | 0 | 0 | try | inferred | core | TryJmp: jump (goto/continue) that stays inside a protected range. |
| 0x130 | ReplaceText | `-` | 5 | 1 | fall | verified | core | ReplaceText: stack [text, needle, replacement, start, end]. |
| 0x131 | ReplaceTextEx | `-` | 5 | 1 | fall | verified | core | ReplaceTextEx. |
| 0x132 | FindLastText | `-` | 4 | 1 | fall | verified | core | FindLastText. |
| 0x133 | FindLastTextEx | `-` | 4 | 1 | fall | verified | core | FindLastTextEx. |
| 0x134 | SpanText | `-` | 3 | 1 | fall | verified | core | SpanText. |
| 0x135 | NonSpanText | `-` | 3 | 1 | fall | verified | core | NonSpanText. |
| 0x136 | SplitText | `-` | 5 | 1 | fall | verified | core | SplitText: stack [text, delim, start, end, include_delims]. |
| 0x137 | JoinText | `-` | 4 | 1 | fall | verified | core | JoinText: stack [list, glue, start, end]. |
| 0x138 | JsonEncode | `-` | 1 | 1 | fall | verified | core | JsonEncode. |
| 0x139 | JsonDecode | `-` | 1 | 1 | fall | verified | core | JsonDecode. |
| 0x13a | RegexNew | `u` | op0 | 1 | fall | inferred | core | RegexNew: regex(pattern, flags) pops n. |
| 0x13b | FilterNewArgList | `-` | 1 | 1 | fall | inferred | host | FilterNewArgList: filter(arglist). |
| 0x13c | PushTop | `-` | 0 | 1 | fall | verified | core | PushTop: duplicates the top of stack. |
| 0x13d | SetCacheJmpIfNull | `u` | 1 | see note | fall | verified | core | SetCacheJmpIfNull: pops v into the Cache register; if v is null jump to operand0 leaving null on the stack (safe-access `?.`). |
| 0x13e | SetCachePopJmpIfNull | `u` | 1 | see note | fall | inferred | core | SetCachePopJmpIfNull: as SetCacheJmpIfNull but the null is not left on the stack on the jump edge (assumed). |
| 0x13f | PushEval | `-` | 0 | 1 | fall | verified | core | PushEval: pushes the value left by the previous Aug instruction (the expression value of `x += y`). |
| 0x140 | TestEquiv | `-` | 2 | 1 | fall | verified | core | TestEquiv: a ~= b (case-insensitive text equivalence, list element-wise). |
| 0x141 | TestNotEquiv | `-` | 2 | 1 | fall | verified | core | TestNotEquiv: a ~! b. |
| 0x142 | PushCache | `-` | 0 | 0 | fall | verified | core | PushCache: saves the Cache register on the cache save stack. |
| 0x143 | PopCache | `-` | 0 | 0 | fall | verified | core | PopCache: restores the Cache register. |
| 0x144 | Tan | `-` | 1 | 1 | fall | unused | core | Tan (older id): dmbc emits 0x184. |
| 0x145 | ArcTan | `-` | 1 | 1 | fall | verified | core | ArcTan (degrees). |
| 0x146 | ArcTan2 | `-` | 2 | 1 | fall | inferred | core | ArcTan2: arctan(y, x) two-argument form (degrees). |
| 0x147 | IsList | `-` | 1 | 1 | fall | verified | core | IsList. |
| 0x148 | Ref | `-` | 1 | 1 | fall | verified | host | Ref: ref(v): "[0x..]" reference text. |
| 0x149 | IsMovable | `-` | 1 | 0 | fall | verified | host | IsMovable: flag = ismovable(v). |
| 0x14a | Clamp | `-` | 3 | 1 | fall | inferred | core | Clamp: stack [v, lo, hi]. |
| 0x14b | Sha1 | `-` | 1 | 1 | fall | verified | core | Sha1. |
| 0x14c | Text2AsciiChar | `-` | 2 | 1 | fall | verified | core | Text2AsciiChar. |
| 0x14d | LengthChar | `-` | 1 | 1 | fall | verified | core | LengthChar. |
| 0x14e | CopyTextChar | `-` | 3 | 1 | fall | verified | core | CopyTextChar. |
| 0x14f | FindTextChar | `-` | 4 | 1 | fall | verified | core | FindTextChar. |
| 0x150 | FindTextExChar | `-` | 4 | 1 | fall | verified | core | FindTextExChar. |
| 0x151 | ReplaceTextChar | `-` | 5 | 1 | fall | verified | core | ReplaceTextChar. |
| 0x152 | ReplaceTextExChar | `-` | 5 | 1 | fall | verified | core | ReplaceTextExChar. |
| 0x153 | FindLastTextChar | `-` | 4 | 1 | fall | verified | core | FindLastTextChar. |
| 0x154 | FindLastTextExChar | `-` | 4 | 1 | fall | verified | core | FindLastTextExChar. |
| 0x155 | SpanTextChar | `-` | 3 | 1 | fall | verified | core | SpanTextChar. |
| 0x156 | NonSpanTextChar | `-` | 3 | 1 | fall | verified | core | NonSpanTextChar. |
| 0x157 | SplitTextChar | `-` | 5 | 1 | fall | verified | core | SplitTextChar. |
| 0x158 | Text2NumRadix | `-` | 2 | 1 | fall | inferred | core | Text2NumRadix: stack [text, radix]. |
| 0x159 | Num2TextRadix | `-` | 3 | 1 | fall | inferred | core | Num2TextRadix: stack [n, figures, radix]. |
| 0x15a | AssignInto | `v` | see note | 0 | fall | inferred | core | AssignInto: indexed assignment through the Cache/CacheKey registers; not exercised. |
| 0x15b | PushCacheKey | `-` | 0 | 0 | fall | verified | core | PushCacheKey: saves the CacheKey register. |
| 0x15c | PopCacheKey | `-` | 0 | 0 | fall | verified | core | PopCacheKey: restores it. |
| 0x15d | Time2TextTZ | `u` | 3 | 1 | fall | inferred | host | Time2TextTZ: stack [time, format, timezone]; needs the host clock and zone data. |
| 0x15e | GeneratorInitialize | `v` | 4 | 1 | fall | inferred | host | GeneratorInitialize: four values; the result is stored into the generator by the next SetVar. |
| 0x15f | SpliceText | `-` | 4 | 1 | fall | verified | core | SpliceText. |
| 0x160 | SpliceTextChar | `-` | 4 | 1 | fall | verified | core | SpliceTextChar. |
| 0x161 | RgbEx | `-` | 5 | 1 | fall | inferred | core | RgbEx: stack [a, b, c, alpha, space]; rgb(a, b, c, alpha, space) with space 0 RGB, 1 HSV, 2 HSL. |
| 0x162 | Rgb2Num | `-` | 2 | 1 | fall | verified | core | Rgb2Num: stack [color, space]. |
| 0x163 | GradientList | `-` | see note | 1 | fall | unused | host | GradientList: not emitted. |
| 0x164 | Gradient | `-` | see note | 1 | fall | inferred | host | Gradient: gradient(list/values, index). |
| 0x165 | LoadResource | `u` | see note | 1 | fall | inferred | host | LoadResource: load a resource by operand. |
| 0x166 | IsPointer | `-` | 1 | 1 | fall | verified | core | IsPointer. |
| 0x167 | JsonEncodeFlags | `u` | 2 | 1 | fall | inferred | core | JsonEncodeFlags: stack [value, flags]; json_encode(value, flags). |
| 0x169 | Ceil | `-` | 1 | 1 | fall | verified | core | Ceil. |
| 0x16a | Trunc | `-` | 1 | 1 | fall | verified | core | Trunc. |
| 0x16b | Fract | `-` | 1 | 1 | fall | verified | core | Fract. |
| 0x16c | IsNan | `-` | 1 | 0 | fall | verified | core | IsNan: flag = isnan(v). |
| 0x16d | IsInf | `-` | 1 | 0 | fall | verified | core | IsInf: flag = isinf(v). |
| 0x16e | TrimText | `-` | 1 | 1 | fall | verified | core | TrimText. |
| 0x16f | FTime | `-` | 2 | 1 | fall | verified | host | FTime: stack [file, mode]. |
| 0x170 | BlockCoordinates | `-` | 6 | 1 | fall | verified | host | BlockCoordinates: block(x1,y1,z1,x2,y2,z2) with defaults. |
| 0x172 | NoiseHash | `u` | op0 | 1 | fall | verified | core | NoiseHash: pops n. |
| 0x173 | Square | `-` | 1 | 1 | fall | verified | core | Square: v*v. |
| 0x175 | GetStepsTo | `-` | 3 | 1 | fall | verified | host | GetStepsTo. |
| 0x176 | Modulo | `-` | 2 | 1 | fall | verified | core | Modulo: a %% b (floored modulo, works on floats). |
| 0x177 | AugModulo | `v` | 1 | 0 | fall | verified | core | Aug: pops the right operand and applies `%%=` to the variable operand in place (list `+=`/`-=` mutate the list); the new value is also kept in the eval register for PushEval. |
| 0x178 | RefCount | `-` | 1 | 1 | fall | verified | host | RefCount. |
| 0x179 | LoadExt | `-` | 2 | 1 | fall | verified | host | LoadExt: stack [library, function]. |
| 0x17a | CallExt | `u` | op0+1 | 1 | call | inferred | host | CallExt: stack [handle, args...]. |
| 0x17b | CallExtArgList | `-` | 2 | 1 | call | inferred | host | CallExtArgList: stack [handle, arglist] (as `call_ext(handle)(args)` compiles in the game). |
| 0x17c | NewAList | `u` | 2*op0 | 1 | fall | verified | core | NewAList: pops n (key, value) pairs; pushes an alist. |
| 0x17e | IterPairValue | `v` | 0 | 0 | iterator | inferred | core | IterPairValue: stores the value of the current key/value pair in the variable operand. |
| 0x17f | NewPixloc | `u` | op0 | 1 | fall | inferred | host | NewPixloc. |
| 0x180 | NewVector | `u` | op0 | 1 | fall | inferred | host | NewVector. |
| 0x181 | BoundPixloc | `-` | 2 | 1 | fall | verified | host | BoundPixloc. |
| 0x182 | Sin | `-` | 1 | 1 | fall | verified | core | Sin (degrees). |
| 0x183 | Cos | `-` | 1 | 1 | fall | verified | core | Cos (degrees). |
| 0x184 | Tan | `-` | 1 | 1 | fall | verified | core | Tan (degrees). |
| 0x185 | AsType | `-` | 2 | 1 | fall | unused | core | AsType: not emitted. |
| 0x186 | Sign | `-` | 1 | 1 | fall | verified | core | Sign. |
| 0x187 | Lerp | `-` | 3 | 1 | fall | verified | core | Lerp: stack [a, b, t]. |
| 0x188 | ValuesSum | `-` | 1 | 1 | fall | verified | core | ValuesSum. |
| 0x189 | ValuesProduct | `-` | 1 | 1 | fall | verified | core | ValuesProduct. |
| 0x18a | ValuesDot | `-` | 2 | 1 | fall | verified | core | ValuesDot. |
| 0x18b | ValuesCutUnder | `-` | 3 | 1 | fall | verified | core | ValuesCutUnder. |
| 0x18c | ValuesCutOver | `-` | 3 | 1 | fall | verified | core | ValuesCutOver. |
| 0x1337 | AuxtoolsDebugBreak | `-` | 0 | 0 | fall | unused | core | AuxtoolsDebugBreak: not emitted. |
| 0x1338 | AuxtoolsDebugBreakNop | `-` | 0 | 0 | fall | unused | core | AuxtoolsDebugBreakNop: not emitted. |
