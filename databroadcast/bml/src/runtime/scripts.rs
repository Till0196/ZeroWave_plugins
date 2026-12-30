// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 書き換えたスクリプトと、読んだスクリプトの使い回し。タイマーやキーの handler は同じ文を何度も実行する。

use std::collections::HashMap;
use std::rc::Rc;

use boa_engine::{Context, JsResult, JsValue, Script, Source};

use crate::document::dom;
use crate::media::text;
use crate::resource::{Resources, WEB};

/// 覚えておく元の文の長さと数の上限（数を埋め込んだ handler を作り続ける文書がある）。
const MOST_BYTES: usize = 2 << 20;
const MOST_SCRIPTS: usize = 512;

#[derive(Default)]
pub(super) struct Scripts {
    rewritten: HashMap<String, Rc<str>>,
    written_bytes: usize,
    /// 大域のオブジェクトに結びつくので、文書を開くたびに捨てる。
    parsed: HashMap<String, Script>,
    ahead: Ahead,
}

/// いまの文書と同じモジュールの文書のスクリプト。次に開くのはたいていこの中なので、手の空いた tick に
/// 一つずつ書き換えておく。
#[derive(Default)]
struct Ahead {
    opened: Option<(String, Option<u8>)>,
    documents: Vec<String>,
    scripts: Vec<String>,
}

impl Scripts {
    pub(super) fn rewritten(&mut self, written: &str) -> Rc<str> {
        if let Some(source) = self.rewritten.get(written) {
            return Rc::clone(source);
        }
        let source: Rc<str> = super::script::rewrite_declaring(written).into();
        if self.written_bytes + written.len() > MOST_BYTES || self.rewritten.len() >= MOST_SCRIPTS {
            self.rewritten.clear();
            self.parsed.clear();
            self.written_bytes = 0;
        }
        self.written_bytes += written.len();
        self.rewritten
            .insert(written.to_owned(), Rc::clone(&source));
        source
    }

    pub(super) fn has(&self, written: &str) -> bool {
        self.rewritten.contains_key(written)
    }

    pub(super) fn eval(
        &mut self,
        written: &str,
        source: &str,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        if let Some(script) = self.parsed.get(written) {
            return script.evaluate(context);
        }
        let script = Script::parse(Source::from_bytes(source), None, context)?;
        self.parsed.insert(written.to_owned(), script.clone());
        script.evaluate(context)
    }

    pub(super) fn forget_parsed(&mut self) {
        self.parsed.clear();
    }

    pub(super) fn prepare_next(&mut self, page: &str, resources: &Resources) {
        let version = Resources::locate("", page)
            .and_then(|at| resources.module(at.component, at.module))
            .map(|module| module.version);
        let ahead = &mut self.ahead;
        if ahead
            .opened
            .as_ref()
            .is_none_or(|(name, at)| name != page || *at != version)
        {
            *ahead = Ahead {
                opened: Some((page.to_owned(), version)),
                documents: resources.documents_beside(page),
                scripts: Vec::new(),
            };
        }
        if ahead.scripts.is_empty()
            && let Some(name) = ahead.documents.pop()
        {
            ahead.scripts = scripts_of(&name, resources);
        }
        while let Some(script) = self.ahead.scripts.pop() {
            if !self.has(&script) {
                self.rewritten(&script);
                return;
            }
        }
    }
}

fn scripts_of(name: &str, resources: &Resources) -> Vec<String> {
    let Some(file) = resources.get("", name) else {
        return Vec::new();
    };
    let document = dom::parse(&text::decode(&file.body));
    let read = |src: &str| {
        // 通信の物は、読もうとすると取りに行って待つ。
        Resources::locate(name, src).filter(|at| at.component != WEB)?;
        Some(text::decode(&resources.get(name, src)?.body))
    };
    document
        .elements()
        .filter_map(|id| Some((id, document.element(id)?)))
        .filter(|(_, element)| element.name == "script")
        .filter_map(|(id, element)| match element.attribute("src") {
            Some(src) => read(src),
            None => Some(document.text_of(id)),
        })
        .collect()
}
