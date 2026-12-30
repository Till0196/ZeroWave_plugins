// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 描くための見え方。`Browser` の外からと、スクリプトの途中（`browser.sleep`）で同じ物を使う。

use std::rc::Rc;

use crate::document::layout::{self, Laid};
use crate::media::clut::Clut;
use crate::resource::File;

use super::*;

/// いまの文書を描くのに要るもの。[`Browser::showing`] か、`browser.sleep` の [`Sleeper`] で受け取る。
pub struct Showing<'a>(pub(crate) &'a mut Host);

impl std::fmt::Debug for Showing<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Showing")
    }
}

/// `browser.sleep` が呼ばれたら、そのときの文書を見せてから `ms` ミリ秒待つ（[`Browser::set_sleeper`]）。
/// 打ち切られたら偽。
pub type Sleeper = Box<dyn FnMut(&mut Showing<'_>, u32) -> bool>;

#[derive(Default)]
pub(crate) struct Sleeping(pub Option<Sleeper>);

impl std::fmt::Debug for Sleeping {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(if self.0.is_some() { "Sleeper" } else { "None" })
    }
}

impl<'a> Showing<'a> {
    pub(crate) fn into_laid(mut self) -> &'a Laid {
        self.lay_out();
        static EMPTY: std::sync::LazyLock<Laid> = std::sync::LazyLock::new(Laid::default);
        let host: &'a Host = self.0;
        match &host.page {
            Some(page) => &page.laid,
            None => &EMPTY,
        }
    }
}

impl Showing<'_> {
    pub fn html(&mut self) -> Option<Rc<crate::document::html::Html>> {
        self.lay_out();
        self.measure_pictures();
        let page = self.0.page.as_mut()?;
        let offsets: BTreeMap<NodeId, f32> = page
            .marquees
            .iter()
            .map(|(id, state)| (*id, state.offset))
            .collect();
        let frames: BTreeMap<NodeId, usize> = page
            .animations
            .iter()
            .map(|(id, (frame, _))| (*id, *frame))
            .collect();
        if let Some(shown) = &page.shown
            && shown.offsets == offsets
            && shown.frames == frames
            && shown.pictures == page.sizes.len()
        {
            return Some(Rc::clone(&shown.html));
        }
        let html = Rc::new(crate::document::html::render(
            &crate::document::html::Scene {
                document: &page.document,
                styles: &page.styles,
                clut: &page.clut,
                marquees: &offsets,
                frames: &frames,
                drcs: &page.drcs,
                sizes: &page.sizes,
            },
        ));
        page.shown = Some(Shown {
            offsets,
            frames,
            pictures: page.sizes.len(),
            html: Rc::clone(&html),
        });
        Some(html)
    }

    pub(crate) fn restyle(&mut self) {
        if let Some(page) = &mut self.0.page {
            page.restyle();
        }
    }

    fn lay_out(&mut self) {
        if self.0.page.as_ref().is_some_and(|page| page.dirty) {
            self.restyle();
            let page = self.0.page.as_mut().unwrap();
            page.laid = layout::lay_out(&page.document, &page.styles, &page.clut);
            page.dirty = false;
        }
    }

    /// 文書が参照する画像（body の背景画像も）の大きさを、まだ読んでいない物のみ読む（画像は伸ばさず画像の大きさで置くので）。
    fn measure_pictures(&mut self) {
        let host = &mut *self.0;
        let Some(page) = host.page.as_mut() else {
            return;
        };
        let changes = host.resources.changes();
        if page.measured == Some(changes) {
            return;
        }
        page.measured = Some(changes);
        let mut names = Vec::new();
        for id in page.document.elements() {
            let Some(element) = page.document.element(id) else {
                continue;
            };
            let name = match element.name.as_str() {
                "object"
                    if element
                        .attribute("type")
                        .is_some_and(|kind| kind.to_ascii_lowercase().starts_with("image/")) =>
                {
                    element.attribute("data")
                }
                "img" => element.attribute("src"),
                _ => None,
            };
            if let Some(name) = name
                && !name.is_empty()
                && !page.sizes.contains_key(name)
            {
                names.push(name.to_owned());
            }
        }
        if let Some(body) = page.document.first_named("body")
            && let Some(name) = page
                .styles
                .get(body.0)
                .and_then(|style| style.background_image.as_deref())
            && !page.sizes.contains_key(name)
        {
            names.push(name.to_owned());
        }
        for name in names {
            if let Some(file) = host.resources.get(&page.name, &name)
                && let Some(size) = crate::document::html::picture_size(&file.body)
            {
                page.sizes.insert(name, size);
            }
        }
    }

    pub fn invisible(&mut self) -> bool {
        self.0.page.as_ref().is_none_or(|page| {
            page.document.first_named("body").is_none_or(|body| {
                page.document
                    .element(body)
                    .is_some_and(|element| element.attribute("invisible") == Some("invisible"))
            })
        })
    }

    /// いまの文書が取るキーの組（`used-key-list`）。受像機は無い組のキーを自分で使う
    /// （数字は選局に。TR-B14 第二分冊 2.1.10）。文書が無いか `none` なら空。
    pub fn used_keys(&mut self) -> Vec<String> {
        let Some(page) = &self.0.page else {
            return Vec::new();
        };
        let used = page
            .document
            .first_named("body")
            .map(|body| page.styles[body.0].used_key_list.clone())
            .unwrap_or_default();
        if used.first().is_some_and(|first| first == "none") {
            return Vec::new();
        }
        used
    }

    /// 開こうとした文書（かそのテーブル）がまだ届かず待っているか。
    pub fn waiting(&mut self) -> bool {
        self.0.waiting.is_some()
    }

    pub fn uses_module(
        &self,
        html: &crate::document::html::Html,
        component: u16,
        module: u16,
    ) -> bool {
        let base = self.0.page.as_ref().map_or("", |page| page.name.as_str());
        html.images.iter().any(|name| {
            Resources::locate(base, name)
                .is_some_and(|at| (at.component, at.module) == (component, module))
        })
    }

    pub fn clut(&mut self) -> Clut {
        self.0
            .page
            .as_ref()
            .map_or_else(Clut::default, |page| page.clut.clone())
    }

    pub fn file(&mut self, name: &str) -> Option<File> {
        let base = self
            .0
            .page
            .as_ref()
            .map_or(String::new(), |p| p.name.clone());
        self.0.resources.get(&base, name)
    }
}
