use super::value::{QueryResult, Value};

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ResultView {
    Grid(QueryResult),
    Scalar(Value),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
    Document(String),
    Text(String),
}
