//! Real-time event broadcasting and multi-tenant channel hub (Laravel Echo / Reverb competitor).
//!
//! Enforces:
//! - Strict multi-tenant channel isolation (`tenant:{tenant_id}:{topic}`).
//! - Pre-subscription authorization validation (rejects unauthorized subscriptions before socket upgrade).
//! - Bounded channel buffer capacity (`CHANNEL_CAPACITY = 256`) preventing slow consumer memory leaks.
//! - Presence channel membership tracking.

use crate::authorization::Permission;
use kernel::error::{AppError, ErrorCategory};
use kernel::identity::{PrincipalId, TenantId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock as SyncRwLock};
use std::time::SystemTime;
use tokio::sync::{broadcast, RwLock};

/// Standard buffer capacity for real-time channel fanout before slow consumers drop lagged frames.
pub const CHANNEL_CAPACITY: usize = 256;

/// Permission required to subscribe to platform-wide `global:*` channels.
pub fn global_channel_permission() -> Permission {
    Permission::new("realtime", "global")
}

/// Canonical channel namespace constructors.
pub fn tenant_channel(tenant_id: TenantId, topic: &str) -> String {
    format!("tenant:{tenant_id}:{topic}")
}

pub fn presence_channel(tenant_id: TenantId, room_id: &str) -> String {
    format!("presence:{tenant_id}:{room_id}")
}

pub fn global_channel(topic: &str) -> String {
    format!("global:{topic}")
}

/// A real-time broadcast event envelope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RealtimeEvent {
    pub channel: String,
    pub event: String,
    pub payload: serde_json::Value,
    pub timestamp: SystemTime,
}

impl RealtimeEvent {
    pub fn new(
        channel: impl Into<String>,
        event: impl Into<String>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            channel: channel.into(),
            event: event.into(),
            payload,
            timestamp: SystemTime::now(),
        }
    }
}

/// Thread-safe cluster real-time hub managing channel fan-out and presence.
#[derive(Clone, Default)]
pub struct RealtimeHub {
    channels: Arc<RwLock<HashMap<String, broadcast::Sender<RealtimeEvent>>>>,
    presence_rooms: Arc<RwLock<HashMap<String, HashMap<PrincipalId, serde_json::Value>>>>,
    platform_permissions: Arc<SyncRwLock<HashMap<PrincipalId, HashSet<Permission>>>>,
}

impl RealtimeHub {
    pub fn new() -> Self {
        Self {
            channels: Arc::new(RwLock::new(HashMap::new())),
            presence_rooms: Arc::new(RwLock::new(HashMap::new())),
            platform_permissions: Arc::new(SyncRwLock::new(HashMap::new())),
        }
    }

    /// Grants an explicit platform permission to a principal. Global channels
    /// remain denied by default until a matching `realtime:global` permission
    /// (or an equivalent platform grant) is recorded here.
    pub fn grant_platform_permission(&self, principal_id: PrincipalId, permission: Permission) {
        let mut guard = self
            .platform_permissions
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.entry(principal_id).or_default().insert(permission);
    }

    /// Revokes a previously granted platform permission.
    pub fn revoke_platform_permission(&self, principal_id: &PrincipalId, permission: &Permission) {
        let mut guard = self
            .platform_permissions
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(permissions) = guard.get_mut(principal_id) {
            permissions.remove(permission);
            if permissions.is_empty() {
                guard.remove(principal_id);
            }
        }
    }

    /// Returns whether the principal holds an accepted platform global-channel permission.
    pub fn has_platform_permission(&self, principal_id: &PrincipalId) -> bool {
        let guard = self
            .platform_permissions
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .get(principal_id)
            .map(|permissions| permissions.iter().any(is_global_channel_permission))
            .unwrap_or(false)
    }

    /// Verifies channel subscription authorization.
    ///
    /// Rules:
    /// 1. `tenant:{id}:*` channels can ONLY be subscribed to by principals belonging to that tenant.
    /// 2. `presence:{id}:*` channels can ONLY be subscribed to by principals belonging to that tenant.
    /// 3. `global:*` channels require an explicit platform permission check and fail closed.
    pub fn authorize_subscription(
        &self,
        tenant_id: TenantId,
        principal_id: &PrincipalId,
        channel: &str,
    ) -> Result<(), AppError> {
        let parts: Vec<&str> = channel.split(':').collect();
        if parts.is_empty() || parts[0].is_empty() {
            return Err(AppError::validation("Channel name cannot be empty"));
        }

        match parts[0] {
            "tenant" | "presence" => {
                if parts.len() < 3 {
                    return Err(AppError::validation(format!(
                        "Malformed channel format: {channel}"
                    )));
                }
                let target_tenant = parts[1];
                if target_tenant != tenant_id.to_string() {
                    return Err(AppError::new(
                        "REALTIME_TENANT_MISMATCH",
                        format!(
                            "Tenant {tenant_id} is not authorized to subscribe to channel for tenant {target_tenant}"
                        ),
                        ErrorCategory::Authorization,
                    ));
                }
                Ok(())
            }
            "global" => {
                if parts.len() < 2 || parts[1].is_empty() {
                    return Err(AppError::validation(format!(
                        "Malformed channel format: {channel}"
                    )));
                }
                if principal_id.is_anonymous() || !self.has_platform_permission(principal_id) {
                    return Err(AppError::new(
                        "REALTIME_PLATFORM_FORBIDDEN",
                        format!(
                            "Principal {principal_id} lacks platform permission '{}' for global channel '{channel}'",
                            global_channel_permission()
                        ),
                        ErrorCategory::Authorization,
                    ));
                }
                Ok(())
            }
            other => Err(AppError::validation(format!(
                "Unsupported channel namespace: {other}"
            ))),
        }
    }

    /// Subscribes to a channel with mandatory tenant authorization verification.
    pub async fn subscribe(
        &self,
        tenant_id: TenantId,
        principal_id: &PrincipalId,
        channel: &str,
    ) -> Result<broadcast::Receiver<RealtimeEvent>, AppError> {
        self.authorize_subscription(tenant_id, principal_id, channel)?;

        let mut lock = self.channels.write().await;
        let sender = lock.entry(channel.to_string()).or_insert_with(|| {
            let (tx, _rx) = broadcast::channel(CHANNEL_CAPACITY);
            tx
        });

        Ok(sender.subscribe())
    }

    /// Publishes an event to a broadcast channel.
    /// Returns the number of active subscribers that received the event.
    pub async fn publish(&self, event: RealtimeEvent) -> Result<usize, AppError> {
        // Enforce zero raw unmasked PHI or passwords on the wire
        let payload_str = event.payload.to_string();
        if payload_str.contains("\"password\"") || payload_str.contains("\"ssn\"") {
            return Err(AppError::new(
                "UNMASKED_SENSITIVE_PAYLOAD",
                "Real-time event payload contains unmasked credentials or PHI",
                ErrorCategory::Validation,
            ));
        }

        let lock = self.channels.read().await;
        if let Some(sender) = lock.get(&event.channel) {
            // broadcast send returns Err only when there are 0 active receivers
            match sender.send(event) {
                Ok(count) => Ok(count),
                Err(_) => Ok(0),
            }
        } else {
            Ok(0)
        }
    }

    /// Returns the current active subscriber count for a channel.
    pub async fn subscriber_count(&self, channel: &str) -> usize {
        let lock = self.channels.read().await;
        lock.get(channel).map(|s| s.receiver_count()).unwrap_or(0)
    }

    /// Records a participant joining a presence channel.
    pub async fn join_presence(
        &self,
        tenant_id: TenantId,
        room_id: &str,
        principal_id: PrincipalId,
        metadata: serde_json::Value,
    ) -> Result<Vec<PrincipalId>, AppError> {
        let channel = presence_channel(tenant_id, room_id);
        self.authorize_subscription(tenant_id, &principal_id, &channel)?;

        let mut lock = self.presence_rooms.write().await;
        let room = lock.entry(channel).or_default();
        room.insert(principal_id, metadata);

        Ok(room.keys().cloned().collect())
    }

    /// Records a participant leaving a presence channel.
    pub async fn leave_presence(
        &self,
        tenant_id: TenantId,
        room_id: &str,
        principal_id: &PrincipalId,
    ) -> Vec<PrincipalId> {
        let channel = presence_channel(tenant_id, room_id);
        let mut lock = self.presence_rooms.write().await;
        if let Some(room) = lock.get_mut(&channel) {
            room.remove(principal_id);
            room.keys().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Returns current active members of a presence room.
    pub async fn get_presence_members(
        &self,
        tenant_id: TenantId,
        room_id: &str,
    ) -> HashSet<PrincipalId> {
        let channel = presence_channel(tenant_id, room_id);
        let lock = self.presence_rooms.read().await;
        lock.get(&channel)
            .map(|room| room.keys().cloned().collect())
            .unwrap_or_default()
    }
}

fn is_global_channel_permission(permission: &Permission) -> bool {
    matches!(
        permission.as_str(),
        "realtime:global"
            | "realtime:global:subscribe"
            | "realtime:subscribe_global"
            | "platform:realtime"
            | "platform:global_channels"
            | "platform:global:subscribe"
            | "platform:realtime:global"
    )
}
