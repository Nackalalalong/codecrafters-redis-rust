use std::{collections::HashMap, io::Write, sync::Arc};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

use crate::config::Config;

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

#[derive(Debug, Clone)]
pub enum DataType {
    List(Vec<DataType>),
    BulkString(String),
    NullBulkString,
    SimpleString(String),
}

impl DataType {
    pub fn to_resp_bytes(&self) -> Result<Vec<u8>> {
        let mut buffer = Vec::new();

        match self {
            DataType::List(datas) => {
                write!(&mut buffer, "*{}\r\n", datas.len())?;
                for data in datas.iter() {
                    buffer.extend_from_slice(&data.to_resp_bytes()?);
                }
            }
            DataType::BulkString(s) => {
                write!(&mut buffer, "${}\r\n{}\r\n", s.len(), s)?;
            }
            DataType::NullBulkString => write!(&mut buffer, "$-1\r\n")?,
            DataType::SimpleString(s) => {
                write!(&mut buffer, "+{}\r\n", s)?;
            }
        }

        Ok(buffer)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            DataType::BulkString(s) | DataType::SimpleString(s) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum Prefix {
    List,
    BulkString,
}

impl Prefix {
    pub fn from_byte(b: u8) -> Result<Self> {
        match b {
            b'*' => Ok(Prefix::List),
            b'$' => Ok(Prefix::BulkString),
            _ => Err(anyhow!("Unknown prefix: {}", b)),
        }
    }
}
