// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! ECMAScript の組み込みを BML の方言に合わせる（STD-B24 第二分冊 (2/2) 付属 2 A2-5.4）。
//! 数への変換、文字列の大小、`==`、ビット演算、`typeof`、組み込みを [`BML`] の物だけにすること、
//! `Date()` と `Function.prototype.toString` の形。

use boa_engine::JsSymbol;
use boa_engine::property::PropertyDescriptor;
use boa_engine::value::PreferredType;

use super::*;

const HOST: &str = "hostobject";

/// BML のスクリプトが使える組み込み。ECMA-262 第 2 版の物から、浮動小数・旧いコード向け・文字列を
/// 実行する物を除く（A2-5.4.2、A2-5.4.3.1〜A2-5.4.3.6）。日付の引き算が NaN になるので
/// `Date.prototype.valueOf` は残す。`(名前, 数を受け取る引数)`。ほかの物は [`trim_to_bml`] が消し、
/// 数を受け取る引数は [`convert_numbers`] が BML の決まりで数にする。
pub(super) const BML: &[(&str, Members)] = &[
    (
        "",
        &[
            ("NaN", &[]),
            ("isNaN", &[]),
            ("parseInt", &[1]),
            ("Object", &[]),
            ("Function", &[]),
            ("Array", &[]),
            ("String", &[]),
            ("Boolean", &[]),
            ("Number", &[]),
            ("Date", &[]),
        ],
    ),
    (
        "Object.prototype",
        &[("constructor", &[]), ("toString", &[]), ("valueOf", &[])],
    ),
    (
        "Function.prototype",
        &[("constructor", &[]), ("toString", &[])],
    ),
    (
        "Array.prototype",
        &[
            ("constructor", &[]),
            ("toString", &[]),
            ("join", &[]),
            ("reverse", &[]),
            ("sort", &[]),
        ],
    ),
    ("String", &[("fromCharCode", &[0, 1, 2, 3, 4, 5, 6, 7])]),
    (
        "String.prototype",
        &[
            ("constructor", &[]),
            ("toString", &[]),
            ("valueOf", &[]),
            ("charAt", &[0]),
            ("charCodeAt", &[0]),
            ("indexOf", &[1]),
            ("lastIndexOf", &[1]),
            ("split", &[]),
            ("substring", &[0, 1]),
            ("toLowerCase", &[]),
            ("toUpperCase", &[]),
        ],
    ),
    (
        "Boolean.prototype",
        &[("constructor", &[]), ("toString", &[]), ("valueOf", &[])],
    ),
    (
        "Number",
        &[("MAX_VALUE", &[]), ("MIN_VALUE", &[]), ("NaN", &[])],
    ),
    (
        "Number.prototype",
        &[("constructor", &[]), ("toString", &[0]), ("valueOf", &[])],
    ),
    (
        "Date.prototype",
        &[
            ("constructor", &[]),
            ("toString", &[]),
            ("valueOf", &[]),
            ("toLocaleString", &[]),
            ("toUTCString", &[]),
            ("getTimezoneOffset", &[]),
            ("getFullYear", &[]),
            ("getUTCFullYear", &[]),
            ("getMonth", &[]),
            ("getUTCMonth", &[]),
            ("getDate", &[]),
            ("getUTCDate", &[]),
            ("getDay", &[]),
            ("getUTCDay", &[]),
            ("getHours", &[]),
            ("getUTCHours", &[]),
            ("getMinutes", &[]),
            ("getUTCMinutes", &[]),
            ("getSeconds", &[]),
            ("getUTCSeconds", &[]),
            ("getMilliseconds", &[]),
            ("getUTCMilliseconds", &[]),
            ("setFullYear", &[0, 1, 2]),
            ("setUTCFullYear", &[0, 1, 2]),
            ("setMonth", &[0, 1]),
            ("setUTCMonth", &[0, 1]),
            ("setDate", &[0]),
            ("setUTCDate", &[0]),
            ("setHours", &[0, 1, 2, 3]),
            ("setUTCHours", &[0, 1, 2, 3]),
            ("setMinutes", &[0, 1, 2]),
            ("setUTCMinutes", &[0, 1, 2]),
            ("setSeconds", &[0, 1]),
            ("setUTCSeconds", &[0, 1]),
            ("setMilliseconds", &[0]),
            ("setUTCMilliseconds", &[0]),
        ],
    ),
];

/// `(名前, 数を受け取る引数)` の並び。
type Members = &'static [(&'static str, &'static [usize])];

/// 関数ならどれも持つ物。
const OWN: [&str; 3] = ["length", "name", "prototype"];

/// [`BML`] の持ち主。`""` は大域、`"X"` は大域の `X`、`"X.prototype"` はその prototype。
fn owner(context: &mut Context, path: &str) -> Option<JsObject> {
    let mut object = context.global_object();
    for name in path.split('.').filter(|name| !name.is_empty()) {
        object = object
            .get(JsString::from(name), context)
            .ok()?
            .as_object()?;
    }
    Some(object)
}

/// 文字列の名前のプロパティ。記号の物（`Symbol.toPrimitive` など）は ECMA-262 第 2 版の
/// 振る舞い（Date の既定は文字列にする）を担うので数えない。
pub(super) fn own_names(object: &JsObject, context: &mut Context) -> Vec<String> {
    object
        .own_property_keys(context)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|key| match key {
            boa_engine::property::PropertyKey::String(name) => Some(name.to_std_string_escaped()),
            boa_engine::property::PropertyKey::Index(index) => Some(index.get().to_string()),
            _ => None,
        })
        .collect()
}

/// 組み込みを [`BML`] の物だけにする。ホストオブジェクトを入れる前に呼ぶ。
pub(super) fn trim_to_bml(context: &mut Context) {
    for (path, members) in BML {
        let Some(object) = owner(context, path) else {
            continue;
        };
        for name in own_names(&object, context) {
            let kept = members.iter().any(|(member, _)| *member == name)
                || (!path.is_empty() && OWN.contains(&name.as_str()));
            if !kept {
                remove(&object, &name, context);
            }
        }
    }
}

/// [`BML`] で数を受け取る引数を、BML の決まりで数にしてから元の関数に渡す（"2.5" は 2）。
fn convert_numbers(context: &mut Context) {
    for (path, members) in BML {
        let Some(object) = owner(context, path) else {
            continue;
        };
        for (name, numbers) in members.iter().filter(|(_, numbers)| !numbers.is_empty()) {
            let Some(original) = object
                .get(JsString::from(*name), context)
                .ok()
                .and_then(|f| f.as_object())
            else {
                continue;
            };
            let length = original
                .get(js_string!("length"), context)
                .ok()
                .and_then(|length| length.as_number())
                .unwrap_or(0.0) as usize;
            let mask = numbers.iter().fold(0u32, |mask, at| mask | 1 << at);
            let wrapped = FunctionObjectBuilder::new(
                context.realm(),
                NativeFunction::from_copy_closure_with_captures(numeric_args, (original, mask)),
            )
            .name(JsString::from(*name))
            .length(length)
            .build();
            let _ = object.set(JsString::from(*name), wrapped, false, context);
        }
    }
}

fn numeric_args(
    this: &JsValue,
    args: &[JsValue],
    (original, mask): &(JsObject, u32),
    context: &mut Context,
) -> JsResult<JsValue> {
    let mut converted = Vec::with_capacity(args.len());
    for (at, arg) in args.iter().enumerate() {
        converted.push(if mask & (1 << at.min(31)) != 0 && !arg.is_undefined() {
            JsValue::from(number_of(arg, context)?)
        } else {
            arg.clone()
        });
    }
    original.call(this, &converted, context)
}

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

/// `==`。組み立ては ECMA-262 第 2 版 11.9.3 のまま、文字列は BML の決まりで数にする（"2.5" == 2）。
fn loose_equal(a: &JsValue, b: &JsValue, context: &mut Context) -> JsResult<bool> {
    let numeric = |v: &JsValue| v.is_number() || v.is_boolean();
    if a.type_of() == b.type_of() && !(a.is_null() || b.is_null()) {
        return Ok(a.strict_equals(b));
    }
    if a.is_null_or_undefined() || b.is_null_or_undefined() {
        return Ok(a.is_null_or_undefined() && b.is_null_or_undefined());
    }
    if a.is_boolean() || (a.is_string() && numeric(b)) {
        return loose_equal(&JsValue::from(number_of(a, context)?), b, context);
    }
    if b.is_boolean() || (b.is_string() && numeric(a)) {
        return loose_equal(a, &JsValue::from(number_of(b, context)?), context);
    }
    if a.is_object() && (b.is_string() || b.is_number()) {
        let a = a.to_primitive(context, PreferredType::Default)?;
        return loose_equal(&a, b, context);
    }
    if b.is_object() && (a.is_string() || a.is_number()) {
        let b = b.to_primitive(context, PreferredType::Default)?;
        return loose_equal(a, &b, context);
    }
    Ok(false)
}

fn equal(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let (a, b) = two(args);
    Ok(JsValue::from(loose_equal(&a, &b, context)?))
}

fn not_equal(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let (a, b) = two(args);
    Ok(JsValue::from(!loose_equal(&a, &b, context)?))
}

fn two(args: &[JsValue]) -> (JsValue, JsValue) {
    (
        args.first().cloned().unwrap_or_default(),
        args.get(1).cloned().unwrap_or_default(),
    )
}

/// ビット演算とシフト。両辺を BML の数にしてから ToInt32（NaN は 0）。
fn bits(args: &[JsValue], context: &mut Context, op: fn(i32, i32) -> i32) -> JsResult<JsValue> {
    let (a, b) = two(args);
    let (a, b) = (number_of(&a, context)?, number_of(&b, context)?);
    Ok(JsValue::from(op(int32(a), int32(b))))
}

fn bit_and(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| a & b)
}

fn bit_or(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| a | b)
}

fn bit_xor(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| a ^ b)
}

fn shift_left(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| a.wrapping_shl(b as u32 & 31))
}

fn shift_right(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| a >> (b as u32 & 31))
}

/// `>>>` は符号なしで送り、結果は 32 ビットに折り返す（-1 >>> 0 は -1）。
fn shift_right_unsigned(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    bits(args, context, |a, b| ((a as u32) >> (b as u32 & 31)) as i32)
}

fn one(args: &[JsValue], context: &mut Context) -> JsResult<f64> {
    number_of(&args.first().cloned().unwrap_or_default(), context)
}

fn negate(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(bml_number(-one(args, context)?))
}

fn plus(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(bml_number(one(args, context)?))
}

fn bit_not(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(!int32(one(args, context)?)))
}

fn increment(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(bml_number(one(args, context)? + 1.0))
}

fn decrement(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(bml_number(one(args, context)? - 1.0))
}

/// 後置の `x++`：`__bml_post(x, x = __bml_inc(x))`。二つ目は代入のためだけに評価する。
fn postfix(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Ok(bml_number(one(args, context)?))
}

/// `__bml_update(o, k, d, post)`：`o[k]` に `d` を足す。`o` と `k` は呼ぶ側で一度だけ評価してある。
/// 後置なら前の値を、前置なら新しい値を返す。
fn update(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let object = args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_object(context)?;
    let key = args
        .get(1)
        .cloned()
        .unwrap_or_default()
        .to_property_key(context)?;
    let delta = args.get(2).and_then(JsValue::as_number).unwrap_or(1.0);
    let post = args.get(3).is_some_and(JsValue::to_boolean);
    let before = number_of(&object.get(key.clone(), context)?, context)?;
    let after = bml_number(before + delta);
    object.set(key, after.clone(), false, context)?;
    Ok(if post { bml_number(before) } else { after })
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
        // 一つなら時刻か日付の文字列、二つ以上なら年・月・日…の数。
        let mut numbers = Vec::with_capacity(args.len());
        for arg in args {
            numbers.push(if args.len() > 1 {
                JsValue::from(number_of(arg, context)?)
            } else {
                arg.clone()
            });
        }
        return Ok(original
            .construct(&numbers, Some(original), context)?
            .into());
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
    let compare = match args.first().and_then(JsValue::as_object) {
        Some(compare) => FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_copy_closure_with_captures(compare_numbered, compare),
        )
        .build(),
        None => function(context, euc_compare),
    };
    original.call(this, &[compare.into()], context)
}

/// 比べる関数の戻り値も BML の決まりで数にする。
fn compare_numbered(
    _: &JsValue,
    args: &[JsValue],
    compare: &JsObject,
    context: &mut Context,
) -> JsResult<JsValue> {
    let order = compare.call(&JsValue::undefined(), args, context)?;
    Ok(JsValue::from(number_of(&order, context)?))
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

pub(super) fn install_builtins(context: &mut Context) {
    use crate::runtime::script::{
        ADD, AND, BITNOT, DEC, DIV, EQ, GE, GT, INC, LE, LT, MOD, MUL, NE, NEG, OR, POS, POST, SHL,
        SHR, SUB, TYPEOF, UPDATE, USHR, XOR,
    };
    for (name, f) in [
        (
            ADD,
            integer_add as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
        ),
        (SUB, integer_sub),
        (MUL, integer_mul),
        (DIV, integer_div),
        (MOD, integer_mod),
        (LT, less),
        (LE, less_or_equal),
        (GT, greater),
        (GE, greater_or_equal),
        (EQ, equal),
        (NE, not_equal),
        (AND, bit_and),
        (OR, bit_or),
        (XOR, bit_xor),
        (SHL, shift_left),
        (SHR, shift_right),
        (USHR, shift_right_unsigned),
    ] {
        let operation = operator(context, f);
        let _ = context.register_global_property(JsString::from(name), operation, Attribute::all());
    }
    for (name, f) in [
        (
            NEG,
            negate as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
        ),
        (POS, plus),
        (BITNOT, bit_not),
        (INC, increment),
        (DEC, decrement),
        (POST, postfix),
        (UPDATE, update),
        (TYPEOF, type_of),
        ("isNaN", is_nan),
    ] {
        let operation = function(context, f);
        let _ = context.register_global_property(JsString::from(name), operation, Attribute::all());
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

    // Date.parse・Date.UTC（A2-5.4.3.1）は無い。
    if let Some(original) = owner(context, "Date") {
        let _ = replace_constructor(
            context,
            "Date",
            NativeFunction::from_copy_closure_with_captures(date_new, original),
            7,
        );
    }

    if let Some(prototype) = owner(context, "Function.prototype") {
        let to_string = function(context, function_to_string);
        let _ = prototype.set(js_string!("toString"), to_string, false, context);
    }
    let _ = replace_constructor(
        context,
        "Function",
        NativeFunction::from_fn_ptr(function_new),
        1,
    );

    if let Some(prototype) = owner(context, "Array.prototype")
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
    convert_numbers(context);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 組み込みは [`BML`] の物だけ。boa を上げて増えた物も、消せずに残った物もここで分かる。
    #[test]
    fn only_the_bml_built_ins_are_left() {
        let mut browser = crate::runtime::Browser::new();
        let context = &mut browser.context;
        for (path, members) in BML {
            let object = owner(context, path).expect("the owner of the built-ins");
            let mut left: Vec<String> = own_names(&object, context)
                .into_iter()
                .filter(|name| {
                    if path.is_empty() {
                        // ホストオブジェクトと書き換えの関数。
                        !(name.starts_with("__bml_")
                            || ["browser", "document", "BinaryTable", "CSVTable"]
                                .contains(&name.as_str()))
                    } else {
                        !OWN.contains(&name.as_str())
                    }
                })
                .collect();
            let mut wanted: Vec<String> =
                members.iter().map(|(name, _)| (*name).to_owned()).collect();
            left.sort();
            wanted.sort();
            assert_eq!(left, wanted, "{path}");
        }
    }
}
