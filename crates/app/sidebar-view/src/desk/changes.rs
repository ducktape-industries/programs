//! A store event replaces just that Desk row. Only its membership field can add it.
use super::*;

pub(super) fn row_key(name: &str) -> Option<String> {
    let suffix = [MEMBER, STAR, ORDER]
        .into_iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    Some(format!("{OPEN}{suffix}"))
}

impl Loaded {
    async fn row(store: Store, key: &str) -> Result<Self, Error> {
        let membership = field(MEMBER, key);
        let star = field(STAR, key);
        let order = field(ORDER, key);
        let member = store.get(&membership);
        let favourite = store.get(&star);
        let position = store.get(&order);
        let members = member.await?.map(|v| (membership, v)).into_iter().collect();
        let stars = favourite.await?.map(|v| (star, v)).into_iter().collect();
        let positions = position.await?.map(|v| (order, v)).into_iter().collect();
        Ok(Self::of(members, &stars, &positions))
    }
}

impl Desk {
    fn replace(&mut self, key: String, rows: &mut Rows, mut loaded: Loaded) -> bool {
        let Some(mut row) = loaded.open.remove(&key) else {
            self.ranks.remove(&key);
            return rows.open.remove(&key).is_some();
        };
        let Some(rank) = loaded.desk.ranks.remove(&key) else {
            return false;
        };
        let added = !rows.open.contains_key(&key);
        if let Some(current) = rows.open.get(&key) {
            row.place = current.place;
            row.title.clone_from(&current.title);
        }
        let moved = self.ranks.get(&key) != Some(&rank);
        rows.open.insert(key.clone(), row);
        if moved {
            self.ranks.insert(key, rank);
            self.project(&mut rows.open);
        }
        added
    }
}

impl crate::Sidebar {
    pub(crate) fn desk_changed(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = row_key(name) else {
            return false;
        };
        if self.loaded {
            self.read_row(key, cx);
        } else if matches!(self.reading, Reading::Running) {
            self.reading = Reading::Again;
        }
        true
    }

    fn read_row(&mut self, key: String, cx: &mut Context<Self>) {
        if let Some(reading) = self.desk.reading.get_mut(&key) {
            *reading = Reading::Again;
            return;
        }
        self.desk.reading.insert(key.clone(), Reading::Running);
        let read = self.reads;
        let store = cx.store();
        let wanted = key.clone();
        let row = async move { Loaded::row(store, &wanted).await };
        cx.land(row, move |view, result, cx| {
            if view.reads != read {
                return;
            }
            if matches!(view.desk.reading.remove(&key), Some(Reading::Again)) {
                view.read_row(key, cx);
                return;
            }
            let mut loaded = match result {
                Ok(loaded) => loaded,
                Err(error) => return cx.log_refused("reading one Desk row", &error),
            };
            if let Some(item) = loaded.open.get_mut(&key) {
                let id = (item.program.clone(), item.item.clone());
                if let Some(title) = view.entry_titles.get(&id) {
                    item.title.clone_from(title);
                }
            }
            if view.desk.replace(key, &mut view.rows, loaded) {
                view.settle_items(cx);
                view.ask_titles(cx);
            }
            view.offer_findable(cx);
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_star_rereads_its_row_only_and_never_restores_a_removed_member() {
        let mut rows = Rows::default();
        let mut desk = Desk::default();
        let key = open_key("chat", "one");
        let name = field(STAR, &key);
        assert_eq!(row_key(&name), Some(key.clone()));
        assert_eq!(row_key(crate::ARRIVED), None);
        let members = BTreeMap::from([(
            field(MEMBER, &key),
            vec!["chat".into(), "one".into(), "Library".into()],
        )]);
        let stars = BTreeMap::from([(name, true)]);
        let none = BTreeMap::new();
        let row = Loaded::of(members, &stars, &none);
        assert!(desk.replace(key.clone(), &mut rows, row));
        assert!(rows.open[&key].favourite);
        let deleted = || Loaded::of(BTreeMap::new(), &stars, &none);
        assert!(desk.replace(key.clone(), &mut rows, deleted()));
        assert!(!desk.replace(key, &mut rows, deleted()));
        assert!(rows.open.is_empty());
    }
}
