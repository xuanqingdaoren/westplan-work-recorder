//! Domain logic for 西部计划工作记录器 (data storage, imports/exports, reports).
//!
//! Keeping this crate free of GUI dependencies makes the tricky bits — date
//! periods, old-JSON compatibility, Excel roundtrips and OOXML generation —
//! straightforward to test independently of the desktop window.

pub mod dates;
pub mod deepseek;
pub mod docx;
pub mod excel;
pub mod model;

pub use dates::*;
pub use deepseek::*;
pub use docx::*;
pub use excel::*;
pub use model::*;
