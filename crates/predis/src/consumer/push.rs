//! Port of Predis\Consumer\Push: the push notifications of the protocol 3.
//!
//! Upstream: predis/predis src/Consumer/Push/Consumer.php src/Consumer/Push/DispatcherLoop.php src/Consumer/Push/PushResponse.php src/Consumer/Push/PushResponseInterface.php src/Consumer/Push/PushNotificationException.php

use std::collections::BTreeMap;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Value};

use super::record_received;
use crate::client::ClientInterface;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;
use crate::php;
use crate::response::Response;

/// `PUB_SUB_DATA_TYPE`.
pub const PUB_SUB_DATA_TYPE: &str = "pubsub";
/// `MONITOR_DATA_TYPE`.
pub const MONITOR_DATA_TYPE: &str = "monitor";
/// `INVALIDATE_DATA_TYPE`.
pub const INVALIDATE_DATA_TYPE: &str = "invalidate";
/// `MESSAGE_DATA_TYPE`.
pub const MESSAGE_DATA_TYPE: &str = "message";

/// `Predis\Consumer\Push\PushResponse`.
#[derive(Debug, Clone, PartialEq)]
pub struct PushResponse {
    response: PhpArray,
}

impl PushResponse {
    /// `new PushResponse($serverResponse)`.
    pub const fn new(response: PhpArray) -> Self {
        Self { response }
    }

    /// `getDataType()`.
    ///
    /// # Errors
    ///
    /// A `PushNotificationException` for a reply without a type.
    pub fn data_type(&self) -> Result<String, Exception> {
        let kind = php::at(&self.response, 0);
        if kind.is_null() {
            let message = "Invalid server response";
            return Err(Exception::new(ExceptionClass::PushNotification, message));
        }
        Ok(string_of(&kind))
    }

    /// `getPayload()`: the reply without its type.
    pub fn payload(&self) -> PhpArray {
        PhpArray::list(self.response.values().skip(1).cloned())
    }

    /// `isset($response[$offset])`.
    pub fn offset_exists(&self, offset: impl Into<Key>) -> bool {
        !self.offset_get(offset).is_null()
    }

    /// `$response[$offset]`; `null` for an offset that is not there.
    pub fn offset_get(&self, offset: impl Into<Key>) -> Value {
        let value = self.response.get(&offset.into());
        value.cloned().unwrap_or_default()
    }

    /// `$response[$offset] = $value`.
    pub fn offset_set(&mut self, offset: impl Into<Key>, value: Value) {
        self.response.insert(offset, value);
    }

    /// `unset($response[$offset])`.
    pub fn offset_unset(&mut self, offset: impl Into<Key>) {
        self.response.remove(&offset.into());
    }
}

impl PhpObject for PushResponse {
    fn class(&self) -> &'static str {
        "Predis\\Consumer\\Push\\PushResponse"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            "Predis\\Consumer\\Push\\PushResponse",
            "Predis\\Consumer\\Push\\PushResponseInterface",
            "Predis\\Response\\ResponseInterface",
            "ArrayAccess",
        ]
        .iter()
        .any(|known| known.eq_ignore_ascii_case(class))
    }
}

/// `$response instanceof PushResponseInterface`.
pub fn push_response(response: &Response) -> Option<&PushResponse> {
    let Response::Value(Value::Object(object)) = response else {
        return None;
    };
    object.downcast_ref()
}

/// `Predis\Consumer\Push\Consumer`, also a Rust iterator, which gives
/// `None` for a reply that is not a notification.
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct Consumer<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    is_valid: bool,
    position: i64,
    /// Whether the Rust iterator gave a notification.
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for Consumer<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consumer")
            .field("is_valid", &self.is_valid)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

/// What a consumer calls before it reads, such as to subscribe.
pub type PreLoopCallback<'a, C> = &'a mut dyn FnMut(&C) -> Result<(), Exception>;

impl<'c, C: ClientInterface + ?Sized> Consumer<'c, C> {
    /// `new Consumer($client, $preLoopCallback)`.
    ///
    /// # Errors
    ///
    /// What the callback throws.
    pub fn new(
        client: &'c C,
        pre_loop_callback: Option<PreLoopCallback<'_, C>>,
    ) -> Result<Self, Exception> {
        if let Some(callback) = pre_loop_callback {
            callback(client)?;
        }
        Ok(Self {
            client,
            is_valid: true,
            position: 0,
            started: false,
        })
    }

    /// `getClient()`.
    pub const fn client(&self) -> &'c C {
        self.client
    }

    /// `stop($drop)`: ends the loop, and closes the connection with `true`.
    pub fn stop(&mut self, drop: bool) -> bool {
        self.is_valid = false;
        if drop {
            self.client.disconnect();
        }
        true
    }

    /// `rewind()`: nothing.
    #[expect(clippy::unused_self, reason = "a method of the iterator in PHP")]
    pub const fn rewind(&self) {}

    /// `current()`: the next reply, when it is a notification.
    ///
    /// # Errors
    ///
    /// What reading throws.
    pub fn current(&self) -> Result<Option<PushResponse>, Exception> {
        let response = self.client.connection().read()?;
        let Some(response) = push_response(&response).cloned() else {
            return Ok(None);
        };
        let kind = response.offset_get(0);
        let channel = if php::is(&kind, "message") {
            response.offset_get(1)
        } else if php::is(&kind, "pmessage") {
            response.offset_get(2)
        } else {
            Value::Null
        };
        if !channel.is_null() {
            record_received(self.client, &string_of(&channel))?;
        }
        Ok(Some(response))
    }

    /// `valid()`: whether the consumer was not stopped.
    pub const fn valid(&self) -> bool {
        self.is_valid
    }

    /// `next()`.
    pub const fn advance(&mut self) {
        if self.is_valid {
            self.position += 1;
        }
    }

    /// `key()`.
    pub const fn key(&self) -> i64 {
        self.position
    }
}

/// `foreach ($consumer as $notification)`.
impl<C: ClientInterface + ?Sized> Iterator for Consumer<'_, C> {
    type Item = Result<Option<PushResponse>, Exception>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.started {
            self.advance();
        }
        self.started = true;
        self.is_valid.then(|| self.current())
    }
}

/// A callback of the dispatcher loop: the payload of a notification.
pub type Callback<'c, C> =
    Box<dyn FnMut(PhpArray, &mut DispatcherLoop<'c, C>) -> Result<(), Exception> + 'c>;

/// `Predis\Consumer\Push\DispatcherLoop`: callbacks for the notifications
/// of each type.
pub struct DispatcherLoop<'c, C: ClientInterface + ?Sized> {
    consumer: Consumer<'c, C>,
    /// The callbacks by type; `None` while its callback runs.
    callbacks: BTreeMap<String, Option<Callback<'c, C>>>,
    default_callback: Option<Callback<'c, C>>,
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

    /// `setDefaultCallback($callback)`: the callback of the other types;
    /// `None` removes it.
    pub fn set_default_callback(&mut self, callback: Option<Callback<'c, C>>) {
        self.default_callback = callback;
    }

    /// `attachCallback($messageType, $callback)`.
    pub fn attach_callback(&mut self, message_type: &str, callback: Callback<'c, C>) {
        self.callbacks
            .insert(message_type.to_owned(), Some(callback));
    }

    /// `detachCallback($messageType)`.
    pub fn detach_callback(&mut self, message_type: &str) {
        self.callbacks.remove(message_type);
    }

    /// `run()`: dispatches the notifications until the consumer stops.
    ///
    /// # Errors
    ///
    /// What reading or a callback throws.
    pub fn run(&mut self) -> Result<(), Exception> {
        while self.consumer.valid() {
            if let Some(notification) = self.consumer.current()? {
                let message_type = notification.data_type()?;
                self.dispatch(&message_type, notification.payload())?;
            }
            self.consumer.advance();
        }
        Ok(())
    }

    fn dispatch(&mut self, message_type: &str, payload: PhpArray) -> Result<(), Exception> {
        if let Some(slot) = self.callbacks.get_mut(message_type)
            && let Some(mut callback) = slot.take()
        {
            let result = callback(payload, self);
            if let Some(slot @ None) = self.callbacks.get_mut(message_type) {
                *slot = Some(callback);
            }
            return result;
        }
        if let Some(mut callback) = self.default_callback.take() {
            let result = callback(payload, self);
            self.default_callback.get_or_insert(callback);
            result?;
        }
        Ok(())
    }

    /// `stop()`.
    pub fn stop(&mut self) {
        self.consumer.stop(false);
    }
}
