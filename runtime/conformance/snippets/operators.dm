/datum/opv
    var/n = 0
/datum/opv/New(v)
    n = v
/datum/opv/proc/operator+(datum/opv/o)
    return new /datum/opv(n + o.n)
/datum/opv/proc/operator-(datum/opv/o)
    return new /datum/opv(n - o.n)
/datum/opv/proc/operator*(k)
    return new /datum/opv(n * k)
/datum/opv/proc/operator==(datum/opv/o)
    return n == o.n
/datum/opv/proc/operator<(datum/opv/o)
    return n < o.n
/datum/opv/proc/operator!()
    return n == 0
/datum/opv/proc/operator[](i)
    return n * i
/datum/opv/proc/operator[]=(i, v)
    n = i + v
/datum/opv/proc/operator++()
    n += 100
    return src
/datum/opv/proc/operator+=(k)
    n += k * 2
    return src
/datum/opv/proc/operator""()
    return "opv[n]"
/datum/opv/proc/operator~()
    return new /datum/opv(1000 + n)
/datum/opv/proc/operator%(k)
    return new /datum/opv(n % k)
/datum/opv/proc/operator<<(k)
    n += k
/proc/snip_op_add()
    var/datum/opv/a = new(2)
    var/datum/opv/b = new(5)
    var/datum/opv/c = a + b
    world.log << c.n
/proc/snip_op_sub()
    var/datum/opv/a = new(2)
    var/datum/opv/b = new(5)
    var/datum/opv/c = b - a
    world.log << c.n
/proc/snip_op_mul()
    var/datum/opv/a = new(3)
    var/datum/opv/c = a * 4
    world.log << c.n
/proc/snip_op_eq()
    var/datum/opv/a = new(3)
    var/datum/opv/b = new(3)
    world.log << "[a == b] [a != b]"
/proc/snip_op_lt()
    var/datum/opv/a = new(3)
    var/datum/opv/b = new(4)
    world.log << "[a < b] [b < a]"
/proc/snip_op_not()
    var/datum/opv/a = new(0)
    world.log << "[!a]"
/proc/snip_op_index_read()
    var/datum/opv/a = new(4)
    world.log << a[3]
/proc/snip_op_index_write()
    var/datum/opv/a = new(4)
    a[3] = 10
    world.log << a.n
/proc/snip_op_incr()
    var/datum/opv/a = new(4)
    a++
    world.log << a.n
/proc/snip_op_plus_assign()
    var/datum/opv/a = new(4)
    a += 3
    world.log << a.n
/proc/snip_op_text_of()
    var/datum/opv/a = new(4)
    world.log << "[a]"
/proc/snip_op_bitnot()
    var/datum/opv/a = new(4)
    var/datum/opv/c = ~a
    world.log << c.n
/proc/snip_op_mod()
    var/datum/opv/a = new(10)
    var/datum/opv/c = a % 4
    world.log << c.n
/proc/snip_op_shift_out()
    var/datum/opv/a = new(10)
    a << 5
    world.log << a.n
/proc/snip_op_no_operator()
    var/datum/t2a/a = new
    var/datum/t2a/b = new
    try
        var/c = a + b
        world.log << "[isnull(c)]"
    catch(var/e)
        world.log << "!! [e:name]"
