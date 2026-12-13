//! Port of Predis' command objects for the commands this port registers:
//! the command factory (`createCommand()`), each command's
//! `setArguments()` filter and `parseResponse()`.
//!
//! Only the commands that symfony/cache sends, and a few that its tests
//! and the connection set-up use, are registered; another id is refused as
//! upstream refuses one that it does not know.
//!
//! Upstream: predis/predis src/Command/Command.php src/Command/CommandInterface.php src/Command/RawCommand.php src/Command/Factory.php src/Command/RedisFactory.php src/Command/Redis/ACL.php src/Command/Redis/AUTH.php src/Command/Redis/DBSIZE.php src/Command/Redis/DEL.php src/Command/Redis/ECHO_.php src/Command/Redis/EVAL_.php src/Command/Redis/EVALSHA.php src/Command/Redis/EXISTS.php src/Command/Redis/EXPIRE.php src/Command/Redis/FLUSHALL.php src/Command/Redis/FLUSHDB.php src/Command/Redis/GET.php src/Command/Redis/INFO.php src/Command/Redis/KEYS.php src/Command/Redis/LPUSH.php src/Command/Redis/MGET.php src/Command/Redis/MSET.php src/Command/Redis/PING.php src/Command/Redis/PTTL.php src/Command/Redis/RPUSH.php src/Command/Redis/SADD.php src/Command/Redis/SCAN.php src/Command/Redis/SCARD.php src/Command/Redis/SELECT.php src/Command/Redis/SET.php src/Command/Redis/SETEX.php src/Command/Redis/SMEMBERS.php src/Command/Redis/SREM.php src/Command/Redis/SSCAN.php src/Command/Redis/SUNIONSTORE.php src/Command/Redis/TTL.php

use php_value::{Key, PhpArray, PhpString, Value};

use crate::exception::{Exception, ExceptionClass};

/// The commands this port registers (upper-case ids).
pub const REGISTERED: &[&str] = &[
    "ACL",
    "AUTH",
    "DBSIZE",
    "DEL",
    "ECHO",
    "EVAL",
    "EVALSHA",
    "EXISTS",
    "EXPIRE",
    "FLUSHALL",
    "FLUSHDB",
    "GET",
    "INFO",
    "KEYS",
    "LPUSH",
    "MGET",
    "MSET",
    "PING",
    "PTTL",
    "RPUSH",
    "SADD",
    "SCAN",
    "SCARD",
    "SELECT",
    "SET",
    "SETEX",
    "SMEMBERS",
    "SREM",
    "SSCAN",
    "SUNIONSTORE",
    "TTL",
];

/// A command: its id and arguments (`CommandInterface`).
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    id: String,
    arguments: Vec<Value>,
    raw: bool,
}

impl Command {
    /// `$factory->create($commandID, $arguments)`: the registered
    /// command, its arguments through the command's `setArguments()`.
    ///
    /// # Errors
    ///
    /// `ClientException("Command `$commandID` is not a registered Redis
    /// command.")` for another id.
    pub fn create(command_id: &str, arguments: Vec<Value>) -> Result<Self, Exception> {
        let id = command_id.to_ascii_uppercase();
        if !REGISTERED.contains(&id.as_str()) {
            return Err(Exception::new(
                ExceptionClass::Client,
                format!("Command `{id}` is not a registered Redis command."),
            ));
        }
        let arguments = set_arguments(&id, arguments);
        Ok(Self {
            id,
            arguments,
            raw: false,
        })
    }

    /// `new RawCommand($commandID, $arguments)`: any id, the arguments as
    /// given, the reply not parsed.
    pub fn raw(command_id: &str, arguments: Vec<Value>) -> Self {
        Self {
            id: command_id.to_ascii_uppercase(),
            arguments,
            raw: true,
        }
    }

    /// `getId()`.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// `setRawArguments($arguments)`: the arguments as given, not
    /// filtered.
    pub fn set_raw_arguments(&mut self, arguments: Vec<Value>) {
        self.arguments = arguments;
    }

    /// `getArguments()`.
    pub fn arguments(&self) -> &[Value] {
        &self.arguments
    }

    /// The arguments, for a processor (`setRawArguments()`).
    pub const fn arguments_mut(&mut self) -> &mut Vec<Value> {
        &mut self.arguments
    }

    /// `getArgument($index)`.
    pub fn argument(&self, index: usize) -> Option<&Value> {
        self.arguments.get(index)
    }

    /// The bytes of each argument, as the protocol sends them.
    pub fn argument_bytes(&self) -> Vec<Vec<u8>> {
        self.arguments
            .iter()
            .map(|v| v.to_php_string().unwrap_or_default().as_bytes().to_vec())
            .collect()
    }

    /// `parseResponse($data)`.
    pub fn parse_response(&self, data: Value) -> Value {
        if self.raw {
            return data;
        }
        match self.id.as_str() {
            "INFO" => parse_info(&data),
            _ => data,
        }
    }
}

/// The values of an array argument.
fn values(array: &PhpArray) -> Vec<Value> {
    array.values().cloned().collect()
}

/// `Command::normalizeArguments()`: a single array argument is the list.
fn normalize_arguments(arguments: Vec<Value>) -> Vec<Value> {
    if let [Value::Array(list)] = arguments.as_slice()
        && list.get(&Key::Int(0)).is_some()
    {
        return values(list);
    }
    arguments
}

/// `Command::normalizeVariadic()`: a key then an array of members.
fn normalize_variadic(arguments: Vec<Value>) -> Vec<Value> {
    if let [first, Value::Array(rest)] = arguments.as_slice() {
        let mut out = vec![first.clone()];
        out.extend(values(rest));
        return out;
    }
    arguments
}

/// `SCAN::prepareOptions()` / `SSCAN::prepareOptions()`: `MATCH` and
/// `COUNT` from an options array (keys of any case).
fn scan_options(options: &PhpArray) -> Vec<Value> {
    let mut upper = PhpArray::new();
    for (k, v) in options.iter() {
        let key = match k {
            Key::Str(s) => Key::from(s.to_string_lossy().to_ascii_uppercase().as_str()),
            Key::Int(_) => k.clone(),
        };
        upper.insert(key, v.clone());
    }
    let mut out = Vec::new();
    for name in ["MATCH", "COUNT"] {
        if let Some(v) = upper.get(&Key::from(name))
            && v.is_truthy()
        {
            out.push(Value::from(name));
            out.push(v.clone());
        }
    }
    out
}

/// Each command's `setArguments()`.
fn set_arguments(id: &str, mut arguments: Vec<Value>) -> Vec<Value> {
    match id {
        "MGET" | "DEL" => normalize_arguments(arguments),
        "MSET" => match arguments.as_slice() {
            [Value::Array(pairs)] => pairs
                .iter()
                .flat_map(|(k, v)| [Value::from(k.clone()), v.clone()])
                .collect(),
            _ => arguments,
        },
        "LPUSH" | "RPUSH" | "SADD" | "SREM" | "SUNIONSTORE" => normalize_variadic(arguments),
        "SET" => {
            let mut i = 0;
            arguments.retain(|v| {
                i += 1;
                i <= 2 || !matches!(v, Value::Bool(false) | Value::Null)
            });
            arguments
        }
        "SCAN" if arguments.len() == 2 => {
            if let Some(Value::Array(options)) = arguments.pop() {
                arguments.extend(scan_options(&options));
            }
            arguments
        }
        "SSCAN" if arguments.len() == 3 => {
            if let Some(Value::Array(options)) = arguments.pop() {
                arguments.extend(scan_options(&options));
            }
            arguments
        }
        _ => arguments,
    }
}

fn bytes_of(value: &Value) -> Vec<u8> {
    value
        .to_php_string()
        .unwrap_or_default()
        .as_bytes()
        .to_vec()
}

fn string(bytes: &[u8]) -> Value {
    Value::String(PhpString::from(bytes.to_vec()))
}

/// `INFO::parseResponse()`: the sections of the new format (`# Server`)
/// as nested arrays, or the flat old format.
fn parse_info(data: &Value) -> Value {
    if !data.is_truthy() {
        return Value::Array(PhpArray::new());
    }
    let data = bytes_of(data);
    let lines: Vec<&[u8]> = data
        .split(|&c| c == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .collect();
    let mut info = PhpArray::new();
    if lines.first().is_some_and(|l| l.starts_with(b"#")) {
        let mut current: Option<Key> = None;
        for row in lines {
            if row.is_empty() {
                continue;
            }
            if let Some(name) = row.strip_prefix(b"# ")
                && !name.is_empty()
                && name.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_')
            {
                let key = Key::from(String::from_utf8_lossy(name).as_ref());
                info.insert(key.clone(), Value::Array(PhpArray::new()));
                current = Some(key);
                continue;
            }
            let (k, v) = parse_row(row);
            // `$current[$k] = $v` before any section makes an array that
            // the result does not hold
            if let Some(section) = &current
                && let Some(Value::Array(section)) = info.get_mut(section)
            {
                section.insert(k, v);
            }
        }
    } else {
        for row in lines {
            if !row.contains(&b':') {
                continue;
            }
            let (k, v) = parse_row(row);
            info.insert(k, v);
        }
    }
    Value::Array(info)
}

/// `INFO::parseRow()`.
fn parse_row(row: &[u8]) -> (Key, Value) {
    if row.starts_with(b"module:name") {
        return parse_module_row(row);
    }
    let (k, v) = row
        .iter()
        .position(|&c| c == b':')
        .map_or((row, &b""[..]), |at| (&row[..at], &row[at + 1..]));
    let key = Key::from(PhpString::from(k.to_vec()));
    let is_db = k
        .strip_prefix(b"db")
        .is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit));
    if is_db {
        let mut db = PhpArray::new();
        for var in v.split(|&c| c == b',') {
            let (vk, vv) = var
                .iter()
                .position(|&c| c == b'=')
                .map_or((var, &b""[..]), |at| (&var[..at], &var[at + 1..]));
            db.insert(
                Key::from(PhpString::from(vk.trim_ascii().to_vec())),
                string(vv),
            );
        }
        return (key, Value::Array(db));
    }
    (key, string(v))
}

/// `INFO::parseModuleRow()`: `[name, [key => value, ...]]`.
fn parse_module_row(row: &[u8]) -> (Key, Value) {
    let mut parts = row.split(|&c| c == b':');
    let keyword = parts.next().unwrap_or_default();
    let data = parts.next().unwrap_or_default();
    let mut parsed = PhpArray::new();
    let mut rest = PhpArray::new();
    for item in data.split(|&c| c == b',') {
        let (k, v) = item
            .iter()
            .position(|&c| c == b'=')
            .map_or((item, &b""[..]), |at| (&item[..at], &item[at + 1..]));
        if k == b"name" {
            parsed.insert(Key::Int(0), string(v));
            continue;
        }
        rest.insert(Key::from(PhpString::from(k.to_vec())), string(v));
    }
    if !rest.is_empty() {
        parsed.insert(Key::Int(1), Value::Array(rest));
    }
    (
        Key::from(PhpString::from(keyword.to_vec())),
        Value::Array(parsed),
    )
}
