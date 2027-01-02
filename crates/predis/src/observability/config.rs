//! Port of Predis\Observability\MetricsConfig: which metrics there are.
//!
//! Upstream: predis/predis src/Observability/MetricsConfig.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};

use super::collector::text_of;
use super::metric_group;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;

/// `MetricsConfig::DEFAULT_BUCKETS_OPERATION_DURATION`, in seconds.
pub const DEFAULT_BUCKETS_OPERATION_DURATION: [f64; 14] = [
    0.0001, 0.000_25, 0.0005, 0.001, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
];
/// `MetricsConfig::DEFAULT_BUCKETS`, in seconds.
pub const DEFAULT_BUCKETS: [f64; 11] = [
    0.0001, 0.0005, 0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0,
];

/// `Predis\Observability\MetricsConfig`.
#[derive(Debug, Clone, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct MetricsConfig {
    is_enabled: bool,
    enabled_metric_groups: Vec<String>,
    include_commands: Vec<String>,
    exclude_commands: Vec<String>,
    hide_pubsub_channel_names: bool,
    hide_stream_names: bool,
    buckets_operation_duration: PhpArray,
    buckets_stream_processing_duration: PhpArray,
    buckets_connection_create_time: PhpArray,
    custom_attributes: PhpArray,
}

/// The numbers as PHP has them, whole ones as integers.
fn buckets(limits: &[f64]) -> PhpArray {
    PhpArray::list(limits.iter().map(|limit| {
        [1_i32, 5, 10]
            .into_iter()
            .find(|whole| limit.to_bits() == f64::from(*whole).to_bits())
            .map_or(Value::Float(*limit), |whole| Value::Int(whole.into()))
    }))
}

impl Default for MetricsConfig {
    fn default() -> Self {
        let groups = [metric_group::CONNECTION_BASIC, metric_group::RESILIENCY];
        Self {
            is_enabled: false,
            enabled_metric_groups: groups.map(str::to_owned).to_vec(),
            include_commands: Vec::new(),
            exclude_commands: Vec::new(),
            hide_pubsub_channel_names: false,
            hide_stream_names: false,
            buckets_operation_duration: buckets(&DEFAULT_BUCKETS_OPERATION_DURATION),
            buckets_stream_processing_duration: buckets(&DEFAULT_BUCKETS),
            buckets_connection_create_time: buckets(&DEFAULT_BUCKETS),
            custom_attributes: PhpArray::new(),
        }
    }
}

fn invalid(message: String) -> Exception {
    Exception::new(ExceptionClass::InvalidArgument, message)
}

fn array(value: &Value) -> PhpArray {
    value.as_array().cloned().unwrap_or_default()
}

fn names(value: &Value) -> Vec<String> {
    array(value).values().map(string_of).collect()
}

/// `array_map('strtoupper', $commands)`.
fn commands(value: &Value) -> Vec<String> {
    let commands = names(value).into_iter();
    commands.map(|name| name.to_ascii_uppercase()).collect()
}

impl MetricsConfig {
    /// `new MetricsConfig($options)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for an option or a group of metrics
    /// that there is not.
    pub fn new(options: &PhpArray) -> Result<Self, Exception> {
        let mut config = Self::default();
        let mut unknown = Vec::new();
        for (name, value) in options.iter() {
            let name = text_of(name);
            match &*name {
                "enabled" => config.is_enabled = value.is_truthy(),
                "enabled_metric_groups" => config.enabled_metric_groups = names(value),
                "include_commands" => config.include_commands = commands(value),
                "exclude_commands" => config.exclude_commands = commands(value),
                "hide_pubsub_channel_names" => {
                    config.hide_pubsub_channel_names = value.is_truthy();
                }
                "hide_stream_names" => config.hide_stream_names = value.is_truthy(),
                "buckets_operation_duration" => config.buckets_operation_duration = array(value),
                "buckets_stream_processing_duration" => {
                    config.buckets_stream_processing_duration = array(value);
                }
                "buckets_connection_create_time" => {
                    config.buckets_connection_create_time = array(value);
                }
                "custom_attributes" => config.custom_attributes = array(value),
                _ => unknown.push(name),
            }
        }
        if !unknown.is_empty() {
            let unknown = unknown.join(", ");
            return Err(invalid(format!("Unknown metrics options: {unknown}")));
        }
        let groups = config.enabled_metric_groups.iter().map(String::as_str);
        let unknown: Vec<&str> = groups
            .filter(|group| !metric_group::ALL.contains(group))
            .collect();
        if !unknown.is_empty() {
            let unknown = unknown.join(", ");
            return Err(invalid(format!("Unknown metric groups: {unknown}")));
        }
        Ok(config)
    }

    /// `isEnabled()`.
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// `isGroupEnabled($group)`.
    pub fn is_group_enabled(&self, group: &str) -> bool {
        self.enabled_metric_groups
            .iter()
            .any(|enabled| enabled == group)
    }

    /// `shouldTrackCommand($commandId)`.
    pub fn should_track_command(&self, command_id: &str) -> bool {
        let has = |commands: &[String]| {
            commands
                .iter()
                .any(|command| command.eq_ignore_ascii_case(command_id))
        };
        if self.include_commands.is_empty() {
            !has(&self.exclude_commands)
        } else {
            has(&self.include_commands)
        }
    }

    /// `hidePubSubChannelNames()`.
    pub const fn hides_pubsub_channel_names(&self) -> bool {
        self.hide_pubsub_channel_names
    }

    /// `hideStreamNames()`.
    pub const fn hides_stream_names(&self) -> bool {
        self.hide_stream_names
    }

    /// `getBucketsOperationDuration()`.
    pub const fn buckets_operation_duration(&self) -> &PhpArray {
        &self.buckets_operation_duration
    }

    /// `getBucketsStreamProcessingDuration()`.
    pub const fn buckets_stream_processing_duration(&self) -> &PhpArray {
        &self.buckets_stream_processing_duration
    }

    /// `getBucketsConnectionCreateTime()`.
    pub const fn buckets_connection_create_time(&self) -> &PhpArray {
        &self.buckets_connection_create_time
    }

    /// `getCustomAttributes()`.
    pub const fn custom_attributes(&self) -> &PhpArray {
        &self.custom_attributes
    }
}

/// `['ExplicitBucketBoundaries' => $buckets]`.
pub(super) fn advisory(buckets: &PhpArray) -> PhpArray {
    php_array!["ExplicitBucketBoundaries" => buckets.clone()]
}
