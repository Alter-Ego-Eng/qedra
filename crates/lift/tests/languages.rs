//! What the structure lift finds in a small program of each language: its
//! modules, classes, functions, methods and attributes, and what each uses.
//! The sources are written to show every construct the lift reads; the
//! expectations are what the lift gives today (a characterisation, step 65):
//! a change that moves one is looked at, not hidden.

use std::path::Path;

use qed_lift::{Graph, Kind};

fn lift(files: &[(&str, &str)]) -> Graph {
    let sources: Vec<(String, String)> = files
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    Graph::from_sources(Path::new("/nonexistent"), &sources)
}

/// Every concept as `kind id` for one file, by where it starts, then by name.
fn found(g: &Graph, file: &str) -> Vec<String> {
    let mut all: Vec<(u32, String, String)> = g
        .in_file(file)
        .map(|c| (c.start, c.id.clone(), format!("{:?} {}", c.kind, c.id)))
        .collect();
    all.sort();
    all.into_iter().map(|(_, _, s)| s).collect()
}

const RUST: &str = "use std::collections::BTreeMap;

/// A shop.
pub struct Shop {
    pub items: BTreeMap<String, u32>,
    open: bool,
}

pub enum Mood {
    Calm,
    Busy,
}

impl Shop {
    pub fn new() -> Shop {
        Shop { items: BTreeMap::new(), open: false }
    }

    pub fn stock(&mut self, name: &str) {
        helper(name);
    }
}

fn helper(name: &str) -> usize {
    name.len()
}

#[test]
fn stocks() {
    let mut s = Shop::new();
    s.stock(\"a\");
}
";

const TS: &str = "import { Base } from './base';

export interface Shape { area(): number }

export class Circle extends Base {
  radius: number = 1;
  area(): number { return this.radius * this.radius * 3; }
  static unit(): Circle { return new Circle(); }
}

export function describe(s: Shape): string {
  return String(s.area());
}

export const double = (x: number) => x * 2;
";

const GO: &str = "package shop

import \"fmt\"

type Shop struct {
	Name  string
	items map[string]int
}

type Namer interface {
	Label() string
}

func New(name string) *Shop {
	return &Shop{Name: name}
}

func (s *Shop) Label() string {
	return fmt.Sprint(s.Name)
}

func helper() {}
";

const JAVA: &str = "package shop;

import java.util.List;

public class Shop extends Base implements Namer {
    private int count;
    public static final int LIMIT = 5;

    public Shop() { }

    public int total(List<Integer> xs) {
        return helper(xs.size());
    }

    private int helper(int n) { return n + count; }
}

interface Namer { String label(); }

enum Mood { CALM, BUSY }
";

const C: &str = "#include <stdio.h>
#include \"shop.h\"

struct shop { int count; char *name; };

enum mood { CALM, BUSY };

static int helper(int n) { return n + 1; }

int total(struct shop *s) {
    return helper(s->count);
}

typedef struct shop shop_t;
";

const CPP: &str = "#include <vector>
namespace store {

class Shop : public Base {
public:
    Shop() {}
    int total(const std::vector<int>& xs) const;
private:
    int count_;
};

int Shop::total(const std::vector<int>& xs) const { return helper(xs.size()); }

int helper(int n) { return n; }

}
";

fn deps(g: &Graph, id: &str) -> Vec<String> {
    g.concepts[id].depends.iter().cloned().collect()
}

#[test]
fn rust_modules_types_methods_functions_and_tests() {
    let g = lift(&[("shop.rs", RUST)]);
    assert_eq!(
        found(&g, "shop.rs"),
        [
            "Module crate.shop",
            "Class crate.shop.Shop",
            "Class crate.shop.Mood",
            "Method crate.shop.Shop.new",
            "Method crate.shop.Shop.stock",
            "Function crate.shop.helper",
            "Function crate.shop.stocks",
        ]
    );
    assert!(g.concepts["crate.shop.Shop"].public);
    assert!(!g.concepts["crate.shop.helper"].public);
    assert_eq!(g.concepts["crate.shop.Shop"].signature, "struct Shop");
    assert_eq!(g.concepts["crate.shop.Mood"].signature, "enum Mood");
    assert_eq!(
        g.concepts["crate.shop.Shop.stock"].signature,
        "fn stock(&mut self, name: &str)"
    );
    // A call is a dependency, and a test is told by its attribute.
    assert_eq!(deps(&g, "crate.shop.Shop.stock"), ["crate.shop.helper"]);
    assert!(g.is_test("crate.shop.stocks"));
    assert!(!g.is_test("crate.shop.helper"));
    assert_eq!(
        deps(&g, "crate.shop.stocks"),
        ["crate.shop.Shop", "crate.shop.Shop.new"]
    );
    // A line is told back to what is there.
    assert_eq!(
        g.at("shop.rs", 20).map(|c| c.id.as_str()),
        Some("crate.shop.Shop.stock")
    );
}

#[test]
fn typescript_interfaces_classes_attributes_and_functions() {
    let g = lift(&[("shape.ts", TS)]);
    assert_eq!(
        found(&g, "shape.ts"),
        [
            "Module shape",
            "Class shape.Shape",
            "Class shape.Circle",
            "Attribute shape.Circle.radius",
            "Method shape.Circle.area",
            "Method shape.Circle.unit",
            "Function shape.describe",
            "Function shape.double",
        ]
    );
    assert_eq!(g.concepts["shape.Circle"].bases, ["Base"]);
    assert_eq!(g.concepts["shape.Shape"].signature, "interface Shape");
    assert_eq!(deps(&g, "shape.Circle.area"), ["shape.Circle.radius"]);
    assert_eq!(deps(&g, "shape.describe"), ["shape.Shape"]);
}

#[test]
fn go_types_interfaces_methods_and_exports() {
    let g = lift(&[("shop.go", GO)]);
    assert_eq!(
        found(&g, "shop.go"),
        [
            "Module main",
            "Class main.Shop",
            "Class main.Namer",
            "Method main.Namer.Label",
            "Function main.New",
            "Method main.Shop.Label",
            "Function main.helper",
        ]
    );
    // An upper-case name is exported, a lower-case one is not.
    assert!(g.concepts["main.New"].public);
    assert!(!g.concepts["main.helper"].public);
    assert_eq!(deps(&g, "main.New"), ["main.Shop"]);
    assert_eq!(deps(&g, "main.Shop.Label"), ["<fmt>"]);
    assert_eq!(g.concepts["<fmt>"].kind, Kind::External);
}

#[test]
fn java_classes_fields_methods_interfaces_and_enums() {
    let g = lift(&[("Shop.java", JAVA)]);
    assert_eq!(
        found(&g, "Shop.java"),
        [
            "Module shop",
            "Class shop.Shop",
            "Attribute shop.Shop.count",
            "Attribute shop.Shop.LIMIT",
            "Method shop.Shop.Shop",
            "Method shop.Shop.total",
            "Method shop.Shop.helper",
            "Class shop.Namer",
            "Method shop.Namer.label",
            "Class shop.Mood",
            "Attribute shop.Mood.BUSY",
            "Attribute shop.Mood.CALM",
        ]
    );
    assert_eq!(g.concepts["shop.Shop"].bases, ["Base", "Namer"]);
    assert!(!g.concepts["shop.Shop.count"].public);
    assert!(g.concepts["shop.Shop.LIMIT"].public);
    assert!(!g.concepts["shop.Shop.helper"].public);
    assert!(deps(&g, "shop.Shop.total").contains(&"shop.Shop.helper".to_string()));
    assert_eq!(deps(&g, "shop.Shop.helper"), ["shop.Shop.count"]);
    assert_eq!(deps(&g, "shop.Shop"), ["shop.Namer"]);
}

#[test]
fn c_structures_enumerations_functions_and_typedefs() {
    let g = lift(&[("shop.c", C)]);
    assert_eq!(
        found(&g, "shop.c"),
        [
            "Module shop",
            "Class shop.shop",
            "Attribute shop.BUSY",
            "Attribute shop.CALM",
            "Class shop.mood",
            "Function shop.helper",
            "Function shop.total",
            "Class shop.shop_t",
        ]
    );
    // A `static` function is not visible outside its file.
    assert!(!g.concepts["shop.helper"].public);
    assert!(g.concepts["shop.total"].public);
    assert_eq!(deps(&g, "shop.total"), ["shop.helper", "shop.shop"]);
    assert_eq!(deps(&g, "shop.shop_t"), ["shop.shop"]);
    assert_eq!(deps(&g, "shop.mood"), ["shop.BUSY", "shop.CALM"]);
}

#[test]
fn cpp_namespaces_classes_members_and_out_of_line_methods() {
    let g = lift(&[("shop.cpp", CPP)]);
    assert_eq!(
        found(&g, "shop.cpp"),
        [
            "Module shop",
            "Module shop.store",
            "Class shop.store.Shop",
            "Method shop.store.Shop.Shop",
            "Attribute shop.store.Shop.count_",
            "Method shop.store.Shop.total",
            "Function shop.store.helper",
        ]
    );
    assert_eq!(g.concepts["shop.store.Shop"].bases, ["Base"]);
    assert!(!g.concepts["shop.store.Shop.count_"].public);
    // The definition outside the class is the method of the class.
    assert!(deps(&g, "shop.store.Shop.total").contains(&"shop.store.helper".to_string()));
}

#[test]
fn a_program_of_several_languages_lifts_each_file_by_its_extension() {
    let g = lift(&[("shop.rs", RUST), ("shop.go", GO), ("shop.c", C)]);
    assert!(g.concepts.contains_key("crate.shop.Shop"));
    assert!(g.concepts.contains_key("main.Shop"));
    assert!(g.concepts.contains_key("shop.total"));
    // The same graph, lifted twice, is the same bytes.
    let again = lift(&[("shop.rs", RUST), ("shop.go", GO), ("shop.c", C)]);
    assert_eq!(g.to_json(), again.to_json());
}

#[test]
fn a_file_of_no_known_language_adds_nothing() {
    let g = lift(&[("README.md", "# nothing\n")]);
    assert!(g.concepts.is_empty());
}
