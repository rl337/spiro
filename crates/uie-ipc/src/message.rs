//! Version-1 message fields and tensor wire representation.

#![deny(missing_docs)]

use serde::{Deserialize, Serialize};
use uie_core::tensor::{DataType, Shape, Tensor};

/// Current JSON message schema version. This is not a stability or authentication guarantee.
pub const PROTOCOL_VERSION: u32 = 1;

/// Tagged wire envelope, encoded as UTF-8 JSON inside a length-prefixed frame.
///
/// The `type` discriminator uses snake_case variant names. Protocol v1 has
/// blocking request/reply semantics, no authentication, no cancellation, and no
/// structured error code. Unknown JSON fields are currently accepted by serde.
/// `hello` is recommended but the server does not enforce a handshake state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    /// Client version probe; does not allocate a model or open a logical session.
    Hello {
        /// Schema version; currently 1.
        protocol_version: u32,
    },
    /// Successful version response.
    HelloAck {
        /// Schema version; currently 1.
        protocol_version: u32,
        /// Informational engine label, currently `uie-ipc`.
        engine: String,
    },
    /// Positional inference request; model path is resolved on the server filesystem.
    Infer {
        /// Caller-selected correlation id, echoed on successful inference.
        request_id: String,
        /// Local server model path; use trusted, operator-controlled paths.
        model_path: String,
        /// Inputs in executor order; names label slots but do not reorder tensors.
        inputs: Vec<TensorPayload>,
    },
    /// Successful output envelope, with an optional compact success trace.
    InferResult {
        /// Caller-selected correlation id, echoed on successful inference.
        request_id: String,
        /// Outputs in executor-declared order.
        outputs: Vec<TensorPayload>,
        #[serde(skip_serializing_if = "Option::is_none")]
        /// Optional success timing summary. Current engine emits it; no full phases.
        trace: Option<uie_telemetry::TraceSummary>,
    },
    /// Server-side failure text; no request id or machine-readable code in v1.
    Error {
        /// Human-readable error detail; do not parse it as a stable error code.
        message: String,
    },
}

/// Inference fields without the outer `type` discriminator.
///
/// Use conversion into [`IpcMessage`] before framing a request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferRequest {
    /// Caller correlation id; not guaranteed unique by the server.
    pub request_id: String,
    /// Path on the server filesystem, not the client filesystem.
    pub model_path: String,
    /// Positional input tensors in executor order.
    pub inputs: Vec<TensorPayload>,
}

/// Response fields without a `type` discriminator.
///
/// This struct is not by itself a wire envelope; the engine returns
/// [`IpcMessage::InferResult`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferResponse {
    /// Caller correlation id; not guaranteed unique by the server.
    pub request_id: String,
    /// Positional output tensors.
    pub outputs: Vec<TensorPayload>,
    /// Compact trace when supplied; absence is not a zero-duration run.
    pub trace: Option<uie_telemetry::TraceSummary>,
}

/// Contiguous tensor bytes carried as a JSON array of byte integers.
///
/// Not a JSON array of scalar values and not base64. Numeric helpers in UIE use
/// little-endian bytes. Positive, bounded dimensions and consistent layouts are
/// required of clients; conversion currently checks only dtype and byte count.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TensorPayload {
    /// Slot label; the engine does not reorder inputs by this name.
    pub name: String,
    /// Exactly `f32`, `f64`, `i32`, or `u8` (case-sensitive).
    pub dtype: String,
    /// Dimensions in contiguous element order; clients must bound their product.
    pub shape: Vec<usize>,
    /// Raw bytes; length must equal shape product × scalar width.
    pub data: Vec<u8>,
}

impl From<InferRequest> for IpcMessage {
    fn from(r: InferRequest) -> Self {
        IpcMessage::Infer {
            request_id: r.request_id,
            model_path: r.model_path,
            inputs: r.inputs,
        }
    }
}

impl TryFrom<IpcMessage> for InferRequest {
    type Error = uie_core::Error;

    fn try_from(msg: IpcMessage) -> uie_core::Result<Self> {
        match msg {
            IpcMessage::Infer {
                request_id,
                model_path,
                inputs,
            } => Ok(Self {
                request_id,
                model_path,
                inputs,
            }),
            other => Err(uie_core::Error::Runtime(format!(
                "not an infer request: {other:?}"
            ))),
        }
    }
}

impl TensorPayload {
    /// Copy a tensor buffer and shape into a named wire payload.
    ///
    /// The current conversion is infallible apart from allocation, but retains a
    /// `Result` signature. No endian conversion or semantic validation occurs.
    pub fn from_tensor(name: impl Into<String>, tensor: &Tensor) -> uie_core::Result<Self> {
        Ok(Self {
            name: name.into(),
            dtype: dtype_name(tensor.dtype()),
            shape: tensor.shape().dims().to_vec(),
            data: tensor.as_bytes().to_vec(),
        })
    }

    /// Copy payload bytes into an owned tensor.
    ///
    /// # Errors
    ///
    /// Returns a core shape error for unknown dtype or inconsistent byte count.
    /// It does not validate the executor's expected shape, enforce positive
    /// dimensions, or bound shape arithmetic; untrusted inputs need additional checks.
    pub fn to_tensor(&self) -> uie_core::Result<Tensor> {
        let dtype = parse_dtype(&self.dtype)?;
        Tensor::from_bytes(dtype, Shape::new(self.shape.clone()), self.data.clone())
    }
}

fn dtype_name(d: DataType) -> String {
    match d {
        DataType::F32 => "f32",
        DataType::F64 => "f64",
        DataType::I32 => "i32",
        DataType::U8 => "u8",
    }
    .into()
}

fn parse_dtype(s: &str) -> uie_core::Result<DataType> {
    match s {
        "f32" => Ok(DataType::F32),
        "f64" => Ok(DataType::F64),
        "i32" => Ok(DataType::I32),
        "u8" => Ok(DataType::U8),
        other => Err(uie_core::Error::InvalidShape(format!(
            "unknown dtype `{other}`"
        ))),
    }
}
