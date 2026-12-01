// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 番組（EPG、選局連動、番組の時刻、選局）と字幕のインターフェース。

use super::*;

pub(super) fn epg_is_reserved(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let uri = string(args.first(), context);
    if !uri.starts_with("arib://") {
        return nan();
    }
    Ok(JsValue::from(0))
}

pub(super) fn tuning_linkage_source(
    _: &JsValue,
    _: &[JsValue],
    _: &mut Context,
) -> JsResult<JsValue> {
    Ok(js(""))
}

pub(super) fn tuning_linkage_type(
    _: &JsValue,
    _: &[JsValue],
    _: &mut Context,
) -> JsResult<JsValue> {
    Ok(JsValue::from(-1))
}

pub(super) fn check_access_info(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let uri = string(args.first(), context);
    if uri.is_empty() {
        return nan();
    }
    Ok(JsValue::from(0))
}

pub(super) fn program_relative_time(
    _: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let host = host(context);
    let Some(start) = host.broadcast.start else {
        return nan();
    };
    let now_ms =
        crate::runtime::clock::BmlClock::machine_millis() + host.stream_offset_ms.unwrap_or(0);
    let seconds = (now_ms / 1000 - start).max(0);
    Ok(JsValue::from(seconds as f64))
}

fn language_argument(args: &[JsValue], context: &mut Context) -> Option<u32> {
    let language = number(args.first(), context);
    (1.0..=8.0).contains(&language).then_some(language as u32)
}

pub(super) fn cc_display_status(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let Some(language) = language_argument(args, context) else {
        return nan();
    };
    let shown = u32::from(host(context).broadcast.caption_shown);
    Ok(JsValue::from(u32::from(shown != 0 && shown == language)))
}

pub(super) fn set_cc_display_status(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let Some(language) = language_argument(args, context) else {
        return nan();
    };
    let on = args.get(1).is_some_and(|v| v.to_boolean());
    host(context)
        .requests
        .push(Request::CaptionDisplay { language, on });
    Ok(JsValue::from(1))
}

/// その言語の字幕が放送に乗っているか。分かるのは第一言語だけ。
pub(super) fn cc_language_status(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let Some(language) = language_argument(args, context) else {
        return nan();
    };
    let carried = host(context).broadcast.captions;
    Ok(JsValue::from(u32::from(language == 1 && carried)))
}

pub(super) fn program_id(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let kind = number(args.first(), context) as u32;
    let broadcast = host(context).broadcast.clone();
    Ok(match kind {
        1 => js(&format!("0x{:04X}", broadcast.event)),
        2 => js(&format!("0x{:04X}", broadcast.service)),
        // 3 は original_network_id、4 は transport_stream_id（`browser.getProgramID`）。
        3 => js(&format!("0x{:04X}", broadcast.network)),
        4 => js(&format!("0x{:04X}", broadcast.transport)),
        // 6 は番組の参照、7 はサービスの参照、9 は network_id。
        // 5・8 の content_id は持たないので null。
        6 => js(&format!(
            "arib://{:04X}.{:04X}.{:04X}.{:04X}",
            broadcast.network, broadcast.transport, broadcast.service, broadcast.event
        )),
        7 => js(&format!(
            "arib://{:04X}.{:04X}.{:04X}",
            broadcast.network, broadcast.transport, broadcast.service
        )),
        9 => js(&format!("0x{:04X}", broadcast.network)),
        _ => JsValue::null(),
    })
}

pub(super) fn date_of(seconds: f64, context: &mut Context) -> JsResult<JsValue> {
    date_of_ms(seconds * 1000.0, context)
}

pub(super) fn date_of_ms(millis: f64, context: &mut Context) -> JsResult<JsValue> {
    let date = context.global_object().get(js_string!("Date"), context)?;
    let Some(date) = date.as_object() else {
        return Ok(JsValue::null());
    };
    let value = date.construct(&[JsValue::from(millis)], None, context)?;
    Ok(value.into())
}

/// `arib://` か `arib-dc://` の `onid.tsid.sid[;content_id][.eid][/tag]`（STD-B24 第二分冊 9.2.5・
/// 9.2.6・9.2.11）。`-1` の `onid`・`tsid`・`sid` はいま選んでいるもの（`None`）。`eid` に `-1` は無い。
struct Reference {
    service: [Option<u16>; 3],
    event: Option<u16>,
    tag: Option<u16>,
}

fn reference(text: &str) -> Option<Reference> {
    let rest = text
        .strip_prefix("arib://")
        .or_else(|| text.strip_prefix("arib-dc://"))?;
    let (authority, tag) = match rest.split_once('/') {
        Some((authority, tag)) => (authority, Some(tag)),
        None => (rest, None),
    };
    let (ids, event): (Vec<&str>, Option<&str>) = match authority.split_once(';') {
        Some((ids, after)) => (
            ids.split('.').collect(),
            after.split_once('.').map(|(_, event)| event),
        ),
        None => {
            let mut parts: Vec<&str> = authority.split('.').collect();
            let event = if parts.len() == 4 { parts.pop() } else { None };
            (parts, event)
        }
    };
    let [onid, tsid, sid] = ids[..] else {
        return None;
    };
    Some(Reference {
        service: [
            current_or_hex(onid, 4)?,
            current_or_hex(tsid, 4)?,
            current_or_hex(sid, 4)?,
        ],
        event: match event {
            Some(event) => Some(hex(event, 4)?),
            None => None,
        },
        tag: match tag {
            Some(tag) => current_or_hex(tag, 2)?,
            None => None,
        },
    })
}

/// `-1` なら `Some(None)`。
fn current_or_hex(text: &str, most: usize) -> Option<Option<u16>> {
    if text == "-1" {
        return Some(None);
    }
    hex(text, most).map(Some)
}

fn hex(text: &str, most: usize) -> Option<u16> {
    if text.is_empty() || text.len() > most || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(text, 16).ok()
}

struct Found {
    start: Option<i64>,
    duration: Option<u32>,
    present: bool,
}

/// 指定の番組。分かるのは、いまのサービスのいまと次の番組（EIT p/f）。番組はネットワークと
/// サービスで決まるので、ストリームは見ない。
fn event_of(broadcast: &Broadcast, reference: &Reference) -> Option<Found> {
    let event = reference.event?;
    let [network, _, service] = reference.service;
    if broadcast.service == 0
        || network.is_some_and(|id| id != broadcast.network)
        || service.is_some_and(|id| id != broadcast.service)
    {
        return None;
    }
    if event == broadcast.event {
        return Some(Found {
            start: broadcast.start,
            duration: broadcast.duration,
            present: true,
        });
    }
    let (id, start, duration, _) = broadcast.next.as_ref()?;
    (*id == event).then_some(Found {
        start: *start,
        duration: *duration,
        present: false,
    })
}

fn found(args: &[JsValue], context: &mut Context) -> Option<Found> {
    let text = string(args.first(), context);
    event_of(&host(context).broadcast, &reference(&text)?)
}

pub(super) fn event_start_time(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    match found(args, context).and_then(|found| found.start) {
        Some(start) => date_of(start as f64, context),
        None => Ok(JsValue::null()),
    }
}

pub(super) fn event_duration(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    match found(args, context).and_then(|found| found.duration) {
        Some(duration) if duration > 0 => Ok(JsValue::from(duration)),
        _ => nan(),
    }
}

/// 指定の番組がいま放送中か。時刻が分かれば開始から終わりまでの間か（いまの番組の EIT が
/// 届く前に次の番組が始まっても真）、分からなければいまの番組か。
pub(super) fn is_being_broadcast(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let Some(found) = found(args, context) else {
        return Ok(JsValue::from(false));
    };
    let on_air = match (found.start, found.duration) {
        (Some(start), Some(duration)) if duration > 0 => {
            let now = context.clock().system_time_millis();
            let start = start * 1000;
            start <= now && now < start + i64::from(duration) * 1000
        }
        _ => found.present,
    };
    Ok(JsValue::from(on_air))
}

/// `-1` をいま選んでいるもので埋めた `(onid, tsid, sid)`。
fn service_of(reference: &Reference, broadcast: &Broadcast) -> (u16, u16, u16) {
    let [network, transport, service] = reference.service;
    (
        network.unwrap_or(broadcast.network),
        transport.unwrap_or(broadcast.transport),
        service.unwrap_or(broadcast.service),
    )
}

/// 選局する。この後のスクリプトは実行しない（STD-B24 第二分冊 7.6.1）。
pub(super) fn epg_tune(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let text = string(args.first(), context);
    let Some(reference) = reference(&text) else {
        return nan();
    };
    tune(&reference, context)
}

fn tune(reference: &Reference, context: &mut Context) -> JsResult<JsValue> {
    let host = host(context);
    let (network, transport, service) = service_of(reference, &host.broadcast);
    host.requests.push(Request::Tune {
        network,
        transport,
        service,
    });
    Err(leaving())
}

/// データのコンポーネントを選ぶ（EPG.Basic2）。いまのサービスならそのコンポーネントの文書を開き、
/// ほかのサービスなら選局する。コンポーネントが無ければ 0x40。この後のスクリプトは実行しない。
pub(super) fn epg_tune_to_component(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let text = string(args.first(), context);
    let Some(reference) = reference(&text) else {
        return nan();
    };
    let host = host(context);
    let broadcast = &host.broadcast;
    if service_of(&reference, broadcast)
        != (broadcast.network, broadcast.transport, broadcast.service)
    {
        return tune(&reference, context);
    }
    host.switch_to = Some(reference.tag.unwrap_or(0x40));
    Err(leaving())
}
