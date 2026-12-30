mod common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use common::test_app;
use tower::ServiceExt;

/// Verifies every operation declared in `docs/openapi.yaml` is registered on
/// the router (no 404/405), and that auth gating is consistent.
#[tokio::test]
async fn every_openapi_operation_is_registered_and_auth_gated() {
    let app = test_app().await;
    let routes: Vec<(&str, &str, bool)> = vec![
    ("POST", "/api/v1/auth/register", true),
    ("POST", "/api/v1/auth/email-code", true),
    ("POST", "/api/v1/auth/password/forgot", true),
    ("POST", "/api/v1/auth/password/reset", true),
    ("POST", "/api/v1/auth/login", true),
    ("POST", "/api/v1/auth/refresh", true),
    ("POST", "/api/v1/auth/logout", false),
    ("POST", "/api/v1/auth/im-token", false),
    ("GET", "/api/v1/me", false),
    ("PATCH", "/api/v1/me", false),
    ("PUT", "/api/v1/me/password", false),
    ("GET", "/api/v1/me/devices", false),
    ("PUT", "/api/v1/me/devices/alice_01", false),
    ("DELETE", "/api/v1/me/devices/alice_01", false),
    ("DELETE", "/api/v1/me/account", false),
    ("GET", "/api/v1/me/ai-config", false),
    ("PUT", "/api/v1/me/ai-config", false),
    ("DELETE", "/api/v1/me/ai-config", false),
    ("POST", "/api/v1/me/ai-config/test", false),
    ("POST", "/api/v1/ai/suggestions", false),
    ("GET", "/api/v1/users/search?q=x", false),
    ("GET", "/api/v1/users/by-zak-id/alice_01", false),
    ("GET", "/api/v1/users/by-rain-id/alice_01", false),
    ("GET", "/api/v1/users/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/friends/requests", false),
    ("GET", "/api/v1/friends/requests", false),
    ("POST", "/api/v1/friends/requests/00000000-0000-0000-0000-000000000001/accept", false),
    ("POST", "/api/v1/friends/requests/00000000-0000-0000-0000-000000000001/reject", false),
    ("GET", "/api/v1/friends", false),
    ("GET", "/api/v1/friends/status?user_id=00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/friends/00000000-0000-0000-0000-000000000001", false),
    ("GET", "/api/v1/conversations", false),
    ("POST", "/api/v1/conversations", false),
    ("GET", "/api/v1/conversations/00000000-0000-0000-0000-000000000001", false),
    ("PATCH", "/api/v1/conversations/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/read", false),
    ("GET", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/read-state", false),
    ("POST", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/clear", false),
    ("GET", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/messages", false),
    ("POST", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/messages", false),
    ("GET", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/messages/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/messages/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/conversations/00000000-0000-0000-0000-000000000001/messages/00000000-0000-0000-0000-000000000001/delete", false),
    ("GET", "/api/v1/sync/bootstrap", false),
    ("GET", "/api/v1/sync/events?cursor=1", false),
    ("POST", "/api/v1/groups", false),
    ("GET", "/api/v1/groups", false),
    ("GET", "/api/v1/groups/search?q=x", false),
    ("GET", "/api/v1/groups/00000000-0000-0000-0000-000000000001", false),
    ("PATCH", "/api/v1/groups/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/groups/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/mute-all", false),
    ("GET", "/api/v1/groups/00000000-0000-0000-0000-000000000001/members", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/members", false),
    ("PATCH", "/api/v1/groups/00000000-0000-0000-0000-000000000001/members/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/groups/00000000-0000-0000-0000-000000000001/members/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/leave", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/join", false),
    ("GET", "/api/v1/groups/00000000-0000-0000-0000-000000000001/join-requests", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/join-requests/00000000-0000-0000-0000-000000000001/approve", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/join-requests/00000000-0000-0000-0000-000000000001/reject", false),
    ("GET", "/api/v1/groups/00000000-0000-0000-0000-000000000001/announcements", false),
    ("POST", "/api/v1/groups/00000000-0000-0000-0000-000000000001/announcements/00000000-0000-0000-0000-000000000001/ack", false),
    ("GET", "/api/v1/groups/00000000-0000-0000-0000-000000000001/announcements/00000000-0000-0000-0000-000000000001/acks", false),
    ("POST", "/api/v1/moments", false),
    ("GET", "/api/v1/moments/feed", false),
    ("GET", "/api/v1/users/00000000-0000-0000-0000-000000000001/moments", false),
    ("GET", "/api/v1/moments/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/moments/00000000-0000-0000-0000-000000000001", false),
    ("PUT", "/api/v1/moments/00000000-0000-0000-0000-000000000001/like", false),
    ("DELETE", "/api/v1/moments/00000000-0000-0000-0000-000000000001/like", false),
    ("GET", "/api/v1/moments/00000000-0000-0000-0000-000000000001/likes", false),
    ("POST", "/api/v1/moments/00000000-0000-0000-0000-000000000001/comments", false),
    ("GET", "/api/v1/moments/00000000-0000-0000-0000-000000000001/comments", false),
    ("DELETE", "/api/v1/moments/00000000-0000-0000-0000-000000000001/comments/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/media/uploads", false),
    ("POST", "/api/v1/media/uploads/00000000-0000-0000-0000-000000000001/complete", false),
    ("GET", "/api/v1/media/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/media/00000000-0000-0000-0000-000000000001", false),
    ("GET", "/api/v1/media/00000000-0000-0000-0000-000000000001/content", false),
    ("POST", "/api/v1/virtual-contacts", false),
    ("GET", "/api/v1/virtual-contacts/mine", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001", false),
    ("PATCH", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/policies", false),
    ("PUT", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/policies/default", false),
    ("PUT", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/policies/friends/00000000-0000-0000-0000-000000000001", false),
    ("DELETE", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/policies/friends/00000000-0000-0000-0000-000000000001", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/friend-requests", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/friend-requests", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/friend-requests/00000000-0000-0000-0000-000000000001/accept", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/friend-requests/00000000-0000-0000-0000-000000000001/reject", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/friends", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/pov/friends", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/pov/conversations", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/pov/conversations", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/pov/friends/requests", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/pov/friends/requests", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/workspace", false),
    ("DELETE", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/workspace", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/workspace/file?path=a.txt", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/impersonate", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/memories", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/memories", false),
    ("DELETE", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/memories", false),
    ("DELETE", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/memories/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/persona/distillations", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/persona/distillations", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/persona/distillations/00000000-0000-0000-0000-000000000001", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/persona/distillations/00000000-0000-0000-0000-000000000001/apply", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/runs", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/runs/00000000-0000-0000-0000-000000000001", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/runs/00000000-0000-0000-0000-000000000001/events", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox/start", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox/stop", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox/restart", false),
    ("GET", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox/logs", false),
    ("POST", "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000001/sandbox/exec", false),
    ];
    // Anonymous endpoints (no bearer required) that must reach the handler
    // instead of being auth-gated. `GET /app/latest` returns 404 in tests
    // because the test config points APP_RELEASES_DIR at an empty temp dir.
    let anonymous_routes: Vec<(&str, &str, StatusCode)> =
        vec![("GET", "/api/v1/app/latest", StatusCode::NOT_FOUND)];
    assert_eq!(
        routes.len() + anonymous_routes.len(),
        121,
        "openapi.yaml declares 121 operations"
    );
    for (method, path, public) in routes {
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        let mut builder = Request::builder().method(method).uri(path);
        if public {
            builder = builder.header("content-type", "application/json");
        }
        let body = if public {
            Body::from("{}")
        } else {
            Body::empty()
        };
        let resp = app
            .router
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        assert_ne!(status, StatusCode::NOT_FOUND, "{path} not registered");
        assert_ne!(
            status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{path} method not registered"
        );
        if public {
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{path} should reject empty public body with bad_request, got {status}"
            );
        } else {
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{path} must require auth, got {status}"
            );
        }
    }
    for (method, path, expected) in anonymous_routes {
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        let request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let resp = app
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("router response");
        assert_eq!(
            resp.status(),
            expected,
            "{path} must be reachable anonymously (got {})",
            resp.status()
        );
    }
}
