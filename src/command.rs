use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::{Duration, Utc};

use crate::{
    config::Config,
    spec::{DataType, ExpirableData, Prefix, Store},
};

pub struct CommandHandler {
    store: Store,
    config: Arc<Config>,
}

impl CommandHandler {
    pub fn new(store: Store, config: Arc<Config>) -> Self {
        CommandHandler { store, config }
    }

    fn get_content_info(buf: &[u8]) -> Result<(usize, usize)> {
        let len_start = 1;
        let mut len_end = len_start;

        while len_end < buf.len() && buf[len_end].is_ascii_digit() {
            len_end += 1;
        }

        let len_str = std::str::from_utf8(&buf[len_start..len_end])?;
        let len = len_str.parse::<usize>()?;
        let content_start = len_end + 2; // Skip \r\n

        Ok((len, content_start))
    }

    fn parse_bytes(buf: &[u8]) -> Result<(DataType, usize)> {
        let prefix = Prefix::from_byte(buf[0])?;

        match prefix {
            Prefix::List => {
                let mut datas = Vec::new();
                let (_list_len, mut idx) = Self::get_content_info(buf)?;

                while idx < buf.len() {
                    let (item, consumed) = Self::parse_bytes(&buf[idx..])?;
                    datas.push(item);
                    idx += consumed;
                }

                Ok((DataType::List(datas), idx))
            }

            Prefix::BulkString => {
                let (_len, content_start) = Self::get_content_info(buf)?;

                let mut end = content_start;
                while end + 1 < buf.len() {
                    if buf[end] == b'\r' && buf[end + 1] == b'\n' {
                        break;
                    }
                    end += 1;
                }

                let content = std::str::from_utf8(&buf[content_start..end])?.to_string();
                Ok((DataType::BulkString(content), end + 2))
            }
        }
    }

    fn get_argument<'a>(args: &'a [DataType], index: usize) -> Result<&'a DataType> {
        args.get(index)
            .ok_or_else(|| anyhow!("Missing argument at index {}", index))
    }

    fn get_argument_str(args: &[DataType], index: usize) -> Result<&str> {
        let arg = Self::get_argument(args, index)?;
        arg.as_str()
            .ok_or_else(|| anyhow!("can't convert arg to str"))
    }

    async fn handle_command(&self, args: &[DataType]) -> Result<DataType> {
        let command = args
            .get(0)
            .and_then(|d| d.as_str())
            .ok_or_else(|| anyhow!("Missing command"))?
            .to_lowercase();

        match command.as_str() {
            "echo" => Ok(Self::get_argument(args, 1)?.clone()),
            "ping" => Ok(DataType::SimpleString("PONG".to_string())),
            "get" => {
                let map = self.store.lock().await;
                let arg_1_str = Self::get_argument_str(args, 1)?;
                let value = map
                    .get(arg_1_str)
                    .map(|ed| {
                        // check expiration
                        if let Some(lifetime_ms) = ed.lifetime_ms {
                            // expired
                            if ed.inserted_at + Duration::milliseconds(lifetime_ms.into())
                                < Utc::now()
                            {
                                return None;
                            }
                        }
                        Some(ed.data.clone())
                    })
                    .flatten()
                    .unwrap_or_else(|| DataType::NullBulkString);

                Ok(value)
            }
            "config" => {
                let arg_1_str = Self::get_argument_str(args, 1)?;
                match arg_1_str.to_lowercase().as_str() {
                    "get" => {
                        let arg_2_str = Self::get_argument_str(args, 2)?;
                        let field_value = self
                            .config
                            .get_field_value(arg_2_str)
                            .ok_or_else(|| anyhow!("invalid config field: {}", arg_2_str))?;

                        Ok(DataType::List(vec![
                            DataType::BulkString(arg_2_str.to_owned()),
                            DataType::BulkString(field_value.to_string()),
                        ]))
                    }
                    other => Err(anyhow!("unsupported config subcommand: {}", other)),
                }
            }
            "set" => {
                let mut map = self.store.lock().await;
                let key = Self::get_argument_str(args, 1)?;
                let value = Self::get_argument(args, 2)?;

                let lifetime_ms: Option<u32> = if args.len() >= 4 {
                    if Self::get_argument_str(args, 3)?.to_lowercase() == "px" {
                        Some(Self::get_argument_str(args, 4)?.parse::<u32>()?)
                    } else {
                        return Err(anyhow!("invalid argument after value to be set"));
                    }
                } else {
                    None
                };

                let expirable_data = ExpirableData {
                    data: value.clone(),
                    inserted_at: Utc::now(),
                    lifetime_ms,
                };

                map.insert(key.to_owned(), expirable_data);

                Ok(DataType::SimpleString("OK".to_owned()))
            }
            _ => Err(anyhow!("Unknown command: {}", command)),
        }
    }

    pub async fn handle_input_bytes(&self, input: &[u8]) -> Result<Option<DataType>> {
        let (data, _) = Self::parse_bytes(input)?;
        if let DataType::List(items) = data {
            let response = self.handle_command(&items).await?;

            return Ok(Some(response));
        }

        Ok(None)
    }
}
