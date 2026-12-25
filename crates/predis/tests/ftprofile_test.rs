//! The connected test of `FT.PROFILE` whose reply has the times of the query.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTPROFILE_Test.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::argument::schema_fields::TextField;
use php2rs_predis_predis::argument::search::ProfileArguments;
use rstest::rstest;

use crate::support::{list, redis_8, reply};

#[rstest]
#[case::with_SEARCH_context(ProfileArguments::new().search())]
#[case::with_AGGREGATE_context(ProfileArguments::new().aggregate())]
fn testProfileReturnsPerformanceInformationAboutGivenQuery(#[case] arguments: ProfileArguments) {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let schema = list(vec![Value::new_object(TextField::new("text_field"))]);
    let created = redis.call("ftcreate", vec!["index".into(), schema]);
    assert!(created.unwrap().is_ok());

    let arguments = Value::new_object(arguments.query("hello world"));
    let profile = redis.call("ftprofile", vec!["index".into(), arguments]);
    assert!(reply(profile).is_truthy());
}
