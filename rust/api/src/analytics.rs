//! The numbers in the admin (roadmap V4), read by running the tracking
//! plan's own queries (docs/tracking.md): the page and the plan can't drift
//! apart, and each number comes with the definition written above its query.

use deadpool_postgres::GenericClient;
use serde_json::{json, Value};

pub const PLAN: &str = include_str!("../../../docs/tracking.md");

/// A number the plan defines: its section, its name, what it means, and its query.
#[derive(Clone, Debug)]
pub struct Number {
    pub section: String,
    pub title: String,
    pub definition: String,
    pub sql: String,
}

/// Every number with a query, in the plan's order. Its name is the bold
/// words its paragraph starts with, or the section's name; its definition,
/// that paragraph.
pub fn numbers() -> Vec<Number> {
    let text = &PLAN[PLAN.find("\n## The numbers").expect("the plan's numbers") + 1..];
    let mut out = Vec::new();
    let (mut section, mut para, mut ended) = (String::new(), Vec::<&str>::new(), false);
    let mut lines = text.lines().skip(1);
    while let Some(l) = lines.next() {
        if l.starts_with("## ") {
            break;
        }
        if let Some(s) = l.strip_prefix("### ") {
            (section, ended) = (s.trim().to_string(), false);
            para.clear();
        } else if l.trim() == "```sql" {
            let sql: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != "```").collect();
            let definition = para.join(" ");
            let title = definition.strip_prefix("**").and_then(|d| d.split("**").next()).map_or_else(|| section.clone(), str::to_string);
            out.push(Number { section: section.clone(), title, definition: definition.replace(['*', '`'], ""), sql: sql.join("\n") });
            para.clear();
        } else if l.trim().is_empty() {
            ended = !para.is_empty();
        } else {
            if ended {
                para.clear();
                ended = false;
            }
            para.push(l.trim());
        }
    }
    out
}

/// A number's rows, each in its query's column order.
pub async fn run(c: &impl GenericClient, n: &Number) -> Result<Value, String> {
    let sql = n.sql.trim().trim_end_matches(';');
    let columns: Vec<String> = c.prepare(sql).await.map_err(crate::db::said)?.columns().iter().map(|c| c.name().to_string()).collect();
    let rows = c.query(&format!("SELECT to_jsonb(q) FROM ({sql}) q"), &[]).await.map_err(crate::db::said)?;
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            let o: Value = r.get(0);
            Value::Array(columns.iter().map(|k| o[k].clone()).collect())
        })
        .collect();
    Ok(json!({ "section": n.section, "title": n.title, "definition": n.definition, "columns": columns, "rows": rows }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_is_a_number_with_a_name_and_a_definition() {
        let all = numbers();
        assert_eq!(all.len(), PLAN.matches("```sql\n").count(), "every query");
        for n in &all {
            assert!(!n.title.is_empty() && !n.section.is_empty() && n.definition.len() > 20 && n.sql.contains("SELECT"), "{n:?}");
            assert!(!n.definition.contains("**") && !n.title.contains('*'), "{n:?}");
        }
        let names: Vec<&str> = all.iter().map(|n| n.title.as_str()).collect();
        for want in ["Sign-ups", "The funnel", "Who stays", "Calls a day", "Monthly recurring revenue", "Errors by component"] {
            assert!(names.contains(&want), "{want} in {names:?}");
        }
        assert_eq!(all.iter().find(|n| n.title == "Sign-ups").unwrap().section, "The funnel");
    }
}
