//! Compiler facade used by applications that do not need adapter details.

use std::path::Path;

pub use rustydream_compiler_opendream::{Config as OpenDreamConfig, Error};
pub use rustydream_ir as ir;

pub trait Compiler {
    type Error;
    fn compile(&self, project: &Path) -> Result<ir::Program, Self::Error>;
}

#[derive(Clone, Debug)]
pub struct OpenDreamCompiler {
    config: OpenDreamConfig,
}

impl OpenDreamCompiler {
    pub fn new(config: OpenDreamConfig) -> Self {
        Self { config }
    }
    pub fn config(&self) -> &OpenDreamConfig {
        &self.config
    }
}

impl Compiler for OpenDreamCompiler {
    type Error = Error;
    fn compile(&self, project: &Path) -> Result<ir::Program, Self::Error> {
        rustydream_compiler_opendream::compile(&self.config, project)
    }
}
