// Regex behaviour probes (BYOND /regex datum, findtext/replacetext with a regex).
/proc/snip_rx_vars_fresh()
    var/regex/R = regex("a(b)c", "gi")
    world.log << "[R.name]|[R.flags]|[R.text]|[R.index]|[R.next]|[R.match]|[isnull(R.group)]"
/proc/snip_rx_vars_after_find()
    var/regex/R = regex("a(b)c")
    R.Find("xabcx")
    var/list/G = R.group
    world.log << "[R.text]|[R.index]|[R.next]|[R.match]|[G.len]|[G[1]]"
/proc/snip_rx_vars_after_find_global()
    var/regex/R = regex("a(b)c", "g")
    R.Find("xabcabcx")
    world.log << "[R.index]|[R.next]|[R.match]"
    R.Find("xabcabcx")
    world.log << "[R.index]|[R.next]|[R.match]"
    var/r = R.Find("xabcabcx")
    world.log << "[r]|[R.index]|[R.next]|[isnull(R.match)]|[isnull(R.group)]"
/proc/snip_rx_group_unmatched()
    var/regex/R = regex("(a)|(b)")
    R.Find("b")
    var/list/G = R.group
    world.log << "[G.len] [isnull(G[1])] [G[2]] [G[1] == null]"
/proc/snip_rx_group_nested()
    var/regex/R = regex("((a)(b))c")
    R.Find("abc")
    var/list/G = R.group
    world.log << "[G.len] [G[1]] [G[2]] [G[3]]"
/proc/snip_rx_group_none()
    var/regex/R = regex("abc")
    R.Find("abc")
    var/list/G = R.group
    world.log << "[G.len]"
/proc/snip_rx_find_end()
    var/regex/R = regex("a")
    world.log << "[R.Find("aXaXa", 1, 3)] [R.Find("aXaXa", 2, 5)] [R.Find("aXaXa", 2, 3)] [R.Find("aXaXa", 4)]"
/proc/snip_rx_find_end_zero()
    var/regex/R = regex("a")
    world.log << "[R.Find("bba", 1, 0)] [R.Find("bba", 1, 2)] [R.Find("bba", 1, 3)]"
/proc/snip_rx_find_start_beyond()
    var/regex/R = regex("a")
    world.log << "[R.Find("a", 2)] [R.Find("a", 9)] [R.Find("a", 0)] [R.Find("a", -1)]"
/proc/snip_rx_find_global_continues()
    var/regex/R = regex("a", "g")
    var/t = "aXaXa"
    world.log << "[R.Find(t)] [R.Find(t)] [R.Find(t)] [R.Find(t)] [R.Find(t)]"
/proc/snip_rx_find_global_new_text()
    var/regex/R = regex("a", "g")
    R.Find("aXa")
    world.log << "[R.Find("Xa")] [R.index]"
/proc/snip_rx_find_global_explicit_start()
    var/regex/R = regex("a", "g")
    R.Find("aXa")
    world.log << "[R.Find("aXa", 1)] [R.index]"
/proc/snip_rx_find_nonglobal_repeat()
    var/regex/R = regex("a")
    world.log << "[R.Find("aXa")] [R.Find("aXa")] [R.next]"
/proc/snip_rx_find_zero_width_global()
    var/regex/R = regex("x*", "g")
    var/s = ""
    for(var/i in 1 to 6)
        var/r = R.Find("abc")
        s += "[r]:[R.index]:[R.next] "
        if(!r)
            break
    world.log << s
/proc/snip_rx_flag_s()
    world.log << "[rxf("a\nb", "a.b", null, 1, 0)] [rxf("a\nb", "a.b", "s", 1, 0)]"
/proc/snip_rx_flag_m_dollar()
    world.log << "[rxf("a\nb", "a$", null, 1, 0)] [rxf("a\nb", "a$", "m", 1, 0)] [rxf("ba\n", "a$", null, 1, 0)] [rxf("ba", "a$", null, 1, 0)]"
/proc/snip_rx_flag_m_caret()
    world.log << "[rxf("a\nb", "^b", null, 1, 0)] [rxf("a\nb", "^b", "m", 1, 0)]"
/proc/snip_rx_flag_x()
    world.log << "[rxf("ab", "a b", "x", 1, 0)] [rxf("ab", "a b", null, 1, 0)] [rxf("a b", "a b", null, 1, 0)] [rxf("ab", "a # c\nb", "x", 1, 0)]"
/proc/snip_rx_flag_U()
    var/regex/R = regex("a+", "U")
    R.Find("aaa")
    world.log << R.match
    var/regex/Q = regex("a+?", "U")
    Q.Find("aaa")
    world.log << Q.match
/proc/snip_rx_flag_A()
    world.log << "[rxf("ab", "b", "A", 1, 0)] [rxf("ab", "a", "A", 1, 0)]"
/proc/snip_rx_flag_unknown()
    try
        var/regex/R = regex("a", "q")
        world.log << "ok [R.flags]"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_rx_flags_text()
    var/regex/R = regex("a", "gi")
    var/regex/Q = regex("a", "ig")
    var/regex/Z = regex("a")
    world.log << "[R.flags]|[Q.flags]|[Z.flags]|[isnull(Z.flags)]"
/proc/snip_rx_flags_global_i_case()
    var/regex/R = regex("a", "gi")
    world.log << R.Replace("AaA", "-")
/proc/snip_rx_flags_inline()
    world.log << "[rxf("xABC", "(?i)abc", null, 1, 0)] [rxf("aB", "a(?i)b", null, 1, 0)]"
/proc/snip_rx_flags_E()
    try
        var/regex/R = regex("a", "E")
        world.log << "ok [R.flags]"
    catch(var/e)
        world.log << "err"
/proc/snip_rx_name_var()
    var/regex/R = regex("a+b")
    world.log << "[R.name]|[R]|[R.type]"
/proc/snip_rx_from_regex()
    var/regex/R = regex("a+", "i")
    var/regex/Q = regex(R)
    world.log << "[Q.name] [Q.flags] [Q.Find("xAa")]"
/proc/snip_rx_from_regex_flags()
    var/regex/R = regex("a+", "i")
    var/regex/Q = regex(R, "g")
    world.log << "[Q.name]|[Q.flags]"
/proc/snip_rx_new_regex()
    var/regex/R = new("b+", "i")
    world.log << "[R.Find("aBb")] [R.match]"
/proc/snip_rx_new_regex_path()
    var/regex/R = new /regex("c")
    world.log << R.Find("abc")
/proc/snip_rx_empty_pattern()
    var/regex/R = regex("")
    world.log << "[R.Find("abc")] [R.index] [R.next] [isnull(R.match)] [length(R.match)]"
/proc/snip_rx_null_pattern()
    try
        var/regex/R = regex(null)
        world.log << "ok [R.name]"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_rx_num_pattern()
    try
        var/regex/R = regex(5)
        world.log << "ok [R.name] [R.Find("a5")]"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_rx_find_num_text()
    var/regex/R = regex("5")
    world.log << "[R.Find(5)]"
/proc/snip_rx_find_null_text()
    var/regex/R = regex("5")
    try
        world.log << "[R.Find(null)]"
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_rx_find_empty_text()
    var/regex/R = regex("a*")
    world.log << "[R.Find("")] [R.index] [R.next]"
/proc/snip_rx_replace_dollar0()
    world.log << rxr("abbcb", "<$0>", "b+", "g")
/proc/snip_rx_replace_dollar_amp()
    world.log << rxr("abbcb", "<$&>", "b+", "g")
/proc/snip_rx_replace_backslash()
    world.log << rxr("abc", "\\2\\1", "(b)(c)", "g")
/proc/snip_rx_replace_dollar_dollar()
    world.log << rxr("abc", "$$", "b", "g")
/proc/snip_rx_replace_dollar_missing()
    world.log << rxr("abc", "<$2>", "(b)", "g")
/proc/snip_rx_replace_dollar_ten()
    world.log << rxr("abc", "$10", "(b)", "g")
/proc/snip_rx_replace_dollar_text()
    world.log << rxr("abc", "$x $", "b", "g")
/proc/snip_rx_replace_range()
    var/regex/R = regex("a", "g")
    world.log << "[R.Replace("aaaa", "b", 2, 4)] [R.Replace("aaaa", "b", 3)] [R.Replace("aaaa", "b", 1, 2)]"
/proc/snip_rx_replace_vars()
    var/regex/R = regex("a(b)", "g")
    var/r = R.Replace("abab", "X")
    world.log << "[r]|[R.text]|[R.index]|[R.next]|[R.match]"
/proc/snip_rx_replace_vars_nog()
    var/regex/R = regex("a(b)")
    var/r = R.Replace("abab", "X")
    world.log << "[r]|[R.text]|[R.index]|[R.next]|[R.match]"
/proc/snip_rx_replace_global_after_find()
    var/regex/R = regex("a", "g")
    R.Find("aaa")
    world.log << R.Replace("aaa", "b")
/proc/snip_rx_replace_proc_group()
    var/regex/R = regex("(a)(b)", "g")
    world.log << R.Replace("abxab", /proc/rx_cb2)
/proc/rx_cb2(m, g1, g2)
    return "[g2][g1]([m])"
/proc/snip_rx_replace_proc_nog()
    var/regex/R = regex("[0-9]", "")
    world.log << R.Replace("a1b2", /proc/rx_cb1)
/proc/rx_cb1(m)
    return "<[m]>"
/proc/snip_rx_replace_proc_num_return()
    var/regex/R = regex("a", "g")
    world.log << R.Replace("aXa", /proc/rx_cbn)
/proc/rx_cbn(m)
    return 5
/proc/snip_rx_replace_proc_null_return()
    var/regex/R = regex("a", "g")
    world.log << R.Replace("aXa", /proc/rx_cbnull)
/proc/rx_cbnull(m)
    return null
/proc/snip_rx_replace_proc_state()
    var/regex/R = regex("a", "g")
    var/r = R.Replace("aXa", /proc/rx_cb1)
    world.log << "[r] [R.index] [R.match]"
/proc/snip_rx_replace_num_replacement()
    world.log << rxr("aXa", 7, "a", "g")
/proc/snip_rx_replace_null_replacement()
    try
        world.log << rxr("aXa", null, "a", "g")
    catch(var/e)
        world.log << "err [e:name]"
/proc/snip_rx_replace_empty_match_nog()
    world.log << rxr("abc", "-", "x*", null)
/proc/snip_rx_replace_empty_match_mid()
    world.log << rxr("abbc", "-", "b*", "g")
/proc/snip_rx_replace_no_match()
    world.log << rxr("abc", "-", "z", "g")
/proc/snip_rx_replace_num_text()
    world.log << rxr(12321, "-", "2", "g")
/proc/snip_rx_replace_lookahead()
    world.log << rxr("abac", "-", "a(?=b)", "g")
/proc/snip_rx_replace_lookbehind()
    world.log << rxr("abcb", "-", "(?<=a)b", "g")
/proc/snip_rx_replace_neg_lookahead()
    world.log << rxr("abac", "-", "a(?!b)", "g")
/proc/snip_rx_backref()
    world.log << "[rxf("xaa", "(a)\\1", null, 1, 0)] [rxf("xab", "(a)\\1", null, 1, 0)]"
/proc/snip_rx_noncapture()
    var/regex/R = regex("(?:a)(b)")
    R.Find("ab")
    var/list/G = R.group
    world.log << "[G.len] [G[1]]"
/proc/snip_rx_named_group()
    var/regex/R = regex("(?<n>a)(?P<m>b)")
    R.Find("ab")
    var/list/G = R.group
    world.log << "[G.len] [G[1]] [G[2]]"
/proc/snip_rx_lazy()
    var/regex/R = regex("a.+?c")
    R.Find("abcabc")
    world.log << R.match
/proc/snip_rx_greedy()
    var/regex/R = regex("a.+c")
    R.Find("abcabc")
    world.log << R.match
/proc/snip_rx_possessive()
    world.log << "[rxf("aab", "a++b", null, 1, 0)] [rxf("aaa", "a*+a", null, 1, 0)]"
/proc/snip_rx_atomic()
    world.log << "[rxf("aaa", "(?>a+)a", null, 1, 0)] [rxf("aab", "(?>a+)b", null, 1, 0)]"
/proc/snip_rx_classes()
    var/regex/R = regex("\[\[:alpha:]]+")
    R.Find("12abc34")
    world.log << R.match
/proc/snip_rx_classes_digit()
    var/regex/R = regex("\[\[:digit:]]+")
    R.Find("ab12cd")
    world.log << R.match
/proc/snip_rx_class_ranges()
    var/regex/R = regex("\[a-c0-2]+")
    R.Find("xxa1b2cd3")
    world.log << R.match
/proc/snip_rx_class_neg()
    var/regex/R = regex("\[^a-c]+")
    R.Find("abxyzc")
    world.log << R.match
/proc/snip_rx_escapes()
    world.log << "[rxf("a.b", "\\.", null, 1, 0)] [rxf("", ".", null, 1, 0)] [rxf("a*", "\\*", null, 1, 0)] [rxf("a\\b", "\\\\", null, 1, 0)]"
/proc/snip_rx_escape_tab_nl()
    world.log << "[rxf("a\tb", "\\t", null, 1, 0)] [rxf("a\nb", "\\n", null, 1, 0)] [rxf("a[ascii2text(13)]b", "\\r", null, 1, 0)] [rxf("zA", "\\x41", null, 1, 0)]"
/proc/snip_rx_word_boundary()
    var/regex/R = regex("\\bcat\\b")
    world.log << "[R.Find("concat")] [R.Find("a cat b")] [R.Find("cat")]"
/proc/snip_rx_not_word()
    var/regex/R = regex("\\W+")
    R.Find("ab, cd")
    world.log << R.match
/proc/snip_rx_not_digit_space()
    world.log << "[rxf("  ab ", "\\S+", null, 1, 0)]"
/proc/snip_rx_quantifiers()
    world.log << "[rxf("aaa", "a{2}", null, 1, 0)] [rxf("aaaa", "a{2,}", null, 1, 0)] [rxf("a{,2}", "a{,2}", null, 1, 0)] [rxf("a", "a{2,3}", null, 1, 0)]"
/proc/snip_rx_quant_brace_literal()
    world.log << "[rxf("a{", "a{", null, 1, 0)] [rxf("a{x}", "a{x}", null, 1, 0)]"
/proc/snip_rx_alternation_empty()
    var/regex/R = regex("a|")
    world.log << "[R.Find("b")] [R.index] [R.next]"
/proc/snip_rx_alternation_order()
    var/regex/R = regex("a|ab")
    R.Find("ab")
    world.log << R.match
/proc/snip_rx_dot_utf8()
    world.log << "[length(rxf("é", ".", null, 1, 0))] [rxf("é", "^.$", null, 1, 0)] [rxf("é", "^..$", null, 1, 0)]"
/proc/snip_rx_word_utf8()
    world.log << "[rxf("é", "\\w", null, 1, 0)] [rxf("aéb", "^\\w+$", null, 1, 0)]"
/proc/snip_rx_i_utf8()
    world.log << "[rxf("É", "é", "i", 1, 0)] [rxf("é", "É", "i", 1, 0)]"
/proc/snip_rx_utf8_index()
    var/regex/R = regex("b")
    world.log << "[R.Find("éb")] [R.index] [R.next]"
/proc/snip_rx_match_utf8()
    var/regex/R = regex("é+")
    R.Find("xéé")
    world.log << "[R.match] [length(R.match)] [R.index] [R.next]"
/proc/snip_rx_next_global()
    var/regex/R = regex("b+", "g")
    R.Find("abbcbb")
    world.log << "[R.index] [R.next]"
    R.Find("abbcbb")
    world.log << "[R.index] [R.next]"
/proc/snip_rx_find_reset_next()
    var/regex/R = regex("b+", "g")
    R.Find("abbcbb")
    R.next = 1
    R.Find("abbcbb")
    world.log << "[R.index] [R.next]"
/proc/snip_rx_set_next()
    var/regex/R = regex("a", "g")
    R.next = 3
    world.log << "[R.Find("aXaXa")] [R.index]"
/proc/snip_rx_set_text_var()
    var/regex/R = regex("a")
    R.text = "bab"
    world.log << "[R.text] [R.Find("a")]"
/proc/snip_rx_two_regexes()
    var/regex/A = regex("a", "g")
    var/regex/B = regex("b", "g")
    A.Find("abab")
    B.Find("abab")
    world.log << "[A.index] [B.index] [A.next] [B.next]"
/proc/snip_rx_findtext_regex_args()
    var/regex/R = regex("a")
    world.log << "[findtext("xaxa", R)] [findtext("xaxa", R, 3)] [findtext("xaxa", R, 1, 2)] [findtext("xaxa", R, 1, 3)]"
/proc/snip_rx_findtext_regex_state()
    var/regex/R = regex("a+")
    findtext("xaax", R)
    world.log << "[R.index] [R.next] [R.match] [R.text]"
/proc/snip_rx_findtext_regex_global()
    var/regex/R = regex("a", "g")
    world.log << "[findtext("aXa", R)] [findtext("aXa", R)] [findtext("aXa", R)]"
/proc/snip_rx_findtextEx_regex()
    var/regex/R = regex("A")
    world.log << "[findtextEx("xaxA", R)] [findtext("xaxA", R)]"
/proc/snip_rx_replacetext_regex_g()
    var/regex/R = regex("a", "g")
    world.log << replacetext("banana", R, "o")
/proc/snip_rx_replacetext_regex_nog()
    var/regex/R = regex("a")
    world.log << replacetext("banana", R, "o")
/proc/snip_rx_replacetext_regex_proc()
    var/regex/R = regex("a", "g")
    world.log << replacetext("banana", R, /proc/rx_cb1)
/proc/snip_rx_replacetext_regex_range()
    var/regex/R = regex("a", "g")
    world.log << "[replacetext("banana", R, "o", 3)] [replacetext("banana", R, "o", 1, 4)] [replacetext("banana", R, "o", 3, 5)]"
/proc/snip_rx_replacetextex_regex()
    var/regex/R = regex("a", "gi")
    world.log << "[replacetextEx("bAnana", R, "o")]"
/proc/snip_rx_replacetext_group()
    var/regex/R = regex("(n)(a)", "g")
    world.log << replacetext("banana", R, "$2$1")
/proc/snip_rx_nested_proc_state()
    var/regex/R = regex("a", "g")
    R.Find("aXa")
    var/regex/Q = regex("X")
    Q.Find("aXa")
    world.log << "[R.index] [Q.index]"
/proc/snip_rx_long_text()
    var/t = ""
    for(var/i in 1 to 500)
        t += "ab"
    var/regex/R = regex("b", "g")
    world.log << length(R.Replace(t, "XY"))
/proc/snip_rx_html_strip()
    world.log << rxr("<b>hi</b> <i>x</i>", "", "<\[^>]*>", "g")
/proc/snip_rx_game_url()
    var/regex/R = regex("(https?://\[^\\s|<]{2,})")
    R.Find("see http://a.b/c?d=1 now")
    var/list/G = R.group
    world.log << "[R.match] [G[1]]"
/proc/snip_rx_game_strip_newlines()
    world.log << rxr("\n\nab\ncd\n\n", "", "^\[\\n]+|\[\\n]+$", "g") 
/proc/snip_rx_game_pronoun()
    var/regex/R = regex("%PRONOUN(_(theirs|their|they))")
    R.Find("x %PRONOUN_they y")
    var/list/G = R.group
    world.log << "[R.match] [G[1]] [G[2]]"
/proc/snip_rx_game_word_i()
    var/name = "ai"
    var/regex/R = regex("\\b[name]\\b", "i")
    world.log << "[R.Find("hey AI")] [R.Find("wait")]"
/proc/snip_rx_game_last_char()
    world.log << "[rxf("hi!", "\[.?!]$", null, 1, 0)] [rxf("hi", "\[.?!]$", null, 1, 0)]"
/proc/snip_rx_game_hex()
    world.log << "[rxf("#a1B2c3", "^#\[0-9a-fA-F]{6}$", null, 1, 0)] [rxf("#a1B2c", "^#\[0-9a-fA-F]{6}$", null, 1, 0)]"
/proc/snip_rx_game_dollar_alt()
    var/regex/R = regex("\\||$","m")
    world.log << "[R.Find("ab|c")] [R.Find("abc")] [R.index]"
/proc/snip_rx_game_dmi_suffix()
    world.log << "[rxf("a.dmi", ".dmi", null, 1, 0)] [rxf("admi", ".dmi", null, 1, 0)]"
/proc/snip_rx_game_tag_i()
    var/tag = "b"
    world.log << rxr("x<B>y</b>z<b>w</B>", "", "<[tag]\[^>]*>\[\\s\\S]*?</[tag]>", "gi")

/proc/rxnew(p, f)
    var/regex/R
    if(isnull(f))
        R = regex(p)
    else
        R = regex(p, f)
    return R
/proc/rxf(t, p, f, s, e)
    var/regex/R = rxnew(p, f)
    return R.Find(t, s, e)
/proc/rxr(t, rep, p, f)
    var/regex/R = rxnew(p, f)
    return R.Replace(t, rep)
/proc/snip_rx_invalid_open()
    world.log << rxerr("(")
/proc/snip_rx_invalid_close()
    world.log << rxerr(")")
/proc/snip_rx_invalid_class()
    world.log << rxerr("\[a")
/proc/snip_rx_invalid_star()
    world.log << rxerr("*a")
/proc/snip_rx_invalid_double()
    world.log << rxerr("a**")
/proc/snip_rx_invalid_brace()
    world.log << rxerr("a{1")
/proc/snip_rx_invalid_brace_range()
    world.log << rxerr("a{2,1}")
/proc/snip_rx_invalid_backslash()
    world.log << rxerr("a\\")
/proc/snip_rx_invalid_backref()
    world.log << rxerr("(a)\\2")
/proc/snip_rx_invalid_range()
    world.log << rxerr("\[z-a]")
/proc/snip_rx_invalid_lazy_ok()
    world.log << rxerr("a+?b*?c??")
/proc/rxerr(p)
    try
        var/regex/R = regex(p)
        return "ok [R.name]"
    catch(var/e)
        return "err [e:name]"
