//! 手写样本与 Gravitino 2.0.0 真实导出样本的判定和条目。
use std::path::Path;

use metric_compiler::contract::Catalog;
use metric_compiler::{ErrorCode, Stage};
use metric_interop::{
    AssessRequest, Assessment, Format, MAX_DOCUMENT_BYTES, RULES, Verdict, assess,
};
use serde_json::Value;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

const SAMPLES: &str = include_str!("fixtures/samples.json");

fn fixture(name: &str) -> Outcome<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    Ok(std::fs::read_to_string(path)?)
}

fn text<'a>(value: &'a Value, what: &str) -> Outcome<&'a str> {
    value
        .as_str()
        .ok_or_else(|| format!("missing {what}").into())
}

fn request(manifest: &Value, sample: &Value) -> Outcome<AssessRequest> {
    let catalog = match sample["catalog"].as_str() {
        Some(name) => {
            let described = &manifest["catalogs"][name];
            assert!(described.is_object(), "catalog {name}");
            Some(Catalog::from_json(described.to_string().as_bytes()).map_err(|e| e.message)?)
        }
        None => None,
    };
    Ok(AssessRequest {
        format: serde_json::from_value(sample["format"].clone())?,
        document: fixture(text(&sample["file"], "file")?)?,
        catalog,
    })
}

/// 逐个样本核对版本、判定、条目（规则与位置，按顺序）和草稿。
fn check(manifest: &Value, format: Format) -> Outcome<Vec<(String, Assessment)>> {
    let mut assessed = Vec::new();
    for sample in manifest["samples"].as_array().ok_or("samples")? {
        let request = request(manifest, sample)?;
        if request.format != format {
            continue;
        }
        let label = format!("{} / {}", sample["file"], sample["catalog"]);
        let outcome = assess(&request);
        if let Some(expected) = sample.get("error") {
            let error = outcome.err().ok_or_else(|| format!("{label}: 应当报错"))?;
            let actual = serde_json::json!([error.code.as_str(), error.stage.as_str(), error.path]);
            assert_eq!(actual, *expected, "{label}");
            continue;
        }
        let assessment = outcome.map_err(|error| format!("{label}: {}", error.message))?;
        let findings = assessment
            .findings
            .iter()
            .map(|finding| {
                // 条目的种类取自规则目录，说明文字以规则摘要开头。
                let rule = RULES.iter().find(|rule| rule.id == finding.rule);
                assert_eq!(rule.map(|rule| rule.kind), Some(finding.kind), "{label}");
                assert!(
                    rule.is_some_and(|rule| finding.message.starts_with(rule.summary)),
                    "{label}: {}",
                    finding.message
                );
                serde_json::json!([finding.rule, finding.path])
            })
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(findings),
            sample["findings"],
            "{label}: {:#?}",
            assessment.findings
        );
        assert_eq!(
            serde_json::to_value(assessment.verdict)?,
            sample["verdict"],
            "{label}"
        );
        assert_eq!(
            serde_json::to_value(&assessment.version)?,
            sample["version"],
            "{label}"
        );
        let draft = match sample["draft"].as_str() {
            Some(name) => Some(fixture(name)?),
            None => None,
        };
        assert_eq!(assessment.draft, draft, "{label}");
        assert_eq!(
            assessment.draft.is_some(),
            assessment.verdict == Verdict::Equivalent,
            "{label}"
        );
        assert_eq!(assessment.format, format);
        assessed.push((text(&sample["file"], "file")?.to_owned(), assessment));
    }
    Ok(assessed)
}

/// H6203：Metric View 的结构、名称、来源形态与随 catalog 变化的规则；文档读取错误。
#[test]
fn metric_view_samples() -> Outcome<()> {
    let manifest: Value = serde_json::from_str(SAMPLES)?;
    let assessed = check(&manifest, Format::UnityMetricView)?;
    // 清单里另有一个 catalog 不合法的样本，它得到的是错误而不是评估结果。
    assert_eq!(assessed.len(), 33);
    for (_, assessment) in &assessed {
        assert_eq!(assessment.basis, "differential:apache-spark-4.3.0");
    }

    // 读不成映射的文档是请求错误，不是条目。
    let read = |document: &str, format| {
        let request = AssessRequest {
            format,
            document: document.to_owned(),
            catalog: None,
        };
        assess(&request).err().map(|error| {
            assert_eq!(
                (error.stage, error.path.as_str()),
                (Stage::Definition, "/document")
            );
            error.code
        })
    };
    let nested = format!("{}1{}", "{a: ".repeat(16), "}".repeat(16));
    for format in [Format::UnityMetricView, Format::Ossie] {
        for document in [
            "",
            "- version: 0.1\n",
            "version: [0.1\n",
            "version: &v 0.1\nsource: t\n",
            "version: 0.1\nsource: *v\n",
            "version: !!str 0.1\n",
            "version: 0.1\nversion: 0.1\n",
            "version: 0.1\n---\nversion: 0.1\n",
            "version: 0.1\n\0source: [",
        ] {
            assert_eq!(
                read(document, format),
                Some(ErrorCode::InvalidDefinition),
                "{document:?}"
            );
        }
        let padded = |size: usize| format!("version: '{}'\n", "x".repeat(size - 12));
        assert_eq!(read(&padded(MAX_DOCUMENT_BYTES), format), None);
        assert_eq!(
            read(&padded(MAX_DOCUMENT_BYTES + 1), format),
            Some(ErrorCode::ResourceLimit)
        );
        assert_eq!(read(&nested, format), Some(ErrorCode::ResourceLimit));
    }
    Ok(())
}

/// H6204：Ossie 的拒绝样本与 Gravitino 2.0.0 真实导出的样本。
#[test]
fn ossie_samples() -> Outcome<()> {
    let manifest: Value = serde_json::from_str(SAMPLES)?;
    let assessed = check(&manifest, Format::Ossie)?;
    assert_eq!(assessed.len(), 27);
    for (file, assessment) in &assessed {
        // 没有可执行的参考：不会等价，也不给草稿。
        assert_ne!(assessment.verdict, Verdict::Equivalent, "{file}");
        assert_eq!(assessment.draft, None, "{file}");
        assert_eq!(assessment.basis, "specification:gravitino-2.0.0");
        assert_eq!(assessment.findings[0].rule, "ossie.unexecuted", "{file}");
    }
    // 同一模型的 YAML 与 JSON 两种编码得到相同的结果。
    let exported = |name: &str| {
        assessed
            .iter()
            .find(|(file, _)| file == name)
            .map(|(_, assessment)| assessment)
    };
    for model in ["order_metrics", "sales_model"] {
        let yaml = exported(&format!("gravitino/{model}.ossie.yaml"));
        let json = exported(&format!("gravitino/{model}.ossie.json"));
        assert!(yaml.is_some(), "{model}");
        assert_eq!(yaml, json, "{model}");
    }
    Ok(())
}
