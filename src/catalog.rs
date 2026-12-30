// SPDX-License-Identifier: GPL-2.0-only
// Copyright (c) 2026 KekkoTech Software
//
// catalog.rs: the products SPARK takes care of. They are in products.json: the
// published file counts, so a new product reaches everyone without a new SPARK.
// The copy built into the program is for when there is no network.

use crate::{Res, cache, net, ui};
use serde_json::Value;
use std::sync::OnceLock;

const BUILT_IN: &str = include_str!("../products.json");
const PUBLISHED: &str = "https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/products.json";

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Kind {
    /// "app": Electron application, with one package for each system.
    App,
    /// "crate": Rust crate, installed with cargo.
    Crate,
    /// This program. Not in the file: SPARK always knows itself.
    Spark,
}

#[derive(PartialEq, Debug)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Name on GitHub (the repository of the releases) or on crates.io.
    pub source: String,
}

pub fn products() -> &'static [Product] {
    static PRODUCTS: OnceLock<Vec<Product>> = OnceLock::new();
    PRODUCTS.get_or_init(|| {
        ui::spin("Reading the products", || cache::text("products.json", || net::quick(PUBLISHED)))
            .and_then(|text| read(&text))
            .unwrap_or_else(|_| built_in())
    })
}

/// Whether the network answers.
pub fn online() -> bool {
    net::quick(PUBLISHED).is_ok()
}

/// The products of this copy of the source, for `spark check`.
pub fn built_in() -> Vec<Product> {
    read(BUILT_IN).expect("the tests read products.json")
}

fn read(text: &str) -> Res<Vec<Product>> {
    let j: Value = serde_json::from_str(text).map_err(|e| format!("products.json: {e}"))?;
    let mut all = Vec::new();
    for entry in j.as_array().ok_or("products.json: a list is needed")? {
        if let Some(p) = product(entry)? {
            all.push(p);
        }
    }
    // Last: `spark update` replaces itself once it is done with the others.
    all.push(Product { id: "spark".into(), name: "SPARK".into(), kind: Kind::Spark, source: "SPARK".into() });
    Ok(all)
}

fn product(entry: &Value) -> Res<Option<Product>> {
    // These end up in paths and commands: only harmless characters.
    let field = |key: &str, others: &str| {
        let text = entry[key].as_str().unwrap_or_default();
        let fine = text.starts_with(|c: char| c.is_ascii_alphanumeric())
            && text.chars().all(|c| c.is_ascii_alphanumeric() || others.contains(c));
        if fine { Ok(text.to_string()) } else { Err(format!("products.json: missing or invalid \"{key}\" in {entry}")) }
    };
    let id = field("id", "-")?;
    if id != id.to_lowercase() || id == "spark" {
        return Err(format!("products.json: invalid id \"{id}\""));
    }
    let kind = match field("type", "-")?.as_str() {
        "app" => Kind::App,
        "crate" => Kind::Crate,
        // A type from the future: this SPARK skips it, the next one knows it.
        _ => return Ok(None),
    };
    let source = field("source", "-_.")?;
    if source.len() < 4 {
        return Err(format!("products.json: \"source\" of {id} is too short"));
    }
    Ok(Some(Product { id, name: field("name", " -")?, kind, source }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_json_is_valid() {
        let listed = serde_json::from_str::<Value>(BUILT_IN).unwrap().as_array().unwrap().len();
        let all = read(BUILT_IN).unwrap();
        // One more for SPARK, none skipped for a mistyped "type".
        assert_eq!(all.len(), listed + 1);
        let mut ids: Vec<_> = all.iter().map(|p| &p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "the same id twice");
    }

    #[test]
    fn refuses_dangerous_entries_and_skips_unknown_types() {
        let entry = |id: &str, kind: &str, source: &str| {
            read(&format!(r#"[{{"id":"{id}","name":"A B","type":"{kind}","source":"{source}"}}]"#))
        };
        assert_eq!(entry("new", "app", "New-Releases").unwrap()[0].name, "A B");
        assert_eq!(entry("new", "future", "New-Releases").unwrap().len(), 1);
        for id in ["../x", "", "-x", "a b", "Upper", "spark"] {
            assert!(entry(id, "app", "New-Releases").is_err(), "{id}");
        }
        assert!(entry("new", "app", "../other/repo").is_err());
        assert!(entry("new", "app", "a").is_err());
        assert!(read("{}").is_err());
    }
}
