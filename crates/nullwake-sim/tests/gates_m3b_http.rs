//! HTTP fault-injection for OpenAI-compatible adapter (`live-inference` feature).
//!
//! Uses a local stub server — does not require Ollama. Run with:
//! `cargo test -p nullwake-sim --features live-inference --test gates_m3b_http`

use nullwake_sim::inference::{
    CancelFlag, DecisionRequest, InferenceAdapter, InferenceFailureKind, OpenAiCompatibleAdapter,
};
use nullwake_sim::observation::{
    AgentObservation, AvailableActionSpec, KnowledgeSource, OBSERVATION_SCHEMA_VERSION,
};
use nullwake_sim::space::Position2;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone)]
enum StubMode {
    ValidJson { content: String },
    MalformedContent,
    MissingFields,
    InvalidActionJson { request_id: String },
    Slow { delay_ms: u64 },
    Disconnect,
    Http503,
}

struct StubHandle {
    addr: SocketAddr,
    // Keep join handle alive for process lifetime of test.
    _thread: thread::JoinHandle<()>,
    shutdown: Arc<Mutex<bool>>,
}

fn spawn_stub(mode: StubMode) -> StubHandle {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let shutdown = Arc::new(Mutex::new(false));
    let shutdown_flag = shutdown.clone();
    let mode = Arc::new(mode);
    let _thread = thread::spawn(move || {
        listener.set_nonblocking(true).ok();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(30) {
            if *shutdown_flag.lock().unwrap() {
                break;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    handle_client(&mut stream, mode.as_ref());
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });
    // Brief settle.
    thread::sleep(Duration::from_millis(20));
    StubHandle {
        addr,
        _thread,
        shutdown,
    }
}

fn handle_client(stream: &mut TcpStream, mode: &StubMode) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 8192];
    let _ = stream.read(&mut buf);

    match mode {
        StubMode::Disconnect => {
            // Drop without response.
            return;
        }
        StubMode::Slow { delay_ms } => {
            thread::sleep(Duration::from_millis(*delay_ms));
            let body = openai_envelope("{\"schema_version\":\"1.0.0\",\"request_id\":\"x\",\"action\":{\"type\":\"none\"}}");
            write_http(stream, 200, &body);
        }
        StubMode::Http503 => {
            write_http(stream, 503, "{\"error\":{\"message\":\"overloaded\"}}");
        }
        StubMode::MalformedContent => {
            let body = openai_envelope("NOT JSON at all {{{");
            write_http(stream, 200, &body);
        }
        StubMode::MissingFields => {
            write_http(stream, 200, "{\"choices\":[]}");
        }
        StubMode::InvalidActionJson { request_id } => {
            let content = format!(
                "{{\"schema_version\":\"1.0.0\",\"request_id\":\"{request_id}\",\"action\":{{\"type\":\"walk_to\",\"x_m\":99999.0,\"y_m\":99999.0}},\"outcome_hint\":\"action_requested\"}}"
            );
            let body = openai_envelope(&content);
            write_http(stream, 200, &body);
        }
        StubMode::ValidJson { content } => {
            let body = openai_envelope(content);
            write_http(stream, 200, &body);
        }
    }
}

fn openai_envelope(content: &str) -> String {
    let escaped = content.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "{{\"id\":\"stub\",\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":\"{escaped}\"}}}}],\"usage\":{{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}}}"
    )
}

fn write_http(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn sample_request(request_id_override: Option<&str>) -> DecisionRequest {
    let obs = AgentObservation {
        schema_version: OBSERVATION_SCHEMA_VERSION.to_string(),
        sim_unix_seconds: 0,
        agent_id: "hiker-1".into(),
        self_position: Position2::new(10.0, 10.0),
        self_orientation_deg: 0.0,
        movement_status: nullwake_sim::agent::MovementStatus::Stationary,
        position_knowledge: KnowledgeSource::DirectObservation,
        ambient_temperature_c: -20.0,
        wind_speed_m_s: 0.0,
        wind_direction_deg: 0.0,
        goals: vec![],
        available_actions: vec![
            AvailableActionSpec::Wait,
            AvailableActionSpec::WalkTo,
            AvailableActionSpec::Stop,
        ],
        last_action_outcome: None,
        peers: vec![],
        inbox: vec![],
        resources: vec![],
        last_resource_outcome: None,
        ground_elevation_m: None,
        movement_mode: None,
        local_terrain_slope_deg: None,
        remaining_surface_distance_m: None,
    };
    let mut req =
        DecisionRequest::new("hiker-1", 0, 0, 0, obs, "system".into(), "profile".into()).unwrap();
    if let Some(id) = request_id_override {
        req.request_id = id.to_string();
    }
    req
}

#[test]
fn http_valid_response_parses_and_records_tokens() {
    let content = r#"{"schema_version":"1.0.0","request_id":"will-be-ignored-by-adapter-parse","action":{"type":"none"},"rationale":"stub","outcome_hint":"no_action"}"#;
    let stub = spawn_stub(StubMode::ValidJson {
        content: content.into(),
    });
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let req = sample_request(None);
    let resp = adapter.infer(&req, &CancelFlag::new()).unwrap();
    assert!(resp.raw_text.contains("schema_version"));
    assert_eq!(resp.token_usage.as_ref().unwrap().total_tokens, Some(18));
    assert!(resp.wall_clock_latency_ms < 5_000);
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_malformed_content_surfaces_for_upstream_parse() {
    let stub = spawn_stub(StubMode::MalformedContent);
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let resp = adapter
        .infer(&sample_request(None), &CancelFlag::new())
        .unwrap();
    // Adapter returns raw text; structured parse fails upstream.
    assert!(nullwake_sim::inference::parse_structured_output(&resp.raw_text).is_err());
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_missing_fields_is_malformed_envelope() {
    let stub = spawn_stub(StubMode::MissingFields);
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let err = adapter
        .infer(&sample_request(None), &CancelFlag::new())
        .unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::MalformedResponse);
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_timeout_is_bounded() {
    let stub = spawn_stub(StubMode::Slow { delay_ms: 3_000 });
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 200, None);
    let started = Instant::now();
    let err = adapter
        .infer(&sample_request(None), &CancelFlag::new())
        .unwrap_err();
    let elapsed = started.elapsed();
    assert!(
        matches!(
            err.kind,
            InferenceFailureKind::Timeout | InferenceFailureKind::ProviderUnavailable
        ),
        "got {:?}",
        err.kind
    );
    assert!(
        elapsed < Duration::from_millis(1500),
        "timeout not bounded: {elapsed:?}"
    );
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_disconnect_is_provider_unavailable() {
    let stub = spawn_stub(StubMode::Disconnect);
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 2_000, None);
    let err = adapter
        .infer(&sample_request(None), &CancelFlag::new())
        .unwrap_err();
    assert!(
        matches!(
            err.kind,
            InferenceFailureKind::ProviderUnavailable
                | InferenceFailureKind::MalformedResponse
                | InferenceFailureKind::Timeout
        ),
        "got {:?}",
        err.kind
    );
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_503_classified_as_provider_error() {
    let stub = spawn_stub(StubMode::Http503);
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let err = adapter
        .infer(&sample_request(None), &CancelFlag::new())
        .unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::ProviderError);
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_cancel_before_request_is_honored() {
    let stub = spawn_stub(StubMode::ValidJson {
        content: "{}".into(),
    });
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let err = adapter.infer(&sample_request(None), &cancel).unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::Cancelled);
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn http_invalid_action_json_rejected_by_proposal_validator() {
    let req = sample_request(Some("req-fixed"));
    let stub = spawn_stub(StubMode::InvalidActionJson {
        request_id: "req-fixed".into(),
    });
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let resp = adapter.infer(&req, &CancelFlag::new()).unwrap();
    let parsed = nullwake_sim::inference::parse_structured_output(&resp.raw_text).unwrap();
    let domain = nullwake_sim::space::DomainBounds {
        min_x_m: 0.0,
        min_y_m: 0.0,
        max_x_m: 100.0,
        max_y_m: 100.0,
    };
    let err = nullwake_sim::proposal::validate_proposal(
        &parsed,
        &req.request_id,
        &req.observation,
        &domain,
    )
    .unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::InvalidAction);
    *stub.shutdown.lock().unwrap() = true;
}

#[test]
fn cancellation_does_not_interrupt_in_flight_blocking_call() {
    // Documented limitation: CancelFlag after send cannot abort ureq mid-request.
    // Bound is timeout_ms. This test proves cancel-after-start still waits for timeout/response.
    let stub = spawn_stub(StubMode::Slow { delay_ms: 400 });
    let endpoint = format!("http://{}/v1/chat/completions", stub.addr);
    let mut adapter = OpenAiCompatibleAdapter::new(endpoint, "stub-model", 5_000, None);
    let cancel = Arc::new(CancelFlag::new());
    let cancel_bg = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        cancel_bg.cancel();
    });
    let started = Instant::now();
    let result = adapter.infer(&sample_request(None), cancel.as_ref());
    let elapsed = started.elapsed();
    // Either completes with Ok (response arrived) or Cancelled *after* return —
    // but elapsed should reflect the slow stub (~400ms), not an immediate abort.
    assert!(
        elapsed >= Duration::from_millis(300),
        "in-flight cancel must not abort ureq early; elapsed={elapsed:?} result={result:?}"
    );
    *stub.shutdown.lock().unwrap() = true;
}
