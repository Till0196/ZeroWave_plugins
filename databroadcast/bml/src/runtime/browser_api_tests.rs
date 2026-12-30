// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! `browser` の関数と `BinaryTable` のテスト。

use super::tests::a_browser_with;
use super::*;
use crate::media::text;
use crate::resource::File;

fn ureg1(browser: &mut Browser) -> String {
    browser.registers().0[1].clone()
}

fn written_by(script: &str) -> String {
    let body = format!(
        r#"<bml><head><script><![CDATA[ {script} ]]></script></head><body><p>x</p></body></bml>"#
    );
    let mut browser = a_browser_with(&[("startup.bml", &body)]);
    ureg1(&mut browser)
}

fn run(browser: &mut Browser, script: &str) -> String {
    browser.eval(script);
    ureg1(browser)
}

#[test]
fn sub_date_and_add_date_count_whole_milliseconds() {
    assert_eq!(
        written_by(
            r#"var b = new Date(2023, 10, 15, 7, 13, 20, 0); var t = new Date(2023, 10, 15, 7, 13, 20, 100);
            browser.Ureg[1] = browser.subDate(t, b, 0) + "|" + browser.subDate(t, b, 1) + "|"
                + browser.subDate(new Date(2023, 10, 15, 8, 13, 20, 0), b, 2) + "|"
                + browser.subDate(b, new Date(2023, 10, 15, 7, 13, 21, 500), 1) + "|"
                + browser.addDate(new Date(2023, 10, 15, 7, 13, 20, 1), 123, 0).getMilliseconds() + "|"
                + browser.subDate(new Date(2100, 0, 1), new Date(1970, 0, 1), 0);"#
        ),
        "100|0|60|-1|124|NaN"
    );
}

#[test]
fn timer_functions_return_nan_when_they_fail() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ var id = browser.setInterval("browser.Ureg[2] += 'f';", 1000, 0); ]]></script></head><body/></bml>"#,
    )]);
    assert_eq!(
        run(
            &mut browser,
            r#"browser.Ureg[1] = [browser.resumeTimer(id), browser.pauseTimer(id), browser.pauseTimer(id),
                browser.resumeTimer(id), browser.pauseTimer(9999), browser.clearTimer(9999),
                browser.clearTimer(NaN), browser.clearTimer(id), browser.clearTimer(id)].join("|");"#
        ),
        "NaN|1|NaN|1|NaN|NaN|NaN|1|NaN"
    );
}

#[test]
fn a_resumed_timer_waits_its_whole_interval_again() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ var id = browser.setInterval("browser.Ureg[2] += 'f';", 1000, 0); ]]></script></head><body/></bml>"#,
    )]);
    browser.tick(500.0);
    browser.eval("browser.pauseTimer(id);");
    browser.tick(5000.0);
    browser.eval("browser.resumeTimer(id);");
    browser.tick(5500.0);
    assert_eq!(browser.registers().0[2], "", "止める前の時刻で鳴った");
    browser.tick(5999.0);
    assert_eq!(browser.registers().0[2], "");
    browser.tick(6000.0);
    assert_eq!(browser.registers().0[2], "f");
}

#[test]
fn sleep_moves_the_date_on_and_holds_the_timers() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ browser.setInterval("browser.Ureg[2] = 'fired';", 100, 1);
            var a = new Date(); var r = browser.sleep(2000); var b = new Date();
            browser.Ureg[1] = r + "|" + browser.subDate(b, a, 1) + "|" + browser.sleep(NaN) + "|" + browser.sleep(-1); ]]></script></head><body/></bml>"#,
    )]);
    assert_eq!(ureg1(&mut browser), "1|2|NaN|NaN");
    browser.tick(150.0);
    assert_eq!(browser.registers().0[2], "", "眠っている間に鳴った");
    browser.tick(2100.0);
    assert_eq!(browser.registers().0[2], "fired");
}

#[test]
fn format_number_treats_an_invalid_value_as_zero() {
    assert_eq!(
        written_by(
            r#"browser.Ureg[1] = browser.formatNumber("abc") + "|" + browser.formatNumber(undefined) + "|" + browser.formatNumber(1234567);"#
        ),
        "0|0|1,234,567"
    );
}

/// 行 0: 5、"0x1A"、NUL だけ、空の郵便番号。行 1: 7、" 12 "、"ab  "、空の郵便番号。
const TABLE: &str = "\u{5}0x1A\0\0\0\0\0\u{7} 12 ab  \0";

fn table_results(script: &str) -> String {
    let body = format!(
        r#"<bml><head><script><![CDATA[ var bt = new BinaryTable("t.btb", "0,U:1B,S:4B,S:4B,Z:1V"); {script} ]]></script></head><body><p>x</p></body></bml>"#
    );
    let mut browser = a_browser_with(&[("startup.bml", &body), ("t.btb", TABLE)]);
    ureg1(&mut browser)
}

#[test]
fn a_binary_table_refuses_a_negative_or_nan_row_or_column() {
    assert_eq!(
        table_results(
            r#"browser.Ureg[1] = bt.toNumber(-1, 0) + "|" + bt.toNumber(NaN, 0) + "|" + bt.toNumber(0, -1) + "|"
                + bt.toString(-1, 0) + "|" + bt.toString(0, NaN) + "|" + bt.toNumber(1, 0) + "|" + bt.toNumber(2, 0);"#
        ),
        "NaN|NaN|NaN|null|null|7|NaN"
    );
}

#[test]
fn a_zip_code_field_reads_as_null() {
    assert_eq!(
        table_results(
            r#"browser.Ureg[1] = (bt.toString(0, 3) === null) + "|" + bt.toNumber(0, 3);"#
        ),
        "true|NaN"
    );
}

#[test]
fn to_number_on_a_text_field_follows_ecmascript() {
    assert_eq!(
        table_results(
            r#"browser.Ureg[1] = bt.toNumber(0, 1) + "|" + bt.toNumber(0, 2) + "|" + bt.toNumber(1, 1) + "|" + bt.toNumber(1, 2);"#
        ),
        "26|0|12|NaN"
    );
}

#[test]
fn search_wants_an_array_for_its_results() {
    assert_eq!(
        table_results(
            r#"var o = new Object(); var a = new Array();
            browser.Ureg[1] = bt.search(0, 0, 7, 0, false, 1, o) + "|" + bt.search(0, 0, 7, 0, false, 1, a) + "|" + a.length;"#
        ),
        "NaN|1|1"
    );
}

#[test]
fn write_persistent_array_pads_with_spaces_and_refuses_a_short_array() {
    assert_eq!(
        written_by(
            r#"var w = browser.writePersistentArray("nvram://~/0", "S:4B,U:1B", ["ab", 3]);
            var s = browser.writePersistentArray("nvram://~/1", "U:1B,U:1B", [5]);
            var r = browser.readPersistentArray("nvram://~/0", "S:4B,U:1B");
            browser.Ureg[1] = w + "|" + s + "|" + r[0] + "|" + r[0].length + "|" + r[1];"#
        ),
        "5|NaN|ab  |4|3"
    );
}

#[test]
fn the_access_checked_functions_use_only_nvrams() {
    assert_eq!(
        written_by(
            r#"var a = browser.writePersistentArrayWithAccessCheck("nvram://~/0", "U:1B", [1]);
            var b = browser.writePersistentArrayWithAccessCheck("nvrams://~/0", "U:1B", [2]);
            var c = browser.readPersistentArrayWithAccessCheck("nvrams://~/0", "U:1B");
            var d = browser.readPersistentArray("nvrams://~/0", "U:1B");
            var e = browser.readPersistentArray("nvram://~/0", "U:1B");
            browser.Ureg[1] = a + "|" + b + "|" + c[0] + "|" + d + "|" + e[0];"#
        ),
        "NaN|1|2|null|0"
    );
}

#[test]
fn module_locks_report_missing_modules_and_refuse_the_other_kind() {
    let mut browser = a_browser_with(&[("startup.bml", "<bml><body/></bml>")]);
    browser.set_components(vec![0x40]);
    assert_eq!(
        run(
            &mut browser,
            r#"browser.Ureg[1] = browser.lockModuleOnMemory("/40/0005") + "|" + browser.lockModuleOnMemoryEx("/50/0000")
                + "|" + browser.lockModuleOnMemoryEx("/41/0000") + "|" + browser.lockModuleOnMemoryEx("/40/0005")
                + "|" + browser.unlockModuleOnMemoryEx("/40/0005");"#
        ),
        "-1|-3|NaN|1|1"
    );
    assert_eq!(
        run(
            &mut browser,
            r#"browser.Ureg[1] = browser.unlockModuleOnMemory("/40/0000") + "|" + browser.lockModuleOnMemory("/40/0000")
                + "|" + browser.lockModuleOnMemoryEx("/40/0000") + "|" + browser.unlockModuleOnMemoryEx("/40/0000")
                + "|" + browser.unlockModuleOnMemory("/40/0000") + "|" + browser.unlockModuleOnMemory("/40/0000");"#
        ),
        "NaN|1|NaN|NaN|1|NaN"
    );
}

#[test]
fn is_being_broadcast_compares_the_event_with_the_present_one() {
    let mut browser = a_browser_with(&[("startup.bml", "<bml><body/></bml>")]);
    browser.set_broadcast(Broadcast {
        network: 0x7fe6,
        transport: 0x7fe6,
        service: 0x0400,
        event: 0x1234,
        ..Broadcast::default()
    });
    assert_eq!(
        run(
            &mut browser,
            r#"browser.Ureg[1] = browser.isBeingBroadcast("arib://7fe6.7fe6.0400.1234") + "|"
                + browser.isBeingBroadcast("arib://-1.-1.-1.1234") + "|"
                + browser.isBeingBroadcast("arib://7fe6.7fe6.0400.1235") + "|"
                + browser.isBeingBroadcast("arib://7fe6.7fe6.0401.1234") + "|"
                + typeof browser.isBeingBroadcast("/40/0000");"#
        ),
        "true|true|false|false|boolean"
    );
}

#[test]
fn registers_keep_at_most_256_bytes_without_splitting_a_letter() {
    let mut browser = a_browser_with(&[("startup.bml", "<bml><body/></bml>")]);
    browser.eval(
        r#"var s = ""; for (var i = 0; i < 300; i++) { s += "a"; }
        browser.Ureg[1] = s; browser.Greg[1] = s.substring(0, 255) + "あ"; browser.Ureg[2] = s.substring(0, 254) + "あ";"#,
    );
    let (ureg, greg) = browser.registers();
    assert_eq!(ureg[1].len(), 256);
    assert_eq!(greg[1], "a".repeat(255));
    assert_eq!(ureg[2], format!("{}あ", "a".repeat(254)));
}

#[test]
fn the_first_document_finds_the_service_id_in_ureg_0() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ browser.Ureg[1] = browser.Ureg[0]; browser.Ureg[0] = "mine"; ]]></script></head><body/></bml>"#,
    )]);
    assert_eq!(ureg1(&mut browser), "0x0400");
    browser.eval(r#"browser.launchDocument("/40/0000/startup.bml");"#);
    assert_eq!(ureg1(&mut browser), "mine", "同じ局の次の文書で書き直した");
}

/// 待てるなら、そのときの文書を見せてから待つ（`Browser::set_sleeper`）。
#[test]
fn a_sleep_shows_the_document_as_it_is_and_then_waits() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><body><p id="p" style="left:0px;top:0px;width:200px;height:30px;">x</p></body></bml>"#,
    )]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let saw = Rc::clone(&seen);
    browser.set_sleeper(Box::new(move |showing, ms| {
        let markup = showing
            .html()
            .map(|html| html.markup.clone())
            .unwrap_or_default();
        saw.borrow_mut()
            .push((ms, markup.contains("before"), markup.contains("after")));
        true
    }));
    browser.eval(
        r#"var p = document.getElementById("p").firstChild; p.data = "before"; browser.Ureg[1] = String(browser.sleep(500)); p.data = "after";"#,
    );
    assert_eq!(*seen.borrow(), [(500, true, false)]);
    assert_eq!(browser.registers().0[1], "1");
}

/// 2000-01-01 00:30:00 JST から一時間の番組と、その次の番組。
fn a_browser_with_two_events() -> Browser {
    let mut browser = a_browser_with(&[("startup.bml", "<bml><body/></bml>")]);
    browser.set_broadcast(Broadcast {
        network: 0x7fe6,
        transport: 0x7fe6,
        service: 0x0400,
        event: 0x1234,
        start: Some(946_654_200),
        duration: Some(3600),
        next: Some((0x1235, Some(946_657_800), Some(1800), String::new())),
        ..Broadcast::default()
    });
    browser
}

#[test]
fn the_present_and_following_events_have_their_times() {
    let mut browser = a_browser_with_two_events();
    assert_eq!(
        run(
            &mut browser,
            r#"var b = browser;
            browser.Ureg[1] = b.epgGetEventStartTime("arib://7fe6.7fe6.0400.1234").getMinutes() + "|"
                + b.epgGetEventDuration("arib://-1.-1.-1.1234") + "|"
                + b.epgGetEventStartTime("arib-dc://7fe6.-1.0400.1235").getHours() + "|"
                + b.epgGetEventDuration("arib://-1.-1.-1.1235") + "|"
                + b.epgGetEventStartTime("arib://-1.-1.-1.1236") + "|"
                + b.epgGetEventDuration("arib://-1.-1.-1.-1") + "|"
                + b.epgGetEventStartTime("arib://-1.-1.0401.1234") + "|"
                + b.epgGetEventStartTime("arib://7fe6x.7fe6.0400.1234");"#
        ),
        "30|3600|1|1800|null|NaN|null|null"
    );
}

/// いまの番組の情報が変わる前に次の番組が始まっても、時刻で放送中かを決める。
#[test]
fn is_being_broadcast_goes_by_the_clock() {
    let mut browser = a_browser_with_two_events();
    browser.set_clock_as_now(true);
    browser.set_clock(946_658_000_000);
    assert_eq!(
        run(
            &mut browser,
            r#"browser.Ureg[1] = browser.isBeingBroadcast("arib://-1.-1.-1.1234") + "|"
                + browser.isBeingBroadcast("arib://-1.-1.-1.1235") + "|"
                + browser.isBeingBroadcast("arib://-1.-1.-1.-1");"#
        ),
        "false|true|false"
    );
}

#[test]
fn a_component_of_the_same_service_opens_its_own_document() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ function go(){ browser.epgTuneToComponent("arib-dc://-1.-1.-1/41"); browser.Ureg[1] = "after"; } ]]></script></head><body/></bml>"#,
    )]);
    browser.listed(0x41, vec![(0, 1)]);
    browser.arrived(
        0x41,
        0,
        1,
        vec![File {
            location: "startup.bml".into(),
            content_type: "text/x-arib-bml".into(),
            body: text::encode(r#"<bml><body onload="browser.Ureg[2] = 'opened';"/></bml>"#),
        }],
    );
    browser.eval("go();");
    let (ureg, _) = browser.registers();
    assert_eq!(ureg[1], "", "呼んだ後は実行しない");
    assert_eq!(ureg[2], "opened");
    assert_eq!(browser.host().entry, Some((0x41, 0)));
}

#[test]
fn a_component_of_another_service_is_tuned_to() {
    let mut browser = a_browser_with(&[("startup.bml", "<bml><body/></bml>")]);
    browser.take_requests();
    browser.eval(
        r#"browser.epgTuneToComponent("arib-dc://7fe6.7fe6.0408/40"); browser.Ureg[1] = "after";"#,
    );
    let tuned = browser.take_requests().into_iter().any(|request| {
        matches!(
            request,
            Request::Tune {
                network: 0x7fe6,
                transport: 0x7fe6,
                service: 0x0408
            }
        )
    });
    assert!(tuned);
    assert_eq!(browser.registers().0[1], "");
}
