/proc/snip_text_copytext_basic()
    world.log << "[copytext("abcdef", 2, 4)]|[copytext("abcdef", 3)]|[copytext("abcdef", 0)]|[copytext("abcdef", 2, 0)]|[copytext("abcdef", -2)]|[copytext("abcdef", 2, -1)]"
/proc/snip_text_copytext_empty()
    world.log << "[copytext("", 1)]|[copytext("abc", 4)]|[copytext("abc", 3, 3)]|[copytext("abc", 3, 2)]"
/proc/snip_text_findtext_basic()
    world.log << "[findtext("abcabc", "b")] [findtext("abcabc", "b", 3)] [findtext("abcabc", "b", 1, 2)] [findtext("abcabc", "z")] [findtext("abc", "")]"
/proc/snip_text_findtext_case()
    world.log << "[findtext("ABC", "b")] [findtextEx("ABC", "b")] [findtextEx("ABC", "B")]"
/proc/snip_text_findlasttext()
    world.log << "[findlasttext("abcabc", "b")] [findlasttext("abcabc", "b", 4)] [findlasttext("abc", "z")]"
/proc/snip_text_findtext_regex()
    var/regex/R = regex("b+")
    world.log << "[findtext("abbbc", R)] [R.index] [R.match]"
/proc/snip_text_replacetext_basic()
    world.log << "[replacetext("aXbXc", "X", "--")]|[replacetext("abc", "", "-")]|[replacetext("abc", "b", "")]|[replacetext("aaa", "aa", "b")]"
/proc/snip_text_replacetext_case()
    world.log << "[replacetext("aAa", "a", "x")]|[replacetextEx("aAa", "a", "x")]"
/proc/snip_text_replacetext_range()
    world.log << "[replacetext("aaaa", "a", "b", 2, 4)]|[replacetext("hello world", "o", "0", 6)]"
/proc/snip_text_replacetext_regex()
    var/regex/R = regex("[0-9]+", "g")
    world.log << R.Replace("a1b22c333", "#")
/proc/snip_text_case()
    world.log << "[uppertext("aBc1é")]|[lowertext("AbC1É")]"
/proc/snip_text_length()
    world.log << "[length("")] [length("abc")] [length("héllo")] [length_char("héllo")]"
/proc/snip_text_trimtext()
    world.log << "[trimtext("  a b  ")]"
/proc/snip_text_text2ascii()
    world.log << "[text2ascii("A")] [text2ascii("ABC", 2)] [text2ascii("")] [text2ascii("A", 5)] [text2ascii("é")]"
/proc/snip_text_ascii2text()
    world.log << "[ascii2text(65)][ascii2text(97)][ascii2text(0) == ""][ascii2text(233)]"
/proc/snip_text_chars()
    world.log << "[copytext_char("héllo", 2, 3)] [text2ascii_char("héllo", 2)]"
/proc/snip_text_num2text()
    world.log << "[num2text(5)] [num2text(-5)] [num2text(0.5)] [num2text(100000)] [num2text(1e6)]"
/proc/snip_text_text2num_basic()
    world.log << "[text2num("12")] [text2num("-3.5")] [text2num("1e3")] [text2num("0x1f")] [text2num("abc")] [text2num("12abc")] [text2num(" 5")] [text2num("")]"
/proc/snip_text_text2num_radix()
    world.log << "[text2num("ff", 16)] [text2num("101", 2)] [text2num("zz", 36)] [text2num("8", 8)]"
/proc/snip_text_text2num_edge()
    world.log << "[text2num("+5")] [text2num(".5")] [text2num("5.")] [text2num("--5")] [text2num("1,5")] [text2num("1_0")]"
/proc/snip_text_lt_compare()
    world.log << "[sorttext("a", "b")] [sorttext("b", "a")] [sorttext("a", "a")] [sorttext("A", "a")] [sorttext("abc", "abd")]"
/proc/snip_text_sorttextEx()
    world.log << "[sorttextEx("a", "b")] [sorttextEx("A", "a")] [sorttextEx("a", "A")] [sorttextEx("a", "a")]"
/proc/snip_text_splittext()
    var/list/L = splittext("a,b,,c", ",")
    world.log << "[L.len]|[jointext(L, "/")]"
/proc/snip_text_splittext_edges()
    world.log << "[splittext("", ",").len] [splittext(",", ",").len] [splittext("abc", "").len] [splittext("a,b", "").len] [splittext(",a,", ",").len]"
/proc/snip_text_splittext_multi()
    world.log << "[splittext("a--b--c", "--").len] [jointext(splittext("a--b--c", "--"), "+")]"
/proc/snip_text_splittext_case()
    world.log << "[splittext("aXbxc", "x").len]"
/proc/snip_text_jointext()
    world.log << "[jointext(list("a", "b", "c"), "-")]|[jointext(list(), "-")]|[jointext(list(1, 2), "")]|[jointext(list("a", "b", "c"), "-", 2)]|[jointext(list("a", "b", "c"), "-", 2, 3)]"
/proc/snip_text_jointext_types()
    world.log << jointext(list("a", 1, null, 2.5), ",")
/proc/snip_text_text_index()
    world.log << "abc"[2]
/proc/snip_text_text_index_oob()
    var/t = "abc"
    world.log << "[t[5]]"
/proc/snip_text_concat_null()
    var/x
    world.log << "a[x]b"
/proc/snip_text_concat_list()
    world.log << "a[list(1, 2)]b"
/proc/snip_text_concat_type()
    world.log << "a[/datum]b"
/proc/snip_text_concat_proc()
    world.log << "a[/proc/snip_text_concat_null]b"
/proc/snip_text_escape_n()
    world.log << "a\nb"
/proc/snip_text_escape_misc()
    world.log << "a\tb\\c\"d\[e\]"
/proc/snip_text_raw_string()
    world.log << {"line1
line2 "quoted""}
/proc/snip_text_multiline_join()
    world.log << "abc\
def"
/proc/snip_text_macro_a()
    var/t = "apple"
    world.log << "\a [t] \A [t]"
/proc/snip_text_macro_s()
    var/t = "apple"
    world.log << "\the [t]|\The [t]|\s"
/proc/snip_text_macro_plural_numbers()
    var/n = 0
    world.log << "[n] item\s"
    n = 1
    world.log << "[n] item\s"
    n = 2
    world.log << "[n] item\s"
/proc/snip_text_macro_plural_y()
    world.log << "[2]"
/proc/snip_text_macro_ref()
    world.log << "\ref[list()]"
/proc/snip_text_macro_he()
    var/datum/d = new
    world.log << "[d]\he [d]\his [d]\him [d]\himself [d]\hers"
/proc/snip_text_macro_roman()
    world.log << "\roman[1994] \Roman[14]"
/proc/snip_text_macro_th()
    world.log << "[1]\th [2]\th [3]\th [4]\th [11]\th [21]\th"
/proc/snip_text_macro_italic()
    world.log << "\italic x \bold y \red z \blue w \green g"
/proc/snip_text_macro_icon()
    world.log << "a\icon[null]b"
/proc/snip_text_macro_beep_improper()
    var/t = "hello"
    world.log << "\proper[t]"
/proc/snip_text_macro_lowertext_case()
    world.log << "[uppertext("x")]\red"
/proc/snip_text_html_encode()
    world.log << "[html_encode("<a href=\"x\">&'</a>")]|[html_decode("&lt;b&gt;&amp;&quot;&#39;&#x41;&nbsp;")]"
/proc/snip_text_url_encode()
    world.log << "[url_encode("a b&c=d/é~-_.*!")]|[url_decode("a+b%20c%41%zz%4")]"
/proc/snip_text_md5_sha()
    world.log << "[md5("")] [md5("hello")] [sha1("abc")]"
/proc/snip_text_ckey()
    world.log << "[ckey("Hello World_1!")]|[ckeyEx("Hello World_1!")]"
/proc/snip_text_length_cmp()
    world.log << ("abc" == "abc")
/proc/snip_text_lowertext_non()
    world.log << lowertext(123)
/proc/snip_text_text2path()
    world.log << "[text2path("/datum")] [text2path("/nosuch")] [text2path("datum")] [text2path("")] [ispath(text2path("/datum/nonexistent_zz"))]"
/proc/snip_text_nonexistent_helper_marker()
    world.log << "done"
/proc/snip_text_star_repeat()
    var/s = ""
    for(var/i in 1 to 5)
        s += "ab"
    world.log << s
/proc/snip_text_plus_equals_num()
    var/s = "x"
    s += 5
    world.log << s
/proc/snip_text_interp_nested()
    var/a = "A"
    world.log << "[a][a + "b"][a == "A"]"
/proc/snip_text_interp_expr()
    var/n = 3
    world.log << "[n * 2]-[n > 2 ? "big" : "small"]"
/proc/snip_text_interp_assign()
    var/n = 3
    world.log << "[n = 9][n]"
/proc/snip_text_interp_incr()
    var/n = 3
    world.log << "[n++][n][++n]"
