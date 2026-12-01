// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 文書の起動・読み直し・終わり、モジュールのロック、放送中かの問い合わせ。

use super::*;

pub(super) fn launch_document(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let name = string(args.first(), context);
    let host = host(context);
    // 文書の中の場所（`#body`）へは読み直さずフォーカスを移す（読み直すと onload が繰り返す文書がある）。
    if let Some(fragment) = name.strip_prefix('#') {
        host.fragment = Some(fragment.to_owned());
        return Ok(JsValue::from(0));
    }
    let base = host.page.as_ref().map_or(String::new(), |p| p.name.clone());
    if Resources::locate(&base, &name).is_none() {
        return nan();
    }
    // 届いていなくても離れる: 開くほうが待つ（`Browser::launch`）。
    host.launch = Some(name);
    Err(leaving())
}

pub(super) fn reload_document(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let host = host(context);
    let Some(name) = host.page.as_ref().map(|p| p.name.clone()) else {
        return nan();
    };
    host.launch = Some(name);
    Err(leaving())
}

pub(super) fn quit_document(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let host = host(context);
    host.quit = true;
    Err(leaving())
}

/// `getActiveDocument()`。通信の文書はスキームとホストを除いたパス（TR-B14 第三分冊）。
pub(super) fn active_document(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let name = host(context).page.as_ref().map(|p| p.name.clone());
    Ok(name.map_or(JsValue::null(), |name| {
        if let Some(url) = crate::resource::net::parse_url(&name) {
            js(&url.path)
        } else {
            js(&name)
        }
    }))
}

pub(super) fn lock_module(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    lock_module_with(args, context, false)
}

pub(super) fn lock_module_ex(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    lock_module_with(args, context, true)
}

/// `lockModuleOnMemory` と `Ex`（STD-B24 第二分冊 (2/2) 付属 2 7.6.8、TR-B14 第二分冊 5.12.6.9）。
/// 一覧（DII）に無いモジュールは、無印なら −1 を返し、Ex なら 1 を返して status −2 の `ModuleLocked`。
/// 一覧がまだなら来てから決める。もう一方の関数でロックしたモジュールは NaN。
fn lock_module_with(args: &[JsValue], context: &mut Context, ex: bool) -> JsResult<JsValue> {
    let name = string(args.first(), context);
    let host = host(context);
    let base = host.page.as_ref().map_or(String::new(), |p| p.name.clone());
    let Some(located) = Resources::locate(&base, &name) else {
        return nan();
    };
    let key = (located.component, located.module);
    if ex {
        // Ex で取れるのは component_tag 0x40・0x50・0x60 の ES だけ（TR-B14 第二分冊 5.12.6.9 (6)）。
        if !crate::runtime::profile::is_c() && !matches!(key.0, 0x40 | 0x50 | 0x60) {
            return nan();
        }
        if host.resources.knows_components() && !host.resources.has_component(key.0) {
            return Ok(JsValue::from(-3));
        }
    }
    let missing = host.resources.has_listing(key.0) && !host.resources.is_listed(key.0, key.1);
    match host.locked.iter().find(|lock| lock.key == key) {
        Some(lock) if lock.ex != ex => return nan(),
        Some(_) => {}
        None if missing && !ex => return Ok(JsValue::from(-1)),
        None => host.locked.push(crate::runtime::Lock { key, ex }),
    }
    if host.resources.has_module(key.0, key.1) {
        host.pending_locked.push((name, 0));
    } else if missing {
        host.pending_locked.push((name, if ex { -2 } else { -1 }));
    }
    Ok(JsValue::from(1))
}

pub(super) fn unlock_module(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    unlock_module_with(args, context, false)
}

pub(super) fn unlock_module_ex(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    unlock_module_with(args, context, true)
}

/// ロックしていない・もう一方の関数でロックしたモジュールは外せない（NaN）。
fn unlock_module_with(args: &[JsValue], context: &mut Context, ex: bool) -> JsResult<JsValue> {
    let name = string(args.first(), context);
    let host = host(context);
    let base = host.page.as_ref().map_or(String::new(), |p| p.name.clone());
    let Some(located) = Resources::locate(&base, &name) else {
        return nan();
    };
    let key = (located.component, located.module);
    let Some(at) = host
        .locked
        .iter()
        .position(|lock| lock.key == key && lock.ex == ex)
    else {
        return nan();
    };
    host.locked.remove(at);
    Ok(JsValue::from(1))
}

pub(super) fn unlock_all_modules(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    host(context).locked.clear();
    Ok(JsValue::from(1))
}

/// `getLockedModuleInfo()`：`[名前, ロックの種類（1 無印、2 Ex）, 状態（1 揃った、2 まだ）]` の並び。
pub(super) fn locked_module_info(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let host = host(context);
    let locked: Vec<(crate::runtime::Lock, bool)> = host
        .locked
        .iter()
        .map(|lock| (*lock, host.resources.has_module(lock.key.0, lock.key.1)))
        .collect();
    let rows: Vec<JsValue> = locked
        .into_iter()
        .map(|(lock, arrived)| {
            let (component, module) = lock.key;
            let name = format!("/{component:02X}/{module:04X}");
            let items = [
                js(&name),
                JsValue::from(if lock.ex { 2 } else { 1 }),
                JsValue::from(if arrived { 1 } else { 2 }),
            ];
            JsArray::from_iter(items, context).into()
        })
        .collect();
    Ok(JsArray::from_iter(rows, context).into())
}

/// `arib://onid.tsid.sid.eid`（STD-B24 第二分冊 (2/2) 付属 2 9.2.6、-1 はいま選んでいるもの）が
/// いまの番組なら真。ほかのサービスの番組は EIT を持たないので偽。
pub(super) fn is_being_broadcast(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let reference = string(args.first(), context);
    let broadcast = &host(context).broadcast;
    let current = [
        broadcast.network,
        broadcast.transport,
        broadcast.service,
        broadcast.event,
    ];
    let Some(rest) = reference.strip_prefix("arib://") else {
        return Ok(JsValue::from(false));
    };
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 4 || broadcast.service == 0 || broadcast.event == 0 {
        return Ok(JsValue::from(false));
    }
    let same = parts.iter().zip(current).all(|(part, now)| {
        *part == "-1"
            || u16::from_str_radix(part.trim_start_matches("0x").trim_start_matches("0X"), 16)
                .is_ok_and(|id| id == now)
    });
    Ok(JsValue::from(same))
}

pub(super) fn free_memory(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(10 * 1024 * 1024))
}
