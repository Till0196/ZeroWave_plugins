// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 外から見る・渡す：診断の実行、レンダリング用の HTML、レジスターや不揮発メモリーの出し入れ、閉じると選局。

use super::*;

impl Browser {
    pub fn eval(&mut self, source: &str) {
        if self.host().page.is_none() {
            return;
        }
        let _ = self.run_script(source);
        self.settle_after_script();
        self.finish();
    }

    pub fn is_open(&mut self) -> bool {
        self.host().page.is_some()
    }

    /// `browser.sleep` で、そのときの文書を見せてから本当に待つ。無ければ待たずに、`Date` とタイマーを
    /// 待ち終わる時刻から進める。
    pub fn set_sleeper(&mut self, sleeper: Sleeper) {
        self.host().sleeper.0 = Some(sleeper);
    }

    /// 描くための見え方（`html` など）。スクリプトの途中では [`Showing`] が `Sleeper` に渡る。
    pub fn showing(&mut self) -> Showing<'_> {
        Showing(self.host())
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.host().requests)
    }

    /// `Ureg`（利用者）と `Greg`（局）のコピー。通信のアプリも同じものを見るので向こうへ渡す。
    pub fn registers(&mut self) -> (Vec<String>, Vec<String>) {
        let host = self.host();
        (host.ureg.clone(), host.greg.clone())
    }

    /// 通信のアプリが書いた `Ureg`/`Greg` を受け取る（局はここに戻り先を書く）。
    pub fn set_registers(&mut self, ureg: Vec<String>, greg: Vec<String>) {
        let host = self.host();
        for (slot, value) in host.ureg.iter_mut().zip(ureg) {
            *slot = value;
        }
        for (slot, value) in host.greg.iter_mut().zip(greg) {
            *slot = value;
        }
    }

    pub fn set_nvram(&mut self, nvram: BTreeMap<String, Vec<u8>>) {
        self.host().nvram = nvram;
    }

    pub fn set_zipcode(&mut self, zipcode: &str) {
        self.host().zipcode = zipcode.to_owned();
    }

    pub fn set_cas_id(&mut self, cas_id: &str) {
        self.host().cas_id = cas_id.to_owned();
    }

    pub fn nvram_if_changed(&mut self) -> Option<BTreeMap<String, Vec<u8>>> {
        let host = self.host();
        if !host.nvram_changed {
            return None;
        }
        host.nvram_changed = false;
        Some(host.nvram.clone())
    }

    pub fn set_wanted(&mut self, on: bool) {
        self.host().wanted = on;
        if on {
            self.try_start();
        } else {
            self.close();
        }
    }

    pub fn close(&mut self) {
        self.host().resources.forget_web();
        let host = self.host();
        host.page = None;
        host.queued.clear();
        host.data_button_pending = false;
        host.timers.clear();
        host.started = false;
        host.launch = None;
        host.waiting = None;
        host.waiting_module = None;
    }

    pub fn retune(&mut self) {
        self.host().wanted = false;
        self.close();
        let host = self.host();
        host.resources = Resources::new();
        host.entry = None;
        host.tables.clear();
        host.locked.clear();
        host.ait_url = None;
        host.root_certificates.clear();
        host.event = None;
        host.quit = false;
        // 持ち越すと `getNPT` が前の局から進めた値を返し、新しい局で `NPTReferred` が二度と来ない。
        host.npt = None;
        host.npt_events.clear();
        host.npt_components.clear();
        // 放送の識別子も忘れる（前の番号のままだと、カルーセルを分け合うサービスで前の行き先へ進む）。
        let shown = host.broadcast.caption_shown;
        host.broadcast = crate::runtime::Broadcast {
            caption_shown: shown,
            ..Default::default()
        };
        // `Ureg` は選局で空に戻す（TR-B14 第三分冊 8.1.15.1）。
        for slot in &mut host.ureg {
            slot.clear();
        }
        host.new_group = true;
    }
}
