//! The supported grammar has one value type, i32. Collect all function
//! signatures first so a call never needs the callee's body to be checked.

use std::collections::HashMap;

#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub export: bool,
    pub params: Vec<String>,
    /// High-water mark of parameter and local slots across all lexical scopes.
    pub slots: usize,
    pub body: Expr,
}

#[derive(Debug)]
pub enum Expr {
    Lit(i32),
    /// A slot read. Parameters occupy the first slots, then scoped locals.
    Param(usize),
    Neg(Box<Expr>),
    Binary {
        left: Box<Expr>,
        op: BinOp,
        right: Box<Expr>,
    },
    Block {
        lets: Vec<(usize, Expr)>,
        tail: Box<Expr>,
    },
    Call(usize, Vec<Expr>),
    If {
        left: Box<Expr>,
        op: Cmp,
        right: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
}

#[derive(Clone, Copy, Debug)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

type Parsed<T> = Result<T, String>;

#[derive(Clone, Copy)]
struct Token<'s> {
    text: &'s str,
    offset: usize,
}

const EXCERPT_WIDTH: usize = 80;

/// Approximate terminal width for aligning the caret line. Wide CJK and emoji
/// characters occupy two columns; combining marks occupy none. Tabs are copied
/// verbatim into the caret line instead of being expanded.
fn display_width(c: char) -> usize {
    let cp = c as u32;
    let zero = matches!(
        cp,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    );
    let wide = matches!(
        cp,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    );
    if zero || (c.is_control() && c != '\t') {
        0
    } else if wide {
        2
    } else {
        1
    }
}

fn excerpt(chars: &[char], pos: usize) -> (String, String) {
    let total: usize = chars.iter().map(|&c| display_width(c)).sum();
    let (start, end) = if total <= EXCERPT_WIDTH {
        (0, chars.len())
    } else {
        // Keep context before the caret, then fill to the width budget.
        let mut start = pos;
        let mut before = 0;
        while start > 0 {
            let w = display_width(chars[start - 1]);
            if before + w > EXCERPT_WIDTH / 2 {
                break;
            }
            before += w;
            start -= 1;
        }
        let mut end = pos;
        let mut used = before;
        while end < chars.len() {
            let w = display_width(chars[end]);
            if used + w > EXCERPT_WIDTH - 6 {
                break;
            }
            used += w;
            end += 1;
        }
        (start, end)
    };
    let mut text = String::new();
    let mut caret = String::new();
    if start > 0 {
        text.push_str("...");
        caret.push_str("   ");
    }
    text.extend(&chars[start..end]);
    if end < chars.len() {
        text.push_str("...");
    }
    for &c in &chars[start..pos.min(end)] {
        if c == '\t' {
            caret.push('\t');
        } else {
            caret.extend(std::iter::repeat_n(' ', display_width(c)));
        }
    }
    caret.push('^');
    (text, caret)
}

fn diagnostic(src: &str, offset: usize, msg: &str) -> String {
    let prefix = &src[..offset];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let line_end = src[line_start..]
        .find('\n')
        .map_or(src.len(), |i| line_start + i);
    let line_text = src[line_start..line_end]
        .strip_suffix('\r')
        .unwrap_or(&src[line_start..line_end]);
    let chars: Vec<char> = line_text.chars().collect();
    let pos = prefix[line_start..].chars().count().min(chars.len());
    let col = pos + 1;
    let (text, caret) = excerpt(&chars, pos);
    let number = line.to_string();
    let pad = " ".repeat(number.len());
    let source = if text.is_empty() {
        format!("{number} |")
    } else {
        format!("{number} | {text}")
    };
    format!("{line}:{col}: {msg}\n{pad} |\n{source}\n{pad} | {caret}")
}

fn lex(src: &str) -> Parsed<Vec<Token<'_>>> {
    let mut tokens = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let tail = &bytes[i..];
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if tail.starts_with(b"//") {
            i += tail.iter().position(|&b| b == b'\n').unwrap_or(tail.len());
            continue;
        }
        if tail.starts_with(b"/*") {
            i += 2;
            let mut level = 1;
            while level > 0 {
                if i == bytes.len() {
                    return Err(diagnostic(src, start, "unterminated block comment"));
                }
                if bytes[i..].starts_with(b"/*") {
                    level += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    level -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
        } else if tail.starts_with(b"\"C\"") {
            i += 3;
        } else if matches!(tail.get(..2), Some(b"->" | b"==" | b"!=" | b"<=" | b">=")) {
            i += 2;
        } else if b"(){}[]#,:<>-+*;=".contains(&bytes[i]) {
            i += 1;
        } else {
            return Err(diagnostic(src, i, "unsupported character or literal"));
        }
        tokens.push(Token {
            text: &src[start..i],
            offset: start,
        });
    }
    // A stable end marker keeps errors on truncated input at the correct column.
    tokens.push(Token {
        text: "",
        offset: src.len(),
    });
    Ok(tokens)
}

struct Cursor<'a, 's> {
    src: &'s str,
    tokens: &'a [Token<'s>],
    i: usize,
}

impl<'s> Cursor<'_, 's> {
    fn token(&self) -> Token<'s> {
        self.tokens[self.i]
    }

    fn error(&self, msg: &str) -> String {
        diagnostic(self.src, self.token().offset, msg)
    }

    fn take(&mut self, s: &str) -> bool {
        if self.token().text == s {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, s: &str) -> Parsed<()> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.error(&format!("expected `{s}`")))
        }
    }

    fn name(&mut self) -> Parsed<&'s str> {
        let s = self.token().text;
        const RESERVED: &str = "as break const continue crate else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while async await dyn abstract become box do final macro override priv typeof unsized virtual yield try gen _";
        if !s.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
            || RESERVED.split_ascii_whitespace().any(|kw| kw == s)
        {
            return Err(self.error("expected an ASCII identifier"));
        }
        self.i += 1;
        Ok(s)
    }

    fn signature(&mut self) -> Parsed<Signature> {
        let export = self.take("#");
        if export {
            for s in [
                "[",
                "unsafe",
                "(",
                "no_mangle",
                ")",
                "]",
                "pub",
                "extern",
                "\"C\"",
            ] {
                self.expect(s)?;
            }
        }
        self.expect("fn")?;
        let at = self.token().offset;
        let name = self.name()?.to_owned();
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.take(")") {
            if params.len() == 6 {
                return Err(self.error("at most six i32 parameters are supported"));
            }
            let pos = self.token().offset;
            let id = self.name()?.to_owned();
            if params.contains(&id) {
                return Err(diagnostic(self.src, pos, "duplicate parameter"));
            }
            params.push(id);
            self.expect(":")?;
            self.expect("i32")?;
            if !self.take(",") {
                self.expect(")")?;
                break;
            }
        }
        self.expect("->")?;
        self.expect("i32")?;
        self.expect("{")?;
        let body_start = self.i;
        let mut braces = 1;
        while braces > 0 {
            match self.token().text {
                "" => return Err(self.error("expected `}` to close function")),
                "{" => braces += 1,
                "}" => braces -= 1,
                _ => {}
            }
            self.i += 1;
        }
        Ok(Signature {
            name,
            export,
            params,
            at,
            body_start,
        })
    }
}

struct Signature {
    name: String,
    export: bool,
    params: Vec<String>,
    at: usize,
    body_start: usize,
}

struct Body<'a, 's> {
    input: Cursor<'a, 's>,
    names: Vec<String>,
    slots: usize,
    symbols: &'a HashMap<String, (usize, usize)>,
    calls: &'a mut Vec<usize>,
}

// Syntactic depth limits recursive descent. Height separately bounds left-
// associative expressions, which grow even inside an iterative parse loop.
const LIMIT: usize = 64;
const MAX_SLOTS: usize = 512;
struct Tree {
    value: Expr,
    height: usize,
}

impl Body<'_, '_> {
    fn tree(&self, value: Expr, height: usize) -> Parsed<Tree> {
        if height > LIMIT {
            return Err(self.input.error("expression nesting limit (64) exceeded"));
        }
        Ok(Tree { value, height })
    }

    // Opening brace consumed by caller. Release locals at the closing brace.
    fn block(&mut self, depth: usize) -> Parsed<Tree> {
        if depth >= LIMIT {
            return Err(self.input.error("block nesting limit (64) exceeded"));
        }
        let mark = self.names.len();
        let mut lets = Vec::new();
        let mut height = 0;
        while self.input.take("let") {
            if self.names.len() >= MAX_SLOTS {
                return Err(self
                    .input
                    .error("at most 512 parameter and local slots are supported"));
            }
            let name = self.input.name()?.to_owned();
            if self.input.take(":") {
                self.input.expect("i32")?;
            }
            self.input.expect("=")?;
            // The old binding is still visible throughout the initializer.
            let init = self.expr(depth + 1, 0)?;
            self.input.expect(";")?;
            height = height.max(init.height);
            lets.push((self.names.len(), init.value));
            self.names.push(name);
            self.slots = self.slots.max(self.names.len());
        }
        // Rust treats an unparenthesized block or if at statement start
        // as a complete statement. A trailing arithmetic operator cannot
        // extend it here. Initializers and parenthesized expressions still
        // use the ordinary precedence rules.
        let tail = if matches!(self.input.token().text, "{" | "if") {
            self.atom(depth)?
        } else {
            self.expr(depth, 0)?
        };
        self.input.expect("}")?;
        self.names.truncate(mark);
        if lets.is_empty() {
            return Ok(tail);
        }
        self.tree(
            Expr::Block {
                lets,
                tail: Box::new(tail.value),
            },
            1 + height.max(tail.height),
        )
    }

    fn expr(&mut self, depth: usize, min_prec: u8) -> Parsed<Tree> {
        if depth >= LIMIT {
            return Err(self.input.error("expression nesting limit (64) exceeded"));
        }
        let mut lhs = self.atom(depth)?;
        loop {
            let (op, prec) = match self.input.token().text {
                "+" => (BinOp::Add, 1),
                "-" => (BinOp::Sub, 1),
                "*" => (BinOp::Mul, 2),
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.input.i += 1;
            let rhs = self.expr(depth + 1, prec + 1)?;
            let height = 1 + lhs.height.max(rhs.height);
            lhs = self.tree(
                Expr::Binary {
                    left: Box::new(lhs.value),
                    op,
                    right: Box::new(rhs.value),
                },
                height,
            )?;
        }
        Ok(lhs)
    }

    fn atom(&mut self, depth: usize) -> Parsed<Tree> {
        if self.input.take("{") {
            return self.block(depth + 1);
        }
        if self.input.take("if") {
            let (left, op, right) = self.condition(depth + 1)?;
            self.input.expect("{")?;
            let yes = self.block(depth + 1)?;
            self.input.expect("else")?;
            self.input.expect("{")?;
            let no = self.block(depth + 1)?;
            let height = 1 + left.height.max(right.height).max(yes.height).max(no.height);
            return self.tree(
                Expr::If {
                    left: Box::new(left.value),
                    op,
                    right: Box::new(right.value),
                    yes: Box::new(yes.value),
                    no: Box::new(no.value),
                },
                height,
            );
        }
        if self.input.take("(") {
            let value = self.expr(depth + 1, 0)?;
            self.input.expect(")")?;
            return Ok(value);
        }
        let first = self.input.token();
        let neg = self.input.take("-");
        let digits = self.input.token().text;
        // Parse the sign together with a literal to admit -2147483648.
        if digits.starts_with(|c: char| c.is_ascii_digit()) {
            // Match rustc's decimal literal grammar: digits with optional
            // underscore separators after the first digit. Suffixes and
            // other bases remain outside the supported subset.
            if !digits
                .bytes()
                .skip(1)
                .all(|c| c.is_ascii_digit() || c == b'_')
            {
                return Err(self.input.error("expected decimal digits without suffix"));
            }
            let clean: String = digits.chars().filter(|&c| c != '_').collect();
            let number = if neg { format!("-{clean}") } else { clean };
            let n = number.parse::<i32>().map_err(|_| {
                diagnostic(self.input.src, first.offset, "integer outside i32 range")
            })?;
            self.input.i += 1;
            return self.tree(Expr::Lit(n), 1);
        }
        if neg {
            if digits == "-" {
                return Err(self.input.error("parenthesize nested unary negation"));
            }
            let value = self.expr(depth + 1, 3)?;
            return self.tree(Expr::Neg(Box::new(value.value)), value.height + 1);
        }
        let name = self.input.name()?;
        if let Some(i) = self.names.iter().rposition(|p| p == name) {
            if self.input.token().text == "(" {
                return Err(self.input.error("cannot call an i32 binding"));
            }
            return self.tree(Expr::Param(i), 1);
        }
        let &(callee, arity) = self.symbols.get(name).ok_or_else(|| {
            diagnostic(
                self.input.src,
                first.offset,
                &format!("unknown name `{name}`"),
            )
        })?;
        self.input.expect("(")?;
        let mut args = Vec::new();
        let mut height = 0;
        while !self.input.take(")") {
            if args.len() == arity {
                return Err(self
                    .input
                    .error(&format!("too many arguments for `{name}`")));
            }
            let arg = self.expr(depth + 1, 0)?;
            height = height.max(arg.height);
            args.push(arg.value);
            if !self.input.take(",") {
                self.input.expect(")")?;
                break;
            }
        }
        if args.len() != arity {
            return Err(diagnostic(
                self.input.src,
                first.offset,
                &format!(
                    "expected {arity} arguments for `{name}`, got {}",
                    args.len()
                ),
            ));
        }
        self.calls.push(callee);
        self.tree(Expr::Call(callee, args), height + 1)
    }

    fn condition(&mut self, mut depth: usize) -> Parsed<(Tree, Cmp, Tree)> {
        // Distinguish `if (a) > b` from `if (a > b)` without backtracking.
        let mut wrappers = 0;
        while self.input.token().text == "(" {
            if depth >= LIMIT {
                return Err(self.input.error("condition nesting limit (64) exceeded"));
            }
            let mut level = 0;
            let mut end = None;
            for (n, t) in self.input.tokens[self.input.i..].iter().enumerate() {
                match t.text {
                    "(" => level += 1,
                    ")" => {
                        level -= 1;
                        if level == 0 {
                            end = Some(self.input.i + n);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let idx = end.ok_or_else(|| self.input.error("unclosed condition"))?;
            if !matches!(self.input.tokens[idx + 1].text, "{" | ")") {
                break;
            }
            self.input.i += 1;
            depth += 1;
            wrappers += 1;
        }
        let left = self.expr(depth, 0)?;
        let op = match self.input.token().text {
            "==" => Cmp::Eq,
            "!=" => Cmp::Ne,
            "<" => Cmp::Lt,
            "<=" => Cmp::Le,
            ">" => Cmp::Gt,
            ">=" => Cmp::Ge,
            _ => return Err(self.input.error("expected an i32 comparison in `if`")),
        };
        self.input.i += 1;
        let right = self.expr(depth, 0)?;
        for _ in 0..wrappers {
            self.input.expect(")")?;
        }
        Ok((left, op, right))
    }
}

/// Parse and check every declaration, including private and unreachable bodies.
pub fn parse(source: &str) -> Parsed<Vec<Function>> {
    let tokens = lex(source)?;
    let mut cursor = Cursor {
        src: source,
        tokens: &tokens,
        i: 0,
    };
    let mut signatures = Vec::new();
    let mut symbols = HashMap::new();
    while !cursor.token().text.is_empty() {
        let sig = cursor.signature()?;
        if symbols
            .insert(sig.name.clone(), (signatures.len(), sig.params.len()))
            .is_some()
        {
            return Err(diagnostic(source, sig.at, "duplicate function name"));
        }
        signatures.push(sig);
    }
    if signatures.is_empty() {
        return Err(cursor.error("expected a function"));
    }
    let mut functions = Vec::new();
    let mut calls = vec![Vec::new(); signatures.len()];
    for (i, s) in signatures.iter().enumerate() {
        let mut parser = Body {
            input: Cursor {
                src: source,
                tokens: &tokens,
                i: s.body_start,
            },
            names: s.params.clone(),
            slots: s.params.len(),
            symbols: &symbols,
            calls: &mut calls[i],
        };
        let body = parser.block(0)?.value;
        functions.push(Function {
            name: s.name.clone(),
            export: s.export,
            params: s.params.clone(),
            slots: parser.slots,
            body,
        });
    }
    // Remove leaves iteratively to avoid consuming the host stack on a long
    // chain of calls. Remaining nodes reach at least one recursive function.
    let mut incoming = vec![Vec::new(); calls.len()];
    let mut remaining: Vec<_> = calls.iter().map(Vec::len).collect();
    let mut todo = Vec::new();
    for (i, list) in calls.iter().enumerate() {
        if list.is_empty() {
            todo.push(i);
        }
        for &target in list {
            incoming[target].push(i);
        }
    }
    while let Some(i) = todo.pop() {
        for &caller in &incoming[i] {
            remaining[caller] -= 1;
            if remaining[caller] == 0 {
                todo.push(caller);
            }
        }
    }
    if let Some(i) = remaining.iter().position(|&n| n > 0) {
        return Err(diagnostic(
            source,
            signatures[i].at,
            "recursive call graphs are unsupported",
        ));
    }
    Ok(functions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_call_and_nested_comments() {
        let f = parse(
            r#"
            #[unsafe(no_mangle)] pub extern "C" fn compute() -> i32 {
                max(42, /* outer /* inner */ } */ 17,)
            }
            // Signed maximum
            fn max(a: i32, b: i32) -> i32 { if (a > b) { a } else { b } }
        "#,
        )
        .unwrap();
        assert!(f[0].export);
        assert!(matches!(&f[0].body,Expr::Call(1,v) if v.len()==2));
        assert!(matches!(&f[1].body, Expr::If { op: Cmp::Gt, .. }));
    }

    #[test]
    fn bounds_and_parentheses() {
        let f = parse("fn f(x:i32)->i32{if (x) <= -2147483648 { (x) } else {2147483647}}").unwrap();
        assert!(matches!(&f[0].body, Expr::If { op: Cmp::Le, .. }));
        for n in ["2147483648", "-2147483649", "12u8", "--2"] {
            assert!(parse(&format!("fn f()->i32{{{n}}}")).is_err());
        }
    }

    #[test]
    fn decimal_literals_accept_underscore_separators() {
        for (literal, value) in [
            ("1_000", 1000),
            ("1__000", 1000),
            ("1_", 1),
            ("2_147_483_647", i32::MAX),
            ("-2_147_483_648", i32::MIN),
        ] {
            let f = parse(&format!("fn f()->i32{{{literal}}}")).unwrap();
            assert!(
                matches!(&f[0].body, Expr::Lit(n) if *n == value),
                "{literal}"
            );
        }
        for bad in [
            "2_147_483_648",
            "-2_147_483_649",
            "1_000u8",
            "1_000x",
            "1_a",
        ] {
            assert!(parse(&format!("fn f()->i32{{{bad}}}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn underscore_identifiers_stay_distinct_from_literals() {
        let f = parse("fn f(_1:i32)->i32{_1}").unwrap();
        assert!(matches!(&f[0].body, Expr::Param(0)));
        let err = parse("fn f()->i32{_1}").unwrap_err();
        assert!(err.starts_with("1:13: unknown name `_1`"), "{err}");
        assert!(parse("fn f()->i32{-_1}")
            .unwrap_err()
            .contains("unknown name `_1`"));
    }

    #[test]
    fn diagnostics_include_location() {
        assert!(parse("fn f()->i32{\n  unknown() }")
            .unwrap_err()
            .starts_with("2:3:"));
        assert!(parse("/* nested /* closed */")
            .unwrap_err()
            .starts_with("1:1:"));
    }

    #[test]
    fn diagnostics_show_excerpt_and_caret() {
        let err = parse("fn f() -> i32 {\n  unknown()\n}\n").unwrap_err();
        assert_eq!(
            err,
            "2:3: unknown name `unknown`\n  |\n2 |   unknown()\n  |   ^"
        );
        let err = parse("fn f() -> i32 {\n").unwrap_err();
        assert_eq!(err, "2:1: expected `}` to close function\n  |\n2 |\n  | ^");
    }

    #[test]
    fn long_lines_are_truncated_around_the_caret() {
        let long = format!("fn f()->i32{{{}}}", "1+".repeat(200));
        let err = parse(&long).unwrap_err();
        assert!(err.lines().all(|l| l.chars().count() <= 88), "{err}");
        assert!(err.lines().last().unwrap().ends_with('^'), "{err}");
    }

    #[test]
    fn reject_invalid_or_unsupported_programs() {
        for program in [
            "fn f(a:i32,a:i32)->i32{a}",
            "fn f()->i32{2} fn f()->i32{3}",
            "fn f()->i32{g(0)} fn g()->i32{42}",
            "fn f(a:i32)->i32{a} fn g()->i32{f()}",
            "fn f(x:i32)->i32{x()}",
            "fn f()->i32{g()} fn g()->i32{f()}",
            "fn f()->i32{if 1 {2} else {3}}",
            "fn f()->u32{0}",
            "fn f()->i32{1 / 2}",
            "fn f()->i32{1",
            "fn f()->i32{if 1 > 0 {2}}",
            "fn if()->i32{1}",
        ] {
            assert!(parse(program).is_err(), "{program}");
        }
    }

    #[test]
    fn block_at_statement_start_requires_parentheses_before_arithmetic() {
        for expr in ["if x>0 {1} else {2}", "{1}"] {
            for op in ["+", "-", "*"] {
                let check = |tail: &str| parse(&format!("fn f(x:i32)->i32{{{tail}}}"));
                assert!(check(&format!("{expr} {op} 3")).is_err());
                assert!(check(&format!("({expr}) {op} 3")).is_ok());
                assert!(check(&format!("let y={expr} {op} 3; y")).is_ok());
            }
        }
    }

    #[test]
    fn bounded_expression_depth() {
        let expr = format!("{}0{}", "(".repeat(200), ")".repeat(200));
        assert!(parse(&format!("fn f()->i32{{{expr}}}")).is_err());
    }

    #[test]
    fn shadowing_starts_after_the_initializer() {
        let f = parse("fn f(x:i32)->i32 { let x:i32=x; let x=x; x }").unwrap();
        assert_eq!(f[0].slots, 3);
        let Expr::Block { lets, tail } = &f[0].body else {
            panic!("expected local bindings")
        };
        assert!(matches!(
            lets.as_slice(),
            [(1, Expr::Param(0)), (2, Expr::Param(1))]
        ));
        assert!(matches!(**tail, Expr::Param(2)));
    }

    #[test]
    fn slots_are_reused_across_sibling_scopes() {
        let f = parse(
            "fn f(x:i32)->i32 {
            let y = {let z = x; z};
            if (x * 2 + 1 >= y) {let x=-y; x} else {let y=x; y}
        }",
        )
        .unwrap();
        assert_eq!(f[0].slots, 3);
        let Expr::Block { tail, .. } = &f[0].body else {
            panic!("expected a block")
        };
        let Expr::If { yes, no, .. } = &**tail else {
            panic!("expected a branch")
        };
        for arm in [yes, no] {
            let Expr::Block { lets, tail } = &**arm else {
                panic!("expected a branch scope")
            };
            assert_eq!(lets[0].0, 2);
            assert!(matches!(**tail, Expr::Param(2)));
        }
    }

    #[test]
    fn binary_precedence_and_associativity() {
        let f = parse("fn f(x:i32)->i32 { -x - 3 - 2 * (x+1) }").unwrap();
        let Expr::Binary {
            op: BinOp::Sub,
            left,
            right,
        } = &f[0].body
        else {
            panic!("expected subtraction")
        };
        assert!(
            matches!(&**left,Expr::Binary{op:BinOp::Sub,left,..} if matches!(**left, Expr::Neg(_)))
        );
        assert!(
            matches!(&**right,Expr::Binary{op:BinOp::Mul,right,..} if matches!(**right,Expr::Binary{op:BinOp::Add,..}))
        );
    }

    #[test]
    fn reject_invalid_bindings_and_scope_leaks() {
        for body in [
            "let x=x; x",
            "let mut x=0; x",
            "let x:u32=0; x",
            "let x; x",
            "let x=1 x",
            "let x=1;",
            "let x=1; x=2; x",
            "let x=1; x()",
            "let y={let x=1;x};x",
            "if 1>0{let x=1;x}else{x}",
            "let x=2; x +",
        ] {
            assert!(parse(&format!("fn f()->i32{{{body}}}")).is_err(), "{body}");
        }
    }

    #[test]
    fn left_associative_chains_and_slot_counts_are_bounded() {
        let terms = "1+".repeat(5000);
        assert!(parse(&format!("fn f()->i32{{{terms}1}}")).is_err());
        let bindings = "let x=1;".repeat(512);
        let f = parse(&format!("fn f()->i32{{{bindings}x}}")).unwrap();
        assert_eq!(f[0].slots, 512);
        assert!(parse(&format!("fn f(y:i32)->i32{{{bindings}x}}")).is_err());
    }
}
