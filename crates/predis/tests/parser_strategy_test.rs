//! Port of the tests of Predis\Protocol\Parser.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Parser/ParserStrategyResolverTest.php tests/Predis/Protocol/Parser/UnexpectedTypeExceptionTest.php tests/Predis/Protocol/Parser/Strategy/Resp2StrategyTest.php tests/Predis/Protocol/Parser/Strategy/Resp3StrategyTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::protocol::parser::{
    Parsed, ParserStrategy, ParserStrategyResolver, ParserStrategyResolverInterface as _,
    Resp2Strategy, Resp3Strategy, UnexpectedType, VERBATIM_STRING_EXTENSION_OFFSET,
};
use php2rs_predis_predis::{Exception, ExceptionClass, Response};
use rstest::rstest;

use crate::support::{assert_same, assert_throws};

#[rstest]
#[case::with_resp2_protocol(2, "Resp2Strategy")]
#[case::with_resp3_protocol(3, "Resp3Strategy")]
fn testResolveCorrectlyResolvesStrategyForGivenProtocolVersion(
    #[case] protocol_version: i64,
    #[case] expected: &str,
) {
    let strategy = ParserStrategyResolver.resolve(protocol_version).unwrap();
    assert_eq!(expected, format!("{strategy:?}"));
}

#[test]
fn testResolveThrowsExceptionOnUnexpectedProtocolVersion() {
    assert_throws(
        ParserStrategyResolver.resolve(4),
        ExceptionClass::InvalidArgument,
        "Invalid protocol version given.",
    );
}

#[test]
fn testGetTypeReturnsUnexpectedType() {
    let unexpected = UnexpectedType {
        kind: b'w',
        message: "",
    };
    assert_eq!(b'w', unexpected.kind);
}

/// The reply that the line is.
#[track_caller]
fn response(strategy: &impl ParserStrategy, data: &str) -> Response {
    match strategy.parse_data(data.as_bytes()).unwrap() {
        Parsed::Response(response) => response,
        other => panic!("not a reply of one line: {other:?}"),
    }
}

#[rstest]
fn testParseDataReturnsStatusResponseOnSimpleStringTypeStatus(
    #[values("OK", "QUEUED", "NOKEY", "PONG")] status: &str,
) {
    let actual = response(&Resp2Strategy, &format!("+{status}\r\n"));
    assert!(matches!(actual, Response::Status(actual) if actual.payload() == status));
}

#[test]
fn testParseDataReturnsStringOnSimpleStringTypeNonStatus() {
    let actual = response(&Resp2Strategy, "+string\r\n");
    assert!(matches!(actual, Response::Value(_)));
    assert_same(&"string".into(), &actual.into_value());
}

#[test]
fn testParseDataReturnsErrorObjectOnErrorResponse() {
    let actual = response(&Resp2Strategy, "-ERR unknown command 'helloworld'");
    assert!(matches!(actual, Response::Error(_)));
}

#[test]
fn testParseDataReturnsIntegerOnIntegerResponse() {
    let actual = response(&Resp2Strategy, ":1000\r\n");
    assert_same(&1000_i64.into(), &actual.into_value());
}

#[test]
fn testParseDataReturnsArrayOnArrayCountResponse() {
    let actual = Resp2Strategy.parse_data(b"*3\r\n:1\r\n:2\r\n:3\r\n");
    assert_eq!(Ok(Parsed::Array(3)), actual);
}

#[test]
fn testParseDataReturnsNullOnArrayCountResponseEqualNegativeOne() {
    let actual = response(&Resp2Strategy, "*-1\r\n:1\r\n:2\r\n:3\r\n");
    assert_same(&Value::Null, &actual.into_value());
}

#[test]
fn testParseDataReturnsArrayOnBulkStringSizeResponse() {
    let actual = Resp2Strategy.parse_data(b"$5\r\nhello\r\n");
    assert_eq!(Ok(Parsed::BulkString(5)), actual);
}

#[test]
fn testParseDataReturnsNullOnBulkStringSizeResponseEqualNegativeOne() {
    let actual = response(&Resp2Strategy, "$-1\r\nhello\r\n");
    assert_same(&Value::Null, &actual.into_value());
}

#[test]
fn testParseDataThrowsExceptionOnUnexpectedDataTypeGiven() {
    let parsed = Resp2Strategy.parse_data(b"\\-1\r\nhello\r\n");
    assert_throws(
        parsed.map_err(Exception::from),
        ExceptionClass::UnexpectedType,
        "Unexpected data type given.",
    );
}

#[rstest]
#[case::testParseDataReturnsNullOnNullType("_\r\n", Value::Null)]
#[case::testParseDataReturnsFloatOnDoubleType(",1.23\r\n", 1.23.into())]
#[case::testParseDataReturnsFloatInfinityOnInfinityOrNegativeInfinity(
    ",inf\r\n",
    f64::INFINITY.into()
)]
#[case::negative_infinity(",-inf\r\n", f64::NEG_INFINITY.into())]
#[case::testParseDataReturnsBooleanOnBooleanType("#t\r\n", true.into())]
#[case::boolean_false("#f\r\n", false.into())]
fn reads_the_types_of_resp3(#[case] data: &str, #[case] expected: Value) {
    assert_same(&expected, &response(&Resp3Strategy, data).into_value());
}

#[rstest]
#[case::greater_than_integer_limit(
    "(3492890328409238509324850943850943825024385\r\n",
    3_492_890_328_409_238_509_324_850_943_850_943_825_024_385.0.into()
)]
#[case::lower_than_integer_limit("(34928903\r\n", 34_928_903_i64.into())]
#[case::integer_limit("(9223372036854775807\r\n", i64::MAX.into())]
#[case::one_above_integer_limit("(9223372036854775808\r\n", 9_223_372_036_854_775_808.0.into())]
#[case::negative_within_integer_limit("(-34928903\r\n", (-34_928_903_i64).into())]
#[case::negative_integer_limit("(-9223372036854775808\r\n", i64::MIN.into())]
#[case::negative_below_integer_limit(
    "(-3492890328409238509324850943850943825024385\r\n",
    (-3_492_890_328_409_238_509_324_850_943_850_943_825_024_385.0).into()
)]
fn testParseDataReturnsIntegerOrFloatOnBigNumberType(#[case] data: &str, #[case] expected: Value) {
    assert_same(&expected, &response(&Resp3Strategy, data).into_value());
}

#[rstest]
#[case::testParseDataReturnsArrayOnBlobErrorType(
    "!21\r\nSYNTAX invalid syntax\r\n",
    Parsed::BlobError(21)
)]
#[case::testParseDataReturnsArrayOnVerbatimStringType(
    "=15\r\ntxt:Some string\r\n",
    Parsed::VerbatimString { length: 15, offset: VERBATIM_STRING_EXTENSION_OFFSET }
)]
#[case::testParseDataReturnsArrayOnMapType("%2\r\n+first\r\n:1\r\n+second\r\n:2", Parsed::Map(2))]
#[case::testParseDataReturnsArrayOnSetType("~4\r\n+first\r\n:1\r\n+second\r\n:2", Parsed::Set(4))]
#[case::testParseDataReturnsArrayOnPushType(
    ">4\r\n+pubsub\r\n+message\r\n+somechannel\r\n+this is the message",
    Parsed::Push(4)
)]
fn reads_the_sizes_of_resp3(#[case] data: &str, #[case] expected: Parsed) {
    assert_eq!(Ok(expected), Resp3Strategy.parse_data(data.as_bytes()));
}
