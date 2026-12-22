//! langsframew: what a language and its implementations can prove, version
//! by version. The collector reads report histories from git and writes the
//! dataset the site reads (DATA.md); the producers write those reports and
//! commit them; the gates check a pull request against its base.

pub mod collect;
pub mod gate;
pub mod publish;
pub mod report;
pub mod synthetic;

pub type Result<T> = std::result::Result<T, String>;
