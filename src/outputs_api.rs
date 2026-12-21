//! HTTP routes for named outputs and which outputs each overlay shows on (src/outputs.rs).
//!
//! Behind the guard in src/auth_api.rs like every route. The output pages themselves never
//! call these: they get their output with the state snapshot.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

use crate::outputs::{self, Output};
use crate::state::AppState;

type ApiError = (StatusCode, String);

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/outputs", get(list))
        .route("/api/outputs/{id}", put(save).delete(remove))
        .route("/api/overlays/{id}/outputs", put(set_targets))
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn store_error(e: anyhow::Error) -> ApiError {
    match e.downcast_ref::<outputs::TooMany>() {
        Some(t) => (StatusCode::BAD_REQUEST, t.0.clone()),
        None => internal(e),
    }
}

fn list_json(state: &AppState) -> Value {
    json!({ "outputs": state.outputs.list(), "prop_targets": state.outputs.targets() })
}

async fn list(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(list_json(&state))
}

async fn save(State(state): State<Arc<AppState>>, Path(id): Path<String>, Json(mut o): Json<Output>) -> Result<Json<Value>, ApiError> {
    o.id = id;
    let o = outputs::normalize(o).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || st.outputs.put(o)).await.map_err(internal)?.map_err(store_error)?;
    // Open output pages take the change at once.
    state.broadcast_now();
    Ok(Json(list_json(&state)))
}

async fn remove(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    if id == outputs::MAIN {
        return Err((StatusCode::BAD_REQUEST, "The projector can't be deleted".into()));
    }
    let st = Arc::clone(&state);
    let found = tokio::task::spawn_blocking(move || st.outputs.delete(&id)).await.map_err(internal)?.map_err(internal)?;
    if !found {
        return Err((StatusCode::NOT_FOUND, "No such output".into()));
    }
    state.broadcast_now();
    Ok(Json(list_json(&state)))
}

#[derive(Deserialize)]
struct TargetsReq {
    /// Output ids; empty = every output.
    outputs: Vec<String>,
}

async fn set_targets(State(state): State<Arc<AppState>>, Path(id): Path<String>, Json(req): Json<TargetsReq>) -> Result<Json<Value>, ApiError> {
    if state.overlays.get(&id).is_none() {
        return Err((StatusCode::NOT_FOUND, "No such overlay".into()));
    }
    let st = Arc::clone(&state);
    let ids = tokio::task::spawn_blocking(move || {
        // Overlays deleted since are forgotten here, so the list never fills up with them.
        let known: Vec<String> = st.overlays.list().into_iter().map(|o| o.id).collect();
        for stale in st.outputs.targets().keys().filter(|k| !known.contains(k)) {
            st.outputs.forget_overlay(stale);
        }
        st.outputs.set_targets(&id, &req.outputs)
    })
    .await
    .map_err(internal)?
    .map_err(store_error)?;
    state.broadcast_now();
    Ok(Json(json!({ "outputs": ids, "prop_targets": state.outputs.targets() })))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use serde_json::{Value, json};
    use std::net::SocketAddr;
    use std::sync::Arc;
    use tower::ServiceExt;

    const LAN: [u8; 4] = [192, 168, 88, 50];
    const LOCAL: [u8; 4] = [127, 0, 0, 1];

    struct Env {
        _dir: tempfile::TempDir,
        data: std::path::PathBuf,
        state: Arc<crate::state::AppState>,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let db = Arc::new(crate::db::Database::open(data.clone()).unwrap());
        let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
        Env { _dir: dir, data, state }
    }

    async fn call(e: &Env, peer: [u8; 4], method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let app = crate::api::router(Arc::clone(&e.state)).layer(MockConnectInfo(SocketAddr::from((peer, 50000))));
        let mut req = Request::builder().method(method).uri(uri);
        let body = match body {
            Some(v) => {
                req = req.header("content-type", "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let resp = app.oneshot(req.body(body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn outputs_are_saved_listed_and_deleted() {
        let e = env();
        let (status, body) = call(&e, LOCAL, "GET", "/api/outputs", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["outputs"][0]["id"], "main");
        let (status, body) = call(&e, LOCAL, "PUT", "/api/outputs/stream", Some(json!({ "name": "Livestream", "mode": "lower_third", "background": "transparent" }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["outputs"][1]["name"], "Livestream");
        assert!(e.data.join(crate::outputs::OUTPUTS_FILE).exists());
        let (status, _) = call(&e, LOCAL, "PUT", "/api/outputs/Bad%20Id", Some(json!({}))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&e, LOCAL, "DELETE", "/api/outputs/main", None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&e, LOCAL, "DELETE", "/api/outputs/stream", None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = call(&e, LOCAL, "DELETE", "/api/outputs/stream", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn overlay_outputs_need_an_overlay_and_forget_deleted_ones() {
        let e = env();
        call(&e, LOCAL, "PUT", "/api/outputs/lobby", Some(json!({ "name": "Lobby" }))).await;
        let (status, _) = call(&e, LOCAL, "PUT", "/api/overlays/nope/outputs", Some(json!({ "outputs": ["lobby"] }))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        for id in ["o1", "o2"] {
            let (status, _) = call(&e, LOCAL, "PUT", &format!("/api/overlays/{id}"), Some(json!({ "name": id, "items": [] }))).await;
            assert_eq!(status, StatusCode::OK);
        }
        let (status, body) = call(&e, LOCAL, "PUT", "/api/overlays/o1/outputs", Some(json!({ "outputs": ["lobby"] }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["outputs"], json!(["lobby"]));
        call(&e, LOCAL, "DELETE", "/api/overlays/o1", None).await;
        let (_, body) = call(&e, LOCAL, "PUT", "/api/overlays/o2/outputs", Some(json!({ "outputs": ["main"] }))).await;
        assert_eq!(body["prop_targets"], json!({ "o2": ["main"] }), "o1 was deleted: forgotten");
    }

    #[tokio::test]
    async fn output_pages_open_without_login_but_changes_need_it() {
        let e = env();
        e.state.auth.set_password(Some("amazing-grace"), false).unwrap();
        // Like /display, an output's page and its socket are read-only screens.
        for page in ["/display/lobby", "/display/main/", "/ws?role=display&output=lobby"] {
            let (status, _) = call(&e, LAN, "GET", page, None).await;
            assert!(status != StatusCode::UNAUTHORIZED && status != StatusCode::SEE_OTHER, "{page}: {status}");
        }
        let (status, _) = call(&e, LAN, "GET", "/display/lobby/x", None).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "only /display/<id>");
        let (status, _) = call(&e, LAN, "PUT", "/api/outputs/x", Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(&e, LAN, "GET", "/api/outputs", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
