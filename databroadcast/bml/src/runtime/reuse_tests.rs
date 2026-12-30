// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 作った物の使い回し（HTML、スクリプト、要素のオブジェクト）が古い物を見せないこと。

use std::rc::Rc;

use super::tests::a_browser_with;

const PAGE: &str = r#"<bml><head><script>
var n = 0;
function add(){ n = n + 1; document.getElementById("p").firstChild.data = "n" + n; }
</script></head><body><p id="p" class="a" style="left:0px;top:0px;width:100px;height:24px;">x</p>
<p id="q" style="left:0px;top:30px;width:50px;height:24px;">y</p></body></bml>"#;

#[test]
fn the_page_is_made_again_only_after_a_change() {
    let mut browser = a_browser_with(&[("startup.bml", PAGE)]);
    let first = browser.showing().html().unwrap();
    browser.tick(100.0);
    assert!(Rc::ptr_eq(&first, &browser.showing().html().unwrap()));
    browser.eval("add();");
    let second = browser.showing().html().unwrap();
    assert!(second.markup.contains("n1"));
    // 同じ文をもう一度実行しても、覚えた結果でなく実行し直す。
    browser.eval("add();");
    assert!(browser.showing().html().unwrap().markup.contains("n2"));
}

#[test]
fn a_style_reads_back_what_was_just_written() {
    let mut browser = a_browser_with(&[("startup.bml", PAGE)]);
    browser.eval(
        r#"var p = document.getElementById("p"), q = document.getElementById("q");
        p.normalStyle.left = "7px"; q.normalStyle.left = "9px";
        var s = p.normalStyle; s.left = "8px";
        browser.Ureg[1] = p.normalStyle.left + "," + q.normalStyle.left + "," + q.normalStyle.width + "," + p.className + "," + q.id;"#,
    );
    assert_eq!(browser.host().ureg[1], "8px,9px,50px,a,q");
}

#[test]
fn scripts_beside_the_open_document_are_prepared() {
    let mut browser = a_browser_with(&[
        ("startup.bml", PAGE),
        (
            "next.bml",
            r#"<bml><head><script>var next = 1 + 2;</script></head><body></body></bml>"#,
        ),
    ]);
    assert!(!browser.scripts.has("var next = 1 + 2;"));
    browser.tick(100.0);
    assert!(browser.scripts.has("var next = 1 + 2;"));
}

#[test]
fn a_module_matters_only_when_it_holds_a_picture_of_the_page() {
    let mut browser = a_browser_with(&[(
        "startup.bml",
        r#"<bml><body><object id="o" type="image/X-arib-png" data="/40/0002/a.png" style="left:0px;top:0px;width:10px;height:10px;"/></body></bml>"#,
    )]);
    let html = browser.showing().html().unwrap();
    assert!(browser.showing().uses_module(&html, 0x40, 2));
    assert!(!browser.showing().uses_module(&html, 0x40, 3));
}
