use metric_compiler::query_model;

#[test]
fn single_model_select() {
    assert_eq!(
        query_model("SELECT region FROM /* FROM hidden */ Inventory_Metrics AS stock;").as_deref(),
        Ok("inventory_metrics")
    );
    for invalid in [
        "SELECT region FROM lab.inventory_metrics",
        "SELECT region FROM stock JOIN other ON true",
        "SELECT region FROM stock; SELECT region FROM stock",
        "DELETE FROM stock",
        "CREATE TABLE stock (region int)",
        "SELECT region FROM (SELECT region FROM stock) tmp",
    ] {
        assert!(query_model(invalid).is_err());
    }
}
