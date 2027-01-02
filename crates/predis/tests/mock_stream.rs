//! The mock objects of upstream's stream connection tests: a stream that
//! gives the reads of a script and keeps its calls, and the factory that
//! gives these streams.
//!
//! Upstream: none

use std::collections::VecDeque;
use std::sync::Mutex;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::connection::{
    Handle, SharedStream, SharedStreamFactory, StreamFactoryInterface, StreamInterface,
};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters};

use crate::mock_connection::Shared;

/// A result of a mocked method, or what it throws.
pub type Outcome<T> = Result<T, Exception>;

/// `new RuntimeException($message, $code)`.
pub fn runtime(message: &str, code: i32) -> Exception {
    Exception {
        code,
        ..Exception::new(ExceptionClass::Runtime, message)
    }
}

/// `getMockBuilder(StreamInterface::class)->getMock()`.
#[derive(Debug, Default)]
pub struct MockStream {
    reads: Mutex<VecDeque<Outcome<Vec<u8>>>>,
    /// What the calls of `write()` give; all of the data without them.
    writes: Mutex<VecDeque<Outcome<usize>>>,
    is_at_end: bool,
    unread_bytes: i64,
    calls: Mutex<Vec<String>>,
}

impl MockStream {
    /// A stream whose `read()` gives these one after the other.
    pub fn of(reads: &[&str]) -> Self {
        let reads = reads.iter().map(|read| Ok(read.as_bytes().to_vec()));
        Self {
            reads: Mutex::new(reads.collect()),
            ..Self::default()
        }
    }

    /// Adds a `read()` that throws.
    pub fn failing(self, exception: Exception) -> Self {
        self.reads.lock().unwrap().push_back(Err(exception));
        self
    }

    /// What the calls of `write()` give.
    pub fn writing(self, writes: Vec<Outcome<usize>>) -> Self {
        self.script_writes(writes);
        self
    }

    /// As [`Self::writing`], for results that need a connection with this
    /// stream.
    pub fn script_writes(&self, writes: Vec<Outcome<usize>>) {
        *self.writes.lock().unwrap() = writes.into();
    }

    /// What `eof()` and `getMetadata('unread_bytes')` give.
    pub fn with_state(self, is_at_end: bool, unread_bytes: i64) -> Self {
        Self {
            is_at_end,
            unread_bytes,
            ..self
        }
    }

    /// The calls that start with `name`, without it.
    pub fn calls(&self, name: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap().clone();
        let calls = calls.iter().filter_map(|call| call.strip_prefix(name));
        calls.map(|call| call.trim_start().to_owned()).collect()
    }

    /// Whether `read()` was called as often as the script says.
    pub fn is_read(&self) -> bool {
        self.reads.lock().unwrap().is_empty()
    }

    fn note(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }
}

impl StreamInterface for MockStream {
    fn close(&self) {
        self.note("close");
    }

    fn detach(&self) -> Option<Handle> {
        None
    }

    fn size(&self) -> Option<i64> {
        None
    }

    fn tell(&self) -> Outcome<i64> {
        Ok(0)
    }

    fn is_at_end(&self) -> Outcome<bool> {
        self.note("eof");
        Ok(self.is_at_end)
    }

    fn is_seekable(&self) -> bool {
        false
    }

    fn seek(&self, _offset: i64, _whence: i64) -> Outcome<()> {
        Ok(())
    }

    fn is_writable(&self) -> bool {
        false
    }

    fn write(&self, data: &[u8]) -> Outcome<usize> {
        self.note(format!("write {}", String::from_utf8_lossy(data)));
        let next = self.writes.lock().unwrap().pop_front();
        next.unwrap_or(Ok(data.len()))
    }

    fn is_readable(&self) -> bool {
        false
    }

    fn read(&self, length: i64) -> Outcome<Vec<u8>> {
        self.note(format!("read {length}"));
        let next = self.reads.lock().unwrap().pop_front();
        next.expect("one read() too many")
    }

    fn contents(&self) -> Outcome<Vec<u8>> {
        Ok(Vec::new())
    }

    fn metadata(&self) -> Option<PhpArray> {
        let mut metadata = PhpArray::new();
        metadata.insert("unread_bytes", Value::Int(self.unread_bytes));
        Some(metadata)
    }
}

/// `getMockBuilder(StreamFactoryInterface::class)->getMock()`.
#[derive(Debug)]
pub struct MockStreamFactory {
    streams: Mutex<VecDeque<Outcome<SharedStream>>>,
}

impl MockStreamFactory {
    /// A factory that gives each of these streams one time.
    pub fn of(streams: &[&Shared<MockStream>]) -> SharedStreamFactory {
        Self::giving(streams.iter().map(|stream| Ok(*stream)).collect())
    }

    /// `->method('createStream')->willReturnOnConsecutiveCalls(...)`.
    pub fn giving(streams: Vec<Outcome<&Shared<MockStream>>>) -> SharedStreamFactory {
        let streams = streams.into_iter();
        let streams =
            streams.map(|stream| stream.map(|stream| Shared::clone(stream) as SharedStream));
        Shared::new(Self {
            streams: Mutex::new(streams.collect()),
        })
    }
}

impl StreamFactoryInterface for MockStreamFactory {
    fn create_stream(&self, _parameters: &Parameters) -> Outcome<SharedStream> {
        let next = self.streams.lock().unwrap().pop_front();
        next.expect("one createStream() too many")
    }
}
