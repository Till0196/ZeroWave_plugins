// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! スクリプトから見えるもの（`browser`、`document`、要素、`BinaryTable`）。STD-B24 第二分冊 (2/2)
//! 付属 2 第 7 章のうち運用されるもの（TR-B14 第三分冊）。無いものは記録に残して NaN を返す。

use boa_engine::object::builtins::JsArray;
use boa_engine::object::{FunctionObjectBuilder, ObjectInitializer};
use boa_engine::property::Attribute;
use boa_engine::{
    Context, JsNativeError, JsObject, JsResult, JsString, JsValue, NativeFunction, js_string,
};

use crate::document::css;
use crate::document::dom::NodeId;
use crate::media::text;
use crate::resource::Resources;
use crate::resource::table::{self, Cell};
use crate::runtime::{Broadcast, Event, Host, Request, leaving};

mod binary_table;
mod browser;
mod builtins;
mod document_object;
mod element;
mod epg;
mod identity;
mod media;
mod navigation;
mod network;
mod nvram;
mod style;
mod time;

use binary_table::*;
use browser::*;
use builtins::*;
use document_object::*;
use element::*;
use epg::*;
use identity::*;
use media::*;
use navigation::*;
use network::*;
use nvram::*;
use style::*;
use time::*;

pub(crate) use element::Prototypes;
pub use identity::{
    Agent, MAKER_ID, MAKER_OUI, MODEL_ID, browser_name, browser_version_text, maker_id, maker_oui,
    model_id, user_agent,
};
pub(crate) use media::request_audio;

fn host(context: &mut Context) -> &mut Host {
    context
        .host_defined_mut()
        .get_mut::<Host>()
        .expect("the host is in the context")
}

fn function(
    context: &mut Context,
    f: fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
) -> boa_engine::object::builtins::JsFunction {
    FunctionObjectBuilder::new(context.realm(), NativeFunction::from_fn_ptr(f)).build()
}

/// 二項演算子の関数。`a + b + c` は `__bml_add(a, b, c)` で届くので、左から二つずつ計算する。
fn operator(
    context: &mut Context,
    f: fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
) -> boa_engine::object::builtins::JsFunction {
    let folded = NativeFunction::from_copy_closure(move |this, args, context| {
        let mut values = args.iter().cloned();
        let mut value = values.next().unwrap_or_default();
        for right in values {
            value = f(this, &[value, right], context)?;
        }
        Ok(value)
    });
    FunctionObjectBuilder::new(context.realm(), folded).build()
}

fn string(value: Option<&JsValue>, context: &mut Context) -> String {
    match value {
        Some(value) if !value.is_undefined() && !value.is_null() => value
            .to_string(context)
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn number(value: Option<&JsValue>, context: &mut Context) -> f64 {
    match value {
        Some(value) => number_of(value, context).unwrap_or(f64::NAN),
        None => f64::NAN,
    }
}

fn js(text: &str) -> JsValue {
    JsValue::from(JsString::from(text))
}

fn nan() -> JsResult<JsValue> {
    Ok(JsValue::nan())
}

fn note(context: &mut Context, what: String) {
    host(context).requests.push(Request::Log(what));
}

fn integer_add(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let a = args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_primitive(context, boa_engine::value::PreferredType::Default)?;
    let b = args
        .get(1)
        .cloned()
        .unwrap_or_default()
        .to_primitive(context, boa_engine::value::PreferredType::Default)?;
    if a.is_string() || b.is_string() {
        return a.add(&b, context);
    }
    integer_of(&[a, b], context, |a, b| a + b)
}

fn integer_sub(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    integer_of(args, context, |a, b| a - b)
}

fn integer_mul(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    integer_of(args, context, |a, b| a * b)
}

fn integer_div(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    integer_of(args, context, |a, b| a / b)
}

fn integer_mod(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    integer_of(args, context, |a, b| a % b)
}

/// `__bml_assign(o, k, op, r)`: `o[k] op= r()`。`o` と `k` は呼ぶ側で一度だけ評価してあり、
/// `o[k]` を読んでから右辺を評価する（ECMA-262 第 2 版 11.13.2、`script` の書き換え）。
fn compound_assign(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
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
    let current = object.get(key.clone(), context)?;
    let callable = |at: usize| {
        args.get(at)
            .and_then(JsValue::as_callable)
            .ok_or_else(|| JsNativeError::typ().with_message("__bml_assign: not a function"))
    };
    let (op, rhs) = (callable(2)?, callable(3)?);
    let right = rhs.call(&JsValue::undefined(), &[], context)?;
    let value = op.call(&JsValue::undefined(), &[current, right], context)?;
    object.set(key, value.clone(), false, context)?;
    Ok(value)
}

/// 演算の結果を BML の数値に。数値は符号付き 32 ビットの整数で（STD-B24 第二分冊 付属2
/// A2-5.4.2.2）、2^31 を超えた分は実装に任されるので折り返す。Infinity は無く、0 で割れば NaN
/// （A2-5.4.3.2）。文字列は先に BML の決まりで数にする（"2.5" は 2）。
fn integer_of(
    args: &[JsValue],
    context: &mut Context,
    op: fn(f64, f64) -> f64,
) -> JsResult<JsValue> {
    let a = number_of(&args.first().cloned().unwrap_or_default(), context)?;
    let b = number_of(&args.get(1).cloned().unwrap_or_default(), context)?;
    Ok(bml_number(op(a, b)))
}

/// BML の数値に。有限なら符号付き 32 ビットに折り返し、ほかは NaN。
fn bml_number(n: f64) -> JsValue {
    if n.is_finite() {
        JsValue::from(int32(n))
    } else {
        JsValue::nan()
    }
}

/// ECMAScript の ToInt32 と同じ折り返し。
fn int32(n: f64) -> i32 {
    let wrapped = n.trunc().rem_euclid(4_294_967_296.0);
    if wrapped >= 2_147_483_648.0 {
        (wrapped - 4_294_967_296.0) as i32
    } else {
        wrapped as i32
    }
}

/// `__bml_setlen(a, n)`: native の `set` はインラインキャッシュに乗らないので、`length` の
/// 特別な代入が毎回走る。`n` を返す。
fn set_length(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let value = args.get(1).cloned().unwrap_or_default();
    if let Some(object) = args.first().and_then(JsValue::as_object) {
        // ECMA-262 第 2 版 15.4.5.1 の ToUint32 と同じく NaN は 0。
        let length = number_of(&value, context)?;
        let length = JsValue::from(if length.is_nan() { 0.0 } else { length });
        object.set(js_string!("length"), length, false, context)?;
    }
    Ok(value)
}

fn log_request(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let text = string(args.first(), context);
    host(context)
        .requests
        .push(Request::Log(format!("eval: {text}")));
    Ok(JsValue::undefined())
}

/// 文字の符号は EUC-JP（STD-B24 第二分冊 (2/2) 付属 2 5.4.3.4）。あ → 0xA4A2。
fn char_code_at(this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let text = this.to_string(context)?.to_std_string_escaped();
    // 位置は ToInteger（NaN は 0、ECMA-262 第 2 版 15.5.4.5）。
    let index = match args.first() {
        Some(v) => number_of(v, context)?,
        None => 0.0,
    };
    let index = if index.is_nan() { 0.0 } else { index };
    if !index.is_finite() || index < 0.0 {
        return nan();
    }
    Ok(text
        .chars()
        .nth(index as usize)
        .and_then(crate::media::text::euc_code)
        .map_or(JsValue::nan(), JsValue::from))
}

fn from_char_code(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let mut out = String::new();
    for arg in args {
        let code = number_of(arg, context)?;
        if code.is_finite()
            && code >= 0.0
            && let Some(letter) = crate::media::text::from_euc_code(code as u32)
        {
            out.push(letter);
        }
    }
    Ok(js(&out))
}
fn patch(
    context: &mut Context,
    global: &str,
    on_prototype: bool,
    name: &str,
    f: fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
) {
    let Ok(object) = context.global_object().get(js_string!(global), context) else {
        return;
    };
    let Some(object) = object.as_object() else {
        return;
    };
    let target = if on_prototype {
        match object
            .get(js_string!("prototype"), context)
            .ok()
            .and_then(|p| p.as_object())
        {
            Some(p) => p,
            None => return,
        }
    } else {
        object
    };
    let function = function(context, f);
    let _ = target.set(JsString::from(name), function, false, context);
}

pub(crate) fn install(context: &mut Context) {
    use crate::runtime::script::ASSIGN;
    trim_to_bml(context);
    let assign = function(context, compound_assign);
    let _ = context.register_global_property(js_string!(ASSIGN), assign, Attribute::all());
    let setlen = function(context, set_length);
    let _ = context.register_global_property(
        js_string!(crate::runtime::script::SETLEN),
        setlen,
        Attribute::all(),
    );
    let log = function(context, log_request);
    let _ = context.register_global_property(js_string!("__bml_log"), log, Attribute::all());
    patch(context, "String", true, "charCodeAt", char_code_at);
    patch(context, "String", false, "fromCharCode", from_char_code);
    patch(context, "Date", true, "toString", date_to_string);
    patch(context, "Date", true, "toLocaleString", date_to_string);
    patch(context, "Date", true, "toUTCString", date_to_utc_string);
    let browser = browser_object(context);
    context
        .register_global_property(js_string!("browser"), browser, Attribute::all())
        .expect("a fresh global");
    let document = document_object(context);
    context
        .register_global_property(js_string!("document"), document, Attribute::all())
        .expect("a fresh global");
    let table = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(binary_table_new),
    )
    .name(js_string!("BinaryTable"))
    .length(2)
    .constructor(true)
    .build();
    context
        .register_global_property(js_string!("BinaryTable"), table, Attribute::all())
        .expect("a fresh global");
    let csv =
        FunctionObjectBuilder::new(context.realm(), NativeFunction::from_fn_ptr(csv_table_new))
            .name(js_string!("CSVTable"))
            .length(2)
            .constructor(true)
            .build();
    context
        .register_global_property(js_string!("CSVTable"), csv, Attribute::all())
        .expect("a fresh global");
    install_builtins(context);
}

pub(crate) fn reset_globals(context: &mut Context) {
    let Some(mut host) = context.host_defined_mut().remove::<Host>() else {
        return;
    };
    host.prototypes = Prototypes::default();
    let mut fresh = crate::runtime::clock::context(host.clock.clone());
    fresh.insert_data(*host);
    install(&mut fresh);
    *context = fresh;
}
