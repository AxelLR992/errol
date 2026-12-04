//! Selective revert: remembers the original state of the objects an editor
//! (e.g. a property sheet) changed, so that "Cancel" undoes exactly those
//! changes and nothing that was done elsewhere in the meantime.

use std::collections::HashMap;

use crate::model::{Diagram, DisplayOptions, Id, Reference, Shape, Table};

/// Diagram-level properties (everything that is not an object list).
#[derive(Debug, Clone, PartialEq)]
struct Props {
    name: String,
    comment: String,
    dbms: String,
    display: DisplayOptions,
}

impl Props {
    fn of(d: &Diagram) -> Props {
        Props { name: d.name.clone(), comment: d.comment.clone(), dbms: d.dbms.clone(), display: d.display.clone() }
    }
}

/// Original state of an object: its index in its list and its value, or
/// `None` when the object did not exist.
type Original<T> = Option<(usize, T)>;

#[derive(Debug, Default)]
pub struct Revert {
    tables: HashMap<Id, Original<Table>>,
    references: HashMap<Id, Original<Reference>>,
    shapes: HashMap<Id, Original<Shape>>,
    props: Option<Props>,
}

fn record_list<T: Clone + PartialEq>(
    store: &mut HashMap<Id, Original<T>>,
    before: &[T],
    after: &[T],
    id_of: impl Fn(&T) -> Id,
) {
    if before == after {
        return;
    }
    let old: HashMap<Id, (usize, &T)> = before.iter().enumerate().map(|(i, x)| (id_of(x), (i, x))).collect();
    let new: HashMap<Id, &T> = after.iter().map(|x| (id_of(x), x)).collect();
    for (id, (i, x)) in &old {
        if new.get(id) != Some(x) {
            store.entry(*id).or_insert_with(|| Some((*i, (*x).clone())));
        }
    }
    for id in new.keys() {
        if !old.contains_key(id) {
            store.entry(*id).or_insert(None);
        }
    }
}

fn restore_list<T: Clone>(list: &mut Vec<T>, store: HashMap<Id, Original<T>>, id_of: impl Fn(&T) -> Id) {
    // Remove first, then re-insert in original order so indexes stay meaningful.
    list.retain(|x| !store.contains_key(&id_of(x)));
    let mut originals: Vec<(usize, T)> = store.into_values().flatten().collect();
    originals.sort_by_key(|(i, _)| *i);
    for (i, x) in originals {
        let i = i.min(list.len());
        list.insert(i, x);
    }
}

impl Revert {
    /// Records the changes between `before` and `after` (one editing step).
    /// Only the first recorded state of each object is kept.
    pub fn record(&mut self, before: &Diagram, after: &Diagram) {
        record_list(&mut self.tables, &before.tables, &after.tables, |t| t.id);
        record_list(&mut self.references, &before.references, &after.references, |r| r.id);
        record_list(&mut self.shapes, &before.shapes, &after.shapes, |s| s.id);
        if self.props.is_none() {
            let p = Props::of(before);
            if p != Props::of(after) {
                self.props = Some(p);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.references.is_empty() && self.shapes.is_empty() && self.props.is_none()
    }

    /// Restores every recorded object to its original state. Table positions
    /// are kept as they are now (moving a table is not a sheet edit).
    pub fn apply(self, d: &mut Diagram) {
        let positions: HashMap<Id, crate::geom::Point> = d.tables.iter().map(|t| (t.id, t.position)).collect();
        restore_list(&mut d.tables, self.tables, |t| t.id);
        for t in &mut d.tables {
            if let Some(p) = positions.get(&t.id) {
                t.position = *p;
            }
        }
        restore_list(&mut d.references, self.references, |r| r.id);
        restore_list(&mut d.shapes, self.shapes, |s| s.id);
        if let Some(p) = self.props {
            d.name = p.name;
            d.comment = p.comment;
            d.dbms = p.dbms;
            d.display = p.display;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::model::*;
    use crate::{dialect, ops};

    fn table(d: &mut Diagram, name: &str) -> Id {
        let mut t = Table::new(name, Point::default());
        let c = Column::new("id", DataType::simple("bigint"));
        let cid = c.id;
        t.columns.push(c);
        t.set_pk_column(cid, true);
        let id = t.id;
        d.tables.push(t);
        id
    }

    #[test]
    fn reverts_only_the_sheet_changes() {
        let pg = dialect::get("postgresql");
        let mut d = Diagram::default();
        let rigs = table(&mut d, "rigs");
        let wells = table(&mut d, "wells");
        let other = table(&mut d, "other");
        let r = ops::create_reference(&mut d, wells, rigs, pg).unwrap();
        let original = d.clone();
        let mut rev = Revert::default();

        // Sheet edit: rename "wells" and delete its FK column (which deletes the reference).
        let before = d.clone();
        d.table_mut(wells).unwrap().name = "oil_wells".into();
        let fk = d.reference(r).unwrap().joins[0].child_column;
        ops::remove_column(&mut d, wells, fk);
        rev.record(&before, &d);

        // Meanwhile, outside the sheet: another table is renamed and "wells" is moved.
        d.table_mut(other).unwrap().name = "renamed".into();
        d.table_mut(wells).unwrap().position = Point::new(100.0, 50.0);

        rev.apply(&mut d);
        assert_eq!(d.table(wells).unwrap().name, "wells");
        assert_eq!(d.table(wells).unwrap().columns, original.table(wells).unwrap().columns);
        assert_eq!(d.references, original.references);
        assert_eq!(d.table(other).unwrap().name, "renamed");
        assert_eq!(d.table(wells).unwrap().position, Point::new(100.0, 50.0));
        assert_eq!(d.tables.iter().map(|t| t.id).collect::<Vec<_>>(), vec![rigs, wells, other]);
    }

    #[test]
    fn reverts_created_objects_and_props() {
        let mut d = Diagram::default();
        let mut rev = Revert::default();
        let before = d.clone();
        d.name = "Changed".into();
        d.shapes.push(Shape::new(ShapeKind::Note, crate::geom::Rect::new(0.0, 0.0, 10.0, 10.0)));
        rev.record(&before, &d);
        assert!(!rev.is_empty());
        rev.apply(&mut d);
        assert_eq!(d.name, "New diagram");
        assert!(d.shapes.is_empty());
    }
}
