mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use chrono::Utc;
use common::*;
use serde_json::json;
use uuid::Uuid;
use zakchat_server::realtime::{RealtimeEnvelope, RealtimeError, RealtimeTransport};

#[derive(Default)]
struct RecordingTransport {
    kicks: Mutex<Vec<(String, i32)>>,
    publishes: Mutex<Vec<(Vec<Uuid>, String)>>,
}

#[async_trait]
impl RealtimeTransport for RecordingTransport {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError> {
        self.publishes
            .lock()
            .unwrap()
            .push((recipients.to_vec(), envelope.event_type.clone()));
        Ok(())
    }

    async fn kick(&self, im_user_id: &str, code: i32) -> Result<(), RealtimeError> {
        self.kicks
            .lock()
            .unwrap()
            .push((im_user_id.to_string(), code));
        Ok(())
    }
}

#[tokio::test]
async fn device_delete_and_password_change_kick_device_im_ids() {
    let transport = Arc::new(RecordingTransport::default());
    let app = build_test_app_with_transport_with_engine(transport.clone()).await;

    // Register device 1.
    let reg = register(&app, "alice_01", "Alice").await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);
    let token1 = reg.str("access_token").to_string();
    let reg_im1 = reg.body["im"]["im_user_id"].as_str().unwrap().to_string();
    assert!(reg_im1.starts_with("u"));
    assert_eq!(
        reg.body["im"]["token"].as_str().unwrap().split('.').count(),
        3
    );

    // Login device 2 (same account, distinct device-level im_user_id).
    let dev2 = login_user(&app, "alice_01", "device-alice-02").await;
    assert_eq!(dev2.status, StatusCode::OK, "{}", dev2.body);
    let token2 = dev2.str("access_token").to_string();
    let im2 = dev2.body["im"]["im_user_id"].as_str().unwrap().to_string();
    assert_ne!(reg_im1, im2);
    // Device-level identity: the second login must not kick device 1.
    assert!(transport.kicks.lock().unwrap().is_empty());

    // Removing device 2 kicks its im_user_id at the sidecar.
    let removed = app
        .delete("/api/v1/me/devices/device-alice-02", Some(&token2))
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.body);
    let kicks = transport.kicks.lock().unwrap().clone();
    assert_eq!(kicks, vec![(im2.clone(), 2)]);

    // Login device 3, then change password from device 1 -> device 3 kicked.
    let dev3 = login_user(&app, "alice_01", "device-alice-03").await;
    assert_eq!(dev3.status, StatusCode::OK, "{}", dev3.body);
    let im3 = dev3.body["im"]["im_user_id"].as_str().unwrap().to_string();
    let changed = app
        .put(
            "/api/v1/me/password",
            Some(&token1),
            json!({"old_password": "password123", "new_password": "new-password-456"}),
        )
        .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT, "{}", changed.body);
    let kicks = transport.kicks.lock().unwrap().clone();
    assert_eq!(kicks.last().unwrap(), &(im3.clone(), 2));
    assert!(
        !kicks.iter().any(|(id, _)| id == &reg_im1),
        "current device must not be kicked"
    );

    // Composite transport also forwards wake-up envelopes to the extra transport.
    let envelope = RealtimeEnvelope::new("message.new", json!({}), Utc::now());
    app.state
        .realtime
        .publish(&[Uuid::new_v4()], &envelope)
        .await
        .unwrap();
    assert_eq!(transport.publishes.lock().unwrap().len(), 1);
}

async fn build_test_app_with_transport_with_engine(transport: Arc<RecordingTransport>) -> TestApp {
    let config = zakchat_server::config::Config::for_tests();
    build_test_app_with_transport(
        config,
        Arc::new(zakchat_server::services::reply::StubReplyEngine),
        transport,
    )
    .await
}
