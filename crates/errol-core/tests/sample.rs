//! End-to-end test: builds a realistic diagram through the public API, checks
//! it, and runs every export. Run with `ERROL_WRITE_EXAMPLE=1` to (re)write
//! `examples/ecommerce.errol.json`.

use errol_core::check::{check_model, Severity};
use errol_core::dialect::{self, SqlOptions};
use errol_core::geom::{Point, Rect};
use errol_core::*;

fn col(t: &mut Table, name: &str, dt: DataType, mandatory: bool) -> Id {
    let mut c = Column::new(name, dt);
    c.mandatory = mandatory;
    let id = c.id;
    t.columns.push(c);
    id
}

fn pk_table(d: &mut Diagram, name: &str, x: f32, y: f32, color: usize) -> (Id, Id) {
    let mut t = Table::new(name, Point::new(x, y));
    t.color = TABLE_PALETTE[color];
    let id_col = col(&mut t, "id", DataType::simple("bigint"), true);
    t.column_mut(id_col).unwrap().identity = Some(Identity::Always);
    t.set_pk_column(id_col, true);
    let id = t.id;
    d.tables.push(t);
    (id, id_col)
}

fn sample() -> Diagram {
    let pg = dialect::get("postgresql");
    let mut d = Diagram { name: "E-commerce".into(), ..Diagram::default() };
    d.display.show_cardinality = true;

    let (customers, _) = pk_table(&mut d, "customers", 40.0, 60.0, 0);
    {
        let t = d.table_mut(customers).unwrap();
        t.comment = "Registered customers".into();
        let email = col(t, "email", DataType::with_length("varchar", 255), true);
        col(t, "full_name", DataType::with_length("varchar", 120), true);
        let created = col(t, "created_at", DataType::simple("timestamptz"), true);
        t.column_mut(created).unwrap().default = Some("now()".into());
        let mut ak = Key::new("ak_customers_email");
        ak.columns.push(email);
        t.unique_keys.push(ak);
    }

    let (addresses, _) = pk_table(&mut d, "addresses", 40.0, 300.0, 0);
    {
        let t = d.table_mut(addresses).unwrap();
        col(t, "street", DataType::with_length("varchar", 200), true);
        col(t, "city", DataType::with_length("varchar", 100), true);
        col(t, "country_code", DataType::with_length("char", 2), true);
    }
    let r = ops::create_reference(&mut d, addresses, customers, pg).unwrap();
    d.reference_mut(r).unwrap().on_delete = RefAction::Cascade;

    let (orders, _) = pk_table(&mut d, "orders", 420.0, 60.0, 2);
    {
        let t = d.table_mut(orders).unwrap();
        t.schema = "sales".into();
        let status = col(t, "status", DataType::simple("order_status"), true);
        let placed = col(t, "placed_at", DataType::simple("timestamptz"), true);
        col(t, "total", DataType::with_precision("numeric", 12, 2), true);
        t.checks.push(CheckConstraint { id: new_id(), name: "ck_orders_total".into(), expression: "total >= 0".into() });
        let mut idx = Index::new("ix_orders_status_placed");
        idx.columns.push(IndexColumn::column(status));
        idx.columns.push(IndexColumn { descending: true, ..IndexColumn::column(placed) });
        t.indexes.push(idx);
    }
    ops::create_reference(&mut d, orders, customers, pg).unwrap();
    // Optional shipping address: make the FK column nullable.
    let r = ops::create_reference(&mut d, orders, addresses, pg).unwrap();
    let fk_col = d.reference(r).unwrap().joins[0].child_column;
    d.table_mut(orders).unwrap().column_mut(fk_col).unwrap().mandatory = false;
    d.reference_mut(r).unwrap().on_delete = RefAction::SetNull;

    let (products, _) = pk_table(&mut d, "products", 820.0, 60.0, 1);
    {
        let t = d.table_mut(products).unwrap();
        t.schema = "catalog".into();
        let sku = col(t, "sku", DataType::with_length("varchar", 40), true);
        let name = col(t, "name", DataType::with_length("varchar", 200), true);
        col(t, "price", DataType::with_precision("numeric", 10, 2), true);
        let mut tags = DataType::simple("text");
        tags.array = true;
        let tags = col(t, "tags", tags, false);
        col(t, "attributes", DataType::simple("jsonb"), false);
        let mut ak = Key::new("ak_products_sku");
        ak.columns.push(sku);
        t.unique_keys.push(ak);
        let mut gin = Index::new("ix_products_tags");
        gin.method = "gin".into();
        gin.columns.push(IndexColumn::column(tags));
        t.indexes.push(gin);
        let mut expr = Index::new("ix_products_lower_name");
        expr.columns.push(IndexColumn { column: None, expression: Some("lower(name)".into()), descending: false });
        let _ = name;
        t.indexes.push(expr);
    }

    // order_items: identifying relationship (composite PK made of both FKs).
    let mut items = Table::new("order_items", Point::new(620.0, 340.0));
    items.schema = "sales".into();
    items.color = TABLE_PALETTE[2];
    let items_id = items.id;
    d.tables.push(items);
    let r1 = ops::create_reference(&mut d, items_id, orders, pg).unwrap();
    d.reference_mut(r1).unwrap().on_delete = RefAction::Cascade;
    let r2 = ops::create_reference(&mut d, items_id, products, pg).unwrap();
    {
        let c1 = d.reference(r1).unwrap().joins[0].child_column;
        let c2 = d.reference(r2).unwrap().joins[0].child_column;
        let t = d.table_mut(items_id).unwrap();
        t.set_pk_column(c1, true);
        t.set_pk_column(c2, true);
        col(t, "quantity", DataType::simple("integer"), true);
        col(t, "unit_price", DataType::with_precision("numeric", 10, 2), true);
        t.checks.push(CheckConstraint { id: new_id(), name: "ck_items_qty".into(), expression: "quantity > 0".into() });
    }

    // One-to-one: customer profile shares the customer's key.
    let mut profile = Table::new("customer_profiles", Point::new(-300.0, 60.0));
    profile.color = TABLE_PALETTE[4];
    let profile_id = profile.id;
    d.tables.push(profile);
    let r = ops::create_reference(&mut d, profile_id, customers, pg).unwrap();
    {
        let c = d.reference(r).unwrap().joins[0].child_column;
        let t = d.table_mut(profile_id).unwrap();
        t.set_pk_column(c, true);
        col(t, "bio", DataType::simple("text"), false);
        col(t, "avatar", DataType::simple("bytea"), false);
    }

    // Self reference.
    let (employees, _) = pk_table(&mut d, "employees", 1000.0, 380.0, 6);
    col(d.table_mut(employees).unwrap(), "name", DataType::with_length("varchar", 120), true);
    let r = ops::create_reference(&mut d, employees, employees, pg).unwrap();
    let mgr = d.reference(r).unwrap().joins[0].child_column;
    d.table_mut(employees).unwrap().column_mut(mgr).unwrap().mandatory = false;
    d.table_mut(employees).unwrap().column_mut(mgr).unwrap().name = "manager_id".into();

    let mut note = Shape::new(ShapeKind::Note, Rect::new(40.0, 520.0, 300.0, 70.0));
    note.text = "order_status is an enum type:\nCREATE TYPE order_status AS ENUM\n  ('new','paid','shipped');".into();
    d.shapes.push(note);
    let mut area = Shape::new(ShapeKind::RoundedRectangle, Rect::new(395.0, 20.0, 400.0, 420.0));
    area.fill = Color::rgb(0xfb, 0xf1, 0xe4);
    area.stroke = Color::rgb(0xd9, 0xb8, 0x8a);
    d.shapes.push(area);
    let mut label = Shape::new(ShapeKind::Text, Rect::new(400.0, 22.0, 120.0, 24.0));
    label.text = "Sales".into();
    label.text_color = Color::rgb(0x9a, 0x6a, 0x2a);
    label.font_size = 14.0;
    d.shapes.push(label);
    d
}

#[test]
fn sample_diagram_end_to_end() {
    let d = sample();
    let pg = dialect::get(&d.dbms);

    let issues = check_model(&d, pg);
    let errors: Vec<_> = issues.iter().filter(|i| i.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:#?}");
    // The enum type is user-defined: reported as a warning only.
    assert!(issues.iter().any(|i| i.message.contains("order_status")));

    let sql = pg.generate_script(&d, &SqlOptions { drop_tables: true, ..Default::default() });
    for needle in [
        "CREATE SCHEMA IF NOT EXISTS catalog;",
        "CREATE SCHEMA IF NOT EXISTS sales;",
        "id bigint GENERATED ALWAYS AS IDENTITY NOT NULL",
        "CONSTRAINT pk_customers PRIMARY KEY (id)",
        "CONSTRAINT ak_customers_email UNIQUE (email)",
        "created_at timestamptz DEFAULT now() NOT NULL",
        "CONSTRAINT pk_order_items PRIMARY KEY (order_id, product_id)",
        "CREATE INDEX ix_orders_status_placed ON sales.orders (status, placed_at DESC);",
        "CREATE INDEX ix_products_tags ON catalog.products USING gin (tags);",
        "CREATE INDEX ix_products_lower_name ON catalog.products ((lower(name)));",
        "tags text[]",
        "CONSTRAINT ck_orders_total CHECK (total >= 0)",
        "REFERENCES customers (id)\n    ON DELETE CASCADE;",
        "FOREIGN KEY (manager_id)\n    REFERENCES employees (id);",
        "COMMENT ON TABLE customers IS 'Registered customers';",
        "DROP TABLE IF EXISTS sales.orders CASCADE;",
    ] {
        assert!(sql.contains(needle), "missing `{needle}` in:\n{sql}");
    }

    // Cardinalities derived from the physical model.
    let card = |name: &str| {
        let r = d.references.iter().find(|r| r.name == name).unwrap();
        r.cardinality(&d)
    };
    assert!(card("fk_customer_profiles_customers").one_to_one);
    assert!(card("fk_orders_customers").mandatory);
    assert!(!card("fk_orders_addresses").mandatory);

    let svg = export::svg::to_svg(&d);
    assert!(svg.starts_with("<svg") && svg.contains("order_items"));
    let png = export::png::to_png(&d, 1.0).unwrap();
    assert_eq!(&png[1..4], b"PNG");

    let json = io::to_json(&d);
    assert_eq!(io::from_json(&json).unwrap(), d);

    if std::env::var_os("ERROL_WRITE_EXAMPLE").is_some() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        std::fs::write(root.join("ecommerce.errol.json"), json).unwrap();
        std::fs::write(root.join("ecommerce.sql"), sql).unwrap();
        std::fs::write(root.join("ecommerce.svg"), svg).unwrap();
        std::fs::write(root.join("ecommerce.png"), export::png::to_png(&d, 2.0).unwrap()).unwrap();
    }
}

#[test]
fn sql_for_a_selection() {
    let d = sample();
    let pg = dialect::get("postgresql");
    let id_of_table = |n: &str| d.tables.iter().find(|t| t.name == n).unwrap().id;
    let id_of_ref = |n: &str| d.references.iter().find(|r| r.name == n).unwrap().id;
    // Two tables and the reference between them, plus a reference whose
    // tables are not selected (an FK added to existing tables).
    let scope = [id_of_table("orders"), id_of_table("order_items"), id_of_ref("fk_order_items_orders"), id_of_ref("fk_addresses_customers")];
    let o = SqlOptions { drop_tables: true, scope: Some(scope.into_iter().collect()), ..Default::default() };
    let sql = pg.generate_script(&d, &o);
    assert!(sql.contains("-- Scope   : selection (2 tables, 2 references)"), "{sql}");
    assert!(sql.contains("CREATE TABLE sales.orders"), "{sql}");
    assert!(sql.contains("CREATE TABLE sales.order_items"), "{sql}");
    assert!(sql.contains("DROP TABLE IF EXISTS sales.orders"), "{sql}");
    assert!(!sql.contains("CREATE TABLE customers"), "{sql}");
    assert!(!sql.contains("DROP TABLE IF EXISTS customers"), "{sql}");
    assert!(!sql.contains("CREATE SCHEMA IF NOT EXISTS catalog"), "{sql}");
    assert!(sql.contains("fk_order_items_orders FOREIGN KEY"), "{sql}");
    assert!(sql.contains("fk_addresses_customers FOREIGN KEY"), "{sql}");
    assert!(!sql.contains("fk_orders_customers"), "{sql}");
    assert!(!sql.contains("fk_order_items_products"), "{sql}");
}
