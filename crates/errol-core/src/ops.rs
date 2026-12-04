//! Model editing operations shared by the UI and tests.

use std::collections::{HashMap, HashSet};

use crate::dialect::Dialect;
use crate::geom::Point;
use crate::model::*;

/// Creates a reference (foreign key) from `child` to `parent`, migrating the
/// parent's primary key (or first unique key) columns into the child as FK
/// columns, like PowerDesigner does. Existing columns are reused when they
/// match by name. Returns the new reference id.
pub fn create_reference(d: &mut Diagram, child: Id, parent: Id, dialect: &dyn Dialect) -> Option<Id> {
    let parent_t = d.table(parent)?.clone();
    d.table(child)?;

    let base = format!("fk_{}_{}", d.table(child)?.name, parent_t.name);
    let name = unique_name(&base, |n| d.references.iter().any(|r| r.child == child && r.name.eq_ignore_ascii_case(n)));

    let joins = migrate_columns(d, child, &parent_t, None, dialect);
    let r = Reference {
        id: new_id(),
        name,
        comment: String::new(),
        parent,
        child,
        joins,
        on_delete: RefAction::NoAction,
        on_update: RefAction::NoAction,
        deferrable: false,
        waypoints: Vec::new(),
    };
    let id = r.id;
    d.references.push(r);
    Some(id)
}

/// Re-computes the joins of an existing reference from the parent's key,
/// creating child columns where needed.
pub fn rebuild_joins(d: &mut Diagram, reference: Id, dialect: &dyn Dialect) {
    let Some(r) = d.reference(reference) else { return };
    let (child, parent) = (r.child, r.parent);
    let Some(parent_t) = d.table(parent).cloned() else { return };
    let joins = migrate_columns(d, child, &parent_t, Some(reference), dialect);
    if let Some(r) = d.reference_mut(reference) {
        r.joins = joins;
    }
}

fn migrate_columns(
    d: &mut Diagram,
    child: Id,
    parent_t: &Table,
    rebuilt: Option<Id>,
    dialect: &dyn Dialect,
) -> Vec<Join> {
    // Columns already carrying another FK to the same parent are not reused.
    let mut used: HashSet<Id> = d
        .references
        .iter()
        .filter(|r| r.child == child && r.parent == parent_t.id && Some(r.id) != rebuilt)
        .flat_map(|r| r.joins.iter().map(|j| j.child_column))
        .collect();
    let key_cols: Vec<Id> = match &parent_t.primary_key {
        Some(k) if !k.columns.is_empty() => k.columns.clone(),
        _ => parent_t.unique_keys.first().map(|k| k.columns.clone()).unwrap_or_default(),
    };
    let self_ref = child == parent_t.id;
    let parent_name = parent_t.name.clone();
    let Some(child_t) = d.table_mut(child) else { return Vec::new() };
    let mut joins = Vec::new();

    for pc_id in key_cols {
        let Some(pc) = parent_t.column(pc_id) else { continue };
        // `rigs.id` → `rig_id`; the plural spelling (`rigs_id`) is still reused if present.
        let prefixed = format!("{}_{}", crate::naming::singular_table_name(&parent_name), pc.name);
        let prefixed_plural = format!("{}_{}", parent_name, pc.name);
        let is_prefixed = |c: &Column| c.name.eq_ignore_ascii_case(&prefixed) || c.name.eq_ignore_ascii_case(&prefixed_plural);
        let reusable = |c: &Column, t: &Table| {
            !(used.contains(&c.id) || (self_ref && c.id == pc.id)) && dialect.types_compatible(&pc.data_type, &c.data_type)
                && (is_prefixed(c) || (c.name.eq_ignore_ascii_case(&pc.name) && !t.is_pk_column(c.id)))
        };
        let existing = child_t
            .columns
            .iter()
            .find(|c| is_prefixed(c) && reusable(c, child_t))
            .or_else(|| child_t.columns.iter().find(|c| reusable(c, child_t)))
            .map(|c| c.id);
        let cc_id = match existing {
            Some(id) => id,
            None => {
                let taken = |n: &str| child_t.columns.iter().any(|c| c.name.eq_ignore_ascii_case(n));
                // A generic `id` is prefixed with the singular parent name (`customer_id`);
                // meaningful key names (`customer_code`) are kept as they are.
                let generic = pc.name.eq_ignore_ascii_case("id");
                let name = if !self_ref && !generic && !taken(&pc.name) {
                    pc.name.clone()
                } else {
                    unique_name(&prefixed, taken)
                };
                let mut col = Column::new(name, dialect.fk_column_type(&pc.data_type));
                col.mandatory = true;
                let id = col.id;
                child_t.columns.push(col);
                id
            }
        };
        used.insert(cc_id);
        joins.push(Join { parent_column: pc_id, child_column: cc_id });
    }
    joins
}

/// `base` if free, otherwise `base_2`, `base_3`…
pub fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}_{n}")).find(|n| !taken(n)).unwrap()
}

/// Deletes objects. Deleting a table also deletes the references attached to it.
/// FK columns of deleted references are kept (they are ordinary columns).
pub fn delete_objects(d: &mut Diagram, ids: &HashSet<Id>) {
    d.tables.retain(|t| !ids.contains(&t.id));
    let tables: HashSet<Id> = d.tables.iter().map(|t| t.id).collect();
    d.references
        .retain(|r| !ids.contains(&r.id) && tables.contains(&r.parent) && tables.contains(&r.child));
    d.shapes.retain(|s| !ids.contains(&s.id));
}

/// Removes a column from a table, along with every key/index element and
/// reference join that uses it. A reference whose last join goes away is
/// deleted: a foreign key cannot exist without columns. Returns the ids of the
/// deleted references.
pub fn remove_column(d: &mut Diagram, table: Id, column: Id) -> Vec<Id> {
    if let Some(t) = d.table_mut(table) {
        t.remove_column(column);
    }
    let mut emptied = Vec::new();
    for r in &mut d.references {
        let before = r.joins.len();
        if r.child == table {
            r.joins.retain(|j| j.child_column != column);
        }
        if r.parent == table {
            r.joins.retain(|j| j.parent_column != column);
        }
        if before > 0 && r.joins.is_empty() {
            emptied.push(r.id);
        }
    }
    d.references.retain(|r| !emptied.contains(&r.id));
    emptied
}

/// Copies the given objects into a standalone fragment (used by copy/paste and
/// duplicate). References are included only when both of their tables are.
pub fn extract(d: &Diagram, ids: &HashSet<Id>) -> Diagram {
    let tables: Vec<Table> = d.tables.iter().filter(|t| ids.contains(&t.id)).cloned().collect();
    let tids: HashSet<Id> = tables.iter().map(|t| t.id).collect();
    Diagram {
        tables,
        references: d
            .references
            .iter()
            .filter(|r| tids.contains(&r.parent) && tids.contains(&r.child))
            .cloned()
            .collect(),
        shapes: d.shapes.iter().filter(|s| ids.contains(&s.id)).cloned().collect(),
        ..Diagram::default()
    }
}

/// Pastes a fragment into `d`, giving every object fresh ids, offsetting it by
/// `offset` and renaming tables whose names are already in use. Returns the
/// ids of the new top-level objects.
pub fn paste(d: &mut Diagram, fragment: &Diagram, offset: Point) -> Vec<Id> {
    let mut map: HashMap<Id, Id> = HashMap::new();
    let mut remap = |id: Id| *map.entry(id).or_insert_with(new_id);
    let mut new_ids = Vec::new();
    // PK/UNIQUE constraints and indexes share a namespace: keep pasted names unique.
    let mut relation_names: HashSet<String> = d
        .tables
        .iter()
        .flat_map(|t| {
            t.primary_key.iter().chain(t.unique_keys.iter()).map(|k| k.name.to_ascii_lowercase())
                .chain(t.indexes.iter().map(|i| i.name.to_ascii_lowercase()))
        })
        .collect();
    let mut fresh_name = |name: &mut String| {
        if name.is_empty() {
            return;
        }
        let n = unique_name(name, |n| relation_names.contains(&n.to_ascii_lowercase()));
        relation_names.insert(n.to_ascii_lowercase());
        *name = n;
    };

    let mut tables = Vec::new();
    for t in &fragment.tables {
        let mut t = t.clone();
        t.id = remap(t.id);
        t.position = t.position.add(offset);
        let name = unique_name(&t.name, |n| {
            d.tables.iter().chain(tables.iter()).any(|o: &Table| o.name.eq_ignore_ascii_case(n) && o.schema == t.schema)
        });
        t.name = name;
        for c in &mut t.columns {
            c.id = remap(c.id);
        }
        for k in t.primary_key.iter_mut().chain(t.unique_keys.iter_mut()) {
            k.id = remap(k.id);
            fresh_name(&mut k.name);
            for c in &mut k.columns {
                *c = remap(*c);
            }
        }
        for i in &mut t.indexes {
            i.id = remap(i.id);
            fresh_name(&mut i.name);
            for ic in &mut i.columns {
                ic.column = ic.column.map(&mut remap);
            }
            for c in &mut i.include {
                *c = remap(*c);
            }
        }
        for ck in &mut t.checks {
            ck.id = remap(ck.id);
        }
        new_ids.push(t.id);
        tables.push(t);
    }
    for r in &fragment.references {
        let mut r = r.clone();
        r.id = remap(r.id);
        r.parent = remap(r.parent);
        r.child = remap(r.child);
        for j in &mut r.joins {
            j.parent_column = remap(j.parent_column);
            j.child_column = remap(j.child_column);
        }
        for p in &mut r.waypoints {
            *p = p.add(offset);
        }
        new_ids.push(r.id);
        d.references.push(r);
    }
    for s in &fragment.shapes {
        let mut s = s.clone();
        s.id = remap(s.id);
        s.rect = s.rect.translate(offset);
        new_ids.push(s.id);
        d.shapes.push(s);
    }
    d.tables.extend(tables);
    new_ids
}

/// Moves objects by `delta` (tables, shapes, and waypoints of references whose
/// two tables both move).
pub fn move_objects(d: &mut Diagram, ids: &HashSet<Id>, delta: Point) {
    for t in d.tables.iter_mut().filter(|t| ids.contains(&t.id)) {
        t.position = t.position.add(delta);
    }
    for s in d.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        s.rect = s.rect.translate(delta);
    }
    for r in d.references.iter_mut() {
        let both = ids.contains(&r.parent) && ids.contains(&r.child);
        if both || ids.contains(&r.id) {
            for p in &mut r.waypoints {
                *p = p.add(delta);
            }
        }
    }
}

/// Ids of the child columns that take part in a foreign key, per table.
pub fn fk_columns(d: &Diagram) -> HashMap<Id, HashSet<Id>> {
    let mut m: HashMap<Id, HashSet<Id>> = HashMap::new();
    for r in &d.references {
        m.entry(r.child).or_default().extend(r.joins.iter().map(|j| j.child_column));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect;

    fn table_with_pk(d: &mut Diagram, name: &str) -> Id {
        let pg = dialect::get("postgresql");
        let mut t = Table::new(name, Point::default());
        let c = Column::new("id", DataType::simple("bigserial"));
        let cid = c.id;
        t.columns.push(c);
        t.set_pk_column(cid, true);
        let _ = pg;
        let id = t.id;
        d.tables.push(t);
        id
    }

    #[test]
    fn reference_migrates_pk() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let customers = table_with_pk(&mut d, "customers");
        let orders = table_with_pk(&mut d, "orders");
        let r = create_reference(&mut d, orders, customers, pg).unwrap();
        let orders_t = d.table(orders).unwrap();
        assert_eq!(orders_t.columns.len(), 2);
        let fk = &orders_t.columns[1];
        assert_eq!(fk.name, "customer_id");
        assert_eq!(fk.data_type.name, "bigint");
        assert!(fk.mandatory);
        assert_eq!(d.reference(r).unwrap().joins.len(), 1);

        // A second reference reuses nothing (column already used): creates customer_id_2.
        let r2 = create_reference(&mut d, orders, customers, pg).unwrap();
        assert_eq!(d.reference(r2).unwrap().name, "fk_orders_customers_2");
        assert_eq!(d.table(orders).unwrap().columns[2].name, "customer_id_2");
    }

    #[test]
    fn reference_reuses_existing_column() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let customers = table_with_pk(&mut d, "customers");
        let orders = table_with_pk(&mut d, "orders");
        d.table_mut(orders).unwrap().columns.push(Column::new("customers_id", DataType::simple("bigint")));
        create_reference(&mut d, orders, customers, pg).unwrap();
        assert_eq!(d.table(orders).unwrap().columns.len(), 2);
    }

    #[test]
    fn self_reference() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let emp = table_with_pk(&mut d, "employee");
        create_reference(&mut d, emp, emp, pg).unwrap();
        assert_eq!(d.table(emp).unwrap().columns[1].name, "employee_id");
    }

    #[test]
    fn reuses_plural_column_name() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let rigs = table_with_pk(&mut d, "rigs");
        let wells = table_with_pk(&mut d, "wells");
        d.table_mut(wells).unwrap().columns.push(Column::new("rigs_id", DataType::simple("bigint")));
        create_reference(&mut d, wells, rigs, pg).unwrap();
        assert_eq!(d.table(wells).unwrap().columns.len(), 2);
    }

    #[test]
    fn removing_last_fk_column_deletes_reference() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let rigs = table_with_pk(&mut d, "rigs");
        let wells = table_with_pk(&mut d, "wells");
        let r = create_reference(&mut d, wells, rigs, pg).unwrap();
        let fk = d.reference(r).unwrap().joins[0].child_column;
        assert_eq!(d.table(wells).unwrap().column(fk).unwrap().name, "rig_id");
        assert_eq!(remove_column(&mut d, wells, fk), vec![r]);
        assert!(d.references.is_empty());
    }

    #[test]
    fn delete_cascades_references() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let a = table_with_pk(&mut d, "a");
        let b = table_with_pk(&mut d, "b");
        create_reference(&mut d, b, a, pg);
        delete_objects(&mut d, &HashSet::from([a]));
        assert!(d.references.is_empty());
        assert_eq!(d.tables.len(), 1);
    }

    #[test]
    fn paste_remaps_ids() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let a = table_with_pk(&mut d, "a");
        let b = table_with_pk(&mut d, "b");
        create_reference(&mut d, b, a, pg);
        let frag = extract(&d, &HashSet::from([a, b]));
        let ids = paste(&mut d, &frag, Point::new(20.0, 20.0));
        assert_eq!(ids.len(), 3);
        assert_eq!(d.tables.len(), 4);
        assert_eq!(d.tables[2].name, "a_2");
        let r = d.references.last().unwrap();
        let child = d.table(r.child).unwrap();
        assert!(child.column(r.joins[0].child_column).is_some());
        assert!(crate::check::check_model(&d, pg).iter().all(|i| i.severity != crate::check::Severity::Error));
    }
}
