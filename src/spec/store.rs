use std::{collections::HashMap, sync::Arc};

use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

use crate::{config::Config, spec::datatype::DataType};

pub type StoreLock = Arc<Mutex<Store>>;
pub type DataStore = HashMap<String, DataType>;
pub type ExpireStore = HashMap<String, DateTime<Utc>>;

#[derive(Default, Debug)]
pub struct Store {
    pub data_store: DataStore,
    pub expire_store: ExpireStore,
}

impl Store {
    pub fn from_config(_config: &Config) -> Self {
        Store::default()
    }

    pub fn get(&self, key: &str) -> DataType {
        if let Some(data) = self.data_store.get(key) {
            if let Some(expiration) = self.expire_store.get(key) {
                if Utc::now() > *expiration {
                    return DataType::NullBulkString;
                }
            }

            return data.clone();
        }

        DataType::NullBulkString
    }

    pub fn set(&mut self, key: &str, value: DataType, expiration: Option<DateTime<Utc>>) {
        self.data_store.insert(key.to_owned(), value);
        match expiration {
            Some(exp) => {
                self.expire_store.insert(key.to_owned(), exp);
            }
            None => {
                self.expire_store.remove(key);
            }
        }
    }
}
