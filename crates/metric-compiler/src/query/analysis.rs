use datafusion::common::ScalarValue;

use super::{
    AstExpr, ClosingKey, CompileError, ErrorCode, MeasureMode, Order, Output, TimeGrain, error,
    ranking, unsupported,
};

#[derive(Clone, Copy)]
pub(crate) enum Comparison {
    Previous,
    YearAgo,
    PeriodGrowth,
    YearGrowth,
}

impl Comparison {
    pub(crate) fn growth(self) -> bool {
        matches!(self, Self::PeriodGrowth | Self::YearGrowth)
    }

    pub(crate) fn annual(self) -> bool {
        matches!(self, Self::YearAgo | Self::YearGrowth)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RollingWindow {
    SevenDays,
    ThirtyDays,
}

impl RollingWindow {
    pub(crate) fn offset(self) -> i32 {
        match self {
            Self::SevenDays => 6,
            Self::ThirtyDays => 29,
        }
    }

    pub(crate) fn interval(self) -> ScalarValue {
        ScalarValue::new_interval_dt(self.offset(), 0)
    }

    pub(crate) fn from_interval(value: &ScalarValue) -> Option<Self> {
        [Self::SevenDays, Self::ThirtyDays]
            .into_iter()
            .find(|width| width.interval() == *value)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Periods {
    pub measure: usize,
    pub current: bool,
    pub previous: bool,
    pub annual: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Analysis {
    Aggregate,
    Compare(Periods),
    ToDate(TimeGrain),
    Rolling(RollingWindow),
    Ranked { top_n: Option<i64> },
    Fixed(usize),
    Closing(ClosingKey),
}

impl Analysis {
    pub(super) fn bind(
        outputs: &[Output],
        groups: &[usize],
        qualify: Option<&AstExpr>,
        order: &mut Vec<Order>,
    ) -> Result<Self, CompileError> {
        let mut analysis = Self::Aggregate;
        let mut needs_current = false;
        for output in outputs {
            let Output::Measure {
                measure,
                name,
                mode,
            } = output
            else {
                continue;
            };
            analysis = match (*mode, analysis) {
                (MeasureMode::Plain, _) => {
                    needs_current = true;
                    continue;
                }
                (MeasureMode::Compare(kind), Self::Aggregate) => Self::Compare(Periods {
                    measure: *measure,
                    current: kind.growth(),
                    annual: kind.annual(),
                    previous: !kind.annual(),
                }),
                (MeasureMode::Compare(kind), Self::Compare(mut periods)) => {
                    periods.current |= kind.growth();
                    periods.annual |= kind.annual();
                    periods.previous |= !kind.annual();
                    Self::Compare(periods)
                }
                (MeasureMode::ToDate(_), Self::ToDate(TimeGrain::Year)) => continue,
                (MeasureMode::ToDate(unit), Self::Aggregate | Self::ToDate(_)) => {
                    Self::ToDate(unit)
                }
                (MeasureMode::Rolling(width), Self::Rolling(previous))
                    if width.offset() <= previous.offset() =>
                {
                    continue;
                }
                (MeasureMode::Rolling(width), Self::Aggregate | Self::Rolling(_)) => {
                    Self::Rolling(width)
                }
                (MeasureMode::Rank(rank), Self::Aggregate) => Self::Ranked {
                    top_n: ranking::finish(name, rank, outputs, groups, qualify, order)?,
                },
                (MeasureMode::Fixed { dimension, .. }, Self::Aggregate)
                    if groups.len() > 1 && groups.contains(&dimension) =>
                {
                    Self::Fixed(dimension)
                }
                (MeasureMode::Fixed { dimension, .. }, Self::Fixed(key)) if dimension == key => {
                    continue;
                }
                (MeasureMode::Closing(key), Self::Aggregate) => Self::Closing(key),
                (MeasureMode::Closing(key), Self::Closing(previous)) if key == previous => continue,
                _ => {
                    return Err(error(
                        ErrorCode::InvalidQuery,
                        "分析模式、固定粒度或排名组合不合法",
                    ));
                }
            };
        }
        if qualify.is_some() && !matches!(analysis, Self::Ranked { .. }) {
            return Err(unsupported("QUALIFY 仅用于排名"));
        }
        if needs_current && matches!(analysis, Self::Closing(_)) {
            return Err(error(ErrorCode::InvalidQuery, "期末度量不能与普通度量混用"));
        }
        if let Self::Compare(periods) = &mut analysis {
            periods.current |= needs_current;
        }
        Ok(analysis)
    }
}
