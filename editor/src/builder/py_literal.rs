use std::{collections::BTreeMap, fmt::Write as _};

use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum PyValue {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Tuple(Vec<PyValue>),
    List(Vec<PyValue>),
    Dict(Vec<(PyValue, PyValue)>),
}

impl PyValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(i) => Some(*i as f64),
            Self::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_seq(&self) -> Option<&[PyValue]> {
        match self {
            Self::Tuple(items) | Self::List(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn as_dict(&self) -> Option<&[(PyValue, PyValue)]> {
        match self {
            Self::Dict(entries) => Some(entries.as_slice()),
            _ => None,
        }
    }

    pub fn dict_get(&self, key: &str) -> Option<&PyValue> {
        self.as_dict()?.iter().find_map(|(k, v)| match k {
            PyValue::Str(s) if s == key => Some(v),
            _ => None,
        })
    }
}

pub fn py_value_to_json(val: &PyValue) -> Value {
    match val {
        PyValue::None => Value::Null,
        PyValue::Bool(b) => Value::Bool(*b),
        PyValue::Int(i) => Value::Number((*i).into()),
        PyValue::Float(f) => serde_json::Number::from_f64(*f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        PyValue::Str(s) => Value::String(s.clone()),
        PyValue::Tuple(items) | PyValue::List(items) => {
            Value::Array(items.iter().map(py_value_to_json).collect())
        }
        PyValue::Dict(entries) => {
            let mut map = Map::new();
            for (k, v) in entries {
                let key = match k {
                    PyValue::Str(s) => s.clone(),
                    PyValue::Int(i) => i.to_string(),
                    PyValue::Bool(b) => b.to_string(),
                    _ => format!("{k:?}"),
                };
                map.insert(key, py_value_to_json(v));
            }
            Value::Object(map)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    LShift,
    Newline,
}

fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let chars: Vec<char> = source.chars().collect();
    let len = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < len {
        let ch = chars[i];
        if ch == ' ' || ch == '\t' || ch == '\r' {
            i += 1;
            continue;
        }
        if ch == '\\' && i + 1 < len && (chars[i + 1] == '\n' || (chars[i + 1] == '\r' && i + 2 < len && chars[i + 2] == '\n')) {
            i += if chars[i + 1] == '\r' { 3 } else { 2 };
            continue;
        }
        if ch == '\n' {
            tokens.push(Token::Newline);
            i += 1;
            continue;
        }
        if ch == '#' {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // 字符串前缀 u"...", u'...', r"...", b"..."
        if matches!(ch, 'u' | 'U' | 'r' | 'R' | 'b' | 'B')
            && i + 1 < len
            && matches!(chars[i + 1], '"' | '\'')
        {
            let raw = matches!(ch, 'r' | 'R');
            i += 1;
            let (s, next) = parse_string(&chars, i, raw)?;
            tokens.push(Token::Str(s));
            i = next;
            continue;
        }
        if matches!(ch, '"' | '\'') {
            let (s, next) = parse_string(&chars, i, false)?;
            tokens.push(Token::Str(s));
            i = next;
            continue;
        }

        if ch.is_ascii_digit() || (ch == '.' && i + 1 < len && chars[i + 1].is_ascii_digit()) {
            let (tok, next) = parse_number(&chars, i)?;
            tokens.push(tok);
            i = next;
            continue;
        }

        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(Token::Ident(ident));
            continue;
        }

        if ch == '<' && i + 1 < len && chars[i + 1] == '<' {
            tokens.push(Token::LShift);
            i += 2;
            continue;
        }

        let single = match ch {
            '(' => Some(Token::LParen),
            ')' => Some(Token::RParen),
            '[' => Some(Token::LBracket),
            ']' => Some(Token::RBracket),
            '{' => Some(Token::LBrace),
            '}' => Some(Token::RBrace),
            ',' => Some(Token::Comma),
            ':' => Some(Token::Colon),
            '=' => Some(Token::Assign),
            '+' => Some(Token::Plus),
            '-' => Some(Token::Minus),
            '*' => Some(Token::Star),
            '/' => Some(Token::Slash),
            _ => None,
        };
        if let Some(tok) = single {
            tokens.push(tok);
            i += 1;
        } else {
            return Err(format!("Python 字面量包含未识别字符：{ch:?}"));
        }
    }

    Ok(tokens)
}

fn parse_string(chars: &[char], start: usize, raw: bool) -> Result<(String, usize), String> {
    let quote = chars[start];
    let len = chars.len();
    let triple = start + 2 < len && chars[start + 1] == quote && chars[start + 2] == quote;
    let mut i = start + if triple { 3 } else { 1 };
    let mut out = String::new();

    while i < len {
        let ch = chars[i];
        if triple {
            if ch == quote && i + 2 < len && chars[i + 1] == quote && chars[i + 2] == quote {
                return Ok((out, i + 3));
            }
        } else if ch == quote {
            return Ok((out, i + 1));
        } else if ch == '\n' {
            return Err("单行 Python 字符串意外换行".into());
        }

        if !raw && ch == '\\' {
            i += 1;
            if i >= len {
                return Err("Python 字符串转义未闭合".into());
            }
            let esc = chars[i];
            i += 1;
            match esc {
                '\\' => out.push('\\'),
                '\'' => out.push('\''),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'a' => out.push('\x07'),
                'b' => out.push('\x08'),
                'f' => out.push('\x0c'),
                'v' => out.push('\x0b'),
                '\n' => {}
                '\r' if i < len && chars[i] == '\n' => {
                    i += 1;
                }
                'x' => {
                    let code = parse_hex_escape(chars, &mut i, 2)?;
                    let c = char::from_u32(code).ok_or("无效的 \\x 转义")?;
                    out.push(c);
                }
                'u' => {
                    let code = parse_hex_escape(chars, &mut i, 4)?;
                    let c = char::from_u32(code).ok_or("无效的 \\u 转义")?;
                    out.push(c);
                }
                'U' => {
                    let code = parse_hex_escape(chars, &mut i, 8)?;
                    let c = char::from_u32(code).ok_or("无效的 \\U 转义")?;
                    out.push(c);
                }
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    Err("Python 字符串未闭合".into())
}

fn parse_hex_escape(chars: &[char], idx: &mut usize, digits: usize) -> Result<u32, String> {
    if *idx + digits > chars.len() {
        return Err("Python 十六进制转义长度不足".into());
    }
    let slice: String = chars[*idx..*idx + digits].iter().collect();
    *idx += digits;
    u32::from_str_radix(&slice, 16).map_err(|_| format!("无效十六进制转义：{slice}"))
}

fn parse_number(chars: &[char], start: usize) -> Result<(Token, usize), String> {
    let len = chars.len();
    let mut i = start;

    if chars[i] == '0' && i + 1 < len && matches!(chars[i + 1], 'x' | 'X') {
        i += 2;
        let hex_start = i;
        while i < len && (chars[i].is_ascii_hexdigit() || chars[i] == '_') {
            i += 1;
        }
        let s: String = chars[hex_start..i].iter().filter(|&&c| c != '_').collect();
        let val = i64::from_str_radix(&s, 16).map_err(|e| format!("十六进制整数解析失败：{e}"))?;
        return Ok((Token::Int(val), i));
    }

    let mut is_float = false;
    while i < len {
        let ch = chars[i];
        if ch.is_ascii_digit() || ch == '_' {
            i += 1;
        } else if ch == '.' {
            is_float = true;
            i += 1;
        } else if matches!(ch, 'e' | 'E') {
            is_float = true;
            i += 1;
            if i < len && matches!(chars[i], '+' | '-') {
                i += 1;
            }
        } else {
            break;
        }
    }

    let raw: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
    if is_float {
        let val: f64 = raw.parse().map_err(|e| format!("浮点数解析失败 {raw}：{e}"))?;
        Ok((Token::Float(val), i))
    } else {
        let val: i64 = raw.parse().map_err(|e| format!("整数解析失败 {raw}：{e}"))?;
        Ok((Token::Int(val), i))
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Some(Token::Newline)) {
            self.pos += 1;
        }
    }

    fn parse_expr(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        self.parse_shift(inside_parens)
    }

    fn parse_shift(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        let mut lhs = self.parse_add(inside_parens)?;
        loop {
            if inside_parens {
                self.skip_newlines();
            }
            if matches!(self.peek(), Some(Token::LShift)) {
                self.pos += 1;
                if inside_parens {
                    self.skip_newlines();
                }
                let rhs = self.parse_add(inside_parens)?;
                let (PyValue::Int(a), PyValue::Int(b)) = (&lhs, &rhs) else {
                    return Err("左移运算仅支持整数".into());
                };
                lhs = PyValue::Int(a.wrapping_shl((*b).clamp(0, 63) as u32));
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_add(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        let mut lhs = self.parse_mul(inside_parens)?;
        loop {
            if inside_parens {
                self.skip_newlines();
            }
            let op = match self.peek() {
                Some(Token::Plus) => true,
                Some(Token::Minus) => false,
                _ => break,
            };
            self.pos += 1;
            if inside_parens {
                self.skip_newlines();
            }
            let rhs = self.parse_mul(inside_parens)?;
            lhs = match (&lhs, &rhs) {
                (PyValue::Int(a), PyValue::Int(b)) => {
                    PyValue::Int(if op { a + b } else { a - b })
                }
                (PyValue::Str(a), PyValue::Str(b)) if op => PyValue::Str(format!("{a}{b}")),
                (PyValue::Tuple(a), PyValue::Tuple(b)) if op => {
                    let mut combined = a.clone();
                    combined.extend(b.iter().cloned());
                    PyValue::Tuple(combined)
                }
                _ => {
                    let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) else {
                        return Err("不支持的加减运算操作数".into());
                    };
                    PyValue::Float(if op { a + b } else { a - b })
                }
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        let mut lhs = self.parse_unary(inside_parens)?;
        loop {
            if inside_parens {
                self.skip_newlines();
            }
            let kind = match self.peek() {
                Some(Token::Star) => '*',
                Some(Token::Slash) => '/',
                _ => break,
            };
            self.pos += 1;
            if inside_parens {
                self.skip_newlines();
            }
            let rhs = self.parse_unary(inside_parens)?;
            lhs = match (kind, &lhs, &rhs) {
                ('*', PyValue::Int(a), PyValue::Int(b)) => PyValue::Int(a * b),
                ('*', _, _) => {
                    let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) else {
                        return Err("不支持的乘法操作数".into());
                    };
                    PyValue::Float(a * b)
                }
                ('/', _, _) => {
                    let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) else {
                        return Err("不支持的除法操作数".into());
                    };
                    if b == 0.0 {
                        return Err("Python 字面量出现除零".into());
                    }
                    PyValue::Float(a / b)
                }
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        if inside_parens {
            self.skip_newlines();
        }
        match self.peek() {
            Some(Token::Minus) => {
                self.pos += 1;
                match self.parse_unary(inside_parens)? {
                    PyValue::Int(i) => Ok(PyValue::Int(-i)),
                    PyValue::Float(f) => Ok(PyValue::Float(-f)),
                    _ => Err("负号仅支持数值".into()),
                }
            }
            Some(Token::Plus) => {
                self.pos += 1;
                self.parse_unary(inside_parens)
            }
            _ => self.parse_atom(inside_parens),
        }
    }

    fn parse_atom(&mut self, inside_parens: bool) -> Result<PyValue, String> {
        if inside_parens {
            self.skip_newlines();
        }
        let tok = self.peek().ok_or("Python 表达式意外结束")?.clone();
        self.pos += 1;
        match tok {
            Token::Int(i) => Ok(PyValue::Int(i)),
            Token::Float(f) => Ok(PyValue::Float(f)),
            Token::Str(mut s) => {
                loop {
                    if inside_parens {
                        self.skip_newlines();
                    }
                    if let Some(Token::Str(next)) = self.peek() {
                        s.push_str(next);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Ok(PyValue::Str(s))
            }
            Token::Ident(name) => match name.as_str() {
                "None" => Ok(PyValue::None),
                "True" => Ok(PyValue::Bool(true)),
                "False" => Ok(PyValue::Bool(false)),
                other => Err(format!("不支持的 Python 标识符字面量：{other}")),
            },
            Token::LParen => {
                self.skip_newlines();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                    return Ok(PyValue::Tuple(Vec::new()));
                }
                let first = self.parse_expr(true)?;
                self.skip_newlines();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                    return Ok(first);
                }
                let mut items = vec![first];
                while matches!(self.peek(), Some(Token::Comma)) {
                    self.pos += 1;
                    self.skip_newlines();
                    if matches!(self.peek(), Some(Token::RParen)) {
                        break;
                    }
                    items.push(self.parse_expr(true)?);
                    self.skip_newlines();
                }
                if !matches!(self.peek(), Some(Token::RParen)) {
                    return Err("Python 元组缺少右括号 ')'".into());
                }
                self.pos += 1;
                Ok(PyValue::Tuple(items))
            }
            Token::LBracket => {
                self.skip_newlines();
                let mut items = Vec::new();
                while !matches!(self.peek(), Some(Token::RBracket)) {
                    items.push(self.parse_expr(true)?);
                    self.skip_newlines();
                    if matches!(self.peek(), Some(Token::Comma)) {
                        self.pos += 1;
                        self.skip_newlines();
                    } else {
                        break;
                    }
                }
                if !matches!(self.peek(), Some(Token::RBracket)) {
                    return Err("Python 列表缺少右括号 ']'".into());
                }
                self.pos += 1;
                Ok(PyValue::List(items))
            }
            Token::LBrace => {
                self.skip_newlines();
                let mut entries = Vec::new();
                while !matches!(self.peek(), Some(Token::RBrace)) {
                    let key = self.parse_expr(true)?;
                    self.skip_newlines();
                    if !matches!(self.peek(), Some(Token::Colon)) {
                        return Err("Python 字典缺少冒号 ':'".into());
                    }
                    self.pos += 1;
                    self.skip_newlines();
                    let val = self.parse_expr(true)?;
                    entries.push((key, val));
                    self.skip_newlines();
                    if matches!(self.peek(), Some(Token::Comma)) {
                        self.pos += 1;
                        self.skip_newlines();
                    } else {
                        break;
                    }
                }
                if !matches!(self.peek(), Some(Token::RBrace)) {
                    return Err("Python 字典缺少右括号 '}'".into());
                }
                self.pos += 1;
                Ok(PyValue::Dict(entries))
            }
            other => Err(format!("Python 字面量语法错误：{other:?}")),
        }
    }
}

/// 从 Python 源文件提取顶层变量赋值（跳过 import、docstring、函数与嵌套语句）。
pub fn extract_top_level_assignment(source: &str, name: &str) -> Result<PyValue, String> {
    let tokens = tokenize(source)?;
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut at_line_start = true;
    let mut found: Option<PyValue> = None;

    while i < tokens.len() {
        match &tokens[i] {
            Token::Newline => {
                at_line_start = true;
                i += 1;
            }
            Token::LParen | Token::LBracket | Token::LBrace => {
                depth += 1;
                at_line_start = false;
                i += 1;
            }
            Token::RParen | Token::RBracket | Token::RBrace => {
                depth = (depth - 1).max(0);
                at_line_start = false;
                i += 1;
            }
            Token::Ident(ident)
                if at_line_start
                    && depth == 0
                    && ident == name
                    && matches!(tokens.get(i + 1), Some(Token::Assign)) =>
            {
                let mut parser = Parser {
                    tokens: &tokens,
                    pos: i + 2,
                };
                let value = parser.parse_expr(false)?;
                found = Some(value);
                i = parser.pos;
                at_line_start = false;
            }
            _ => {
                at_line_start = false;
                i += 1;
            }
        }
    }

    found.ok_or_else(|| format!("未在 Python 文件中找到顶层赋值 {name}"))
}

pub fn format_py_float(value: f64) -> String {
    if value == 0.0 {
        return "0.0".to_owned();
    }
    let s = format!("{value}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

pub fn py_ascii_unicode_literal(ch: char) -> String {
    match ch {
        '\'' => "u'\\''".to_owned(),
        '\\' => "u'\\\\'".to_owned(),
        '\n' => "u'\\n'".to_owned(),
        '\r' => "u'\\r'".to_owned(),
        '\t' => "u'\\t'".to_owned(),
        c if c.is_ascii() && !c.is_ascii_control() => format!("u'{c}'"),
        c => {
            let code = c as u32;
            if code <= 0xff {
                format!("u'\\x{code:02x}'")
            } else if code <= 0xffff {
                format!("u'\\u{code:04x}'")
            } else {
                format!("u'\\U{code:08x}'")
            }
        }
    }
}

fn format_py_json_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
        Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                i.to_string()
            } else if let Some(u) = num.as_u64() {
                u.to_string()
            } else if let Some(f) = num.as_f64() {
                format_py_float(f)
            } else {
                num.to_string()
            }
        }
        Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned()),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(format_py_json_value).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", py_single_quote_key(k), format_py_json_value(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn py_single_quote_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 2);
    out.push('\'');
    for ch in key.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// 将标准 ADRB 谱面数据格式化为 Python 2.7 可导入的 `CHART` 模块。
pub fn format_chart_py(data: &Value) -> Result<String, String> {
    let obj = data.as_object().ok_or("谱面数据根节点必须是对象")?;
    let angles = obj
        .get("angle_data")
        .and_then(Value::as_array)
        .ok_or("谱面缺少 angle_data")?;
    let settings = obj
        .get("settings")
        .and_then(Value::as_object)
        .ok_or("谱面缺少 settings")?;
    let actions = obj
        .get("actions")
        .and_then(Value::as_array)
        .ok_or("谱面缺少 actions")?;

    let mut out = String::from(
        "# -*- coding: utf-8 -*-\n# 由 ADRB Editor 构建生成。\n\n\nCHART = {\n    'angle_data': (\n",
    );
    for chunk in angles.chunks(12) {
        let row: Vec<String> = chunk.iter().map(format_py_json_value).collect();
        let _ = writeln!(out, "        {},", row.join(", "));
    }

    out.push_str("    ),\n    'settings': {\n");
    for (key, value) in settings {
        if key == "audio_segments" {
            out.push_str("        'audio_segments': (\n");
            if let Some(items) = value.as_array() {
                for item in items {
                    if let Some(pair) = item.as_array()
                        && pair.len() == 2
                    {
                        let step = format_py_json_value(&pair[0]);
                        let sound = format_py_json_value(&pair[1]);
                        let _ = writeln!(out, "            ({step}, {sound}),");
                    }
                }
            }
            out.push_str("        ),\n");
        } else {
            let _ = writeln!(
                out,
                "        {}: {},",
                py_single_quote_key(key),
                format_py_json_value(value)
            );
        }
    }

    out.push_str("    },\n    'actions': (\n");
    for action in actions {
        out.push_str("        {\n");
        if let Some(map) = action.as_object() {
            for (key, value) in map {
                let _ = writeln!(
                    out,
                    "            {}: {},",
                    py_single_quote_key(key),
                    format_py_json_value(value)
                );
            }
        }
        out.push_str("        },\n");
    }
    out.push_str("    ),\n}\n");
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct WorldInfo {
    pub id: String,
    pub name: String,
    pub charts: Vec<(String, String)>,
}

pub fn parse_worlds_py(source: &str) -> Result<(Vec<String>, Vec<WorldInfo>), String> {
    let layout_val = extract_top_level_assignment(source, "START_MAP_LAYOUT")?;
    let layout_seq = layout_val
        .as_seq()
        .ok_or("START_MAP_LAYOUT 必须是字符串序列")?;
    let layout: Vec<String> = layout_seq
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "START_MAP_LAYOUT 元素必须是字符串".to_owned())
        })
        .collect::<Result<_, _>>()?;

    let worlds_val = extract_top_level_assignment(source, "WORLDS")?;
    let worlds_seq = worlds_val.as_seq().ok_or("WORLDS 必须是世界元组或列表")?;
    let mut worlds = Vec::with_capacity(worlds_seq.len());
    for entry in worlds_seq {
        let id = entry
            .dict_get("id")
            .and_then(PyValue::as_str)
            .ok_or("WORLDS 世界缺少字符串 id")?
            .to_owned();
        let name = entry
            .dict_get("name")
            .and_then(PyValue::as_str)
            .ok_or("WORLDS 世界缺少字符串 name")?
            .to_owned();
        let charts_seq = entry
            .dict_get("charts")
            .and_then(PyValue::as_seq)
            .ok_or("WORLDS 世界缺少 charts 序列")?;
        let mut charts = Vec::with_capacity(charts_seq.len());
        for pair in charts_seq {
            let items = pair.as_seq().ok_or("WORLDS.charts 条目必须是二元组")?;
            if items.len() != 2 {
                return Err("WORLDS.charts 条目长度必须为 2".into());
            }
            let title = items[0]
                .as_str()
                .ok_or("WORLDS.charts 显示名必须是字符串")?
                .to_owned();
            let path = items[1]
                .as_str()
                .ok_or("WORLDS.charts 模块路径必须是字符串")?
                .to_owned();
            charts.push((title, path));
        }
        worlds.push(WorldInfo { id, name, charts });
    }
    Ok((layout, worlds))
}

pub fn parse_song_backgrounds_py(
    source: &str,
) -> Result<(BTreeMap<String, (String, f64)>, i64), String> {
    let bg_val = extract_top_level_assignment(source, "SONG_BACKGROUNDS")?;
    let bg_dict = bg_val.as_dict().ok_or("SONG_BACKGROUNDS 必须是字典")?;
    let mut map = BTreeMap::new();
    for (k, v) in bg_dict {
        let path = k
            .as_str()
            .ok_or("SONG_BACKGROUNDS 键必须是字符串")?
            .to_owned();
        let pair = v.as_seq().ok_or("SONG_BACKGROUNDS 值必须是二元组")?;
        if pair.len() != 2 {
            return Err("SONG_BACKGROUNDS 值长度必须为 2".into());
        }
        let name = pair[0]
            .as_str()
            .ok_or("SONG_BACKGROUNDS 名称必须是字符串")?
            .to_owned();
        let duration = pair[1]
            .as_f64()
            .ok_or("SONG_BACKGROUNDS 时长必须是数字")?;
        map.insert(path, (name, duration));
    }
    let steps = extract_top_level_assignment(source, "BACKGROUND_TIME_STEPS")?
        .as_i64()
        .ok_or("BACKGROUND_TIME_STEPS 必须是整数")?;
    Ok((map, steps))
}

/// 向 `worlds.py` 的 `WORLDS` 元组追加一个新的世界定义。
pub fn append_world_to_worlds_py(
    existing: &str,
    world_id: &str,
    world_name: &str,
) -> Result<String, String> {
    let (_, worlds) = parse_worlds_py(existing)?;
    if worlds.iter().any(|w| w.id == world_id) {
        return Err(format!("世界 ID \"{world_id}\" 已存在"));
    }

    let line_ending = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = existing.ends_with('\n');
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();

    let worlds_start = lines
        .iter()
        .position(|line| line.trim_start().starts_with("WORLDS") && line.contains('='))
        .ok_or("无法在 worlds.py 定位 WORLDS 声明")?;

    let mut paren_depth = 0i32;
    let mut opened = false;
    let mut close_line = None;
    let mut quote: Option<(char, bool)> = None;

    for (line_idx, line) in lines.iter().enumerate().skip(worlds_start) {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if let Some((q, triple)) = quote {
                if !triple && chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if triple {
                    if chars[i] == q && i + 2 < chars.len() && chars[i + 1] == q && chars[i + 2] == q {
                        quote = None;
                        i += 3;
                        continue;
                    }
                    if chars[i] == '\\' {
                        i += 2;
                        continue;
                    }
                } else if chars[i] == q {
                    quote = None;
                }
                i += 1;
                continue;
            }

            let ch = chars[i];
            if ch == '#' {
                break;
            }
            if ch == '"' || ch == '\'' {
                let triple = i + 2 < chars.len() && chars[i + 1] == ch && chars[i + 2] == ch;
                quote = Some((ch, triple));
                i += if triple { 3 } else { 1 };
                continue;
            }
            if ch == '(' {
                paren_depth += 1;
                opened = true;
            } else if ch == ')' {
                paren_depth -= 1;
                if opened && paren_depth == 0 {
                    close_line = Some(line_idx);
                    break;
                }
            }
            i += 1;
        }
        if let Some((_, false)) = quote {
            quote = None;
        }
        if close_line.is_some() {
            break;
        }
    }

    let close_idx = close_line.ok_or("WORLDS 元组未闭合")?;
    let quoted_id = serde_json::to_string(world_id).map_err(|e| e.to_string())?;
    let quoted_name = serde_json::to_string(world_name).map_err(|e| e.to_string())?;
    let new_block = [
        "    {".to_owned(),
        format!("        'id': {quoted_id},"),
        format!("        'name': {quoted_name},"),
        "        'charts': (),".to_owned(),
        "    },".to_owned(),
    ];

    if close_idx == worlds_start {
        lines[worlds_start] = "WORLDS = (".to_owned();
        let mut insert_at = worlds_start + 1;
        for entry_line in new_block {
            lines.insert(insert_at, entry_line);
            insert_at += 1;
        }
        lines.insert(insert_at, ")".to_owned());
    } else {
        // 若上一条世界块末尾缺少逗号，先补全逗号再追加新世界。
        for prev in (worlds_start + 1..close_idx).rev() {
            let trimmed = lines[prev].trim_end();
            if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
                continue;
            }
            if trimmed.ends_with('}') {
                lines[prev] = format!("{trimmed},");
            }
            break;
        }
        for (offset, entry_line) in new_block.into_iter().enumerate() {
            lines.insert(close_idx + offset, entry_line);
        }
    }

    let mut result = lines.join(line_ending);
    if had_trailing_newline {
        result.push_str(line_ending);
    }

    let (_, verified) = parse_worlds_py(&result)?;
    let ok = verified
        .iter()
        .any(|w| w.id == world_id && w.name == world_name && w.charts.is_empty());
    if !ok {
        return Err("更新后的 worlds.py 校验未通过".into());
    }
    Ok(result)
}

/// 更新 `worlds.py` 中的曲目登记：若模块已存在则更新或迁移，否则追加到目标世界末尾。
pub fn update_worlds_py(
    existing: &str,
    world_id: &str,
    display_name: &str,
    module_path: &str,
) -> Result<String, String> {
    let (_, worlds) = parse_worlds_py(existing)?;
    if !worlds.iter().any(|w| w.id == world_id) {
        return Err(format!("worlds.py 中不存在世界 id：{world_id}"));
    }

    let line_ending = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let quoted_title = serde_json::to_string(display_name).map_err(|e| e.to_string())?;
    let quoted_module = serde_json::to_string(module_path).map_err(|e| e.to_string())?;
    let new_entry = format!("({quoted_title}, {quoted_module}),");

    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let had_trailing_newline = existing.ends_with('\n');

    // 查找并分析 WORLDS 中的每个世界块，移除旧的同 module_path 项，或在原位更新。
    let mut existing_world_of_module: Option<String> = None;
    for w in &worlds {
        if w.charts.iter().any(|(_, m)| m == module_path) {
            existing_world_of_module = Some(w.id.clone());
            break;
        }
    }

    let in_same_world = existing_world_of_module.as_deref() == Some(world_id);
    if existing_world_of_module.is_some() && !in_same_world {
        let needle_double = format!("\"{module_path}\"");
        let needle_single = format!("'{module_path}'");
        lines.retain(|line| !(line.contains(&needle_double) || line.contains(&needle_single)));
    }

    // 定位各世界 'charts': ( ... ) 的区间。
    let worlds_start = lines
        .iter()
        .position(|line| line.trim_start().starts_with("WORLDS") && line.contains('='))
        .ok_or("无法在 worlds.py 定位 WORLDS 声明")?;

    if in_same_world {
        let needle_double = format!("\"{module_path}\"");
        let needle_single = format!("'{module_path}'");
        let mut updated = false;
        for line in &mut lines[worlds_start..] {
            if line.contains(&needle_double) || line.contains(&needle_single) {
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                *line = format!("{indent}{new_entry}");
                updated = true;
                break;
            }
        }
        if !updated {
            return Err(format!("未能在 worlds.py 中定位已有曲目行：{module_path}"));
        }
    } else {
        // 找到目标世界 'id': "<world_id>" 后的 'charts': ( 与其闭合 ')'。
        let id_double = format!("\"{world_id}\"");
        let id_single = format!("'{world_id}'");
        let mut idx = worlds_start;
        let mut target_world_line = None;
        while idx < lines.len() {
            let line = &lines[idx];
            if line.contains("'id'") && (line.contains(&id_double) || line.contains(&id_single)) {
                target_world_line = Some(idx);
                break;
            }
            idx += 1;
        }
        let world_line =
            target_world_line.ok_or_else(|| format!("未能在 worlds.py 定位世界 {world_id}"))?;
        let charts_line = (world_line..lines.len())
            .find(|&i| lines[i].contains("'charts'"))
            .ok_or_else(|| format!("世界 {world_id} 缺少 'charts' 字段"))?;

        // 寻找 'charts' 起始左括号对应的闭合右括号行。
        let mut paren_depth = 0i32;
        let mut opened = false;
        let mut close_line = None;
        for (i, line) in lines.iter().enumerate().skip(charts_line) {
            for ch in line.chars() {
                if ch == '(' {
                    paren_depth += 1;
                    opened = true;
                } else if ch == ')' {
                    paren_depth -= 1;
                    if opened && paren_depth == 0 {
                        close_line = Some(i);
                        break;
                    }
                }
            }
            if close_line.is_some() {
                break;
            }
        }
        let close_idx =
            close_line.ok_or_else(|| format!("世界 {world_id} 的 'charts' 元组未闭合"))?;
        if close_idx == charts_line {
            // 空或单行形式，例如 'charts': (),
            let charts_indent: String = lines[charts_line]
                .chars()
                .take_while(|c| c.is_whitespace())
                .collect();
            let entry_indent = format!("{charts_indent}    ");
            lines[charts_line] = format!("{charts_indent}'charts': (");
            lines.insert(charts_line + 1, format!("{entry_indent}{new_entry}"));
            lines.insert(charts_line + 2, format!("{charts_indent}),"));
        } else {
            let entry_indent = if close_idx > charts_line + 1 {
                let prev_indent: String = lines[close_idx - 1]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .collect();
                if prev_indent.is_empty() {
                    "            ".to_owned()
                } else {
                    prev_indent
                }
            } else {
                let charts_indent: String = lines[charts_line]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .collect();
                format!("{charts_indent}    ")
            };
            lines.insert(close_idx, format!("{entry_indent}{new_entry}"));
        }
    }

    let mut result = lines.join(line_ending);
    if had_trailing_newline {
        result.push_str(line_ending);
    }

    // 自检：确保修改后的 worlds.py 可被无误解析且包含新条目。
    let (_, verified) = parse_worlds_py(&result)?;
    let ok = verified
        .iter()
        .find(|w| w.id == world_id)
        .is_some_and(|w| {
            w.charts
                .iter()
                .any(|(t, m)| t == display_name && m == module_path)
        });
    if !ok {
        return Err("更新后的 worlds.py 校验未通过".into());
    }
    Ok(result)
}

/// 更新或追加 `renderer/background/config.py` 中的 `SONG_BACKGROUNDS` 条目。
pub fn update_background_config_py(
    existing: &str,
    module_path: &str,
    bg_name: &str,
    frames: u64,
    sample_rate: u32,
) -> Result<String, String> {
    let line_ending = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = existing.ends_with('\n');
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();

    let start_line = lines
        .iter()
        .position(|line| line.trim_start().starts_with("SONG_BACKGROUNDS") && line.contains('{'))
        .ok_or("未能在 config.py 定位 SONG_BACKGROUNDS 字典")?;

    let mut brace_depth = 0i32;
    let mut opened = false;
    let mut close_line = None;
    for (i, line) in lines.iter().enumerate().skip(start_line) {
        for ch in line.chars() {
            if ch == '{' {
                brace_depth += 1;
                opened = true;
            } else if ch == '}' {
                brace_depth -= 1;
                if opened && brace_depth == 0 {
                    close_line = Some(i);
                    break;
                }
            }
        }
        if close_line.is_some() {
            break;
        }
    }
    let close_idx = close_line.ok_or("SONG_BACKGROUNDS 字典未闭合")?;
    let entry_line = format!("    '{module_path}': (\"{bg_name}\", {frames} / {sample_rate}.0),");

    let key_single = format!("'{module_path}'");
    let key_double = format!("\"{module_path}\"");
    let existing_line = (start_line..=close_idx)
        .find(|&i| lines[i].contains(&key_single) || lines[i].contains(&key_double));

    if let Some(idx) = existing_line {
        lines[idx] = entry_line;
    } else if close_idx == start_line {
        lines[start_line] = "SONG_BACKGROUNDS = {".to_owned();
        lines.insert(start_line + 1, entry_line);
        lines.insert(start_line + 2, "}".to_owned());
    } else {
        lines.insert(close_idx, entry_line);
    }

    let mut result = lines.join(line_ending);
    if had_trailing_newline {
        result.push_str(line_ending);
    }

    let (parsed, _) = parse_song_backgrounds_py(&result)?;
    if parsed.get(module_path).map(|(n, _)| n.as_str()) != Some(bg_name) {
        return Err("更新后的 background/config.py 校验未通过".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::{
        append_world_to_worlds_py, extract_top_level_assignment, format_chart_py,
        parse_song_backgrounds_py, parse_worlds_py, py_ascii_unicode_literal, py_value_to_json,
        update_background_config_py, update_worlds_py,
    };

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    #[test]
    fn parses_real_repo_python_configs_and_all_charts() {
        let root = repo_root();
        let worlds_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/common/worlds.py")).unwrap();
        let (layout, worlds) = parse_worlds_py(&worlds_src).unwrap();
        assert_eq!(layout.len(), 6);
        assert!(worlds.len() >= 2);

        let bg_src = fs::read_to_string(
            root.join("src/bp/adrb_scripts/modules/renderer/background/config.py"),
        )
        .unwrap();
        let (bgs, steps) = parse_song_backgrounds_py(&bg_src).unwrap();
        assert_eq!(steps, 16383);
        assert!(bgs.contains_key("adrb_scripts.lib.charts.test_chart12"));

        let texts_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/modules/particle/ui/texts.py"))
                .unwrap();
        assert_eq!(
            extract_top_level_assignment(&texts_src, "TITLE")
                .unwrap()
                .as_str(),
            Some("红与蓝之舞")
        );
        assert!(extract_top_level_assignment(&texts_src, "TEXTS").is_ok());

        let font_layout_src = fs::read_to_string(
            root.join("src/bp/adrb_scripts/modules/particle/ui/font_layout.py"),
        )
        .unwrap();
        assert!(extract_top_level_assignment(&font_layout_src, "FONT_SIGNATURE").is_ok());
        assert!(extract_top_level_assignment(&font_layout_src, "GLYPH_UVS").is_ok());

        for world in &worlds {
            for (_, module_path) in &world.charts {
                let stem = module_path.rsplit('.').next().unwrap();
                let chart_path = root
                    .join("src/bp/adrb_scripts/lib/charts")
                    .join(format!("{stem}.py"));
                let content = fs::read_to_string(&chart_path).unwrap();
                let val = extract_top_level_assignment(&content, "CHART").unwrap();
                let json = py_value_to_json(&val);
                assert!(json["angle_data"].as_array().is_some());
                assert!(json["settings"]["bpm"].as_f64().is_some());
            }
        }
    }

    #[test]
    fn roundtrips_chart_and_updates_worlds_and_bg_config() {
        let root = repo_root();
        let chart_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/lib/charts/test_chart3.py")).unwrap();
        let val = extract_top_level_assignment(&chart_src, "CHART").unwrap();
        let json = py_value_to_json(&val);
        let formatted = format_chart_py(&json).unwrap();
        let reparsed = extract_top_level_assignment(&formatted, "CHART").unwrap();
        assert_eq!(py_value_to_json(&reparsed), json);

        let worlds_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/common/worlds.py")).unwrap();
        let with_new_world =
            append_world_to_worlds_py(&worlds_src, "neon_pulse", "霓虹脉冲").unwrap();
        let (_, parsed_new_world) = parse_worlds_py(&with_new_world).unwrap();
        assert!(
            parsed_new_world
                .iter()
                .any(|w| w.id == "neon_pulse" && w.name == "霓虹脉冲" && w.charts.is_empty())
        );
        assert!(append_world_to_worlds_py(&with_new_world, "neon_pulse", "重复世界").is_err());

        let with_new_track = update_worlds_py(
            &with_new_world,
            "neon_pulse",
            "New Track",
            "adrb_scripts.lib.charts.new_track",
        )
        .unwrap();
        let (_, parsed_new_track) = parse_worlds_py(&with_new_track).unwrap();
        assert!(
            parsed_new_track
                .iter()
                .find(|w| w.id == "neon_pulse")
                .is_some_and(|w| {
                    w.charts
                        .iter()
                        .any(|(t, m)| t == "New Track" && m == "adrb_scripts.lib.charts.new_track")
                })
        );

        let added = update_worlds_py(
            &worlds_src,
            "classical",
            "Test Song \"Alpha\"",
            "adrb_scripts.lib.charts.test_alpha",
        )
        .unwrap();
        let (_, parsed_added) = parse_worlds_py(&added).unwrap();
        assert!(
            parsed_added[1]
                .charts
                .iter()
                .any(|(t, m)| t == "Test Song \"Alpha\"" && m == "adrb_scripts.lib.charts.test_alpha")
        );

        let migrated = update_worlds_py(
            &added,
            "copper_circuit",
            "Test Song Renamed",
            "adrb_scripts.lib.charts.test_alpha",
        )
        .unwrap();
        let (_, parsed_migrated) = parse_worlds_py(&migrated).unwrap();
        assert!(
            !parsed_migrated[1]
                .charts
                .iter()
                .any(|(_, m)| m == "adrb_scripts.lib.charts.test_alpha")
        );
        assert!(
            parsed_migrated[0]
                .charts
                .iter()
                .any(|(t, m)| t == "Test Song Renamed" && m == "adrb_scripts.lib.charts.test_alpha")
        );

        let bg_src = fs::read_to_string(
            root.join("src/bp/adrb_scripts/modules/renderer/background/config.py"),
        )
        .unwrap();
        let bg_updated = update_background_config_py(
            &bg_src,
            "adrb_scripts.lib.charts.get_after_it",
            "get_after_it",
            480000,
            48000,
        )
        .unwrap();
        let (parsed_bg, _) = parse_song_backgrounds_py(&bg_updated).unwrap();
        assert_eq!(
            parsed_bg.get("adrb_scripts.lib.charts.get_after_it"),
            Some(&("get_after_it".to_owned(), 10.0))
        );

        assert_eq!(py_ascii_unicode_literal(' '), "u' '");
        assert_eq!(py_ascii_unicode_literal('\''), "u'\\''");
        assert_eq!(py_ascii_unicode_literal('红'), "u'\\u7ea2'");
    }
}
