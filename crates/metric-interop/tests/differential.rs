//! 同一批定义与查询在参考引擎与本地编译器上的结果对照，以及评估器与对照结果的一致性。
use std::collections::BTreeSet;
use std::sync::Arc;

use datafusion::arrow::array::{Array, ArrayRef, StringArray, TimestampMicrosecondArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;
use metric_compiler::compile_with_source;
use metric_compiler::contract::{
    Catalog, Column, CompileRequest, MetricViewInput, SEMANTIC_PROFILE, Table,
};
use metric_interop::{AssessRequest, Assessment, Format, Kind, Verdict, assess};
use serde_json::Value;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Rows = Vec<Vec<Option<String>>>;

const CASES: &str = include_str!("../../../validation/interop/cases.json");
const REFERENCE: &str = include_str!("../../../validation/interop/spark-4.3.0.json");

fn arrow_type(tag: &str) -> Outcome<DataType> {
    Ok(match tag {
        "utf8" => DataType::Utf8,
        "int64" => DataType::Int64,
        "date" => DataType::Date32,
        "timestamp" => DataType::Timestamp(TimeUnit::Microsecond, Some("UTC".into())),
        "decimal(12,2)" => DataType::Decimal128(12, 2),
        "decimal(20,10)" => DataType::Decimal128(20, 10),
        "decimal(30,2)" => DataType::Decimal128(30, 2),
        _ => return Err("unexpected column type".into()),
    })
}

fn text<'a>(value: &'a Value, what: &str) -> Outcome<&'a str> {
    value
        .as_str()
        .ok_or_else(|| format!("missing {what}").into())
}

fn list<'a>(value: &'a Value, what: &str) -> Outcome<&'a Vec<Value>> {
    value
        .as_array()
        .ok_or_else(|| format!("missing {what}").into())
}

fn table(document: &Value) -> Outcome<(Table, Arc<MemTable>)> {
    let table = &document["table"];
    let mut columns = Vec::new();
    let mut arrays = Vec::new();
    for (index, column) in list(&table["columns"], "columns")?.iter().enumerate() {
        let name = text(&column["name"], "name")?;
        let tag = text(&column["type"], "type")?;
        let nullable = column["nullable"].as_bool().ok_or("nullable")?;
        let cells = list(&table["rows"], "rows")?
            .iter()
            .map(|row| row[index].as_str())
            .collect::<StringArray>();
        let array: ArrayRef = cast(&cells, &arrow_type(tag)?)?;
        assert!(array.null_count() == 0 || nullable, "{name}");
        columns.push(Column {
            name: name.to_owned(),
            data_type: tag.to_owned(),
            nullable,
        });
        arrays.push((name.to_owned(), array, nullable));
    }
    let batch = RecordBatch::try_from_iter_with_nullable(arrays)?;
    let provider = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let name = text(&table["name"], "table name")?.to_owned();
    Ok((Table { name, columns }, provider))
}

/// 本地一侧的结果。
#[derive(Debug, PartialEq)]
enum Local {
    /// 编译阶段拒绝。
    Rejected,
    /// 执行阶段报错。
    Failed,
    Rows {
        types: Vec<String>,
        rows: Rows,
    },
}

struct Fixture {
    view: String,
    source: Table,
    provider: Arc<MemTable>,
}

impl Fixture {
    async fn local(&self, definition: &str, query: &str) -> Outcome<Local> {
        let request = CompileRequest {
            input_dialect: "postgresql".to_owned(),
            semantic_profile: SEMANTIC_PROFILE.to_owned(),
            metric_view: MetricViewInput {
                name: self.view.clone(),
                definition: definition.to_owned(),
            },
            catalog: Catalog {
                tables: vec![self.source.clone()],
            },
            query: query.to_owned(),
        };
        let provider = Arc::clone(&self.provider);
        let Ok(compiled) = compile_with_source(&request, provider) else {
            return Ok(Local::Rejected);
        };
        let types = compiled
            .output_schema()
            .iter()
            .map(|column| column.data_type.clone())
            .collect::<Vec<_>>();
        let plan = compiled.logical_plan().clone();
        let frame = SessionContext::new().execute_logical_plan(plan).await?;
        let Ok(batches) = frame.collect().await else {
            return Ok(Local::Failed);
        };
        let mut rows = Vec::new();
        for batch in batches {
            for index in 0..batch.num_rows() {
                let mut values = Vec::new();
                for column in batch.columns() {
                    values.push(if column.is_null(index) {
                        None
                    } else if let Some(times) =
                        column.as_any().downcast_ref::<TimestampMicrosecondArray>()
                    {
                        Some(
                            times
                                .value_as_datetime(index)
                                .ok_or("timestamp range")?
                                .format("%Y-%m-%dT%H:%M:%S%.6fZ")
                                .to_string(),
                        )
                    } else {
                        Some(array_value_to_string(column, index)?)
                    });
                }
                rows.push(values);
            }
        }
        rows.sort();
        Ok(Local::Rows { types, rows })
    }

    fn assess(&self, definition: &str, described: bool) -> Outcome<Assessment> {
        let request = AssessRequest {
            format: Format::UnityMetricView,
            document: definition.to_owned(),
            catalog: described.then(|| Catalog {
                tables: vec![self.source.clone()],
            }),
        };
        assess(&request).map_err(|error| error.message.into())
    }
}

/// 参考引擎的类型名在本地的对应标签；没有对应的原样返回，必然不相等。
fn local_tag(reference: &str) -> &str {
    match reference {
        "string" => "utf8",
        "bigint" => "int64",
        other => other,
    }
}

/// Decimal 标签的标度。
fn scale(tag: &str) -> Option<&str> {
    tag.strip_prefix("decimal(")?
        .strip_suffix(')')?
        .split_once(',')
        .map(|(_, scale)| scale)
}

/// 两侧结果的对照类别。
fn category(reference: &Value, local: &Local) -> Outcome<&'static str> {
    let outcome = text(&reference["outcome"], "outcome")?;
    let stage = reference["stage"].as_str();
    Ok(match (outcome, stage, local) {
        ("error", Some("definition"), Local::Rejected) => "both_reject",
        ("error", Some("definition"), _) => "reference_rejects",
        ("error", Some("query"), Local::Failed) => "both_fail",
        ("error", Some("query"), Local::Rows { .. }) => "reference_fails",
        ("rows", None, Local::Rejected) => "local_rejects",
        ("rows", None, Local::Rows { types, rows }) => {
            let columns = list(&reference["columns"], "columns")?;
            let mut expected = Vec::new();
            for row in list(&reference["rows"], "rows")? {
                let cells = list(row, "row")?;
                expected.push(
                    cells
                        .iter()
                        .map(|cell| cell.as_str().map(str::to_owned))
                        .collect::<Vec<_>>(),
                );
            }
            expected.sort();
            let mut exact = columns.len() == types.len();
            let mut family = exact;
            for (column, tag) in columns.iter().zip(types) {
                let reference = local_tag(text(&column["type"], "type")?);
                exact &= reference == tag;
                family &= reference == tag
                    || (scale(reference).is_some() && scale(reference) == scale(tag));
            }
            match (expected == *rows, exact, family) {
                (true, true, _) => "same",
                (true, false, true) => "same_values",
                _ => "differs",
            }
        }
        _ => return Err("unexpected outcome combination".into()),
    })
}

struct Case<'a> {
    id: &'a str,
    definition: &'a str,
    query: &'a str,
    /// 每个会话时区的参考结果与钉住的类别。
    zones: Vec<(&'a str, &'a Value, &'a str)>,
    rules: BTreeSet<&'a str>,
}

fn cases<'a>(document: &'a Value, reference: &'a Value) -> Outcome<Vec<Case<'a>>> {
    let results = list(&reference["results"], "results")?;
    let mut cases = Vec::new();
    let mut used = 0;
    for case in list(&document["cases"], "cases")? {
        let id = text(&case["id"], "id")?;
        let mut zones = Vec::new();
        for zone in list(&case["zones"], "zones")? {
            let zone = text(zone, "zone")?;
            let mut found = results
                .iter()
                .filter(|result| result["id"] == id && result["zone"] == zone);
            let result = found
                .next()
                .ok_or_else(|| format!("{id}@{zone} 没有参考结果"))?;
            assert!(found.next().is_none(), "{id}@{zone} 的参考结果重复");
            used += 1;
            zones.push((zone, result, text(&case["expect"][zone], "expect")?));
        }
        assert!(!zones.is_empty(), "{id}");
        assert_eq!(
            case["expect"].as_object().map(serde_json::Map::len),
            Some(zones.len()),
            "{id}"
        );
        let rules = list(&case["rules"], "rules")?
            .iter()
            .map(|rule| text(rule, "rule"))
            .collect::<Outcome<BTreeSet<_>>>()?;
        cases.push(Case {
            id,
            definition: text(&case["definition"], "definition")?,
            query: text(&case["query"], "query")?,
            zones,
            rules,
        });
    }
    // 参考结果里没有多余的条目。
    assert_eq!(used, results.len());
    Ok(cases)
}

fn fixture(document: &Value) -> Outcome<Fixture> {
    let (source, provider) = table(document)?;
    Ok(Fixture {
        view: text(&document["view"], "view")?.to_owned(),
        source,
        provider,
    })
}

/// H6201：每个用例在每个会话时区下的对照类别等于钉住的类别。
#[tokio::test]
async fn reference_differential() -> Outcome<()> {
    let document: Value = serde_json::from_str(CASES)?;
    let reference: Value = serde_json::from_str(REFERENCE)?;
    assert_eq!(reference["engine"], "Apache Spark");
    assert_eq!(reference["version"], "4.3.0");
    assert_eq!(reference["ansi"], "true");
    let fixture = fixture(&document)?;
    let cases = cases(&document, &reference)?;
    assert_eq!(cases.len(), 87);
    let mut wrong = Vec::new();
    let mut seen = BTreeSet::new();
    for case in &cases {
        let local = fixture.local(case.definition, case.query).await?;
        for (zone, result, expected) in &case.zones {
            let actual = category(result, &local)?;
            seen.insert(actual);
            if actual != *expected {
                wrong.push(format!(
                    "{}@{zone}: 钉住 {expected}，实际 {actual}",
                    case.id
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // 八种类别都有用例，对照函数的每个分支都被走到。
    let all = [
        "both_fail",
        "both_reject",
        "differs",
        "local_rejects",
        "reference_fails",
        "reference_rejects",
        "same",
        "same_values",
    ];
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), all);
    Ok(())
}

/// H6202：评估器对每个用例的条目与判定同两侧执行的结果一致。
#[tokio::test]
async fn assessment_matches_differential() -> Outcome<()> {
    let document: Value = serde_json::from_str(CASES)?;
    let reference: Value = serde_json::from_str(REFERENCE)?;
    let fixture = fixture(&document)?;
    let mut wrong = Vec::new();
    let mut equivalent = 0;
    for case in cases(&document, &reference)? {
        let assessment = fixture.assess(case.definition, true)?;
        let rules = assessment
            .findings
            .iter()
            .map(|finding| finding.rule)
            .collect::<BTreeSet<_>>();
        if rules != case.rules {
            wrong.push(format!(
                "{}: 钉住 {:?}，实际 {rules:?}",
                case.id, case.rules
            ));
        }
        let expected = case
            .zones
            .iter()
            .map(|(_, _, category)| *category)
            .collect::<BTreeSet<_>>();
        let any = |names: &[&str]| names.iter().any(|name| expected.contains(name));
        let divergent = assessment
            .findings
            .iter()
            .any(|finding| finding.kind == Kind::Divergent);
        let verdict = assessment.verdict;
        assert_eq!(
            assessment.version.as_deref(),
            case.definition
                .lines()
                .next()
                .and_then(|line| line.strip_prefix("version: ")),
            "{}",
            case.id
        );
        assert_eq!(assessment.basis, "differential:apache-spark-4.3.0");
        assert_eq!(assessment.draft.is_some(), verdict == Verdict::Equivalent);
        if let Some(draft) = &assessment.draft {
            equivalent += 1;
            // 判为等价的定义，两侧在每个时区的结果都不能不同；草稿算出的结果与原定义一样。
            assert!(
                expected
                    .iter()
                    .all(|name| matches!(*name, "same" | "same_values" | "both_fail")),
                "{}: {expected:?}",
                case.id
            );
            let local = fixture.local(draft, case.query).await?;
            for (zone, result, category_) in &case.zones {
                assert_eq!(category(result, &local)?, *category_, "{}@{zone}", case.id);
            }
        }
        if any(&["differs", "reference_fails"]) {
            assert!(divergent, "{}", case.id);
        }
        if any(&["local_rejects"]) {
            assert_eq!(verdict, Verdict::Rejected, "{}", case.id);
        }
        if any(&["reference_rejects"]) {
            assert_eq!(verdict, Verdict::Unverified, "{}", case.id);
        }
        if any(&["both_reject"]) {
            assert_ne!(verdict, Verdict::Equivalent, "{}", case.id);
        }

        // 不提供 catalog：没有本地校验，任何定义都得不到等价。
        let blind = fixture.assess(case.definition, false)?;
        assert_ne!(blind.verdict, Verdict::Equivalent, "{}", case.id);
        assert_eq!(blind.draft, None, "{}", case.id);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // 等价不是空集：否则上面的草稿对照什么都没有检查。
    assert!(equivalent >= 40, "{equivalent}");
    Ok(())
}
