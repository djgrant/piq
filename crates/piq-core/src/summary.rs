use crate::conditions::Stage;
use crate::group::write_group_key;
use crate::plan::{flatten, Condition};
use crate::rows::Column;
use crate::value::{compare, compare_str};
use crate::{Direction, Error, Query, Rows, Value};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Aggregate {
    Count,
    #[serde(rename = "countAs")]
    CountAs(String),
    Min(String),
    Max(String),
    Sum(String),
    Avg(String),
}

impl Aggregate {
    fn parts(&self) -> (&str, Option<&str>) {
        match self {
            Self::Count => ("count", None),
            Self::CountAs(name) => (name, None),
            Self::Min(p) => ("min", Some(p)),
            Self::Max(p) => ("max", Some(p)),
            Self::Sum(p) => ("sum", Some(p)),
            Self::Avg(p) => ("avg", Some(p)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub paths: Vec<String>,
    pub names: Vec<String>,
    keys: usize,
    aggregates: Vec<State>,
    having: Vec<Condition>,
    sort: Vec<(usize, Direction)>,
    offset: usize,
    limit: usize,
}

impl Summary {
    pub fn new(q: &Query, files: bool) -> Result<Option<Self>, Error> {
        if !q.is_summary() {
            if q.having.is_some() {
                return Err(Error::new("having requires an aggregate"));
            }
            q.check_selection(crate::Keys::Path)?;
            return Ok(None);
        }
        if !q.select.is_empty() || q.limit_by.is_some() {
            return Err(Error::new(
                "Cannot combine a summary with select or limitBy",
            ));
        }
        let mut paths = vec![];
        let mut names = vec![];
        let mut add = |op: &str, input: Option<&str>| {
            let mut index = paths.len();
            let name = if let Some(input) = input {
                let (alias, path) = crate::split_alias(input);
                let Some((namespace, field)) = path.split_once('.') else {
                    return Err(Error::new(format!(
                        "Expected a summary field path, got '{path}'"
                    )));
                };
                if !matches!(namespace, "params" | "frontmatter" | "file" | "body")
                    || field.is_empty()
                    || path.ends_with(".*")
                {
                    return Err(Error::new(format!("Invalid summary path '{path}'")));
                }
                if matches!(op, "sum" | "avg")
                    && ((files && namespace != "frontmatter")
                        || matches!(
                            path,
                            "file.path" | "body.raw" | "body.html" | "body.headings"
                        ))
                {
                    return Err(Error::new(format!(
                        "{op} requires a numeric field, got '{path}'"
                    )));
                }
                if matches!(op, "min" | "max") && path == "body.headings" {
                    return Err(Error::new(format!(
                        "{op} requires a scalar field, got '{path}'"
                    )));
                }
                if let Some(i) = paths
                    .iter()
                    .position(|p| p == path)
                    .filter(|_| !op.is_empty())
                {
                    index = i;
                } else {
                    paths.push(path.to_owned());
                }
                let last = field.rsplit('.').next().unwrap();
                match alias {
                    Some(a) => a.to_owned(),
                    None if op.is_empty() => last.to_owned(),
                    None => format!("{op}_{last}"),
                }
            } else {
                if op.contains('=') {
                    return Err(Error::new(format!("Invalid output name '{op}'")));
                }
                op.to_owned()
            };
            if name.is_empty() || name.contains('.') || names.contains(&name) {
                return Err(Error::new(format!(
                    "Duplicate or invalid output name '{name}'"
                )));
            }
            names.push(name);
            Ok(index)
        };
        for field in &q.group_by {
            add("", Some(field))?;
        }
        let keys = q.group_by.len();
        let mut aggregates = vec![];
        for agg in &q.aggregates {
            let (op, path) = agg.parts();
            aggregates.push(State::new(agg, add(op, path)?));
        }
        let aggregate_index =
            |name: &str| names.iter().position(|n| n == name).filter(|i| *i >= keys);
        let having = if let Some(h) = &q.having {
            h.check(Stage::Having).map_err(Error::new)?;
            if aggregates.is_empty() {
                return Err(Error::new("having requires an aggregate"));
            }
            flatten(h, &mut |name, c| {
                let i = aggregate_index(name)
                    .ok_or_else(|| Error::new(format!("Unknown aggregate '{name}' in having")))?;
                Ok(Some(Condition::Test(i, c.for_field())))
            })?
        } else {
            vec![]
        };
        let mut sort = vec![];
        for k in &q.sort {
            let i = aggregate_index(&k.path)
                .or_else(|| paths[..keys].iter().position(|p| p == &k.path))
                .ok_or_else(|| Error::new(format!("Unknown summary sort key '{}'", k.path)))?;
            sort.push((i, k.direction));
        }
        sort.extend((0..keys).map(|i| (i, Direction::Asc)));
        Ok(Some(Self {
            paths,
            names,
            keys,
            aggregates,
            having,
            sort,
            offset: q.offset.unwrap_or(0),
            limit: q.limit.unwrap_or(usize::MAX),
        }))
    }

    pub(crate) fn source(&self, q: &Query) -> Query {
        Query {
            scan: q.scan.clone(),
            filter: q.filter.clone(),
            search: q.search.clone(),
            select: self.paths.clone(),
            ..Query::default()
        }
    }
    pub(crate) fn groups(&self) -> Groups<'_> {
        Groups {
            plan: self,
            global: (self.keys == 0).then(|| self.aggregates.clone()),
            states: HashMap::new(),
            values: Vec::with_capacity(self.paths.len()),
            key: String::new(),
        }
    }
    pub(crate) fn zero_limit(&self) -> bool {
        self.limit == 0
    }
    pub fn from_rows(&self, rows: &[serde_json::Value]) -> Result<Rows, Error> {
        if self.keys == 0
            && (rows.len() > 1
                || (self.having.is_empty()
                    && self.limit > 0
                    && self.offset == 0
                    && rows.is_empty()))
        {
            return Err(Error::new(
                "Generator must return one global summary before filtering and pagination",
            ));
        }
        let rows = rows
            .iter()
            .map(|row| {
                self.names
                    .iter()
                    .map(|n| {
                        row.get(n)
                            .cloned()
                            .map(|v| Some(Value::from(v)))
                            .ok_or_else(|| {
                                Error::new(format!("Generator omitted summary field '{n}'"))
                            })
                    })
                    .collect()
            })
            .collect::<Result<_, _>>()?;
        Ok(Rows {
            columns: self.columns(),
            rows,
        })
    }
    fn columns(&self) -> Vec<Column> {
        self.names.iter().map(|n| Column::summary(n)).collect()
    }
}

// Every i64 input fits in the running i128 total, even for usize::MAX
// records. Only fractional and larger inputs need arbitrary precision.
#[derive(Debug, Clone, Default)]
struct Total {
    integers: i128,
    units: BigInt,
}
impl Total {
    fn add(&mut self, n: f64) {
        if n.fract() == 0.0 && n.abs() < i64::MAX as f64 {
            self.integers += n as i128;
            return;
        }
        // Count units of 2^-1074, the smallest positive binary64 value.
        let (mantissa, exp, sign) = num_traits::Float::integer_decode(n);
        self.units += (BigInt::from(mantissa) * sign) << (exp + 1074).max(0) as usize
            >> (-1074 - exp).max(0) as usize;
    }
    fn finish(self, divisor: usize) -> Result<Value, Error> {
        if self.units == BigInt::default() && divisor == 1 {
            return Ok(Value::Number(self.integers as f64));
        }
        let total = self.units + (BigInt::from(self.integers) << 1074usize);
        BigRational::new_raw(total, BigInt::from(divisor) << 1074usize)
            .to_f64()
            .filter(|n| n.is_finite())
            .map(|n| Value::Number(if n == 0.0 { 0.0 } else { n }))
            .ok_or_else(|| Error::new("Aggregate overflow"))
    }
}

#[derive(Debug, Clone)]
enum State {
    Count(usize),
    Extreme {
        index: usize,
        direction: Direction,
        best: Option<Value>,
    },
    Numeric {
        index: usize,
        total: Total,
        divisor: Option<usize>,
    },
}
impl State {
    fn new(op: &Aggregate, index: usize) -> Self {
        match op {
            Aggregate::Count | Aggregate::CountAs(_) => Self::Count(0),
            Aggregate::Min(_) | Aggregate::Max(_) => Self::Extreme {
                index,
                direction: if matches!(op, Aggregate::Min(_)) {
                    Direction::Asc
                } else {
                    Direction::Desc
                },
                best: None,
            },
            Aggregate::Sum(_) | Aggregate::Avg(_) => Self::Numeric {
                index,
                total: Total::default(),
                divisor: matches!(op, Aggregate::Avg(_)).then_some(0),
            },
        }
    }
    fn update(&mut self, values: &[Value], paths: &[String]) -> Result<(), Error> {
        match self {
            Self::Count(count) => *count += 1,
            Self::Extreme {
                index,
                direction,
                best,
            } => {
                let value = &values[*index];
                if value == &Value::Null {
                    return Ok(());
                }
                if matches!(value, Value::Object(_) | Value::Array(_))
                    || matches!(value,Value::Number(n) if !n.is_finite())
                {
                    let op = if *direction == Direction::Asc {
                        "min"
                    } else {
                        "max"
                    };
                    return Err(Error::new(format!(
                        "{op} of '{}' requires scalar values",
                        paths[*index]
                    )));
                }
                if best.as_ref().is_none_or(|old| {
                    compare(Some(value), Some(old), *direction)
                        .then_with(|| {
                            if value == old {
                                std::cmp::Ordering::Equal
                            } else {
                                compare_str(&value.to_json(), &old.to_json())
                            }
                        })
                        .is_lt()
                }) {
                    *best = Some(canonical(value.clone()));
                }
            }
            Self::Numeric {
                index,
                total,
                divisor,
            } => {
                match &values[*index] {
                    Value::Null => return Ok(()),
                    Value::Number(n) if n.is_finite() => total.add(*n),
                    _ => {
                        let op = if divisor.is_some() { "avg" } else { "sum" };
                        return Err(Error::new(format!(
                            "{op} of '{}' requires numeric values",
                            paths[*index]
                        )));
                    }
                }
                if let Some(n) = divisor {
                    *n += 1;
                }
            }
        }
        Ok(())
    }
    fn finish(self) -> Result<Value, Error> {
        match self {
            Self::Count(n) => Ok(Value::Number(n as f64)),
            Self::Extreme { best, .. } => Ok(best.unwrap_or(Value::Null)),
            Self::Numeric {
                divisor: Some(0), ..
            } => Ok(Value::Null),
            Self::Numeric { total, divisor, .. } => total.finish(divisor.unwrap_or(1)),
        }
    }
}

fn canonical(mut value: Value) -> Value {
    match &mut value {
        Value::Number(n) if *n == 0.0 => *n = 0.0,
        Value::Object(fields) => {
            fields.sort_by(|a, b| compare_str(&a.0, &b.0));
            for (_, v) in fields {
                *v = canonical(std::mem::replace(v, Value::Null));
            }
        }
        Value::Array(items) => {
            for item in items {
                *item = canonical(std::mem::replace(item, Value::Null));
            }
        }
        _ => {}
    }
    value
}

type Row = Vec<Option<Value>>;
pub(crate) struct Groups<'a> {
    plan: &'a Summary,
    states: HashMap<String, (Row, Vec<State>)>,
    global: Option<Vec<State>>,
    values: Vec<Value>,
    key: String,
}

impl Groups<'_> {
    pub fn global_count(&mut self) -> Option<&mut usize> {
        match self.global.as_deref_mut() {
            Some([State::Count(count)]) => Some(count),
            _ => None,
        }
    }
    pub fn push(&mut self, value: impl Fn(usize) -> Option<Value>) -> Result<(), Error> {
        let plan = self.plan;
        self.values.clear();
        self.values
            .extend((0..plan.paths.len()).map(|i| value(i).unwrap_or(Value::Null)));
        let states = if let Some(global) = &mut self.global {
            global
        } else {
            let keys = &self.values[..plan.keys];
            write_group_key(&mut self.key, keys.iter().map(Some));
            if let Some((_, states)) = self.states.get_mut(&self.key) {
                states
            } else {
                let row = keys.iter().cloned().map(canonical).map(Some).collect();
                &mut self
                    .states
                    .entry(self.key.clone())
                    .or_insert((row, plan.aggregates.clone()))
                    .1
            }
        };
        for state in states {
            state.update(&self.values, &plan.paths)?;
        }
        Ok(())
    }
    pub fn finish(self) -> Result<Rows, Error> {
        let plan = self.plan;
        let mut rows = vec![];
        let global = self.global.map(|states| (String::new(), (vec![], states)));
        for (key, (mut row, states)) in self.states.into_iter().chain(global) {
            for state in states {
                row.push(Some(state.finish()?));
            }
            if plan
                .having
                .iter()
                .all(|c| c.matches(&|i, t| t.matches(row[i].as_ref())))
            {
                rows.push((key, row))
            }
        }
        rows.sort_unstable_by(|(ka, a), (kb, b)| {
            plan.sort
                .iter()
                .map(|&(i, d)| compare(a[i].as_ref(), b[i].as_ref(), d))
                .find(|o| o.is_ne())
                .unwrap_or_else(|| compare_str(ka, kb))
        });
        Ok(Rows {
            columns: plan.columns(),
            rows: rows
                .into_iter()
                .skip(plan.offset)
                .take(plan.limit)
                .map(|(_, row)| row)
                .collect(),
        })
    }
}
