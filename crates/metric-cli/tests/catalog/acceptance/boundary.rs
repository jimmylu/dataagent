//! H6306：未选的外部集成不阻塞内置路径。门禁内运行，不需要外部环境。

use super::*;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/catalog/acceptance.rs");
const DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/catalog/acceptance");

/// 真实外部系统与镜像的名字；验收只用仓库内脚本化的测试服务。
const EXTERNAL: [&str; 3] = ["gravitino", "databricks", "unitycatalog"];

/// 允许启动后端容器的验收文件。
const BACKEND: [&str; 3] = ["end_to_end.rs", "isolation.rs", "observability.rs"];

/// 扫描一个文件里的 `#[test]`，返回每个测试的属性行。
fn tests(text: &str) -> TestResult<Vec<Vec<String>>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if *line != "#[test]" {
            continue;
        }
        let mut attributes = vec![(*line).to_owned()];
        for next in lines.iter().skip(index + 1) {
            if next.starts_with("fn ") {
                break;
            }
            attributes.push((*next).to_owned());
        }
        found.push(attributes);
    }
    Ok(found)
}

#[test]
fn external_integrations_stay_optional() -> TestResult {
    let root = ROOT;
    let text = std::fs::read_to_string(root)?;
    assert!(tests(&text)?.is_empty(), "{root} 不应直接声明测试");
    for marker in EXTERNAL {
        assert!(
            !text.to_ascii_lowercase().contains(marker),
            "{root} 引用了 {marker}"
        );
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(DIRECTORY)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect();
    files.sort();
    let names: Vec<String> = files
        .iter()
        .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
        .collect();
    assert_eq!(
        names,
        [
            "boundary.rs",
            "end_to_end.rs",
            "isolation.rs",
            "observability.rs",
            "scale.rs",
            "upgrade.rs"
        ]
    );

    let mut ignored = 0;
    for (path, name) in files.iter().zip(&names) {
        let text = std::fs::read_to_string(path)?;
        if name != "boundary.rs" {
            for marker in EXTERNAL {
                assert!(
                    !text.to_ascii_lowercase().contains(marker),
                    "{name} 引用了 {marker}"
                );
            }
        }
        assert_eq!(
            text.contains(&["cluster", "start("].join("::")),
            BACKEND.contains(&name.as_str()),
            "{name} 启动后端容器的范围与规格不一致"
        );
        if name == "boundary.rs" {
            continue;
        }
        let declared = tests(&text)?;
        assert!(!declared.is_empty(), "{name} 没有测试");
        for attributes in declared {
            let reason = attributes
                .iter()
                .find(|attribute| attribute.starts_with("#[ignore"))
                .ok_or_else(|| format!("{name} 有测试没有标注 #[ignore]"))?;
            assert!(
                reason.contains("PostgreSQL"),
                "{name} 的忽略原因没有写明依赖：{reason}"
            );
            ignored += 1;
        }
    }
    assert_eq!(ignored, 5, "需要外部环境的验收应各有一个测试");
    Ok(())
}
