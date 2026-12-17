//! 真实外部目录的只读适配器（060 起；061 加入 Unity Catalog）。只实现 `metric_catalog::provider::CatalogProvider`，
//! 不接触本地存储，不向远端写入。

pub mod config;
pub mod gravitino;
pub mod transport;
pub mod unity;
