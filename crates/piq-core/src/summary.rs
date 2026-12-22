use crate::conditions::Stage;
use crate::group::group_key;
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
    Min(String),
    Max(String),
    Sum(String),
    Avg(String),
}

impl Aggregate {
    fn parts(&self) -> (&str, Option<&str>) {
        match self {
            Self::Count => ("count", None),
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
    aggregates: Vec<(Aggregate, usize)>,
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
            let index = paths.len();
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
                paths.push(path.to_owned());
                let last = field.rsplit('.').next().unwrap();
                match alias {
                    Some(a) => a.to_owned(),
                    None if op.is_empty() => last.to_owned(),
                    None => format!("{op}_{last}"),
                }
            } else {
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
            aggregates.push((agg.clone(), add(op, path)?));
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
        let mut groups = Groups {
            plan: self,
            states: HashMap::new(),
        };
        if self.keys == 0 {
            groups.state(vec![]);
        }
        groups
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

#[derive(Default)]
struct State {
    count: usize,
    extreme: Option<Value>,
    total: BigInt,
}
impl State {
    fn update(&mut self, op: &Aggregate, value: Value) -> Result<(), Error> {
        if value == Value::Null {
            return Ok(());
        }
        let (function, input) = op.parts();
        let path = crate::split_alias(input.unwrap_or_default()).1;
        self.count += 1;
        match op {
            Aggregate::Min(_) | Aggregate::Max(_) => {
                if matches!(value, Value::Object(_) | Value::Array(_)) {
                    return Err(Error::new(format!(
                        "{function} of '{path}' requires scalar values"
                    )));
                }
                let direction = if matches!(op, Aggregate::Min(_)) {
                    Direction::Asc
                } else {
                    Direction::Desc
                };
                if compare(Some(&value), self.extreme.as_ref(), direction)
                    .then_with(|| {
                        compare_str(&value.to_json(), &self.extreme.as_ref().unwrap().to_json())
                    })
                    .is_lt()
                {
                    self.extreme = Some(value)
                }
            }
            Aggregate::Avg(_) | Aggregate::Sum(_) => {
                let Value::Number(n) = value else {
                    return Err(Error::new(format!(
                        "{function} of '{path}' requires numeric values"
                    )));
                };
                if !n.is_finite() {
                    return Err(Error::new("Expected a finite number"));
                }
                // Count units of the smallest subnormal (2^-1074). Integer addition is
                // exact even if parallel reads complete in a different order.
                let (mantissa, exp, sign) = num_traits::Float::integer_decode(n);
                self.total += (BigInt::from(mantissa) * sign) << (exp + 1074).max(0) as usize
                    >> (-1074 - exp).max(0) as usize;
            }
            Aggregate::Count => {}
        }
        Ok(())
    }
    fn finish(self, op: &Aggregate) -> Result<Value, Error> {
        match op {
            Aggregate::Count => Ok(Value::Number(self.count as f64)),
            Aggregate::Min(_) | Aggregate::Max(_) => Ok(self.extreme.unwrap_or(Value::Null)),
            Aggregate::Avg(_) if self.count == 0 => Ok(Value::Null),
            _ => {
                let divisor = if matches!(op, Aggregate::Avg(_)) {
                    self.count
                } else {
                    1
                };
                let n =
                    BigRational::new_raw(self.total, BigInt::from(divisor) << 1074usize).to_f64();
                n.filter(|n| n.is_finite())
                    .map(Value::Number)
                    .ok_or_else(|| Error::new("Aggregate overflow"))
            }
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
}
impl Groups<'_> {
    fn state(&mut self, keys: Row) -> &mut Vec<State> {
        let key = group_key(keys.iter().map(Option::as_ref));
        let count = self.plan.aggregates.len();
        &mut self
            .states
            .entry(key)
            .or_insert_with(|| (keys, (0..count).map(|_| State::default()).collect()))
            .1
    }
    pub fn push(&mut self, value: impl Fn(usize) -> Option<Value>) -> Result<(), Error> {
        let plan = self.plan;
        let keys = (0..plan.keys)
            .map(|i| Some(canonical(value(i).unwrap_or(Value::Null))))
            .collect();
        for (state, (op, i)) in self.state(keys).iter_mut().zip(&plan.aggregates) {
            if matches!(op, Aggregate::Count) {
                state.count += 1
            } else if let Some(v) = value(*i) {
                state.update(op, canonical(v))?
            }
        }
        Ok(())
    }
    pub fn finish(self) -> Result<Rows, Error> {
        let plan = self.plan;
        let mut rows = vec![];
        for (key, (mut row, states)) in self.states {
            for (state, (op, _)) in states.into_iter().zip(&plan.aggregates) {
                row.push(Some(state.finish(op)?));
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
