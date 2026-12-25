//! The tests every command test inherits from
//! tests/PHPUnit/PredisCommandTestCase.php, and its helpers.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;

use crate::support::{assert_arguments, vals};

/// `testCommandId()`.
pub fn command_id(id: &str) {
    let command = Command::create(id, Vec::new()).unwrap();
    assert_eq!(id, command.id().replace('.', ""));
}

/// `testRawArguments()`.
pub fn raw_arguments(id: &str) {
    let expected = vals!["1st", "2nd", "3rd", "4th"];
    let mut command = Command::create(id, Vec::new()).unwrap();
    command.set_raw_arguments(PhpArray::list(expected.clone()));
    assert_arguments(&expected, command.arguments());
}

/// `getCommand()->setArguments($arguments)->getArguments()`.
pub fn filtered(id: &str, arguments: Vec<Value>) -> PhpArray {
    Command::create(id, arguments).unwrap().arguments().clone()
}

/// `getCommand()->parseResponse($raw)`.
pub fn parsed(id: &str, raw: Value) -> Value {
    Command::create(id, Vec::new())
        .unwrap()
        .parse_response(raw)
        .unwrap()
}
