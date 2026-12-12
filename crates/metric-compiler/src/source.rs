//! 生产编译使用的schema-only源表：只提供schema，任何扫描都会失败。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use datafusion::arrow::datatypes::SchemaRef;
use datafusion::catalog::{Session, TableProvider};
use datafusion::common::{DataFusionError, Result as DataFusionResult};
use datafusion::logical_expr::{Expr, TableType};
use datafusion::physical_plan::ExecutionPlan;

/// 记录被请求扫描的次数，用于证明编译路径不读取数据。
#[derive(Debug)]
pub struct SchemaOnlySource {
    schema: SchemaRef,
    scans: Arc<AtomicUsize>,
}

impl SchemaOnlySource {
    pub fn new(schema: SchemaRef) -> Self {
        Self {
            schema,
            scans: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn scan_count(&self) -> usize {
        self.scans.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl TableProvider for SchemaOnlySource {
    fn schema(&self) -> SchemaRef {
        Arc::clone(&self.schema)
    }

    fn table_type(&self) -> TableType {
        TableType::Base
    }

    async fn scan(
        &self,
        _state: &dyn Session,
        _projection: Option<&Vec<usize>>,
        _filters: &[Expr],
        _limit: Option<usize>,
    ) -> DataFusionResult<Arc<dyn ExecutionPlan>> {
        self.scans.fetch_add(1, Ordering::SeqCst);
        Err(DataFusionError::External(
            "schema-only source must not be scanned".into(),
        ))
    }
}
