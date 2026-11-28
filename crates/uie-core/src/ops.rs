//! Experimental operation descriptors; loaded executors are the main model path.

#![deny(missing_docs)]

use crate::tensor::{DataType, Shape};

/// Serializable operation kinds for graph execution and future model import.
#[derive(Debug, Clone, PartialEq)]
pub enum OpKind {
    /// Do nothing. This is the only operation accepted by the runtime scaffold.
    Noop,
    /// Fill one direct-backend output tensor; the CPU supports U8 and F32.
    Fill {
        /// Fill scalar; U8 conversion clamps to [0, 255].
        value: f64,
    },
    /// Element-wise map: `out[i] = f32(in[i])` for demo workloads.
    MapUnary {
        /// Diagnostic kernel/extension name, not resolved by the reference CPU.
        name: String,
    },
    /// Named extension operation; the reference CPU rejects it.
    Custom {
        /// Diagnostic kernel/extension name, not resolved by the reference CPU.
        name: String,
    },
}

/// Scaffold operation descriptor. Shape lists are metadata, not automatic bindings.
#[derive(Debug, Clone)]
pub struct Op {
    /// Requested operation behavior.
    pub kind: OpKind,
    /// Caller-chosen diagnostic name.
    pub name: String,
    /// Advertised input dimensions; not centrally validated against actual tensors.
    pub input_shapes: Vec<Shape>,
    /// Advertised output dimensions.
    pub output_shapes: Vec<Shape>,
    /// Advertised output scalar types.
    pub output_dtypes: Vec<DataType>,
}

impl Op {
    /// Construct a named Noop with empty input/output metadata.
    pub fn noop(name: impl Into<String>) -> Self {
        Self {
            kind: OpKind::Noop,
            name: name.into(),
            input_shapes: vec![],
            output_shapes: vec![],
            output_dtypes: vec![],
        }
    }
}
