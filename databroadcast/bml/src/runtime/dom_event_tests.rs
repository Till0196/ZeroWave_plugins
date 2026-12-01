// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! キー・フォーカス・イベントのテスト。

use super::tests::a_browser_with;
use super::*;

const LOG: &str = r#"<script><![CDATA[ function L(s){ browser.Ureg[1] += s + ","; } ]]></script>"#;

fn a_page(head: &str, body: &str) -> Browser {
    a_browser_with(&[(
        "startup.bml",
        &format!("<bml><head>{LOG}{head}</head>{body}</bml>"),
    )])
}

fn log(browser: &mut Browser) -> String {
    browser.registers().0[1].clone()
}

fn value_of(browser: &mut Browser, id: &str) -> Option<String> {
    let page = browser.host().page.as_ref()?;
    let node = page.document.by_id(id)?;
    page.document
        .element(node)?
        .attribute("value")
        .map(str::to_owned)
}

fn focused(browser: &mut Browser) -> Option<String> {
    let page = browser.host().page.as_ref()?;
    let node = page.focus?;
    page.document
        .element(node)?
        .attribute("id")
        .map(str::to_owned)
}

const BOX: &str = "width:10px;height:10px;";

#[test]
fn colour_keys_are_in_data_button() {
    let body = |keys: &str| {
        format!(
            r#"<body style="used-key-list:{keys};"><div id="a" style="nav-index:0;{BOX}" onkeydown="L('k'+document.currentEvent.keyCode);"/></body>"#
        )
    };
    let mut basic = a_page("", &body("basic"));
    basic.key(Key::Red);
    basic.key(Key::Up);
    assert_eq!(log(&mut basic), "k1,");
    let mut data = a_page("", &body("data-button"));
    data.key(Key::Red);
    data.key(Key::Up);
    assert_eq!(log(&mut data), "k22,");
}

#[test]
fn back_is_the_x_accesskey_and_digits_are_no_accesskeys() {
    let mut browser = a_page(
        "",
        &format!(
            r#"<body style="used-key-list:basic numeric-tuning;"><div id="a" style="nav-index:0;{BOX}" onkeydown="L('k'+document.currentEvent.keyCode);"/><div id="d" accesskey="1" style="{BOX}" onclick="L('d');"/><div id="x" accesskey="X" style="{BOX}" onclick="L('x');"/></body>"#
        ),
    );
    browser.key(Key::Digit(1));
    assert_eq!(log(&mut browser), "k6,");
    assert_eq!(focused(&mut browser).as_deref(), Some("a"));
    browser.key(Key::Back);
    assert_eq!(log(&mut browser), "k6,k19,x,");
    assert_eq!(focused(&mut browser).as_deref(), Some("x"));
}

#[test]
fn back_deletes_a_character_in_an_input_instead_of_the_x_accesskey() {
    let mut browser = a_page(
        "",
        &format!(
            r#"<body><input id="i" value="123" style="nav-index:0;{BOX}" onkeydown="L('k'+document.currentEvent.keyCode);"/><div id="x" accesskey="X" style="{BOX}" onclick="L('x');"/></body>"#
        ),
    );
    browser.key(Key::Back);
    assert_eq!(value_of(&mut browser, "i").as_deref(), Some("12"));
    assert_eq!(log(&mut browser), "k19,");
    browser.eval("document.getElementById('i').setAttribute('readonly', 'readonly');");
    browser.key(Key::Back);
    assert_eq!(value_of(&mut browser, "i").as_deref(), Some("12"));
}

#[test]
fn focus_moves_at_once_and_every_call_queues_its_own_events() {
    let mut browser = a_page(
        r#"<script><![CDATA[ function k(){ document.getElementById("a1").focus(); browser.Ureg[2] = document.currentFocus.id; document.getElementById("a2").focus(); } ]]></script>"#,
        &format!(
            r#"<body><div id="a" style="nav-index:0;{BOX}" onkeydown="k();" onblur="L('ba');"/><div id="a1" style="nav-index:1;{BOX}" onfocus="L('f1');" onblur="L('b1');"/><div id="a2" style="nav-index:2;{BOX}" onfocus="L('f2');"/></body>"#
        ),
    );
    browser.key(Key::Enter);
    assert_eq!(browser.registers().0[2], "a1");
    assert_eq!(log(&mut browser), "ba,f1,b1,f2,");
    assert_eq!(focused(&mut browser).as_deref(), Some("a2"));
}

#[test]
fn focus_does_not_move_to_a_disabled_or_hidden_element() {
    let mut browser = a_page(
        r#"<script><![CDATA[ document.getElementById("i").focus(); document.getElementById("h").focus(); browser.Ureg[2] = document.currentFocus.id; ]]></script>"#,
        &format!(
            r#"<body><div id="a" style="nav-index:0;{BOX}"/><input id="i" disabled="disabled" style="{BOX}" onfocus="L('i');"/><div id="h" style="visibility:hidden;{BOX}" onfocus="L('h');"/></body>"#
        ),
    );
    assert_eq!(browser.registers().0[2], "a");
    assert_eq!(log(&mut browser), "");
}

#[test]
fn an_accesskey_clicks_where_the_enter_keydown_left_the_focus() {
    let mut browser = a_page(
        "",
        &format!(
            r#"<body><div id="a" style="nav-index:0;{BOX}"/><div id="b" accesskey="R" style="{BOX}" onkeydown="L('kb'+document.currentEvent.keyCode); if (document.currentEvent.keyCode == 18) document.getElementById('c').focus();" onkeyup="L('ub'+document.currentEvent.keyCode);" onclick="L('cb');"/><div id="c" style="{BOX}" onclick="L('cc');" onkeyup="L('uc'+document.currentEvent.keyCode);"/></body>"#
        ),
    );
    browser.key(Key::Red);
    assert_eq!(log(&mut browser), "ub22,kb18,cc,uc18,");
    assert_eq!(focused(&mut browser).as_deref(), Some("c"));
}

#[test]
fn an_accesskey_on_an_anchor_follows_its_href() {
    let mut browser = a_browser_with(&[
        (
            "startup.bml",
            r#"<bml><body><p style="width:100px;height:20px;"><a id="go" href="next.bml" accesskey="B">go</a></p></body></bml>"#,
        ),
        ("next.bml", r#"<bml><body/></bml>"#),
    ]);
    browser.key(Key::Blue);
    assert_eq!(
        browser.host().page.as_ref().unwrap().name,
        "/40/0000/next.bml"
    );
}

#[test]
fn the_first_focus_fires_onfocus_after_the_global_code_and_before_onload() {
    let mut browser = a_page(
        r#"<script><![CDATA[ L("g"); browser.Ureg[2] = document.currentFocus.id; ]]></script>"#,
        &format!(
            r#"<body onload="L('l');"><div id="a" style="nav-index:0;{BOX}" onfocus="L('f');"/></body>"#
        ),
    );
    assert_eq!(log(&mut browser), "g,f,l,");
    assert_eq!(browser.registers().0[2], "a");
}

#[test]
fn the_current_event_of_global_code_and_timers_has_an_undefined_type_and_a_null_target() {
    let mut browser = a_page(
        r#"<script><![CDATA[ var e = document.currentEvent; browser.Ureg[2] = typeof e.type + ":" + (e.target === null); browser.setInterval("var t = document.currentEvent; browser.Ureg[3] = typeof t.type + ':' + (t.target === null);", 10, 1); ]]></script>"#,
        "<body/>",
    );
    browser.tick(100.0);
    assert_eq!(browser.registers().0[2], "undefined:true");
    assert_eq!(browser.registers().0[3], "undefined:true");
}

#[test]
fn a_timer_fired_beitem_fires_once_when_its_time_comes() {
    let mut browser = a_page(
        r#"<bevent><beitem id="p" type="TimerFired" time_mode="absolute" time_value="20000101000000" onoccur="L('p');" subscribe="subscribe"/><beitem id="f" type="TimerFired" time_mode="absolute" time_value="29991231235959" onoccur="L('f');" subscribe="subscribe"/><beitem id="n" type="TimerFired" time_mode="NPT" time_value="10000" onoccur="L('n'+document.currentEvent.type);" subscribe="subscribe"/></bevent>"#,
        "<body/>",
    );
    // 過ぎた時刻は文書を開いたときにすぐ。
    assert_eq!(log(&mut browser), "p,");
    browser.tick(0.0);
    browser.npt_reference(0x40, 90_000 * 5);
    assert_eq!(log(&mut browser), "p,");
    browser.tick(6000.0);
    browser.tick(7000.0);
    assert_eq!(log(&mut browser), "p,nTimerFired,");
    browser.eval("var p = document.getElementById('p'); p.subscribe = false; p.subscribe = true;");
    assert_eq!(log(&mut browser), "p,nTimerFired,p,");
}

#[test]
fn an_orig_absolute_timer_follows_the_broadcast_clock() {
    let mut browser = a_page(
        r#"<bevent><beitem id="o" type="TimerFired" time_mode="origAbsolute" time_value="20000101000010" onoccur="L('o');"/></bevent>"#,
        "<body/>",
    );
    // 2000-01-01 00:00:00 JST
    browser.set_clock(946_652_400);
    browser.eval("document.getElementById('o').subscribe = true;");
    browser.tick(0.0);
    assert_eq!(log(&mut browser), "");
    browser.set_clock(946_652_400 + 20);
    browser.tick(100.0);
    assert_eq!(log(&mut browser), "o,");
}

#[test]
fn data_event_changed_is_only_for_the_presented_component() {
    let mut browser = a_page(
        r#"<bevent><beitem id="d" type="DataEventChanged" onoccur="L('d'+document.currentEvent.status);" subscribe="subscribe"/></bevent>"#,
        "<body/>",
    );
    browser.data_event(0x50, 1);
    browser.data_event(0x50, 2);
    browser.data_event(0x40, 1);
    assert_eq!(log(&mut browser), "");
    browser.data_event(0x40, 2);
    assert_eq!(log(&mut browser), "d0,");
    // モジュールの無いカルーセルになったら status 1。
    browser.listed(0x40, vec![]);
    browser.data_event(0x40, 3);
    assert_eq!(log(&mut browser), "d0,d1,");
}

#[test]
fn beitem_message_ids_are_numbers() {
    let mut browser = a_page(
        r#"<bevent><beitem id="a" type="EventMessageFired" message_id="5" message_version="2" message_group_id="1"/><beitem id="b" type="EventMessageFired"/></bevent><script><![CDATA[ var a = document.getElementById("a"); var b = document.getElementById("b"); browser.Ureg[2] = [typeof a.messageId, a.messageId + 1, a.messageVersion, a.messageGroupId, b.messageId, b.messageVersion, b.messageGroupId, b.languageTag].join(":"); a.messageId = 7; browser.Ureg[3] = String(a.messageId + 1); ]]></script>"#,
        "<body/>",
    );
    assert_eq!(browser.registers().0[2], "number:6:2:1:255:255:0:0");
    assert_eq!(browser.registers().0[3], "8");
}

#[test]
fn npt_referred_fires_once_per_document_for_its_component() {
    let mut browser = a_browser_with(&[
        (
            "startup.bml",
            &format!(
                r#"<bml><head>{LOG}<bevent><beitem id="a" type="NPTReferred" onoccur="L('a');" subscribe="subscribe"/><beitem id="b" type="NPTReferred" es_ref="/50" onoccur="L('b');" subscribe="subscribe"/></bevent></head><body/></bml>"#
            ),
        ),
        (
            "next.bml",
            &format!(
                r#"<bml><head>{LOG}<bevent><beitem id="c" type="NPTReferred" onoccur="L('c');" subscribe="subscribe"/></bevent></head><body/></bml>"#
            ),
        ),
    ]);
    browser.npt_reference(0x50, 0);
    browser.npt_reference(0x50, 90);
    assert_eq!(log(&mut browser), "b,");
    browser.npt_reference(0x40, 0);
    assert_eq!(log(&mut browser), "b,a,");
    // 次の文書は、NPT が分かっていればすぐ受け取る。
    browser.eval("browser.launchDocument('next.bml');");
    assert_eq!(log(&mut browser), "b,a,c,");
}
