use crate::domain::EvenNotifier;
use crate::domain::{error::Error, events::KeysRotatedEvent as DomainKeysRotatedEvent};
use anyhow::Context;
use prost::Message;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use redis::streams::StreamMaxlen;

mod v1 {
    tonic::include_proto!("v1");
}
use v1::{Event, KeysRotatedEvent, event::Data as EventData};

/// Implementation of [EvenNotifier] using valkey streams.
pub struct ValkeyEventNotifier {
    connection_manager: ConnectionManager,
}

impl ValkeyEventNotifier {
    pub fn new(connection_manager: ConnectionManager) -> Self {
        Self { connection_manager }
    }
}

#[async_trait::async_trait]
impl EvenNotifier for ValkeyEventNotifier {
    #[tracing::instrument(
        name = "valkey_event_notifier.send_keys_rotated_event",
        level = "error",
        skip(self, event),
        fields(new_key_id=%event.new_key_id)
    )]
    async fn send_keys_rotated_event(&self, event: DomainKeysRotatedEvent) -> Result<(), Error> {
        let mut data: Vec<u8> = Vec::new();

        Event {
            data: Some(EventData::KeysRotatedEvent(KeysRotatedEvent {
                revoked_key_id: event.revoked_key_id.map(|id| id.to_string()),
                new_key_id: event.new_key_id.to_string(),
                new_key_pem: event.new_key,
            })),
        }
        .encode(&mut data)
        .context("Failed to encode event data")?;

        let _: () = self
            .connection_manager
            .clone()
            .xadd_maxlen("events", StreamMaxlen::Approx(20), "*", &[("data", data)])
            .await
            .context("Error sending key rotated event")?;

        Ok(())
    }
}
