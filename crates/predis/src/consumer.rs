//! Port of Predis\Consumer: what reads the messages that a server sends by
//! itself.
//!
//! Upstream's interfaces and abstract classes have no code of their own
//! here: the methods are those of the consumers.
//!
//! Upstream: predis/predis src/Consumer/AbstractConsumer.php src/Consumer/AbstractDispatcherLoop.php src/Consumer/ConsumerInterface.php src/Consumer/DispatcherLoopInterface.php

pub mod pub_sub;
pub mod push;

use crate::client::ClientInterface;
use crate::exception::Exception;
use crate::observability;

/// `recordPubSubMessage('in', ...)` with the attributes of the client.
fn record_received<C: ClientInterface + ?Sized>(
    client: &C,
    channel: &str,
) -> Result<(), Exception> {
    if let Some(collector) = observability::collector() {
        let attributes = client.options().metric_attributes()?;
        collector.record_pub_sub_message("in", channel, false, Some(&attributes));
    }
    Ok(())
}
