//! Reference CPU backend: host allocation, Noop, and U8/F32 Fill.

use crate::backend::{Backend, BackendId, Device};
use crate::error::{Error, Result};
use crate::model::Graph;
use crate::ops::{Op, OpKind};
use crate::runtime::ExecutionPlan;
use crate::tensor::{DataType, Shape, Tensor};

/// Reference CPU backend — always available, implements basic tensor alloc and ops.
///
/// # Direct kernels versus the runtime graph scaffold
///
/// `execute` supports U8/F32 Fill. The runtime's separate `run_op` scaffold
/// does not yet forward that operation to the backend:
///
/// ```
/// use uie_core::{Backend, CpuBackend, DataType, Error, InferenceRuntime, Op, OpKind, Shape};
/// let cpu = CpuBackend::new();
/// let mut outputs = vec![cpu.allocate(DataType::U8, Shape::new([3]))?];
/// let mut operation = Op::noop("fill-example");
/// operation.kind = OpKind::Fill { value: 17.0 };
/// cpu.execute(&operation, &[], &mut outputs)?;
/// assert_eq!(outputs[0].as_bytes(), &[17, 17, 17]);
///
/// let runtime = InferenceRuntime::new(Box::new(cpu));
/// let mut session = runtime.create_session();
/// assert!(matches!(runtime.run_op(&operation, &mut session), Err(Error::UnsupportedOp(_))));
/// # Ok::<(), Error>(())
/// ```
#[derive(Debug)]
pub struct CpuBackend {
    id: BackendId,
}

impl CpuBackend {
    /// Construct the reference CPU backend (`id = "cpu"`) without model loading.
    pub fn new() -> Self {
        Self {
            id: BackendId::new("cpu"),
        }
    }
}

impl Default for CpuBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for CpuBackend {
    fn id(&self) -> BackendId {
        self.id.clone()
    }

    fn device(&self) -> Device {
        Device::cpu()
    }

    fn allocate(&self, dtype: DataType, shape: Shape) -> Result<Tensor> {
        Tensor::empty(dtype, shape)
    }

    fn execute(&self, op: &Op, inputs: &[Tensor], outputs: &mut [Tensor]) -> Result<()> {
        match &op.kind {
            OpKind::Noop => Ok(()),
            OpKind::Fill { value } => {
                if outputs.len() != 1 {
                    return Err(Error::InvalidShape("fill expects one output".into()));
                }
                fill_tensor(&mut outputs[0], *value)?;
                Ok(())
            }
            OpKind::MapUnary { name } => {
                let _ = (name, inputs);
                Err(Error::UnsupportedOp(
                    "MapUnary not implemented on CPU yet".into(),
                ))
            }
            OpKind::Custom { name } => Err(Error::UnsupportedOp(format!(
                "custom op `{name}` not registered on CPU"
            ))),
        }
    }
}

fn fill_tensor(tensor: &mut Tensor, value: f64) -> Result<()> {
    match tensor.dtype() {
        DataType::U8 => {
            let v = value.clamp(0.0, 255.0) as u8;
            let data = tensor.as_bytes();
            let mut owned = data.to_vec();
            owned.fill(v);
            *tensor = Tensor::from_bytes(DataType::U8, tensor.shape().clone(), owned)?;
            Ok(())
        }
        DataType::F32 => {
            let v = value as f32;
            let n = tensor.shape().num_elements();
            let bytes: Vec<u8> = (0..n).flat_map(|_| v.to_le_bytes()).collect();
            *tensor = Tensor::from_bytes(DataType::F32, tensor.shape().clone(), bytes)?;
            Ok(())
        }
        other => Err(Error::UnsupportedOp(format!("fill for {:?}", other))),
    }
}

/// Clone graph operations into a scaffold plan. Input/output names are not copied.
pub fn demo_plan_from_graph(graph: &Graph) -> ExecutionPlan {
    graph.to_plan()
}
