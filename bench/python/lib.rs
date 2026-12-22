use piq_core::{Collection, Keys, Plan, Query, RecordPlan, Rows, Value};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use std::path::Path;

fn convert(py: Python<'_>, rows: Rows) -> PyResult<Bound<'_, PyList>> {
    let out = PyList::empty(py);
    for row in rows.entries(Keys::Path) {
        let dict = PyDict::new(py);
        for (name, value) in row {
            if let Some(Value::String(text)) = value {
                dict.set_item(name, text)?;
            } else {
                panic!("expected a string");
            }
        }
        out.append(dict)?;
    }
    Ok(out)
}

#[pyfunction]
fn files<'py>(
    py: Python<'py>,
    root: String,
    base: String,
    pattern: String,
    select: Vec<String>,
) -> PyResult<Bound<'py, PyList>> {
    let rows = py.detach(|| {
        let query = Query::select(select);
        query.check_selection(Keys::Path).unwrap();
        let collection = Collection::new(base, pattern);
        Plan::new(Path::new(&root), &collection, &query)
            .unwrap()
            .run()
            .unwrap()
    });
    convert(py, rows)
}

fn plan(fields: &[String], select: Vec<String>) -> RecordPlan {
    let query = Query::select(select);
    query.check_selection(Keys::Path).unwrap();
    RecordPlan::new(fields, &query, false).unwrap()
}

#[pyfunction]
fn prepare(fields: Vec<String>, select: Vec<String>) -> (Vec<String>, Option<usize>) {
    let plan = plan(&fields, select);
    (plan.fields().to_vec(), plan.resolver_limit())
}

#[pyfunction]
fn records<'py>(
    py: Python<'py>,
    fields: Vec<String>,
    select: Vec<String>,
    data: &Bound<'py, PyList>,
) -> PyResult<Bound<'py, PyList>> {
    let plan = plan(&fields, select);
    let paths: Vec<_> = plan
        .fields()
        .iter()
        .map(|p| p.split_once('.').unwrap())
        .collect();
    let mut input = Vec::with_capacity(data.len());
    for record in data.iter() {
        let mut values = Vec::with_capacity(paths.len());
        for &(ns, field) in &paths {
            let value: String = record.get_item(ns)?.get_item(field)?.extract()?;
            values.push(Some(Value::String(value)));
        }
        input.push(values);
    }
    let rows = py.detach(|| plan.run_native(input).unwrap());
    convert(py, rows)
}

#[pymodule]
fn piqcompare(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(files, m)?)?;
    m.add_function(wrap_pyfunction!(prepare, m)?)?;
    m.add_function(wrap_pyfunction!(records, m)?)
}
