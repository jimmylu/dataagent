# -*- coding: utf-8 -*-
"""用 Apache Spark 执行 cases.json 中的 metric view 定义，记录参考结果。

用法：python -I run_spark.py <cases.json> <结果.json> <工作目录>

工作目录必须是新建的空目录，Spark 的仓库与元数据写在其中。结果只包含列类型、
排序后的行或错误条件名，不含路径与时间。
"""
import datetime
import io
import json
import os
import sys

from pyspark.sql import SparkSession

SPARK_TYPES = {"utf8": "STRING", "int64": "BIGINT", "boolean": "BOOLEAN", "date": "DATE", "timestamp": "TIMESTAMP"}
EPOCH = datetime.datetime(1970, 1, 1)


def literal(value, tag):
    kind = SPARK_TYPES.get(tag, tag.upper())
    if value is None:
        return "CAST(NULL AS %s)" % kind
    return "CAST('%s' AS %s)" % (value.replace("'", "''"), kind)


def condition(error):
    name = getattr(error, "getCondition", lambda: None)()
    return name or type(error).__name__


def rendered(frame):
    picks = []
    for field in frame.schema.fields:
        kind = field.dataType.simpleString()
        name = "`%s`" % field.name
        picks.append(("unix_micros(%s)" if kind == "timestamp" else "CAST(%s AS STRING)") % name)
    rows = []
    for row in frame.selectExpr(*picks).collect():
        values = []
        for field, value in zip(frame.schema.fields, row):
            if value is not None and field.dataType.simpleString() == "timestamp":
                value = (EPOCH + datetime.timedelta(microseconds=value)).strftime("%Y-%m-%dT%H:%M:%S.%fZ")
            values.append(value)
        rows.append(values)
    rows.sort(key=lambda values: [(value is not None, value or "") for value in values])
    columns = [{"name": field.name, "type": field.dataType.simpleString()} for field in frame.schema.fields]
    return {"outcome": "rows", "columns": columns, "rows": rows}


def main():
    cases_path, result_path, work = sys.argv[1:4]
    with io.open(cases_path, encoding="utf-8") as source:
        document = json.load(source)
    spark = (
        SparkSession.builder.master("local[1]")
        .appName("interop-reference")
        .config("spark.sql.warehouse.dir", os.path.join(work, "warehouse"))
        .config("spark.ui.enabled", "false")
        .config("spark.sql.session.timeZone", "UTC")
        .getOrCreate()
    )
    spark.sparkContext.setLogLevel("OFF")
    table = document["table"]
    tags = [column["type"] for column in table["columns"]]
    names = ", ".join(column["name"] for column in table["columns"])
    values = ", ".join(
        "(%s)" % ", ".join(literal(value, tag) for value, tag in zip(row, tags)) for row in table["rows"]
    )
    spark.sql("CREATE TABLE %s USING parquet AS SELECT * FROM VALUES %s AS t(%s)" % (table["name"], values, names))
    results = []
    for case in document["cases"]:
        for zone in case["zones"]:
            spark.conf.set("spark.sql.session.timeZone", zone)
            spark.sql("DROP VIEW IF EXISTS %s" % document["view"])
            entry = {"id": case["id"], "zone": zone}
            try:
                spark.sql(
                    "CREATE VIEW %s WITH METRICS LANGUAGE YAML AS $$\n%s$$" % (document["view"], case["definition"])
                )
            except Exception as error:  # noqa: BLE001 - 探针记录任何失败
                entry.update({"outcome": "error", "stage": "definition", "condition": condition(error)})
                results.append(entry)
                continue
            try:
                entry.update(rendered(spark.sql(case["query"])))
            except Exception as error:  # noqa: BLE001
                entry.update({"outcome": "error", "stage": "query", "condition": condition(error)})
            results.append(entry)
    report = {
        "engine": "Apache Spark",
        "version": spark.version,
        "ansi": spark.conf.get("spark.sql.ansi.enabled"),
        "results": results,
    }
    spark.stop()
    with io.open(result_path, "w", encoding="utf-8") as out:
        out.write(json.dumps(report, indent=1, ensure_ascii=False) + u"\n")
    print("cases=%d results=%d" % (len(document["cases"]), len(results)))


main()
