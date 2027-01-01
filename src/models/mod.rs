//! Plain data types shared across modules.

mod function_info;
mod relationship;

pub use function_info::{FunctionInfo, FunctionKind};
pub use relationship::{CallSite, CallTarget, Confidence};
