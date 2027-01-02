//! The ported upstream tests (tests/Predis/**/*Test.php), built as one
//! binary: one module per test class.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    non_snake_case,
    reason = "test code: PHPUnit's test names, and a panic is a test failure"
)]
#![expect(
    clippy::doc_markdown,
    reason = "the module docs name upstream's command tests (GET_Test.php) as they are spelled"
)]

mod abstract_container_test;
mod aggregate_option_test;
mod atomic_test;
mod bless_test;
mod client_attributes_test;
mod client_exception_test;
mod client_test;
mod cluster_commands;
mod cluster_container_test;
mod cluster_strategies_test;
mod cluster_test;
mod command_checklist_test;
mod command_command_test;
mod command_test;
mod command_utility_test;
mod commands;
mod commands_option_test;
mod communication_exception_test;
mod composite_protocol_processor_test;
mod config_test;
mod connected_command_test;
mod connection_error_proof_test;
mod connection_errors_test;
mod connection_factory_test;
mod connection_metrics_test;
mod connections_option_test;
mod container_factory_test;
mod crc16_option_test;
mod crc16_test;
mod custom_retry_test;
mod del_test;
mod dispatcher_loop_test;
mod empty_ring_exception_test;
mod error_counter_test;
mod error_test;
mod exceptions_option_test;
mod exists_test;
mod fake_connection;
mod fire_and_forget_test;
mod fthybrid_test;
mod ftprofile_test;
mod ftsearch_timeout_test;
mod get_test;
mod hash_key_test;
mod hash_ring_test;
mod hgetex_test;
mod himport_cluster_test;
mod himport_container_test;
mod himport_option_test;
mod hotkeys_test;
mod hpttl_test;
mod hrandfield_test;
mod hsetex_test;
mod hybrid_search_test;
mod info_test;
mod jsonget_test;
mod key_prefix_processor_test;
mod keyspace_test;
mod lastsave_test;
mod list_key_test;
mod metrics;
mod metrics_config_test;
mod mget_test;
mod migrate_test;
mod mock_connection;
mod mock_stream;
mod monitor_consumer_test;
mod monitor_test;
mod multi_bulk_test;
mod multi_bulk_tuple_test;
mod multi_exec_cluster_test;
mod multi_exec_connected_test;
mod multi_exec_failures_test;
mod multi_exec_state_test;
mod multi_exec_test;
mod object_test;
mod observability_options_test;
mod operation_duration_test;
mod options_test;
mod otel_integration_test;
mod parameters_test;
mod parser_strategy_test;
mod pexpire_test;
mod php_functions_test;
mod pipeline_cleanup_test;
mod pipeline_test;
mod predis_client_connected_test;
mod predis_client_test;
mod predis_exception_test;
mod predis_strategy_test;
mod prefix_option_test;
mod prefixable_command_test;
mod processor_chain_test;
mod protocol_processor_test;
mod pttl_test;
mod pub_sub_consumer_test;
mod pub_sub_metrics_test;
mod push_consumer_test;
mod randomkey_test;
mod raw_command_test;
mod raw_factory_test;
mod recorded_builders;
mod recorded_command_test;
mod recorded_connection_test;
mod recording;
mod redis_factory_test;
mod redis_strategy_test;
mod replication_strategy_test;
mod request_serializer_test;
mod resource_stream_test;
mod response_handlers_test;
mod response_reader_test;
mod retry_test;
mod scan_client;
mod script_command_test;
mod scripted_connection;
mod server_exception_test;
mod session_handler_test;
mod set_key_test;
mod set_test;
mod setex_test;
mod slot_map_test;
mod slot_range_test;
mod slowlog_test;
mod sorted_set_key_test;
mod spop_test;
mod srandmember_test;
mod status_test;
mod stream_connection_test;
mod stream_factory_test;
mod stream_metrics_test;
mod support;
mod test_server;
mod time_test;
mod tls_connection_test;
mod transaction_strategy_test;
mod turns_test;
mod unsubscribe_test;
mod vector_set_test;
mod waitaof_test;
