//! SecAsk's data and detection, independent of the model: the embedded cybersecurity tool
//! catalogue, the builder for its offline documentation index (secask.sqlite), and the
//! detection of the distribution and installed tools. Nothing here executes commands.

pub mod catalogue;
pub mod db;
pub mod detect;

pub use catalogue::{catalogue, Arg, Catalogue, ErrorFix, Example, Tool, Workflow};
pub use detect::Environment;
