// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! CSS・文字の表示のテスト（固定値、初期値、`:active`、制御符号）。

use super::tests::a_browser_with;
use super::*;

fn style_of(browser: &mut Browser, id: &str) -> crate::document::style::Style {
    browser.laid();
    let page = browser.host().page.as_ref().unwrap();
    let node = page.document.by_id(id).unwrap();
    page.styles[node.0].clone()
}

#[test]
fn the_enter_key_makes_the_focused_element_active_until_it_is_let_go() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><style><![CDATA[ p:focus{color-index:3} p:active{color-index:4} ]]></style><script><![CDATA[ function init(){ var a = document.getElementById("a"); a.activeStyle.backgroundColorIndex = "5"; a.focus(); } ]]></script></head><body onload="init();"><p id="a" style="left:0px;top:0px;width:100px;height:30px;nav-index:0" onkeydown="browser.Ureg[0] = 'down';">x</p></body></bml>"#,
    )]);
    assert_eq!(style_of(&mut browser, "a").colour, 3);
    browser.key(Key::Enter);
    assert_eq!(browser.host().ureg[0], "down");
    let pressed = style_of(&mut browser, "a");
    assert_eq!(pressed.colour, 4);
    assert_eq!(pressed.background, 5);
    // 時間が経っても、離すまでは `:active` のまま。
    browser.tick(10_000.0);
    assert_eq!(style_of(&mut browser, "a").colour, 4);
    browser.key_up(Key::Enter);
    let released = style_of(&mut browser, "a");
    assert_eq!(released.colour, 3);
    assert_eq!(released.background, 8);
}

#[test]
fn an_element_hidden_by_its_active_style_loses_the_focus() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><style><![CDATA[ p:active{visibility:hidden} ]]></style></head><body onload="document.getElementById('a').focus();"><p id="a" style="left:0px;top:0px;width:100px;height:30px;nav-index:0" onblur="browser.Ureg[1] = 'blurred';">x</p></body></bml>"#,
    )]);
    browser.key(Key::Enter);
    assert_eq!(browser.host().ureg[1], "blurred");
    assert_eq!(browser.host().page.as_ref().unwrap().focus, None);
}

#[test]
fn scripts_read_fixed_and_initial_values() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><head><script><![CDATA[ function init(){ var b = document.getElementById("b"); var p = document.getElementById("p"); var s = document.getElementById("s"); b.normalStyle.visibility = "hidden"; s.normalStyle.letterSpacing = "20px"; p.normalStyle.zIndex = "5"; browser.Ureg[2] = b.normalStyle.visibility; browser.Ureg[3] = s.normalStyle.letterSpacing; browser.Ureg[4] = p.normalStyle.zIndex; browser.Ureg[5] = b.normalStyle.backgroundColorIndex; browser.Ureg[6] = p.normalStyle.grayscaleColorIndex; browser.Ureg[7] = p.normalStyle.colorIndex; } ]]></script></head><body id="b" onload="init();"><p id="p" style="left:0px;top:0px;width:100px;height:30px;letter-spacing:4px">ab<span id="s" style="letter-spacing:20px">cd</span></p></body></bml>"#,
    )]);
    let ureg = &browser.host().ureg;
    assert_eq!(ureg[2], "visible");
    assert_eq!(ureg[3], "4px");
    assert_eq!(ureg[4], "auto");
    assert_eq!(ureg[5], "0");
    assert_eq!(ureg[6], "30 15");
    assert_eq!(ureg[7], "0");
    assert_eq!(
        style_of(&mut browser, "b").visibility,
        crate::document::style::Visibility::Visible
    );
}

#[test]
fn line_breaks_in_the_document_are_not_in_the_text() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        "<bml><body onload=\"browser.Ureg[8] = String(document.getElementById('p').firstChild.data.length);\"><p id=\"p\" style=\"width:300px;height:100px\">\n  天気\n  ニュース\n</p></body></bml>",
    )]);
    assert_eq!(browser.host().ureg[8], "6");
}
