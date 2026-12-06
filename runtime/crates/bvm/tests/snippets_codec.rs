//! JSON, URL, hashes, query strings, colours and weighted pick.
#[macro_use]
mod common;

suite!(img, r####"
/proc/je_list()
    return json_encode(list(1, "a", null))
/proc/je_assoc()
    return json_encode(list("k" = 1, "j" = "v"))
/proc/je_text()
    return json_encode("a\"b")
/proc/jd_len()
    var/list/L = json_decode("\[1, 2, 3\]")
    return L.len
/proc/jd_assoc()
    var/list/L = json_decode("{\"a\": 5, \"b\": \[1, 2\]}")
    var/list/B = L["b"]
    return L["a"] * 10 + B.len
/proc/jd_text()
    var/list/L = json_decode("{\"a\": \"x\\ny\"}")
    return length(L["a"])
/proc/md()
    return md5("abc")
/proc/ue()
    return url_encode("a b&c")
/proc/ud()
    return url_decode("a%20b%26c")
/proc/p2l()
    var/list/L = params2list("a=1&b=two&c")
    return "[L["a"]],[L["b"]],[L.len]"
/proc/l2p()
    var/list/L = list("a" = 1, "b" = "x y")
    return list2params(L)
/proc/hsv()
    return rgb(0, 100, 100, space = COLORSPACE_HSV)
/proc/rgb_alpha()
    return rgb(255, 0, 16, 128)
/proc/r2n()
    var/list/L = rgb2num("#102030")
    return L[1] * 10000 + L[2] * 100 + L[3]
/proc/pickw(a, b)
    var/hits = 0
    for(var/i in 1 to 200)
        if(pick(a;1, b;2) == 2)
            hits++
    return hits
"####);

text_tests!(img;
    json_encode_array: "je_list" => "[1,\"a\",null]";
    json_encode_object: "je_assoc" => "{\"k\":1,\"j\":\"v\"}";
    json_encode_escapes_quotes: "je_text" => "\"a\\\"b\"";
    md5_of_abc: "md" => "900150983cd24fb0d6963f7d28e17f72";
    url_encode_reserved: "ue" => "a%20b%26c";
    url_decode_escapes: "ud" => "a b&c";
    params_to_list: "p2l" => "1,two,3";
    list_to_params: "l2p" => "a=1&b=x%20y";
    hsv_red: "hsv" => "#ff0000";
    rgb_with_alpha: "rgb_alpha" => "#ff001080";
);

num_tests!(img;
    json_decode_array: "jd_len"() => 3.0;
    json_decode_nested: "jd_assoc"() => 52.0;
    json_decode_escape: "jd_text"() => 3.0;
    rgb2num_channels: "r2n"() => 163248.0;
    pick_with_weights_never_ignores_a_zero: "pickw"(0.0, 5.0) => 200.0;
    pick_with_weights_can_pick_the_first: "pickw"(5.0, 0.0) => 0.0;
);
