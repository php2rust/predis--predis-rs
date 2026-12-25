//! Several threads that share one client, which PHP does not have: none
//! reads the replies of another one.
//!
//! Upstream: none

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::{Client, Exception, Response};

use crate::support::{assoc, reply, vals};

/// The next command of a client, in RESP.
fn command(reader: &mut BufReader<TcpStream>) -> Option<Vec<String>> {
    let mut number = || {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        line.get(1..)?.trim_end().parse::<usize>().ok()
    };
    let count = number()?;
    let mut words = Vec::new();
    for _ in 0..count {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let mut word = vec![0; line[1..].trim_end().parse::<usize>().ok()? + 2];
        reader.read_exact(&mut word).ok()?;
        word.truncate(word.len() - 2);
        words.push(String::from_utf8(word).unwrap());
    }
    Some(words)
}

/// Answers `ECHO`, `MULTI` and `EXEC` as Redis does.
fn serve(stream: TcpStream) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut queued = None::<Vec<String>>;
    while let Some(words) = command(&mut reader) {
        let bulk = |text: &str| format!("${}\r\n{text}\r\n", text.len());
        let answer = match (&*words[0], &mut queued) {
            ("MULTI", queued @ None) => {
                *queued = Some(Vec::new());
                "+OK\r\n".to_owned()
            }
            ("EXEC", queued @ Some(_)) => {
                let replies = queued.take().unwrap();
                format!("*{}\r\n{}", replies.len(), replies.concat())
            }
            ("ECHO", Some(queued)) => {
                queued.push(bulk(&words[1]));
                "+QUEUED\r\n".to_owned()
            }
            ("ECHO", None) => bulk(&words[1]),
            _ => "-ERR unexpected command\r\n".to_owned(),
        };
        // Time for another thread to read it.
        thread::sleep(Duration::from_micros(200));
        writer.write_all(answer.as_bytes()).unwrap();
    }
}

/// A client of such a server.
fn client() -> Client {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = i64::from(listener.local_addr().unwrap().port());
    thread::spawn(move || {
        for stream in listener.incoming() {
            serve(stream.unwrap());
        }
    });
    let parameters = assoc(&[
        ("port", port.into()),
        ("read_write_timeout", Value::Int(10)),
    ]);
    Client::new(&Value::Array(parameters), &Value::Null).unwrap()
}

fn echoes(replies: &[Response]) -> Vec<Value> {
    replies.iter().map(Response::to_value).collect()
}

#[test]
fn pipelines_transactions_and_commands_of_threads_do_not_mix() {
    let client = &client();
    let echo = |i: usize, name: &str| Value::from(format!("{name}-{i}"));
    thread::scope(|scope| {
        for name in ["pipeline a", "pipeline b"] {
            scope.spawn(move || {
                for i in 0..20 {
                    let mut pipeline = client.create_pipeline(None).unwrap();
                    for part in 0..3 {
                        let arguments = vec![echo(10 * i + part, name)];
                        pipeline.call("echo", arguments).unwrap();
                    }
                    let expected: Vec<_> = (0..3).map(|part| echo(10 * i + part, name)).collect();
                    assert_eq!(expected, echoes(&pipeline.execute().unwrap()));
                }
            });
        }
        for name in ["transaction a", "transaction b"] {
            scope.spawn(move || {
                for i in 0..20 {
                    let mut transaction = client.create_transaction(None).unwrap();
                    for part in 0..3 {
                        let arguments = vec![echo(10 * i + part, name)];
                        transaction.call("echo", arguments).unwrap();
                    }
                    let expected: Vec<_> = (0..3).map(|part| echo(10 * i + part, name)).collect();
                    let replies = transaction.execute().unwrap().unwrap();
                    assert_eq!(expected, echoes(&replies));
                }
            });
        }
        scope.spawn(move || {
            for i in 0..50 {
                let expected = echo(i, "command");
                let actual = reply(client.call("echo", vec![expected.clone()]));
                assert_eq!(expected, actual);
            }
        });
    });
}

/// The turn ends with the transaction, also with one that is not executed.
#[test]
fn other_threads_wait_until_the_transaction_ends() {
    let client = &client();
    let mut transaction = client.create_transaction(None).unwrap();
    transaction.call("echo", vals!["in"]).unwrap();
    let is_done = &AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(move || {
            assert_eq!(Value::from("out"), reply(client.call("echo", vals!["out"])));
            is_done.store(true, Ordering::SeqCst);
        });
        thread::sleep(Duration::from_millis(100));
        assert!(!is_done.load(Ordering::SeqCst));
        transaction.execute().unwrap();
    });
    assert!(is_done.load(Ordering::SeqCst));

    let mut transaction = client.create_transaction(None).unwrap();
    let failed = transaction.execute_with(|tx| -> Result<(), Exception> {
        tx.call("echo", vals!["in"])?;
        Err(Exception::new(
            php2rs_predis_predis::ExceptionClass::Server,
            "stops",
        ))
    });
    failed.unwrap_err();
    // It is not executed, so the server still queues.
    let answer = thread::scope(|scope| {
        let other = scope.spawn(|| client.call("echo", vals!["other"]).unwrap());
        other.join().unwrap()
    });
    assert!(matches!(answer, Response::Status(status) if status.payload() == "QUEUED"));
    drop(transaction);
}
