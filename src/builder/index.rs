use crate::{Error, IndexParams, KeyPath, ObjectStore};

/// Builder for object store indexes.
#[derive(Debug)]
pub struct IndexBuilder {
    name: String,
    key_path: KeyPath,
    unique: Option<bool>,
    multi_entry: Option<bool>,
}

impl IndexBuilder {
    /// Creates a new instance of [`IndexBuilder`].
    pub fn new(name: String, key_path: KeyPath) -> Self {
        Self {
            name,
            key_path,
            unique: None,
            multi_entry: None,
        }
    }

    /// Returns the name of the index.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sets the `unique` flag.
    pub fn unique(mut self, unique: bool) -> Self {
        self.unique = Some(unique);
        self
    }

    /// Sets the `multi_entry` flag.
    pub fn multi_entry(mut self, multi_entry: bool) -> Self {
        self.multi_entry = Some(multi_entry);
        self
    }

    /// Applies the index to the given object store.
    pub(crate) fn apply(self, object_store: &ObjectStore) -> Result<(), Error> {
        if let Ok(existing_index) = object_store.index(&self.name) {
            let indexes_equal = existing_index.key_path()?.as_ref() == Some(&self.key_path)
                && existing_index.unique() == self.unique.unwrap_or_default()
                && existing_index.multi_entry() == self.multi_entry.unwrap_or_default();
            if indexes_equal {
                // skip re-creating the same index
                return Ok(());
            } else {
                object_store.delete_index(&self.name)?;
            }
        }
        let mut params = IndexParams::new();

        if let Some(unique) = self.unique {
            params.unique(unique);
        }

        if let Some(multi_entry) = self.multi_entry {
            params.multi_entry(multi_entry);
        }

        object_store.create_index(&self.name, self.key_path, Some(params))?;

        Ok(())
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

    use super::*;
    use crate::{DatabaseEvent as _, Event as _, Factory, Request as _};

    wasm_bindgen_test_configure!(run_in_browser);

    async fn assert_index_reuse(
        name: &str,
        existing_unique: bool,
        existing_multi_entry: bool,
        builder: IndexBuilder,
        should_reuse: bool,
    ) {
        let factory = Factory::new().unwrap();
        factory.delete(name).unwrap().await.unwrap();
        let mut opening = factory.open(name, Some(1)).unwrap();
        opening.on_upgrade_needed(move |event| {
            let database = event.database().unwrap();
            let store = database
                .create_object_store("store", crate::ObjectStoreParams::new())
                .unwrap();
            let mut params = IndexParams::new();
            params.unique(existing_unique);
            params.multi_entry(existing_multi_entry);
            store
                .create_index("index", KeyPath::new_single("id"), Some(params))
                .unwrap();
        });
        let database = opening.await.unwrap();
        database.close();

        let expected_key_path = builder.key_path.clone();
        let expected_unique = builder.unique.unwrap_or_default();
        let expected_multi_entry = builder.multi_entry.unwrap_or_default();
        let reused = Rc::new(Cell::new(None));
        let observed = Rc::clone(&reused);
        let mut opening = factory.open(name, Some(2)).unwrap();
        opening.on_upgrade_needed(move |event| {
            let request = event.target().unwrap();
            let store = request
                .transaction()
                .unwrap()
                .object_store("store")
                .unwrap();
            let before = store.index("index").unwrap();
            builder.apply(&store).unwrap();
            observed.set(Some(before == store.index("index").unwrap()));
        });
        let database = opening.await.unwrap();
        let transaction = database
            .transaction(&["store"], crate::TransactionMode::ReadOnly)
            .unwrap();
        let index = transaction
            .object_store("store")
            .unwrap()
            .index("index")
            .unwrap();
        assert_eq!(index.key_path().unwrap(), Some(expected_key_path));
        assert_eq!(index.unique(), expected_unique);
        assert_eq!(index.multi_entry(), expected_multi_entry);
        transaction.abort().unwrap();
        database.close();
        factory.delete(name).unwrap().await.unwrap();

        assert_eq!(reused.get(), Some(should_reuse), "{name}");
    }

    #[wasm_bindgen_test]
    async fn unchanged_indexes_preserve_the_existing_browser_index() {
        for (case, unique, multi_entry) in [
            ("defaults", None, None),
            ("explicit_false", Some(false), Some(false)),
            ("unique", Some(true), None),
            ("multi_entry", None, Some(true)),
        ] {
            let mut builder = IndexBuilder::new("index".into(), KeyPath::new_single("id"));
            if let Some(unique) = unique {
                builder = builder.unique(unique);
            }
            if let Some(multi_entry) = multi_entry {
                builder = builder.multi_entry(multi_entry);
            }
            assert_index_reuse(
                &format!("unchanged_index_{case}"),
                unique.unwrap_or_default(),
                multi_entry.unwrap_or_default(),
                builder,
                true,
            )
            .await;
        }
    }

    #[wasm_bindgen_test]
    async fn changed_indexes_replace_the_existing_browser_index() {
        for (case, existing_unique, existing_multi_entry, builder) in [
            (
                "unique_enabled",
                false,
                false,
                IndexBuilder::new("index".into(), KeyPath::new_single("id")).unique(true),
            ),
            (
                "unique_reset_to_default",
                true,
                false,
                IndexBuilder::new("index".into(), KeyPath::new_single("id")),
            ),
            (
                "multi_entry_enabled",
                false,
                false,
                IndexBuilder::new("index".into(), KeyPath::new_single("id")).multi_entry(true),
            ),
            (
                "multi_entry_reset_to_default",
                false,
                true,
                IndexBuilder::new("index".into(), KeyPath::new_single("id")),
            ),
            (
                "key_path",
                false,
                false,
                IndexBuilder::new("index".into(), KeyPath::new_single("other")),
            ),
        ] {
            assert_index_reuse(
                &format!("changed_index_{case}"),
                existing_unique,
                existing_multi_entry,
                builder,
                false,
            )
            .await;
        }
    }
}
