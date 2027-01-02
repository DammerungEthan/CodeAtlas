//! Plain data types shared across modules.

mod function_info;
mod relationship;

pub use function_info::{FunctionInfo, FunctionKind, ParameterUse, ReturnInfo, ReturnKind};
pub use relationship::{
    CallSite, CallTarget, Confidence, Flow, FlowKind, Passed, Reason, Returned, ReturnedFrom, Why,
};
