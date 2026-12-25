//! Port of Predis' PUB/SUB consumer and its dispatcher loop.
//!
//! The consumer is PHP's `Iterator`: `rewind()`, `valid()`, `current()`
//! (which reads the next message), `key()` and `next()`, as `foreach`
//! calls them; [`Consumer`] is also a Rust iterator. Its messages are
//! [`Message`]s, PHP's `stdClass` objects. The consumer of the Relay
//! extension is not ported.
//!
//! Upstream: predis/predis src/PubSub/AbstractConsumer.php src/PubSub/Consumer.php src/PubSub/DispatcherLoop.php

use std::collections::BTreeMap;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::client::ClientInterface;
use crate::command::Command;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;

/// `SUBSCRIBE`.
pub const SUBSCRIBE: &str = "subscribe";
/// `UNSUBSCRIBE`.
pub const UNSUBSCRIBE: &str = "unsubscribe";
/// `PSUBSCRIBE`.
pub const PSUBSCRIBE: &str = "psubscribe";
/// `PUNSUBSCRIBE`.
pub const PUNSUBSCRIBE: &str = "punsubscribe";
/// `MESSAGE`.
pub const MESSAGE: &str = "message";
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

/// `Predis\PubSub\Consumer`.
pub struct Consumer<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    options: PhpArray,
    position: Option<i64>,
    status_flags: u8,
    /// Whether the Rust iterator gave a message.
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for Consumer<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consumer")
            .field("options", &self.options)
            .field("position", &self.position)
            .field("status_flags", &self.status_flags)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> Consumer<'c, C> {
    /// `new Consumer($client, $options)`: subscribed to the channels of
    /// the options `subscribe` and `psubscribe`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` over a cluster or without the PUB/SUB
    /// commands, or what subscribing throws.
    pub fn new(client: &'c C, options: Option<&PhpArray>) -> Result<Self, Exception> {
        if client.connection().is_cluster() {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "Cannot initialize a PUB/SUB consumer over cluster connections.",
            ));
        }
        let commands = [
            "publish",
            "subscribe",
            "unsubscribe",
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
            position: None,
            status_flags: STATUS_VALID,
            started: false,
        };
        for action in [SUBSCRIBE, PSUBSCRIBE] {
            let Some(channels) = consumer.options.get(&Key::from(action)).cloned() else {
                continue;
            };
            if channels.is_null() {
                continue;
            }
            if action == SUBSCRIBE {
                consumer.subscribe(vec![channels])?;
            } else {
                consumer.psubscribe(vec![channels])?;
            }
        }
        Ok(consumer)
    }

    /// `getClient()`.
    pub const fn client(&self) -> &'c C {
        self.client
    }

    /// The status flags.
    pub const fn status_flags(&self) -> u8 {
        self.status_flags
    }

    const fn is_flag_set(&self, value: u8) -> bool {
        self.status_flags & value == value
    }

    /// `subscribe(...$channels)`: channels, or a list of them.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn subscribe(&mut self, channels: Vec<Value>) -> Result<(), Exception> {
        self.write_request(SUBSCRIBE, channels)?;
        self.status_flags |= STATUS_SUBSCRIBED;
        Ok(())
    }

    /// `unsubscribe(...$channels)`: all channels without one.
    ///
    /// # Errors
    ///
    /// What sending the command throws.
    pub fn unsubscribe(&self, channels: Vec<Value>) -> Result<(), Exception> {
        self.write_request(UNSUBSCRIBE, channels)
    }

    /// `psubscribe(...$patterns)`.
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
        }
        Ok(!drop)
    }

    fn write_request(&self, method: &str, arguments: Vec<Value>) -> Result<(), Exception> {
        let arguments = Command::normalize_arguments(PhpArray::list(arguments));
        let command = self
            .client
            .create_command(method, arguments.values().cloned().collect())?;
        self.client.connection().write_request(&command)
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
        let connection = self.client.connection();
        let Some(node) = connection.as_node() else {
            let class = connection.class();
            return Err(Exception::new(
                ExceptionClass::Error,
                format!("Call to undefined method {class}::read()"),
            ));
        };
        let response = node.read()?.into_value();
        let item = |index: i64| match &response {
            Value::Array(array) => array.get(&Key::Int(index)).cloned().unwrap_or_default(),
            _ => Value::Null,
        };
        let kind = string_of(&item(0));
        let message = match &*kind {
            SUBSCRIBE | UNSUBSCRIBE | PSUBSCRIBE | PUNSUBSCRIBE | MESSAGE => {
                if kind != MESSAGE && item(2) == Value::Int(0) {
                    self.invalidate();
                }
                Message {
                    kind,
                    pattern: None,
                    channel: Some(item(1)),
                    payload: item(2),
                }
            }
            PMESSAGE => Message {
                kind,
                pattern: Some(item(1)),
                channel: Some(item(2)),
                payload: item(3),
            },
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

    /// `key()`: `None` (PHP's `null`) before the first `next()`.
    pub const fn key(&self) -> Option<i64> {
        self.position
    }

    /// `next()`: the position moves on while the consumer is valid.
    pub fn advance(&mut self) -> Option<i64> {
        if self.valid() {
            self.position = Some(self.position.map_or(1, |position| position + 1));
        }
        self.position
    }

    /// `valid()`: subscribed to a channel or a pattern, and not stopped.
    pub const fn valid(&self) -> bool {
        let subscriptions = STATUS_SUBSCRIBED | STATUS_PSUBSCRIBED;
        self.is_flag_set(STATUS_VALID) && self.status_flags & subscriptions > 0
    }

    /// `invalidate()`.
    const fn invalidate(&mut self) {
        self.status_flags = 0;
    }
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

/// `Predis\PubSub\DispatcherLoop`: callbacks for the messages of each
/// channel.
pub struct DispatcherLoop<'c, C: ClientInterface + ?Sized> {
    pubsub: Consumer<'c, C>,
    /// The callbacks by channel; `None` while its callback runs.
    callbacks: BTreeMap<String, Option<ChannelCallback<'c, C>>>,
    default_callback: Option<MessageCallback<'c, C>>,
    subscription_callback: Option<MessageCallback<'c, C>>,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for DispatcherLoop<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DispatcherLoop")
            .field("pubsub", &self.pubsub)
            .field("callbacks", &self.callbacks.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> DispatcherLoop<'c, C> {
    /// `new DispatcherLoop($pubsub)`.
    pub const fn new(pubsub: Consumer<'c, C>) -> Self {
        Self {
            pubsub,
            callbacks: BTreeMap::new(),
            default_callback: None,
            subscription_callback: None,
        }
    }

    /// `getPubSubConsumer()`.
    pub const fn pub_sub_consumer(&mut self) -> &mut Consumer<'c, C> {
        &mut self.pubsub
    }

    /// `subscriptionCallback($callable)`: the callback of the messages
    /// that are not `message` or `pmessage`; `None` removes it.
    pub fn subscription_callback(&mut self, callable: Option<MessageCallback<'c, C>>) {
        self.subscription_callback = callable;
    }

    /// `defaultCallback($callable)`. As upstream, it sets the
    /// subscription callback: the default one is never called.
    pub fn default_callback(&mut self, callable: Option<MessageCallback<'c, C>>) {
        self.subscription_callback = callable;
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
        self.pubsub.subscribe(vec![Value::from(channel)])
    }

    /// `detachCallback($channel)`: unsubscribes from the channel.
    ///
    /// # Errors
    ///
    /// What unsubscribing throws.
    pub fn detach_callback(&mut self, channel: &str) -> Result<(), Exception> {
        let name = self.prefix_keys() + channel;
        if self.callbacks.remove(&name).is_some() {
            self.pubsub.unsubscribe(vec![Value::from(channel)])?;
        }
        Ok(())
    }

    /// `run()`: dispatches the messages until the consumer stops.
    ///
    /// # Errors
    ///
    /// What reading a message or a callback throws.
    pub fn run(&mut self) -> Result<(), Exception> {
        self.pubsub.rewind();
        while self.pubsub.valid() {
            let message = self.pubsub.current()?;
            self.dispatch(message)?;
            self.pubsub.advance();
        }
        Ok(())
    }

    fn dispatch(&mut self, message: Message) -> Result<(), Exception> {
        if message.kind != MESSAGE && message.kind != PMESSAGE {
            if let Some(mut callback) = self.subscription_callback.take() {
                let result = callback(message, self);
                self.subscription_callback.get_or_insert(callback);
                result?;
            }
            return Ok(());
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
        self.pubsub.stop(false).map(|_| ())
    }

    /// `getPrefixKeys()`: the prefix of the client's keys.
    fn prefix_keys(&self) -> String {
        let options = self.pubsub.client().options();
        options
            .prefix()
            .map_or_default(|prefix| String::from_utf8_lossy(prefix.prefix()).into_owned())
    }
}
