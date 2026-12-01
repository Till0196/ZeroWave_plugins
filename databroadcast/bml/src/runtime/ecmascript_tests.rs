// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! スクリプトの方言（STD-B24 第二分冊 (2/2) 付属 2 A2-5.4）のテスト。

use super::tests::a_browser_with;

fn ureg_after(script: &str) -> Vec<String> {
    let body = format!(
        r#"<bml><head><script><![CDATA[ var u = browser.Ureg; {script} ]]></script></head><body><p id="p" style="left:10px;top:10px;width:200px;height:30px;">x</p></body></bml>"#
    );
    a_browser_with(&[("startup.bml", &body)]).registers().0
}

#[test]
fn strings_compare_and_sort_by_their_euc_jp_codes() {
    let ureg = ureg_after(
        r#"
        u[1] = String("Ａ" < "あ") + "," + String("あ" > "Ａ") + "," + String("Ａ" >= "あ");
        u[2] = String("abc" <= "abd") + "," + String("b" >= "a") + "," + String("" < "a") + "," + String("ab" < "a");
        u[3] = ["あ", "Ａ", "b", "a"].sort().join(",");
        u[4] = [3, 10, 1].sort().join(",") + ";" + [3, 10, 1].sort(function (x, y) { return x - y; }).join(",");
        u[5] = String(2 < 10) + "," + String("2" < 10) + "," + String("10" < "9") + "," + String(1 < "x");
        "#,
    );
    // Unicode では Ａ（U+FF21）があ（U+3042）より後ろ、EUC-JP では前（0xA3C1 と 0xA4A2）。
    assert_eq!(ureg[1], "true,true,false");
    assert_eq!(ureg[2], "true,true,true,false");
    assert_eq!(ureg[3], "a,b,Ａ,あ");
    assert_eq!(ureg[4], "1,10,3;1,3,10");
    assert_eq!(ureg[5], "true,true,true,false");
}

#[test]
fn numbers_follow_the_bml_conversion_and_limits() {
    let ureg = ureg_after(
        r#"
        u[1] = String(Number.MAX_VALUE) + "," + String(Number.MIN_VALUE);
        u[2] = String(Number("Infinity")) + "," + String(isNaN("Infinity")) + "," + String("Infinity" - 0) + "," + String(isNaN("12"));
        u[3] = [Number("2.5"), "2.5" * 2, Number("1e3"), Number("2.5x"), Number("0x1A"), Number(" 7 "), Number(), Number("-3")].join(",");
        u[4] = typeof Number.POSITIVE_INFINITY + "," + typeof Number.NEGATIVE_INFINITY + "," + typeof Number.NaN;
        u[5] = String(new Number("3") instanceof Number) + "," + String(new Number("3") + 1) + "," + String((5).constructor === Number);
        "#,
    );
    assert_eq!(ureg[1], "2147483647,1");
    assert_eq!(ureg[2], "NaN,true,NaN,false");
    assert_eq!(ureg[3], "2,4,1,NaN,26,7,0,-3");
    assert_eq!(ureg[4], "undefined,undefined,number");
    assert_eq!(ureg[5], "true,4,true");
}

#[test]
fn built_ins_that_are_not_operated_are_absent() {
    let ureg = ureg_after(
        r#"
        u[1] = [typeof Math, typeof Infinity, typeof eval, typeof parseFloat, typeof isFinite, typeof escape, typeof unescape].join(",");
        u[2] = typeof parseInt + "," + typeof isNaN + "," + typeof NaN;
        "#,
    );
    assert_eq!(
        ureg[1],
        "undefined,undefined,undefined,undefined,undefined,undefined,undefined"
    );
    assert_eq!(ureg[2], "function,function,number");
}

#[test]
fn host_objects_are_typed_hostobject() {
    let ureg = ureg_after(
        r#"
        var p = document.getElementById("p");
        u[1] = [typeof browser, typeof document, typeof browser.Ureg, typeof p, typeof p.normalStyle, typeof (browser)].join(",");
        u[2] = [typeof {}, typeof [], typeof "s", typeof 1, typeof null, typeof gNothing, typeof browser.random].join(",");
        u[3] = String(browser) + String({});
        "#,
    );
    assert_eq!(
        ureg[1],
        "hostobject,hostobject,hostobject,hostobject,hostobject,hostobject"
    );
    assert_eq!(
        ureg[2],
        "object,object,string,number,object,undefined,function"
    );
    assert_eq!(ureg[3], "[object hostobject][object Object]");
}

#[test]
fn dates_have_only_the_operated_members_and_date_called_is_the_bml_string() {
    let ureg = ureg_after(
        r#"
        var d = new Date(0);
        u[1] = [typeof Date.parse, typeof Date.UTC, typeof d.getYear, typeof d.setYear, typeof d.toGMTString, typeof d.getTime, typeof d.setTime].join(",");
        var s = Date();
        u[2] = String(s.length) + "," + typeof s + "," + String(s.charAt(4) == "-" && s.charAt(10) == "T" && s.charAt(13) == ":");
        u[3] = String(d instanceof Date) + "," + d.toString() + "," + String(d.getFullYear()) + "," + String(d.constructor === Date);
        u[4] = String(browser.subDate(new Date(1000), d, 0));
        "#,
    );
    assert_eq!(
        ureg[1],
        "undefined,undefined,undefined,undefined,undefined,undefined,undefined"
    );
    assert_eq!(ureg[2], "19,string,true");
    assert_eq!(ureg[3], "true,1970-01-01T09:00:00,1970,true");
    assert_eq!(ureg[4], "1000");
}

#[test]
fn functions_print_as_their_name_and_cannot_be_made_from_text() {
    let ureg = ureg_after(
        r#"
        function named() { return 1; }
        u[1] = named.toString() + ";" + String(named) + ";" + (function () {}).toString();
        try { var f = new Function("return 1"); u[2] = "made"; } catch (e) { u[2] = "threw"; }
        try { Function("return 1"); u[3] = "made"; } catch (e) { u[3] = "threw"; }
        u[4] = String(named instanceof Function) + "," + String(named.constructor === Function);
        "#,
    );
    assert_eq!(
        ureg[1],
        "function named() {};function named() {};function anonymous() {}"
    );
    assert_eq!(ureg[2], "threw");
    assert_eq!(ureg[3], "threw");
    assert_eq!(ureg[4], "true,true");
}

#[test]
fn unicode_escapes_are_not_read_in_strings() {
    let ureg = ureg_after(r#"u[1] = "\u3042" + "|" + "a\nb".length;"#);
    assert_eq!(ureg[1], "u3042|3");
}

/// 長い連なりも、入れ子の深い呼び出しにならずに計算できる。
#[test]
fn a_long_run_of_additions_is_added_left_to_right() {
    let terms = vec!["1"; 300].join(" + ");
    let ureg = ureg_after(&format!(
        r#"u[1] = String({terms}); u[2] = 1 + 2 + "3" + 4 + 5; u[3] = String(10 - 3 - 2);"#
    ));
    assert_eq!(ureg[1], "300");
    assert_eq!(ureg[2], "3345");
    assert_eq!(ureg[3], "5");
}
