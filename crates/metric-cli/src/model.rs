use std::path::PathBuf;

use clap::{Args, Subcommand};
use metric_client::{CatalogRequest, ExternalRequest, Write};

use crate::input::{InputError, read};

#[derive(Subcommand)]
pub enum Commands {
    #[command(about = "维护物理表目录", subcommand)]
    Catalog(Catalog),
    #[command(about = "维护、发布和查询语义模型", subcommand)]
    Model(Model),
    #[command(about = "读取有权访问的目录审计记录", subcommand)]
    Audit(Audit),
    #[command(about = "执行受限的模型目录 DDL")]
    Ddl {
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        key: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Catalog {
    #[command(about = "注册或刷新受信 Doris 表的元数据")]
    Register(WriteArgs),
    #[command(about = "列出固定某个表版本的模型和发布，可对照另一版本查看差异与影响")]
    Dependents {
        #[arg(help = "表 UUID、短名或三段全名")]
        target: String,
        #[arg(long, help = "被依赖的表版本，默认最新登记版本")]
        version: Option<i64>,
        #[arg(long, help = "对照的表版本，给出时返回差异与判定")]
        compare: Option<i64>,
        #[arg(long, help = "只看一个模型")]
        model: Option<String>,
    },
    #[command(about = "启动、查看或取消外部目录实例的同步", subcommand)]
    Sync(Sync),
    #[command(about = "读取外部目录实例已同步且可见的表描述，用 --after 继续翻页")]
    External {
        #[arg(help = "部署配置中登记的实例名")]
        instance: String,
        #[arg(long, help = "上一页返回的 next")]
        after: Option<i64>,
        #[arg(long, help = "每页对象数，1 到 100")]
        limit: Option<i64>,
        #[arg(long, help = "首页返回的 snapshot；同步提交了新结果时拒绝继续翻页")]
        snapshot: Option<i64>,
    },
}

#[derive(Subcommand)]
pub enum Sync {
    #[command(about = "启动一次同步并返回作业号，不等待完成；同一 --key 重放得到同一作业")]
    Start {
        instance: String,
        #[arg(long)]
        key: String,
    },
    #[command(about = "查看实例的同步状态；给出 --run 时查看自己发起的一次作业")]
    Status {
        instance: String,
        #[arg(long, help = "作业号")]
        run: Option<String>,
    },
    #[command(about = "取消自己发起的运行中作业；已结束的作业返回原结果")]
    Cancel { instance: String, run: String },
    #[command(about = "列出实例的同步审计事件，需审计权限")]
    Events {
        instance: String,
        #[arg(long, help = "只看序号大于该值的事件")]
        after: Option<i64>,
        #[arg(long, help = "每页事件数，1 到 100")]
        limit: Option<i64>,
    },
}

#[derive(Subcommand)]
pub enum Audit {
    #[command(about = "列出审计事件和可见的运行状态")]
    List,
}

#[derive(Subcommand)]
pub enum Model {
    #[command(about = "按查询 ID 查看受管任务状态")]
    Status { id: String },
    #[command(about = "按查询 ID 申请取消受管任务")]
    Cancel { id: String },
    #[command(about = "登记遗留任务的人工核查结果，需恢复权限")]
    Recover {
        id: String,
        #[arg(long)]
        request: PathBuf,
    },
    #[command(about = "永久撤销指定发布，需撤销权限")]
    Revoke {
        name: String,
        #[arg(long)]
        request: PathBuf,
    },
    #[command(about = "创建模型并保存首个定义版本")]
    Create(WriteArgs),
    #[command(about = "追加定义版本，保留当前发布")]
    Save(Revision),
    #[command(about = "查看指定定义版本的快照")]
    Show { name: String, revision: i64 },
    #[command(about = "查看指定版本的模型依赖")]
    Lineage { name: String, revision: i64 },
    #[command(about = "对照最新保存版本检查草稿，不写入目录")]
    Check {
        name: String,
        #[arg(long)]
        request: PathBuf,
    },
    #[command(about = "预检并发布指定定义版本，需发布权限")]
    Publish(Revision),
    #[command(about = "基于历史发布创建新的回滚发布")]
    Rollback(Revision),
    #[command(about = "列出模型的发布历史")]
    History { name: String },
    #[command(about = "按发布版本执行登记查询，建议预先指定 UUID v4 以便追踪")]
    Query {
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        id: Option<String>,
    },
    #[command(about = "列出可见模型，用 --after 继续翻页")]
    List {
        #[arg(long)]
        after: Option<String>,
    },
}

#[derive(Args)]
pub struct Revision {
    name: String,
    #[command(flatten)]
    input: WriteArgs,
}

#[derive(Args)]
pub struct WriteArgs {
    #[arg(long)]
    request: PathBuf,
    #[arg(long)]
    key: String,
}

impl WriteArgs {
    fn load(self) -> Result<Write, InputError> {
        Ok(Write {
            request: read(&self.request)?,
            key: self.key,
        })
    }
}

impl Commands {
    pub fn load(self) -> Result<CatalogRequest, InputError> {
        use CatalogRequest as Request;
        let model = match self {
            Self::Catalog(Catalog::Register(input)) => return Ok(Request::Register(input.load()?)),
            Self::Catalog(Catalog::Dependents {
                target,
                version,
                compare,
                model,
            }) => {
                return Ok(Request::Dependents {
                    target,
                    version,
                    compare,
                    model,
                });
            }
            Self::Catalog(Catalog::External {
                instance,
                after,
                limit,
                snapshot,
            }) => {
                return Ok(Request::External {
                    instance,
                    request: ExternalRequest::Objects {
                        after,
                        limit,
                        snapshot,
                    },
                });
            }
            Self::Catalog(Catalog::Sync(sync)) => {
                let (instance, request) = match sync {
                    Sync::Start { instance, key } => (instance, ExternalRequest::Start { key }),
                    Sync::Status {
                        instance,
                        run: Some(run),
                    } => (instance, ExternalRequest::Run { run }),
                    Sync::Status {
                        instance,
                        run: None,
                    } => (instance, ExternalRequest::Status),
                    Sync::Cancel { instance, run } => (instance, ExternalRequest::Cancel { run }),
                    Sync::Events {
                        instance,
                        after,
                        limit,
                    } => (instance, ExternalRequest::Events { after, limit }),
                };
                return Ok(Request::External { instance, request });
            }
            Self::Audit(Audit::List) => return Ok(Request::AuditList),
            Self::Ddl { request, key } => {
                return Ok(Request::Ddl {
                    request: read(&request)?,
                    key,
                });
            }
            Self::Model(model) => model,
        };
        Ok(match model {
            Model::Status { id } => Request::Status { id },
            Model::Cancel { id } => Request::Cancel { id },
            Model::Recover { id, request } => Request::Recover {
                id,
                request: read(&request)?,
            },
            Model::Revoke { name, request } => Request::Revoke {
                name,
                request: read(&request)?,
            },
            Model::Create(input) => Request::Create(input.load()?),
            Model::Save(Revision { name, input }) => Request::Save {
                name,
                input: input.load()?,
            },
            Model::Show { name, revision } => Request::Show { name, revision },
            Model::Lineage { name, revision } => Request::Lineage { name, revision },
            Model::Check { name, request } => Request::Check {
                name,
                request: read(&request)?,
            },
            Model::Publish(Revision { name, input }) => Request::Publish {
                name,
                input: input.load()?,
            },
            Model::Rollback(Revision { name, input }) => Request::Rollback {
                name,
                input: input.load()?,
            },
            Model::History { name } => Request::History { name },
            Model::Query { request, id } => Request::Query {
                request: read(&request)?,
                id,
            },
            Model::List { after } => Request::List { after },
        })
    }
}
