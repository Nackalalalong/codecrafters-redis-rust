use std::{collections::HashMap, io::Write, sync::Arc};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

pub struct ExpirableData {
    pub data: DataType,
    pub inserted_at: DateTime<Utc>,
    pub lifetime_ms: Option<u32>,
}

pub type Store = Arc<Mutex<HashMap<String, ExpirableData>>>;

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
            DataType::List(_) => todo!(),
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
