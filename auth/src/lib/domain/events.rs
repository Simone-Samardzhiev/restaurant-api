use uuid::Uuid;

/// Event send when the keys have been rotated.
pub struct KeysRotatedEvent {
    pub revoked_key_id: Option<Uuid>,
    pub new_key_id: Uuid,
    pub new_key: String,
}

impl KeysRotatedEvent {
    pub fn new(revoked_key_id: Option<Uuid>, new_key_id: Uuid, new_key: String) -> Self {
        Self { revoked_key_id, new_key_id, new_key }
    }
}
