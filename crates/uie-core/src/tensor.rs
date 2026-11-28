//! Typed immutable byte buffers and shape arithmetic.

#![deny(missing_docs)]

use std::sync::Arc;

use crate::error::{Error, Result};

/// Scalar representations supported by tensor storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataType {
    /// 32-bit IEEE floating-point value (4 bytes).
    F32,
    /// 64-bit IEEE floating-point value (8 bytes).
    F64,
    /// Signed 32-bit integer (4 bytes).
    I32,
    /// Unsigned byte; also used by the UTF-8 text helper.
    U8,
}

impl DataType {
    /// Width of one scalar in bytes.
    pub fn size_bytes(self) -> usize {
        match self {
            DataType::F32 | DataType::I32 => 4,
            DataType::F64 => 8,
            DataType::U8 => 1,
        }
    }
}

/// Ordered dimensions with no strides or dynamic-dimension markers.
///
/// Construction is unchecked. Use positive dimensions with a product and byte
/// size that fit in `usize`; arbitrary untrusted dimensions are not validated here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    dims: Vec<usize>,
}

impl Shape {
    /// Own dimensions without validation; an empty list has rank zero.
    pub fn new(dims: impl Into<Vec<usize>>) -> Self {
        Self { dims: dims.into() }
    }

    /// Borrow dimensions in stored order.
    pub fn dims(&self) -> &[usize] {
        &self.dims
    }

    /// Number of dimensions.
    pub fn rank(&self) -> usize {
        self.dims.len()
    }

    /// Multiply dimensions (empty product is 1).
    ///
    /// # Panics
    ///
    /// Overflow panics with overflow checks enabled and may wrap otherwise. This
    /// method is not a checked allocation-size calculation.
    pub fn num_elements(&self) -> usize {
        self.dims.iter().product()
    }

    /// Whether the dimension list is nonempty and every dimension is positive.
    ///
    /// This does not check multiplication overflow, strides, or available memory.
    pub fn is_contiguous_valid(&self) -> bool {
        !self.dims.is_empty() && self.dims.iter().all(|&d| d > 0)
    }
}

/// Immutable contiguous byte storage with dtype and shape metadata.
///
/// Cloning shares storage through `Arc`; typed constructors copy their inputs.
/// There are no strides, device-memory views, or mutable byte accessors.
#[derive(Debug, Clone)]
pub struct Tensor {
    dtype: DataType,
    shape: Shape,
    data: Arc<Vec<u8>>,
}

impl Tensor {
    /// Allocate a **zero-filled** tensor (not uninitialized storage).
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidShape`] for empty/zero dimensions.
    ///
    /// # Panics
    ///
    /// Dimension-product overflow or excessive allocation may panic. Callers must
    /// bound shapes; byte-size saturation is not checked overflow validation.
    pub fn empty(dtype: DataType, shape: Shape) -> Result<Self> {
        if !shape.is_contiguous_valid() {
            return Err(Error::InvalidShape(format!("{:?}", shape.dims())));
        }
        let nbytes = shape.num_elements().saturating_mul(dtype.size_bytes());
        Ok(Self {
            dtype,
            shape,
            data: Arc::new(vec![0u8; nbytes]),
        })
    }

    /// Own raw bytes if their length matches shape product × scalar width.
    ///
    /// No byte-order conversion or positive-dimension validation is performed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidShape`] on byte-length mismatch.
    ///
    /// # Panics
    ///
    /// Dimension-product overflow may panic. Callers must bound dimensions first.
    ///
    /// ```
    /// use uie_core::{DataType, Error, Shape, Tensor};
    /// let invalid = Tensor::from_bytes(DataType::U8, Shape::new([2]), vec![1]);
    /// assert!(matches!(invalid, Err(Error::InvalidShape(_))));
    /// let valid = Tensor::from_bytes(DataType::U8, Shape::new([2]), vec![1, 2])?;
    /// assert_eq!(valid.as_bytes(), &[1, 2]);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn from_bytes(dtype: DataType, shape: Shape, data: Vec<u8>) -> Result<Self> {
        let expected = shape.num_elements().saturating_mul(dtype.size_bytes());
        if data.len() != expected {
            return Err(Error::InvalidShape(format!(
                "data len {} != expected {} for shape {:?}",
                data.len(),
                expected,
                shape.dims()
            )));
        }
        Ok(Self {
            dtype,
            shape,
            data: Arc::new(data),
        })
    }

    /// Scalar interpretation of the stored bytes.
    pub fn dtype(&self) -> DataType {
        self.dtype
    }

    /// Borrow the stored dimensions.
    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Length of the backing buffer in bytes.
    pub fn nbytes(&self) -> usize {
        self.data.len()
    }

    /// Borrow immutable storage without decoding or copying.
    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// Borrow byte storage and clone shape metadata into a view.
    pub fn view(&self) -> TensorView<'_> {
        TensorView {
            dtype: self.dtype,
            shape: self.shape.clone(),
            data: &self.data,
        }
    }

    /// Copy integers into little-endian byte storage in slice order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidShape`] if element count differs from the shape.
    ///
    /// # Panics
    ///
    /// Shape arithmetic or allocation may panic; bound dimensions before calling.
    pub fn from_i32_slice(shape: Shape, values: &[i32]) -> Result<Self> {
        if shape.num_elements() != values.len() {
            return Err(Error::InvalidShape(format!(
                "shape {:?} has {} elements, got {}",
                shape.dims(),
                shape.num_elements(),
                values.len()
            )));
        }
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::from_bytes(DataType::I32, shape, bytes)
    }

    /// Borrow storage as **native-endian** integers without copying.
    ///
    /// Constructors write little-endian bytes; this view is appropriate only on
    /// little-endian targets. Decode `as_bytes()` explicitly on other targets.
    ///
    /// # Errors
    ///
    /// Returns dtype or byte-length errors.
    ///
    /// # Panics
    ///
    /// The byte buffer must be aligned for `i32`; `Vec<u8>` does not guarantee this
    /// by its type. `bytemuck::cast_slice` panics on misalignment. Use byte decoding
    /// when an alignment-independent result is required.
    pub fn as_i32_slice(&self) -> Result<&[i32]> {
        if self.dtype() != DataType::I32 {
            return Err(Error::DtypeMismatch {
                expected: DataType::I32,
                got: self.dtype(),
            });
        }
        let data = self.as_bytes();
        if !data.len().is_multiple_of(4) {
            return Err(Error::InvalidShape("i32 buffer length not aligned".into()));
        }
        Ok(bytemuck::cast_slice(data))
    }

    /// Copy floats into little-endian bytes in slice order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidShape`] on element-count mismatch.
    ///
    /// # Panics
    ///
    /// Shape arithmetic or allocation may panic; bound dimensions before calling.
    pub fn from_f32_slice(shape: Shape, values: &[f32]) -> Result<Self> {
        if shape.num_elements() != values.len() {
            return Err(Error::InvalidShape(format!(
                "shape {:?} has {} elements, got {}",
                shape.dims(),
                shape.num_elements(),
                values.len()
            )));
        }
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::from_bytes(DataType::F32, shape, bytes)
    }

    /// Alias for [`Self::empty`], including its errors and allocation limits.
    pub fn zeros(dtype: DataType, shape: Shape) -> Result<Self> {
        Self::empty(dtype, shape)
    }

    /// Allocate fresh zeros with the template's dtype and shape.
    ///
    /// Propagates [`Self::empty`] errors and allocation limits; storage is not shared.
    pub fn like_zeros(template: &Self) -> Result<Self> {
        Self::empty(template.dtype(), template.shape().clone())
    }

    /// Encode UTF-8 into a one-dimensional U8 tensor.
    ///
    /// Empty text uses a single zero byte with shape `[1]`; see [`Self::as_text`]
    /// for the sentinel ambiguity. Nonempty text uses its byte length.
    /// Allocation may panic.
    pub fn text_tensor(text: &str) -> Result<Self> {
        let bytes = text.as_bytes();
        Self::from_bytes(DataType::U8, Shape::new([bytes.len().max(1)]), {
            let mut out = bytes.to_vec();
            if out.is_empty() {
                out.push(0);
            }
            out
        })
    }

    /// Decode U8 storage as UTF-8, mapping a lone zero byte to an empty string.
    ///
    /// This sentinel makes `""` and `"\0"` indistinguishable through the text
    /// helpers. Other zero bytes are retained; no general trailing-zero trim occurs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DtypeMismatch`] for non-U8 storage, or
    /// [`Error::InvalidShape`] for invalid UTF-8. No shape/rank check is performed.
    pub fn as_text(&self) -> Result<String> {
        if self.dtype() != DataType::U8 {
            return Err(Error::DtypeMismatch {
                expected: DataType::U8,
                got: self.dtype(),
            });
        }
        let bytes = self.as_bytes();
        let trimmed = if bytes == [0] { &[][..] } else { bytes };
        String::from_utf8(trimmed.to_vec()).map_err(|e| Error::InvalidShape(e.to_string()))
    }

    /// Borrow storage as **native-endian** floats without copying.
    ///
    /// See [`Self::as_i32_slice`] for little-endian portability and alignment limits.
    ///
    /// # Errors
    ///
    /// Returns dtype or byte-length errors.
    ///
    /// # Panics
    ///
    /// Panics on misalignment for `f32`; `Vec<u8>` does not guarantee this alignment.
    pub fn as_f32_slice(&self) -> Result<&[f32]> {
        if self.dtype != DataType::F32 {
            return Err(Error::DtypeMismatch {
                expected: DataType::F32,
                got: self.dtype,
            });
        }
        let data = self.as_bytes();
        if !data.len().is_multiple_of(4) {
            return Err(Error::InvalidShape("f32 buffer length not aligned".into()));
        }
        Ok(bytemuck::cast_slice(data))
    }
}

/// Borrowed immutable bytes plus owned shape metadata.
///
/// Public fields are descriptive and can be constructed independently; they are
/// not validated against one another.
#[derive(Debug, Clone)]
pub struct TensorView<'a> {
    /// Declared scalar type.
    pub dtype: DataType,
    /// Owned dimensions; cloning a view clones this metadata.
    pub shape: Shape,
    /// Bytes borrowed from the source tensor for the view lifetime.
    pub data: &'a [u8],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_num_elements() {
        let s = Shape::new([2, 3, 4]);
        assert_eq!(s.num_elements(), 24);
    }

    #[test]
    fn u8_tensor_round_trip() {
        let shape = Shape::new([4]);
        let t = Tensor::from_bytes(DataType::U8, shape, vec![1, 2, 3, 4]).unwrap();
        assert_eq!(t.as_bytes(), &[1, 2, 3, 4]);
    }
}
