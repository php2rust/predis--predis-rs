//! Port of tests/Predis/Connection/Resource/StreamTest.php.
//!
//! Upstream: predis/predis tests/Predis/Connection/Resource/StreamTest.php

use std::io::Write as _;
use std::net::TcpListener;
use std::{env, fs, process, thread};

use php2rs_compatibility_tools::value::{Key, Value, stream};
use php2rs_predis_predis::connection::{
    Handle, Stream, StreamFactory, StreamFactoryInterface as _, StreamInterface as _,
};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters};
use rstest::rstest;

use crate::support::{assert_throws, assoc};

/// `fopen('php://temp', $mode)`.
fn open(name: &str, mode: &str) -> stream::Resource {
    stream::fopen(name.as_bytes(), mode.as_bytes())
        .unwrap()
        .unwrap()
}

/// `new Stream(fopen('php://temp', $mode))`.
fn temporary(mode: &str) -> Stream {
    Stream::new(&Value::Resource(open("php://temp", mode))).unwrap()
}

/// A temporary stream with data, at its start.
fn with_data(data: &str) -> Stream {
    let stream = temporary("rb+");
    assert_eq!(data.len(), stream.write(data.as_bytes()).unwrap());
    stream.rewind().unwrap();
    stream
}

#[test]
fn testConstructThrowsExceptionOnInvalidResource() {
    assert_throws(
        Stream::new(&Value::from("wrong")),
        ExceptionClass::InvalidArgument,
        "Given stream is not a valid resource",
    );
}

#[test]
fn testToStringReturnsAllRemainingContent() {
    let stream = temporary("rb+");
    stream.write(b"data").unwrap();
    assert_eq!(b"data", &*stream.to_php_string().unwrap());
}

#[test]
fn testClosesStream() {
    let handle = open("php://temp", "rb+");
    Stream::new(&Value::Resource(handle.clone()))
        .unwrap()
        .close();
    assert!(!handle.is_open());
}

#[test]
fn testDetachReturnsStreamAndDetachItFromObject() {
    let stream = with_data("data");
    let Some(Handle::Php(detached)) = stream.detach() else {
        panic!("not a stream of PHP");
    };
    let contents = stream::stream_get_contents(&detached, None, 0).unwrap();
    assert_eq!(b"data", contents.unwrap().as_bytes());
    assert!(stream.detach().is_none());
    assert!(!stream.is_readable());
    assert!(!stream.is_writable());
    assert!(!stream.is_seekable());
}

#[test]
fn testGetSize() {
    let stream = with_data("data");
    assert_eq!(Some(4), stream.size());
    stream.detach();
    assert_eq!(None, stream.size());
}

/// `test...ThrowsExceptionOnDetachedStream`.
#[rstest]
#[case::testTellThrowsExceptionOnDetachedStream(|stream: &Stream| stream.tell().map(drop))]
#[case::testEofThrowsExceptionOnDetachedStream(|stream: &Stream| stream.is_at_end().map(drop))]
#[case::testSeekThrowsExceptionOnDetachedStream(|stream: &Stream| stream.seek(0, 1))]
#[case::testWriteThrowsExceptionOnDetachedStream(|stream: &Stream| stream.write(b"data").map(drop))]
#[case::testReadThrowsExceptionOnDetachedStream(|stream: &Stream| stream.read(4).map(drop))]
#[case::testGetContentsThrowsExceptionOnDetachedStream(|stream: &Stream| stream.contents().map(drop))]
fn throws_on_a_detached_stream(#[case] operation: fn(&Stream) -> Result<(), Exception>) {
    let stream = temporary("rb+");
    stream.detach();
    let result = operation(&stream);
    assert_throws(result, ExceptionClass::Runtime, "Stream is detached");
}

#[test]
fn testTellReturnsCurrentPosition() {
    assert_eq!(0, temporary("rb+").tell().unwrap());
}

#[test]
fn testEofChecksIfPointerAtTheEndOfTheStream() {
    let stream = temporary("rb+");
    stream.contents().unwrap();
    assert!(stream.is_at_end().unwrap());
}

#[test]
fn testIsSeekable() {
    assert!(temporary("rb+").is_seekable());
}

/// PHP 8.4 goes past the end of `php://temp`, so that upstream's
/// `testSeekThrowsExceptionOnIncorrectOffset` fails there.
#[test]
fn seeks_past_the_end() {
    let stream = temporary("rb+");
    stream.seek(10, 1).unwrap();
    assert_eq!(10, stream.tell().unwrap());
}

#[test]
fn testSeekThrowsExceptionOnIncorrectOffsetAndWhence() {
    assert_throws(
        temporary("rb+").seek(10, 100),
        ExceptionClass::Runtime,
        "Unable to seek stream from offset 10 to whence 100",
    );
}

#[test]
fn testRewind() {
    temporary("rb+").rewind().unwrap();
}

#[rstest]
fn testIsWritable(
    #[values(
        "w", "w+", "rw", "r+", "x+", "c+", "wb", "w+b", "r+b", "rb+", "x+b", "c+b", "w+t", "r+t",
        "x+t", "c+t", "a", "a+"
    )]
    mode: &str,
) {
    assert!(temporary(mode).is_writable());
}

#[test]
fn testWrite() {
    assert_eq!(4, temporary("wb+").write(b"data").unwrap());
}

#[test]
fn testWriteThrowsExceptionOnReadOnlyStream() {
    let message = "Cannot write to a non-writable stream";
    let written = temporary("rb").write(b"data");
    assert_throws(written, ExceptionClass::Runtime, message);
}

#[rstest]
fn testIsReadable(
    #[values(
        "r", "w+", "r+", "x+", "c+", "rb", "w+b", "r+b", "x+b", "c+b", "rt", "w+t", "r+t", "x+t",
        "c+t", "a+", "rb+"
    )]
    mode: &str,
) {
    assert!(temporary(mode).is_readable());
}

#[test]
fn testRead() {
    assert_eq!(b"data", &*with_data("data").read(4).unwrap());
}

#[test]
fn testReadReturnsEmptyStringOnZeroLength() {
    assert_eq!(b"", &*with_data("data").read(0).unwrap());
}

#[rstest]
#[case::testReadThrowsExceptionOnWriteOnlyStream(|stream: &Stream| stream.read(4))]
#[case::testGetContentsThrowsExceptionOnWriteOnlyStream(|stream: &Stream| stream.contents())]
fn throws_on_a_write_only_stream(#[case] operation: fn(&Stream) -> Result<Vec<u8>, Exception>) {
    // Upstream has `php://output`.
    let file = env::temp_dir().join(format!(
        "predis-write-only-{}-{:?}",
        process::id(),
        thread::current().id()
    ));
    let handle = open(file.to_str().unwrap(), "wb");
    let stream = Stream::new(&Value::Resource(handle)).unwrap();
    fs::remove_file(&file).unwrap();
    let message = "Cannot read from non-readable stream";
    assert_throws(operation(&stream), ExceptionClass::Runtime, message);
}

#[test]
fn testReadThrowsExceptionOnNegativeLength() {
    let message = "Length parameter cannot be negative";
    let read = temporary("wb").read(-2);
    assert_throws(read, ExceptionClass::Runtime, message);
}

#[test]
fn testReadThrowsExceptionOnEmptyReadAtEOF() {
    let stream = with_data("abc");
    assert_eq!(b"abc", &*stream.read(10).unwrap());
    let message = "Connection closed by peer during read";
    assert_throws(stream.read(7), ExceptionClass::Runtime, message);
}

#[test]
fn testGetContents() {
    assert_eq!(b"data", &*with_data("data").contents().unwrap());
}

#[test]
fn testGetMetadata() {
    let stream = temporary("rb+");
    let metadata = stream.metadata().unwrap();
    for key in [
        "wrapper_type",
        "stream_type",
        "mode",
        "unread_bytes",
        "seekable",
        "uri",
    ] {
        assert!(metadata.contains_key(&Key::from(key)), "{key}");
    }
    assert!(Value::from("php://temp").identical(&stream.metadata_value("uri")));
    stream.detach();
    assert!(stream.metadata().is_none());
}

#[test]
fn testGetPeerNameReturnsNullWithoutRemoteEnd() {
    let stream = temporary("rb+");
    assert_eq!(None, stream.peer_name());
    stream.detach();
    assert_eq!(None, stream.peer_name());
}

#[test]
fn testDoNotCloseResourceOnObjectDestruction() {
    let handle = open("php://temp", "rb+");
    drop(Stream::new(&Value::Resource(handle.clone())).unwrap());
    assert!(handle.is_open());
}

/// Upstream's stream is one of a pair; here it is the stream of a
/// connection.
#[test]
fn testHasDataToRead() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = i64::from(server.local_addr().unwrap().port());
    let parameters = Parameters::new(&assoc(&[("port", port.into())]));
    let stream = StreamFactory.create_stream(&parameters).unwrap();
    let (mut remote, _) = server.accept().unwrap();
    assert!(!stream.has_data_to_read().unwrap());
    remote.write_all(b"+first\r\n+second\r\n").unwrap();
    while !stream.has_data_to_read().unwrap() {}
    assert_eq!(b"+first\r\n", &*stream.read(-1).unwrap());
    assert!(stream.has_data_to_read().unwrap());
    assert_eq!(b"+second\r\n", &*stream.read(-1).unwrap());
    assert!(!stream.has_data_to_read().unwrap());
    drop(remote);
    // The end of the stream.
    while !stream.has_data_to_read().unwrap() {}
    stream.close();
}

#[test]
fn testWriteEmptyData() {
    let written = temporary("rb+").write(b"");
    assert_throws(
        written,
        ExceptionClass::Runtime,
        "Unable to write to stream",
    );
}
