//! 规则目录与差分用例、样本、支持矩阵文档的一致性。
use metric_interop::{Applies, Kind, RULES};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn load(path: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

fn applies(value: Applies) -> &'static str {
    match value {
        Applies::Both => "unity_metric_view、ossie",
        Applies::Unity => "unity_metric_view",
        Applies::Ossie => "ossie",
    }
}

/// H6205：规则标识唯一；规则引用的用例与用例钉住的规则互相对应，类别与规则种类
/// 相符；每条规则至少被一个用例或样本触发；格式专属的规则不出现在另一种格式里；
/// 支持矩阵文档与目录逐行一致。
#[test]
fn rule_catalog() -> TestResult {
    let ids: BTreeSet<&str> = RULES.iter().map(|rule| rule.id).collect();
    assert_eq!(ids.len(), RULES.len(), "规则标识重复");
    assert_eq!(RULES.len(), 32);

    // 差分用例：规则 -> 用例，用例 -> 各时区的类别。
    let cases = load("../../validation/interop/cases.json")?;
    let mut pinned: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut classes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for case in cases["cases"].as_array().ok_or("cases")? {
        let id = case["id"].as_str().ok_or("id")?;
        for rule in case["rules"].as_array().ok_or("rules")? {
            let rule = rule.as_str().ok_or("rule")?;
            assert!(ids.contains(rule), "{id} 钉住了目录里没有的规则 {rule}");
            pinned.entry(rule).or_default().insert(id);
        }
        let expect = case["expect"].as_object().ok_or("expect")?;
        let expect: Option<Vec<&str>> = expect.values().map(Value::as_str).collect();
        classes.insert(id, expect.ok_or("class")?);
    }

    // 样本：规则 -> 触发它的格式。
    let samples = load("tests/fixtures/samples.json")?;
    let mut sampled: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for sample in samples["samples"].as_array().ok_or("samples")? {
        let format = sample["format"].as_str().ok_or("format")?;
        for finding in sample["findings"].as_array().into_iter().flatten() {
            let rule = finding[0].as_str().ok_or("finding")?;
            assert!(ids.contains(rule), "样本用了目录里没有的规则 {rule}");
            sampled.entry(rule).or_default().insert(format);
        }
    }

    for rule in RULES {
        let listed: BTreeSet<&str> = rule.cases.iter().copied().collect();
        assert_eq!(listed.len(), rule.cases.len(), "{} 的用例重复", rule.id);
        let empty = BTreeSet::new();
        let actual = pinned.get(rule.id).unwrap_or(&empty);
        assert_eq!(&listed, actual, "{} 的用例与差分记录不一致", rule.id);
        for case in rule.cases {
            let zones = classes.get(case).ok_or("目录引用了不存在的用例")?;
            match rule.kind {
                // 有差异：至少一个时区里两侧都给出了结果而结果不同，或参考引擎报错。
                Kind::Divergent => assert!(
                    zones
                        .iter()
                        .any(|class| matches!(*class, "differs" | "reference_fails")),
                    "{} / {case}: {zones:?}",
                    rule.id
                ),
                // 不支持：本地在每个时区都拒绝。
                Kind::Unsupported => assert!(
                    zones
                        .iter()
                        .all(|class| matches!(*class, "local_rejects" | "both_reject")),
                    "{} / {case}: {zones:?}",
                    rule.id
                ),
                // 未验证：没有任何时区取得两侧相同的结果。
                Kind::Unverified => assert!(
                    zones
                        .iter()
                        .all(|class| !matches!(*class, "same" | "same_values" | "both_fail")),
                    "{} / {case}: {zones:?}",
                    rule.id
                ),
                Kind::Dropped => {}
            }
        }
        let formats = sampled.get(rule.id);
        assert!(
            !rule.cases.is_empty() || formats.is_some(),
            "{} 没有任何用例或样本触发",
            rule.id
        );
        let formats = formats.cloned().unwrap_or_default();
        match rule.applies {
            Applies::Both => {}
            Applies::Unity => assert!(!formats.contains("ossie"), "{}", rule.id),
            Applies::Ossie => {
                assert!(!formats.contains("unity_metric_view"), "{}", rule.id);
                // 差分用例全部是 Metric View。
                assert!(rule.cases.is_empty(), "{}", rule.id);
            }
        }
    }

    // 支持矩阵文档：规则表的每一行与目录相同，顺序相同。
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/semantic-interop.md");
    let text = std::fs::read_to_string(path)?;
    let (_, section) = text.split_once("\n## 规则\n").ok_or("缺少规则一节")?;
    let section = section.split("\n## ").next().ok_or("规则一节为空")?;
    let rows: Vec<Vec<&str>> = section
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let expected: Vec<Vec<String>> = RULES
        .iter()
        .map(|rule| {
            let cases = if rule.cases.is_empty() {
                "—".to_owned()
            } else {
                rule.cases.join("、")
            };
            vec![
                format!("`{}`", rule.id),
                rule.kind.as_str().to_owned(),
                applies(rule.applies).to_owned(),
                rule.summary.to_owned(),
                cases,
            ]
        })
        .collect();
    assert_eq!(rows.len(), expected.len(), "支持矩阵的行数");
    for (row, rule) in rows.iter().zip(&expected) {
        assert_eq!(row, rule);
    }
    Ok(())
}
