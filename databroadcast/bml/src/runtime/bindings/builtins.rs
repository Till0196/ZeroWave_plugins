// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! ECMAScript の組み込みを BML の方言に合わせる（STD-B24 第二分冊 (2/2) 付属 2 A2-5.4）。
//! 数への変換、文字列の大小、`typeof`、運用しない組み込みを消すこと、`Date()` と
//! `Function.prototype.toString` の形。

use boa_engine::JsSymbol;
use boa_engine::property::PropertyDescriptor;
use boa_engine::value::PreferredType;

use super::*;

const HOST: &str = "hostobject";

/// ホストオブジェクト（DOM、`browser`、`Ureg`・`Greg`）の印。`typeof` は "hostobject"、
/// [[Class]] も "hostobject"（A2-5.4.4.2）。
pub(super) fn mark_host(object: &mut ObjectInitializer<'_>) {
    object.property(
        JsSymbol::to_string_tag(),
        js_string!("hostobject"),
        Attribute::CONFIGURABLE,
    );
}

fn is_host(value: &JsValue, context: &mut Context) -> bool {
    value.as_object().is_some_and(|object| {
        object
            .get(JsSymbol::to_string_tag(), context)
            .ok()
            .and_then(|tag| tag.as_string())
            .is_some_and(|tag| tag.to_std_string_escaped() == HOST)
    })
}

/// 文字列から数へ。符号と `0x` の十六進か十進の整数部を読み、小数部と指数部は読み飛ばす
/// （"2.5" は 2、"1e3" は 1）。ほかの文字が続けば NaN で、"Infinity" も NaN（A2-5.4.3.1）。
pub(super) fn number_of_text(text: &str) -> f64 {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if text.is_empty() {
        return 0.0;
    }
    let (negative, rest) = match text.as_bytes()[0] {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let value = if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return f64::NAN;
        }
        hex.chars()
            .filter_map(|c| c.to_digit(16))
            .fold(0.0, |n, d| n * 16.0 + f64::from(d))
    } else {
        let bytes = rest.as_bytes();
        let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return f64::NAN;
        }
        let mut at = digits;
        if bytes.get(at) == Some(&b'.') {
            at += 1;
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            at += 1;
            if matches!(bytes.get(at), Some(b'+' | b'-')) {
                at += 1;
            }
            let from = at;
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            if at == from {
                return f64::NAN;
            }
        }
        if at != bytes.len() {
            return f64::NAN;
        }
        bytes[..digits]
            .iter()
            .fold(0.0, |n, b| n * 10.0 + f64::from(b - b'0'))
    };
    if negative { -value } else { value }
}

pub(super) fn number_of(value: &JsValue, context: &mut Context) -> JsResult<f64> {
    if let Some(text) = value.as_string() {
        return Ok(number_of_text(&text.to_std_string_escaped()));
    }
    if value.is_object() {
        let primitive = value.to_primitive(context, PreferredType::Number)?;
        return number_of(&primitive, context);
    }
    value.to_number(context)
}

/// 文字列の EUC-JP のバイト列。大小はこれを `strcmp` のように比べる（A2-5.4.2.1）。
/// EUC-JP に無い文字は、どの文字よりも後ろに置く。
fn euc_bytes(text: &JsString) -> Vec<u8> {
    let mut out = Vec::new();
    for c in text.to_std_string_escaped().chars() {
        match text::euc_code(c) {
            Some(code) if code < 0x100 => out.push(code as u8),
            Some(code) => out.extend([(code >> 8) as u8, code as u8]),
            None => {
                out.push(0xff);
                out.extend((c as u32).to_be_bytes());
            }
        }
    }
    out
}

fn relation(
    args: &[JsValue],
    context: &mut Context,
    holds: fn(std::cmp::Ordering) -> bool,
) -> JsResult<JsValue> {
    let a = args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_primitive(context, PreferredType::Number)?;
    let b = args
        .get(1)
        .cloned()
        .unwrap_or_default()
        .to_primitive(context, PreferredType::Number)?;
    if let (Some(a), Some(b)) = (a.as_string(), b.as_string()) {
        return Ok(JsValue::from(holds(euc_bytes(&a).cmp(&euc_bytes(&b)))));
    }
    let (a, b) = (number_of(&a, context)?, number_of(&b, context)?);
    Ok(JsValue::from(a.partial_cmp(&b).is_some_and(holds)))
}

fn less(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    relation(args, context, std::cmp::Ordering::is_lt)
}

fn less_or_equal(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    relation(args, context, std::cmp::Ordering::is_le)
}

fn greater(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    relation(args, context, std::cmp::Ordering::is_gt)
}

fn greater_or_equal(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    relation(args, context, std::cmp::Ordering::is_ge)
}

fn type_of(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let value = args.first().cloned().unwrap_or_default();
    if is_host(&value, context) {
        return Ok(js(HOST));
    }
    Ok(js(value.type_of()))
}

fn is_nan(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let value = args.first().cloned().unwrap_or_default();
    Ok(JsValue::from(number_of(&value, context)?.is_nan()))
}

fn number_new(this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let n = match args.first() {
        Some(value) => number_of(value, context)?,
        None => 0.0,
    };
    let value = if n.is_finite() {
        JsValue::from(int32(n))
    } else {
        JsValue::nan()
    };
    // native の関数は `new` で呼ばれると `this` に new.target を受ける。
    if this.is_constructor() {
        return Ok(value.to_object(context)?.into());
    }
    Ok(value)
}

/// `Date()` を関数として呼ぶと、今の時刻を `Date.prototype.toString` と同じ形の文字列で返す
/// （ECMA-262 第 2 版 15.9.2、A2-5.4.4.3）。`new Date(...)` は boa の Date のまま。
fn date_new(
    this: &JsValue,
    args: &[JsValue],
    original: &JsObject,
    context: &mut Context,
) -> JsResult<JsValue> {
    if this.is_constructor() {
        return Ok(original.construct(args, Some(original), context)?.into());
    }
    let now = context.clock().system_time_millis() as f64;
    Ok(js(&crate::runtime::clock::civil(
        now,
        crate::runtime::clock::JST_OFFSET_SECONDS,
    )
    .bml()))
}

/// `new Function()` は無い（A2-5.4.3.3）。
fn function_new(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Err(JsNativeError::typ()
        .with_message("the Function constructor is not supported")
        .into())
}

/// `"function NAME() {}"`（A2-5.4.4.3）。名前の無い関数は "anonymous"、関数でなければ "not_a_function"。
fn function_to_string(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let Some(function) = this.as_callable() else {
        return Ok(js("function not_a_function() {}"));
    };
    let name = function.get(js_string!("name"), context)?;
    let name = string(Some(&name), context);
    let name = if name.is_empty() { "anonymous" } else { &name };
    Ok(js(&format!("function {name}() {{}}")))
}

fn euc_compare(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let a = args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_string(context)?;
    let b = args
        .get(1)
        .cloned()
        .unwrap_or_default()
        .to_string(context)?;
    Ok(JsValue::from(match euc_bytes(&a).cmp(&euc_bytes(&b)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }))
}

/// 比べる関数の無い `sort()` も、文字列の大小は EUC-JP の符号で比べる。
fn sort(
    this: &JsValue,
    args: &[JsValue],
    original: &JsObject,
    context: &mut Context,
) -> JsResult<JsValue> {
    if args.first().is_some_and(|compare| !compare.is_undefined()) {
        return original.call(this, args, context);
    }
    let compare = function(context, euc_compare);
    original.call(this, &[compare.into()], context)
}

/// 消せない物（`Infinity` など）も、いったん消せる物に置き換えてから消す。
fn remove(object: &JsObject, name: &str, context: &mut Context) {
    let key = JsString::from(name);
    object.insert_property(
        key.clone(),
        PropertyDescriptor::builder()
            .value(JsValue::undefined())
            .writable(true)
            .enumerable(false)
            .configurable(true),
    );
    let _ = object.delete_property_or_throw(key, context);
}

fn constant(object: &JsObject, name: &str, value: JsValue, context: &mut Context) {
    let _ = object.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .value(value)
            .writable(false)
            .enumerable(false)
            .configurable(false),
        context,
    );
}

/// `prototype` はもとの物のまま。
fn replace_constructor(
    context: &mut Context,
    name: &str,
    f: NativeFunction,
    length: usize,
) -> Option<JsObject> {
    let global = context.global_object();
    let original = global
        .get(JsString::from(name), context)
        .ok()?
        .as_object()?;
    let prototype = original
        .get(js_string!("prototype"), context)
        .ok()?
        .as_object()?;
    let replaced = FunctionObjectBuilder::new(context.realm(), f)
        .name(JsString::from(name))
        .length(length)
        .constructor(true)
        .build();
    constant(&replaced, "prototype", prototype.clone().into(), context);
    let _ = prototype.set(js_string!("constructor"), replaced.clone(), false, context);
    let _ = global.set(JsString::from(name), replaced.clone(), false, context);
    Some(replaced.into())
}

fn global(context: &mut Context, name: &str) -> Option<JsObject> {
    context
        .global_object()
        .get(JsString::from(name), context)
        .ok()?
        .as_object()
}

fn prototype_of(context: &mut Context, name: &str) -> Option<JsObject> {
    global(context, name)?
        .get(js_string!("prototype"), context)
        .ok()?
        .as_object()
}

pub(super) fn install_builtins(context: &mut Context) {
    use crate::runtime::script::{GE, GT, LE, LT, TYPEOF};
    for (name, f) in [
        (
            LT,
            less as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
        ),
        (LE, less_or_equal),
        (GT, greater),
        (GE, greater_or_equal),
        (TYPEOF, type_of),
        ("isNaN", is_nan),
    ] {
        let operation = function(context, f);
        let _ = context.register_global_property(JsString::from(name), operation, Attribute::all());
    }
    let global_object = context.global_object();
    // 浮動小数・旧いコード向け・文字列を実行する組み込みは無い
    // （A2-5.4.2、A2-5.4.3.2、A2-5.4.3.3、A2-5.4.3.5）。
    for name in [
        "Math",
        "Infinity",
        "eval",
        "parseFloat",
        "isFinite",
        "escape",
        "unescape",
    ] {
        remove(&global_object, name, context);
    }

    // Number は MAX_VALUE・MIN_VALUE・NaN だけを持つ（A2-5.4.3.1、A2-5.4.3.2）。
    if let Some(number) = replace_constructor(
        context,
        "Number",
        NativeFunction::from_fn_ptr(number_new),
        1,
    ) {
        constant(&number, "MAX_VALUE", JsValue::from(i32::MAX), context);
        constant(&number, "MIN_VALUE", JsValue::from(1), context);
        constant(&number, "NaN", JsValue::nan(), context);
    }

    // Date.parse・Date.UTC・getTime・setTime（A2-5.4.3.1）と getYear・setYear・toGMTString
    // （A2-5.4.3.6）は無い。valueOf も規格には無いが、日付の引き算が NaN になるので残す。
    if let Some(original) = global(context, "Date") {
        let _ = replace_constructor(
            context,
            "Date",
            NativeFunction::from_copy_closure_with_captures(date_new, original),
            7,
        );
    }
    if let Some(prototype) = prototype_of(context, "Date") {
        for name in ["getYear", "setYear", "toGMTString", "getTime", "setTime"] {
            remove(&prototype, name, context);
        }
    }

    if let Some(prototype) = prototype_of(context, "Function") {
        let to_string = function(context, function_to_string);
        let _ = prototype.set(js_string!("toString"), to_string, false, context);
    }
    let _ = replace_constructor(
        context,
        "Function",
        NativeFunction::from_fn_ptr(function_new),
        1,
    );

    if let Some(prototype) = prototype_of(context, "Array")
        && let Some(original) = prototype
            .get(js_string!("sort"), context)
            .ok()
            .and_then(|sort| sort.as_object())
    {
        let sort = FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_copy_closure_with_captures(sort, original),
        )
        .name(js_string!("sort"))
        .length(1)
        .build();
        let _ = prototype.set(js_string!("sort"), sort, false, context);
    }
}
