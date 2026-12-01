// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! 日付（`Date` の文字列、時計の種類、日付の足し引き）とタイマー、乱数。

use super::*;

/// BML の `Date.toString()` は日本標準時の `YYYY-MM-DDThh:mm:ss`。`length != 19` で時計のずれを確かめる
/// 起動文書がある。`toUTCString` も同じ形で UTC。
fn date_millis(this: &JsValue, context: &mut Context) -> Option<f64> {
    let object = this.as_object()?.clone();
    let date = boa_engine::object::builtins::JsDate::from_object(object).ok()?;
    date.get_time(context).ok()?.as_number()
}

fn date_string(this: &JsValue, context: &mut Context, offset: i32) -> JsResult<JsValue> {
    match date_millis(this, context) {
        Some(ms) if ms.is_finite() => Ok(js(&crate::runtime::clock::civil(ms, offset).bml())),
        _ => Ok(js("Invalid Date")),
    }
}

pub(super) fn date_to_string(
    this: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    date_string(this, context, crate::runtime::clock::JST_OFFSET_SECONDS)
}

pub(super) fn date_to_utc_string(
    this: &JsValue,
    _: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    date_string(this, context, 0)
}

pub(super) fn set_interval(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let handler = string(args.first(), context);
    let interval = number(args.get(1), context);
    let times = number(args.get(2), context);
    if !interval.is_finite() || interval < 0.0 {
        return nan();
    }
    let times = if times.is_finite() && times > 0.0 {
        Some(times as u32)
    } else {
        None
    };
    let id = host(context).set_timer(handler, interval, times);
    Ok(JsValue::from(id))
}

pub(super) fn set_timeout(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let handler = string(args.first(), context);
    let interval = number(args.get(1), context);
    if !interval.is_finite() || interval < 0.0 {
        return nan();
    }
    let id = host(context).set_timer(handler, interval, Some(1));
    Ok(JsValue::from(id))
}

/// 失敗（無い・止まっていない・止まっている）は NaN（STD-B24 第二分冊 (2/2) 付属 2 7.6.10）。
fn one_or_nan(done: bool) -> JsResult<JsValue> {
    if done { Ok(JsValue::from(1)) } else { nan() }
}

pub(super) fn clear_timer(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let id = number(args.first(), context);
    one_or_nan(id.is_finite() && host(context).clear_timer(id as u32))
}

pub(super) fn pause_timer(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let id = number(args.first(), context);
    one_or_nan(id.is_finite() && host(context).pause_timer(id as u32, true))
}

pub(super) fn resume_timer(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let id = number(args.first(), context);
    one_or_nan(id.is_finite() && host(context).pause_timer(id as u32, false))
}

/// 待てるなら（[`crate::runtime::Sleeper`]）、そのときの文書を見せてから本当に待つ。待てなければ
/// スクリプトはそのまま続け、`Date` は待ち終わる時刻から進め、タイマーは待つ分だけ遅らせる。
pub(super) fn sleep(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let interval = number(args.first(), context);
    if !interval.is_finite() || interval < 0.0 {
        return nan();
    }
    let host = host(context);
    if let Some(mut sleeper) = host.sleeper.0.take() {
        let slept = sleeper(&mut crate::runtime::Showing(host), interval as u32);
        host.sleeper.0 = Some(sleeper);
        return one_or_nan(slept);
    }
    host.clock.hold_for(interval as i64);
    host.now_ms += interval;
    for timer in &mut host.timers {
        timer.next_at += interval;
    }
    Ok(JsValue::from(1))
}

pub(super) fn random(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let most = number(args.first(), context);
    if !most.is_finite() || most < 1.0 {
        return nan();
    }
    let host = host(context);
    host.seed = host
        .seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let value = (host.seed >> 33) % (most as u64).max(1);
    Ok(JsValue::from(value as f64 + 1.0))
}

/// 0 で受像機の時計、1 で放送の時刻（TOT）。文書は両方の差で録画の再生を見分ける。
pub(super) fn set_date_mode(
    _: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let mode = number(args.first(), context);
    if mode != 0.0 && mode != 1.0 {
        return nan();
    }
    let host = host(context);
    host.date_mode = mode as u32;
    host.apply_date_mode();
    Ok(JsValue::from(1))
}

fn date_ms(value: Option<&JsValue>, context: &mut Context) -> Option<i64> {
    date_millis(value?, context)
        .filter(|ms| ms.is_finite())
        .map(|ms| ms as i64)
}

/// 単位の一つ分のミリ秒。単位の外は零（ミリ秒）として扱う（STD-B24 第二分冊 (2/2) 付属 2 7.6.14）。
fn unit_ms(unit: f64) -> i64 {
    match unit as u32 {
        1 => 1000,
        2 => 60_000,
        3 => 3_600_000,
        4 => 86_400_000,
        5 => 604_800_000,
        _ => 1,
    }
}

/// 整数のミリ秒で引き、端数は切り捨てる（秒に直してから割ると 1 ミリ秒ずれる）。
pub(super) fn sub_date(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let (Some(target), Some(base)) = (
        date_ms(args.first(), context),
        date_ms(args.get(1), context),
    ) else {
        return nan();
    };
    let unit = number(args.get(2), context);
    let result = (target - base) / unit_ms(unit);
    match i32::try_from(result) {
        Ok(result) => Ok(JsValue::from(result)),
        Err(_) => nan(),
    }
}

pub(super) fn add_date(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let Some(base) = date_ms(args.first(), context) else {
        return nan();
    };
    let amount = number(args.get(1), context);
    if amount.is_nan() {
        return Ok(args.first().cloned().unwrap_or_default());
    }
    let unit = number(args.get(2), context);
    date_of_ms(base as f64 + amount * unit_ms(unit) as f64, context)
}
