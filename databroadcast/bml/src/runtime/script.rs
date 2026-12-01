// Copyright 2026 Till0196
// SPDX-License-Identifier: Apache-2.0

//! BML の ECMAScript を実行する前の書き換え。構文木で見つけて元の文に手を入れる
//! （boa の出力は文字列をエスケープしない）。
//!
//! BML の数値は符号付き 32 ビットの整数で、文字列は BML の決まりで数にする（STD-B24 第二分冊
//! 付属2 A2-5.4.2.2 表 5-15）。文字列の大小は EUC-JP の符号で比べ（A2-5.4.2.1）、ホストオブジェクトの
//! `typeof` は "hostobject"（A2-5.4.4.2）。boa の演算子はこれと違うので、型を変える演算子は
//! すべて、`bindings` が入れる関数（[`ADD`] など）の呼び出しにする。挙げるのは ECMA-262 第 2 版の
//! 演算子だけで、boa にしか無い物はそのまま。
//!
//! ほかに、`BinaryTable`・`a.length = n`・宣言し忘れた名前・文字列の `\uXXXX` を書き換える。

use std::ops::ControlFlow;

use boa_ast::expression::Expression;
use boa_ast::expression::access::{PropertyAccess, PropertyAccessField};
use boa_ast::expression::operator::assign::{AssignOp, AssignTarget};
use boa_ast::expression::operator::binary::{ArithmeticOp, BinaryOp, BitwiseOp, RelationalOp};
use boa_ast::expression::operator::unary::UnaryOp;
use boa_ast::expression::operator::update::{UpdateOp, UpdateTarget};
use boa_ast::scope::Scope;
use boa_ast::visitor::{VisitWith, Visitor};
use boa_ast::{Position, Spanned};
use boa_interner::{Interner, Sym};
use boa_parser::{Parser, Source};

pub const ADD: &str = "__bml_add";
pub const SUB: &str = "__bml_sub";
pub const MUL: &str = "__bml_mul";
pub const DIV: &str = "__bml_div";
pub const MOD: &str = "__bml_mod";
pub const ASSIGN: &str = "__bml_assign";
pub const SETLEN: &str = "__bml_setlen";
pub const LT: &str = "__bml_lt";
pub const LE: &str = "__bml_le";
pub const GT: &str = "__bml_gt";
pub const GE: &str = "__bml_ge";
pub const TYPEOF: &str = "__bml_typeof";
pub const EQ: &str = "__bml_eq";
pub const NE: &str = "__bml_ne";
pub const AND: &str = "__bml_and";
pub const OR: &str = "__bml_or";
pub const XOR: &str = "__bml_xor";
pub const SHL: &str = "__bml_shl";
pub const SHR: &str = "__bml_shr";
pub const USHR: &str = "__bml_ushr";
pub const NEG: &str = "__bml_neg";
pub const POS: &str = "__bml_pos";
pub const BITNOT: &str = "__bml_bitnot";
pub const INC: &str = "__bml_inc";
pub const DEC: &str = "__bml_dec";
pub const POST: &str = "__bml_post";
pub const UPDATE: &str = "__bml_update";

/// 書き換えたスクリプト。読めなければ元のまま（実行してその場でエラーにする）。
pub fn rewrite(source: &str) -> String {
    rewrite_with(source, true, false)
}

pub fn rewrite_declaring(source: &str) -> String {
    rewrite_with(source, true, true)
}

pub fn rewrite_length(source: &str) -> String {
    rewrite_with(source, false, false)
}

fn rewrite_with(source: &str, bml: bool, declare: bool) -> String {
    let mut interner = Interner::default();
    let mut parser = Parser::new(Source::from_bytes(source));
    let Ok(script) = parser.parse_script(&Scope::new_global(), &mut interner) else {
        return source.to_owned();
    };
    let mut finder = Finder {
        tables: [
            interner.get_or_intern("BinaryTable"),
            interner.get_or_intern("CSVTable"),
        ],
        length: interner.get_or_intern("length"),
        bml,
        offsets: Offsets::new(source),
        edits: Vec::new(),
        read: std::collections::BTreeSet::new(),
        declare,
        chained: std::collections::BTreeSet::new(),
    };
    let _ = script.visit_with(&mut finder);
    let mut out = if finder.edits.is_empty() {
        source.to_owned()
    } else {
        apply(source, finder.edits)
    };
    if declare && !finder.read.is_empty() {
        let mut names: Vec<String> = finder
            .read
            .iter()
            .filter_map(|sym| interner.resolve(*sym).map(|name| name.to_string()))
            .collect();
        names.sort();
        out.push_str("\n;var ");
        out.push_str(&names.join(","));
        out.push(';');
    }
    out
}

/// boa の行と列（列は文字ごと、改行は `\n`・`\r`・`\r\n`・U+2028・U+2029）からバイトの位置へ。
struct Offsets {
    lines: Vec<usize>,
    source: Vec<char>,
    bytes: Vec<usize>,
    line_chars: Vec<usize>,
}

impl Offsets {
    fn new(source: &str) -> Self {
        let mut bytes = Vec::with_capacity(source.len() + 1);
        let mut chars = Vec::with_capacity(source.len());
        for (at, c) in source.char_indices() {
            bytes.push(at);
            chars.push(c);
        }
        bytes.push(source.len());
        let mut line_chars = vec![0];
        let mut lines = vec![0];
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '\r' => {
                    if chars.get(i + 1) == Some(&'\n') {
                        i += 1;
                    }
                    line_chars.push(i + 1);
                    lines.push(bytes[i + 1]);
                }
                '\n' | '\u{2028}' | '\u{2029}' => {
                    line_chars.push(i + 1);
                    lines.push(bytes[i + 1]);
                }
                _ => {}
            }
            i += 1;
        }
        Self {
            lines,
            source: chars,
            bytes,
            line_chars,
        }
    }

    fn byte(&self, at: Position) -> Option<usize> {
        let line = (at.line_number() as usize).checked_sub(1)?;
        let column = (at.column_number() as usize).checked_sub(1)?;
        let first = *self.line_chars.get(line)?;
        let _ = (&self.lines, &self.source);
        self.bytes.get(first + column).copied()
    }
}

/// 構文木の中の場所。visitor が同じノードに戻ってきたかを見分ける。
fn address(node: &Expression) -> usize {
    std::ptr::from_ref(node) as usize
}

/// `(始め, 終わり, 置き換える文字)` の並び。
type Replacements = Vec<(usize, usize, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Replace,
    Close,
    Open,
}

#[derive(Debug, Clone)]
struct Edit {
    start: usize,
    end: usize,
    text: String,
    kind: Kind,
    order: usize,
}

struct Finder {
    tables: [Sym; 2],
    length: Sym,
    bml: bool,
    offsets: Offsets,
    edits: Vec<Edit>,
    read: std::collections::BTreeSet<Sym>,
    declare: bool,
    /// 外側の呼び出しにまとめた二項演算（[`Finder::chain`]）。
    chained: std::collections::BTreeSet<usize>,
}

impl Finder {
    fn push(&mut self, start: usize, end: usize, text: &str, kind: Kind) {
        let order = self.edits.len();
        self.edits.push(Edit {
            start,
            end,
            text: text.to_owned(),
            kind,
            order,
        });
    }
}

impl<'ast> Visitor<'ast> for Finder {
    type BreakTy = ();

    fn visit_expression(&mut self, node: &'ast Expression) -> ControlFlow<()> {
        match node {
            Expression::Binary(binary)
                if self.bml
                    && binary_call(binary.op()).is_some()
                    && !self.chained.remove(&address(node)) =>
            {
                self.chain(binary);
            }
            Expression::Assign(assign) if self.bml && compound_call(assign.op()).is_some() => {
                let name = compound_call(assign.op()).unwrap_or(DIV);
                if let AssignTarget::Access(PropertyAccess::Simple(access)) = assign.lhs()
                    && self.assign_once(access, name, assign.rhs())
                {
                    return node.visit_with(self);
                }
                let lhs = match assign.lhs() {
                    AssignTarget::Identifier(id) => Some(Expression::Identifier(*id)),
                    AssignTarget::Access(access) => {
                        Some(Expression::PropertyAccess(access.clone()))
                    }
                    AssignTarget::Pattern(_) => None,
                };
                if let Some(lhs) = lhs
                    && let (Some(ls), Some(le), Some(rs), Some(re)) = (
                        self.start(&lhs),
                        self.end(&lhs),
                        self.start(assign.rhs()),
                        self.end(assign.rhs()),
                    )
                    && ls <= le
                    && le <= rs
                    && rs <= re
                {
                    let text: String = self.offsets.source
                        [self.char_index(ls)..self.char_index(le)]
                        .iter()
                        .collect();
                    self.push(le, rs, &format!(" = {name}({text}, "), Kind::Replace);
                    self.push(re, re, ")", Kind::Close);
                }
            }
            Expression::Assign(assign) if assign.op() == AssignOp::Assign => {
                if let AssignTarget::Access(PropertyAccess::Simple(access)) = assign.lhs()
                    && let PropertyAccessField::Const(field) = access.field()
                    && field.sym() == self.length
                    && let (Some(os), Some(oe), Some(rs), Some(re)) = (
                        self.start(access.target()),
                        self.end(access.target()),
                        self.start(assign.rhs()),
                        self.end(assign.rhs()),
                    )
                    && os <= oe
                    && oe <= rs
                    && rs <= re
                {
                    let open = self.opening(os, SETLEN);
                    self.push(os, os, &open, Kind::Open);
                    self.push(oe, rs, ", ", Kind::Replace);
                    self.push(re, re, ")", Kind::Close);
                }
            }
            Expression::New(new) if self.bml => {
                if let Expression::Identifier(id) = new.constructor()
                    && self.tables.contains(&id.sym())
                    && let (Some(ns), Some(cs)) = (
                        self.offsets.byte(new.span().start()),
                        self.offsets.byte(id.span().start()),
                    )
                    && ns < cs
                {
                    self.push(ns, cs, "", Kind::Replace);
                }
            }
            Expression::Unary(unary) if self.bml && unary.op() == UnaryOp::TypeOf => {
                let target = unary.target();
                if let (Some(us), Some(ts), Some(te)) = (
                    self.offsets.byte(unary.span().start()),
                    self.start(target),
                    self.end(target),
                ) && us <= ts
                    && ts <= te
                {
                    let mut inner = target;
                    while let Expression::Parenthesized(p) = inner {
                        inner = p.expression();
                    }
                    // 宣言されていない名前の `typeof` は投げずに "undefined"。名前なら読んでも何も起きない。
                    let open = if matches!(inner, Expression::Identifier(_)) {
                        let text: String = self.offsets.source
                            [self.char_index(ts)..self.char_index(te)]
                            .iter()
                            .collect();
                        format!("{TYPEOF}(typeof {text} == \"undefined\" ? void 0 : ")
                    } else {
                        format!("{TYPEOF}(")
                    };
                    self.push(us, ts, &open, Kind::Replace);
                    self.push(te, te, ")", Kind::Close);
                }
            }
            Expression::Unary(unary) if self.bml && unary_call(unary.op()).is_some() => {
                let name = unary_call(unary.op()).unwrap_or(NEG);
                let target = unary.target();
                // 数の字句に付いた符号は、もとから整数。
                let literal = matches!(target, Expression::Literal(l) if l.as_string().is_none());
                if !literal
                    && let (Some(us), Some(ts), Some(te)) = (
                        self.offsets.byte(unary.span().start()),
                        self.start(target),
                        self.end(target),
                    )
                    && us <= ts
                    && ts <= te
                {
                    let open = self.opening(us, name);
                    self.push(us, ts, &open, Kind::Replace);
                    self.push(te, te, ")", Kind::Close);
                }
            }
            Expression::Update(update) if self.bml => self.update(node, update),
            Expression::Literal(literal) if self.bml && literal.as_string().is_some() => {
                self.unicode_escapes(literal.span());
            }
            Expression::Identifier(id) if self.declare => {
                self.read.insert(id.sym());
            }
            _ => {}
        }
        node.visit_with(self)
    }
}

// 型を変えない演算子（`!`・`&&`・`in` など、ToBoolean は ECMAScript と同じ）は挙げない。

/// 二項演算子を書き換える関数。
fn binary_call(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::Arithmetic(ArithmeticOp::Add) => Some(ADD),
        BinaryOp::Arithmetic(ArithmeticOp::Sub) => Some(SUB),
        BinaryOp::Arithmetic(ArithmeticOp::Mul) => Some(MUL),
        BinaryOp::Arithmetic(ArithmeticOp::Div) => Some(DIV),
        BinaryOp::Arithmetic(ArithmeticOp::Mod) => Some(MOD),
        BinaryOp::Bitwise(BitwiseOp::And) => Some(AND),
        BinaryOp::Bitwise(BitwiseOp::Or) => Some(OR),
        BinaryOp::Bitwise(BitwiseOp::Xor) => Some(XOR),
        BinaryOp::Bitwise(BitwiseOp::Shl) => Some(SHL),
        BinaryOp::Bitwise(BitwiseOp::Shr) => Some(SHR),
        BinaryOp::Bitwise(BitwiseOp::UShr) => Some(USHR),
        BinaryOp::Relational(RelationalOp::Equal) => Some(EQ),
        BinaryOp::Relational(RelationalOp::NotEqual) => Some(NE),
        BinaryOp::Relational(RelationalOp::LessThan) => Some(LT),
        BinaryOp::Relational(RelationalOp::LessThanOrEqual) => Some(LE),
        BinaryOp::Relational(RelationalOp::GreaterThan) => Some(GT),
        BinaryOp::Relational(RelationalOp::GreaterThanOrEqual) => Some(GE),
        _ => None,
    }
}

/// 単項演算子を書き換える関数。`typeof` は宣言されていない名前を別に扱う（`visit_expression`）。
fn unary_call(op: UnaryOp) -> Option<&'static str> {
    match op {
        UnaryOp::Minus => Some(NEG),
        UnaryOp::Plus => Some(POS),
        UnaryOp::Tilde => Some(BITNOT),
        _ => None,
    }
}

/// 複合代入を書き換える関数。
fn compound_call(op: AssignOp) -> Option<&'static str> {
    match op {
        AssignOp::Add => Some(ADD),
        AssignOp::Sub => Some(SUB),
        AssignOp::Mul => Some(MUL),
        AssignOp::Div => Some(DIV),
        AssignOp::Mod => Some(MOD),
        AssignOp::And => Some(AND),
        AssignOp::Or => Some(OR),
        AssignOp::Xor => Some(XOR),
        AssignOp::Shl => Some(SHL),
        AssignOp::Shr => Some(SHR),
        AssignOp::Ushr => Some(USHR),
        _ => None,
    }
}

impl Finder {
    /// 文字列の `\uXXXX` は使えない（STD-B24 第二分冊 付属2 A2-5.4.2.1）。知らない
    /// エスケープの `\` は落とすので、`"\u3042"` は `"u3042"`。
    fn unicode_escapes(&mut self, span: boa_ast::Span) {
        let (Some(start), Some(end)) = (
            self.offsets.byte(span.start()),
            self.offsets.byte(span.end()),
        ) else {
            return;
        };
        if start >= end {
            return;
        }
        let raw = &self.offsets.source[self.char_index(start)..self.char_index(end)];
        let mut text = String::with_capacity(raw.len());
        let mut changed = false;
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == '\\' && i + 1 < raw.len() {
                if raw[i + 1] == 'u' {
                    changed = true;
                } else {
                    text.push('\\');
                    text.push(raw[i + 1]);
                    i += 1;
                }
            } else {
                text.push(raw[i]);
            }
            i += 1;
        }
        if changed {
            self.push(start, end, &text, Kind::Replace);
        }
    }

    /// `o.p op= r` と `o[k] op= r` を `__bml_assign(o, k, op, () => (r))` に。左辺の `o` と `k` は
    /// 一度だけ評価し、読んでから右辺を評価する（ECMA-262 第 2 版 11.13.2）。`o.p = op(o.p, r)`
    /// と写すと、`a[i++] += 1` の `i++` が二度走る。
    fn assign_once(
        &mut self,
        access: &boa_ast::expression::access::SimplePropertyAccess,
        name: &str,
        rhs: &Expression,
    ) -> bool {
        let (Some((os, key, ae)), Some(rs), Some(re)) =
            (self.object_and_key(access), self.start(rhs), self.end(rhs))
        else {
            return false;
        };
        if !(ae <= rs && rs <= re) {
            return false;
        }
        let open = self.opening(os, ASSIGN);
        self.push(os, os, &open, Kind::Open);
        for (start, end, text) in key {
            self.push(start, end, &text, Kind::Replace);
        }
        self.push(ae, rs, &format!(", {name}, () => ("), Kind::Replace);
        self.push(re, re, "))", Kind::Close);
        true
    }

    /// `++x`・`x--` と `++o[k]`・`o.p--`。名前は `__bml_pos(x = __bml_inc(x))` と
    /// `__bml_post(x, x = __bml_inc(x))`（前の値を数にして返す）に、プロパティは `o` と `k` を
    /// 一度だけ評価する `__bml_update(o, k, 1, 後置か)` にする。
    fn update(&mut self, node: &Expression, update: &boa_ast::expression::operator::Update) {
        let (step, delta, post) = match update.op() {
            UpdateOp::IncrementPre => (INC, 1, false),
            UpdateOp::IncrementPost => (INC, 1, true),
            UpdateOp::DecrementPre => (DEC, -1, false),
            UpdateOp::DecrementPost => (DEC, -1, true),
            #[allow(unreachable_patterns)]
            _ => return,
        };
        let (Some(us), Some(ue)) = (self.offsets.byte(node.span().start()), self.end(node)) else {
            return;
        };
        match update.target() {
            UpdateTarget::Identifier(id) => {
                let (Some(is), Some(ie)) = (
                    self.offsets.byte(id.span().start()),
                    self.offsets.byte(id.span().end()),
                ) else {
                    return;
                };
                let (start, end) = (us.min(is), ue.max(ie));
                let x: String = self.offsets.source[self.char_index(is)..self.char_index(ie)]
                    .iter()
                    .collect();
                // 括弧で始めると、前の行にセミコロンが無いとき前の式の呼び出しとして読まれる。
                let text = if post {
                    format!("{POST}({x}, {x} = {step}({x}))")
                } else {
                    format!("{POS}({x} = {step}({x}))")
                };
                let text = self.glue(start, text);
                self.push(start, end, &text, Kind::Replace);
            }
            UpdateTarget::PropertyAccess(PropertyAccess::Simple(access)) => {
                let Some((os, key, ae)) = self.object_and_key(access) else {
                    return;
                };
                let tail = format!(", {delta}, {post})");
                if post {
                    if !(ae <= ue) {
                        return;
                    }
                    let open = self.opening(os, UPDATE);
                    self.push(os, os, &open, Kind::Open);
                    self.push(ae, ue, &tail, Kind::Replace);
                } else {
                    if !(us <= os) {
                        return;
                    }
                    let open = self.opening(us, UPDATE);
                    self.push(us, os, &open, Kind::Replace);
                    self.push(ae, ae, &tail, Kind::Close);
                }
                for (start, end, text) in key {
                    self.push(start, end, &text, Kind::Replace);
                }
            }
            UpdateTarget::PropertyAccess(_) => {}
        }
    }

    /// `o.p` を `o, "p"` に、`o[k]` を `o, k` にする置き換えと、`o` の始まり、プロパティの終わり。
    fn object_and_key(
        &self,
        access: &boa_ast::expression::access::SimplePropertyAccess,
    ) -> Option<(usize, Replacements, usize)> {
        let (os, oe) = (self.start(access.target())?, self.end(access.target())?);
        let ae = self.end(&Expression::PropertyAccess(PropertyAccess::Simple(
            access.clone(),
        )))?;
        let key = match access.field() {
            PropertyAccessField::Const(field) => {
                let (fs, fe) = (
                    self.offsets.byte(field.span().start())?,
                    self.offsets.byte(field.span().end())?,
                );
                if !(oe <= fs && fs <= fe && fe <= ae) {
                    return None;
                }
                let name: String = self.offsets.source[self.char_index(fs)..self.char_index(fe)]
                    .iter()
                    .collect();
                vec![(oe, ae, format!(", \"{name}\""))]
            }
            PropertyAccessField::Expr(index) => {
                let (is, ie) = (self.start(index)?, self.end(index)?);
                if !(oe <= is && is <= ie && ie <= ae) {
                    return None;
                }
                vec![(oe, is, ", ".to_owned()), (ie, ae, String::new())]
            }
        };
        (os <= oe).then_some((os, key, ae))
    }

    /// `a + b + c` を `__bml_add(a, b, c)` に。同じ演算子が左に続く間はまとめる（入れ子の呼び出しが
    /// 深いと boa のスタックが溢れる）。関数は左から二つずつ計算するので、結果は入れ子と同じ。
    fn chain(&mut self, binary: &boa_ast::expression::operator::Binary) {
        let name = binary_call(binary.op()).unwrap_or(DIV);
        let mut operands = vec![binary.rhs()];
        let mut inner = Vec::new();
        let mut left = binary.lhs();
        while let Expression::Binary(lhs) = left
            && lhs.op() == binary.op()
        {
            inner.push(address(left));
            operands.push(lhs.rhs());
            left = lhs.lhs();
        }
        operands.push(left);
        operands.reverse();
        let Some(spans) = operands
            .iter()
            .map(|operand| Some((self.start(operand)?, self.end(operand)?)))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let ordered = spans.iter().all(|(start, end)| start <= end)
            && spans.windows(2).all(|pair| pair[0].1 <= pair[1].0);
        if !ordered {
            return;
        }
        self.chained.extend(inner);
        let (first, last) = (spans[0].0, spans[spans.len() - 1].1);
        let open = self.opening(first, name);
        self.push(first, first, &open, Kind::Open);
        for pair in spans.windows(2) {
            self.push(pair[0].1, pair[1].0, ", ", Kind::Replace);
        }
        self.push(last, last, ")", Kind::Close);
    }

    /// `at` に置く呼び出しの書き出し。
    fn opening(&self, at: usize, name: &str) -> String {
        self.glue(at, format!("{name}("))
    }

    /// `return a/b` のように、`at` の直前が識別子の文字なら空白を挟む。
    fn glue(&self, at: usize, text: String) -> String {
        let glued = self
            .offsets
            .source
            .get(self.char_index(at).wrapping_sub(1))
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '$');
        if glued { format!(" {text}") } else { text }
    }

    fn char_index(&self, byte: usize) -> usize {
        self.offsets
            .bytes
            .partition_point(|b| *b < byte)
            .min(self.offsets.source.len())
    }

    /// ノードの始まりのバイト位置。boa の span は呼び出しや添字でずれるので、子を辿って求める。
    fn start(&self, e: &Expression) -> Option<usize> {
        match e {
            Expression::Call(call) => self.start(call.function()),
            Expression::PropertyAccess(PropertyAccess::Simple(access)) => {
                self.start(access.target())
            }
            Expression::Binary(binary) => self.start(binary.lhs()),
            Expression::Assign(assign) => match assign.lhs() {
                AssignTarget::Identifier(id) => self.offsets.byte(id.span().start()),
                AssignTarget::Access(access) => {
                    self.start(&Expression::PropertyAccess(access.clone()))
                }
                AssignTarget::Pattern(_) => self.offsets.byte(e.span().start()),
            },
            Expression::Conditional(c) => self.start(c.condition()),
            _ => self.offsets.byte(e.span().start()),
        }
    }

    fn end(&self, e: &Expression) -> Option<usize> {
        match e {
            Expression::PropertyAccess(PropertyAccess::Simple(access)) => match access.field() {
                PropertyAccessField::Expr(index) => {
                    let after = self.end(index)?;
                    let mut i = self.char_index(after);
                    while self
                        .offsets
                        .source
                        .get(i)
                        .is_some_and(|c| c.is_whitespace())
                    {
                        i += 1;
                    }
                    if self.offsets.source.get(i) == Some(&']') {
                        self.offsets.bytes.get(i + 1).copied()
                    } else {
                        Some(after)
                    }
                }
                PropertyAccessField::Const(_) => self.offsets.byte(e.span().end()),
            },
            Expression::Binary(binary) => self.end(binary.rhs()),
            Expression::Assign(assign) => self.end(assign.rhs()),
            Expression::Unary(unary) => self.end(unary.target()),
            Expression::Conditional(c) => self.end(c.if_false()),
            Expression::Update(update) => {
                let own = self.offsets.byte(e.span().end());
                let target = match update.target() {
                    UpdateTarget::Identifier(id) => self.offsets.byte(id.span().end()),
                    UpdateTarget::PropertyAccess(access) => {
                        self.end(&Expression::PropertyAccess(access.clone()))
                    }
                };
                match (own, target) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                }
            }
            _ => self.offsets.byte(e.span().end()),
        }
    }
}

/// 後ろから当てる。同じ位置では置き換え → 閉じ（外側が先）→ 開き（内側が先）の順。
fn apply(source: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by(|a, b| {
        b.start.cmp(&a.start).then_with(|| {
            let rank = |e: &Edit| match e.kind {
                Kind::Replace => 0,
                Kind::Close => 1,
                Kind::Open => 2,
            };
            rank(a).cmp(&rank(b)).then_with(|| match a.kind {
                Kind::Close => a.order.cmp(&b.order),
                _ => b.order.cmp(&a.order),
            })
        })
    });
    let mut out = source.to_owned();
    for edit in edits {
        if edit.start > out.len() || edit.end > out.len() || edit.start > edit.end {
            continue;
        }
        out.replace_range(edit.start..edit.end, &edit.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_assignments_become_calls_even_when_chained() {
        let out = rewrite(
            "wBa.length=wBm.length=wBs.length=0; x[i].length = n + 1; if (a.length == 0) b = a.length;",
        );
        assert_eq!(
            out,
            "__bml_setlen(wBa, __bml_setlen(wBm, __bml_setlen(wBs, 0))); __bml_setlen(x[i], __bml_add(n, 1)); if (__bml_eq(a.length, 0)) b = a.length;"
        );
    }

    #[test]
    fn the_length_only_rewrite_leaves_divisions_alone() {
        let out = rewrite_length("a.length = 0; var x = i / 8; var t = new Foo();");
        assert_eq!(out, "__bml_setlen(a, 0); var x = i / 8; var t = new Foo();");
    }

    #[test]
    fn division_becomes_integer_division_and_new_tables_become_calls() {
        let out = rewrite(
            "var a = aTmp[i / 8]; x /= 2; var bt = new BinaryTable(\"/40/0000/a.btb\", \"1,S:1V\"); var t = new Date(); var s = \"a/b\\n\";",
        );
        assert_eq!(
            out,
            "var a = aTmp[__bml_div(i, 8)]; x = __bml_div(x, 2); var bt = BinaryTable(\"/40/0000/a.btb\", \"1,S:1V\"); var t = new Date(); var s = \"a/b\\n\";"
        );
    }

    #[test]
    fn the_four_operations_and_the_remainder_become_integer_calls() {
        assert_eq!(
            rewrite("x = a + b - c * d % e; s += \"x\"; n -= 1; n *= 2; n %= 3;"),
            "x = __bml_sub(__bml_add(a, b), __bml_mod(__bml_mul(c, d), e)); s = __bml_add(s, \"x\"); n = __bml_sub(n, 1); n = __bml_mul(n, 2); n = __bml_mod(n, 3);"
        );
        assert_eq!(
            rewrite("i++; j = -k; f(a == b);"),
            "__bml_post(i, i = __bml_inc(i)); j = __bml_neg(k); f(__bml_eq(a, b));"
        );
        assert_eq!(
            rewrite("a[i++] += 1; o.p *= x + 1; m[k][2] -= f();"),
            "__bml_assign(a, __bml_post(i, i = __bml_inc(i)), __bml_add, () => (1)); __bml_assign(o, \"p\", __bml_mul, () => (__bml_add(x, 1))); __bml_assign(m[k], 2, __bml_sub, () => (f()));"
        );
    }

    #[test]
    fn bitwise_unary_and_update_operators_become_calls() {
        assert_eq!(
            rewrite("x = a & b | c ^ d << 1 >> e >>> f; y = ~g + -h + +i - -1;"),
            "x = __bml_or(__bml_and(a, b), __bml_xor(c, __bml_ushr(__bml_shr(__bml_shl(d, 1), e), f))); y = __bml_sub(__bml_add(__bml_bitnot(g), __bml_neg(h), __bml_pos(i)), -1);"
        );
        assert_eq!(
            rewrite("n &= 1; n <<= 2; o.p >>>= 1; ++a[i]; o.p--; --x; function f(){return x++;}"),
            "n = __bml_and(n, 1); n = __bml_shl(n, 2); __bml_assign(o, \"p\", __bml_ushr, () => (1)); __bml_update(a, i, 1, false); __bml_update(o, \"p\", -1, true); __bml_pos(x = __bml_dec(x)); function f(){return __bml_post(x, x = __bml_inc(x));}"
        );
        assert_eq!(
            rewrite("if (a === b || !c) d = void e;"),
            "if (a === b || !c) d = void e;"
        );
    }

    #[test]
    fn a_prefix_update_after_a_line_without_a_semicolon_stays_a_statement() {
        assert_eq!(
            rewrite("i = 0\n++n\nf()\n--m"),
            "i = 0\n__bml_pos(n = __bml_inc(n))\nf()\n__bml_pos(m = __bml_dec(m))"
        );
    }

    #[test]
    fn a_run_of_the_same_operator_becomes_one_call() {
        assert_eq!(
            rewrite("s = a + b + c + d; t = (a + b) + c - d; u = a - b * c * d;"),
            "s = __bml_add(a, b, c, d); t = __bml_sub(__bml_add((__bml_add(a, b)), c), d); u = __bml_sub(a, __bml_mul(b, c, d));"
        );
    }

    #[test]
    fn nested_divisions_are_wrapped_from_the_outside() {
        assert_eq!(rewrite("y = a / b / c;"), "y = __bml_div(a, b, c);");
        assert_eq!(
            rewrite("function f(){return a/2;}"),
            "function f(){return __bml_div(a, 2);}"
        );
        assert_eq!(
            rewrite("y = (a + b) / (c / d);"),
            "y = __bml_div((__bml_add(a, b)), (__bml_div(c, d)));"
        );
    }

    #[test]
    fn lines_and_wide_characters_are_counted_the_way_the_lexer_counts() {
        let out = rewrite("var s = \"あいう\";\r\nvar n = 総 / 2;\n");
        assert_eq!(out, "var s = \"あいう\";\r\nvar n = __bml_div(総, 2);\n");
    }

    #[test]
    fn names_that_are_read_are_declared_at_the_end() {
        let out = rewrite_declaring("if (gRankNv2 != null) { f(gRankNv2.id); }");
        assert_eq!(
            out,
            "if (__bml_ne(gRankNv2, null)) { f(gRankNv2.id); }\n;var f,gRankNv2;"
        );
        let mut context = boa_engine::Context::default();
        context
            .eval(boa_engine::Source::from_bytes(&rewrite_declaring(
                "var seen = gNever;",
            )))
            .expect("an undeclared name reads as undefined");
    }

    #[test]
    fn comparisons_and_typeof_become_calls() {
        assert_eq!(
            rewrite(
                "if (a < b && c >= d + 1) x = typeof o.p; for (i = 0; i <= n; i++) {} y = p > q;"
            ),
            "if (__bml_lt(a, b) && __bml_ge(c, __bml_add(d, 1))) x = __bml_typeof(o.p); for (i = 0; __bml_le(i, n); __bml_post(i, i = __bml_inc(i))) {} y = __bml_gt(p, q);"
        );
        assert_eq!(
            rewrite("t = typeof gX; u = typeof(gY) == \"undefined\"; v = (k in o) == (a == b);"),
            "t = __bml_typeof(typeof gX == \"undefined\" ? void 0 : gX); u = __bml_eq(__bml_typeof(typeof (gY) == \"undefined\" ? void 0 : (gY)), \"undefined\"); v = __bml_eq((k in o), (__bml_eq(a, b)));"
        );
        assert_eq!(
            rewrite_length("if (a < b) t = typeof x;"),
            "if (a < b) t = typeof x;"
        );
    }

    #[test]
    fn unicode_escapes_in_strings_lose_their_backslash() {
        let source = r#"var s = "\u3042\\u"; var r = 'a\nb'; f("x" + "\u0041");"#;
        assert_eq!(
            rewrite(source),
            r#"var s = "u3042\\u"; var r = 'a\nb'; f(__bml_add("x", "u0041"));"#
        );
        assert_eq!(rewrite_length(source), source);
    }

    #[test]
    fn a_script_that_does_not_parse_is_left_alone() {
        assert_eq!(rewrite("var = ;"), "var = ;");
    }
}
