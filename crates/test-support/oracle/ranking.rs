use datafusion::arrow::array::{Decimal128Array, Int64Array};

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/store_sales.json");

pub fn sales() -> Result<RecordBatch> {
    let sales = [
        (1, 12, 1, Some(3000)),
        (1, 11, 1, Some(1000)),
        (1, 11, 1, Some(2000)),
        (1, 13, 1, Some(2000)),
        (1, 14, 1, None),
        (1, 15, 1, Some(5000)),
        (1, 99, 1, Some(8000)),
        (1, 14, 0, Some(9000)),
        (2, 22, 1, Some(1000)),
        (2, 21, 1, Some(1000)),
        (2, 23, 1, None),
    ];
    let integers = |values| Arc::new(Int64Array::from_iter_values(values)) as _;
    let amount =
        Decimal128Array::from_iter(sales.map(|row| row.3)).with_precision_and_scale(12, 2)?;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("region", integers(sales.map(|row| row.0)), true),
        ("store_id", integers(sales.map(|row| row.1)), true),
        ("paid", integers(sales.map(|row| row.2)), false),
        ("amount", Arc::new(amount) as _, true),
    ])?)
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = sales()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let original = request.query.clone();
    let all = original.replace(" QUALIFY place <= 2", "");
    let mut cases = Vec::new();
    for (name, query, expected) in [
        (
            "ranking_top",
            original.clone(),
            "1 15 50.00 1\n1 11 30.00 2\n1 12 30.00 2\n2 21 10.00 1\n2 22 10.00 1",
        ),
        (
            "ranking_gaps",
            all,
            "1 15 50.00 1\n1 11 30.00 2\n1 12 30.00 2\n1 13 20.00 4\n1 14 NULL 5\n\
             2 21 10.00 1\n2 22 10.00 1\n2 23 NULL 3",
        ),
        (
            "ranking_dense",
            original
                .replace("RANK()", "DENSE_RANK()")
                .replace("QUALIFY", "HAVING MEASURE(gmv) <= 30 QUALIFY"),
            "1 11 30.00 1\n1 12 30.00 1\n1 13 20.00 2\n2 21 10.00 1\n2 22 10.00 1",
        ),
        (
            "ranking_global",
            original
                .replace("PARTITION BY region ", "")
                .replace("DESC NULLS LAST", "ASC NULLS FIRST")
                .replace("2 ORDER BY region, place", "3 ORDER BY place LIMIT 3"),
            "1 14 NULL 1\n2 23 NULL 1\n2 21 10.00 3",
        ),
        ("ranking_empty", original.replace("< 90", "< 0"), ""),
    ] {
        request.query = query;
        let case = check_case(name, &request, table.clone(), rows(expected)).await?;
        let schema = [
            ("region", "int64", true),
            ("store_id", "int64", true),
            ("sales", "decimal(22,2)", true),
            ("place", "int64", false),
        ]
        .map(|(name, kind, nullable)| Column {
            name: name.into(),
            data_type: kind.into(),
            nullable,
        });
        assert_eq!(case.candidate.output_schema, schema);
        cases.push(case);
    }
    Ok(cases)
}
