//! Port of Predis\Consumer\PubSub: the PUB/SUB consumer and its dispatcher
//! loop.
//!
//! The consumer is PHP's `Iterator`: `rewind()`, `valid()`, `current()`
//! (which reads the next message), `key()` and `next()`, as `foreach`
//! calls them; [`Consumer`] is also a Rust iterator. Its messages are
//! [`Message`]s, PHP's `stdClass` objects. The consumer of the Relay
//! extension is not ported.
//!
//! Upstream: predis/predis src/Consumer/PubSub/Consumer.php src/Consumer/PubSub/DispatcherLoop.php src/Consumer/PubSub/SubscriptionContext.php

use std::collections::BTreeMap;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use super::record_received;
use crate::client::ClientInterface;
use crate::command::Command;
use crate::consumer::push::PushResponse;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;
use crate::{observability, php};

/// `SUBSCRIBE`.
pub const SUBSCRIBE: &str = "subscribe";
/// `SSUBSCRIBE`.
pub const SSUBSCRIBE: &str = "ssubscribe";
/// `UNSUBSCRIBE`.
pub const UNSUBSCRIBE: &str = "unsubscribe";
/// `SUNSUBSCRIBE`.
pub const SUNSUBSCRIBE: &str = "sunsubscribe";
/// `PSUBSCRIBE`.
pub const PSUBSCRIBE: &str = "psubscribe";
/// `PUNSUBSCRIBE`.
pub const PUNSUBSCRIBE: &str = "punsubscribe";
/// `MESSAGE`.
pub const MESSAGE: &str = "message";
/// `SMESSAGE`.
pub const SMESSAGE: &str = "smessage";
/// `PMESSAGE`.
pub const PMESSAGE: &str = "pmessage";
/// `PONG`.
pub const PONG: &str = "pong";

/// `STATUS_VALID`.
pub const STATUS_VALID: u8 = 1;
/// `STATUS_SUBSCRIBED`.
pub const STATUS_SUBSCRIBED: u8 = 2;
/// `STATUS_PSUBSCRIBED`.
pub const STATUS_PSUBSCRIBED: u8 = 4;
/// `STATUS_SSUBSCRIBED`.
pub const STATUS_SSUBSCRIBED: u8 = 8;

/// `Predis\Consumer\PubSub\SubscriptionContext`: the channels that a
/// dispatcher loop subscribes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubscriptionContext {
    /// `CONTEXT_SHARDED`: those of a shard, in a cluster.
    Sharded,
    /// `CONTEXT_NON_SHARDED`.
    #[default]
    NonSharded,
}

impl SubscriptionContext {
    /// `getContext()`.
    pub const fn context(self) -> &'static str {
        match self {
            Self::Sharded => "sharded",
            Self::NonSharded => "non_sharded",
        }
    }
}

/// A message of the consumer: PHP's object with `kind`, and `channel`,
/// `pattern` and `payload` as the kind has them.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// `kind`: `message`, `pmessage`, `pong`, or a (un)subscription.
    pub kind: String,
    /// `pattern`, of a `pmessage`.
    pub pattern: Option<Value>,
    /// `channel`, of all but a `pong`.
    pub channel: Option<Value>,
    /// `payload`: the message, or the number of subscriptions.
    pub payload: Value,
}

/// `Predis\Consumer\PubSub\Consumer`.
pub struct Consumer<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    options: PhpArray,
    subscription_context: SubscriptionContext,
    position: i64,
    status_flags: u8,
    /// Whether the Rust iterator gave a message.
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for Consumer<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consumer")
            .field("options", &self.options)
            .field("subscription_context", &self.subscription_context)
            .field("position", &self.position)
            .field("status_flags", &self.status_flags)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> Consumer<'c, C> {
    /// `new Consumer($client, $options)`: subscribed to the channels of
    /// the options `subscribe`, `ssubscribe` and `psubscribe`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` without the PUB/SUB commands, or what
    /// subscribing throws.
    pub fn new(client: &'c C, options: Option<&PhpArray>) -> Result<Self, Exception> {
        let commands = [
            "publish",
            "spublish",
            "subscribe",
            "ssubscribe",
            "unsubscribe",
            "sunsubscribe",
            "psubscribe",
            "punsubscribe",
        ];
        if !client.command_factory()?.supports(&commands) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "PUB/SUB commands are not supported by the current command factory.",
            ));
        }
        let mut consumer = Self {
            client,
            options: options.cloned().unwrap_or_default(),
            subscription_context: if client.connection().is_cluster() {
                SubscriptionContext::Sharded
            } else {
                SubscriptionContext::NonSharded
            },
            position: 0,
            status_flags: STATUS_VALID,
            started: false,
        };
        for action in [SUBSCRIBE, SSUBSCRIBE, PSUBSCRIBE] {
            let Some(channels) = consumer.options.get(&Key::from(action)).cloned() else {
                continue;
            };
            if channels.is_null() {
                continue;
            }
            let channels = vec![channels];
            match action {
                SUBSCRIBE => consumer.subscribe(channels)?,
                SSUBSCRIBE => consumer.ssubscribe(channels)?,
                _ => consumer.psubscribe(channels)?,
            }
        }
        Ok(consumer)
    }

    /// `getClient()`.
    pub const fn client(&self) -> &'c C {
        self.client
    }

    /// `getSubscriptionContext()`.
    pub const fn subscription_context(&self) -> SubscriptionContext {
        self.subscription_context
    }

    /// The status flags.
    pub const fn status_flags(&self) -> u8 {
        self.status_flags
    }

    const fn is_flag_set(&self, value: u8) -> bool {
        self.status_flags & value == value
    }

    /// `subscribe(...$channels)`.
    ///
    /// # Errors
    ///
    /// A `TypeError` for a channel that is not a string, or what sending the
    /// command throws.
    pub fn subscribe(&mut self, channels: Vec<Value>) -> Result<(), Exception> {
        let channels = strings(SUBSCRIBE, channels)?;
        self.write_request(SUBSCRIBE, channels)?;
        self.status_flags |= STATUS_SUBSCRIBED;
        Ok(())
    }

    /// `ssubscribe(...$channels)`: to channels of a shard.
    ///
    /// # Errors
    ///
    /// As [`Self::subscribe`].
    pub fn ssubscribe(&mut self, channels: Vec<Value>) -> Result<(), Exception> {
        let channels = strings(SSUBSCRIBE, channels)?;
        self.write_request(SSUBSCRIBE, channels)?;
        self.status_flags |= STATUS_SSUBSCRIBED;
        Ok(())
    }

    /// `sunsubscribe(...$channels)`: all channels without one.
    ///
    /// # Errors
    ///
    /// As [`Self::subscribe`].
    pub fn sunsubscribe(&self, channels: Vec<Value>) -> Result<(), Exception> {
        self.write_request(SUNSUBSCRIBE, strings(SUNSUBSCRIBE, channels)?)
    }

    /// `unsubscribe(...$channels)`: all channels without one.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn unsubscribe(&self, channels: Vec<Value>) -> Result<(), Exception> {
        self.write_request(UNSUBSCRIBE, channels)
    }

    /// `psubscribe(...$patterns)`: patterns, or a list of them.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn psubscribe(&mut self, patterns: Vec<Value>) -> Result<(), Exception> {
        self.write_request(PSUBSCRIBE, patterns)?;
        self.status_flags |= STATUS_PSUBSCRIBED;
        Ok(())
    }

    /// `punsubscribe(...$patterns)`: all patterns without one.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn punsubscribe(&self, patterns: Vec<Value>) -> Result<(), Exception> {
        self.write_request(PUNSUBSCRIBE, patterns)
    }

    /// `ping($payload)`.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn ping(&self, payload: Option<Value>) -> Result<(), Exception> {
        self.write_request("PING", vec![payload.unwrap_or_default()])
    }

    /// `stop($drop)`: unsubscribes from all channels and patterns, or with
    /// `true` closes the connection at once. `false` for a consumer that
    /// was not valid, otherwise whether it waits for the unsubscriptions.
    ///
    /// # Errors
    ///
    /// What sending the commands throws.
    pub fn stop(&mut self, drop: bool) -> Result<bool, Exception> {
        if !self.valid() {
            return Ok(false);
        }
        if drop {
            self.invalidate();
            self.client.disconnect();
        } else {
            if self.is_flag_set(STATUS_SUBSCRIBED) {
                self.unsubscribe(Vec::new())?;
            }
            if self.is_flag_set(STATUS_PSUBSCRIBED) {
                self.punsubscribe(Vec::new())?;
            }
            if self.is_flag_set(STATUS_SSUBSCRIBED) {
                self.sunsubscribe(Vec::new())?;
            }
        }
        Ok(!drop)
    }

    fn write_request(&self, method: &str, arguments: Vec<Value>) -> Result<(), Exception> {
        let arguments = Command::normalize_arguments(PhpArray::list(arguments));
        let command = self
            .client
            .create_command(method, arguments.values().cloned().collect())?;
        observability::as_client(self.client.options(), |_| {
            self.client.connection().write_request(&command)
        })
    }

    /// `rewind()`: nothing.
    #[expect(clippy::unused_self, reason = "a method of the iterator in PHP")]
    pub const fn rewind(&self) {}

    /// `current()`: the next message, read from the connection.
    ///
    /// # Errors
    ///
    /// A `ClientException` for an unknown kind of message, or what reading
    /// throws.
    pub fn current(&mut self) -> Result<Message, Exception> {
        let response = self.client.connection().read()?.into_value();
        let item = |index: i64| match &response {
            Value::Array(array) => php::at(array, index),
            Value::Object(object) => match object.downcast_ref::<PushResponse>() {
                Some(response) => response.offset_get(index),
                None => Value::Null,
            },
            _ => Value::Null,
        };
        let kind = string_of(&item(0));
        let message = match &*kind {
            SUBSCRIBE | SSUBSCRIBE | UNSUBSCRIBE | SUNSUBSCRIBE | PSUBSCRIBE | PUNSUBSCRIBE
            | MESSAGE | SMESSAGE => {
                if kind == MESSAGE {
                    record_received(self.client, &string_of(&item(1)))?;
                } else if kind != SMESSAGE && item(2) == Value::Int(0) {
                    self.invalidate();
                }
                Message {
                    kind,
                    pattern: None,
                    channel: Some(item(1)),
                    payload: item(2),
                }
            }
            PMESSAGE => {
                record_received(self.client, &string_of(&item(2)))?;
                Message {
                    kind,
                    pattern: Some(item(1)),
                    channel: Some(item(2)),
                    payload: item(3),
                }
            }
            PONG => Message {
                kind,
                pattern: None,
                channel: None,
                payload: item(1),
            },
            _ => {
                return Err(Exception::new(
                    ExceptionClass::Client,
                    format!("Unknown message type '{kind}' received in the PUB/SUB context."),
                ));
            }
        };
        Ok(message)
    }

    /// `key()`.
    pub const fn key(&self) -> i64 {
        self.position
    }

    /// `next()`: the position moves on while the consumer is valid.
    pub const fn advance(&mut self) {
        if self.valid() {
            self.position += 1;
        }
    }

    /// `valid()`: subscribed to a channel or a pattern, and not stopped.
    pub const fn valid(&self) -> bool {
        let subscriptions = STATUS_SUBSCRIBED | STATUS_PSUBSCRIBED | STATUS_SSUBSCRIBED;
        self.is_flag_set(STATUS_VALID) && self.status_flags & subscriptions > 0
    }

    /// `invalidate()`.
    const fn invalidate(&mut self) {
        self.status_flags = 0;
    }
}

/// The arguments of a parameter `string ...$channels`.
fn strings(method: &str, channels: Vec<Value>) -> Result<Vec<Value>, Exception> {
    let channels = channels.into_iter().zip(1..);
    let channels = channels.map(|(channel, number)| match channel {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) => Ok(Value::from(string_of(&channel))),
        Value::String(_) => Ok(channel),
        _ => Err(Exception::new(
            ExceptionClass::TypeError,
            format!(
                "Predis\\Consumer\\PubSub\\Consumer::{method}(): Argument #{number} must be of type string, {} given",
                channel.value_name()
            ),
        )),
    });
    channels.collect()
}

/// `foreach ($consumer as $message)`.
impl<C: ClientInterface + ?Sized> Iterator for Consumer<'_, C> {
    type Item = Result<Message, Exception>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.started {
            self.advance();
        }
        self.started = true;
        if !self.valid() {
            return None;
        }
        Some(self.current())
    }
}

/// `__destruct()`: a consumer that is still valid closes the connection.
impl<C: ClientInterface + ?Sized> Drop for Consumer<'_, C> {
    fn drop(&mut self) {
        // A failure to close is of no use to the one dropping it.
        let _ = self.stop(true);
    }
}

/// A callback of the dispatcher loop for a channel: the payload of a
/// message.
pub type ChannelCallback<'c, C> =
    Box<dyn FnMut(Value, &mut DispatcherLoop<'c, C>) -> Result<(), Exception> + 'c>;

/// A callback of the dispatcher loop for whole messages.
pub type MessageCallback<'c, C> =
    Box<dyn FnMut(Message, &mut DispatcherLoop<'c, C>) -> Result<(), Exception> + 'c>;

/// `Predis\Consumer\PubSub\DispatcherLoop`: callbacks for the messages of each
/// channel.
pub struct DispatcherLoop<'c, C: ClientInterface + ?Sized> {
    consumer: Consumer<'c, C>,
    /// The callbacks by channel; `None` while its callback runs.
    callbacks: BTreeMap<String, Option<ChannelCallback<'c, C>>>,
    default_callback: Option<MessageCallback<'c, C>>,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for DispatcherLoop<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DispatcherLoop")
            .field("consumer", &self.consumer)
            .field("callbacks", &self.callbacks.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> DispatcherLoop<'c, C> {
    /// `new DispatcherLoop($consumer)`.
    pub const fn new(consumer: Consumer<'c, C>) -> Self {
        Self {
            consumer,
            callbacks: BTreeMap::new(),
            default_callback: None,
        }
    }

    /// `getConsumer()`.
    pub const fn consumer(&mut self) -> &mut Consumer<'c, C> {
        &mut self.consumer
    }

    /// `setDefaultCallback($callback)`: the callback of the messages
    /// without one of their own, and of the (un)subscriptions; `None` removes
    /// it.
    pub fn set_default_callback(&mut self, callback: Option<MessageCallback<'c, C>>) {
        self.default_callback = callback;
    }

    /// `attachCallback($channel, $callback)`: subscribes to the channel.
    ///
    /// # Errors
    ///
    /// What subscribing throws.
    pub fn attach_callback(
        &mut self,
        channel: &str,
        callback: ChannelCallback<'c, C>,
    ) -> Result<(), Exception> {
        let name = self.prefix_keys() + channel;
        self.callbacks.insert(name, Some(callback));
        let channels = vec![Value::from(channel)];
        match self.consumer.subscription_context() {
            SubscriptionContext::Sharded => self.consumer.ssubscribe(channels),
            SubscriptionContext::NonSharded => self.consumer.subscribe(channels),
        }
    }

    /// `detachCallback($channel)`: unsubscribes from the channel.
    ///
    /// # Errors
    ///
    /// What unsubscribing throws.
    pub fn detach_callback(&mut self, channel: &str) -> Result<(), Exception> {
        let name = self.prefix_keys() + channel;
        if self.callbacks.remove(&name).is_none() {
            return Ok(());
        }
        let channels = vec![Value::from(channel)];
        match self.consumer.subscription_context() {
            SubscriptionContext::Sharded => self.consumer.sunsubscribe(channels),
            SubscriptionContext::NonSharded => self.consumer.unsubscribe(channels),
        }
    }

    /// `run()`: dispatches the messages until the consumer stops.
    ///
    /// # Errors
    ///
    /// What reading a message or a callback throws.
    pub fn run(&mut self) -> Result<(), Exception> {
        self.consumer.rewind();
        while self.consumer.valid() {
            let message = self.consumer.current()?;
            self.dispatch(message)?;
            self.consumer.advance();
        }
        Ok(())
    }

    fn dispatch(&mut self, message: Message) -> Result<(), Exception> {
        if ![MESSAGE, SMESSAGE, PMESSAGE].contains(&&*message.kind) {
            return self.call_default(message);
        }
        let channel = message.channel.as_ref().map_or_default(string_of);
        if let Some(slot) = self.callbacks.get_mut(&channel)
            && let Some(mut callback) = slot.take()
        {
            let result = callback(message.payload, self);
            if let Some(slot @ None) = self.callbacks.get_mut(&channel) {
                *slot = Some(callback);
            }
            return result;
        }
        self.call_default(message)
    }

    fn call_default(&mut self, message: Message) -> Result<(), Exception> {
        if let Some(mut callback) = self.default_callback.take() {
            let result = callback(message, self);
            self.default_callback.get_or_insert(callback);
            result?;
        }
        Ok(())
    }

    /// `stop()`.
    ///
    /// # Errors
    ///
    /// What unsubscribing throws.
    pub fn stop(&mut self) -> Result<(), Exception> {
        self.consumer.stop(false).map(|_| ())
    }

    /// `getPrefixKeys()`: the prefix of the client's keys.
    fn prefix_keys(&self) -> String {
        let options = self.consumer.client().options();
        options
            .prefix()
            .map_or_default(|prefix| String::from_utf8_lossy(prefix.prefix()).into_owned())
    }
}
