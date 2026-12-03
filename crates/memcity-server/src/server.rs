//! Application state, router and handlers.
use crate::addr::parse_addr;
use crate::city::build_city_json;
use crate::config::LlmConfig;
use crate::disasm::{disassemble_function, DisasmResult};
use crate::embed;
use crate::error::ApiError;
use crate::explain::{build_prompt, ExplainClient};
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use memcity_core::hexaddr;
use memcity_core::layout::{layout, Layout};
use memcity_core::manifest::{BuildingManifest, PropsManifest};
use memcity_core::{FunctionRecord, Tier1Data};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use tokio::net::TcpListener;
use tower_http::catch_panic::CatchPanicLayer;

/// Parses the embedded `assets/buildings/manifest.json` and `assets/props/manifest.json`.
pub fn embedded_manifests() -> Result<(BuildingManifest, PropsManifest), String> {
    let b = embed::building_asset("manifest.json")
        .ok_or_else(|| "missing embedded assets/buildings/manifest.json".to_string())?;
    let p = embed::prop_asset("manifest.json")
        .ok_or_else(|| "missing embedded assets/props/manifest.json".to_string())?;
    let b = std::str::from_utf8(&b).map_err(|e| format!("assets/buildings/manifest.json: {e}"))?;
    let p = std::str::from_utf8(&p).map_err(|e| format!("assets/props/manifest.json: {e}"))?;
    let b = BuildingManifest::from_json(b).map_err(|e| format!("assets/buildings/manifest.json: {e}"))?;
    let p = PropsManifest::from_json(p).map_err(|e| format!("assets/props/manifest.json: {e}"))?;
    Ok((b, p))
}

struct Inner {
    tier1: Tier1Data,
    input_path: PathBuf,
    city_json: Bytes,
    llm: LlmConfig,
    disasm_cache: RwLock<BTreeMap<u64, Arc<DisasmResult>>>,
    explain_cache: Mutex<BTreeMap<u64, String>>,
    /// Built on the first explain request, and only when a key is configured.
    explain_client: OnceLock<Result<Option<Arc<ExplainClient>>, String>>,
}

/// Shared server state. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

impl AppState {
    /// Runs the Layout_Engine on `tier1` using the embedded manifests and builds City_JSON once.
    pub fn new(mut tier1: Tier1Data, input_path: impl Into<PathBuf>, llm: LlmConfig) -> Result<Self, String> {
        let (buildings, props) = embedded_manifests()?;
        // Roles in City_JSON must match what the layout draws (one entry, capped ruins and gates).
        tier1.apply_effective_roles();
        let lay = layout(&tier1, &buildings, &props);
        Self::with_layout(tier1, &lay, input_path, llm)
    }

    /// Like `new`, with a precomputed layout.
    pub fn with_layout(
        tier1: Tier1Data,
        lay: &Layout,
        input_path: impl Into<PathBuf>,
        llm: LlmConfig,
    ) -> Result<Self, String> {
        let city_json = build_city_json(&tier1, lay, llm.llm_available())
            .map_err(|e| format!("cannot serialize City_JSON: {e}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                tier1,
                input_path: input_path.into(),
                city_json,
                llm,
                disasm_cache: RwLock::new(BTreeMap::new()),
                explain_cache: Mutex::new(BTreeMap::new()),
                explain_client: OnceLock::new(),
            }),
        })
    }

    pub fn tier1(&self) -> &Tier1Data {
        &self.inner.tier1
    }

    pub fn input_path(&self) -> &FsPath {
        &self.inner.input_path
    }

    pub fn city_json(&self) -> &Bytes {
        &self.inner.city_json
    }

    pub fn llm_available(&self) -> bool {
        self.inner.llm.llm_available()
    }

    /// True once a reqwest client has been constructed. Stays false while no key is configured.
    pub fn explain_client_built(&self) -> bool {
        self.inner.explain_client.get().is_some()
    }

    pub fn disasm_cache_len(&self) -> usize {
        self.inner.disasm_cache.read().map(|c| c.len()).unwrap_or(0)
    }

    pub fn explain_cache_len(&self) -> usize {
        self.inner.explain_cache.lock().map(|c| c.len()).unwrap_or(0)
    }

    fn function(&self, addr: u64) -> Result<&FunctionRecord, ApiError> {
        self.inner
            .tier1
            .function_index_by_addr(addr)
            .and_then(|i| self.inner.tier1.functions.get(i))
            .ok_or_else(|| {
                ApiError::unknown_function(format!("no function starts at {}", hexaddr::to_hex(addr)))
            })
    }

    /// Tier 2 for the function starting at `addr`: Disasm_Cache first, else read and decode.
    pub async fn disasm(&self, addr: u64) -> Result<Arc<DisasmResult>, ApiError> {
        self.function(addr)?;
        if let Some(hit) = self.inner.disasm_cache.read().ok().and_then(|c| c.get(&addr).cloned()) {
            return Ok(hit);
        }
        let this = self.clone();
        let result = tokio::task::spawn_blocking(move || {
            let func = this.function(addr)?;
            disassemble_function(&this.inner.input_path, &this.inner.tier1, func)
        })
        .await
        .map_err(|e| ApiError::internal(format!("disassembly task failed: {e}")))??;
        let result = Arc::new(result);
        let mut cache = self
            .inner
            .disasm_cache
            .write()
            .map_err(|_| ApiError::internal("disassembly cache is poisoned"))?;
        Ok(cache.entry(addr).or_insert(result).clone())
    }

    fn cached_explanation(&self, addr: u64) -> Option<String> {
        self.inner.explain_cache.lock().ok().and_then(|c| c.get(&addr).cloned())
    }

    fn client(&self) -> Result<Arc<ExplainClient>, ApiError> {
        let built = self.inner.explain_client.get_or_init(|| {
            ExplainClient::new(&self.inner.llm).map(|c| c.map(Arc::new))
        });
        match built {
            Ok(Some(c)) => Ok(c.clone()),
            Ok(None) => Err(unavailable()),
            Err(e) => Err(ApiError::llm_failed(e.clone())),
        }
    }

    /// Tier 3. Returns the text and whether it came from the Explain_Cache.
    pub async fn explain(&self, addr_text: &str) -> Result<(u64, String, bool), ApiError> {
        if !self.llm_available() {
            return Err(unavailable());
        }
        let addr = parse_addr(addr_text).map_err(|e| ApiError::bad_address(e.to_string()))?;
        let func = self.function(addr)?;
        if let Some(text) = self.cached_explanation(addr) {
            return Ok((addr, text, true));
        }
        let disasm = self.disasm(addr).await?;
        let section_name = self
            .inner
            .tier1
            .sections
            .get(func.section_index)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        let prompt = build_prompt(func, section_name, &disasm);
        let client = self.client()?;
        let text = client
            .explain(&prompt)
            .await
            .map_err(|e| ApiError::llm_failed(e.to_string()))?;
        if let Ok(mut cache) = self.inner.explain_cache.lock() {
            cache.insert(addr, text.clone());
        }
        Ok((addr, text, false))
    }
}

fn unavailable() -> ApiError {
    ApiError::llm_unavailable("LLM_API_KEY is not set; explanations are disabled")
}

#[derive(Serialize)]
struct ExplainResponse {
    #[serde(with = "hexaddr")]
    addr: u64,
    text: String,
    cached: bool,
}

fn json_response<T: Serialize>(value: &T) -> Result<Response, ApiError> {
    let body = serde_json::to_vec(value).map_err(|e| ApiError::internal(format!("serialization failed: {e}")))?;
    Ok(([(header::CONTENT_TYPE, "application/json")], body).into_response())
}

async fn city(State(state): State<AppState>) -> Response {
    (
        [(header::CONTENT_TYPE, HeaderValue::from_static("application/json"))],
        state.city_json().clone(),
    )
        .into_response()
}

async fn disasm_route(State(state): State<AppState>, Path(addr): Path<String>) -> Result<Response, ApiError> {
    let addr = parse_addr(&addr).map_err(|e| ApiError::bad_address(e.to_string()))?;
    let result = state.disasm(addr).await?;
    json_response(&*result)
}

async fn explain_route(State(state): State<AppState>, Path(addr): Path<String>) -> Result<Response, ApiError> {
    let (addr, text, cached) = state.explain(&addr).await?;
    json_response(&ExplainResponse { addr, text, cached })
}

async fn api_not_found() -> ApiError {
    ApiError::not_found("unknown API route")
}

async fn fallback(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return api_not_found().await.into_response();
    }
    if method == Method::GET || method == Method::HEAD {
        embed::serve_static(path)
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

/// The full application router, without extra routes.
pub fn build_router(state: AppState) -> Router {
    build_router_with_extra(state, Router::new())
}

/// The application router plus `extra` routes (used by tests to add a panicking route).
/// Everything runs behind a catch-panic layer that answers 500 with an Error_Body.
pub fn build_router_with_extra(state: AppState, extra: Router) -> Router {
    let api = Router::new()
        .route("/api/city", get(city).fallback(api_not_found))
        .route("/api/function/{addr}/disasm", get(disasm_route).fallback(api_not_found))
        .route("/api/function/{addr}/explain", post(explain_route).fallback(api_not_found))
        .with_state(state);
    api.merge(extra)
        .fallback(fallback)
        .layer(CatchPanicLayer::custom(|_panic: Box<dyn std::any::Any + Send + 'static>| {
            ApiError::internal("internal server error").into_response()
        }))
}

/// Serves `build_router(state)` on `listener` until the process ends.
pub async fn serve(listener: TcpListener, state: AppState) -> std::io::Result<()> {
    axum::serve(listener, build_router(state)).await
}

/// Like `serve`, with graceful shutdown when `shutdown` completes.
pub async fn serve_with_shutdown<F>(listener: TcpListener, state: AppState, shutdown: F) -> std::io::Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    axum::serve(listener, build_router(state)).with_graceful_shutdown(shutdown).await
}

