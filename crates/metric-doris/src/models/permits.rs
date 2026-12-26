use super::{Group, Model};

pub(super) fn manifest(model: Model) -> (&'static [u8], &'static [Group]) {
    match model {
        Model::Items => (
            include_bytes!("../items.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "items_global",
                        "SELECT MEASURE(weighted_price) AS price, MEASURE(total) AS total, MEASURE(buyers) AS buyers FROM sales_metrics",
                    ),
                    (
                        "items_empty",
                        "SELECT MEASURE(weighted_price) AS price, MEASURE(total) AS total, MEASURE(buyers) AS buyers FROM sales_metrics WHERE category > 100",
                    ),
                    (
                        "items_grouped",
                        "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category",
                    ),
                ],
            }],
        ),
        Model::OrderLines => (
            include_bytes!("../models/commerce_metrics.json"),
            &[
                Group {
                    definition: None,
                    queries: &[
                        (
                            "orders_global",
                            "SELECT MEASURE(gmv) AS gmv, MEASURE(net_sales) AS net_sales, MEASURE(paid_orders) AS paid_orders, MEASURE(paid_users) AS paid_users, MEASURE(order_value) AS order_value, MEASURE(profit) AS profit, MEASURE(margin) AS margin, MEASURE(arpu) AS arpu, MEASURE(weighted_price) AS weighted_price FROM sales_metrics",
                        ),
                        (
                            "orders_region",
                            "SELECT region, MEASURE(gmv) AS gmv, MEASURE(net_sales) AS net_sales, MEASURE(paid_orders) AS paid_orders, MEASURE(paid_users) AS paid_users, MEASURE(order_value) AS order_value, MEASURE(profit) AS profit, MEASURE(margin) AS margin, MEASURE(arpu) AS arpu, MEASURE(weighted_price) AS weighted_price FROM sales_metrics GROUP BY region ORDER BY region",
                        ),
                        (
                            "orders_no_groups",
                            "SELECT region, MEASURE(gmv) AS gmv, MEASURE(net_sales) AS net_sales, MEASURE(paid_orders) AS paid_orders, MEASURE(paid_users) AS paid_users, MEASURE(order_value) AS order_value, MEASURE(profit) AS profit, MEASURE(margin) AS margin, MEASURE(arpu) AS arpu, MEASURE(weighted_price) AS weighted_price FROM sales_metrics WHERE region > 99 GROUP BY region ORDER BY region",
                        ),
                        (
                            "orders_channels",
                            "SELECT region, channel, MEASURE(gmv) AS gmv, MEASURE(net_sales) AS net_sales, MEASURE(paid_orders) AS paid_orders, MEASURE(paid_users) AS paid_users, MEASURE(order_value) AS order_value, MEASURE(profit) AS profit, MEASURE(margin) AS margin, MEASURE(arpu) AS arpu, MEASURE(weighted_price) AS weighted_price FROM sales_metrics GROUP BY region, channel ORDER BY region, channel DESC",
                        ),
                        (
                            "orders_empty",
                            "SELECT MEASURE(gmv) AS gmv, MEASURE(net_sales) AS net_sales, MEASURE(paid_orders) AS paid_orders, MEASURE(paid_users) AS paid_users, MEASURE(order_value) AS order_value, MEASURE(profit) AS profit, MEASURE(margin) AS margin, MEASURE(arpu) AS arpu, MEASURE(weighted_price) AS weighted_price FROM sales_metrics WHERE region > 99",
                        ),
                    ],
                },
                Group {
                    definition: Some(
                        "version: 0.1\nsource: order_lines\nfilter: paid = 1\ndimensions:\n  - name: region\n    expr: region\n  - name: channel\n    expr: channel\nmeasures:\n  - name: gmv\n    expr: SUM(unit_price * quantity)\n  - name: net_sales\n    expr: MEASURE(gmv) - COALESCE(SUM(discount), 0) - COALESCE(SUM(refund), 0)\n  - name: paid_orders\n    expr: COUNT(DISTINCT order_id)\n  - name: paid_users\n    expr: COUNT(DISTINCT user_id)\n  - name: order_value\n    expr: MEASURE(net_sales) / MEASURE(paid_orders)\n  - name: profit\n    expr: MEASURE(net_sales) - SUM(line_cost)\n  - name: margin\n    expr: MEASURE(profit) / MEASURE(net_sales)\n  - name: arpu\n    expr: MEASURE(net_sales) / MEASURE(paid_users)\n  - name: weighted_price\n    expr: MEASURE(gmv) / SUM(quantity)\n  - name: excess\n    expr: MEASURE(paid_orders) + 9223372036854775807\n",
                    ),
                    queries: &[(
                        "orders_overflow",
                        "SELECT MEASURE(excess) AS excess FROM sales_metrics",
                    )],
                },
            ],
        ),
        Model::AdEvents => (
            include_bytes!("../models/advertising_metrics.json"),
            &[
                Group {
                    definition: None,
                    queries: &[
                        (
                            "ads_global",
                            "SELECT MEASURE(impressions) AS impressions, MEASURE(clicks) AS clicks, MEASURE(ctr) AS ctr, MEASURE(cpc) AS cpc, MEASURE(cpm) AS cpm, MEASURE(conversion_rate) AS conversion_rate, MEASURE(roas) AS roas, MEASURE(cpa) AS cpa FROM sales_metrics",
                        ),
                        (
                            "ads_region",
                            "SELECT region, MEASURE(impressions) AS impressions, MEASURE(clicks) AS clicks, MEASURE(ctr) AS ctr, MEASURE(cpc) AS cpc, MEASURE(cpm) AS cpm, MEASURE(conversion_rate) AS conversion_rate, MEASURE(roas) AS roas, MEASURE(cpa) AS cpa FROM sales_metrics GROUP BY region ORDER BY region",
                        ),
                        (
                            "ads_no_groups",
                            "SELECT region, MEASURE(impressions) AS impressions, MEASURE(clicks) AS clicks, MEASURE(ctr) AS ctr, MEASURE(cpc) AS cpc, MEASURE(cpm) AS cpm, MEASURE(conversion_rate) AS conversion_rate, MEASURE(roas) AS roas, MEASURE(cpa) AS cpa FROM sales_metrics WHERE region > 99 GROUP BY region ORDER BY region",
                        ),
                        (
                            "ads_channels",
                            "SELECT region, channel, MEASURE(impressions) AS impressions, MEASURE(clicks) AS clicks, MEASURE(ctr) AS ctr, MEASURE(cpc) AS cpc, MEASURE(cpm) AS cpm, MEASURE(conversion_rate) AS conversion_rate, MEASURE(roas) AS roas, MEASURE(cpa) AS cpa FROM sales_metrics GROUP BY region, channel ORDER BY region, channel DESC",
                        ),
                        (
                            "ads_empty",
                            "SELECT MEASURE(impressions) AS impressions, MEASURE(clicks) AS clicks, MEASURE(ctr) AS ctr, MEASURE(cpc) AS cpc, MEASURE(cpm) AS cpm, MEASURE(conversion_rate) AS conversion_rate, MEASURE(roas) AS roas, MEASURE(cpa) AS cpa FROM sales_metrics WHERE region > 99",
                        ),
                    ],
                },
                Group {
                    definition: Some(
                        "version: 0.1\nsource: ad_events\ndimensions:\n  - name: region\n    expr: region\n  - name: channel\n    expr: channel\nmeasures:\n  - name: impressions\n    expr: SUM(views)\n  - name: clicks\n    expr: SUM(clicks)\n  - name: ctr\n    expr: MEASURE(clicks) / MEASURE(impressions)\n  - name: cpc\n    expr: ROUND(SUM(spend) / MEASURE(clicks), 2)\n  - name: cpm\n    expr: SUM(spend) * 1000 / MEASURE(impressions)\n  - name: conversion_rate\n    expr: SUM(conversions) / MEASURE(clicks)\n  - name: roas\n    expr: SUM(revenue) / SUM(spend)\n  - name: cpa\n    expr: ROUND(SUM(spend) / SUM(conversions), 2)\n  - name: excess\n    expr: MEASURE(clicks) + 9223372036854775807\n",
                    ),
                    queries: &[(
                        "ads_overflow",
                        "SELECT MEASURE(excess) AS excess FROM sales_metrics",
                    )],
                },
            ],
        ),
        Model::CalendarEvents => (
            include_bytes!("../models/temporal_filter.json"),
            &[
                Group {
                    definition: None,
                    queries: &[(
                        "filter_quarter",
                        "SELECT local_quarter, MEASURE(events) AS events FROM sales_metrics WHERE instant >= TIMESTAMPTZ '2024-03-31 00:00:00-04:00' GROUP BY local_quarter",
                    )],
                },
                Group {
                    definition: Some(
                        "version: 0.1\nsource: SELECT recorded_on, occurred_at FROM calendar_events WHERE recorded_on >= DATE '2024-02-29'\nfilter: DATE_TRUNC('quarter', CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)) = DATE '2024-01-01'\ndimensions:\n  - name: instant\n    expr: occurred_at\n  - name: local_quarter\n    expr: DATE_TRUNC('quarter', CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE))\nmeasures:\n  - name: events\n    expr: COUNT(*)\n",
                    ),
                    queries: &[
                        (
                            "filter_bucket",
                            "SELECT local_quarter, MEASURE(events) AS events FROM sales_metrics WHERE instant >= TIMESTAMPTZ '2024-03-31 00:00:00-04:00' GROUP BY local_quarter",
                        ),
                        (
                            "filter_group_empty",
                            "SELECT local_quarter, MEASURE(events) AS events FROM sales_metrics WHERE instant >= TIMESTAMPTZ '2024-04-01 00:00:00-04:00' GROUP BY local_quarter",
                        ),
                    ],
                },
                Group {
                    definition: Some(
                        "version: 0.1\nsource: calendar_events\ndimensions:\n  - {name: business_day, expr: \"CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)\"}\n  - {name: utc_day, expr: CAST(occurred_at AS DATE)}\n  - {name: recorded, expr: recorded_on}\n  - {name: instant, expr: occurred_at}\nmeasures:\n  - {name: instants, expr: COUNT(DISTINCT occurred_at)}\n  - {name: dates, expr: COUNT(recorded_on)}\n",
                    ),
                    queries: &[
                        (
                            "filter_negative",
                            "SELECT MEASURE(instants) AS total FROM sales_metrics WHERE instant = TIMESTAMP '1969-12-31 23:59:59.999999'",
                        ),
                        (
                            "filter_leap",
                            "SELECT MEASURE(instants) AS total FROM sales_metrics WHERE DATE '2024-02-29' = recorded",
                        ),
                        (
                            "filter_empty",
                            "SELECT MEASURE(instants) AS total FROM sales_metrics WHERE instant >= TIMESTAMPTZ '2024-04-01T04:00:00Z' AND instant < TIMESTAMP '2024-04-01 04:00:00'",
                        ),
                    ],
                },
            ],
        ),
        Model::TemporalEvents => (
            include_bytes!("../models/temporal_types.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "filter_spring",
                        "SELECT business_day, MEASURE(instants) AS instants FROM sales_metrics WHERE instant >= TIMESTAMPTZ '2024-03-10 00:00:00-05:00' AND instant < TIMESTAMPTZ '2024-03-11 00:00:00-04:00' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "filter_spring_day",
                        "SELECT business_day, MEASURE(instants) AS instants FROM sales_metrics WHERE business_day = DATE '2024-03-10' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "filter_fall",
                        "SELECT business_day, MEASURE(instants) AS instants FROM sales_metrics WHERE TIMESTAMPTZ '2024-11-03 00:00:00-04:00' <= instant AND instant < TIMESTAMPTZ '2024-11-04 00:00:00-05:00' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "filter_fall_day",
                        "SELECT business_day, MEASURE(instants) AS instants FROM sales_metrics WHERE business_day = DATE '2024-11-03' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "filter_repeat",
                        "SELECT business_day, MEASURE(instants) AS instants FROM sales_metrics WHERE instant = TIMESTAMPTZ '2024-11-03 01:30:00-04:00' OR instant = TIMESTAMPTZ '2024-11-03 01:30:00-05:00' OR instant IS NULL GROUP BY business_day ORDER BY business_day",
                    ),
                ],
            }],
        ),
        Model::PeriodSales => (
            include_bytes!("../models/period_sales.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "period_daily",
                        "SELECT business_day, MEASURE(gmv) AS gmv, PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year, POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy FROM sales_metrics WHERE business_day >= DATE '2024-02-28' AND business_day < DATE '2024-03-05' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "period_monthly",
                        "SELECT business_month, MEASURE(gmv) AS gmv, PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year, POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy FROM sales_metrics WHERE business_month >= DATE '2024-02-01' AND business_month < DATE '2024-04-01' GROUP BY business_month ORDER BY business_month",
                    ),
                    (
                        "period_single",
                        "SELECT business_day, MEASURE(gmv) AS gmv, PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year, POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy FROM sales_metrics WHERE business_day = DATE '2024-03-01' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "period_empty",
                        "SELECT business_day, MEASURE(gmv) AS gmv, PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year, POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy FROM sales_metrics WHERE business_day = DATE '2024-03-02' GROUP BY business_day ORDER BY business_day",
                    ),
                ],
            }],
        ),
        Model::ActivityEvents => (
            include_bytes!("../models/activity_events.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "to_date_partial",
                        "SELECT business_day, MEASURE(gmv) AS daily, MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv, MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate FROM activity_metrics WHERE business_day >= DATE '2024-02-01' AND business_day < DATE '2024-03-04' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "to_date_rollover",
                        "SELECT business_day, MEASURE(gmv) AS daily, MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv, MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate FROM activity_metrics WHERE business_day >= DATE '2023-12-31' AND business_day < DATE '2024-01-02' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "to_date_single",
                        "SELECT business_day, MEASURE(gmv) AS daily, MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv, MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate FROM activity_metrics WHERE business_day = DATE '2024-02-29' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "to_date_empty",
                        "SELECT business_day, MEASURE(gmv) AS daily, MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv, MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate FROM activity_metrics WHERE business_day = DATE '2024-01-15' GROUP BY business_day ORDER BY business_day",
                    ),
                ],
            }],
        ),
        Model::RollingEvents => (
            include_bytes!("../models/rolling_events.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "rolling_spring",
                        "SELECT business_day, MEASURE(gmv) AS daily, ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d, ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d FROM rolling_metrics WHERE business_day >= DATE '2024-03-09' AND business_day < DATE '2024-03-13' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "rolling_fall",
                        "SELECT business_day, MEASURE(gmv) AS daily, ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d, ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d FROM rolling_metrics WHERE business_day = DATE '2024-11-03' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "rolling_null",
                        "SELECT business_day, MEASURE(gmv) AS daily, ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d, ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d FROM rolling_metrics WHERE business_day = DATE '2024-06-01' GROUP BY business_day ORDER BY business_day",
                    ),
                    (
                        "rolling_empty",
                        "SELECT business_day, MEASURE(gmv) AS daily, ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d, ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d FROM rolling_metrics WHERE business_day = DATE '2024-03-09' GROUP BY business_day ORDER BY business_day",
                    ),
                ],
            }],
        ),
        Model::StoreSales => (
            include_bytes!("../models/store_sales.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "ranking_top",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place FROM store_metrics WHERE store_id < 90 GROUP BY region, store_id QUALIFY place <= 2 ORDER BY region, place",
                    ),
                    (
                        "ranking_gaps",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place FROM store_metrics WHERE store_id < 90 GROUP BY region, store_id ORDER BY region, place",
                    ),
                    (
                        "ranking_dense",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, DENSE_RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place FROM store_metrics WHERE store_id < 90 GROUP BY region, store_id HAVING MEASURE(gmv) <= 30 QUALIFY place <= 2 ORDER BY region, place",
                    ),
                    (
                        "ranking_global",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, RANK() OVER (ORDER BY MEASURE(gmv) ASC NULLS FIRST) AS place FROM store_metrics WHERE store_id < 90 GROUP BY region, store_id QUALIFY place <= 3 ORDER BY place LIMIT 3",
                    ),
                    (
                        "ranking_empty",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place FROM store_metrics WHERE store_id < 0 GROUP BY region, store_id QUALIFY place <= 2 ORDER BY region, place",
                    ),
                ],
            }],
        ),
        Model::StoreLines => (
            include_bytes!("../models/store_lines.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "fixed_all",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction, FIXED(weighted_price, region) AS regional_price, FIXED(buyers, region) AS regional_buyers FROM line_metrics WHERE store_id < 90 GROUP BY region, store_id ORDER BY region, store_id",
                    ),
                    (
                        "fixed_limit",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction, FIXED(weighted_price, region) AS regional_price, FIXED(buyers, region) AS regional_buyers FROM line_metrics WHERE store_id < 90 GROUP BY region, store_id ORDER BY region, store_id LIMIT 1",
                    ),
                    (
                        "fixed_filtered",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction, FIXED(weighted_price, region) AS regional_price, FIXED(buyers, region) AS regional_buyers FROM line_metrics WHERE store_id = 11 GROUP BY region, store_id ORDER BY region, store_id",
                    ),
                    (
                        "fixed_empty",
                        "SELECT region, store_id, MEASURE(gmv) AS sales, FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction, FIXED(weighted_price, region) AS regional_price, FIXED(buyers, region) AS regional_buyers FROM line_metrics WHERE store_id < 0 GROUP BY region, store_id ORDER BY region, store_id",
                    ),
                ],
            }],
        ),
        Model::InventorySnapshots => (
            include_bytes!("../models/inventory_snapshots.json"),
            &[Group {
                definition: None,
                queries: &[
                    (
                        "closing_regions",
                        "SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03' GROUP BY region ORDER BY region",
                    ),
                    (
                        "closing_leap",
                        "SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-01' GROUP BY region ORDER BY region",
                    ),
                    (
                        "closing_no_groups",
                        "SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-03-02' AND snapshot_day < DATE '2024-03-03' GROUP BY region ORDER BY region",
                    ),
                    (
                        "closing_empty",
                        "SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-03-02' AND snapshot_day < DATE '2024-03-03'",
                    ),
                    (
                        "closing_global",
                        "SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'",
                    ),
                ],
            }],
        ),
    }
}
